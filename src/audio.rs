use crate::model::{StreamInfo, Track, EQ_BANDS, EQ_FREQS};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, SampleFormat, Stream, StreamConfig};
use parking_lot::{Condvar, Mutex};
use reqwest::Client;
use std::collections::VecDeque;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::common::Tier;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::Time;
use symphonia_opus::OpusDecoder;
use tokio::sync::{mpsc, Notify};

const CHUNK_SIZE: usize = 512 * 1024;
pub const SPECTRUM_BANDS: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaybackStatus {
    #[default]
    Stopped,
    Loading,
    Playing,
    Paused,
}

#[derive(Debug, Clone)]
pub enum AudioCommand {
    PlayStream {
        track: Track,
        stream: StreamInfo,
        cache_path: Option<PathBuf>,
    },
    Pause,
    Resume,
    Stop,
    SeekMs(u64),
    SetVolume(f32),
    SetMuted(bool),
    SetNormalization(bool),
    SetCrossfadeSecs(u8),
    SetEq {
        enabled: bool,
        gains: [f32; EQ_BANDS],
    },
    SetOutputDevice(Option<String>),
    RefreshDevices,
    Shutdown,
}

#[derive(Debug, Clone)]
pub enum AudioEvent {
    StateChanged {
        status: PlaybackStatus,
        track_id: Option<String>,
        codec_label: Option<String>,
    },
    Progress {
        track_id: String,
        position_ms: u64,
        duration_ms: u64,
        buffered_ratio: f32,
        spectrum: [f32; SPECTRUM_BANDS],
    },
    TrackFinished(String),
    Error(String),
    DevicesUpdated(Vec<String>),
}

#[derive(Clone)]
pub struct AudioEngineHandle {
    cmd_tx: mpsc::UnboundedSender<AudioCommand>,
}

impl AudioEngineHandle {
    pub fn spawn(
        rt_handle: tokio::runtime::Handle,
    ) -> (Self, mpsc::UnboundedReceiver<AudioEvent>) {
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (evt_tx, evt_rx) = mpsc::unbounded_channel();

        thread::Builder::new()
            .name("tuner-audio-engine".to_string())
            .spawn(move || {
                run_audio_engine(cmd_rx, evt_tx, rt_handle);
            })
            .expect("failed to spawn audio engine thread");

        (Self { cmd_tx }, evt_rx)
    }

    pub fn send(&self, cmd: AudioCommand) {
        let _ = self.cmd_tx.send(cmd);
    }
}

pub fn list_output_devices() -> Vec<String> {
    let host = cpal::default_host();
    let Ok(devices) = host.output_devices() else {
        return Vec::new();
    };
    let mut names: Vec<String> = devices
        .filter_map(|d| d.description().ok().map(|desc| desc.name().to_string()))
        .collect();
    names.sort();
    names.dedup();
    names
}

struct StreamBufferInner {
    data: Vec<u8>,
    chunks_ready: Vec<bool>,
    total_len: usize,
    priority_chunk: Option<usize>,
    error: Option<String>,
    cancelled: bool,
    completed: bool,
    downloaded_bytes: usize,
}

#[derive(Clone)]
struct SharedStreamBuffer {
    inner: Arc<(Mutex<StreamBufferInner>, Condvar)>,
    notify: Arc<Notify>,
}

impl SharedStreamBuffer {
    fn new_streaming(total_len: usize) -> Self {
        let num_chunks = total_len.div_ceil(CHUNK_SIZE).max(1);
        let inner = StreamBufferInner {
            data: vec![0u8; total_len],
            chunks_ready: vec![false; num_chunks],
            total_len,
            priority_chunk: Some(0),
            error: None,
            cancelled: false,
            completed: false,
            downloaded_bytes: 0,
        };
        Self {
            inner: Arc::new((Mutex::new(inner), Condvar::new())),
            notify: Arc::new(Notify::new()),
        }
    }

    fn from_bytes(bytes: Vec<u8>) -> Self {
        let total_len = bytes.len();
        let num_chunks = total_len.div_ceil(CHUNK_SIZE).max(1);
        let inner = StreamBufferInner {
            data: bytes,
            chunks_ready: vec![true; num_chunks],
            total_len,
            priority_chunk: None,
            error: None,
            cancelled: false,
            completed: true,
            downloaded_bytes: total_len,
        };
        Self {
            inner: Arc::new((Mutex::new(inner), Condvar::new())),
            notify: Arc::new(Notify::new()),
        }
    }

    fn cancel(&self) {
        let (lock, cvar) = &*self.inner;
        let mut guard = lock.lock();
        guard.cancelled = true;
        cvar.notify_all();
        self.notify.notify_waiters();
    }

    fn buffered_ratio(&self) -> f32 {
        let (lock, _) = &*self.inner;
        let guard = lock.lock();
        if guard.total_len == 0 {
            return if guard.completed { 1.0 } else { 0.0 };
        }
        (guard.downloaded_bytes as f32 / guard.total_len as f32).clamp(0.0, 1.0)
    }

    fn request_priority(&self, chunk_idx: usize) {
        let (lock, _) = &*self.inner;
        let mut guard = lock.lock();
        if chunk_idx < guard.chunks_ready.len() && !guard.chunks_ready[chunk_idx] {
            guard.priority_chunk = Some(chunk_idx);
            self.notify.notify_one();
        }
    }
}

struct BufferedMediaSource {
    buf: SharedStreamBuffer,
    pos: u64,
}

impl BufferedMediaSource {
    fn new(buf: SharedStreamBuffer) -> Self {
        Self { buf, pos: 0 }
    }
}

impl Read for BufferedMediaSource {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        let (lock, cvar) = &*self.buf.inner;
        let mut guard = lock.lock();

        let pos = self.pos as usize;
        while guard.total_len == 0 && !guard.completed {
            if guard.cancelled {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
            }
            if let Some(err) = &guard.error {
                return Err(io::Error::other(err.clone()));
            }
            cvar.wait(&mut guard);
        }
        if pos >= guard.total_len {
            return Ok(0);
        }

        let chunk_idx = pos / CHUNK_SIZE;
        while !guard.chunks_ready.get(chunk_idx).copied().unwrap_or(false) {
            if guard.cancelled {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
            }
            if let Some(err) = &guard.error {
                return Err(io::Error::other(err.clone()));
            }
            guard.priority_chunk = Some(chunk_idx);
            self.buf.notify.notify_one();
            cvar.wait(&mut guard);
        }

        let chunk_end = ((chunk_idx + 1) * CHUNK_SIZE).min(guard.total_len);
        let avail = chunk_end.saturating_sub(pos);
        let n = out.len().min(avail);
        out[..n].copy_from_slice(&guard.data[pos..pos + n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for BufferedMediaSource {
    fn seek(&mut self, style: SeekFrom) -> io::Result<u64> {
        let total = self.buf.inner.0.lock().total_len as i64;
        let next = match style {
            SeekFrom::Start(p) => p as i64,
            SeekFrom::Current(d) => self.pos as i64 + d,
            SeekFrom::End(d) => total + d,
        };
        if next < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "negative seek position",
            ));
        }
        self.pos = next as u64;
        let chunk_idx = (self.pos as usize) / CHUNK_SIZE;
        self.buf.request_priority(chunk_idx);
        Ok(self.pos)
    }
}

impl MediaSource for BufferedMediaSource {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.buf.inner.0.lock().total_len as u64)
    }
}

fn spawn_chunk_downloader(
    rt: &tokio::runtime::Handle,
    buf: SharedStreamBuffer,
    stream: StreamInfo,
    cache_path: Option<PathBuf>,
) {
    rt.spawn(async move {
        let client = Client::builder()
            .user_agent(&stream.user_agent)
            .timeout(Duration::from_secs(20))
            .build()
            .unwrap_or_else(|_| Client::new());

        if stream.content_length == 0 {
            let mut full_url = stream.url.clone();
            if !full_url.contains("range=") {
                full_url.push_str("&range=0-16777215&rn=0");
            }
            match client
                .get(&full_url)
                .header("Origin", "https://www.youtube.com")
                .header("Referer", "https://www.youtube.com/")
                .send()
                .await
            {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(bytes) = resp.bytes().await {
                        let len = bytes.len();
                        let (lock, cvar) = &*buf.inner;
                        let mut g = lock.lock();
                        g.data = bytes.to_vec();
                        g.total_len = len;
                        g.chunks_ready = vec![true; len.div_ceil(CHUNK_SIZE).max(1)];
                        g.downloaded_bytes = len;
                        g.completed = true;
                        cvar.notify_all();
                        return;
                    }
                }
                Ok(resp) => {
                    let (lock, cvar) = &*buf.inner;
                    lock.lock().error = Some(format!("HTTP {}", resp.status()));
                    cvar.notify_all();
                    return;
                }
                Err(e) => {
                    let (lock, cvar) = &*buf.inner;
                    lock.lock().error = Some(e.to_string());
                    cvar.notify_all();
                    return;
                }
            }
        }

        let mut rn: usize = 0;
        loop {
            let next_chunk = {
                let (lock, _) = &*buf.inner;
                let mut g = lock.lock();
                if g.cancelled {
                    return;
                }
                if let Some(p) = g.priority_chunk.take() {
                    if p < g.chunks_ready.len() && !g.chunks_ready[p] {
                        Some(p)
                    } else {
                        g.chunks_ready.iter().position(|ready| !*ready)
                    }
                } else {
                    g.chunks_ready.iter().position(|ready| !*ready)
                }
            };

            let Some(chunk_idx) = next_chunk else {
                let (lock, cvar) = &*buf.inner;
                let bytes_to_save = {
                    let mut g = lock.lock();
                    g.completed = true;
                    cvar.notify_all();
                    cache_path.as_ref().map(|_| g.data.clone())
                };
                if let (Some(path), Some(bytes)) = (cache_path, bytes_to_save) {
                    let tmp = path.with_extension("part");
                    if std::fs::write(&tmp, &bytes).is_ok() {
                        let _ = std::fs::rename(tmp, path);
                    }
                }
                return;
            };

            let start = chunk_idx * CHUNK_SIZE;
            let end = ((chunk_idx + 1) * CHUNK_SIZE - 1).min(stream.content_length as usize - 1);
            let url = format!("{}&range={start}-{end}&rn={rn}", stream.url);
            rn += 1;

            let mut fetched = None;
            let mut last_err = String::new();
            for _attempt in 0..3 {
                if buf.inner.0.lock().cancelled {
                    return;
                }
                match client
                    .get(&url)
                    .header("Origin", "https://www.youtube.com")
                    .header("Referer", "https://www.youtube.com/")
                    .send()
                    .await
                {
                    Ok(resp) if resp.status().is_success() => match resp.bytes().await {
                        Ok(b) => {
                            fetched = Some(b);
                            break;
                        }
                        Err(e) => last_err = e.to_string(),
                    },
                    Ok(resp) => last_err = format!("HTTP {}", resp.status()),
                    Err(e) => last_err = e.to_string(),
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }

            let Some(bytes) = fetched else {
                let (lock, cvar) = &*buf.inner;
                lock.lock().error = Some(format!("Stream download failed: {last_err}"));
                cvar.notify_all();
                return;
            };

            let (lock, cvar) = &*buf.inner;
            let mut g = lock.lock();
            if g.cancelled {
                return;
            }
            let copy_len = bytes.len().min(end - start + 1);
            g.data[start..start + copy_len].copy_from_slice(&bytes[..copy_len]);
            if !g.chunks_ready[chunk_idx] {
                g.chunks_ready[chunk_idx] = true;
                g.downloaded_bytes += copy_len;
            }
            cvar.notify_all();
        }
    });
}

const MAX_EQ_CHANNELS: usize = 8;

#[derive(Debug, Clone, Copy)]
struct BiquadCoeffs {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

impl Default for BiquadCoeffs {
    fn default() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
        }
    }
}

impl BiquadCoeffs {
    fn identity() -> Self {
        Self::default()
    }

    fn peaking(sample_rate: f32, freq: f32, q: f32, gain_db: f32) -> Self {
        if gain_db.abs() < 0.05 || freq >= sample_rate * 0.48 {
            return Self::identity();
        }
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * std::f32::consts::PI * freq / sample_rate;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * q);

        let a0 = 1.0 + alpha / a;
        Self {
            b0: (1.0 + alpha * a) / a0,
            b1: (-2.0 * cos_w0) / a0,
            b2: (1.0 - alpha * a) / a0,
            a1: (-2.0 * cos_w0) / a0,
            a2: (1.0 - alpha / a) / a0,
        }
    }

    fn low_shelf(sample_rate: f32, freq: f32, gain_db: f32) -> Self {
        if gain_db.abs() < 0.05 || freq >= sample_rate * 0.48 {
            return Self::identity();
        }
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * std::f32::consts::PI * freq / sample_rate;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / 2.0 * std::f32::consts::SQRT_2;
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let a0 = (a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        Self {
            b0: (a * ((a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha)) / a0,
            b1: (2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0)) / a0,
            b2: (a * ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha)) / a0,
            a1: (-2.0 * ((a - 1.0) + (a + 1.0) * cos_w0)) / a0,
            a2: ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha) / a0,
        }
    }

    fn high_shelf(sample_rate: f32, freq: f32, gain_db: f32) -> Self {
        if gain_db.abs() < 0.05 || freq >= sample_rate * 0.48 {
            return Self::identity();
        }
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * std::f32::consts::PI * freq / sample_rate;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / 2.0 * std::f32::consts::SQRT_2;
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let a0 = (a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        Self {
            b0: (a * ((a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha)) / a0,
            b1: (-2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0)) / a0,
            b2: (a * ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha)) / a0,
            a1: (2.0 * ((a - 1.0) - (a + 1.0) * cos_w0)) / a0,
            a2: ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha) / a0,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct BiquadState {
    z1: f32,
    z2: f32,
}

impl BiquadState {
    #[inline]
    fn process(&mut self, c: &BiquadCoeffs, x: f32) -> f32 {
        let y = c.b0 * x + self.z1;
        self.z1 = c.b1 * x - c.a1 * y + self.z2;
        self.z2 = c.b2 * x - c.a2 * y;
        y
    }
}

struct EqualizerBank {
    enabled: bool,
    gains: [f32; EQ_BANDS],
    preamp: f32,
    sample_rate: u32,
    coeffs: [BiquadCoeffs; EQ_BANDS],
    states: [[BiquadState; EQ_BANDS]; MAX_EQ_CHANNELS],
}

impl EqualizerBank {
    fn new() -> Self {
        Self {
            enabled: false,
            gains: [0.0; EQ_BANDS],
            preamp: 1.0,
            sample_rate: 48_000,
            coeffs: [BiquadCoeffs::identity(); EQ_BANDS],
            states: [[BiquadState::default(); EQ_BANDS]; MAX_EQ_CHANNELS],
        }
    }

    fn set_sample_rate(&mut self, sample_rate: u32) {
        let sr = sample_rate.max(8_000);
        if self.sample_rate != sr {
            self.sample_rate = sr;
            self.recompute();
            self.reset();
        }
    }

    fn configure(&mut self, enabled: bool, gains: [f32; EQ_BANDS]) {
        self.enabled = enabled;
        self.gains = gains;
        let max_boost = gains.iter().copied().fold(0.0_f32, f32::max);
        self.preamp = if enabled && max_boost > 0.1 {
            10.0_f32.powf(-max_boost * 0.70 / 20.0)
        } else {
            1.0
        };
        self.recompute();
    }

    fn reset(&mut self) {
        self.states = [[BiquadState::default(); EQ_BANDS]; MAX_EQ_CHANNELS];
    }

    fn recompute(&mut self) {
        let sr = self.sample_rate as f32;
        for (i, &freq) in EQ_FREQS.iter().enumerate() {
            let db = self.gains[i].clamp(-12.0, 12.0);
            self.coeffs[i] = if i == 0 {
                BiquadCoeffs::low_shelf(sr, freq, db)
            } else if i + 1 == EQ_BANDS {
                BiquadCoeffs::high_shelf(sr, freq, db)
            } else {
                BiquadCoeffs::peaking(sr, freq, 1.41, db)
            };
        }
    }

    #[inline]
    fn process(&mut self, ch: usize, sample: f32) -> f32 {
        if !self.enabled || ch >= MAX_EQ_CHANNELS {
            return sample;
        }
        let mut x = sample * self.preamp;
        for band in 0..EQ_BANDS {
            if self.gains[band].abs() >= 0.05 {
                x = self.states[ch][band].process(&self.coeffs[band], x);
            }
        }
        x
    }
}

#[inline]
fn soft_limit(x: f32) -> f32 {
    let ax = x.abs();
    if ax <= 0.85 {
        x
    } else {
        let excess = (ax - 0.85) / 0.14;
        x.signum() * (0.85 + 0.14 * excess.tanh())
    }
}

struct OutputMixerState {
    active: VecDeque<f32>,
    fading: VecDeque<f32>,
    fade_pos: usize,
    fade_total: usize,
    volume: f32,
    muted: bool,
    paused: bool,
    played_frames: u64,
    track_gain: f32,
    normalize: bool,
    eq: EqualizerBank,
    spectrum_window: VecDeque<f32>,
}

impl OutputMixerState {
    fn new() -> Self {
        Self {
            active: VecDeque::with_capacity(96_000),
            fading: VecDeque::with_capacity(48_000),
            fade_pos: 0,
            fade_total: 0,
            volume: 0.85,
            muted: false,
            paused: true,
            played_frames: 0,
            track_gain: 1.0,
            normalize: true,
            eq: EqualizerBank::new(),
            spectrum_window: VecDeque::with_capacity(1024),
        }
    }

    fn effective_gain(&self) -> f32 {
        if self.muted {
            0.0
        } else {
            let norm = if self.normalize { self.track_gain } else { 1.0 };
            self.volume.clamp(0.0, 1.0) * norm
        }
    }

    fn fill_f32(&mut self, out: &mut [f32], channels: usize) {
        if self.paused {
            out.fill(0.0);
            return;
        }

        let gain = self.effective_gain();
        let mut frame_sum = 0.0f32;
        let mut ch_idx = 0usize;
        let mut frames_consumed = 0u64;

        for sample in out.iter_mut() {
            let active_s = self.active.pop_front();
            if active_s.is_some() && ch_idx == 0 {
                frames_consumed += 1;
            }

            let mut mixed = match active_s {
                Some(s) => {
                    if self.fade_total > 0 && self.fade_pos < self.fade_total {
                        let t = self.fade_pos as f32 / self.fade_total as f32;
                        let fade_s = self.fading.pop_front().unwrap_or(0.0);
                        self.fade_pos += 1;
                        s * t + fade_s * (1.0 - t)
                    } else {
                        if !self.fading.is_empty() {
                            self.fading.clear();
                        }
                        s
                    }
                }
                None => {
                    if !self.fading.is_empty() {
                        self.fading.pop_front().unwrap_or(0.0)
                    } else {
                        0.0
                    }
                }
            };

            mixed = soft_limit(self.eq.process(ch_idx, mixed) * gain);
            *sample = mixed;

            frame_sum += mixed;
            ch_idx += 1;
            if ch_idx >= channels {
                let mono = frame_sum / channels as f32;
                if self.spectrum_window.len() >= 512 {
                    self.spectrum_window.pop_front();
                }
                self.spectrum_window.push_back(mono);
                frame_sum = 0.0;
                ch_idx = 0;
            }
        }
        self.played_frames += frames_consumed;
    }

    fn compute_spectrum(&self, sample_rate: u32) -> [f32; SPECTRUM_BANDS] {
        let mut bands = [0.0f32; SPECTRUM_BANDS];
        let n = self.spectrum_window.len();
        if n < 64 || self.paused {
            return bands;
        }
        let samples: Vec<f32> = self.spectrum_window.iter().copied().collect();
        let n_f = samples.len() as f32;
        let sr = sample_rate as f32;

        // 24 logarithmic center frequencies from 45 Hz to 14 kHz via Goertzel
        for (i, band) in bands.iter_mut().enumerate() {
            let ratio = i as f32 / (SPECTRUM_BANDS - 1) as f32;
            let freq = 45.0 * (14_000.0 / 45.0f32).powf(ratio);
            let k = (0.5 + (n_f * freq) / sr).floor();
            let omega = (2.0 * std::f32::consts::PI * k) / n_f;
            let coeff = 2.0 * omega.cos();
            let mut q1 = 0.0f32;
            let mut q2 = 0.0f32;
            for (idx, &s) in samples.iter().enumerate() {
                // Hann window
                let w = 0.5
                    * (1.0 - (2.0 * std::f32::consts::PI * idx as f32 / (n_f - 1.0)).cos());
                let q0 = coeff * q1 - q2 + s * w;
                q2 = q1;
                q1 = q0;
            }
            let mag_sq = (q1 * q1 + q2 * q2 - q1 * q2 * coeff).max(0.0);
            let mag = mag_sq.sqrt() / (n_f * 0.25);
            let db = 20.0 * (mag + 1e-6).log10();
            *band = ((db + 48.0) / 48.0).clamp(0.0, 1.0);
        }
        bands
    }
}

struct CpalOutput {
    _stream: Stream,
    sample_rate: u32,
    channels: usize,
}

fn open_cpal_output(
    device_name: Option<&str>,
    mixer: Arc<Mutex<OutputMixerState>>,
) -> anyhow::Result<CpalOutput> {
    let host = cpal::default_host();
    let device: Device = if let Some(target) = device_name {
        host.output_devices()?
            .find(|d| {
                d.description()
                    .map(|desc| desc.name() == target)
                    .unwrap_or(false)
            })
            .or_else(|| host.default_output_device())
            .ok_or_else(|| anyhow::anyhow!("No audio output device available"))?
    } else {
        host.default_output_device()
            .ok_or_else(|| anyhow::anyhow!("No default audio output device available"))?
    };

    let supported = device.default_output_config()?;
    let sample_format = supported.sample_format();
    let config: StreamConfig = supported.into();
    let sample_rate = config.sample_rate;
    let channels = config.channels as usize;

    let err_fn = |err| {
        tracing::error!("Audio output stream error: {err}");
    };

    let stream = match sample_format {
        SampleFormat::F32 => device.build_output_stream(
            config,
            move |data: &mut [f32], _| {
                mixer.lock().fill_f32(data, channels);
            },
            err_fn,
            None,
        )?,
        SampleFormat::I16 => {
            let mut scratch = Vec::new();
            device.build_output_stream(
                config,
                move |data: &mut [i16], _| {
                    scratch.resize(data.len(), 0.0);
                    mixer.lock().fill_f32(&mut scratch, channels);
                    for (dst, &src) in data.iter_mut().zip(scratch.iter()) {
                        *dst = (src.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                    }
                },
                err_fn,
                None,
            )?
        }
        SampleFormat::U16 => {
            let mut scratch = Vec::new();
            device.build_output_stream(
                config,
                move |data: &mut [u16], _| {
                    scratch.resize(data.len(), 0.0);
                    mixer.lock().fill_f32(&mut scratch, channels);
                    for (dst, &src) in data.iter_mut().zip(scratch.iter()) {
                        let norm = (src.clamp(-1.0, 1.0) * 0.5 + 0.5) * u16::MAX as f32;
                        *dst = norm as u16;
                    }
                },
                err_fn,
                None,
            )?
        }
        other => anyhow::bail!("Unsupported sample format: {other:?}"),
    };

    stream.play()?;
    Ok(CpalOutput {
        _stream: stream,
        sample_rate,
        channels,
    })
}

struct ActiveDecoder {
    track: Track,
    stream: StreamInfo,
    buf: SharedStreamBuffer,
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    src_rate: u32,
    src_channels: usize,
    duration_ms: u64,
    phase: f64,
    last_frame: Vec<f32>,
    eof_reached: bool,
}

impl ActiveDecoder {
    fn open(
        track: Track,
        stream: StreamInfo,
        buf: SharedStreamBuffer,
        codecs: &CodecRegistry,
    ) -> anyhow::Result<Self> {
        let (format, decoder, track_id, src_rate, src_channels, duration_ms) =
            open_symphonia_reader(&buf, &stream, codecs, track.duration_secs)?;

        Ok(Self {
            track,
            stream,
            buf,
            format,
            decoder,
            track_id,
            src_rate,
            src_channels,
            duration_ms,
            phase: 0.0,
            last_frame: vec![0.0; src_channels.max(1)],
            eof_reached: false,
        })
    }

    fn seek_ms(&mut self, target_ms: u64, codecs: &CodecRegistry) -> anyhow::Result<u64> {
        let clamped_ms = if self.duration_ms > 0 {
            target_ms.min(self.duration_ms.saturating_sub(250))
        } else {
            target_ms
        };
        let seek_time = Time::from_millis_u64(clamped_ms);

        let seek_res = self.format.seek(
            SeekMode::Accurate,
            SeekTo::Time {
                time: seek_time,
                track_id: Some(self.track_id),
            },
        );

        match seek_res {
            Ok(_) => {
                self.decoder.reset();
                self.eof_reached = false;
                self.phase = 0.0;
                Ok(clamped_ms)
            }
            Err(_) => {
                // Reopen container cleanly and fast-seek or skip packets to target_ms
                let (format, decoder, track_id, src_rate, src_channels, duration_ms) =
                    open_symphonia_reader(
                        &self.buf,
                        &self.stream,
                        codecs,
                        self.track.duration_secs,
                    )?;
                self.format = format;
                self.decoder = decoder;
                self.track_id = track_id;
                self.src_rate = src_rate;
                self.src_channels = src_channels;
                self.duration_ms = duration_ms;
                self.eof_reached = false;
                self.phase = 0.0;

                if self
                    .format
                    .seek(
                        SeekMode::Coarse,
                        SeekTo::Time {
                            time: seek_time,
                            track_id: Some(self.track_id),
                        },
                    )
                    .is_err()
                {
                    let mut decoded_frames = 0u64;
                    let target_frames = (clamped_ms * u64::from(self.src_rate)) / 1000;
                    while decoded_frames < target_frames {
                        match self.format.next_packet() {
                            Ok(Some(pkt)) => {
                                if pkt.track_id != self.track_id {
                                    continue;
                                }
                                if let Ok(buf) = self.decoder.decode(&pkt) {
                                    decoded_frames += buf.frames() as u64;
                                }
                            }
                            _ => {
                                self.eof_reached = true;
                                break;
                            }
                        }
                    }
                }
                self.decoder.reset();
                Ok(clamped_ms)
            }
        }
    }

    fn decode_next_resampled(
        &mut self,
        dst_rate: u32,
        dst_channels: usize,
        scratch_interleaved: &mut Vec<f32>,
        out_resampled: &mut Vec<f32>,
    ) -> anyhow::Result<bool> {
        out_resampled.clear();
        if self.eof_reached {
            return Ok(false);
        }

        loop {
            let pkt = match self.format.next_packet() {
                Ok(Some(pkt)) => pkt,
                Ok(None) => {
                    self.eof_reached = true;
                    return Ok(false);
                }
                Err(symphonia::core::errors::Error::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(symphonia::core::errors::Error::IoError(ref e))
                    if e.kind() == io::ErrorKind::UnexpectedEof =>
                {
                    self.eof_reached = true;
                    return Ok(false);
                }
                Err(e) => return Err(e.into()),
            };

            if pkt.track_id != self.track_id {
                continue;
            }

            let decoded = match self.decoder.decode(&pkt) {
                Ok(buf) => buf,
                Err(symphonia::core::errors::Error::DecodeError(_)) => continue,
                Err(e) => return Err(e.into()),
            };

            let frames = decoded.frames();
            if frames == 0 {
                continue;
            }

            scratch_interleaved.clear();
            decoded.copy_to_vec_interleaved::<f32>(scratch_interleaved);

            resample_and_remap(
                scratch_interleaved,
                self.src_channels,
                self.src_rate,
                dst_channels,
                dst_rate,
                &mut self.phase,
                &mut self.last_frame,
                out_resampled,
            );
            return Ok(true);
        }
    }
}

fn open_symphonia_reader(
    buf: &SharedStreamBuffer,
    stream: &StreamInfo,
    codecs: &CodecRegistry,
    fallback_secs: Option<u32>,
) -> anyhow::Result<(
    Box<dyn FormatReader>,
    Box<dyn AudioDecoder>,
    u32,
    u32,
    usize,
    u64,
)> {
    let source = BufferedMediaSource::new(buf.clone());
    let mss = MediaSourceStream::new(Box::new(source), Default::default());
    let mut hint = Hint::new();
    hint.with_extension(&stream.container_ext);

    let format = symphonia::default::get_probe().probe(
        &hint,
        mss,
        FormatOptions::default(),
        MetadataOptions::default(),
    )?;

    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| anyhow::anyhow!("No audio track in stream"))?;
    let track_id = track.id;
    let audio_params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or_else(|| anyhow::anyhow!("Missing audio codec parameters"))?
        .clone();

    let src_rate = audio_params.sample_rate.unwrap_or(48_000);
    let src_channels = audio_params.channels.as_ref().map(|c| c.count()).unwrap_or(2);
    let duration_ms = match (track.num_frames, track.time_base) {
        (Some(nf), Some(tb)) => {
            if let Some(t) = tb.calc_time(symphonia::core::units::Timestamp::from(nf as i64)) {
                let ms = t.as_millis().max(0) as u64;
                if ms > 0 {
                    ms
                } else {
                    stream
                        .duration_ms
                        .unwrap_or_else(|| u64::from(fallback_secs.unwrap_or(0)) * 1000)
                }
            } else {
                stream
                    .duration_ms
                    .unwrap_or_else(|| u64::from(fallback_secs.unwrap_or(0)) * 1000)
            }
        }
        _ => stream
            .duration_ms
            .unwrap_or_else(|| u64::from(fallback_secs.unwrap_or(0)) * 1000),
    };

    let decoder = codecs.make_audio_decoder(&audio_params, &AudioDecoderOptions::default())?;
    Ok((format, decoder, track_id, src_rate, src_channels, duration_ms))
}

#[allow(clippy::too_many_arguments)]
fn resample_and_remap(
    input: &[f32],
    src_ch: usize,
    src_rate: u32,
    dst_ch: usize,
    dst_rate: u32,
    phase: &mut f64,
    last_frame: &mut Vec<f32>,
    out: &mut Vec<f32>,
) {
    if src_ch == 0 || dst_ch == 0 || input.is_empty() {
        return;
    }
    let in_frames = input.len() / src_ch;
    if in_frames == 0 {
        return;
    }

    if src_rate == dst_rate && src_ch == dst_ch {
        out.extend_from_slice(input);
        let tail = &input[(in_frames - 1) * src_ch..in_frames * src_ch];
        last_frame.resize(src_ch, 0.0);
        last_frame.copy_from_slice(tail);
        return;
    }

    let step = f64::from(src_rate) / f64::from(dst_rate);
    let mut pos = *phase;

    while pos < in_frames as f64 {
        let idx = pos.floor() as isize;
        let frac = (pos - idx as f64) as f32;

        let sample_at = |frame_idx: isize, ch: usize| -> f32 {
            if frame_idx < 0 {
                last_frame.get(ch).copied().unwrap_or(0.0)
            } else {
                let fi = (frame_idx as usize).min(in_frames - 1);
                input[fi * src_ch + ch.min(src_ch - 1)]
            }
        };

        for ch in 0..dst_ch {
            let s0 = if src_ch == 1 {
                sample_at(idx, 0)
            } else {
                sample_at(idx, ch.min(src_ch - 1))
            };
            let s1 = if src_ch == 1 {
                sample_at(idx + 1, 0)
            } else {
                sample_at(idx + 1, ch.min(src_ch - 1))
            };
            out.push(s0 + (s1 - s0) * frac);
        }
        pos += step;
    }

    *phase = pos - in_frames as f64;
    let tail = &input[(in_frames - 1) * src_ch..in_frames * src_ch];
    last_frame.resize(src_ch, 0.0);
    last_frame.copy_from_slice(tail);
}

fn run_audio_engine(
    mut cmd_rx: mpsc::UnboundedReceiver<AudioCommand>,
    evt_tx: mpsc::UnboundedSender<AudioEvent>,
    rt: tokio::runtime::Handle,
) {
    let mut codecs = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut codecs);
    codecs.register_audio_decoder_at_tier::<OpusDecoder>(Tier::Fallback);

    let mixer = Arc::new(Mutex::new(OutputMixerState::new()));
    let mut selected_device: Option<String> = None;
    let mut output = open_cpal_output(None, mixer.clone()).ok();
    if let Some(o) = output.as_ref() {
        mixer.lock().eq.set_sample_rate(o.sample_rate);
    }
    let _ = evt_tx.send(AudioEvent::DevicesUpdated(list_output_devices()));

    if output.is_none() {
        let _ = evt_tx.send(AudioEvent::Error(
            "Could not initialize audio output device".to_string(),
        ));
    }

    let mut active: Option<ActiveDecoder> = None;
    let mut crossfade_secs: u8 = 0;
    let mut scratch_interleaved: Vec<f32> = Vec::with_capacity(8192);
    let mut scratch_resampled: Vec<f32> = Vec::with_capacity(8192);
    let mut base_position_ms: u64 = 0;
    let mut last_progress_tick = Instant::now();
    let finished_sent = Arc::new(AtomicBool::new(false));

    loop {
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                AudioCommand::Shutdown => {
                    if let Some(prev) = active.take() {
                        prev.buf.cancel();
                    }
                    return;
                }
                AudioCommand::RefreshDevices => {
                    let _ = evt_tx.send(AudioEvent::DevicesUpdated(list_output_devices()));
                }
                AudioCommand::SetVolume(vol) => {
                    mixer.lock().volume = vol.clamp(0.0, 1.0);
                }
                AudioCommand::SetMuted(muted) => {
                    mixer.lock().muted = muted;
                }
                AudioCommand::SetNormalization(norm) => {
                    mixer.lock().normalize = norm;
                }
                AudioCommand::SetCrossfadeSecs(secs) => {
                    crossfade_secs = secs.min(10);
                }
                AudioCommand::SetEq { enabled, gains } => {
                    mixer.lock().eq.configure(enabled, gains);
                }
                AudioCommand::SetOutputDevice(dev_name) => {
                    selected_device = dev_name;
                    match open_cpal_output(selected_device.as_deref(), mixer.clone()) {
                        Ok(new_out) => {
                            mixer.lock().eq.set_sample_rate(new_out.sample_rate);
                            output = Some(new_out);
                        }
                        Err(e) => {
                            let _ = evt_tx.send(AudioEvent::Error(format!(
                                "Output device switch failed: {e}"
                            )));
                        }
                    }
                }
                AudioCommand::Pause => {
                    mixer.lock().paused = true;
                    if let Some(dec) = &active {
                        let _ = evt_tx.send(AudioEvent::StateChanged {
                            status: PlaybackStatus::Paused,
                            track_id: Some(dec.track.id.clone()),
                            codec_label: Some(dec.stream.codec_label.clone()),
                        });
                    }
                }
                AudioCommand::Resume => {
                    if active.is_some() {
                        mixer.lock().paused = false;
                        if let Some(dec) = &active {
                            let _ = evt_tx.send(AudioEvent::StateChanged {
                                status: PlaybackStatus::Playing,
                                track_id: Some(dec.track.id.clone()),
                                codec_label: Some(dec.stream.codec_label.clone()),
                            });
                        }
                    }
                }
                AudioCommand::Stop => {
                    if let Some(prev) = active.take() {
                        prev.buf.cancel();
                    }
                    {
                        let mut m = mixer.lock();
                        m.active.clear();
                        m.fading.clear();
                        m.paused = true;
                        m.played_frames = 0;
                    }
                    base_position_ms = 0;
                    let _ = evt_tx.send(AudioEvent::StateChanged {
                        status: PlaybackStatus::Stopped,
                        track_id: None,
                        codec_label: None,
                    });
                }
                AudioCommand::SeekMs(ms) => {
                    if let Some(dec) = active.as_mut() {
                        match dec.seek_ms(ms, &codecs) {
                            Ok(actual_ms) => {
                                base_position_ms = actual_ms;
                                let mut m = mixer.lock();
                                m.active.clear();
                                m.played_frames = 0;
                                finished_sent.store(false, Ordering::Relaxed);
                            }
                            Err(e) => {
                                let _ = evt_tx.send(AudioEvent::Error(format!("Seek failed: {e}")));
                            }
                        }
                    }
                }
                AudioCommand::PlayStream {
                    track,
                    stream,
                    cache_path,
                } => {
                    if output.is_none() {
                        match open_cpal_output(selected_device.as_deref(), mixer.clone()) {
                            Ok(out) => output = Some(out),
                            Err(e) => {
                                tracing::error!("Failed to open audio output: {e}");
                                let _ = evt_tx.send(AudioEvent::Error(format!(
                                    "Failed to open audio output device: {e}"
                                )));
                            }
                        }
                    }

                    if let Some(prev) = active.take() {
                        prev.buf.cancel();
                    }

                    let _ = evt_tx.send(AudioEvent::StateChanged {
                        status: PlaybackStatus::Loading,
                        track_id: Some(track.id.clone()),
                        codec_label: Some(stream.codec_label.clone()),
                    });

                    // Check disk cache first
                    let disk_hit = cache_path.as_ref().and_then(|p| {
                        let data = std::fs::read(p).ok()?;
                        if stream.content_length == 0 || data.len() as u64 == stream.content_length
                        {
                            Some(data)
                        } else {
                            None
                        }
                    });

                    let buf = if let Some(bytes) = disk_hit {
                        SharedStreamBuffer::from_bytes(bytes)
                    } else {
                        let b = SharedStreamBuffer::new_streaming(stream.content_length as usize);
                        spawn_chunk_downloader(&rt, b.clone(), stream.clone(), cache_path);
                        b
                    };

                    // Compute gain from loudness_db if available (0 dB reference = YouTube -14 LUFS)
                    let track_gain = match stream.loudness_db {
                        Some(ldb) => 10.0f32.powf((-ldb).clamp(-14.0, 6.0) / 20.0),
                        None => 1.0,
                    };

                    {
                        let mut m = mixer.lock();
                        if crossfade_secs > 0 && !m.active.is_empty() && !m.paused {
                            let sr = output.as_ref().map(|o| o.sample_rate).unwrap_or(48_000);
                            let ch = output.as_ref().map(|o| o.channels).unwrap_or(2);
                            m.fading = std::mem::take(&mut m.active);
                            m.fade_pos = 0;
                            let requested = usize::from(crossfade_secs) * sr as usize * ch;
                            m.fade_total = requested.min(m.fading.len()).max(1);
                        } else {
                            m.active.clear();
                            m.fading.clear();
                            m.fade_total = 0;
                        }
                        m.played_frames = 0;
                        m.track_gain = track_gain;
                    }

                    match ActiveDecoder::open(track.clone(), stream.clone(), buf.clone(), &codecs) {
                        Ok(dec) => {
                            base_position_ms = 0;
                            finished_sent.store(false, Ordering::Relaxed);
                            mixer.lock().paused = false;
                            let _ = evt_tx.send(AudioEvent::StateChanged {
                                status: PlaybackStatus::Playing,
                                track_id: Some(dec.track.id.clone()),
                                codec_label: Some(dec.stream.codec_label.clone()),
                            });
                            active = Some(dec);
                        }
                        Err(e) => {
                            buf.cancel();
                            mixer.lock().paused = true;
                            let _ = evt_tx.send(AudioEvent::Error(format!(
                                "Failed to open audio stream: {e}"
                            )));
                            let _ = evt_tx.send(AudioEvent::StateChanged {
                                status: PlaybackStatus::Stopped,
                                track_id: None,
                                codec_label: None,
                            });
                        }
                    }
                }
            }
        }

        let (dst_rate, dst_channels) = output
            .as_ref()
            .map(|o| (o.sample_rate, o.channels))
            .unwrap_or((48_000, 2));

        let mut did_decode = false;
        if let Some(dec) = active.as_mut() {
            let (is_paused, queued_samples) = {
                let m = mixer.lock();
                (m.paused, m.active.len())
            };

            let target_buffer_samples = if crossfade_secs > 0 {
                (usize::from(crossfade_secs) + 1) * dst_rate as usize * dst_channels
            } else {
                (dst_rate as usize / 2) * dst_channels
            };
            if !is_paused && !dec.eof_reached && queued_samples < target_buffer_samples {
                match dec.decode_next_resampled(
                    dst_rate,
                    dst_channels,
                    &mut scratch_interleaved,
                    &mut scratch_resampled,
                ) {
                    Ok(true) => {
                        mixer.lock().active.extend(scratch_resampled.iter().copied());
                        did_decode = true;
                    }
                    Ok(false) => {}
                    Err(e) => {
                        let _ = evt_tx.send(AudioEvent::Error(format!("Decode error: {e}")));
                        dec.eof_reached = true;
                    }
                }
            }

            if dec.eof_reached && !finished_sent.load(Ordering::Relaxed) {
                let remaining = mixer.lock().active.len();
                let trigger_samples = if crossfade_secs > 0 {
                    usize::from(crossfade_secs) * dst_rate as usize * dst_channels
                } else {
                    0
                };
                if remaining <= trigger_samples {
                    finished_sent.store(true, Ordering::Relaxed);
                    let tid = dec.track.id.clone();
                    let _ = evt_tx.send(AudioEvent::TrackFinished(tid));
                }
            }

            if last_progress_tick.elapsed() >= Duration::from_millis(60) {
                last_progress_tick = Instant::now();
                let (played_frames, spectrum) = {
                    let m = mixer.lock();
                    (m.played_frames, m.compute_spectrum(dst_rate))
                };
                let elapsed_ms = (played_frames * 1000) / u64::from(dst_rate.max(1));
                let position_ms = base_position_ms + elapsed_ms;
                let buffered_ratio = dec.buf.buffered_ratio();
                let _ = evt_tx.send(AudioEvent::Progress {
                    track_id: dec.track.id.clone(),
                    position_ms: position_ms.min(dec.duration_ms.max(position_ms)),
                    duration_ms: dec.duration_ms,
                    buffered_ratio,
                    spectrum,
                });
            }
        }

        if !did_decode {
            thread::sleep(Duration::from_millis(12));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equalizer_bypasses_when_disabled_or_flat() {
        let mut eq = EqualizerBank::new();
        eq.configure(false, [6.0; EQ_BANDS]);
        assert!((eq.process(0, 0.42) - 0.42).abs() < 1e-6);

        eq.configure(true, [0.0; EQ_BANDS]);
        assert!((eq.process(0, -0.35) - (-0.35)).abs() < 1e-6);
    }

    #[test]
    fn equalizer_boosts_low_frequency_sine_wave() {
        let mut eq = EqualizerBank::new();
        eq.set_sample_rate(48_000);
        let mut gains = [0.0; EQ_BANDS];
        gains[0] = 6.0;
        gains[1] = 6.0;
        eq.configure(true, gains);

        let freq = 60.0_f32;
        let mut in_energy = 0.0_f32;
        let mut out_energy = 0.0_f32;
        for n in 0..4800 {
            let x = (2.0 * std::f32::consts::PI * freq * n as f32 / 48_000.0).sin() * 0.25;
            let y = eq.process(0, x);
            if n >= 2400 {
                in_energy += x * x;
                out_energy += y * y;
            }
        }
        assert!(out_energy > in_energy * 1.3);
    }

    #[test]
    fn soft_limit_is_continuous_and_bounded() {
        assert!((soft_limit(0.84) - 0.84).abs() < 1e-6);
        let below = soft_limit(0.8499);
        let above = soft_limit(0.8501);
        assert!((above - below).abs() < 0.001);
        assert!(soft_limit(3.0) < 1.0);
        assert!(soft_limit(-3.0) > -1.0);
    }
}
