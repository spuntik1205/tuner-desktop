mod features;

use crate::audio::{
    list_output_devices, AudioCommand, AudioEngineHandle, AudioEvent, PlaybackStatus,
    SPECTRUM_BANDS,
};
use crate::auth_window::AUTH_COOKIE_PREFIX;
use crate::discord_rpc::{DiscordPresenceUpdate, DiscordRpcHandle, DISCORD_APP_ID};
use crate::lyrics::LyricsClient;
use crate::media_keys::SystemMediaControls;
use crate::model::{
    AccentMode, AlbumDetail, AlbumSummary, AppSettings, ArtistDetail, ArtistSummary, AudioQuality,
    EqPreset, GenreDetail, HomeFeedData, LibraryData, LocalPlaylist, LyricsData, LyricsSource,
    PlaylistDetail, RepeatMode, SearchCategory, SearchResultsData, Track, UiMode,
    YtmAccountLibrary, EQ_BANDS,
};
use crate::storage::{
    cache_usage_bytes, clear_all_caches, load_cached_cover, load_cached_lyrics, load_library,
    load_settings, prune_audio_cache, save_cached_cover, save_cached_lyrics, save_library,
    save_settings, AppPaths,
};
use crate::downloads::Downloads;
use crate::tray::{ShellEvent, Tray};
use crate::ui::canvas::AmbientBackdrop;
use crate::ui::theme::TunerPalette;
use crate::ui::views;
use crate::ytm::{parse_ytm_cookie_input, YtmBackend};
use iced::keyboard::{self, key, Key, Modifiers};
use iced::widget::{canvas, container, image as iced_image, operation, scrollable, stack, Id};
use iced::{event, stream, window, Color, Element, Length, Subscription, Task};
use parking_lot::Mutex;
use rand::{seq::SliceRandom, Rng};
use souvlaki::MediaControlEvent;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use tokio::sync::mpsc;

pub use features::{FeatureMsg, Features, SleepChoice, WELCOME_PAGES};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthState {
    Checking,
    LoggedOut { error: Option<String> },
    Authenticated,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    Home,
    Search,
    Library,
    Playlists,
    Album(String),
    Artist(String),
    Playlist { id: String, is_local: bool },
    Genre { id: String, name: String },
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LibraryTab {
    #[default]
    Liked,
    Albums,
    Artists,
    History,
    Downloads,
    Stats,
    Account,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RightPanel {
    Lyrics,
    Queue,
    Equalizer,
}

#[derive(Debug, Clone)]
pub enum ToastKind {
    Info,
    Error,
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    pub expires_at: std::time::Instant,
}

pub struct RxBridge<T>(pub u64, pub Arc<Mutex<Option<mpsc::UnboundedReceiver<T>>>>);

impl<T> Hash for RxBridge<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    Feature(FeatureMsg),
    Navigate(Route),
    NavigateBack,
    NavigateForward,
    SelectLibraryTab(LibraryTab),
    ToggleSidebar,
    ToggleRightPanel(RightPanel),
    ToggleCinemaMode,
    CollectionFilterChanged(String),

    // Startup & Window
    BackendReady(Result<YtmBackend, String>),
    AuthCompleted(Result<YtmAccountLibrary, String>),
    StartYtmWebLogin { fresh: bool },
    YtmWebLoginFinished(Result<Option<String>, String>),
    StartDeviceOAuth,
    DeviceOAuthCodeReady {
        seq: u64,
        result: Result<(innertube_rs::OAuth2ClientID, innertube_rs::DeviceAndUserCode), String>,
    },
    DeviceOAuthTokenReady {
        seq: u64,
        result: Result<innertube_rs::OAuth2Tokens, String>,
    },
    ToggleAdvancedAuth,
    OpenUrl(String),
    SubmitYtmLogin,
    LoadCookiesFile,
    CookiesFileLoaded(Option<(std::path::PathBuf, String)>),
    SignOutYtm,
    WindowOpened(window::Id),
    WindowClosed(window::Id),
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    WindowHandleCaptured(u64),
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    DragWindow,
    #[cfg(target_os = "linux")]
    ResizeWindow(window::Direction),
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    MinimizeWindow,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    ToggleMaximizeWindow,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    CloseWindow,
    TogglePopupPlayer,
    DragPopupWindow,
    ClosePopupPlayer,
    GlobalEvent(event::Event, event::Status),
    AnimFrame(std::time::Instant),
    Tick,

    // Home & Browse
    RefreshHome,
    HomeLoaded(Result<HomeFeedData, String>),
    OpenAlbum(String),
    AlbumLoaded(u64, Result<AlbumDetail, String>),
    OpenArtist(String),
    ArtistLoaded(u64, Result<ArtistDetail, String>),
    OpenPlaylist { id: String, is_local: bool },
    PlaylistLoaded(u64, Result<PlaylistDetail, String>),
    OpenGenre { id: String, name: String },
    GenreLoaded(u64, Result<GenreDetail, String>),

    // Search
    SearchInputChanged(String),
    SearchSuggestionsLoaded(String, Vec<String>),
    SelectSearchCategory(SearchCategory),
    SubmitSearch,
    SearchCompleted(u64, Result<SearchResultsData, String>),

    // Playback & Queue
    PlayListAt { tracks: Vec<Track>, index: usize },
    PlayTrackWithRadio(Track),
    ShuffleList(Vec<Track>),
    PlayWave,
    PlayNext(Track),
    AddToQueue(Track),
    AddListToQueue(Vec<Track>),
    MoveQueueItem { from: usize, to: usize },
    RemoveQueueItem(usize),
    ClearQueue,
    StartRadio(String),
    StartArtistRadio(String),
    RadioLoaded {
        /// Queue the radio was requested for; `None` when the user asked for it
        /// explicitly.
        queue_gen: Option<u64>,
        result: Result<Vec<Track>, String>,
    },
    /// Tracks to continue with after the queue ran out.
    AutoplayLoaded {
        seq: u64,
        result: Result<Vec<Track>, String>,
    },
    StreamResolved {
        seq: u64,
        track: Track,
        result: Result<crate::model::StreamInfo, String>,
    },
    TogglePlayPause,
    NextTrack,
    PrevTrack,
    ToggleShuffle,
    CycleRepeat,
    SeekChanged(f32),
    SeekReleased,
    VolumeChanged(f32),
    ToggleMute,

    // Audio & Media Key events
    AudioEvt(AudioEvent),
    MediaKeyEvt(MediaControlEvent),

    // Lyrics
    LyricsLoaded {
        track_id: String,
        result: Option<LyricsData>,
    },
    NudgeLyricsOffset(i64),
    SeekToMs(u64),

    // Cover Images
    CoverColors {
        url: String,
        colors: Option<(Color, Color)>,
    },
    CoverLoaded {
        url: String,
        bytes: Option<Vec<u8>>,
    },

    // Library & Playlists
    ToggleLike(Track),
    ToggleSaveAlbum(AlbumSummary),
    ToggleSaveArtist(ArtistSummary),
    OpenAddToPlaylist(Track),
    CloseAddToPlaylist,
    AddTrackToLocalPlaylist { playlist_id: String, track: Track },
    NewPlaylistNameChanged(String),
    CreateLocalPlaylist(Option<Track>),
    DeleteLocalPlaylist(String),
    RemoveFromLocalPlaylist { playlist_id: String, index: usize },
    MoveLocalPlaylistTrack { playlist_id: String, from: usize, to: usize },
    CloneYtmPlaylistToLocal(PlaylistDetail),
    SaveQueueAsPlaylist,
    SyncYtmAccountLibrary,
    YtmAccountLibraryLoaded(Result<YtmAccountLibrary, String>),

    // Settings
    SetAudioQuality(AudioQuality),
    SetOutputDevice(String),
    RefreshOutputDevices,
    ToggleNormalization(bool),
    SetCrossfadeSecs(u8),
    ToggleAutoplayRadio(bool),
    ToggleLrclib(bool),
    ToggleYtmLyricsFallback(bool),
    ToggleLyricsAutoScroll(bool),
    SetLyricsFontSize(u16),
    SetAccentMode(AccentMode),
    SetUiMode(UiMode),
    SetUiFont(String),
    ToggleEqEnabled(bool),
    SetEqPreset(EqPreset),
    SetEqBand { band: usize, db: f32 },
    ResetEq,
    ToggleDiscordRpc(bool),
    SettingsScrolled(f32),
    ToggleAmbientBackdrop(bool),
    ToggleGradientFromCover(bool),
    ToggleVisualizer(bool),
    SetChartCountry(String),
    CookieInputChanged(String),
    SetMaxCacheMb(u32),
    ClearCaches,
    ExportLibraryJson,
    ImportLibraryJson,
    CheckForUpdates,
    UpdateCheckResult {
        manual: bool,
        result: Result<Option<crate::model::UpdateInfo>, String>,
    },
    ToggleAutoUpdateCheck(bool),
    StartUpdateDownload,
    UpdateDownloaded(std::path::PathBuf),
    UpdateProgress {
        progress: f32,
        status: String,
    },
    UpdateFinished(Result<(), String>),
    RemindUpdateLater,
    DismissUpdatePrompt,
    RestartApp,
    OpenUpdateUrl(String),
    Noop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToggleKey {
    NormalizeLoudness = 0,
    AutoplayRadio = 1,
    LrcLib = 2,
    YtmLyricsFallback = 3,
    LyricsAutoScroll = 4,
    AmbientBackdrop = 5,
    Visualizer = 6,
    AutoUpdateCheck = 7,
    EqEnabled = 8,
    PopupPlayer = 9,
    DiscordRpc = 10,
    GradientFromCover = 11,
    CloseToBackground = 12,
    StartWithSystem = 13,
    NotifyTrackChange = 14,
    SyncLikes = 15,
}

pub const TOGGLE_COUNT: usize = 16;

/// What the queue was started from, so recommendations match all of it.
#[derive(Default)]
struct QueueOrigin {
    playlist_id: Option<String>,
    /// Tracks the user chose, without the recommended ones added later.
    seeds: Vec<String>,
}

pub struct TunerApp {
    pub features: Features,
    pub downloads: Downloads,
    pub paths: AppPaths,
    pub settings: AppSettings,
    pub library: LibraryData,
    pub backend: Option<YtmBackend>,
    pub backend_error: Option<String>,
    pub lyrics_client: LyricsClient,
    pub http: reqwest::Client,

    pub audio: AudioEngineHandle,
    _rt: tokio::runtime::Runtime,
    audio_rx: Arc<Mutex<Option<mpsc::UnboundedReceiver<AudioEvent>>>>,
    pub media_keys: Arc<Mutex<SystemMediaControls>>,
    media_rx: Arc<Mutex<Option<mpsc::UnboundedReceiver<MediaControlEvent>>>>,
    pub discord_rpc: DiscordRpcHandle,
    pub output_devices: Vec<String>,
    pub available_fonts: Vec<String>,

    // Navigation & Auth
    pub main_window_id: Option<window::Id>,
    pub popup_window_id: Option<window::Id>,
    pub auth_state: AuthState,
    pub auth_submitting: bool,
    pub web_login_running: bool,
    pub advanced_auth_open: bool,
    pub device_oauth_code: Option<(String, String)>,
    oauth_seq: u64,
    pub route: Route,
    pub history_stack: Vec<Route>,
    pub forward_stack: Vec<Route>,
    pub collection_filter: String,
    pub library_tab: LibraryTab,
    pub right_panel: Option<RightPanel>,
    pub displayed_right_panel: Option<RightPanel>,
    pub right_panel_anim: f32,
    pub view_transition: f32,
    pub cinema_mode: bool,
    pub displayed_cinema: bool,
    pub cinema_anim: f32,
    pub toggle_anims: [f32; TOGGLE_COUNT],

    // 60 FPS Animation State
    pub anim_time_secs: f32,
    last_frame_at: Option<std::time::Instant>,
    pub logo_rail_handle: iced_image::Handle,
    pub logo_banner_handle: iced_image::Handle,
    pub smooth_position_ms: f64,
    pub smooth_spectrum: [f32; SPECTRUM_BANDS],
    pub smooth_energy: f32,
    queue_origin: QueueOrigin,
    /// Colours of the current cover, and the gradient tints easing towards them.
    cover_colors: Option<(Color, Color)>,
    glow: (Color, Color),
    downloaded_update: Option<std::path::PathBuf>,

    // Browse / Page Data
    pub home_loading: bool,
    pub home_data: HomeFeedData,
    pub search_query: String,
    pub search_category: SearchCategory,
    pub search_suggestions: Vec<String>,
    pub search_loading: bool,
    search_seq: u64,
    pub search_results: Option<SearchResultsData>,
    pub search_input_id: Id,

    pub detail_loading: bool,
    detail_seq: u64,
    /// Route whose data is being fetched / is held in the `current_*` fields.
    loading_detail: Option<Route>,
    loaded_detail: Option<Route>,
    pub cache_usage_mb: (f64, f64, f64),
    pub current_album: Option<AlbumDetail>,
    pub current_artist: Option<ArtistDetail>,
    pub current_playlist: Option<PlaylistDetail>,
    pub current_genre: Option<GenreDetail>,
    pub ytm_account_lib: Option<YtmAccountLibrary>,
    pub ytm_account_loading: bool,

    // Playback State
    pub queue: Vec<Track>,
    pub queue_index: Option<usize>,
    pub shuffle_order: Vec<usize>,
    pub shuffle_enabled: bool,
    pub repeat_mode: RepeatMode,
    pub status: PlaybackStatus,
    pub current_track: Option<Track>,
    pub current_codec_label: Option<String>,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub buffered_ratio: f32,
    pub spectrum: [f32; SPECTRUM_BANDS],
    pub seeking_preview: Option<f32>,
    pub muted: bool,
    play_seq: u64,
    /// The stream URL for `current_track` is still being resolved, so the audio
    /// engine is not aware of that track yet.
    resolving: bool,
    /// Bumped whenever the whole queue is replaced.
    queue_gen: u64,
    listen_accum_ms: u64,
    settings_dirty: bool,
    library_dirty_since: Option<std::time::Instant>,

    // Lyrics State
    pub lyrics_loading: bool,
    pub lyrics: Option<LyricsData>,
    pub lyrics_scroll_id: Id,
    pub settings_scroll_id: Id,
    pub settings_scroll_y: f32,
    last_scrolled_lyric: Option<usize>,

    // Covers
    pub covers: HashMap<String, iced_image::Handle>,
    cover_pending: HashSet<String>,

    // Modals & Inputs & Toasts
    pub add_to_playlist_modal: Option<Track>,
    pub new_playlist_name: String,
    pub cookie_draft: String,
    pub toast: Option<Toast>,
    pub available_update: Option<crate::model::UpdateInfo>,
    pub update_checking: bool,
    pub update_prompt_open: bool,
    pub update_installing: bool,
    pub update_finished: bool,
    pub update_progress: f32,
    pub update_status_text: String,
    pub update_error: Option<String>,
}

impl Drop for TunerApp {
    fn drop(&mut self) {
        self.flush_pending_saves(true);
        self.discord_rpc.update(DiscordPresenceUpdate {
            enabled: false,
            client_id: self.settings.discord_client_id.clone(),
            is_playing: false,
            title: String::new(),
            artist: String::new(),
            album: None,
            cover_url: None,
            position_ms: 0,
            duration_ms: 0,
        });
        self.audio.send(AudioCommand::Shutdown);
    }
}

impl TunerApp {
    pub fn boot() -> (Self, Task<Message>) {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("failed to initialize tokio runtime");

        let paths = AppPaths::detect();
        let first_start = !paths.settings_file().exists();
        let mut settings = load_settings(&paths);
        settings.show_welcome |= first_start;
        let downloads = Downloads::load(&paths);
        let library = load_library(&paths);
        prune_audio_cache(&paths, settings.max_audio_cache_mb);

        let (audio, audio_rx) = AudioEngineHandle::spawn(rt.handle().clone());
        audio.send(AudioCommand::SetVolume(settings.volume));
        audio.send(AudioCommand::SetNormalization(settings.normalize_loudness));
        audio.send(AudioCommand::SetCrossfadeSecs(settings.crossfade_secs));
        audio.send(AudioCommand::SetEq {
            enabled: settings.eq_enabled,
            gains: settings.eq_gains,
        });
        if let Some(dev) = settings.output_device.clone() {
            audio.send(AudioCommand::SetOutputDevice(Some(dev)));
        }

        let hidden = features::starts_hidden();
        let (main_window_id, open_main_task) = if hidden && cfg!(target_os = "linux") {
            (None, Task::none())
        } else {
            let (id, task) = window::open(window::Settings {
                visible: !hidden,
                ..crate::main_window_settings()
            });
            (Some(id), task)
        };

        let (mut media_controls, media_rx) = SystemMediaControls::new();
        media_controls.set_volume(settings.volume);
        let discord_rpc = DiscordRpcHandle::spawn();
        let cookie_draft = settings.ytm_cookie.clone();
        let has_saved_auth = !cookie_draft.trim().is_empty() || settings.ytm_oauth.is_some();
        let output_devices = list_output_devices();
        let available_fonts = crate::ui::theme::available_fonts(&settings.ui_font);

        let logo_bytes: &'static [u8] = include_bytes!("../assets/logo.png");
        let logo_rail_handle = iced_image::Handle::from_bytes(logo_bytes);
        let logo_banner_handle = iced_image::Handle::from_bytes(logo_bytes);

        let mut app = Self {
            features: Features::default(),
            downloads,
            paths,
            settings: settings.clone(),
            library,
            backend: None,
            backend_error: None,
            lyrics_client: LyricsClient::new(),
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(15))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new()),
            audio,
            _rt: rt,
            audio_rx: Arc::new(Mutex::new(Some(audio_rx))),
            media_keys: Arc::new(Mutex::new(media_controls)),
            media_rx: Arc::new(Mutex::new(Some(media_rx))),
            discord_rpc,
            output_devices,
            available_fonts,
            main_window_id,
            popup_window_id: None,
            auth_state: if has_saved_auth {
                AuthState::Checking
            } else {
                AuthState::LoggedOut { error: None }
            },
            auth_submitting: false,
            web_login_running: false,
            advanced_auth_open: false,
            device_oauth_code: None,
            oauth_seq: 0,
            route: Route::Home,
            history_stack: Vec::new(),
            forward_stack: Vec::new(),
            collection_filter: String::new(),
            library_tab: LibraryTab::Liked,
            right_panel: None,
            displayed_right_panel: None,
            right_panel_anim: 0.0,
            view_transition: 1.0,
            cinema_mode: false,
            displayed_cinema: false,
            cinema_anim: 0.0,
            toggle_anims: [0.0; TOGGLE_COUNT],
            anim_time_secs: 0.0,
            last_frame_at: None,
            logo_rail_handle,
            logo_banner_handle,
            smooth_position_ms: 0.0,
            smooth_spectrum: [0.0; SPECTRUM_BANDS],
            smooth_energy: 0.0,
            queue_origin: QueueOrigin::default(),
            cover_colors: None,
            glow: (Color::BLACK, Color::BLACK),
            downloaded_update: None,
            home_loading: has_saved_auth,
            home_data: HomeFeedData::default(),
            search_query: String::new(),
            search_category: SearchCategory::All,
            search_suggestions: Vec::new(),
            search_loading: false,
            search_seq: 0,
            search_results: None,
            search_input_id: Id::new("tuner_search_input"),
            detail_loading: false,
            detail_seq: 0,
            loading_detail: None,
            loaded_detail: None,
            cache_usage_mb: (0.0, 0.0, 0.0),
            current_album: None,
            current_artist: None,
            current_playlist: None,
            current_genre: None,
            ytm_account_lib: None,
            ytm_account_loading: false,
            queue: Vec::new(),
            queue_index: None,
            shuffle_order: Vec::new(),
            shuffle_enabled: false,
            repeat_mode: RepeatMode::Off,
            status: PlaybackStatus::Stopped,
            current_track: None,
            current_codec_label: None,
            position_ms: 0,
            duration_ms: 0,
            buffered_ratio: 0.0,
            spectrum: [0.0; SPECTRUM_BANDS],
            seeking_preview: None,
            muted: false,
            play_seq: 0,
            resolving: false,
            queue_gen: 0,
            listen_accum_ms: 0,
            settings_dirty: false,
            library_dirty_since: None,
            lyrics_loading: false,
            lyrics: None,
            lyrics_scroll_id: Id::new("tuner_lyrics_scroll"),
            settings_scroll_id: Id::new("tuner_settings_scroll"),
            settings_scroll_y: 0.0,
            last_scrolled_lyric: None,
            covers: HashMap::new(),
            cover_pending: HashSet::new(),
            add_to_playlist_modal: None,
            new_playlist_name: String::new(),
            cookie_draft,
            toast: None,
            available_update: None,
            update_checking: false,
            update_prompt_open: false,
            update_installing: false,
            update_finished: false,
            update_progress: 0.0,
            update_status_text: String::new(),
            update_error: None,
        };

        let features_task = app.boot_features();
        app.toggle_anims = app.toggle_targets();
        app.glow = app.glow_target();

        let mut boot_cover_urls = Vec::new();
        for entry in app.library.history.iter().take(24) {
            if let Some(u) = &entry.track.thumbnail_url {
                boot_cover_urls.push(u.clone());
            }
        }
        for track in app.library.liked_tracks.iter().take(20) {
            if let Some(u) = &track.thumbnail_url {
                boot_cover_urls.push(u.clone());
            }
        }
        for album in app.library.saved_albums.iter().take(12) {
            if let Some(u) = &album.thumbnail_url {
                boot_cover_urls.push(u.clone());
            }
        }
        for pl in app.library.playlists.iter().take(12) {
            if let Some(u) = pl.tracks.first().and_then(|t| t.thumbnail_url.as_ref()) {
                boot_cover_urls.push(u.clone());
            }
        }
        let cover_task = app.preload_covers(boot_cover_urls);

        let init_task = app.init_backend_task();

        let should_startup_check = settings.auto_check_updates
            && settings
                .update_remind_after_ts
                .is_none_or(|ts| chrono::Utc::now().timestamp() >= ts);
        let update_task = if should_startup_check {
            check_for_updates_task(&app.http, false)
        } else {
            Task::none()
        };

        let open_task = open_main_task.map(Message::WindowOpened);
        (app, Task::batch([open_task, init_task, cover_task, update_task, features_task]))
    }

    pub fn title(&self, window_id: window::Id) -> String {
        if Some(window_id) == self.popup_window_id {
            if let Some(track) = &self.current_track {
                return format!("{} · {} — Tuner Mini", track.title, track.artist_line());
            }
            return "Tuner Mini Player".to_string();
        }
        if let Some(track) = &self.current_track {
            format!("{} · {} — Tuner", track.title, track.artist_line())
        } else {
            "Tuner".to_string()
        }
    }

    pub fn palette(&self) -> TunerPalette {
        TunerPalette::from_mode(self.settings.accent_mode, None)
            .with_font(crate::ui::theme::resolve_ui_font(&self.settings.ui_font))
            .with_ui_mode(self.settings.ui_mode, self.smooth_energy)
            .with_glow(self.glow)
    }

    fn glow_target(&self) -> (Color, Color) {
        self.cover_colors
            .filter(|_| self.settings.gradient_from_cover && self.current_track.is_some())
            .unwrap_or_else(|| {
                let p = TunerPalette::from_mode(self.settings.accent_mode, None);
                (p.accent, p.accent_secondary)
            })
    }

    /// Reads the colours of the current cover, once it has been downloaded.
    fn refresh_cover_colors(&mut self) -> Task<Message> {
        if !self.settings.gradient_from_cover {
            return Task::none();
        }
        let Some(url) = self.current_track.as_ref().and_then(|t| t.thumbnail_url.clone()) else {
            self.cover_colors = None;
            return Task::none();
        };
        let paths = self.paths.clone();
        Task::perform(
            async move {
                let cover_url = url.clone();
                let colors = tokio::task::spawn_blocking(move || {
                    crate::ui::theme::cover_colors(&load_cached_cover(&paths, &cover_url)?)
                });
                (url, colors.await.ok().flatten())
            },
            |(url, colors)| Message::CoverColors { url, colors },
        )
    }

    /// The playlist or album being viewed, if `tracks` were started from it.
    fn viewed_playlist_id(&self, tracks: &[Track]) -> Option<String> {
        let (id, listed) = match &self.route {
            Route::Album(_) => {
                let album = self.current_album.as_ref()?;
                (album.playlist_id.clone()?, &album.tracks)
            }
            Route::Playlist { is_local: false, .. } => {
                let pl = self.current_playlist.as_ref()?;
                (pl.id.clone(), &pl.tracks)
            }
            _ => return None,
        };
        let listed: HashSet<&str> = listed.iter().map(|t| t.id.as_str()).collect();
        tracks.iter().all(|t| listed.contains(t.id.as_str())).then_some(id)
    }

    /// Starts a list the user picked. Jumping around in the current queue keeps what
    /// it was started from.
    fn play_list(&mut self, tracks: Vec<Track>, index: usize) -> Task<Message> {
        let same_queue = tracks.len() == self.queue.len()
            && tracks.iter().zip(&self.queue).all(|(a, b)| a.id == b.id);
        if same_queue {
            let origin = std::mem::take(&mut self.queue_origin);
            let task = self.replace_queue(tracks, index);
            self.queue_origin = origin;
            return task;
        }
        let playlist_id = self.viewed_playlist_id(&tracks);
        let task = self.replace_queue(tracks, index);
        self.queue_origin.playlist_id = playlist_id;
        task
    }

    /// Fetches YouTube Music recommendations that fit the whole queue.
    fn recommend<M: Send + 'static>(
        &self,
        backend: YtmBackend,
        to_message: impl FnOnce(Result<Vec<Track>, String>) -> M + Send + 'static,
    ) -> Task<M> {
        let playlist_id = self.queue_origin.playlist_id.clone();
        let seeds = self.queue_origin.seeds.clone();
        let exclude: HashSet<String> = self.queue.iter().map(|t| t.id.clone()).collect();
        Task::perform(
            async move {
                backend
                    .get_recommendations(playlist_id.as_deref(), &seeds, &exclude)
                    .await
                    .map_err(|e| e.to_string())
            },
            to_message,
        )
    }

    pub fn theme(&self, _window_id: window::Id) -> iced::Theme {
        iced::Theme::Dark
    }

    fn preserve_settings_scroll(&self) -> Task<Message> {
        if self.route == Route::Settings && self.settings_scroll_y > 0.5 {
            operation::scroll_to(
                self.settings_scroll_id.clone(),
                scrollable::AbsoluteOffset {
                    x: None,
                    y: Some(self.settings_scroll_y),
                },
            )
        } else {
            Task::none()
        }
    }

    pub fn style(&self, _theme: &iced::Theme) -> iced::theme::Style {
        iced::theme::Style {
            background_color: if cfg!(target_os = "linux") {
                Color::TRANSPARENT
            } else {
                Color::BLACK
            },
            text_color: Color::WHITE,
        }
    }

    fn toggle_targets(&self) -> [f32; TOGGLE_COUNT] {
        [
            if self.settings.normalize_loudness { 1.0 } else { 0.0 },
            if self.settings.autoplay_radio { 1.0 } else { 0.0 },
            if self.settings.lrclib_enabled { 1.0 } else { 0.0 },
            if self.settings.ytm_lyrics_fallback { 1.0 } else { 0.0 },
            if self.settings.lyrics_auto_scroll { 1.0 } else { 0.0 },
            if self.settings.ambient_backdrop { 1.0 } else { 0.0 },
            if self.settings.visualizer_enabled { 1.0 } else { 0.0 },
            if self.settings.auto_check_updates { 1.0 } else { 0.0 },
            if self.settings.eq_enabled { 1.0 } else { 0.0 },
            if self.popup_window_id.is_some() { 1.0 } else { 0.0 },
            if self.settings.discord_rpc_enabled { 1.0 } else { 0.0 },
            if self.settings.gradient_from_cover { 1.0 } else { 0.0 },
            if self.settings.close_to_background { 1.0 } else { 0.0 },
            if self.settings.start_with_system { 1.0 } else { 0.0 },
            if self.settings.notify_track_change { 1.0 } else { 0.0 },
            if self.settings.sync_likes { 1.0 } else { 0.0 },
        ]
    }

    fn sync_discord_presence(&self) {
        let (title, artist, album, cover_url) = if let Some(track) = &self.current_track {
            (
                track.title.clone(),
                track.artist_line(),
                track.album.as_ref().map(|a| a.name.clone()),
                track.thumbnail_url.clone(),
            )
        } else {
            (String::new(), String::new(), None, None)
        };
        let client_id = if self.settings.discord_client_id.trim().is_empty() {
            DISCORD_APP_ID.to_string()
        } else {
            self.settings.discord_client_id.clone()
        };
        self.discord_rpc.update(DiscordPresenceUpdate {
            enabled: self.settings.discord_rpc_enabled,
            client_id,
            is_playing: self.status == PlaybackStatus::Playing,
            title,
            artist,
            album,
            cover_url,
            position_ms: self.position_ms,
            duration_ms: self.duration_ms,
        });
    }

    fn needs_high_fps(&self) -> bool {
        let panel_target = if self.right_panel.is_some() { 1.0 } else { 0.0 };
        let cinema_target = if self.cinema_mode { 1.0 } else { 0.0 };
        let toggles_animating = self
            .toggle_anims
            .iter()
            .zip(self.toggle_targets())
            .any(|(a, b)| (b - a).abs() > 0.002);
        let ui_transitioning = (panel_target - self.right_panel_anim).abs() > 0.002
            || (cinema_target - self.cinema_anim).abs() > 0.002
            || self.view_transition < 0.998
            || toggles_animating
            || color_distance(self.glow, self.glow_target()) > 0.02;
        let reactive_active = (self.settings.ui_mode == UiMode::Gradient
            || (self.displayed_cinema && self.settings.visualizer_enabled)
            || self.displayed_right_panel == Some(RightPanel::Equalizer))
            && self.status == PlaybackStatus::Playing;
        self.auth_state != AuthState::Authenticated || ui_transitioning || reactive_active
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let audio_sub = Subscription::run_with(
            RxBridge(1, self.audio_rx.clone()),
            |RxBridge(_, rx_arc)| {
                let rx_opt = rx_arc.lock().take();
                stream::channel(128, async move |mut out| {
                    use iced::futures::sink::SinkExt;
                    if let Some(mut rx) = rx_opt {
                        while let Some(evt) = rx.recv().await {
                            let _ = out.send(Message::AudioEvt(evt)).await;
                        }
                    } else {
                        std::future::pending::<()>().await;
                    }
                })
            },
        );

        let media_sub = Subscription::run_with(
            RxBridge(2, self.media_rx.clone()),
            |RxBridge(_, rx_arc)| {
                let rx_opt = rx_arc.lock().take();
                stream::channel(32, async move |mut out| {
                    use iced::futures::sink::SinkExt;
                    if let Some(mut rx) = rx_opt {
                        while let Some(evt) = rx.recv().await {
                            let _ = out.send(Message::MediaKeyEvt(evt)).await;
                        }
                    } else {
                        std::future::pending::<()>().await;
                    }
                })
            },
        );

        let events_sub = event::listen_with(|evt, status, _| match evt {
            event::Event::Keyboard(_) => Some(Message::GlobalEvent(evt, status)),
            _ => None,
        });

        let window_sub = window::open_events().map(Message::WindowOpened);
        let close_sub = window::close_events().map(Message::WindowClosed);
        let tick_sub = iced::time::every(std::time::Duration::from_secs(1)).map(|_| Message::Tick);

        let mut subs = vec![self.feature_subscriptions(), audio_sub, media_sub, events_sub, window_sub, close_sub, tick_sub];
        if self.needs_high_fps() {
            subs.push(window::frames().map(Message::AnimFrame));
        } else if self.status == PlaybackStatus::Playing || self.status == PlaybackStatus::Loading {
            subs.push(
                iced::time::every(std::time::Duration::from_millis(100))
                    .map(|_| Message::AnimFrame(std::time::Instant::now())),
            );
        }
        Subscription::batch(subs)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Feature(msg) => self.update_feature(msg),
            Message::Tick => {
                if let Some(toast) = &self.toast {
                    if std::time::Instant::now() >= toast.expires_at {
                        self.toast = None;
                    }
                }
                self.flush_pending_saves(false);
                self.tick_features()
            }
            Message::AnimFrame(now) => {
                let dt = self
                    .last_frame_at
                    .map(|prev| now.saturating_duration_since(prev).as_secs_f32())
                    .unwrap_or(1.0 / 60.0)
                    .clamp(0.0, 0.05);
                self.last_frame_at = Some(now);
                self.anim_time_secs += dt;

                let panel_target = if self.right_panel.is_some() { 1.0 } else { 0.0 };
                if (panel_target - self.right_panel_anim).abs() > 0.001 {
                    let step = dt * 7.5;
                    if self.right_panel_anim < panel_target {
                        self.right_panel_anim = (self.right_panel_anim + step).min(panel_target);
                    } else {
                        self.right_panel_anim = (self.right_panel_anim - step).max(panel_target);
                    }
                    if self.right_panel.is_none() && self.right_panel_anim <= 0.002 {
                        self.right_panel_anim = 0.0;
                        self.displayed_right_panel = None;
                    }
                } else {
                    self.right_panel_anim = panel_target;
                    if self.right_panel.is_none() {
                        self.displayed_right_panel = None;
                    }
                }

                if self.view_transition < 1.0 {
                    self.view_transition = (self.view_transition + dt * 6.0).min(1.0);
                }

                let cinema_target = if self.cinema_mode { 1.0 } else { 0.0 };
                if (cinema_target - self.cinema_anim).abs() > 0.001 {
                    let step = dt * 7.5;
                    if self.cinema_anim < cinema_target {
                        self.cinema_anim = (self.cinema_anim + step).min(cinema_target);
                    } else {
                        self.cinema_anim = (self.cinema_anim - step).max(cinema_target);
                    }
                    if !self.cinema_mode && self.cinema_anim <= 0.002 {
                        self.cinema_anim = 0.0;
                        self.displayed_cinema = false;
                    }
                } else {
                    self.cinema_anim = cinema_target;
                    if !self.cinema_mode {
                        self.displayed_cinema = false;
                    }
                }

                let toggle_targets = self.toggle_targets();
                let toggle_step = dt * 8.5;
                for (anim, target) in self.toggle_anims.iter_mut().zip(toggle_targets) {
                    if (target - *anim).abs() > 0.002 {
                        if *anim < target {
                            *anim = (*anim + toggle_step).min(target);
                        } else {
                            *anim = (*anim - toggle_step).max(target);
                        }
                    } else {
                        *anim = target;
                    }
                }

                if self.status == PlaybackStatus::Playing {
                    let next_ms = self.smooth_position_ms + f64::from(dt) * 1000.0;
                    let ceiling = if self.duration_ms > 0 {
                        self.duration_ms as f64
                    } else {
                        next_ms
                    };
                    self.smooth_position_ms = next_ms.min(ceiling);
                } else {
                    self.smooth_position_ms = self.position_ms as f64;
                }

                let attack = (dt * 18.0).min(1.0);
                let release = (dt * 7.5).min(1.0);
                for (i, smooth) in self.smooth_spectrum.iter_mut().enumerate() {
                    let target = if self.status == PlaybackStatus::Playing {
                        self.spectrum[i]
                    } else {
                        0.0
                    };
                    let k = if target > *smooth { attack } else { release };
                    *smooth += (target - *smooth) * k;
                }
                let raw_energy = if self.status == PlaybackStatus::Playing {
                    (self.smooth_spectrum[0] + self.smooth_spectrum[1] + self.smooth_spectrum[2])
                        / 3.0
                } else {
                    0.0
                };
                self.smooth_energy += (raw_energy - self.smooth_energy) * (dt * 10.0).min(1.0);
                let target = self.glow_target();
                let k = (dt * 3.5).min(1.0);
                self.glow = (
                    mix_colors(self.glow.0, target.0, k),
                    mix_colors(self.glow.1, target.1, k),
                );
                Task::none()
            }
            Message::WindowOpened(id) => {
                if Some(id) == self.popup_window_id {
                    return window::set_level(id, window::Level::AlwaysOnTop);
                }
                #[cfg(target_os = "windows")]
                {
                    if Some(id) == self.main_window_id {
                        return window::run(id, move |win| {
                            use raw_window_handle::RawWindowHandle;
                            if let Ok(handle) = win.window_handle() {
                                if let RawWindowHandle::Win32(w32) = handle.as_raw() {
                                    return w32.hwnd.get() as u64;
                                }
                            }
                            0u64
                        })
                        .map(Message::WindowHandleCaptured);
                    }
                }
                Task::none()
            }
            Message::WindowClosed(id) => {
                if Some(id) == self.main_window_id {
                    self.main_window_id = None;
                    self.flush_pending_saves(true);
                    if let Some(pid) = self.popup_window_id.take() {
                        return Task::batch([window::close(pid), iced::exit()]);
                    }
                    iced::exit()
                } else {
                    if Some(id) == self.popup_window_id {
                        self.popup_window_id = None;
                    }
                    Task::none()
                }
            }
            Message::TogglePopupPlayer => {
                let win_task = if let Some(pid) = self.popup_window_id.take() {
                    window::close(pid)
                } else {
                    let (pid, task) = window::open(crate::popup_window_settings());
                    self.popup_window_id = Some(pid);
                    task.discard()
                };
                Task::batch([win_task, self.preserve_settings_scroll()])
            }
            Message::DragPopupWindow => {
                if let Some(pid) = self.popup_window_id {
                    window::drag(pid)
                } else {
                    Task::none()
                }
            }
            Message::ClosePopupPlayer => {
                if let Some(pid) = self.popup_window_id.take() {
                    window::close(pid)
                } else {
                    Task::none()
                }
            }
            Message::DragWindow => {
                if let Some(id) = self.main_window_id {
                    window::drag(id)
                } else {
                    window::latest().and_then(window::drag)
                }
            }
            #[cfg(target_os = "linux")]
            Message::ResizeWindow(dir) => {
                if let Some(id) = self.main_window_id {
                    window::drag_resize(id, dir)
                } else {
                    window::latest().and_then(move |id| window::drag_resize(id, dir))
                }
            }
            Message::MinimizeWindow => {
                if let Some(id) = self.main_window_id {
                    window::minimize(id, true)
                } else {
                    window::latest().and_then(|id| window::minimize(id, true))
                }
            }
            Message::ToggleMaximizeWindow => {
                if let Some(id) = self.main_window_id {
                    window::toggle_maximize(id)
                } else {
                    window::latest().and_then(window::toggle_maximize)
                }
            }
            Message::CloseWindow => self.close_main_window(),
            Message::WindowHandleCaptured(hwnd) => {
                #[cfg(target_os = "windows")]
                {
                    if hwnd != 0 {
                        self.media_keys
                            .lock()
                            .init_with_hwnd(hwnd as *mut std::ffi::c_void);
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    let _ = hwnd;
                }
                Task::none()
            }

            Message::BackendReady(res) => match res {
                Ok(backend) => {
                    self.backend = Some(backend.clone());
                    self.backend_error = None;
                    if self.has_credentials() {
                        self.authenticate_task()
                    } else {
                        self.auth_state = AuthState::LoggedOut { error: None };
                        self.auth_submitting = false;
                        self.home_loading = false;
                        Task::none()
                    }
                }
                Err(err) => {
                    self.home_loading = false;
                    self.auth_submitting = false;
                    self.auth_state = AuthState::LoggedOut {
                        error: Some(format!("Backend init error: {err}")),
                    };
                    self.backend_error = Some(err.clone());
                    self.show_toast(format!("Backend init warning: {err}"), ToastKind::Error);
                    Task::none()
                }
            },
            Message::AuthCompleted(res) => {
                self.auth_submitting = false;
                self.web_login_running = false;
                self.ytm_account_loading = false;
                if !self.has_credentials() {
                    // Signed out while verification was still running.
                    return Task::none();
                }
                match res {
                    Ok(lib) => {
                        self.features.offline = false;
                        let cover_urls = collect_account_cover_urls(&lib);
                        self.ytm_account_lib = Some(lib);
                        self.device_oauth_code = None;
                        self.advanced_auth_open = false;
                        self.auth_state = AuthState::Authenticated;
                        self.show_toast("Connected to YouTube Music", ToastKind::Info);
                        let home_task = self.fetch_home_task();
                        let covers_task = self.preload_covers(cover_urls);
                        // A restored track's lyrics could not be looked up before.
                        let restored = self.current_track.clone().filter(|_| self.lyrics.is_none());
                        let lyrics_task = restored
                            .map_or_else(Task::none, |track| self.fetch_lyrics_task(&track));
                        Task::batch([home_task, covers_task, lyrics_task])
                    }
                    // Keeps listening to downloads.
                    Err(_) if self.features.offline => Task::none(),
                    Err(err) => {
                        self.auth_state = AuthState::LoggedOut {
                            error: Some(err.clone()),
                        };
                        self.home_loading = false;
                        Task::none()
                    }
                }
            }
            Message::StartYtmWebLogin { fresh } => {
                if self.web_login_running || self.auth_submitting {
                    return Task::none();
                }
                self.oauth_seq = self.oauth_seq.wrapping_add(1);
                self.device_oauth_code = None;
                self.web_login_running = true;
                if self.auth_state != AuthState::Authenticated {
                    self.auth_state = AuthState::LoggedOut { error: None };
                }

                let flag = if fresh {
                    "--auth-window-fresh"
                } else {
                    "--auth-window"
                };
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || run_auth_window_subprocess(flag))
                            .await
                            .map_err(|e| format!("Sign-in task interrupted: {e}"))?
                    },
                    Message::YtmWebLoginFinished,
                )
            }
            Message::YtmWebLoginFinished(res) => {
                self.web_login_running = false;
                match res {
                    Ok(Some(raw_cookie)) => {
                        let parsed = match parse_ytm_cookie_input(&raw_cookie) {
                            Ok(c) => c,
                            Err(e) => {
                                self.report_auth_error(e.to_string());
                                return Task::none();
                            }
                        };
                        self.settings.ytm_cookie = parsed.clone();
                        self.settings.ytm_oauth = None;
                        self.cookie_draft = parsed;
                        self.device_oauth_code = None;
                        self.save_settings_now();
                        self.authenticate_task()
                    }
                    Ok(None) => Task::none(),
                    Err(err) => {
                        self.report_auth_error(err);
                        Task::none()
                    }
                }
            }
            Message::StartDeviceOAuth => {
                let Some(backend) = self.backend.clone() else {
                    self.report_auth_error(
                        "Still connecting to YouTube Music; try again in a second.".to_string(),
                    );
                    // Startup may have failed (e.g. offline), so try again.
                    return if self.backend_error.take().is_some() {
                        self.init_backend_task()
                    } else {
                        Task::none()
                    };
                };
                self.oauth_seq = self.oauth_seq.wrapping_add(1);
                let seq = self.oauth_seq;
                self.device_oauth_code = None;
                self.auth_state = AuthState::LoggedOut { error: None };
                Task::perform(
                    async move { backend.request_device_code().await.map_err(|e| e.to_string()) },
                    move |result| Message::DeviceOAuthCodeReady { seq, result },
                )
            }
            Message::DeviceOAuthCodeReady { seq, result } => {
                if seq != self.oauth_seq {
                    return Task::none();
                }
                match result {
                    Ok((client, code)) => {
                        self.device_oauth_code =
                            Some((code.user_code.clone(), code.verification_url.clone()));
                        let Some(backend) = self.backend.clone() else {
                            return Task::none();
                        };
                        Task::perform(
                            async move {
                                backend
                                    .poll_device_oauth(client, code)
                                    .await
                                    .map_err(|e| e.to_string())
                            },
                            move |result| Message::DeviceOAuthTokenReady { seq, result },
                        )
                    }
                    Err(err) => {
                        self.auth_state = AuthState::LoggedOut {
                            error: Some(format!(
                                "Device Code sign-in failed ({err}). Google frequently blocks the TV Device Code client—please use \"Sign in with YouTube Music\" or paste cookies.txt instead."
                            )),
                        };
                        Task::none()
                    }
                }
            }
            Message::DeviceOAuthTokenReady { seq, result } => {
                if seq != self.oauth_seq {
                    return Task::none();
                }
                self.device_oauth_code = None;
                match result {
                    Ok(tokens) => {
                        self.settings.ytm_oauth = Some(tokens);
                        self.settings.ytm_cookie.clear();
                        self.cookie_draft.clear();
                        self.save_settings_now();
                        self.authenticate_task()
                    }
                    Err(err) => {
                        self.auth_state = AuthState::LoggedOut {
                            error: Some(format!(
                                "Device Code sign-in failed ({err}). Google frequently blocks the TV Device Code client—please use \"Sign in with YouTube Music\" or paste cookies.txt instead."
                            )),
                        };
                        Task::none()
                    }
                }
            }
            Message::ToggleAdvancedAuth => {
                self.advanced_auth_open = !self.advanced_auth_open;
                Task::none()
            }
            Message::OpenUrl(url) => {
                if open_external_url(&url) {
                    self.show_toast(format!("Opened {url}"), ToastKind::Info);
                } else {
                    self.show_toast(format!("Open {url} in your browser"), ToastKind::Info);
                }
                Task::none()
            }
            Message::SubmitYtmLogin => {
                let raw_input = self.cookie_draft.trim().to_string();
                let resolved_raw = if !raw_input.is_empty() && std::path::Path::new(&raw_input).is_file() {
                    match std::fs::read_to_string(&raw_input) {
                        Ok(content) => content,
                        Err(e) => {
                            self.report_auth_error(format!("Failed to read cookie file: {e}"));
                            return Task::none();
                        }
                    }
                } else {
                    raw_input
                };

                let parsed = match parse_ytm_cookie_input(&resolved_raw) {
                    Ok(c) => c,
                    Err(e) => {
                        self.report_auth_error(e.to_string());
                        return Task::none();
                    }
                };

                self.oauth_seq = self.oauth_seq.wrapping_add(1);
                self.device_oauth_code = None;
                self.settings.ytm_cookie = parsed.clone();
                self.settings.ytm_oauth = None;
                self.cookie_draft = parsed;
                self.save_settings_now();
                self.authenticate_task()
            }
            Message::LoadCookiesFile => {
                let data_dir = self.paths.data_dir.clone();
                Task::perform(
                    async move {
                        // May open a file dialog, so keep it off the UI thread.
                        tokio::task::spawn_blocking(move || find_cookies_file(&data_dir))
                            .await
                            .ok()
                            .flatten()
                    },
                    Message::CookiesFileLoaded,
                )
            }
            Message::CookiesFileLoaded(Some((path, content))) => {
                self.cookie_draft = content;
                self.show_toast(format!("Loaded {}", path.display()), ToastKind::Info);
                self.update(Message::SubmitYtmLogin)
            }
            Message::CookiesFileLoaded(None) => {
                self.report_auth_error(format!(
                    "No cookies.txt found in {}, Downloads, or working folder. Paste Cookie text or file path directly.",
                    self.paths.data_dir.display()
                ));
                Task::none()
            }
            Message::SignOutYtm => {
                self.clear_playback();
                self.ytm_account_lib = None;
                self.home_data = HomeFeedData::default();
                self.search_results = None;
                self.settings.ytm_cookie.clear();
                self.settings.ytm_oauth = None;
                self.cookie_draft.clear();
                self.paths.clear_webview_profile();
                self.save_settings_now();
                self.oauth_seq = self.oauth_seq.wrapping_add(1);
                self.device_oauth_code = None;
                self.web_login_running = false;
                self.advanced_auth_open = false;
                self.auth_submitting = false;
                self.auth_state = AuthState::LoggedOut { error: None };
                self.route = Route::Home;
                self.history_stack.clear();
                self.forward_stack.clear();
                self.cinema_mode = false;
                self.right_panel = None;
                self.displayed_right_panel = None;
                self.right_panel_anim = 0.0;
                self.view_transition = 1.0;
                if let Some(backend) = self.backend.clone() {
                    return Task::perform(
                        async move {
                            let _ = backend.set_credentials(String::new(), None).await;
                        },
                        |()| Message::Noop,
                    );
                }
                Task::none()
            }

            Message::Navigate(next) => {
                let focus_search = next == Route::Search;
                self.go_to(next);
                if focus_search {
                    return operation::focus(self.search_input_id.clone());
                }
                Task::none()
            }
            Message::NavigateBack => {
                if self.cinema_mode {
                    self.cinema_mode = false;
                    return Task::none();
                }
                let Some(prev) = self.history_stack.pop() else {
                    return Task::none();
                };
                self.forward_stack.push(self.route.clone());
                self.enter_route(prev);
                self.load_detail_if_stale()
            }
            Message::NavigateForward => {
                let Some(next) = self.forward_stack.pop() else {
                    return Task::none();
                };
                self.history_stack.push(self.route.clone());
                self.enter_route(next);
                self.load_detail_if_stale()
            }
            Message::CollectionFilterChanged(q) => {
                self.collection_filter = q;
                Task::none()
            }
            Message::SelectLibraryTab(tab) => {
                if self.library_tab != tab {
                    self.view_transition = 0.0;
                }
                self.library_tab = tab;
                if tab == LibraryTab::Account
                    && self.ytm_account_lib.is_none()
                    && self.has_credentials()
                {
                    return self.sync_account_library_task();
                }
                Task::none()
            }
            Message::ToggleSidebar => {
                self.settings.sidebar_compact = !self.settings.sidebar_compact;
                let _ = save_settings(&self.paths, &self.settings);
                Task::none()
            }
            Message::ToggleRightPanel(panel) => {
                if self.right_panel == Some(panel) {
                    self.right_panel = None;
                } else {
                    self.right_panel = Some(panel);
                    self.displayed_right_panel = Some(panel);
                }
                Task::none()
            }
            Message::ToggleCinemaMode => {
                self.cinema_mode = !self.cinema_mode;
                if self.cinema_mode {
                    self.displayed_cinema = true;
                }
                Task::none()
            }

            Message::RefreshHome => self.fetch_home_task(),
            Message::HomeLoaded(res) => {
                self.home_loading = false;
                match res {
                    Ok(data) => {
                        let urls = collect_home_cover_urls(&data);
                        self.home_data = data;
                        self.preload_covers(urls)
                    }
                    Err(e) => {
                        self.show_toast(format!("Failed to load Home feed: {e}"), ToastKind::Error);
                        Task::none()
                    }
                }
            }

            Message::OpenAlbum(id) => {
                self.go_to(Route::Album(id));
                self.load_detail()
            }
            Message::AlbumLoaded(seq, res) => {
                if !self.finish_detail(seq, res.is_ok()) {
                    return Task::none();
                }
                match res {
                    Ok(album) => {
                        let mut urls = Vec::new();
                        if let Some(u) = &album.thumbnail_url {
                            urls.push(u.clone());
                        }
                        for t in &album.tracks {
                            if let Some(u) = &t.thumbnail_url {
                                urls.push(u.clone());
                            }
                        }
                        self.current_album = Some(album);
                        self.preload_covers(urls)
                    }
                    Err(e) => {
                        self.show_toast(format!("Album load failed: {e}"), ToastKind::Error);
                        Task::none()
                    }
                }
            }

            Message::OpenArtist(id) => {
                self.go_to(Route::Artist(id));
                self.load_detail()
            }
            Message::ArtistLoaded(seq, res) => {
                if !self.finish_detail(seq, res.is_ok()) {
                    return Task::none();
                }
                match res {
                    Ok(artist) => {
                        let mut urls = Vec::new();
                        if let Some(u) = &artist.thumbnail_url {
                            urls.push(u.clone());
                        }
                        for t in artist.top_tracks.iter().take(12) {
                            if let Some(u) = &t.thumbnail_url {
                                urls.push(u.clone());
                            }
                        }
                        for a in artist.albums.iter().take(12) {
                            if let Some(u) = &a.thumbnail_url {
                                urls.push(u.clone());
                            }
                        }
                        for sa in artist.similar_artists.iter().take(10) {
                            if let Some(u) = &sa.thumbnail_url {
                                urls.push(u.clone());
                            }
                        }
                        self.current_artist = Some(artist);
                        self.preload_covers(urls)
                    }
                    Err(e) => {
                        self.show_toast(format!("Artist load failed: {e}"), ToastKind::Error);
                        Task::none()
                    }
                }
            }

            Message::OpenPlaylist { id, is_local } => {
                self.go_to(Route::Playlist { id, is_local });
                self.load_detail()
            }
            Message::PlaylistLoaded(seq, res) => {
                if !self.finish_detail(seq, res.is_ok()) {
                    return Task::none();
                }
                match res {
                    Ok(pl) => {
                        let mut urls = Vec::new();
                        if let Some(u) = &pl.thumbnail_url {
                            urls.push(u.clone());
                        }
                        for t in pl.tracks.iter().take(24) {
                            if let Some(u) = &t.thumbnail_url {
                                urls.push(u.clone());
                            }
                        }
                        self.current_playlist = Some(pl);
                        self.preload_covers(urls)
                    }
                    Err(e) => {
                        self.show_toast(format!("Playlist load failed: {e}"), ToastKind::Error);
                        Task::none()
                    }
                }
            }

            Message::OpenGenre { id, name } => {
                self.go_to(Route::Genre { id, name });
                self.load_detail()
            }
            Message::GenreLoaded(seq, res) => {
                if !self.finish_detail(seq, res.is_ok()) {
                    return Task::none();
                }
                match res {
                    Ok(genre) => {
                        let urls: Vec<String> = genre
                            .sections
                            .iter()
                            .flat_map(|(_, pls)| pls.iter().filter_map(|p| p.thumbnail_url.clone()))
                            .take(24)
                            .collect();
                        self.current_genre = Some(genre);
                        self.preload_covers(urls)
                    }
                    Err(e) => {
                        self.show_toast(format!("Genre load failed: {e}"), ToastKind::Error);
                        Task::none()
                    }
                }
            }

            Message::SearchInputChanged(q) => {
                self.search_query = q.clone();
                if q.trim().len() < 2 {
                    self.search_suggestions.clear();
                    return Task::none();
                }
                let Some(backend) = self.backend.clone() else {
                    return Task::none();
                };
                Task::perform(
                    async move {
                        let sug = backend.search_suggestions(&q).await;
                        (q, sug)
                    },
                    |(q, sug)| Message::SearchSuggestionsLoaded(q, sug),
                )
            }
            Message::SearchSuggestionsLoaded(q, sug) => {
                let already_searched = self.search_loading
                    || self.search_results.as_ref().is_some_and(|r| r.query == q.trim());
                if self.search_query == q && !already_searched {
                    self.search_suggestions = sug.into_iter().take(6).collect();
                }
                Task::none()
            }
            Message::SelectSearchCategory(cat) => {
                self.search_category = cat;
                if !self.search_query.trim().is_empty() {
                    return self.execute_search_task();
                }
                Task::none()
            }
            Message::SubmitSearch => {
                self.search_suggestions.clear();
                self.go_to(Route::Search);
                self.execute_search_task()
            }
            Message::SearchCompleted(seq, res) => {
                if seq != self.search_seq {
                    return Task::none();
                }
                self.search_loading = false;
                match res {
                    Ok(data) => {
                        let mut urls = Vec::new();
                        for t in data.tracks.iter().take(16) {
                            if let Some(u) = &t.thumbnail_url {
                                urls.push(u.clone());
                            }
                        }
                        for a in data.albums.iter().take(12) {
                            if let Some(u) = &a.thumbnail_url {
                                urls.push(u.clone());
                            }
                        }
                        for ar in data.artists.iter().take(8) {
                            if let Some(u) = &ar.thumbnail_url {
                                urls.push(u.clone());
                            }
                        }
                        for p in data.playlists.iter().take(8) {
                            if let Some(u) = &p.thumbnail_url {
                                urls.push(u.clone());
                            }
                        }
                        self.search_results = Some(data);
                        self.preload_covers(urls)
                    }
                    Err(e) => {
                        self.show_toast(format!("Search failed: {e}"), ToastKind::Error);
                        Task::none()
                    }
                }
            }

            Message::PlayListAt { tracks, index } => {
                if tracks.is_empty() {
                    return Task::none();
                }
                let clamped = index.min(tracks.len() - 1);
                self.play_list(tracks, clamped)
            }
            Message::PlayTrackWithRadio(track) => {
                let seed_id = track.id.clone();
                let play_task = self.replace_queue(vec![track], 0);
                let queue_gen = Some(self.queue_gen);
                if let Some(backend) = self.backend.clone() {
                    let radio_task = Task::perform(
                        async move {
                            backend
                                .get_radio_tracks(&seed_id)
                                .await
                                .map_err(|e| e.to_string())
                        },
                        move |result| Message::RadioLoaded { queue_gen, result },
                    );
                    return Task::batch([play_task, radio_task]);
                }
                play_task
            }
            Message::ShuffleList(mut tracks) => {
                if tracks.is_empty() {
                    return Task::none();
                }
                let mut rng = rand::rng();
                tracks.shuffle(&mut rng);
                self.shuffle_enabled = true;
                self.play_list(tracks, 0)
            }
            Message::PlayWave => {
                let mut pool: Vec<Track> = Vec::new();
                pool.extend(self.library.liked_tracks.iter().cloned());
                if let Some(acc) = &self.ytm_account_lib {
                    pool.extend(acc.liked_tracks.iter().cloned());
                    pool.extend(acc.history.iter().cloned());
                }
                pool.extend(self.home_data.chart_tracks.iter().cloned());
                for shelf in &self.home_data.shelves {
                    for item in &shelf.items {
                        if let crate::model::ShelfItem::Track(t) = item {
                            pool.push(t.clone());
                        }
                    }
                }
                if pool.is_empty() {
                    pool = self.library.history.iter().map(|h| h.track.clone()).collect();
                }
                if pool.is_empty() {
                    self.show_toast("Home Wave is still loading…", ToastKind::Info);
                    return Task::none();
                }
                let mut seen = HashSet::new();
                pool.retain(|t| seen.insert(t.id.clone()));
                let mut rng = rand::rng();
                pool.shuffle(&mut rng);
                pool.truncate(25);
                let play_task = self.replace_queue(pool, 0);
                let queue_gen = Some(self.queue_gen);
                if let Some(backend) = self.backend.clone() {
                    let radio_task = self.recommend(backend, move |result| {
                        Message::RadioLoaded { queue_gen, result }
                    });
                    return Task::batch([play_task, radio_task]);
                }
                play_task
            }
            Message::PlayNext(track) => {
                let insert_at = self.queue_index.map(|i| i + 1).unwrap_or(0).min(self.queue.len());
                let order_at = self.shuffle_position().map_or(0, |p| p + 1);
                self.queue.insert(insert_at, track.clone());
                self.queue_origin.seeds.push(track.id.clone());
                shuffle_insert(&mut self.shuffle_order, insert_at, order_at);
                self.show_toast(format!("Playing \"{}\" next", track.title), ToastKind::Info);
                self.preload_track_cover(&track)
            }
            Message::AddToQueue(track) => {
                self.append_to_queue([track.clone()]);
                self.queue_origin.seeds.push(track.id.clone());
                if self.queue_index.is_none() {
                    self.queue_index = Some(0);
                    self.rebuild_shuffle(Some(0));
                    return self.start_current_queue_track();
                }
                self.show_toast(format!("Added \"{}\" to queue", track.title), ToastKind::Info);
                self.preload_track_cover(&track)
            }
            Message::AddListToQueue(tracks) => {
                if tracks.is_empty() {
                    return Task::none();
                }
                let count = tracks.len();
                let was_empty = self.queue_index.is_none();
                let covers: Vec<String> = tracks.iter().filter_map(|t| t.thumbnail_url.clone()).take(10).collect();
                self.queue_origin.seeds.extend(tracks.iter().map(|t| t.id.clone()));
                self.append_to_queue(tracks);
                if was_empty {
                    self.queue_index = Some(0);
                    self.rebuild_shuffle(Some(0));
                    return Task::batch([self.start_current_queue_track(), self.preload_covers(covers)]);
                }
                self.show_toast(format!("Added {count} tracks to queue"), ToastKind::Info);
                self.preload_covers(covers)
            }
            Message::MoveQueueItem { from, to } => {
                if from < self.queue.len() && to < self.queue.len() && from != to {
                    let item = self.queue.remove(from);
                    self.queue.insert(to, item);
                    for idx in self.queue_index.iter_mut().chain(&mut self.shuffle_order) {
                        *idx = adjust_index_after_move(*idx, from, to);
                    }
                }
                Task::none()
            }
            Message::RemoveQueueItem(idx) => {
                if idx >= self.queue.len() {
                    return Task::none();
                }
                // With shuffle on, the track after this one is not `idx + 1`.
                let next_shuffled = self
                    .shuffle_enabled
                    .then(|| self.shuffle_position())
                    .flatten()
                    .and_then(|p| self.shuffle_order.get(p + 1).copied())
                    .map(|n| if n > idx { n - 1 } else { n });
                self.queue.remove(idx);
                shuffle_remove(&mut self.shuffle_order, idx);
                if self.queue.is_empty() {
                    self.clear_playback();
                    return Task::none();
                }
                match self.queue_index {
                    Some(curr) if idx < curr => self.queue_index = Some(curr - 1),
                    Some(curr) if idx == curr => {
                        self.queue_index =
                            Some(next_shuffled.unwrap_or(curr.min(self.queue.len() - 1)));
                        return self.start_current_queue_track();
                    }
                    _ => {}
                }
                Task::none()
            }
            Message::ClearQueue => {
                if let Some(curr) = self.current_track.clone() {
                    self.queue = vec![curr];
                    self.queue_index = Some(0);
                    self.rebuild_shuffle(Some(0));
                } else {
                    self.queue.clear();
                    self.queue_index = None;
                    self.shuffle_order.clear();
                }
                self.queue_origin = QueueOrigin {
                    playlist_id: None,
                    seeds: self.queue.iter().map(|t| t.id.clone()).collect(),
                };
                // Drop radio tracks still being fetched for the old queue.
                self.queue_gen += 1;
                Task::none()
            }
            Message::StartRadio(video_id) => {
                let Some(backend) = self.backend.clone() else {
                    return Task::none();
                };
                self.show_toast("Building track radio…", ToastKind::Info);
                Task::perform(
                    async move {
                        backend
                            .get_radio_tracks(&video_id)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    |result| Message::RadioLoaded { queue_gen: None, result },
                )
            }
            Message::StartArtistRadio(radio_id) => {
                let Some(backend) = self.backend.clone() else {
                    return Task::none();
                };
                self.show_toast("Starting artist radio…", ToastKind::Info);
                Task::perform(
                    async move {
                        backend
                            .get_artist_radio(&radio_id)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    |result| Message::RadioLoaded { queue_gen: None, result },
                )
            }
            Message::RadioLoaded { queue_gen, .. }
                if queue_gen.is_some_and(|g| g != self.queue_gen) =>
            {
                Task::none()
            }
            Message::RadioLoaded { queue_gen, result } => match result {
                Ok(tracks) if !tracks.is_empty() => {
                    let count = tracks.len();
                    let requested_while_idle =
                        queue_gen.is_none() && self.status == PlaybackStatus::Stopped;
                    if requested_while_idle || self.queue.is_empty() {
                        self.show_toast(format!("Loaded {count} radio tracks"), ToastKind::Info);
                        self.replace_queue(tracks, 0)
                    } else {
                        let added = self.without_queued(tracks);
                        let n = added.len();
                        let urls: Vec<String> = added
                            .iter()
                            .filter_map(|t| t.thumbnail_url.clone())
                            .take(12)
                            .collect();
                        self.append_to_queue(added);
                        if n > 0 {
                            self.show_toast(
                                format!("Queued {n} radio tracks"),
                                ToastKind::Info,
                            );
                        }
                        self.preload_covers(urls)
                    }
                }
                Ok(_) => {
                    self.show_toast("No radio tracks available", ToastKind::Info);
                    Task::none()
                }
                Err(e) => {
                    self.show_toast(format!("Radio failed: {e}"), ToastKind::Error);
                    Task::none()
                }
            },
            Message::AutoplayLoaded { seq, result } => {
                if seq != self.play_seq {
                    // Something else was started in the meantime.
                    return Task::none();
                }
                match result {
                    Ok(tracks) => {
                        let added = self.without_queued(tracks);
                        self.append_to_queue(added);
                    }
                    Err(e) => self.show_toast(format!("Autoplay failed: {e}"), ToastKind::Error),
                }
                if let Some(next) = self.next_queue_index(false) {
                    self.queue_index = Some(next);
                    return self.start_current_queue_track();
                }
                self.audio.send(AudioCommand::FinishQueue);
                Task::none()
            }

            Message::StreamResolved { seq, track, result } => {
                if seq != self.play_seq {
                    return Task::none();
                }
                self.resolving = false;
                match result {
                    Ok(stream) => {
                        let cache_path = if let Some((path, _)) = self.downloads.get(&track.id) {
                            Some(path)
                        } else if self.settings.max_audio_cache_mb > 0 {
                            Some(self.paths.audio_path(
                                &track.id,
                                stream.itag,
                                &stream.container_ext,
                            ))
                        } else {
                            None
                        };
                        if self.duration_ms == 0 {
                            if let Some(ms) = stream.duration_ms {
                                self.duration_ms = ms;
                            }
                        }
                        self.current_codec_label = Some(stream.codec_label.clone());
                        let started_task = self.track_started(&track);
                        self.audio.send(AudioCommand::PlayStream {
                            track,
                            stream,
                            cache_path,
                        });
                        if let Some(ms) = self.features.pending_seek_ms.take() {
                            self.audio.send(AudioCommand::SeekMs(ms));
                        }
                        let paths = self.paths.clone();
                        let max_mb = self.settings.max_audio_cache_mb;
                        let prune_task = Task::perform(
                            async move {
                                let _ = tokio::task::spawn_blocking(move || {
                                    prune_audio_cache(&paths, max_mb);
                                })
                                .await;
                            },
                            |()| Message::Noop,
                        );
                        return Task::batch([started_task, prune_task]);
                    }
                    Err(e) => {
                        // The previous track may still be playing.
                        self.audio.send(AudioCommand::Stop);
                        self.status = PlaybackStatus::Stopped;
                        self.show_toast(format!("Playback failed: {e}"), ToastKind::Error);
                    }
                }
                Task::none()
            }

            Message::TogglePlayPause => {
                match self.status {
                    PlaybackStatus::Playing => self.audio.send(AudioCommand::Pause),
                    PlaybackStatus::Paused => self.audio.send(AudioCommand::Resume),
                    PlaybackStatus::Stopped => {
                        if !self.queue.is_empty() {
                            self.queue_index.get_or_insert(0);
                            let resume_ms = self.features.resume_ms.unwrap_or(0);
                            return self.start_queue_track_at(resume_ms);
                        }
                    }
                    PlaybackStatus::Loading => {}
                }
                Task::none()
            }
            Message::NextTrack => self.advance_track(true),
            Message::PrevTrack => {
                if self.position_ms > 3500 {
                    return self.update(Message::SeekToMs(0));
                }
                self.prev_track()
            }
            Message::ToggleShuffle => {
                self.shuffle_enabled = !self.shuffle_enabled;
                self.rebuild_shuffle(self.queue_index);
                Task::none()
            }
            Message::CycleRepeat => {
                self.repeat_mode = self.repeat_mode.next();
                Task::none()
            }
            Message::SeekChanged(frac) => {
                self.seeking_preview = Some(frac.clamp(0.0, 1.0));
                Task::none()
            }
            Message::SeekReleased => {
                if let Some(frac) = self.seeking_preview.take() {
                    if self.duration_ms > 0 {
                        let target_ms = (f64::from(frac) * self.duration_ms as f64) as u64;
                        return self.update(Message::SeekToMs(target_ms));
                    }
                }
                Task::none()
            }
            Message::SeekToMs(ms) => {
                if self.features.resume_ms.is_some() && self.duration_ms > 0 {
                    self.set_resume_position(ms.min(self.duration_ms));
                    return Task::none();
                }
                if self.resolving || self.status == PlaybackStatus::Stopped {
                    return Task::none();
                }
                let ms = if self.duration_ms > 0 {
                    ms.min(self.duration_ms)
                } else {
                    ms
                };
                self.position_ms = ms;
                self.smooth_position_ms = ms as f64;
                self.audio.send(AudioCommand::SeekMs(ms));
                self.media_keys.lock().update_playback(self.status, ms);
                self.sync_discord_presence();
                Task::none()
            }
            Message::VolumeChanged(v) => {
                if !v.is_finite() {
                    return Task::none();
                }
                let vol = v.clamp(0.0, 1.0);
                self.settings.volume = vol;
                if self.muted && vol > 0.0 {
                    self.muted = false;
                    self.audio.send(AudioCommand::SetMuted(false));
                }
                self.audio.send(AudioCommand::SetVolume(vol));
                self.media_keys.lock().set_volume(vol);
                self.settings_dirty = true;
                Task::none()
            }
            Message::ToggleMute => {
                self.muted = !self.muted;
                self.audio.send(AudioCommand::SetMuted(self.muted));
                Task::none()
            }

            Message::AudioEvt(evt) => match evt {
                AudioEvent::StateChanged {
                    status,
                    track_id,
                    codec_label,
                } => {
                    if let (Some(evt_id), Some(cur)) = (track_id.as_deref(), self.current_track.as_ref()) {
                        if evt_id != cur.id {
                            return Task::none();
                        }
                    }
                    if self.resolving {
                        // Still about the track being replaced.
                        return Task::none();
                    }
                    self.status = status;
                    if status == PlaybackStatus::Stopped {
                        self.position_ms = 0;
                        self.smooth_position_ms = 0.0;
                    }
                    if codec_label.is_some() {
                        self.current_codec_label = codec_label;
                    }
                    self.media_keys
                        .lock()
                        .update_playback(status, self.position_ms);
                    self.sync_discord_presence();
                    Task::none()
                }
                AudioEvent::Progress {
                    track_id,
                    position_ms,
                    duration_ms,
                    buffered_ratio,
                    spectrum,
                } => {
                    if self.resolving
                        || self.current_track.as_ref().is_none_or(|t| t.id != track_id)
                    {
                        // The previous track keeps playing while the next resolves.
                        return Task::none();
                    }
                    let delta = position_ms.saturating_sub(self.position_ms);
                    if delta > 0 && delta < 1500 && self.status == PlaybackStatus::Playing {
                        self.listen_accum_ms += delta;
                        self.features.heard_ms += delta;
                        if self.listen_accum_ms >= 5000 {
                            let secs = self.listen_accum_ms / 1000;
                            self.listen_accum_ms %= 1000;
                            self.library.add_listen_secs(&track_id, secs);
                            self.library_dirty_since
                                .get_or_insert_with(std::time::Instant::now);
                        }
                    }
                    self.position_ms = position_ms;
                    self.smooth_position_ms = position_ms as f64;
                    if duration_ms > 0 {
                        self.duration_ms = duration_ms;
                    }
                    self.buffered_ratio = buffered_ratio;
                    self.spectrum = spectrum;

                    let progress_task = self.track_progress();

                    // Auto-scroll synced lyrics when active line advances
                    if self.settings.lyrics_auto_scroll && self.lyrics_visible() {
                        if let Some(lyrics) = &self.lyrics {
                            if lyrics.is_synced() {
                                let eff_ms = (position_ms as i64 + self.settings.lyrics_offset_ms)
                                    .max(0) as u64;
                                let active_idx = lyrics.active_line_index(eff_ms);
                                if active_idx != self.last_scrolled_lyric {
                                    self.last_scrolled_lyric = active_idx;
                                    if let Some(idx) = active_idx {
                                        let scroll_task = crate::ui::scroll::reveal(
                                            self.lyrics_scroll_id.clone(),
                                            crate::ui::views::lyrics_line_id(idx),
                                        );
                                        return Task::batch([progress_task, scroll_task]);
                                    }
                                }
                            }
                        }
                    }
                    progress_task
                }
                AudioEvent::TrackFinished(tid) => {
                    if !self.resolving
                        && self.current_track.as_ref().is_some_and(|t| t.id == tid)
                    {
                        if self.sleep_after_track() {
                            return Task::none();
                        }
                        if self.repeat_mode == RepeatMode::One {
                            self.position_ms = 0;
                            self.smooth_position_ms = 0.0;
                            self.audio.send(AudioCommand::Restart);
                            self.reset_scrobble();
                            return self.announce_now_playing();
                        }
                        return self.advance_track(false);
                    }
                    Task::none()
                }
                AudioEvent::Error(e) => {
                    self.show_toast(e, ToastKind::Error);
                    Task::none()
                }
                AudioEvent::DevicesUpdated(devs) => {
                    self.output_devices = devs;
                    Task::none()
                }
            },

            Message::MediaKeyEvt(evt) => match evt {
                MediaControlEvent::Play if self.status != PlaybackStatus::Playing => {
                    self.update(Message::TogglePlayPause)
                }
                MediaControlEvent::Pause if self.status == PlaybackStatus::Playing => {
                    self.update(Message::TogglePlayPause)
                }
                MediaControlEvent::Toggle => self.update(Message::TogglePlayPause),
                MediaControlEvent::Next => self.update(Message::NextTrack),
                MediaControlEvent::Previous => self.update(Message::PrevTrack),
                MediaControlEvent::Stop => {
                    self.halt_playback();
                    Task::none()
                }
                MediaControlEvent::Seek(dir) => {
                    let delta: i64 = match dir {
                        souvlaki::SeekDirection::Forward => 10_000,
                        souvlaki::SeekDirection::Backward => -10_000,
                    };
                    let next = (self.position_ms as i64 + delta).max(0) as u64;
                    self.update(Message::SeekToMs(next))
                }
                MediaControlEvent::SeekBy(dir, dur) => {
                    let ms = dur.as_millis() as i64;
                    let delta = match dir {
                        souvlaki::SeekDirection::Forward => ms,
                        souvlaki::SeekDirection::Backward => -ms,
                    };
                    let next = (self.position_ms as i64 + delta).max(0) as u64;
                    self.update(Message::SeekToMs(next))
                }
                MediaControlEvent::SetPosition(pos) => {
                    self.update(Message::SeekToMs(pos.0.as_millis() as u64))
                }
                MediaControlEvent::Raise => self.show_main_window(),
                MediaControlEvent::Quit => self.quit(),
                MediaControlEvent::SetVolume(v) => {
                    self.update(Message::VolumeChanged(v as f32))
                }
                _ => Task::none(),
            },

            Message::GlobalEvent(evt, status) => {
                if status == event::Status::Captured
                    || self.auth_state != AuthState::Authenticated
                {
                    return Task::none();
                }
                if let event::Event::Keyboard(keyboard::Event::KeyPressed {
                    key, modifiers, ..
                }) = evt
                {
                    if modifiers.control() && matches!(key.as_ref(), Key::Character("k") | Key::Character("K")) {
                        return self.update(Message::Navigate(Route::Search));
                    }
                    if modifiers.control() || modifiers.alt() || modifiers.logo() {
                        return Task::none();
                    }
                    match key.as_ref() {
                        Key::Named(key::Named::Space) => {
                            return self.update(Message::TogglePlayPause);
                        }
                        Key::Named(key::Named::ArrowLeft) => {
                            let target = self.position_ms.saturating_sub(5000);
                            return self.update(Message::SeekToMs(target));
                        }
                        Key::Named(key::Named::ArrowRight) => {
                            return self.update(Message::SeekToMs(self.position_ms + 5000));
                        }
                        Key::Named(key::Named::ArrowUp) if modifiers == Modifiers::NONE => {
                            return self.update(Message::VolumeChanged(self.settings.volume + 0.05));
                        }
                        Key::Named(key::Named::ArrowDown) if modifiers == Modifiers::NONE => {
                            return self.update(Message::VolumeChanged(self.settings.volume - 0.05));
                        }
                        Key::Named(key::Named::Escape) => {
                            if self.add_to_playlist_modal.is_some() {
                                self.add_to_playlist_modal = None;
                            } else if self.cinema_mode {
                                self.cinema_mode = false;
                            }
                        }
                        Key::Character("/") | Key::Character("f") | Key::Character("F")
                            if modifiers == Modifiers::NONE =>
                        {
                            return self.update(Message::Navigate(Route::Search));
                        }
                        Key::Character("m") | Key::Character("M") => {
                            return self.update(Message::ToggleMute);
                        }
                        Key::Character("l") | Key::Character("L") => {
                            return self.update(Message::ToggleRightPanel(RightPanel::Lyrics));
                        }
                        Key::Character("q") | Key::Character("Q") => {
                            return self.update(Message::ToggleRightPanel(RightPanel::Queue));
                        }
                        Key::Character("n") | Key::Character("N") => {
                            return self.update(Message::NextTrack);
                        }
                        Key::Character("p") | Key::Character("P") => {
                            return self.update(Message::PrevTrack);
                        }
                        _ => {}
                    }
                }
                Task::none()
            }

            Message::LyricsLoaded { track_id, result } => {
                if self.current_track.as_ref().map(|t| t.id.as_str()) == Some(track_id.as_str()) {
                    self.lyrics_loading = false;
                    self.last_scrolled_lyric = None;
                    if let Some(data) = &result {
                        if data.source != LyricsSource::None {
                            save_cached_lyrics(&self.paths, data);
                        }
                    }
                    self.lyrics = result;
                    return self.load_lyrics_extras();
                }
                Task::none()
            }
            Message::NudgeLyricsOffset(delta) => {
                self.settings.lyrics_offset_ms =
                    (self.settings.lyrics_offset_ms + delta).clamp(-15_000, 15_000);
                let _ = save_settings(&self.paths, &self.settings);
                Task::none()
            }

            Message::CoverColors { url, colors } => {
                let current = self.current_track.as_ref().and_then(|t| t.thumbnail_url.as_ref());
                // No colours yet means the cover is still downloading.
                if colors.is_some() && current == Some(&url) {
                    self.cover_colors = colors;
                }
                Task::none()
            }
            Message::CoverLoaded { url, bytes } => {
                self.cover_pending.remove(&url);
                if let Some(bytes) = bytes {
                    self.covers
                        .insert(url.clone(), iced_image::Handle::from_bytes(bytes));

                    if self
                        .current_track
                        .as_ref()
                        .and_then(|t| t.thumbnail_url.as_deref())
                        == Some(url.as_str())
                    {
                        let cover_path = self.paths.cover_path(&url);
                        self.media_keys
                            .lock()
                            .update_metadata(self.current_track.as_ref(), Some(&cover_path));
                        return self.refresh_cover_colors();
                    }
                }
                Task::none()
            }

            Message::ToggleLike(track) => {
                let liked = !self.is_liked(&track.id);
                let sync_task = self.set_liked(&track, liked);
                self.show_toast(
                    if liked {
                        format!("Liked \"{}\"", track.title)
                    } else {
                        format!("Removed \"{}\" from Liked Songs", track.title)
                    },
                    ToastKind::Info,
                );
                sync_task
            }
            Message::ToggleSaveAlbum(album) => {
                let saved = self.library.toggle_save_album(album.clone());
                let _ = save_library(&self.paths, &self.library);
                self.show_toast(
                    if saved {
                        format!("Saved album \"{}\"", album.title)
                    } else {
                        format!("Removed album \"{}\"", album.title)
                    },
                    ToastKind::Info,
                );
                Task::none()
            }
            Message::ToggleSaveArtist(artist) => {
                let saved = self.library.toggle_save_artist(artist.clone());
                let _ = save_library(&self.paths, &self.library);
                self.show_toast(
                    if saved {
                        format!("Following {}", artist.name)
                    } else {
                        format!("Unfollowed {}", artist.name)
                    },
                    ToastKind::Info,
                );
                Task::none()
            }
            Message::OpenAddToPlaylist(track) => {
                let playlists_task = self.load_account_playlists(&track.id);
                self.add_to_playlist_modal = Some(track);
                self.new_playlist_name.clear();
                playlists_task
            }
            Message::CloseAddToPlaylist => {
                self.add_to_playlist_modal = None;
                Task::none()
            }
            Message::AddTrackToLocalPlaylist { playlist_id, track } => {
                if let Some(pl) = self.library.playlists.iter_mut().find(|p| p.id == playlist_id) {
                    if !pl.tracks.iter().any(|t| t.id == track.id) {
                        pl.tracks.push(track.clone());
                        let name = pl.name.clone();
                        let _ = save_library(&self.paths, &self.library);
                        self.refresh_open_local_playlist(&playlist_id);
                        self.show_toast(
                            format!("Added \"{}\" to \"{}\"", track.title, name),
                            ToastKind::Info,
                        );
                    } else {
                        self.show_toast("Track is already in playlist", ToastKind::Info);
                    }
                }
                self.add_to_playlist_modal = None;
                Task::none()
            }
            Message::NewPlaylistNameChanged(name) => {
                self.new_playlist_name = name;
                Task::none()
            }
            Message::CreateLocalPlaylist(initial_track) => {
                let name = self.new_playlist_name.trim().to_string();
                if name.is_empty() {
                    return Task::none();
                }
                let id = format!("local_{}", chrono::Utc::now().timestamp_millis());
                let tracks = initial_track.into_iter().collect::<Vec<_>>();
                self.library.playlists.insert(
                    0,
                    LocalPlaylist {
                        id: id.clone(),
                        name: name.clone(),
                        description: String::new(),
                        created_at: chrono::Utc::now().timestamp(),
                        tracks,
                    },
                );
                let _ = save_library(&self.paths, &self.library);
                self.new_playlist_name.clear();
                self.add_to_playlist_modal = None;
                self.show_toast(format!("Created playlist \"{name}\""), ToastKind::Info);
                Task::none()
            }
            Message::DeleteLocalPlaylist(id) => {
                self.library.playlists.retain(|p| p.id != id);
                let _ = save_library(&self.paths, &self.library);
                let deleted = Route::Playlist { id, is_local: true };
                self.history_stack.retain(|r| *r != deleted);
                self.forward_stack.retain(|r| *r != deleted);
                if self.route == deleted {
                    self.route = Route::Playlists;
                }
                self.show_toast("Playlist deleted", ToastKind::Info);
                Task::none()
            }
            Message::RemoveFromLocalPlaylist { playlist_id, index } => {
                if let Some(pl) = self.library.playlists.iter_mut().find(|p| p.id == playlist_id) {
                    if index < pl.tracks.len() {
                        pl.tracks.remove(index);
                        let _ = save_library(&self.paths, &self.library);
                        self.refresh_open_local_playlist(&playlist_id);
                    }
                }
                Task::none()
            }
            Message::MoveLocalPlaylistTrack {
                playlist_id,
                from,
                to,
            } => {
                if let Some(pl) = self.library.playlists.iter_mut().find(|p| p.id == playlist_id) {
                    if from < pl.tracks.len() && to < pl.tracks.len() && from != to {
                        let t = pl.tracks.remove(from);
                        pl.tracks.insert(to, t);
                        let _ = save_library(&self.paths, &self.library);
                        self.refresh_open_local_playlist(&playlist_id);
                    }
                }
                Task::none()
            }
            Message::CloneYtmPlaylistToLocal(detail) => {
                let id = format!("local_{}", chrono::Utc::now().timestamp_millis());
                let title = detail.title.clone();
                self.library.playlists.insert(
                    0,
                    LocalPlaylist {
                        id,
                        name: title.clone(),
                        description: detail.description.unwrap_or_default(),
                        created_at: chrono::Utc::now().timestamp(),
                        tracks: detail.tracks,
                    },
                );
                let _ = save_library(&self.paths, &self.library);
                self.show_toast(format!("Saved \"{title}\" to your playlists"), ToastKind::Info);
                Task::none()
            }
            Message::SaveQueueAsPlaylist => {
                if self.queue.is_empty() {
                    return Task::none();
                }
                let id = format!("local_{}", chrono::Utc::now().timestamp_millis());
                let name = format!("Queue Mix {}", self.library.playlists.len() + 1);
                self.library.playlists.insert(
                    0,
                    LocalPlaylist {
                        id,
                        name: name.clone(),
                        description: "Saved from playback queue".to_string(),
                        created_at: chrono::Utc::now().timestamp(),
                        tracks: self.queue.clone(),
                    },
                );
                let _ = save_library(&self.paths, &self.library);
                self.show_toast(format!("Saved queue as \"{name}\""), ToastKind::Info);
                Task::none()
            }
            Message::SyncYtmAccountLibrary => self.sync_account_library_task(),
            Message::YtmAccountLibraryLoaded(res) => {
                self.ytm_account_loading = false;
                match res {
                    Ok(lib) => {
                        let cover_urls = collect_account_cover_urls(&lib);
                        self.ytm_account_lib = Some(lib);
                        self.show_toast("Synced YouTube Music library", ToastKind::Info);
                        return self.preload_covers(cover_urls);
                    }
                    Err(e) => {
                        self.show_toast(format!("Account sync failed: {e}"), ToastKind::Error);
                    }
                }
                Task::none()
            }

            // Settings
            Message::SetAudioQuality(q) => {
                self.settings.audio_quality = q;
                let _ = save_settings(&self.paths, &self.settings);
                self.preserve_settings_scroll()
            }
            Message::SetOutputDevice(dev) => {
                let target = if dev == "System Default" {
                    None
                } else {
                    Some(dev)
                };
                self.settings.output_device = target.clone();
                self.audio.send(AudioCommand::SetOutputDevice(target));
                let _ = save_settings(&self.paths, &self.settings);
                self.preserve_settings_scroll()
            }
            Message::RefreshOutputDevices => {
                self.audio.send(AudioCommand::RefreshDevices);
                self.preserve_settings_scroll()
            }
            Message::ToggleNormalization(v) => {
                self.settings.normalize_loudness = v;
                self.audio.send(AudioCommand::SetNormalization(v));
                let _ = save_settings(&self.paths, &self.settings);
                self.preserve_settings_scroll()
            }
            Message::SetCrossfadeSecs(s) => {
                self.settings.crossfade_secs = s;
                self.audio.send(AudioCommand::SetCrossfadeSecs(s));
                let _ = save_settings(&self.paths, &self.settings);
                self.preserve_settings_scroll()
            }
            Message::ToggleAutoplayRadio(v) => {
                self.settings.autoplay_radio = v;
                let _ = save_settings(&self.paths, &self.settings);
                self.preserve_settings_scroll()
            }
            Message::ToggleLrclib(v) => {
                self.settings.lrclib_enabled = v;
                let _ = save_settings(&self.paths, &self.settings);
                self.preserve_settings_scroll()
            }
            Message::ToggleYtmLyricsFallback(v) => {
                self.settings.ytm_lyrics_fallback = v;
                let _ = save_settings(&self.paths, &self.settings);
                self.preserve_settings_scroll()
            }
            Message::ToggleLyricsAutoScroll(v) => {
                self.settings.lyrics_auto_scroll = v;
                let _ = save_settings(&self.paths, &self.settings);
                self.preserve_settings_scroll()
            }
            Message::SetLyricsFontSize(sz) => {
                self.settings.lyrics_font_size = sz.clamp(16, 42);
                let _ = save_settings(&self.paths, &self.settings);
                self.preserve_settings_scroll()
            }
            Message::SetAccentMode(m) => {
                self.settings.accent_mode = m;
                let _ = save_settings(&self.paths, &self.settings);
                self.preserve_settings_scroll()
            }
            Message::SetUiMode(mode) => {
                self.settings.ui_mode = mode;
                let _ = save_settings(&self.paths, &self.settings);
                self.preserve_settings_scroll()
            }
            Message::SetUiFont(font) => {
                self.settings.ui_font = font;
                let _ = save_settings(&self.paths, &self.settings);
                self.preserve_settings_scroll()
            }
            Message::ToggleEqEnabled(v) => {
                self.settings.eq_enabled = v;
                self.audio.send(AudioCommand::SetEq {
                    enabled: self.settings.eq_enabled,
                    gains: self.settings.eq_gains,
                });
                let _ = save_settings(&self.paths, &self.settings);
                self.preserve_settings_scroll()
            }
            Message::SetEqPreset(preset) => {
                self.settings.eq_preset = preset;
                if preset != EqPreset::Custom {
                    self.settings.eq_gains = preset.gains();
                    self.settings.eq_enabled = preset != EqPreset::Flat;
                }
                self.audio.send(AudioCommand::SetEq {
                    enabled: self.settings.eq_enabled,
                    gains: self.settings.eq_gains,
                });
                let _ = save_settings(&self.paths, &self.settings);
                self.preserve_settings_scroll()
            }
            Message::SetEqBand { band, db } => {
                if band < EQ_BANDS {
                    self.settings.eq_gains[band] = (db * 2.0).round() / 2.0;
                    self.settings.eq_preset = EqPreset::Custom;
                    self.settings.eq_enabled = true;
                    self.audio.send(AudioCommand::SetEq {
                        enabled: self.settings.eq_enabled,
                        gains: self.settings.eq_gains,
                    });
                    self.settings_dirty = true;
                }
                self.preserve_settings_scroll()
            }
            Message::ResetEq => {
                self.settings.eq_preset = EqPreset::Flat;
                self.settings.eq_gains = [0.0; EQ_BANDS];
                self.settings.eq_enabled = false;
                self.audio.send(AudioCommand::SetEq {
                    enabled: false,
                    gains: self.settings.eq_gains,
                });
                let _ = save_settings(&self.paths, &self.settings);
                self.preserve_settings_scroll()
            }
            Message::ToggleDiscordRpc(v) => {
                self.settings.discord_rpc_enabled = v;
                let _ = save_settings(&self.paths, &self.settings);
                self.sync_discord_presence();
                self.preserve_settings_scroll()
            }
            Message::SettingsScrolled(y) => {
                self.settings_scroll_y = y;
                Task::none()
            }
            Message::ToggleAmbientBackdrop(v) => {
                self.settings.ambient_backdrop = v;
                let _ = save_settings(&self.paths, &self.settings);
                self.preserve_settings_scroll()
            }
            Message::ToggleGradientFromCover(v) => {
                self.settings.gradient_from_cover = v;
                let _ = save_settings(&self.paths, &self.settings);
                Task::batch([self.refresh_cover_colors(), self.preserve_settings_scroll()])
            }
            Message::ToggleVisualizer(v) => {
                self.settings.visualizer_enabled = v;
                let _ = save_settings(&self.paths, &self.settings);
                self.preserve_settings_scroll()
            }
            Message::ToggleAutoUpdateCheck(v) => {
                self.settings.auto_check_updates = v;
                if v {
                    self.settings.update_remind_after_ts = None;
                }
                let _ = save_settings(&self.paths, &self.settings);
                self.preserve_settings_scroll()
            }
            Message::SetChartCountry(cc) => {
                self.settings.chart_country = cc;
                let _ = save_settings(&self.paths, &self.settings);
                self.fetch_home_task()
            }
            Message::CookieInputChanged(c) => {
                self.cookie_draft = c;
                Task::none()
            }
            Message::SetMaxCacheMb(mb) => {
                self.settings.max_audio_cache_mb = mb;
                prune_audio_cache(&self.paths, mb);
                self.refresh_cache_usage();
                let _ = save_settings(&self.paths, &self.settings);
                Task::none()
            }
            Message::ClearCaches => {
                clear_all_caches(&self.paths);
                self.refresh_cache_usage();
                self.show_toast("Cleared audio, cover, and lyrics caches", ToastKind::Info);
                Task::none()
            }
            Message::ExportLibraryJson => {
                let export_path = self.paths.data_dir.join("tuner_library_backup.json");
                match serde_json::to_string_pretty(&self.library)
                    .ok()
                    .and_then(|s| std::fs::write(&export_path, s).ok())
                {
                    Some(_) => self.show_toast(
                        format!("Exported to {}", export_path.display()),
                        ToastKind::Info,
                    ),
                    None => self.show_toast("Export failed", ToastKind::Error),
                }
                Task::none()
            }
            Message::ImportLibraryJson => {
                let import_path = self.paths.data_dir.join("tuner_library_backup.json");
                match std::fs::read_to_string(&import_path)
                    .ok()
                    .and_then(|s| serde_json::from_str::<LibraryData>(&s).ok())
                {
                    Some(lib) => {
                        self.library = lib;
                        let _ = save_library(&self.paths, &self.library);
                        self.show_toast("Imported backup library", ToastKind::Info);
                    }
                    None => self.show_toast(
                        format!("No valid backup at {}", import_path.display()),
                        ToastKind::Error,
                    ),
                }
                Task::none()
            }
            Message::CheckForUpdates => {
                if resolve_update_endpoint().is_none() {
                    self.show_toast(
                        "No update repository configured yet (set repository in Cargo.toml or TUNER_UPDATE_URL)",
                        ToastKind::Info,
                    );
                    return Task::none();
                }
                self.update_checking = true;
                check_for_updates_task(&self.http, true)
            }
            Message::UpdateCheckResult { manual, result } => {
                self.update_checking = false;
                match result {
                    Ok(Some(info)) => {
                        self.available_update = Some(info);
                        self.update_prompt_open = true;
                        self.update_finished = false;
                        self.update_error = None;
                        self.update_progress = 0.0;
                        self.update_status_text.clear();
                    }
                    Ok(None) => {
                        if manual {
                            self.show_toast(
                                format!("You are on the latest version (v{})", crate::model::APP_VERSION),
                                ToastKind::Info,
                            );
                        }
                    }
                    Err(err) => {
                        if manual {
                            self.show_toast(
                                format!("Update check failed: {err}"),
                                ToastKind::Error,
                            );
                        }
                    }
                }
                Task::none()
            }
            Message::StartUpdateDownload => {
                if self.update_installing {
                    return Task::none();
                }
                self.update_installing = true;
                self.update_finished = false;
                self.update_error = None;
                self.update_progress = 0.04;
                self.downloaded_update = None;
                if crate::updater::is_packaged() {
                    return self.start_installer_download();
                }
                self.update_status_text = "Starting update script…".to_string();
                let tag = self
                    .available_update
                    .as_ref()
                    .map(|u| format!("v{}", u.version.trim_start_matches('v')));
                run_update_script_task(tag, self.paths.cache_dir.clone())
            }
            Message::UpdateProgress { progress, status } => {
                self.update_progress = progress.clamp(0.0, 1.0);
                if !status.is_empty() {
                    self.update_status_text = status;
                }
                Task::none()
            }
            Message::UpdateDownloaded(path) => {
                self.update_installing = false;
                self.update_finished = true;
                self.update_progress = 1.0;
                self.update_status_text = if cfg!(target_os = "windows") {
                    "Ready to install. Tuner will close, update and reopen.".to_string()
                } else {
                    "Ready to install. Tuner will close and open the installer.".to_string()
                };
                self.downloaded_update = Some(path);
                Task::none()
            }
            Message::UpdateFinished(res) => {
                self.update_installing = false;
                match res {
                    Ok(()) => {
                        self.update_progress = 1.0;
                        self.update_finished = true;
                        self.update_status_text = "Update installed! Restart Tuner to apply.".to_string();
                    }
                    Err(err) => {
                        self.update_error = Some(err);
                    }
                }
                Task::none()
            }
            Message::RemindUpdateLater => {
                self.settings.update_remind_after_ts =
                    Some(chrono::Utc::now().timestamp() + 3 * 86_400);
                let _ = save_settings(&self.paths, &self.settings);
                self.update_prompt_open = false;
                self.show_toast("We'll remind you about this update in 3 days", ToastKind::Info);
                Task::none()
            }
            Message::DismissUpdatePrompt => {
                if !self.update_installing {
                    self.update_prompt_open = false;
                }
                Task::none()
            }
            Message::RestartApp => {
                self.flush_pending_saves(true);
                if let Some(path) = &self.downloaded_update {
                    return match crate::updater::launch_installer(path) {
                        Ok(()) => {
                            crate::instance::release();
                            iced::exit()
                        }
                        Err(e) => {
                            self.update_error = Some(e.to_string());
                            Task::none()
                        }
                    };
                }
                crate::instance::release();
                if relaunch_installed_app() {
                    iced::exit()
                } else {
                    self.show_toast("Please close and reopen Tuner manually.", ToastKind::Info);
                    Task::none()
                }
            }
            Message::OpenUpdateUrl(url) => {
                if !open_external_url(&url) {
                    self.show_toast("Could not open browser for release URL", ToastKind::Error);
                }
                Task::none()
            }
            Message::Noop => Task::none(),
        }
    }

    pub fn view(&self, window_id: window::Id) -> Element<'_, Message> {
        let palette = self.palette();
        let energy = self.smooth_energy;

        if Some(window_id) == self.popup_window_id {
            let popup_bg = canvas(AmbientBackdrop {
                primary: palette.glow,
                secondary: palette.glow_secondary,
                energy,
                enabled: self.settings.ui_mode == UiMode::Gradient,
            })
            .width(Length::Fill)
            .height(Length::Fill);

            let popup_fg = views::popup_player_view(self, palette);
            return container(stack![popup_bg, popup_fg])
                .width(Length::Fill)
                .height(Length::Fill)
                .clip(true)
                .style(|_| container::Style {
                    background: Some(iced::Background::Color(Color::from_rgb8(14, 14, 18))),
                    border: iced::Border {
                        color: iced::Color::from_rgba8(255, 255, 255, 0.12),
                        width: 1.0,
                        radius: 16.0.into(),
                    },
                    ..Default::default()
                })
                .into();
        }

        let gradient_bg = self.settings.ui_mode == UiMode::Gradient && !self.displayed_cinema;
        let backdrop = canvas(AmbientBackdrop {
            primary: palette.glow,
            secondary: palette.glow_secondary,
            energy,
            enabled: (self.auth_state != AuthState::Authenticated
                && self.settings.ambient_backdrop)
                || (self.auth_state == AuthState::Authenticated && gradient_bg),
        })
        .width(Length::Fill)
        .height(Length::Fill);

        let foreground = views::root_layout(self, palette);

        let modal_slot: Element<'_, Message> = if self.auth_state == AuthState::Authenticated {
            if let Some(track) = &self.add_to_playlist_modal {
                views::add_to_playlist_modal(self, palette, track)
            } else if self.update_prompt_open {
                if let Some(upd) = &self.available_update {
                    views::update_modal(self, palette, upd)
                } else {
                    iced::widget::space::horizontal().width(0).height(0).into()
                }
            } else {
                iced::widget::space::horizontal().width(0).height(0).into()
            }
        } else if self.update_prompt_open {
            if let Some(upd) = &self.available_update {
                views::update_modal(self, palette, upd)
            } else {
                iced::widget::space::horizontal().width(0).height(0).into()
            }
        } else {
            iced::widget::space::horizontal().width(0).height(0).into()
        };

        let root_content = stack![backdrop, foreground, modal_slot];

        #[cfg(target_os = "linux")]
        let root_content = stack![root_content, views::linux_resize_overlay()];

        let outer_bg = if cfg!(target_os = "linux")
            && (self.settings.ui_mode == UiMode::Gradient || self.displayed_cinema)
        {
            None
        } else {
            Some(iced::Background::Color(Color::BLACK))
        };

        container(root_content)
            .width(Length::Fill)
            .height(Length::Fill)
            .clip(true)
            .style(move |_| container::Style {
                background: outer_bg,
                border: iced::Border {
                    radius: if cfg!(target_os = "linux") {
                        16.0.into()
                    } else {
                        0.0.into()
                    },
                    width: 0.0,
                    color: Color::TRANSPARENT,
                },
                ..Default::default()
            })
            .into()
    }

    fn lyrics_visible(&self) -> bool {
        self.cinema_mode || self.right_panel == Some(RightPanel::Lyrics)
    }

    fn show_toast(&mut self, text: impl Into<String>, kind: ToastKind) {
        self.toast = Some(Toast {
            text: text.into(),
            kind,
            expires_at: std::time::Instant::now() + std::time::Duration::from_secs(4),
        });
    }

    pub fn has_credentials(&self) -> bool {
        !self.settings.ytm_cookie.trim().is_empty() || self.settings.ytm_oauth.is_some()
    }

    /// Shows a sign-in problem without kicking an already signed-in user back to
    /// the login screen.
    fn report_auth_error(&mut self, message: String) {
        if self.auth_state == AuthState::Authenticated {
            self.show_toast(message, ToastKind::Error);
        } else {
            self.auth_state = AuthState::LoggedOut {
                error: Some(message),
            };
        }
    }

    fn init_backend_task(&self) -> Task<Message> {
        let cache_dir = self.paths.ytm_cache_dir.clone();
        let cookie = self.settings.ytm_cookie.clone();
        let oauth = self.settings.ytm_oauth.clone();
        Task::perform(
            async move {
                YtmBackend::new(cache_dir, cookie, oauth)
                    .await
                    .map_err(|e| e.to_string())
            },
            Message::BackendReady,
        )
    }

    /// Signs the backend in with the credentials in settings and verifies them,
    /// creating the backend first if startup could not.
    fn authenticate_task(&mut self) -> Task<Message> {
        self.auth_state = AuthState::Checking;
        self.auth_submitting = true;
        let Some(backend) = self.backend.clone() else {
            return self.init_backend_task();
        };
        let cookie = self.settings.ytm_cookie.clone();
        let oauth = self.settings.ytm_oauth.clone();
        Task::perform(
            async move {
                backend
                    .set_credentials(cookie, oauth)
                    .await
                    .map_err(|e| e.to_string())?;
                backend.verify_authenticated().await.map_err(|e| e.to_string())
            },
            Message::AuthCompleted,
        )
    }

    fn save_settings_now(&mut self) {
        self.settings_dirty = false;
        if let Err(e) = save_settings(&self.paths, &self.settings) {
            tracing::warn!("Could not save settings: {e}");
        }
    }

    /// Writes changes that arrive too often to save one by one (slider drags,
    /// listening time).
    fn flush_pending_saves(&mut self, force: bool) {
        const LIBRARY_SAVE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(30);
        if self.settings_dirty {
            self.save_settings_now();
        }
        if force {
            self.save_session();
        }
        if self
            .library_dirty_since
            .is_some_and(|since| force || since.elapsed() >= LIBRARY_SAVE_INTERVAL)
        {
            self.library_dirty_since = None;
            if let Err(e) = save_library(&self.paths, &self.library) {
                tracing::warn!("Could not save library: {e}");
            }
        }
    }

    /// Navigates to `next`, recording the current route in the history.
    fn go_to(&mut self, next: Route) {
        if self.route == next {
            self.cinema_mode = false;
            return;
        }
        let prev = self.route.clone();
        self.history_stack.push(prev);
        self.forward_stack.clear();
        self.enter_route(next);
    }

    fn enter_route(&mut self, route: Route) {
        self.route = route;
        self.view_transition = 0.0;
        self.cinema_mode = false;
        self.collection_filter.clear();
        if self.route == Route::Settings {
            self.refresh_cache_usage();
        }
    }

    /// Reloads detail data after back/forward unless it is already the right one.
    fn load_detail_if_stale(&mut self) -> Task<Message> {
        let route = Some(&self.route);
        if self.loaded_detail.as_ref() == route || self.loading_detail.as_ref() == route {
            return Task::none();
        }
        self.load_detail()
    }

    /// Fetches the data shown by the current album/artist/playlist/genre route.
    fn load_detail(&mut self) -> Task<Message> {
        let route = self.route.clone();
        if !matches!(
            route,
            Route::Album(_) | Route::Artist(_) | Route::Playlist { .. } | Route::Genre { .. }
        ) {
            return Task::none();
        }

        self.detail_seq += 1;
        let seq = self.detail_seq;
        self.loaded_detail = None;
        self.loading_detail = None;
        self.detail_loading = false;
        self.current_album = None;
        self.current_artist = None;
        self.current_playlist = None;
        self.current_genre = None;

        if let Route::Playlist { id, is_local: true } = &route {
            self.current_playlist = self.local_playlist_detail(id);
            let urls = self
                .current_playlist
                .iter()
                .flat_map(|pl| &pl.tracks)
                .filter_map(|t| t.thumbnail_url.clone())
                .take(20)
                .collect();
            return self.preload_covers(urls);
        }

        let Some(backend) = self.backend.clone() else {
            return Task::none();
        };
        self.detail_loading = true;
        self.loading_detail = Some(route.clone());
        match route {
            Route::Album(id) => Task::perform(
                async move { backend.get_album(&id).await.map_err(|e| e.to_string()) },
                move |res| Message::AlbumLoaded(seq, res),
            ),
            Route::Artist(id) => Task::perform(
                async move { backend.get_artist(&id).await.map_err(|e| e.to_string()) },
                move |res| Message::ArtistLoaded(seq, res),
            ),
            Route::Playlist { id, .. } => Task::perform(
                async move { backend.get_playlist(&id).await.map_err(|e| e.to_string()) },
                move |res| Message::PlaylistLoaded(seq, res),
            ),
            Route::Genre { id, .. } => Task::perform(
                async move { backend.get_genre(&id).await.map_err(|e| e.to_string()) },
                move |res| Message::GenreLoaded(seq, res),
            ),
            _ => Task::none(),
        }
    }

    /// Returns whether a detail response is still wanted, and if so marks the
    /// load as finished.
    fn finish_detail(&mut self, seq: u64, ok: bool) -> bool {
        if seq != self.detail_seq {
            return false;
        }
        self.detail_loading = false;
        let route = self.loading_detail.take();
        self.loaded_detail = if ok { route } else { None };
        true
    }

    fn local_playlist_detail(&self, playlist_id: &str) -> Option<PlaylistDetail> {
        let pl = self.library.playlists.iter().find(|p| p.id == playlist_id)?;
        Some(PlaylistDetail {
            id: pl.id.clone(),
            title: pl.name.clone(),
            author: Some("Local Playlist".to_string()),
            description: (!pl.description.is_empty()).then(|| pl.description.clone()),
            thumbnail_url: pl.tracks.first().and_then(|t| t.thumbnail_url.clone()),
            track_count: Some(pl.tracks.len() as u64),
            tracks: pl.tracks.clone(),
            is_local: true,
        })
    }

    fn refresh_open_local_playlist(&mut self, playlist_id: &str) {
        if matches!(&self.route, Route::Playlist { id, is_local: true } if id == playlist_id) {
            if let Some(detail) = self.local_playlist_detail(playlist_id) {
                self.current_playlist = Some(detail);
            }
        }
    }

    fn refresh_cache_usage(&mut self) {
        let mb = |bytes: u64| bytes as f64 / (1024.0 * 1024.0);
        let (audio, covers, lyrics) = cache_usage_bytes(&self.paths);
        self.cache_usage_mb = (mb(audio), mb(covers), mb(lyrics));
    }

    /// Stops playback, including a track whose stream is still being resolved.
    fn halt_playback(&mut self) {
        self.play_seq += 1;
        self.resolving = false;
        self.features.resume_ms = None;
        self.audio.send(AudioCommand::Stop);
        self.status = PlaybackStatus::Stopped;
        self.position_ms = 0;
        self.smooth_position_ms = 0.0;
        self.seeking_preview = None;
    }

    /// Stops playback and empties the player and queue.
    fn clear_playback(&mut self) {
        self.halt_playback();
        self.queue_gen += 1;
        self.queue.clear();
        self.queue_index = None;
        self.shuffle_order.clear();
        self.current_track = None;
        self.current_codec_label = None;
        self.duration_ms = 0;
        self.buffered_ratio = 0.0;
        self.lyrics = None;
        self.features.lyrics_extras = None;
        self.lyrics_loading = false;
        self.media_keys.lock().update_metadata(None, None);
        self.sync_tray_title();
    }

    fn start_installer_download(&mut self) -> Task<Message> {
        let Some(update) = self.available_update.clone() else {
            self.update_installing = false;
            return Task::none();
        };
        let Some(asset) = update.asset else {
            self.update_installing = false;
            self.update_error = Some(if open_external_url(&update.url) {
                "This release has no installer for your system. Opened its page instead.".to_string()
            } else {
                format!("This release has no installer for your system: {}", update.url)
            });
            return Task::none();
        };
        self.update_status_text = "Downloading update…".to_string();
        let http = self.http.clone();
        let dir = self.paths.cache_dir.join("updates");
        Task::stream(stream::channel(16, async move |mut out| {
            use iced::futures::sink::SinkExt;
            let mut progress_out = out.clone();
            let result = crate::updater::download(&http, &asset, &dir, |progress| {
                let status = String::new();
                // Skipping a step is fine if the UI is busy.
                let _ = progress_out.try_send(Message::UpdateProgress { progress, status });
            })
            .await;
            let _ = out
                .send(match result {
                    Ok(path) => Message::UpdateDownloaded(path),
                    Err(e) => Message::UpdateFinished(Err(format!("{e:#}"))),
                })
                .await;
        }))
    }

    fn replace_queue(&mut self, tracks: Vec<Track>, index: usize) -> Task<Message> {
        self.queue_origin = QueueOrigin {
            playlist_id: None,
            seeds: tracks.iter().map(|t| t.id.clone()).collect(),
        };
        self.queue = tracks;
        self.queue_gen += 1;
        self.queue_index = Some(index);
        self.rebuild_shuffle(Some(index));
        self.start_current_queue_track()
    }

    /// Appends tracks, slotting each into a random upcoming shuffle position so
    /// tracks that already played are not scheduled again.
    fn append_to_queue(&mut self, tracks: impl IntoIterator<Item = Track>) {
        let first_upcoming = self.shuffle_position().map_or(0, |p| p + 1);
        let mut rng = rand::rng();
        for track in tracks {
            let at = rng.random_range(first_upcoming..=self.shuffle_order.len());
            shuffle_insert(&mut self.shuffle_order, self.queue.len(), at);
            self.queue.push(track);
        }
    }

    fn without_queued(&self, tracks: Vec<Track>) -> Vec<Track> {
        let queued: HashSet<&str> = self.queue.iter().map(|t| t.id.as_str()).collect();
        tracks
            .into_iter()
            .filter(|t| !queued.contains(t.id.as_str()))
            .collect()
    }

    fn shuffle_position(&self) -> Option<usize> {
        let curr = self.queue_index?;
        self.shuffle_order.iter().position(|&x| x == curr)
    }

    fn fetch_home_task(&mut self) -> Task<Message> {
        let Some(backend) = self.backend.clone() else {
            return Task::none();
        };
        self.home_loading = true;
        let cc = self.settings.chart_country.clone();
        Task::perform(
            async move { backend.load_home(&cc).await.map_err(|e| e.to_string()) },
            Message::HomeLoaded,
        )
    }

    fn sync_account_library_task(&mut self) -> Task<Message> {
        let Some(backend) = self.backend.clone() else {
            return Task::none();
        };
        self.ytm_account_loading = true;
        Task::perform(
            async move { backend.get_user_library().await.map_err(|e| e.to_string()) },
            Message::YtmAccountLibraryLoaded,
        )
    }

    fn execute_search_task(&mut self) -> Task<Message> {
        let Some(backend) = self.backend.clone() else {
            return Task::none();
        };
        let q = self.search_query.clone();
        if q.trim().is_empty() {
            return Task::none();
        }
        let cat = self.search_category;
        self.search_loading = true;
        self.search_seq += 1;
        let seq = self.search_seq;
        Task::perform(
            async move { backend.search(&q, cat).await.map_err(|e| e.to_string()) },
            move |result| Message::SearchCompleted(seq, result),
        )
    }

    fn start_current_queue_track(&mut self) -> Task<Message> {
        self.start_queue_track_at(0)
    }

    fn start_queue_track_at(&mut self, position_ms: u64) -> Task<Message> {
        let Some(idx) = self.queue_index else {
            return Task::none();
        };
        let Some(track) = self.queue.get(idx).cloned() else {
            return Task::none();
        };
        let ready = self.ready_stream(&track.id);
        let backend = self.backend.clone();
        if ready.is_none() && backend.is_none() {
            self.show_toast("Not connected to YouTube Music yet", ToastKind::Info);
            return Task::none();
        }

        self.features.resume_ms = None;
        self.features.pending_seek_ms = (position_ms > 0).then_some(position_ms);
        self.features.lyrics_extras = None;
        self.play_seq += 1;
        let seq = self.play_seq;
        self.resolving = true;
        self.seeking_preview = None;
        self.current_track = Some(track.clone());
        self.status = PlaybackStatus::Loading;
        self.position_ms = position_ms;
        self.smooth_position_ms = position_ms as f64;
        self.duration_ms = u64::from(track.duration_secs.unwrap_or(0)) * 1000;
        self.buffered_ratio = 0.0;
        self.spectrum = [0.0; SPECTRUM_BANDS];
        self.smooth_spectrum = [0.0; SPECTRUM_BANDS];
        self.smooth_energy = 0.0;
        self.listen_accum_ms = 0;
        self.lyrics = None;
        self.lyrics_loading = true;
        self.last_scrolled_lyric = None;

        self.library.record_play(&track);
        let _ = save_library(&self.paths, &self.library);

        let cover_path = track
            .thumbnail_url
            .as_deref()
            .map(|u| self.paths.cover_path(u));
        {
            let mut mk = self.media_keys.lock();
            mk.update_metadata(Some(&track), cover_path.as_deref());
            mk.update_playback(PlaybackStatus::Loading, 0);
        }

        let stream_task = match (ready, backend) {
            (Some(stream), _) => {
                let (track, result) = (track.clone(), Ok(stream));
                Task::done(Message::StreamResolved { seq, track, result })
            }
            (None, Some(backend)) => {
                let quality = self.settings.audio_quality;
                let t_for_stream = track.clone();
                Task::perform(
                    async move {
                        let res = backend
                            .resolve_stream(&t_for_stream.id, quality)
                            .await
                            .map_err(|e| e.to_string());
                        (seq, t_for_stream, res)
                    },
                    |(seq, track, result)| Message::StreamResolved { seq, track, result },
                )
            }
            (None, None) => Task::none(),
        };

        let lyrics_task = self.fetch_lyrics_task(&track);
        let cover_task = self.preload_track_cover(&track);

        Task::batch([stream_task, lyrics_task, cover_task, self.refresh_cover_colors()])
    }

    fn fetch_lyrics_task(&self, track: &Track) -> Task<Message> {
        let track_id = track.id.clone();
        if let Some(cached) = load_cached_lyrics(&self.paths, &track_id) {
            return Task::done(Message::LyricsLoaded {
                track_id,
                result: Some(cached),
            });
        }

        let track_clone = track.clone();
        let backend = self.backend.clone();
        let client = self.lyrics_client.clone();
        let use_lrclib = self.settings.lrclib_enabled;
        let use_ytm = self.settings.ytm_lyrics_fallback;

        Task::perform(
            async move {
                let mut result = None;
                if use_lrclib {
                    result = client.fetch_from_lrclib(&track_clone).await;
                }
                if let Some(backend) = backend.filter(|_| result.is_none() && use_ytm) {
                    result = backend.get_ytm_lyrics(&track_clone).await;
                }
                (track_id, result)
            },
            |(track_id, result)| Message::LyricsLoaded { track_id, result },
        )
    }

    fn next_queue_index(&self, manual: bool) -> Option<usize> {
        let wrap = self.repeat_mode == RepeatMode::All;
        if self.shuffle_enabled && !self.shuffle_order.is_empty() {
            let pos = self.shuffle_position().unwrap_or(0);
            self.shuffle_order
                .get(pos + 1)
                .or_else(|| self.shuffle_order.first().filter(|_| wrap || manual))
                .copied()
        } else {
            let next = self.queue_index.unwrap_or(0) + 1;
            if next < self.queue.len() {
                Some(next)
            } else {
                (wrap && !self.queue.is_empty()).then_some(0)
            }
        }
    }

    fn advance_track(&mut self, manual: bool) -> Task<Message> {
        if self.queue.is_empty() {
            return Task::none();
        }
        if let Some(next) = self.next_queue_index(manual) {
            self.queue_index = Some(next);
            return self.start_current_queue_track();
        }
        if self.settings.autoplay_radio {
            if let Some(backend) = self.backend.clone() {
                let seq = self.play_seq;
                return self
                    .recommend(backend, move |result| Message::AutoplayLoaded { seq, result });
            }
        }
        if manual {
            self.halt_playback();
        } else {
            // With crossfade on, the end of this track is still playing.
            self.audio.send(AudioCommand::FinishQueue);
        }
        Task::none()
    }

    fn prev_track(&mut self) -> Task<Message> {
        if self.queue.is_empty() {
            return Task::none();
        }
        let prev_idx = if self.shuffle_enabled && !self.shuffle_order.is_empty() {
            let pos = self.shuffle_position().unwrap_or(0);
            if pos > 0 {
                self.shuffle_order[pos - 1]
            } else {
                *self.shuffle_order.last().unwrap_or(&0)
            }
        } else {
            let curr = self.queue_index.unwrap_or(0);
            if curr > 0 {
                curr - 1
            } else {
                self.queue.len() - 1
            }
        };
        self.queue_index = Some(prev_idx);
        self.start_current_queue_track()
    }

    fn rebuild_shuffle(&mut self, current_idx: Option<usize>) {
        let len = self.queue.len();
        if len == 0 {
            self.shuffle_order.clear();
            return;
        }
        let mut order: Vec<usize> = (0..len).collect();
        let mut rng = rand::rng();
        order.shuffle(&mut rng);
        if let Some(curr) = current_idx {
            if let Some(pos) = order.iter().position(|&x| x == curr) {
                order.swap(0, pos);
            }
        }
        self.shuffle_order = order;
    }

    fn preload_track_cover(&mut self, track: &Track) -> Task<Message> {
        if let Some(url) = &track.thumbnail_url {
            self.preload_covers(vec![url.clone()])
        } else {
            Task::none()
        }
    }

    fn preload_covers(&mut self, urls: Vec<String>) -> Task<Message> {
        let mut tasks = Vec::new();
        for url in urls {
            if url.is_empty()
                || self.covers.contains_key(&url)
                || self.cover_pending.contains(&url)
            {
                continue;
            }
            self.cover_pending.insert(url.clone());
            let http = self.http.clone();
            let paths = self.paths.clone();
            tasks.push(Task::perform(
                async move {
                    if let Some(bytes) = load_cached_cover(&paths, &url) {
                        return (url, Some(bytes));
                    }
                    let bytes = match http.get(&url).send().await {
                        Ok(resp) if resp.status().is_success() => {
                            resp.bytes().await.ok().map(|b| b.to_vec())
                        }
                        _ => None,
                    };
                    if let Some(bytes) = &bytes {
                        save_cached_cover(&paths, &url, bytes);
                    }
                    (url, bytes)
                },
                |(url, bytes)| Message::CoverLoaded { url, bytes },
            ));
        }
        Task::batch(tasks)
    }

}

fn collect_account_cover_urls(lib: &YtmAccountLibrary) -> Vec<String> {
    let mut urls = Vec::new();
    for t in lib.liked_tracks.iter().take(12) {
        if let Some(u) = &t.thumbnail_url {
            urls.push(u.clone());
        }
    }
    for a in lib.saved_albums.iter().take(10) {
        if let Some(u) = &a.thumbnail_url {
            urls.push(u.clone());
        }
    }
    for pl in lib.saved_playlists.iter().take(10) {
        if let Some(u) = &pl.thumbnail_url {
            urls.push(u.clone());
        }
    }
    urls
}

fn collect_home_cover_urls(home: &HomeFeedData) -> Vec<String> {
    let mut urls = Vec::new();
    for shelf in &home.shelves {
        for item in shelf.items.iter().take(12) {
            let u = match item {
                crate::model::ShelfItem::Track(t) => &t.thumbnail_url,
                crate::model::ShelfItem::Album(a) => &a.thumbnail_url,
                crate::model::ShelfItem::Artist(a) => &a.thumbnail_url,
                crate::model::ShelfItem::Playlist(p) => &p.thumbnail_url,
            };
            if let Some(u) = u {
                urls.push(u.clone());
            }
        }
    }
    for t in home.chart_tracks.iter().take(12) {
        if let Some(u) = &t.thumbnail_url {
            urls.push(u.clone());
        }
    }
    for a in home.new_albums.iter().take(12) {
        if let Some(u) = &a.thumbnail_url {
            urls.push(u.clone());
        }
    }
    urls
}

/// Accounts for a track inserted into the queue at `queue_idx`, scheduling it at
/// `order_at` in the shuffle order.
fn shuffle_insert(order: &mut Vec<usize>, queue_idx: usize, order_at: usize) {
    for idx in order.iter_mut().filter(|idx| **idx >= queue_idx) {
        *idx += 1;
    }
    order.insert(order_at.min(order.len()), queue_idx);
}

/// Accounts for the track at `queue_idx` being removed from the queue.
fn shuffle_remove(order: &mut Vec<usize>, queue_idx: usize) {
    order.retain(|&idx| idx != queue_idx);
    for idx in order.iter_mut().filter(|idx| **idx > queue_idx) {
        *idx -= 1;
    }
}

/// Looks for an exported cookies.txt in the usual places, falling back to a file
/// dialog on Linux.
fn find_cookies_file(data_dir: &std::path::Path) -> Option<(std::path::PathBuf, String)> {
    let downloads = dirs::home_dir().unwrap_or_default().join("Downloads");
    let candidates = [
        data_dir.join("cookies.txt"),
        std::path::PathBuf::from("cookies.txt"),
        downloads.join("cookies.txt"),
        downloads.join("music.youtube.com_cookies.txt"),
    ];
    for path in candidates {
        if let Ok(content) = std::fs::read_to_string(&path) {
            return Some((path, content));
        }
    }

    #[cfg(target_os = "linux")]
    {
        let out = std::process::Command::new("zenity")
            .args(["--file-selection", "--title=Select YouTube Music cookies.txt"])
            .output()
            .ok()
            .filter(|out| out.status.success())?;
        let path = std::path::PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
        let content = std::fs::read_to_string(&path).ok()?;
        Some((path, content))
    }
    #[cfg(not(target_os = "linux"))]
    None
}

fn adjust_index_after_move(curr: usize, from: usize, to: usize) -> usize {
    if curr == from {
        to
    } else if from < curr && curr <= to {
        curr - 1
    } else if to <= curr && curr < from {
        curr + 1
    } else {
        curr
    }
}

fn run_auth_window_subprocess(flag: &str) -> Result<Option<String>, String> {
    let exe = std::env::current_exe()
        .map_err(|e| format!("Failed to locate tuner executable: {e}"))?;
    let mut cmd = std::process::Command::new(exe);
    cmd.arg(flag);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }

    let output = cmd
        .output()
        .map_err(|e| format!("Failed to launch YouTube Music sign-in window: {e}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    for line in stdout.lines() {
        if let Some(cookie) = line.strip_prefix(AUTH_COOKIE_PREFIX) {
            let trimmed = cookie.trim();
            if !trimmed.is_empty() {
                return Ok(Some(trimmed.to_string()));
            }
        }
    }

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if let Some(err_line) = stderr
            .lines()
            .rev()
            .find_map(|l| l.strip_prefix("TUNER_AUTH_ERROR:"))
        {
            return Err(err_line.trim().to_string());
        }
        let detail = stderr.trim();
        if !detail.is_empty() {
            return Err(format!("Sign-in window closed with error: {detail}"));
        }
        return Err("Sign-in window exited unexpectedly.".to_string());
    }

    Ok(None)
}

fn resolve_update_endpoint() -> Option<String> {
    if let Ok(url) = std::env::var("TUNER_UPDATE_URL") {
        let trimmed = url.trim();
        if !trimmed.is_empty() {
            return crate::model::github_releases_api_url(trimmed)
                .or_else(|| Some(trimmed.to_string()));
        }
    }
    if let Some(url) = option_env!("TUNER_UPDATE_URL") {
        let trimmed = url.trim();
        if !trimmed.is_empty() {
            return crate::model::github_releases_api_url(trimmed)
                .or_else(|| Some(trimmed.to_string()));
        }
    }
    if let Some(repo) = option_env!("CARGO_PKG_REPOSITORY") {
        if !repo.trim().is_empty() {
            if let Some(api) = crate::model::github_releases_api_url(repo) {
                return Some(api);
            }
        }
    }
    None
}

fn check_for_updates_task(http: &reqwest::Client, manual: bool) -> Task<Message> {
    let Some(endpoint) = resolve_update_endpoint() else {
        return Task::none();
    };
    let client = http.clone();
    Task::perform(
        async move {
            let resp = client
                .get(&endpoint)
                .header(
                    reqwest::header::USER_AGENT,
                    format!("Tuner/{}", crate::model::APP_VERSION),
                )
                .send()
                .await
                .map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("HTTP {}", resp.status().as_u16()));
            }
            let json: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
            let raw_tag = json
                .get("tag_name")
                .or_else(|| json.get("version"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| "missing tag_name/version in release response".to_string())?;
            let clean_ver = raw_tag.trim().trim_start_matches(['v', 'V']).to_string();
            if crate::model::is_newer_version(crate::model::APP_VERSION, &clean_ver) {
                let url = json
                    .get("html_url")
                    .or_else(|| json.get("url"))
                    .and_then(|v| v.as_str())
                    .unwrap_or(&endpoint)
                    .to_string();
                Ok(Some(crate::model::UpdateInfo {
                    version: clean_ver,
                    url,
                    asset: crate::updater::installer_suffix()
                        .and_then(|suffix| crate::updater::pick_asset(&json, suffix)),
                }))
            } else {
                Ok(None)
            }
        },
        move |result| Message::UpdateCheckResult { manual, result },
    )
}

fn run_update_script_task(tag: Option<String>, cache_dir: std::path::PathBuf) -> Task<Message> {
    Task::stream(iced::stream::channel(64, async move |mut out| {
        use iced::futures::sink::SinkExt;
        use tokio::io::{AsyncBufReadExt, BufReader};
        use tokio::process::Command;

        let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));

        #[cfg(not(target_os = "windows"))]
        let mut cmd = {
            let repo_script = manifest_dir.join("update.sh");
            let script_path = if manifest_dir.join(".git").exists() && repo_script.exists() {
                repo_script
            } else {
                let _ = std::fs::create_dir_all(&cache_dir);
                let p = cache_dir.join("update.sh");
                if let Err(e) = std::fs::write(&p, include_str!("../update.sh")) {
                    let _ = out.send(Message::UpdateFinished(Err(e.to_string()))).await;
                    return;
                }
                p
            };
            let mut c = Command::new("bash");
            c.arg(&script_path);
            if let Some(ref t) = tag {
                c.args(["--tag", t]);
            }
            c
        };

        #[cfg(target_os = "windows")]
        let mut cmd = {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let repo_script = manifest_dir.join("update.ps1");
            let script_path = if manifest_dir.join(".git").exists() && repo_script.exists() {
                repo_script
            } else {
                let _ = std::fs::create_dir_all(&cache_dir);
                let p = cache_dir.join("update.ps1");
                if let Err(e) = std::fs::write(&p, include_str!("../update.ps1")) {
                    let _ = out.send(Message::UpdateFinished(Err(e.to_string()))).await;
                    return;
                }
                p
            };
            let mut c = Command::new("powershell");
            c.creation_flags(CREATE_NO_WINDOW);
            c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]);
            c.arg(&script_path);
            if let Some(ref t) = tag {
                c.args(["-Tag", t]);
            }
            c
        };

        cmd.stdout(std::process::Stdio::piped());
        cmd.stderr(std::process::Stdio::piped());

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let _ = out
                    .send(Message::UpdateFinished(Err(format!(
                        "Failed to launch update script: {e}"
                    ))))
                    .await;
                return;
            }
        };

        let (line_tx, mut line_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
        if let Some(stdout) = child.stdout.take() {
            let tx = line_tx.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(stdout).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let _ = tx.send(line);
                }
            });
        }
        if let Some(stderr) = child.stderr.take() {
            let tx = line_tx.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let _ = tx.send(line);
                }
            });
        }
        drop(line_tx);

        let mut current_prog = 0.05f32;
        let mut last_err_line = String::new();

        while let Some(line) = line_rx.recv().await {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix("TUNER_PROGRESS:") {
                let mut parts = rest.splitn(2, ':');
                if let Some(pct_str) = parts.next() {
                    if let Ok(pct) = pct_str.trim().parse::<f32>() {
                        current_prog = (pct / 100.0).clamp(0.0, 1.0);
                    }
                }
                let status = parts.next().unwrap_or("").trim().to_string();
                let _ = out
                    .send(Message::UpdateProgress {
                        progress: current_prog,
                        status,
                    })
                    .await;
            } else if trimmed.starts_with("Compiling ") {
                current_prog = (current_prog + 0.012).min(0.90);
                let _ = out
                    .send(Message::UpdateProgress {
                        progress: current_prog,
                        status: trimmed.to_string(),
                    })
                    .await;
            } else if trimmed.starts_with("Finished ") {
                current_prog = 0.92;
                let _ = out
                    .send(Message::UpdateProgress {
                        progress: current_prog,
                        status: "Installing updated binary…".to_string(),
                    })
                    .await;
            } else {
                last_err_line = trimmed.to_string();
            }
        }

        match child.wait().await {
            Ok(status) if status.success() => {
                let _ = out.send(Message::UpdateFinished(Ok(()))).await;
            }
            Ok(status) => {
                let detail = if last_err_line.is_empty() {
                    format!("Update script exited with status {status}")
                } else {
                    last_err_line
                };
                let _ = out.send(Message::UpdateFinished(Err(detail))).await;
            }
            Err(e) => {
                let _ = out
                    .send(Message::UpdateFinished(Err(format!(
                        "Failed waiting for update script: {e}"
                    ))))
                    .await;
            }
        }
    }))
}

fn relaunch_installed_app() -> bool {
    #[cfg(target_os = "linux")]
    {
        if let Some(home) = dirs::home_dir() {
            let local_bin = home.join(".local/bin/tuner");
            if local_bin.exists() && std::process::Command::new(local_bin).spawn().is_ok() {
                return true;
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = dirs::home_dir() {
            let app_bundle = home.join("Applications/Tuner.app");
            if app_bundle.exists()
                && std::process::Command::new("open")
                    .arg(app_bundle)
                    .spawn()
                    .is_ok()
            {
                return true;
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        return std::process::Command::new(exe).spawn().is_ok();
    }
    false
}

fn mix_colors(from: Color, to: Color, k: f32) -> Color {
    let mix = |a: f32, b: f32| a + (b - a) * k;
    Color::from_rgb(mix(from.r, to.r), mix(from.g, to.g), mix(from.b, to.b))
}

fn color_distance(a: (Color, Color), b: (Color, Color)) -> f32 {
    [(a.0, b.0), (a.1, b.1)]
        .iter()
        .map(|(a, b)| (a.r - b.r).abs() + (a.g - b.g).abs() + (a.b - b.b).abs())
        .sum()
}

fn open_external_url(url: &str) -> bool {
    // Release URLs come from the network; never hand the OS anything but a link.
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return false;
    }
    #[cfg(target_os = "windows")]
    let mut cmd = {
        // Unlike `cmd /C start`, this does not interpret `&` and friends.
        let mut c = std::process::Command::new("rundll32");
        c.args(["url.dll,FileProtocolHandler", url]);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("open");
        c.arg(url);
        c
    };
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(url);
        c
    };
    match cmd.spawn() {
        Ok(mut child) => {
            // Reap the launcher so it does not linger as a zombie process.
            std::thread::spawn(move || child.wait());
            true
        }
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shuffle_order_stays_a_permutation_across_edits() {
        let mut order = vec![2, 0, 3, 1];
        // "Play next" after the track at order position 1 (queue index 0).
        shuffle_insert(&mut order, 1, 2);
        assert_eq!(order, [3, 0, 1, 4, 2]);
        shuffle_remove(&mut order, 0);
        assert_eq!(order, [2, 0, 3, 1]);
        for idx in &mut order {
            *idx = adjust_index_after_move(*idx, 3, 0);
        }
        assert_eq!(order, [3, 1, 0, 2]);
    }

    #[test]
    fn only_web_links_are_opened() {
        assert!(!open_external_url("file:///etc/passwd"));
        assert!(!open_external_url("--help"));
    }
}
