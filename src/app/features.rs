//! App logic of features that mostly stand on their own: background playback, session
//! restore, prefetching, account sync, downloads, the sleep timer, lyrics extras,
//! Last.fm and the first-start guide.

use super::*;
use crate::desktop;
use crate::lastfm::{self, ApiAccount, Scrobble};
use crate::model::{LyricsExtraMode, StreamInfo};
use crate::session::SavedSession;
use crate::translate::{self, LyricsExtras};
use std::time::{Duration, Instant};

pub const WELCOME_PAGES: usize = 3;

#[derive(Debug, Clone)]
pub enum FeatureMsg {
    Shell(ShellEvent),
    CloseRequested(window::Id),
    Focus(window::Id, bool),
    SetToggle(ToggleKey, bool),

    Rated { track_id: String, liked: bool, result: Result<(), String> },
    AccountPlaylistsLoaded { track_id: String, result: Result<Vec<(String, String)>, String> },
    AddToAccountPlaylist { id: String, title: String, track: Track },
    AddedToAccountPlaylist { title: String, result: Result<(), String> },

    PrefetchResolved { track_id: String, result: Result<StreamInfo, String> },
    RecommendationsReady { queue_gen: u64, result: Result<Vec<Track>, String> },

    Download(Vec<Track>),
    Downloaded {
        seq: u64,
        track: Track,
        result: Result<(std::path::PathBuf, StreamInfo), String>,
    },
    RemoveDownload(String),
    CancelDownloads,
    ListenOffline,
    Reconnect,

    SetSleepTimer(SleepChoice),

    SetLyricsExtras(LyricsExtraMode),
    SetLyricsLanguage(String),
    ExtrasLoaded { track_id: String, lang: String, result: Result<LyricsExtras, String> },

    LastFmKeyChanged(String),
    LastFmSecretChanged(String),
    LastFmConnect,
    LastFmToken(Result<String, String>),
    LastFmFinish,
    LastFmLoggedIn(Result<(String, String), String>),
    LastFmDisconnect,
    ScrobblesSent(usize, Result<(), String>),

    WelcomePage(usize),
    WelcomeDone,
}

impl From<FeatureMsg> for Message {
    fn from(msg: FeatureMsg) -> Self {
        Message::Feature(msg)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SleepChoice {
    #[default]
    Off,
    Minutes(u16),
    EndOfTrack,
}

impl SleepChoice {
    pub const ALL: [Self; 7] = [
        Self::Off,
        Self::EndOfTrack,
        Self::Minutes(15),
        Self::Minutes(30),
        Self::Minutes(45),
        Self::Minutes(60),
        Self::Minutes(90),
    ];
}

impl std::fmt::Display for SleepChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Off => f.write_str("Off"),
            Self::EndOfTrack => f.write_str("End of this song"),
            Self::Minutes(m) => write!(f, "{m} minutes"),
        }
    }
}

/// The stream of the track that plays next, looked up ahead of time.
struct Prefetch {
    track_id: String,
    quality: AudioQuality,
    stream: Option<StreamInfo>,
    started: Instant,
    /// Whether the audio is being saved to the cache, or already was.
    stored: bool,
    /// Aborts the work when the next track changes.
    task: Option<iced::task::Handle>,
}

#[derive(Default)]
pub struct Features {
    shell_tx: Option<mpsc::UnboundedSender<ShellEvent>>,
    pub shell_rx: Arc<Mutex<Option<mpsc::UnboundedReceiver<ShellEvent>>>>,
    tray: Option<Tray>,
    tray_failed: bool,
    window_hidden: bool,
    focused: HashSet<window::Id>,
    ticks: u64,
    saved_session: Option<SavedSession>,
    /// Where to continue the restored track once the user presses play.
    pub resume_ms: Option<u64>,
    /// Position to seek to as soon as the current track's stream is ready.
    pub pending_seek_ms: Option<u64>,

    prefetch: Option<Prefetch>,
    /// Queue (generation and length) that recommendations were requested for.
    recommended_for: Option<(u64, usize)>,

    /// The account's own playlists for the "Add to playlist" dialog; `None` while loading.
    pub account_playlists: Option<Vec<(String, String)>>,

    pub download_queue: std::collections::VecDeque<Track>,
    pub downloading: Option<Track>,
    download_seq: u64,
    /// Aborts the running download when dropped.
    download_task: Option<iced::task::Handle>,
    download_failures: usize,
    /// Listening to downloads without having signed in.
    pub offline: bool,

    pub sleep_choice: SleepChoice,
    sleep_at: Option<Instant>,

    pub lyrics_extras: Option<LyricsExtras>,
    pub lyrics_extras_loading: bool,

    pub lastfm_token: Option<String>,
    pub lastfm_busy: bool,
    pub heard_ms: u64,
    pub started_at: i64,
    scrobbled: bool,
    scrobbles: Vec<Scrobble>,
    sending_scrobbles: bool,

    pub welcome_page: usize,
}

impl TunerApp {
    /// Runs once at the end of `boot`.
    pub(super) fn boot_features(&mut self) -> Task<Message> {
        let (tx, rx) = mpsc::unbounded_channel();
        self.features.shell_rx = Arc::new(Mutex::new(Some(rx)));
        self.features.shell_tx = Some(tx.clone());
        crate::instance::listen(move || {
            let _ = tx.send(ShellEvent::Show);
        });
        self.features.window_hidden = starts_hidden();
        self.features.scrobbles =
            crate::storage::read_json(&self.paths.scrobbles_file()).unwrap_or_default();
        if self.settings.start_with_system {
            // The program may have moved since, e.g. by switching to an installer.
            if let Err(e) = desktop::set_autostart(true) {
                tracing::warn!("Could not update the autostart entry: {e:#}");
            }
        }
        self.restore_session()
    }

    fn restore_session(&mut self) -> Task<Message> {
        let saved = crate::storage::read_json::<SavedSession>(&self.paths.session_file());
        let Some(s) = saved.and_then(SavedSession::validated) else {
            return Task::none();
        };
        let track = s.queue[s.queue_index.unwrap_or(0)].clone();
        self.features.saved_session = Some(s.clone());
        self.queue = s.queue;
        self.queue_index = s.queue_index;
        self.repeat_mode = s.repeat_mode;
        self.queue_origin = QueueOrigin { playlist_id: s.playlist_id, seeds: s.seeds };
        self.shuffle_enabled = s.shuffle_enabled;
        self.shuffle_order = s.shuffle_order;
        self.duration_ms = u64::from(track.duration_secs.unwrap_or(0)) * 1000;
        self.set_resume_position(s.position_ms);
        self.lyrics = load_cached_lyrics(&self.paths, &track.id);
        self.current_track = Some(track.clone());
        let covers = self.preload_track_cover(&track);
        Task::batch([covers, self.refresh_cover_colors(), self.load_lyrics_extras()])
    }

    pub(super) fn set_resume_position(&mut self, ms: u64) {
        self.position_ms = ms;
        self.smooth_position_ms = ms as f64;
        self.features.resume_ms = Some(ms);
    }

    pub(super) fn save_session(&mut self) {
        let session = SavedSession {
            queue: self.queue.clone(),
            queue_index: self.queue_index,
            shuffle_enabled: self.shuffle_enabled,
            shuffle_order: self.shuffle_order.clone(),
            repeat_mode: self.repeat_mode,
            position_ms: self.position_ms,
            playlist_id: self.queue_origin.playlist_id.clone(),
            seeds: self.queue_origin.seeds.clone(),
        };
        if self.features.saved_session.as_ref() == Some(&session) {
            return;
        }
        match crate::storage::write_json_atomic(&self.paths.session_file(), &session) {
            Ok(()) => self.features.saved_session = Some(session),
            Err(e) => tracing::warn!("Could not save the queue: {e}"),
        }
    }

    pub(super) fn tick_features(&mut self) -> Task<Message> {
        self.features.ticks += 1;
        self.sync_tray();
        if self.features.ticks.is_multiple_of(10) {
            self.save_session();
        }
        if self.features.sleep_at.is_some_and(|at| Instant::now() >= at) {
            self.set_sleep_timer(SleepChoice::Off);
            self.audio.send(AudioCommand::Pause);
            self.show_toast("Sleep timer: playback paused", ToastKind::Info);
        }
        if self.features.ticks.is_multiple_of(60) {
            return self.send_scrobbles();
        }
        Task::none()
    }

    // ---- Window and tray

    fn sync_tray(&mut self) {
        let wanted = self.settings.close_to_background || self.main_window_is_away();
        if !wanted {
            self.features.tray = None;
            self.features.tray_failed = false;
        } else if self.features.tray.is_none() && !self.features.tray_failed {
            self.features.tray = self.features.shell_tx.clone().and_then(Tray::new);
            self.features.tray_failed = self.features.tray.is_none();
            self.sync_tray_title();
        }
    }

    pub(super) fn sync_tray_title(&self) {
        if let Some(tray) = &self.features.tray {
            tray.set_title(match &self.current_track {
                Some(t) => format!("{} · {}", t.title, t.artist_line()),
                None => "Tuner".to_string(),
            });
        }
    }

    fn main_window_is_away(&self) -> bool {
        self.features.window_hidden || self.main_window_id.is_none()
    }

    pub(super) fn show_main_window(&mut self) -> Task<Message> {
        let was_hidden = std::mem::take(&mut self.features.window_hidden);
        let Some(id) = self.main_window_id else {
            let (id, task) = window::open(crate::main_window_settings());
            self.main_window_id = Some(id);
            return task.map(Message::WindowOpened);
        };
        let reveal = if was_hidden {
            window::set_mode(id, window::Mode::Windowed)
        } else {
            window::minimize(id, false)
        };
        reveal.chain(window::gain_focus(id))
    }

    /// The user closed the main window: keep playing in the background or quit.
    pub(super) fn close_main_window(&mut self) -> Task<Message> {
        if !self.settings.close_to_background {
            return self.quit();
        }
        self.flush_pending_saves(true);
        let hint = if self.settings.background_hint_shown {
            Task::none()
        } else {
            self.settings.background_hint_shown = true;
            self.save_settings_now();
            background(|| {
                desktop::notify(
                    "Tuner is still running",
                    "Open Tuner again to get its window back. You can change this in its settings.",
                    None,
                )
            })
        };
        // Wayland cannot hide windows, so on Linux it is closed and opened anew. Windows
        // needs it to stay, because the media keys are bound to it.
        let task = if cfg!(target_os = "linux") {
            self.main_window_id.take().map_or_else(Task::none, window::close)
        } else {
            self.features.window_hidden = true;
            self.main_window_id
                .map_or_else(Task::none, |id| window::set_mode(id, window::Mode::Hidden))
        };
        self.sync_tray();
        Task::batch([task, hint])
    }

    pub(super) fn quit(&mut self) -> Task<Message> {
        self.flush_pending_saves(true);
        iced::exit()
    }

    // ---- Playing the next track without delay

    /// Called for every progress report of the current track.
    pub(super) fn track_progress(&mut self) -> Task<Message> {
        Task::batch([self.prepare_next_track(), self.scrobble_if_heard()])
    }

    fn prepare_next_track(&mut self) -> Task<Message> {
        if self.position_ms < 5_000
            || self.duration_ms == 0
            || self.repeat_mode == RepeatMode::One
            || self.features.sleep_choice == SleepChoice::EndOfTrack
        {
            return Task::none();
        }
        let remaining_ms = self.duration_ms.saturating_sub(self.position_ms);
        let Some(backend) = self.backend.clone() else {
            return Task::none();
        };
        let Some(next) = self.next_queue_index(false) else {
            let queue = (self.queue_gen, self.queue.len());
            if !self.settings.autoplay_radio
                || remaining_ms > 45_000
                || self.features.recommended_for == Some(queue)
            {
                return Task::none();
            }
            self.features.recommended_for = Some(queue);
            let queue_gen = self.queue_gen;
            return self.recommend(backend, move |result| {
                FeatureMsg::RecommendationsReady { queue_gen, result }.into()
            });
        };
        let next_track = self.queue[next].clone();
        let id = next_track.id.clone();
        if self.downloads.contains(&id) {
            return Task::none();
        }
        let quality = self.settings.audio_quality;
        match &mut self.features.prefetch {
            Some(p) if p.track_id == id && p.quality == quality => {
                let Some(stream) = p.stream.clone().filter(|_| !p.stored && remaining_ms < 60_000)
                else {
                    return Task::none();
                };
                p.stored = true;
                let path = self.paths.audio_path(&id, stream.itag, &stream.container_ext);
                if self.settings.max_audio_cache_mb == 0 || path.exists() {
                    return Task::none();
                }
                let (task, handle) = Task::perform(
                    async move {
                        if let Err(e) = crate::audio::download_stream(&stream, &path).await {
                            tracing::info!("Could not load the next track early: {e}");
                        }
                    },
                    |()| Message::Noop,
                )
                .abortable();
                p.task = Some(handle.abort_on_drop());
                task
            }
            slot => {
                let track_id = id.clone();
                let (task, handle) = Task::perform(
                    async move { backend.resolve_stream(&id, quality).await.map_err(|e| e.to_string()) },
                    move |result| {
                        FeatureMsg::PrefetchResolved { track_id: track_id.clone(), result }.into()
                    },
                )
                .abortable();
                *slot = Some(Prefetch {
                    track_id: next_track.id.clone(),
                    quality,
                    stream: None,
                    started: Instant::now(),
                    stored: false,
                    task: Some(handle.abort_on_drop()),
                });
                Task::batch([task, self.preload_track_cover(&next_track)])
            }
        }
    }

    /// The stream of a track if it is known without asking YouTube.
    pub(super) fn ready_stream(&mut self, track_id: &str) -> Option<StreamInfo> {
        if let Some((_, stream)) = self.downloads.get(track_id) {
            return Some(stream);
        }
        let quality = self.settings.audio_quality;
        self.features
            .prefetch
            .take_if(|p| p.track_id == track_id)
            // Stream links expire after a few hours.
            .filter(|p| p.quality == quality && p.started.elapsed() < Duration::from_secs(3 * 3600))
            .and_then(|p| p.stream)
    }

    // ---- Things to do when a track starts

    pub(super) fn track_started(&mut self, track: &Track) -> Task<Message> {
        self.reset_scrobble();
        self.sync_tray_title();
        let mut tasks = vec![self.announce_now_playing()];
        if self.settings.notify_track_change && self.features.focused.is_empty() {
            let track = track.clone();
            let cover = track
                .thumbnail_url
                .as_deref()
                .map(|url| self.paths.cover_path(url))
                .filter(|path| path.exists());
            tasks.push(background(move || {
                desktop::notify(&track.title, &track.artist_line(), cover)
            }));
        }
        Task::batch(tasks)
    }

    /// Handles the end of a track for the sleep timer. True if playback should stop.
    pub(super) fn sleep_after_track(&mut self) -> bool {
        if self.features.sleep_choice != SleepChoice::EndOfTrack {
            return false;
        }
        self.set_sleep_timer(SleepChoice::Off);
        self.audio.send(AudioCommand::FinishQueue);
        self.show_toast("Sleep timer: playback stopped", ToastKind::Info);
        true
    }

    fn set_sleep_timer(&mut self, choice: SleepChoice) {
        self.features.sleep_choice = choice;
        self.features.sleep_at = match choice {
            SleepChoice::Minutes(m) => Some(Instant::now() + Duration::from_secs(u64::from(m) * 60)),
            SleepChoice::Off | SleepChoice::EndOfTrack => None,
        };
    }

    /// Whole minutes until the sleep timer pauses playback.
    pub fn sleep_minutes_left(&self) -> Option<u64> {
        let left = self.features.sleep_at?.saturating_duration_since(Instant::now());
        Some(left.as_secs().div_ceil(60))
    }

    // ---- Likes and playlists in the account

    pub fn is_liked(&self, track_id: &str) -> bool {
        self.library.is_liked(track_id)
            || self
                .ytm_account_lib
                .as_ref()
                .is_some_and(|lib| lib.liked_tracks.iter().any(|t| t.id == track_id))
    }

    pub(super) fn set_liked(&mut self, track: &Track, liked: bool) -> Task<Message> {
        if self.library.is_liked(&track.id) != liked {
            self.library.toggle_like(track.clone());
            let _ = save_library(&self.paths, &self.library);
        }
        if !self.settings.sync_likes || self.features.offline {
            return Task::none();
        }
        if let Some(lib) = &mut self.ytm_account_lib {
            lib.liked_tracks.retain(|t| t.id != track.id);
            if liked {
                lib.liked_tracks.insert(0, track.clone());
            }
        }
        let Some(backend) = self.backend.clone() else {
            return Task::none();
        };
        let track_id = track.id.clone();
        Task::perform(
            async move {
                let result = backend.rate_track(&track_id, liked).await.map_err(|e| e.to_string());
                (track_id, result)
            },
            move |(track_id, result)| FeatureMsg::Rated { track_id, liked, result }.into(),
        )
    }

    pub(super) fn load_account_playlists(&mut self, track_id: &str) -> Task<Message> {
        self.features.account_playlists = None;
        let Some(backend) = self.backend.clone().filter(|_| !self.features.offline) else {
            self.features.account_playlists = Some(Vec::new());
            return Task::none();
        };
        let track_id = track_id.to_string();
        Task::perform(
            async move {
                let result = backend.own_playlists(&track_id).await.map_err(|e| e.to_string());
                (track_id, result)
            },
            |(track_id, result)| FeatureMsg::AccountPlaylistsLoaded { track_id, result }.into(),
        )
    }

    // ---- Downloads

    fn start_next_download(&mut self) -> Task<Message> {
        if self.features.downloading.is_some() {
            return Task::none();
        }
        let Some(track) = self.features.download_queue.pop_front() else {
            let failed = std::mem::take(&mut self.features.download_failures);
            match failed {
                0 => self.show_toast("Downloads finished", ToastKind::Info),
                1 => self.show_toast("1 song could not be downloaded", ToastKind::Error),
                n => self.show_toast(format!("{n} songs could not be downloaded"), ToastKind::Error),
            }
            return Task::none();
        };
        let Some(backend) = self.backend.clone() else {
            self.features.download_queue.clear();
            self.show_toast("Connect to YouTube Music to download songs", ToastKind::Error);
            return Task::none();
        };
        self.features.downloading = Some(track.clone());
        let seq = self.features.download_seq;
        let quality = self.settings.audio_quality;
        let dir = self.downloads.dir().to_path_buf();
        let cover = self.preload_track_cover(&track);
        let (id, saved_track) = (track.id.clone(), track);
        let (download, handle) = Task::perform(
            async move {
                let stream = backend.resolve_stream(&id, quality).await?;
                let path = crate::downloads::target(&dir, &id, &stream);
                crate::audio::download_stream(&stream, &path).await?;
                anyhow::Ok((path, stream))
            },
            move |result| {
                let result = result.map_err(|e| e.to_string());
                FeatureMsg::Downloaded { seq, track: saved_track.clone(), result }.into()
            },
        )
        .abortable();
        self.features.download_task = Some(handle.abort_on_drop());
        Task::batch([cover, download])
    }

    // ---- Lyrics extras

    pub(super) fn load_lyrics_extras(&mut self) -> Task<Message> {
        self.features.lyrics_extras = None;
        self.features.lyrics_extras_loading = false;
        let Some(lyrics) = &self.lyrics else {
            return Task::none();
        };
        if self.settings.lyrics_extras == LyricsExtraMode::Off || lyrics.instrumental {
            return Task::none();
        }
        let lines: Vec<String> = lyrics.lines.iter().map(|l| l.text.clone()).collect();
        let track_id = lyrics.track_id.clone();
        let lang = self.settings.lyrics_language.clone();
        let file = self.paths.lyrics_extras_path(&track_id, &lang);
        if let Some(extras) = crate::storage::read_json::<LyricsExtras>(&file)
            .filter(|e| e.romanized.len() == lines.len() && e.translated.len() == lines.len())
        {
            self.features.lyrics_extras = Some(extras);
            return Task::none();
        }
        self.features.lyrics_extras_loading = true;
        let http = self.http.clone();
        let fetch_lang = lang.clone();
        Task::perform(
            async move {
                let extras = translate::fetch(&http, &lines, &fetch_lang).await?;
                let _ = crate::storage::write_json_atomic(&file, &extras);
                anyhow::Ok(extras)
            },
            move |result| {
                let result = result.map_err(|e| e.to_string());
                let (track_id, lang) = (track_id.clone(), lang.clone());
                FeatureMsg::ExtrasLoaded { track_id, lang, result }.into()
            },
        )
    }

    /// The romanized and translated text to show below a lyrics line.
    pub fn line_extras(&self, line: usize) -> impl Iterator<Item = &str> {
        let mode = self.settings.lyrics_extras;
        let extras = self.features.lyrics_extras.as_ref();
        let pick = |on: bool, list: fn(&LyricsExtras) -> &Vec<Option<String>>| {
            extras.filter(|_| on).and_then(|e| list(e).get(line)?.as_deref())
        };
        [
            pick(mode.romanized(), |e| &e.romanized),
            pick(mode.translated(), |e| &e.translated),
        ]
        .into_iter()
        .flatten()
    }

    // ---- Last.fm

    pub fn lastfm_api(&self) -> Option<ApiAccount> {
        ApiAccount::built_in().or_else(|| {
            ApiAccount::new(&self.settings.lastfm_api_key, &self.settings.lastfm_api_secret)
        })
    }

    fn lastfm_session(&self) -> Option<(ApiAccount, String)> {
        let (_, session) = self.settings.lastfm_session.clone()?;
        Some((self.lastfm_api()?, session))
    }

    pub(super) fn reset_scrobble(&mut self) {
        self.features.heard_ms = 0;
        self.features.scrobbled = false;
        self.features.started_at = chrono::Utc::now().timestamp();
    }

    fn current_scrobble(&self) -> Option<Scrobble> {
        Scrobble::new(self.current_track.as_ref()?, self.features.started_at)
    }

    pub(super) fn announce_now_playing(&self) -> Task<Message> {
        let (Some((api, session)), Some(item)) = (self.lastfm_session(), self.current_scrobble())
        else {
            return Task::none();
        };
        let http = self.http.clone();
        Task::perform(
            async move {
                if let Err(e) = lastfm::now_playing(&http, &api, &session, &item).await {
                    tracing::info!("{e:#}");
                }
            },
            |()| Message::Noop,
        )
    }

    fn scrobble_if_heard(&mut self) -> Task<Message> {
        if self.features.scrobbled
            || self.settings.lastfm_session.is_none()
            || !lastfm::counts_as_played(self.features.heard_ms, self.duration_ms)
        {
            return Task::none();
        }
        self.features.scrobbled = true;
        let Some(item) = self.current_scrobble() else {
            return Task::none();
        };
        self.features.scrobbles.push(item);
        self.save_scrobbles();
        self.send_scrobbles()
    }

    fn save_scrobbles(&self) {
        let file = self.paths.scrobbles_file();
        if let Err(e) = crate::storage::write_json_atomic(&file, &self.features.scrobbles) {
            tracing::warn!("Could not save scrobbles: {e}");
        }
    }

    /// Sends finished tracks; what fails stays saved and is retried every minute.
    fn send_scrobbles(&mut self) -> Task<Message> {
        if self.features.sending_scrobbles || self.features.scrobbles.is_empty() {
            return Task::none();
        }
        let Some((api, session)) = self.lastfm_session() else {
            return Task::none();
        };
        self.features.sending_scrobbles = true;
        let items: Vec<Scrobble> =
            self.features.scrobbles.iter().take(lastfm::BATCH).cloned().collect();
        let count = items.len();
        let http = self.http.clone();
        Task::perform(
            async move {
                lastfm::scrobble(&http, &api, &session, &items).await.map_err(|e| format!("{e:#}"))
            },
            move |result| FeatureMsg::ScrobblesSent(count, result).into(),
        )
    }

    // ---- Messages

    pub(super) fn update_feature(&mut self, msg: FeatureMsg) -> Task<Message> {
        match msg {
            FeatureMsg::Shell(event) => match event {
                ShellEvent::Show => return self.show_main_window(),
                ShellEvent::PlayPause => return self.update(Message::TogglePlayPause),
                ShellEvent::Next => return self.update(Message::NextTrack),
                ShellEvent::Previous => return self.update(Message::PrevTrack),
                ShellEvent::Quit => return self.quit(),
            },
            FeatureMsg::CloseRequested(id) => {
                if Some(id) == self.main_window_id {
                    return self.close_main_window();
                }
            }
            FeatureMsg::Focus(id, true) => {
                self.features.focused.insert(id);
            }
            FeatureMsg::Focus(id, false) => {
                self.features.focused.remove(&id);
            }
            FeatureMsg::SetToggle(key, on) => {
                match key {
                    ToggleKey::CloseToBackground => self.settings.close_to_background = on,
                    ToggleKey::NotifyTrackChange => self.settings.notify_track_change = on,
                    ToggleKey::SyncLikes => self.settings.sync_likes = on,
                    ToggleKey::StartWithSystem => match desktop::set_autostart(on) {
                        Ok(()) => self.settings.start_with_system = on,
                        Err(e) => self.show_toast(
                            format!("Could not change the autostart setting: {e:#}"),
                            ToastKind::Error,
                        ),
                    },
                    _ => return Task::none(),
                }
                self.save_settings_now();
                self.sync_tray();
                return self.preserve_settings_scroll();
            }

            FeatureMsg::Rated { track_id, liked, result } => {
                if let Err(e) = result {
                    tracing::warn!("Could not sync the like of {track_id}: {e}");
                    let what = if liked { "Liked here" } else { "Removed here" };
                    self.show_toast(
                        format!("{what}, but YouTube Music could not be updated"),
                        ToastKind::Error,
                    );
                }
            }
            FeatureMsg::AccountPlaylistsLoaded { track_id, result } => {
                if self.add_to_playlist_modal.as_ref().is_some_and(|t| t.id == track_id) {
                    self.features.account_playlists = Some(result.unwrap_or_else(|e| {
                        tracing::warn!("Could not load the account's playlists: {e}");
                        Vec::new()
                    }));
                }
            }
            FeatureMsg::AddToAccountPlaylist { id, title, track } => {
                self.add_to_playlist_modal = None;
                let Some(backend) = self.backend.clone() else {
                    return Task::none();
                };
                return Task::perform(
                    async move {
                        backend.add_to_playlist(&id, &track.id).await.map_err(|e| e.to_string())
                    },
                    move |result| {
                        FeatureMsg::AddedToAccountPlaylist { title: title.clone(), result }.into()
                    },
                );
            }
            FeatureMsg::AddedToAccountPlaylist { title, result } => match result {
                Ok(()) => self.show_toast(format!("Added to \"{title}\""), ToastKind::Info),
                Err(e) => {
                    self.show_toast(format!("Could not add to \"{title}\": {e}"), ToastKind::Error)
                }
            },

            FeatureMsg::PrefetchResolved { track_id, result } => {
                let prefetch = self.features.prefetch.as_mut();
                if let Some(p) = prefetch.filter(|p| p.track_id == track_id) {
                    p.stream = result.ok();
                }
            }
            FeatureMsg::RecommendationsReady { queue_gen, result } => {
                // Errors are reported if the queue really runs out.
                if let (true, Ok(tracks)) = (queue_gen == self.queue_gen, result) {
                    let added = self.without_queued(tracks);
                    let covers = added.iter().filter_map(|t| t.thumbnail_url.clone()).take(12);
                    let covers = self.preload_covers(covers.collect());
                    self.append_to_queue(added);
                    return covers;
                }
            }

            FeatureMsg::Download(tracks) => {
                let mut added = 0;
                for track in tracks {
                    let id = track.id.as_str();
                    let known = self.downloads.contains(id)
                        || self.features.downloading.as_ref().is_some_and(|t| t.id == id)
                        || self.features.download_queue.iter().any(|t| t.id == id);
                    if !known {
                        self.features.download_queue.push_back(track);
                        added += 1;
                    }
                }
                if added == 0 {
                    self.show_toast("Already downloaded", ToastKind::Info);
                    return Task::none();
                }
                let songs = if added == 1 { "song" } else { "songs" };
                self.show_toast(format!("Downloading {added} {songs}"), ToastKind::Info);
                return self.start_next_download();
            }
            FeatureMsg::Downloaded { seq, track, result } => {
                if seq != self.features.download_seq {
                    // Cancelled just as it finished.
                    return Task::none();
                }
                self.features.downloading = None;
                match result {
                    Ok((path, stream)) => self.downloads.add(track, &path, stream),
                    Err(e) => {
                        tracing::warn!("Could not download {}: {e}", track.id);
                        self.features.download_failures += 1;
                    }
                }
                return self.start_next_download();
            }
            FeatureMsg::RemoveDownload(id) => {
                self.downloads.remove(&id);
                self.show_toast("Download removed", ToastKind::Info);
            }
            FeatureMsg::CancelDownloads => {
                self.features.download_seq += 1;
                self.features.download_task = None;
                self.features.download_queue.clear();
                self.features.downloading = None;
                self.features.download_failures = 0;
                self.show_toast("Downloads cancelled", ToastKind::Info);
            }
            FeatureMsg::ListenOffline => {
                self.features.offline = true;
                self.auth_state = AuthState::Authenticated;
                self.library_tab = LibraryTab::Downloads;
                self.go_to(Route::Library);
            }
            FeatureMsg::Reconnect => {
                self.features.offline = false;
                if self.has_credentials() {
                    return self.authenticate_task();
                }
                self.auth_state = AuthState::LoggedOut { error: None };
            }

            FeatureMsg::SetSleepTimer(choice) => {
                self.set_sleep_timer(choice);
                let text = match choice {
                    SleepChoice::Off => "Sleep timer off".to_string(),
                    SleepChoice::EndOfTrack => "Playback stops after this song".to_string(),
                    SleepChoice::Minutes(m) => format!("Playback pauses in {m} minutes"),
                };
                self.show_toast(text, ToastKind::Info);
                return self.preserve_settings_scroll();
            }

            FeatureMsg::SetLyricsExtras(mode) => {
                self.settings.lyrics_extras = mode;
                self.save_settings_now();
                return Task::batch([self.load_lyrics_extras(), self.preserve_settings_scroll()]);
            }
            FeatureMsg::SetLyricsLanguage(name) => {
                if let Some((code, _)) = translate::LANGUAGES.iter().find(|(_, n)| *n == name) {
                    self.settings.lyrics_language = code.to_string();
                    self.save_settings_now();
                }
                return Task::batch([self.load_lyrics_extras(), self.preserve_settings_scroll()]);
            }
            FeatureMsg::ExtrasLoaded { track_id, lang, result } => {
                let current = self.lyrics.as_ref().is_some_and(|l| l.track_id == track_id);
                if current && lang == self.settings.lyrics_language {
                    self.features.lyrics_extras_loading = false;
                    match result {
                        Ok(extras) => self.features.lyrics_extras = Some(extras),
                        Err(e) => {
                            self.show_toast(format!("No lyrics translation: {e}"), ToastKind::Error)
                        }
                    }
                }
            }

            FeatureMsg::LastFmKeyChanged(key) => {
                self.settings.lastfm_api_key = key;
                self.settings_dirty = true;
            }
            FeatureMsg::LastFmSecretChanged(secret) => {
                self.settings.lastfm_api_secret = secret;
                self.settings_dirty = true;
            }
            FeatureMsg::LastFmConnect => {
                let Some(api) = self.lastfm_api() else {
                    self.show_toast("Enter a Last.fm API key and secret first", ToastKind::Error);
                    return Task::none();
                };
                self.features.lastfm_busy = true;
                let http = self.http.clone();
                return Task::perform(
                    async move {
                        lastfm::request_token(&http, &api).await.map_err(|e| format!("{e:#}"))
                    },
                    |result| FeatureMsg::LastFmToken(result).into(),
                );
            }
            FeatureMsg::LastFmToken(result) => {
                self.features.lastfm_busy = false;
                match (result, self.lastfm_api()) {
                    (Ok(token), Some(api)) => {
                        if !open_external_url(&api.approval_url(&token)) {
                            self.show_toast("Could not open your browser", ToastKind::Error);
                        }
                        self.features.lastfm_token = Some(token);
                    }
                    (Err(e), _) => self.show_toast(e, ToastKind::Error),
                    (Ok(_), None) => {}
                }
            }
            FeatureMsg::LastFmFinish => {
                let (Some(token), Some(api)) =
                    (self.features.lastfm_token.clone(), self.lastfm_api())
                else {
                    return Task::none();
                };
                self.features.lastfm_busy = true;
                let http = self.http.clone();
                return Task::perform(
                    async move {
                        lastfm::finish_login(&http, &api, &token)
                            .await
                            .map_err(|e| format!("{e:#}"))
                    },
                    |result| FeatureMsg::LastFmLoggedIn(result).into(),
                );
            }
            FeatureMsg::LastFmLoggedIn(result) => {
                self.features.lastfm_busy = false;
                match result {
                    Ok((name, session)) => {
                        self.show_toast(format!("Connected to Last.fm as {name}"), ToastKind::Info);
                        self.settings.lastfm_session = Some((name, session));
                        self.features.lastfm_token = None;
                        self.save_settings_now();
                    }
                    Err(e) => self.show_toast(e, ToastKind::Error),
                }
            }
            FeatureMsg::LastFmDisconnect => {
                self.settings.lastfm_session = None;
                self.features.lastfm_token = None;
                self.save_settings_now();
            }
            FeatureMsg::ScrobblesSent(count, result) => {
                self.features.sending_scrobbles = false;
                match result {
                    Ok(()) => {
                        let sent = count.min(self.features.scrobbles.len());
                        self.features.scrobbles.drain(..sent);
                        self.save_scrobbles();
                    }
                    Err(e) => tracing::info!("Will send scrobbles later: {e}"),
                }
            }

            FeatureMsg::WelcomePage(page) => {
                self.features.welcome_page = page.min(WELCOME_PAGES - 1);
            }
            FeatureMsg::WelcomeDone => {
                self.settings.show_welcome = false;
                self.save_settings_now();
            }
        }
        Task::none()
    }

    pub(super) fn feature_subscriptions(&self) -> Subscription<Message> {
        let shell = Subscription::run_with(
            RxBridge(3, self.features.shell_rx.clone()),
            |RxBridge(_, rx_arc)| {
                let rx_opt = rx_arc.lock().take();
                stream::channel(16, async move |mut out| {
                    use iced::futures::sink::SinkExt;
                    let Some(mut rx) = rx_opt else {
                        return std::future::pending().await;
                    };
                    while let Some(event) = rx.recv().await {
                        let _ = out.send(FeatureMsg::Shell(event).into()).await;
                    }
                })
            },
        );
        let close = window::close_requests().map(|id| FeatureMsg::CloseRequested(id).into());
        let focus = event::listen_with(|evt, _, id| match evt {
            event::Event::Window(window::Event::Focused) => Some(FeatureMsg::Focus(id, true).into()),
            event::Event::Window(window::Event::Unfocused | window::Event::Closed) => {
                Some(FeatureMsg::Focus(id, false).into())
            }
            _ => None,
        });
        Subscription::batch([shell, close, focus])
    }
}

pub(super) fn starts_hidden() -> bool {
    std::env::args().any(|arg| arg == desktop::HIDDEN_FLAG)
}

/// Runs something slow that nobody waits for.
fn background(work: impl FnOnce() -> anyhow::Result<()> + Send + 'static) -> Task<Message> {
    Task::perform(
        async move {
            if let Ok(Err(e)) = tokio::task::spawn_blocking(work).await {
                tracing::info!("{e:#}");
            }
        },
        |()| Message::Noop,
    )
}
