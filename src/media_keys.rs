use crate::audio::PlaybackStatus;
use crate::model::Track;
use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig};
use std::ffi::c_void;
use std::path::Path;
use std::time::Duration;
use tokio::sync::mpsc;

pub struct SystemMediaControls {
    controls: Option<MediaControls>,
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    tx: mpsc::UnboundedSender<MediaControlEvent>,
}

impl SystemMediaControls {
    pub fn new() -> (Self, mpsc::UnboundedReceiver<MediaControlEvent>) {
        let (tx, rx) = mpsc::unbounded_channel();

        #[cfg(not(target_os = "windows"))]
        let controls = Self::build_controls(None, tx.clone());
        #[cfg(target_os = "windows")]
        let controls = None;

        (Self { controls, tx }, rx)
    }

    #[cfg(target_os = "windows")]
    pub fn init_with_hwnd(&mut self, hwnd: *mut c_void) {
        if self.controls.is_none() {
            self.controls = Self::build_controls(Some(hwnd), self.tx.clone());
        }
    }

    #[cfg(not(target_os = "windows"))]
    #[allow(dead_code)]
    pub fn init_with_hwnd(&mut self, _hwnd: *mut c_void) {}

    fn build_controls(
        hwnd: Option<*mut c_void>,
        tx: mpsc::UnboundedSender<MediaControlEvent>,
    ) -> Option<MediaControls> {
        let config = PlatformConfig {
            dbus_name: "org.mpris.MediaPlayer2.tuner",
            display_name: "Tuner",
            hwnd,
        };
        let mut controls = MediaControls::new(config).ok()?;
        controls
            .attach(move |event| {
                let _ = tx.send(event);
            })
            .ok()?;
        Some(controls)
    }

    pub fn update_metadata(&mut self, track: Option<&Track>, cover_path: Option<&Path>) {
        let Some(controls) = self.controls.as_mut() else {
            return;
        };
        match track {
            Some(t) => {
                let artist_line = t.artist_line();
                let album_name = t.album.as_ref().map(|a| a.name.as_str());
                let cover_uri = cover_path.and_then(|p| {
                    if p.exists() {
                        let normalized = p.to_string_lossy().replace('\\', "/");
                        if normalized.starts_with('/') {
                            Some(format!("file://{normalized}"))
                        } else {
                            Some(format!("file:///{normalized}"))
                        }
                    } else {
                        None
                    }
                });
                let duration = t.duration_secs.map(|s| Duration::from_secs(u64::from(s)));
                let meta = MediaMetadata {
                    title: Some(t.title.as_str()),
                    album: album_name,
                    artist: Some(artist_line.as_str()),
                    cover_url: cover_uri.as_deref(),
                    duration,
                };
                let _ = controls.set_metadata(meta);
            }
            None => {
                let _ = controls.set_metadata(MediaMetadata::default());
            }
        }
    }

    pub fn update_playback(&mut self, status: PlaybackStatus, position_ms: u64) {
        let Some(controls) = self.controls.as_mut() else {
            return;
        };
        let pos = Some(MediaPosition(Duration::from_millis(position_ms)));
        let state = match status {
            PlaybackStatus::Stopped => MediaPlayback::Stopped,
            PlaybackStatus::Paused | PlaybackStatus::Loading => {
                MediaPlayback::Paused { progress: pos }
            }
            PlaybackStatus::Playing => MediaPlayback::Playing { progress: pos },
        };
        let _ = controls.set_playback(state);
    }

    pub fn set_volume(&mut self, volume: f32) {
        let Some(_controls) = self.controls.as_mut() else {
            return;
        };
        #[cfg(target_os = "linux")]
        {
            let _ = _controls.set_volume(f64::from(volume.clamp(0.0, 1.0)));
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = volume;
        }
    }
}
