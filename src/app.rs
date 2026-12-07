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
use crate::ui::canvas::AmbientBackdrop; 
use crate::ui::theme::{extract_cover_palette, TunerPalette};
use crate::ui::views;
use crate::ytm::{parse_ytm_cookie_input, YtmBackend};
use iced::keyboard::{self, key, Key, Modifiers};
use iced::widget::{canvas, container, image as iced_image, operation, scrollable, stack, Id};
use iced::{event, stream, window, Color, Element, Length, Subscription, Task};
use parking_lot::Mutex;
use rand::seq::SliceRandom;
use souvlaki::MediaControlEvent;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use tokio::sync::mpsc;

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
    AlbumLoaded(Result<AlbumDetail, String>),
    OpenArtist(String),
    ArtistLoaded(Result<ArtistDetail, String>),
    OpenPlaylist { id: String, is_local: bool },
    PlaylistLoaded(Result<PlaylistDetail, String>),
    OpenGenre { id: String, name: String },
    GenreLoaded(Result<GenreDetail, String>),

    // Search
    SearchInputChanged(String),
    SearchSuggestionsLoaded(String, Vec<String>),
    SelectSearchCategory(SearchCategory),
    SubmitSearch,
    SearchCompleted(Result<SearchResultsData, String>),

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
    RadioLoaded(Result<Vec<Track>, String>),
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
}

pub const TOGGLE_COUNT: usize = 11;

pub struct TunerApp {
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

    // Browse / Page Data
    pub home_loading: bool,
    pub home_data: HomeFeedData,
    pub search_query: String,
    pub search_category: SearchCategory,
    pub search_suggestions: Vec<String>,
    pub search_loading: bool,
    pub search_results: Option<SearchResultsData>,
    pub search_input_id: Id,

    pub detail_loading: bool,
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
    listen_accum_ms: u64,

    // Lyrics State
    pub lyrics_loading: bool,
    pub lyrics: Option<LyricsData>,
    pub lyrics_scroll_id: Id,
    pub settings_scroll_id: Id,
    pub settings_scroll_y: f32,
    last_scrolled_lyric: Option<usize>,

    // Covers & Dynamic Palette
    pub covers: HashMap<String, iced_image::Handle>,
    pub cover_palettes: HashMap<String, (Color, Color)>,
    cover_pending: HashSet<String>,
    pub dynamic_palette: Option<(Color, Color)>,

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
        let settings = load_settings(&paths);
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

        let (main_id, open_main_task) = window::open(crate::main_window_settings());

        let (media_controls, media_rx) = SystemMediaControls::new();
        let discord_rpc = DiscordRpcHandle::spawn();
        let cookie_draft = settings.ytm_cookie.clone();
        let has_saved_auth = !cookie_draft.trim().is_empty() || settings.ytm_oauth.is_some();
        let output_devices = list_output_devices();
        let available_fonts = crate::ui::theme::available_fonts(&settings.ui_font);

        let logo_bytes: &'static [u8] = include_bytes!("../assets/logo.png");
        let logo_rail_handle = iced_image::Handle::from_bytes(logo_bytes);
        let logo_banner_handle = iced_image::Handle::from_bytes(logo_bytes);

        let initial_toggle_anims = [
            if settings.normalize_loudness { 1.0 } else { 0.0 },
            if settings.autoplay_radio { 1.0 } else { 0.0 },
            if settings.lrclib_enabled { 1.0 } else { 0.0 },
            if settings.ytm_lyrics_fallback { 1.0 } else { 0.0 },
            if settings.lyrics_auto_scroll { 1.0 } else { 0.0 },
            if settings.ambient_backdrop { 1.0 } else { 0.0 },
            if settings.visualizer_enabled { 1.0 } else { 0.0 },
            if settings.auto_check_updates { 1.0 } else { 0.0 },
            if settings.eq_enabled { 1.0 } else { 0.0 },
            0.0,
            if settings.discord_rpc_enabled { 1.0 } else { 0.0 },
        ];

        let mut app = Self {
            paths: paths.clone(),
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
            main_window_id: Some(main_id),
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
            toggle_anims: initial_toggle_anims,
            anim_time_secs: 0.0,
            last_frame_at: None,
            logo_rail_handle,
            logo_banner_handle,
            smooth_position_ms: 0.0,
            smooth_spectrum: [0.0; SPECTRUM_BANDS],
            smooth_energy: 0.0,
            home_loading: has_saved_auth,
            home_data: HomeFeedData::default(),
            search_query: String::new(),
            search_category: SearchCategory::All,
            search_suggestions: Vec::new(),
            search_loading: false,
            search_results: None,
            search_input_id: Id::new("tuner_search_input"),
            detail_loading: false,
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
            listen_accum_ms: 0,
            lyrics_loading: false,
            lyrics: None,
            lyrics_scroll_id: Id::new("tuner_lyrics_scroll"),
            settings_scroll_id: Id::new("tuner_settings_scroll"),
            settings_scroll_y: 0.0,
            last_scrolled_lyric: None,
            covers: HashMap::new(),
            cover_palettes: HashMap::new(),
            cover_pending: HashSet::new(),
            dynamic_palette: None,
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

        let ytm_cache_dir = paths.ytm_cache_dir.clone();
        let cookie = settings.ytm_cookie.clone();
        let oauth = settings.ytm_oauth.clone();
        let init_task = Task::perform(
            async move {
                YtmBackend::new(ytm_cache_dir, cookie, oauth)
                    .await
                    .map_err(|e| e.to_string())
            },
            Message::BackendReady,
        );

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
        (app, Task::batch([open_task, init_task, cover_task, update_task]))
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
            || toggles_animating;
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

        let mut subs = vec![audio_sub, media_sub, events_sub, window_sub, close_sub, tick_sub];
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
            Message::Tick => {
                if let Some(toast) = &self.toast {
                    if std::time::Instant::now() >= toast.expires_at {
                        self.toast = None;
                    }
                }
                Task::none()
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
                Task::none()
            }
            Message::WindowOpened(id) => {
                if Some(id) == self.popup_window_id {
                    return window::set_level(id, window::Level::AlwaysOnTop);
                }
                if self.main_window_id.is_none() {
                    self.main_window_id = Some(id);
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
            Message::CloseWindow => {
                if let Some(pid) = self.popup_window_id.take() {
                    let _ = window::close::<Message>(pid);
                }
                iced::exit()
            }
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
                    if self.settings.ytm_cookie.trim().is_empty() && self.settings.ytm_oauth.is_none()
                    {
                        self.auth_state = AuthState::LoggedOut { error: None };
                        self.auth_submitting = false;
                        self.home_loading = false;
                        Task::none()
                    } else {
                        self.auth_state = AuthState::Checking;
                        self.auth_submitting = true;
                        Task::perform(
                            async move { backend.verify_authenticated().await.map_err(|e| e.to_string()) },
                            Message::AuthCompleted,
                        )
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
                match res {
                    Ok(lib) => {
                        let cover_urls = collect_account_cover_urls(&lib);
                        self.ytm_account_lib = Some(lib);
                        self.device_oauth_code = None;
                        self.advanced_auth_open = false;
                        self.auth_state = AuthState::Authenticated;
                        self.show_toast("Connected to YouTube Music", ToastKind::Info);
                        let home_task = self.fetch_home_task();
                        let covers_task = self.preload_covers(cover_urls);
                        Task::batch([home_task, covers_task])
                    }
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
                                self.auth_state = AuthState::LoggedOut {
                                    error: Some(e.to_string()),
                                };
                                return Task::none();
                            }
                        };
                        self.settings.ytm_cookie = parsed.clone();
                        self.settings.ytm_oauth = None;
                        self.cookie_draft = parsed.clone();
                        self.device_oauth_code = None;
                        let _ = save_settings(&self.paths, &self.settings);

                        let Some(backend) = self.backend.clone() else {
                            self.auth_state = AuthState::Checking;
                            self.auth_submitting = true;
                            return Task::none();
                        };
                        self.auth_submitting = true;
                        self.auth_state = AuthState::Checking;
                        Task::perform(
                            async move {
                                backend.set_cookie(parsed).await.map_err(|e| e.to_string())?;
                                backend.verify_authenticated().await.map_err(|e| e.to_string())
                            },
                            Message::AuthCompleted,
                        )
                    }
                    Ok(None) => Task::none(),
                    Err(err) => {
                        if self.auth_state != AuthState::Authenticated {
                            self.auth_state = AuthState::LoggedOut { error: Some(err) };
                        } else {
                            self.show_toast(err, ToastKind::Error);
                        }
                        Task::none()
                    }
                }
            }
            Message::StartDeviceOAuth => {
                let Some(backend) = self.backend.clone() else {
                    self.auth_state = AuthState::LoggedOut {
                        error: Some("Backend is still initializing; try again in a second.".to_string()),
                    };
                    return Task::none();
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
                        self.settings.ytm_oauth = Some(tokens.clone());
                        self.settings.ytm_cookie.clear();
                        self.cookie_draft.clear();
                        let _ = save_settings(&self.paths, &self.settings);

                        let Some(backend) = self.backend.clone() else {
                            return Task::none();
                        };
                        self.auth_submitting = true;
                        self.auth_state = AuthState::Checking;
                        Task::perform(
                            async move {
                                backend
                                    .set_oauth_tokens(Some(tokens))
                                    .await
                                    .map_err(|e| e.to_string())?;
                                backend.verify_authenticated().await.map_err(|e| e.to_string())
                            },
                            Message::AuthCompleted,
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
                            self.auth_state = AuthState::LoggedOut {
                                error: Some(format!("Failed to read cookie file: {e}")),
                            };
                            return Task::none();
                        }
                    }
                } else {
                    raw_input
                };

                let parsed = match parse_ytm_cookie_input(&resolved_raw) {
                    Ok(c) => c,
                    Err(e) => {
                        self.auth_state = AuthState::LoggedOut {
                            error: Some(e.to_string()),
                        };
                        return Task::none();
                    }
                };

                self.oauth_seq = self.oauth_seq.wrapping_add(1);
                self.device_oauth_code = None;
                self.settings.ytm_cookie = parsed.clone();
                self.settings.ytm_oauth = None;
                self.cookie_draft = parsed.clone();
                let _ = save_settings(&self.paths, &self.settings);

                let Some(backend) = self.backend.clone() else {
                    self.auth_state = AuthState::LoggedOut {
                        error: Some("Backend is still initializing; try again in a second.".to_string()),
                    };
                    return Task::none();
                };

                self.auth_submitting = true;
                self.auth_state = AuthState::Checking;
                Task::perform(
                    async move {
                        backend.set_cookie(parsed).await.map_err(|e| e.to_string())?;
                        backend.verify_authenticated().await.map_err(|e| e.to_string())
                    },
                    Message::AuthCompleted,
                )
            }
            Message::LoadCookiesFile => {
                let candidates = [
                    self.paths.data_dir.join("cookies.txt"),
                    std::path::PathBuf::from("cookies.txt"),
                    dirs::home_dir()
                        .unwrap_or_else(|| std::path::PathBuf::from("."))
                        .join("Downloads")
                        .join("cookies.txt"),
                    dirs::home_dir()
                        .unwrap_or_else(|| std::path::PathBuf::from("."))
                        .join("Downloads")
                        .join("music.youtube.com_cookies.txt"),
                ];

                let mut loaded_text: Option<(std::path::PathBuf, String)> = None;
                for path in &candidates {
                    if path.is_file() {
                        if let Ok(content) = std::fs::read_to_string(path) {
                            loaded_text = Some((path.clone(), content));
                            break;
                        }
                    }
                }

                #[cfg(target_os = "linux")]
                if loaded_text.is_none() {
                    if let Ok(out) = std::process::Command::new("zenity")
                        .args(["--file-selection", "--title=Select YouTube Music cookies.txt"])
                        .output()
                    {
                        if out.status.success() {
                            let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
                            if !p.is_empty() {
                                let pb = std::path::PathBuf::from(p);
                                if let Ok(content) = std::fs::read_to_string(&pb) {
                                    loaded_text = Some((pb, content));
                                }
                            }
                        }
                    }
                }

                if let Some((path, content)) = loaded_text {
                    self.cookie_draft = content;
                    self.show_toast(format!("Loaded {}", path.display()), ToastKind::Info);
                    return self.update(Message::SubmitYtmLogin);
                }

                self.auth_state = AuthState::LoggedOut {
                    error: Some(format!(
                        "No cookies.txt found in {}, Downloads, or working folder. Paste Cookie text or file path directly.",
                        self.paths.data_dir.display()
                    )),
                };
                Task::none()
            }
            Message::SignOutYtm => {
                self.audio.send(AudioCommand::Stop);
                self.status = PlaybackStatus::Stopped;
                self.current_track = None;
                self.current_codec_label = None;
                self.position_ms = 0;
                self.smooth_position_ms = 0.0;
                self.duration_ms = 0;
                self.queue.clear();
                self.queue_index = None;
                self.lyrics = None;
                self.dynamic_palette = None;
                self.ytm_account_lib = None;
                self.home_data = HomeFeedData::default();
                self.search_results = None;
                self.settings.ytm_cookie.clear();
                self.settings.ytm_oauth = None;
                self.cookie_draft.clear();
                self.paths.clear_webview_profile();
                let _ = save_settings(&self.paths, &self.settings);
                self.oauth_seq = self.oauth_seq.wrapping_add(1);
                self.device_oauth_code = None;
                self.web_login_running = false;
                self.advanced_auth_open = false;
                self.auth_submitting = false;
                self.auth_state = AuthState::LoggedOut { error: None };
                self.route = Route::Home;
                self.cinema_mode = false;
                self.right_panel = None;
                self.displayed_right_panel = None;
                self.right_panel_anim = 0.0;
                self.view_transition = 1.0;
                if let Some(backend) = self.backend.clone() {
                    return Task::perform(
                        async move {
                            let _ = backend.set_cookie(String::new()).await;
                            let _ = backend.set_oauth_tokens(None).await;
                        },
                        |()| Message::Noop,
                    );
                }
                Task::none()
            }

            Message::Navigate(next) => {
                if self.route != next {
                    self.history_stack.push(self.route.clone());
                    self.forward_stack.clear();
                    self.route = next.clone();
                    self.view_transition = 0.0;
                    self.cinema_mode = false;
                    self.collection_filter.clear();
                    if next == Route::Search {
                        return operation::focus(self.search_input_id.clone());
                    }
                } else if next == Route::Search {
                    self.cinema_mode = false;
                    return operation::focus(self.search_input_id.clone());
                } else {
                    self.cinema_mode = false;
                }
                Task::none()
            }
            Message::NavigateBack => {
                if self.cinema_mode {
                    self.cinema_mode = false;
                    return Task::none();
                }
                if let Some(prev) = self.history_stack.pop() {
                    self.forward_stack.push(self.route.clone());
                    self.route = prev;
                    self.view_transition = 0.0;
                    self.collection_filter.clear();
                }
                Task::none()
            }
            Message::NavigateForward => {
                if let Some(next) = self.forward_stack.pop() {
                    self.history_stack.push(self.route.clone());
                    self.route = next;
                    self.view_transition = 0.0;
                    self.cinema_mode = false;
                    self.collection_filter.clear();
                }
                Task::none()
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
                    && !self.settings.ytm_cookie.trim().is_empty()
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
                if self.route != Route::Album(id.clone()) {
                    self.history_stack.push(self.route.clone());
                    self.forward_stack.clear();
                }
                self.collection_filter.clear();
                self.route = Route::Album(id.clone());
                self.view_transition = 0.0;
                self.cinema_mode = false;
                self.detail_loading = true;
                self.current_album = None;
                let Some(backend) = self.backend.clone() else {
                    self.detail_loading = false;
                    return Task::none();
                };
                Task::perform(
                    async move { backend.get_album(&id).await.map_err(|e| e.to_string()) },
                    Message::AlbumLoaded,
                )
            }
            Message::AlbumLoaded(res) => {
                self.detail_loading = false;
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
                if self.route != Route::Artist(id.clone()) {
                    self.history_stack.push(self.route.clone());
                    self.forward_stack.clear();
                }
                self.collection_filter.clear();
                self.route = Route::Artist(id.clone());
                self.view_transition = 0.0;
                self.cinema_mode = false;
                self.detail_loading = true;
                self.current_artist = None;
                let Some(backend) = self.backend.clone() else {
                    self.detail_loading = false;
                    return Task::none();
                };
                Task::perform(
                    async move { backend.get_artist(&id).await.map_err(|e| e.to_string()) },
                    Message::ArtistLoaded,
                )
            }
            Message::ArtistLoaded(res) => {
                self.detail_loading = false;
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
                let target = Route::Playlist {
                    id: id.clone(),
                    is_local,
                };
                if self.route != target {
                    self.history_stack.push(self.route.clone());
                    self.forward_stack.clear();
                }
                self.collection_filter.clear();
                self.route = target;
                self.view_transition = 0.0;
                self.cinema_mode = false;

                if is_local {
                    self.detail_loading = false;
                    if let Some(pl) = self.library.playlists.iter().find(|p| p.id == id) {
                        let urls: Vec<String> = pl
                            .tracks
                            .iter()
                            .filter_map(|t| t.thumbnail_url.clone())
                            .take(20)
                            .collect();
                        self.current_playlist = Some(PlaylistDetail {
                            id: pl.id.clone(),
                            title: pl.name.clone(),
                            author: Some("Local Playlist".to_string()),
                            description: (!pl.description.is_empty()).then(|| pl.description.clone()),
                            thumbnail_url: pl.tracks.first().and_then(|t| t.thumbnail_url.clone()),
                            track_count: Some(pl.tracks.len() as u64),
                            tracks: pl.tracks.clone(),
                            is_local: true,
                        });
                        return self.preload_covers(urls);
                    }
                    self.current_playlist = None;
                    return Task::none();
                }

                self.detail_loading = true;
                self.current_playlist = None;
                let Some(backend) = self.backend.clone() else {
                    self.detail_loading = false;
                    return Task::none();
                };
                Task::perform(
                    async move { backend.get_playlist(&id).await.map_err(|e| e.to_string()) },
                    Message::PlaylistLoaded,
                )
            }
            Message::PlaylistLoaded(res) => {
                self.detail_loading = false;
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
                let target = Route::Genre {
                    id: id.clone(),
                    name,
                };
                if self.route != target {
                    self.history_stack.push(self.route.clone());
                    self.forward_stack.clear();
                }
                self.collection_filter.clear();
                self.route = target;
                self.view_transition = 0.0;
                self.cinema_mode = false;
                self.detail_loading = true;
                self.current_genre = None;
                let Some(backend) = self.backend.clone() else {
                    self.detail_loading = false;
                    return Task::none();
                };
                Task::perform(
                    async move { backend.get_genre(&id).await.map_err(|e| e.to_string()) },
                    Message::GenreLoaded,
                )
            }
            Message::GenreLoaded(res) => {
                self.detail_loading = false;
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
                if self.search_query == q {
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
                self.route = Route::Search;
                self.cinema_mode = false;
                self.execute_search_task()
            }
            Message::SearchCompleted(res) => {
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
                self.queue = tracks;
                self.queue_index = Some(clamped);
                self.rebuild_shuffle(Some(clamped));
                self.start_current_queue_track()
            }
            Message::PlayTrackWithRadio(track) => {
                let seed_id = track.id.clone();
                self.queue = vec![track];
                self.queue_index = Some(0);
                self.rebuild_shuffle(Some(0));
                let play_task = self.start_current_queue_track();
                if let Some(backend) = self.backend.clone() {
                    let radio_task = Task::perform(
                        async move {
                            backend
                                .get_radio_tracks(&seed_id)
                                .await
                                .map_err(|e| e.to_string())
                        },
                        Message::RadioLoaded,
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
                self.queue = tracks;
                self.queue_index = Some(0);
                self.rebuild_shuffle(Some(0));
                self.start_current_queue_track()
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
                let seed_id = pool[0].id.clone();
                self.queue = pool.into_iter().take(25).collect();
                self.queue_index = Some(0);
                self.rebuild_shuffle(Some(0));
                let play_task = self.start_current_queue_track();
                if let Some(backend) = self.backend.clone() {
                    let radio_task = Task::perform(
                        async move { backend.get_radio_tracks(&seed_id).await.map_err(|e| e.to_string()) },
                        Message::RadioLoaded,
                    );
                    return Task::batch([play_task, radio_task]);
                }
                play_task
            }
            Message::PlayNext(track) => {
                let insert_at = self.queue_index.map(|i| i + 1).unwrap_or(0).min(self.queue.len());
                self.queue.insert(insert_at, track.clone());
                self.rebuild_shuffle(self.queue_index);
                self.show_toast(format!("Playing \"{}\" next", track.title), ToastKind::Info);
                self.preload_track_cover(&track)
            }
            Message::AddToQueue(track) => {
                self.queue.push(track.clone());
                if self.queue_index.is_none() {
                    self.queue_index = Some(0);
                    self.rebuild_shuffle(Some(0));
                    return self.start_current_queue_track();
                }
                self.rebuild_shuffle(self.queue_index);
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
                self.queue.extend(tracks);
                if was_empty {
                    self.queue_index = Some(0);
                    self.rebuild_shuffle(Some(0));
                    return Task::batch([self.start_current_queue_track(), self.preload_covers(covers)]);
                }
                self.rebuild_shuffle(self.queue_index);
                self.show_toast(format!("Added {count} tracks to queue"), ToastKind::Info);
                self.preload_covers(covers)
            }
            Message::MoveQueueItem { from, to } => {
                if from < self.queue.len() && to < self.queue.len() && from != to {
                    let item = self.queue.remove(from);
                    self.queue.insert(to, item);
                    if let Some(curr) = self.queue_index {
                        self.queue_index = Some(adjust_index_after_move(curr, from, to));
                    }
                    self.rebuild_shuffle(self.queue_index);
                }
                Task::none()
            }
            Message::RemoveQueueItem(idx) => {
                if idx < self.queue.len() {
                    self.queue.remove(idx);
                    if self.queue.is_empty() {
                        self.queue_index = None;
                        self.audio.send(AudioCommand::Stop);
                    } else if let Some(curr) = self.queue_index {
                        if idx < curr {
                            self.queue_index = Some(curr - 1);
                        } else if idx == curr {
                            let next_idx = curr.min(self.queue.len() - 1);
                            self.queue_index = Some(next_idx);
                            self.rebuild_shuffle(Some(next_idx));
                            return self.start_current_queue_track();
                        }
                    }
                    self.rebuild_shuffle(self.queue_index);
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
                }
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
                    Message::RadioLoaded,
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
                    Message::RadioLoaded,
                )
            }
            Message::RadioLoaded(res) => match res {
                Ok(tracks) if !tracks.is_empty() => {
                    let count = tracks.len();
                    let was_stopped = self.status == PlaybackStatus::Stopped;
                    if was_stopped || self.queue.is_empty() {
                        self.queue = tracks;
                        self.queue_index = Some(0);
                        self.rebuild_shuffle(Some(0));
                        self.show_toast(format!("Loaded {count} radio tracks"), ToastKind::Info);
                        self.start_current_queue_track()
                    } else {
                        let existing: HashSet<String> =
                            self.queue.iter().map(|t| t.id.clone()).collect();
                        let added: Vec<Track> = tracks
                            .into_iter()
                            .filter(|t| !existing.contains(&t.id))
                            .collect();
                        let n = added.len();
                        let urls: Vec<String> = added
                            .iter()
                            .filter_map(|t| t.thumbnail_url.clone())
                            .take(12)
                            .collect();
                        self.queue.extend(added);
                        self.rebuild_shuffle(self.queue_index);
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

            Message::StreamResolved { seq, track, result } => {
                if seq != self.play_seq {
                    return Task::none();
                }
                match result {
                    Ok(stream) => {
                        let cache_path = if self.settings.max_audio_cache_mb > 0 {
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
                        self.audio.send(AudioCommand::PlayStream {
                            track,
                            stream,
                            cache_path,
                        });
                    }
                    Err(e) => {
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
                        if self.current_track.is_some() {
                            return self.start_current_queue_track();
                        } else if !self.queue.is_empty() {
                            self.queue_index = Some(0);
                            return self.start_current_queue_track();
                        }
                    }
                    PlaybackStatus::Loading => {}
                }
                Task::none()
            }
            Message::NextTrack => self.advance_track(true),
            Message::PrevTrack => {
                if self.position_ms > 3500 {
                    self.audio.send(AudioCommand::SeekMs(0));
                    self.position_ms = 0;
                    self.smooth_position_ms = 0.0;
                    return Task::none();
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
                    let target_ms = (f64::from(frac) * self.duration_ms as f64) as u64;
                    self.position_ms = target_ms;
                    self.smooth_position_ms = target_ms as f64;
                    self.audio.send(AudioCommand::SeekMs(target_ms));
                    self.media_keys
                        .lock()
                        .update_playback(self.status, target_ms);
                    self.sync_discord_presence();
                }
                Task::none()
            }
            Message::SeekToMs(ms) => {
                self.position_ms = ms;
                self.smooth_position_ms = ms as f64;
                self.audio.send(AudioCommand::SeekMs(ms));
                self.media_keys.lock().update_playback(self.status, ms);
                self.sync_discord_presence();
                Task::none()
            }
            Message::VolumeChanged(v) => {
                let vol = v.clamp(0.0, 1.0);
                self.settings.volume = vol;
                if self.muted && vol > 0.0 {
                    self.muted = false;
                    self.audio.send(AudioCommand::SetMuted(false));
                }
                self.audio.send(AudioCommand::SetVolume(vol));
                self.media_keys.lock().set_volume(vol);
                let _ = save_settings(&self.paths, &self.settings);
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
                    self.status = status;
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
                    let delta = position_ms.saturating_sub(self.position_ms);
                    if delta > 0 && delta < 1500 && self.status == PlaybackStatus::Playing {
                        self.listen_accum_ms += delta;
                        if self.listen_accum_ms >= 5000 {
                            let secs = self.listen_accum_ms / 1000;
                            self.listen_accum_ms %= 1000;
                            self.library.add_listen_secs(&track_id, secs);
                            let _ = save_library(&self.paths, &self.library);
                        }
                    }
                    self.position_ms = position_ms;
                    self.smooth_position_ms = position_ms as f64;
                    if duration_ms > 0 {
                        self.duration_ms = duration_ms;
                    }
                    self.buffered_ratio = buffered_ratio;
                    self.spectrum = spectrum;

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
                                        let row_h = f32::from(self.settings.lyrics_font_size) * 2.15 + 16.0;
                                        let target_y = (idx as f32 * row_h - 140.0).max(0.0);
                                        return operation::scroll_to(
                                            self.lyrics_scroll_id.clone(),
                                            scrollable::AbsoluteOffset {
                                                x: None,
                                                y: Some(target_y),
                                            },
                                        );
                                    }
                                }
                            }
                        }
                    }
                    Task::none()
                }
                AudioEvent::TrackFinished(tid) => {
                    if self.current_track.as_ref().map(|t| t.id.as_str()) == Some(tid.as_str()) {
                        if self.repeat_mode == RepeatMode::One {
                            self.position_ms = 0;
                            self.smooth_position_ms = 0.0;
                            self.audio.send(AudioCommand::SeekMs(0));
                            self.audio.send(AudioCommand::Resume);
                            return Task::none();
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
                MediaControlEvent::Play => {
                    self.audio.send(AudioCommand::Resume);
                    Task::none()
                }
                MediaControlEvent::Pause => {
                    self.audio.send(AudioCommand::Pause);
                    Task::none()
                }
                MediaControlEvent::Toggle => self.update(Message::TogglePlayPause),
                MediaControlEvent::Next => self.update(Message::NextTrack),
                MediaControlEvent::Previous => self.update(Message::PrevTrack),
                MediaControlEvent::Stop => {
                    self.audio.send(AudioCommand::Stop);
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
                        self.route = Route::Search;
                        self.cinema_mode = false;
                        return operation::focus(self.search_input_id.clone());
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
                            let target = (self.position_ms + 5000).min(self.duration_ms);
                            return self.update(Message::SeekToMs(target));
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
                            self.route = Route::Search;
                            self.cinema_mode = false;
                            return operation::focus(self.search_input_id.clone());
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
                }
                Task::none()
            }
            Message::NudgeLyricsOffset(delta) => {
                self.settings.lyrics_offset_ms =
                    (self.settings.lyrics_offset_ms + delta).clamp(-15_000, 15_000);
                let _ = save_settings(&self.paths, &self.settings);
                Task::none()
            }

            Message::CoverLoaded { url, bytes } => {
                self.cover_pending.remove(&url);
                if let Some(bytes) = bytes {
                    save_cached_cover(&self.paths, &url, &bytes);
                    let handle = iced_image::Handle::from_bytes(bytes.clone());
                    self.covers.insert(url.clone(), handle);
                    if let Some(pal) = extract_cover_palette(&bytes) {
                        self.cover_palettes.insert(url.clone(), pal);
                        if self
                            .current_track
                            .as_ref()
                            .and_then(|t| t.thumbnail_url.as_deref())
                            == Some(url.as_str())
                        {
                            self.dynamic_palette = Some(pal);
                        }
                    }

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
                    }
                }
                Task::none()
            }

            Message::ToggleLike(track) => {
                let liked = self.library.toggle_like(track.clone());
                let _ = save_library(&self.paths, &self.library);
                self.show_toast(
                    if liked {
                        format!("Liked \"{}\"", track.title)
                    } else {
                        format!("Removed \"{}\" from Liked Songs", track.title)
                    },
                    ToastKind::Info,
                );
                Task::none()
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
                self.add_to_playlist_modal = Some(track);
                self.new_playlist_name.clear();
                Task::none()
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
                if matches!(&self.route, Route::Playlist { id: pid, is_local: true } if pid == &id) {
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
                    let _ = save_settings(&self.paths, &self.settings);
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
                let _ = save_settings(&self.paths, &self.settings);
                Task::none()
            }
            Message::ClearCaches => {
                clear_all_caches(&self.paths);
                self.covers.clear();
                self.cover_palettes.clear();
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
                primary: palette.accent,
                secondary: palette.accent_secondary,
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
            primary: palette.accent,
            secondary: palette.accent_secondary,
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

    fn refresh_open_local_playlist(&mut self, playlist_id: &str) {
        if let Route::Playlist { id, is_local: true } = &self.route {
            if id == playlist_id {
                if let Some(pl) = self.library.playlists.iter().find(|p| p.id == playlist_id) {
                    self.current_playlist = Some(PlaylistDetail {
                        id: pl.id.clone(),
                        title: pl.name.clone(),
                        author: Some("Local Playlist".to_string()),
                        description: (!pl.description.is_empty()).then(|| pl.description.clone()),
                        thumbnail_url: pl.tracks.first().and_then(|t| t.thumbnail_url.clone()),
                        track_count: Some(pl.tracks.len() as u64),
                        tracks: pl.tracks.clone(),
                        is_local: true,
                    });
                }
            }
        }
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
        Task::perform(
            async move { backend.search(&q, cat).await.map_err(|e| e.to_string()) },
            Message::SearchCompleted,
        )
    }

    fn start_current_queue_track(&mut self) -> Task<Message> {
        let Some(idx) = self.queue_index else {
            return Task::none();
        };
        let Some(track) = self.queue.get(idx).cloned() else {
            return Task::none();
        };
        let Some(backend) = self.backend.clone() else {
            self.show_toast("YouTube Music backend still initializing", ToastKind::Info);
            return Task::none();
        };

        self.play_seq += 1;
        let seq = self.play_seq;
        self.current_track = Some(track.clone());
        self.status = PlaybackStatus::Loading;
        self.position_ms = 0;
        self.smooth_position_ms = 0.0;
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

        // Update cover / dynamic palette / media keys immediately if cover already cached
        let cover_path = track
            .thumbnail_url
            .as_deref()
            .map(|u| self.paths.cover_path(u));
        if let Some(u) = &track.thumbnail_url {
            if let Some(pal) = self.cover_palettes.get(u).copied() {
                self.dynamic_palette = Some(pal);
            } else if let Some(bytes) = load_cached_cover(&self.paths, u) {
                if let Some(pal) = extract_cover_palette(&bytes) {
                    self.cover_palettes.insert(u.clone(), pal);
                    self.dynamic_palette = Some(pal);
                }
            }
        }
        {
            let mut mk = self.media_keys.lock();
            mk.update_metadata(Some(&track), cover_path.as_deref());
            mk.update_playback(PlaybackStatus::Loading, 0);
        }

        let quality = self.settings.audio_quality;
        let t_for_stream = track.clone();
        let backend_stream = backend.clone();
        let stream_task = Task::perform(
            async move {
                let res = backend_stream
                    .resolve_stream(&t_for_stream.id, quality)
                    .await
                    .map_err(|e| e.to_string());
                (seq, t_for_stream, res)
            },
            |(seq, track, result)| Message::StreamResolved { seq, track, result },
        );

        let lyrics_task = self.fetch_lyrics_task(&track, backend);
        let cover_task = self.preload_track_cover(&track);

        Task::batch([stream_task, lyrics_task, cover_task])
    }

    fn fetch_lyrics_task(&self, track: &Track, backend: YtmBackend) -> Task<Message> {
        let track_id = track.id.clone();
        if let Some(cached) = load_cached_lyrics(&self.paths, &track_id) {
            return Task::done(Message::LyricsLoaded {
                track_id,
                result: Some(cached),
            });
        }

        let track_clone = track.clone();
        let client = self.lyrics_client.clone();
        let use_lrclib = self.settings.lrclib_enabled;
        let use_ytm = self.settings.ytm_lyrics_fallback;

        Task::perform(
            async move {
                let mut result = None;
                if use_lrclib {
                    result = client.fetch_from_lrclib(&track_clone).await;
                }
                if result.is_none() && use_ytm {
                    result = backend.get_ytm_lyrics(&track_clone).await;
                }
                (track_id, result)
            },
            |(track_id, result)| Message::LyricsLoaded { track_id, result },
        )
    }

    fn advance_track(&mut self, manual: bool) -> Task<Message> {
        if self.queue.is_empty() {
            return Task::none();
        }
        let next_idx = if self.shuffle_enabled && !self.shuffle_order.is_empty() {
            let pos = self
                .queue_index
                .and_then(|qi| self.shuffle_order.iter().position(|&x| x == qi))
                .unwrap_or(0);
            if pos + 1 < self.shuffle_order.len() {
                Some(self.shuffle_order[pos + 1])
            } else if self.repeat_mode == RepeatMode::All || manual {
                Some(self.shuffle_order[0])
            } else {
                None
            }
        } else {
            let curr = self.queue_index.unwrap_or(0);
            if curr + 1 < self.queue.len() {
                Some(curr + 1)
            } else if self.repeat_mode == RepeatMode::All {
                Some(0)
            } else {
                None
            }
        };

        if let Some(ni) = next_idx {
            self.queue_index = Some(ni);
            self.start_current_queue_track()
        } else if self.settings.autoplay_radio {
            if let (Some(curr), Some(backend)) = (self.current_track.clone(), self.backend.clone()) {
                let seed_id = curr.id;
                let existing: HashSet<String> = self.queue.iter().map(|t| t.id.clone()).collect();
                return Task::perform(
                    async move {
                        let tracks = backend.get_radio_tracks(&seed_id).await.map_err(|e| e.to_string())?;
                        Ok(tracks.into_iter().filter(|t| !existing.contains(&t.id)).collect())
                    },
                    |res: Result<Vec<Track>, String>| match res {
                        Ok(new_tracks) if !new_tracks.is_empty() => Message::RadioLoaded(Ok(new_tracks)),
                        Ok(_) => Message::Noop,
                        Err(e) => Message::RadioLoaded(Err(e)),
                    },
                );
            }
            Task::none()
        } else {
            self.audio.send(AudioCommand::Stop);
            Task::none()
        }
    }

    fn prev_track(&mut self) -> Task<Message> {
        if self.queue.is_empty() {
            return Task::none();
        }
        let prev_idx = if self.shuffle_enabled && !self.shuffle_order.is_empty() {
            let pos = self
                .queue_index
                .and_then(|qi| self.shuffle_order.iter().position(|&x| x == qi))
                .unwrap_or(0);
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
            if let Some(bytes) = load_cached_cover(&self.paths, &url) {
                self.covers
                    .insert(url.clone(), iced_image::Handle::from_bytes(bytes.clone()));
                if let Some(pal) = extract_cover_palette(&bytes) {
                    self.cover_palettes.insert(url.clone(), pal);
                    if self
                        .current_track
                        .as_ref()
                        .and_then(|t| t.thumbnail_url.as_deref())
                        == Some(url.as_str())
                    {
                        self.dynamic_palette = Some(pal);
                    }
                }
                continue;
            }
            self.cover_pending.insert(url.clone());
            let http = self.http.clone();
            tasks.push(Task::perform(
                async move {
                    let bytes = match http.get(&url).send().await {
                        Ok(resp) if resp.status().is_success() => {
                            resp.bytes().await.ok().map(|b| b.to_vec())
                        }
                        _ => None,
                    };
                    (url, bytes)
                },
                |(url, bytes)| Message::CoverLoaded { url, bytes },
            ));
        }
        Task::batch(tasks)
    }

    pub fn cache_summary_mb(&self) -> (f64, f64, f64) {
        let (audio, covers, lyrics) = cache_usage_bytes(&self.paths);
        let mb = 1024.0 * 1024.0;
        (audio as f64 / mb, covers as f64 / mb, lyrics as f64 / mb)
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

fn open_external_url(url: &str) -> bool {
    #[cfg(target_os = "windows")]
    {
        return std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn()
            .is_ok();
    }
    #[cfg(target_os = "linux")]
    {
        return std::process::Command::new("xdg-open")
            .arg(url)
            .spawn()
            .is_ok();
    }
    #[cfg(target_os = "macos")]
    {
        return std::process::Command::new("open")
            .arg(url)
            .spawn()
            .is_ok();
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        let _ = url;
        false
    }
}
