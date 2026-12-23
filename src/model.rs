use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ArtistRef {
    pub id: Option<String>,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AlbumRef {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artists: Vec<ArtistRef>,
    pub album: Option<AlbumRef>,
    pub duration_secs: Option<u32>,
    pub thumbnail_url: Option<String>,
    pub is_explicit: bool,
    pub is_video: bool,
}

impl Track {
    pub fn artist_line(&self) -> String {
        if self.artists.is_empty() {
            "Unknown Artist".to_string()
        } else {
            self.artists
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        }
    }

    pub fn primary_artist(&self) -> &str {
        self.artists
            .first()
            .map(|a| a.name.as_str())
            .unwrap_or("Unknown Artist")
    }

    #[allow(dead_code)]
    pub fn formatted_duration(&self) -> String {
        format_seconds(self.duration_secs.unwrap_or(0))
    }
}

pub fn format_seconds(secs: u32) -> String {
    let mins = secs / 60;
    let rem = secs % 60;
    format!("{mins}:{rem:02}")
}

pub fn format_millis(ms: u64) -> String {
    format_seconds((ms / 1000) as u32)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AlbumSummary {
    pub id: String,
    pub title: String,
    pub artists: Vec<ArtistRef>,
    pub year: Option<u16>,
    pub album_type: String,
    pub thumbnail_url: Option<String>,
}

impl AlbumSummary {
    pub fn artist_line(&self) -> String {
        if self.artists.is_empty() {
            "Various Artists".to_string()
        } else {
            self.artists
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AlbumDetail {
    pub id: String,
    #[allow(dead_code)]
    pub playlist_id: Option<String>,
    pub title: String,
    pub artists: Vec<ArtistRef>,
    pub description: Option<String>,
    pub album_type: String,
    pub year: Option<u16>,
    pub thumbnail_url: Option<String>,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ArtistSummary {
    pub id: String,
    pub name: String,
    pub subtitle: Option<String>,
    pub thumbnail_url: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ArtistDetail {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub subscriber_text: Option<String>,
    pub thumbnail_url: Option<String>,
    pub top_tracks: Vec<Track>,
    pub albums: Vec<AlbumSummary>,
    pub playlists: Vec<PlaylistSummary>,
    pub similar_artists: Vec<ArtistSummary>,
    #[allow(dead_code)]
    pub tracks_playlist_id: Option<String>,
    pub radio_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PlaylistSummary {
    pub id: String,
    pub title: String,
    pub author: Option<String>,
    pub track_count: Option<u64>,
    pub thumbnail_url: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct PlaylistDetail {
    pub id: String,
    pub title: String,
    pub author: Option<String>,
    pub description: Option<String>,
    pub thumbnail_url: Option<String>,
    pub track_count: Option<u64>,
    pub tracks: Vec<Track>,
    pub is_local: bool,
}

#[derive(Debug, Clone)]
pub enum ShelfItem {
    Track(Track),
    Album(AlbumSummary),
    Artist(ArtistSummary),
    Playlist(PlaylistSummary),
}

#[derive(Debug, Clone, Default)]
pub struct HomeShelf {
    pub title: String,
    pub subtitle: Option<String>,
    pub items: Vec<ShelfItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoodGenre {
    pub id: String,
    pub name: String,
    pub is_mood: bool,
    pub color_rgb: [u8; 3],
}

#[derive(Debug, Clone, Default)]
pub struct GenreDetail {
    #[allow(dead_code)]
    pub id: String,
    pub name: String,
    pub sections: Vec<(String, Vec<PlaylistSummary>)>,
}

#[derive(Debug, Clone, Default)]
pub struct HomeFeedData {
    pub shelves: Vec<HomeShelf>,
    pub chart_tracks: Vec<Track>,
    pub chart_artists: Vec<ArtistSummary>,
    pub new_albums: Vec<AlbumSummary>,
    pub moods_genres: Vec<MoodGenre>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SearchCategory {
    #[default]
    All,
    Songs,
    Videos,
    Albums,
    Artists,
    Playlists,
}

impl SearchCategory {
    pub const ALL: [SearchCategory; 6] = [
        SearchCategory::All,
        SearchCategory::Songs,
        SearchCategory::Videos,
        SearchCategory::Albums,
        SearchCategory::Artists,
        SearchCategory::Playlists,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Songs => "Songs",
            Self::Videos => "Videos",
            Self::Albums => "Albums",
            Self::Artists => "Artists",
            Self::Playlists => "Playlists",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SearchResultsData {
    #[allow(dead_code)]
    pub query: String,
    #[allow(dead_code)]
    pub category: SearchCategory,
    pub corrected_query: Option<String>,
    pub tracks: Vec<Track>,
    pub albums: Vec<AlbumSummary>,
    pub artists: Vec<ArtistSummary>,
    pub playlists: Vec<PlaylistSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricWord {
    pub text: String,
    pub start_ms: u64,
    pub end_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricLine {
    pub start_ms: u64,
    pub end_ms: Option<u64>,
    pub text: String,
    pub words: Vec<LyricWord>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LyricsSource {
    LrcLibWordSynced,
    LrcLibSynced,
    LrcLibPlain,
    YouTubeMusic,
    Instrumental,
    #[default]
    None,
}

impl LyricsSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::LrcLibWordSynced => "LRCLIB · Word-Synced",
            Self::LrcLibSynced => "LRCLIB · Synced",
            Self::LrcLibPlain => "LRCLIB · Plain",
            Self::YouTubeMusic => "YouTube Music",
            Self::Instrumental => "Instrumental",
            Self::None => "No Lyrics",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LyricsData {
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub source: LyricsSource,
    pub instrumental: bool,
    pub lines: Vec<LyricLine>,
    pub plain_text: String,
}

impl LyricsData {
    pub fn is_synced(&self) -> bool {
        matches!(
            self.source,
            LyricsSource::LrcLibWordSynced | LyricsSource::LrcLibSynced
        ) && !self.lines.is_empty()
    }

    pub fn active_line_index(&self, position_ms: u64) -> Option<usize> {
        if !self.is_synced() || self.lines.is_empty() {
            return None;
        }
        let idx = self.lines.partition_point(|line| line.start_ms <= position_ms);
        if idx == 0 {
            None
        } else {
            Some(idx - 1)
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StreamInfo {
    #[allow(dead_code)]
    pub track_id: String,
    pub itag: u32,
    pub url: String,
    pub user_agent: String,
    pub codec_label: String,
    pub container_ext: String,
    #[allow(dead_code)]
    pub bitrate_kbps: u32,
    pub content_length: u64,
    pub duration_ms: Option<u64>,
    pub loudness_db: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

impl RepeatMode {
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AudioQuality {
    #[default]
    BestOpus,
    BalancedAac,
    DataSaver,
}

impl AudioQuality {
    pub const ALL: [AudioQuality; 3] = [
        AudioQuality::BestOpus,
        AudioQuality::BalancedAac,
        AudioQuality::DataSaver,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::BestOpus => "Best (Opus ~160 kbps)",
            Self::BalancedAac => "Balanced (AAC ~128 kbps)",
            Self::DataSaver => "Data Saver (Opus ~64 kbps)",
        }
    }
}

impl std::fmt::Display for AudioQuality {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AccentMode {
    #[default]
    #[serde(alias = "Dynamic")]
    Crimson,
    Mint,
    Indigo,
    Emerald,
    Amber,
    Rose,
}

impl AccentMode {
    pub const ALL: [AccentMode; 6] = [
        AccentMode::Crimson,
        AccentMode::Mint,
        AccentMode::Indigo,
        AccentMode::Emerald,
        AccentMode::Amber,
        AccentMode::Rose,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Crimson => "Crimson Red",
            Self::Mint => "Pistachio Mint",
            Self::Indigo => "Indigo",
            Self::Emerald => "Emerald",
            Self::Amber => "Amber",
            Self::Rose => "Rose",
        }
    }
}

impl std::fmt::Display for AccentMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// What to show below each line of the lyrics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LyricsExtraMode {
    #[default]
    Off,
    Romanized,
    Translated,
    Both,
}

impl LyricsExtraMode {
    pub const ALL: [Self; 4] = [Self::Off, Self::Romanized, Self::Translated, Self::Both];

    pub fn romanized(self) -> bool {
        matches!(self, Self::Romanized | Self::Both)
    }

    pub fn translated(self) -> bool {
        matches!(self, Self::Translated | Self::Both)
    }
}

impl std::fmt::Display for LyricsExtraMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Off => "Off",
            Self::Romanized => "Romanization",
            Self::Translated => "Translation",
            Self::Both => "Both",
        })
    }
}

pub const SYSTEM_DEFAULT_FONT: &str = "System Default";
pub const EQ_BANDS: usize = 10;
pub const EQ_FREQS: [f32; EQ_BANDS] = [
    31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];
pub const EQ_LABELS: [&str; EQ_BANDS] = [
    "31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum UiMode {
    #[default]
    Basic,
    Gradient,
}

impl UiMode {
    pub const ALL: [UiMode; 2] = [UiMode::Basic, UiMode::Gradient];

    pub fn label(self) -> &'static str {
        match self {
            Self::Basic => "Basic",
            Self::Gradient => "Gradient (Reactive)",
        }
    }
}

impl std::fmt::Display for UiMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum EqPreset {
    #[default]
    Flat,
    BassBoost,
    Vocal,
    Electronic,
    Rock,
    TrebleBoost,
    LateNight,
    Custom,
}

impl EqPreset {
    pub const ALL: [EqPreset; 8] = [
        EqPreset::Flat,
        EqPreset::BassBoost,
        EqPreset::Vocal,
        EqPreset::Electronic,
        EqPreset::Rock,
        EqPreset::TrebleBoost,
        EqPreset::LateNight,
        EqPreset::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Flat => "Flat",
            Self::BassBoost => "Bass Boost",
            Self::Vocal => "Vocal",
            Self::Electronic => "Electronic",
            Self::Rock => "Rock",
            Self::TrebleBoost => "Treble Boost",
            Self::LateNight => "Late Night",
            Self::Custom => "Custom",
        }
    }

    pub fn gains(self) -> [f32; EQ_BANDS] {
        match self {
            Self::Flat | Self::Custom => [0.0; EQ_BANDS],
            Self::BassBoost => [6.5, 5.5, 4.0, 2.0, 0.5, 0.0, 0.0, 0.5, 1.0, 1.0],
            Self::Vocal => [-2.0, -1.5, -0.5, 1.5, 3.5, 4.5, 4.0, 2.5, 1.0, 0.0],
            Self::Electronic => [4.5, 3.5, 1.5, 0.0, -1.5, 0.5, 2.0, 3.5, 4.5, 4.0],
            Self::Rock => [4.0, 3.0, 1.5, -0.5, -1.5, 0.5, 2.5, 3.5, 4.0, 3.5],
            Self::TrebleBoost => [-1.0, -0.5, 0.0, 0.0, 0.5, 1.5, 3.0, 4.5, 5.5, 6.0],
            Self::LateNight => [2.5, 2.0, 1.0, 0.5, 1.0, 1.5, 1.0, -1.0, -2.5, -3.5],
        }
    }
}

impl std::fmt::Display for EqPreset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub audio_quality: AudioQuality,
    pub output_device: Option<String>,
    pub volume: f32,
    pub normalize_loudness: bool,
    pub crossfade_secs: u8,
    pub autoplay_radio: bool,
    pub lrclib_enabled: bool,
    pub ytm_lyrics_fallback: bool,
    pub lyrics_auto_scroll: bool,
    pub lyrics_font_size: u16,
    pub lyrics_offset_ms: i64,
    pub accent_mode: AccentMode,
    pub ui_mode: UiMode,
    pub ui_font: String,
    pub eq_enabled: bool,
    pub eq_preset: EqPreset,
    pub eq_gains: [f32; EQ_BANDS],
    pub ambient_backdrop: bool,
    /// Colour gradients from the playing track's cover instead of the accent.
    pub gradient_from_cover: bool,
    pub visualizer_enabled: bool,
    pub sidebar_compact: bool,
    pub max_audio_cache_mb: u32,
    pub chart_country: String,
    pub auto_check_updates: bool,
    pub update_remind_after_ts: Option<i64>,
    pub discord_rpc_enabled: bool,
    pub discord_client_id: String,
    /// Keep playing when the main window is closed.
    pub close_to_background: bool,
    pub background_hint_shown: bool,
    pub start_with_system: bool,
    pub notify_track_change: bool,
    /// Send likes to the YouTube Music account as well.
    pub sync_likes: bool,
    pub lyrics_extras: LyricsExtraMode,
    pub lyrics_language: String,
    pub lastfm_api_key: String,
    pub lastfm_api_secret: String,
    /// User name and session key.
    pub lastfm_session: Option<(String, String)>,
    /// Whether the first-start guide still has to be shown.
    pub show_welcome: bool,
    pub ytm_cookie: String,
    pub ytm_oauth: Option<innertube_rs::OAuth2Tokens>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            audio_quality: AudioQuality::BestOpus,
            output_device: None,
            volume: 0.85,
            normalize_loudness: true,
            crossfade_secs: 0,
            autoplay_radio: true,
            lrclib_enabled: true,
            ytm_lyrics_fallback: true,
            lyrics_auto_scroll: true,
            lyrics_font_size: 30,
            lyrics_offset_ms: 0,
            accent_mode: AccentMode::Crimson,
            ui_mode: UiMode::Basic,
            ui_font: SYSTEM_DEFAULT_FONT.to_string(),
            eq_enabled: false,
            eq_preset: EqPreset::Flat,
            eq_gains: [0.0; EQ_BANDS],
            ambient_backdrop: true,
            gradient_from_cover: false,
            visualizer_enabled: true,
            sidebar_compact: true,
            max_audio_cache_mb: 512,
            chart_country: "US".to_string(),
            auto_check_updates: true,
            update_remind_after_ts: None,
            discord_rpc_enabled: true,
            discord_client_id: option_env!("TUNER_DISCORD_CLIENT_ID")
                .unwrap_or("")
                .to_string(),
            close_to_background: false,
            background_hint_shown: false,
            start_with_system: false,
            notify_track_change: false,
            sync_likes: true,
            lyrics_extras: LyricsExtraMode::Off,
            lyrics_language: "en".to_string(),
            lastfm_api_key: String::new(),
            lastfm_api_secret: String::new(),
            lastfm_session: None,
            show_welcome: false,
            ytm_cookie: String::new(),
            ytm_oauth: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalPlaylist {
    pub id: String,
    pub name: String,
    pub description: String,
    pub created_at: i64,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub track: Track,
    pub played_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TrackPlayStat {
    pub track: Track,
    pub play_count: u64,
    pub listen_secs: u64,
    pub last_played_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LibraryData {
    pub liked_tracks: Vec<Track>,
    pub saved_albums: Vec<AlbumSummary>,
    pub saved_artists: Vec<ArtistSummary>,
    pub playlists: Vec<LocalPlaylist>,
    pub history: Vec<HistoryEntry>,
    pub stats: HashMap<String, TrackPlayStat>,
    pub total_listen_secs: u64,
}

impl LibraryData {
    pub fn is_liked(&self, track_id: &str) -> bool {
        self.liked_tracks.iter().any(|t| t.id == track_id)
    }

    pub fn is_album_saved(&self, album_id: &str) -> bool {
        self.saved_albums.iter().any(|a| a.id == album_id)
    }

    pub fn is_artist_saved(&self, artist_id: &str) -> bool {
        self.saved_artists.iter().any(|a| a.id == artist_id)
    }

    pub fn toggle_like(&mut self, track: Track) -> bool {
        if let Some(pos) = self.liked_tracks.iter().position(|t| t.id == track.id) {
            self.liked_tracks.remove(pos);
            false
        } else {
            self.liked_tracks.insert(0, track);
            true
        }
    }

    pub fn toggle_save_album(&mut self, album: AlbumSummary) -> bool {
        if let Some(pos) = self.saved_albums.iter().position(|a| a.id == album.id) {
            self.saved_albums.remove(pos);
            false
        } else {
            self.saved_albums.insert(0, album);
            true
        }
    }

    pub fn toggle_save_artist(&mut self, artist: ArtistSummary) -> bool {
        if let Some(pos) = self.saved_artists.iter().position(|a| a.id == artist.id) {
            self.saved_artists.remove(pos);
            false
        } else {
            self.saved_artists.insert(0, artist);
            true
        }
    }

    pub fn record_play(&mut self, track: &Track) {
        let now = chrono::Utc::now().timestamp();
        self.history.retain(|h| h.track.id != track.id);
        self.history.insert(
            0,
            HistoryEntry {
                track: track.clone(),
                played_at: now,
            },
        );
        self.history.truncate(200);

        let entry = self
            .stats
            .entry(track.id.clone())
            .or_insert_with(|| TrackPlayStat {
                track: track.clone(),
                play_count: 0,
                listen_secs: 0,
                last_played_at: now,
            });
        entry.track = track.clone();
        entry.play_count += 1;
        entry.last_played_at = now;
    }

    pub fn add_listen_secs(&mut self, track_id: &str, secs: u64) {
        self.total_listen_secs += secs;
        if let Some(stat) = self.stats.get_mut(track_id) {
            stat.listen_secs += secs;
        }
    }

    pub fn top_played(&self, limit: usize) -> Vec<&TrackPlayStat> {
        let mut items: Vec<&TrackPlayStat> = self.stats.values().collect();
        items.sort_by(|a, b| {
            b.play_count
                .cmp(&a.play_count)
                .then(b.listen_secs.cmp(&a.listen_secs))
        });
        items.truncate(limit);
        items
    }
}

#[derive(Debug, Clone, Default)]
pub struct YtmAccountLibrary {
    pub liked_tracks: Vec<Track>,
    pub saved_albums: Vec<AlbumSummary>,
    pub saved_artists: Vec<ArtistSummary>,
    pub saved_playlists: Vec<PlaylistSummary>,
    pub history: Vec<Track>,
}

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

pub const BUILD_VERSION: &str = match option_env!("TUNER_BUILD_VERSION") {
    Some(v) if !v.is_empty() => v,
    _ => env!("CARGO_PKG_VERSION"),
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub version: String,
    pub url: String,
    /// The installer for this system, if the release has one.
    pub asset: Option<ReleaseAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
    pub sha256: String,
}

pub fn parse_semver_triplet(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?.trim();
    if core.is_empty() {
        return None;
    }
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver_triplet(current), parse_semver_triplet(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

pub fn github_releases_api_url(repo_url: &str) -> Option<String> {
    let trimmed = repo_url.trim().trim_end_matches('/').trim_end_matches(".git");
    let rest = trimmed
        .strip_prefix("https://github.com/")
        .or_else(|| trimmed.strip_prefix("http://github.com/"))?;
    let mut segs = rest.split('/');
    let owner = segs.next().filter(|s| !s.is_empty())?;
    let repo = segs.next().filter(|s| !s.is_empty())?;
    Some(format!(
        "https://api.github.com/repos/{owner}/{repo}/releases/latest"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_versions_with_prefixes_and_metadata() {
        assert!(is_newer_version("0.1.0", "0.1.1"));
        assert!(is_newer_version("0.1.0+ac4c174", "v0.2.0"));
        assert!(!is_newer_version("0.2.0", "v0.1.9"));
        assert!(!is_newer_version("0.1.0", "v0.1.0"));
    }

    #[test]
    fn builds_github_releases_api_url() {
        assert_eq!(
            github_releases_api_url("https://github.com/example/Tuner.git").as_deref(),
            Some("https://api.github.com/repos/example/Tuner/releases/latest")
        );
        assert_eq!(github_releases_api_url("https://example.com/foo/bar"), None);
    }
}
