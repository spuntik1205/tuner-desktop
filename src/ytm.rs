use crate::model::{
    AlbumDetail, AlbumRef, AlbumSummary, ArtistDetail, ArtistRef, ArtistSummary, AudioQuality,
    GenreDetail, HomeFeedData, HomeShelf, LyricLine, LyricsData, LyricsSource, MoodGenre,
    PlaylistDetail, PlaylistSummary, SearchCategory, SearchResultsData, ShelfItem, StreamInfo,
    Track, YtmAccountLibrary,
};
use anyhow::{anyhow, Context, Result};
use innertube_rs::constants::clients;
use innertube_rs::endpoints::music::parse_music_watch_response;
use innertube_rs::endpoints::player::resolve_stream_url;
use innertube_rs::models::format::StreamingFormat;
use innertube_rs::models::music::{
    MusicAlbumItem, MusicArtistItem, MusicHomeItem, MusicLibraryKind, MusicPlaylistItem,
    MusicSearchFilter, MusicTrackItem,
};
use innertube_rs::models::video::PlayerResponse;
use innertube_rs::{DeviceAndUserCode, Innertube, OAuth2ClientID, OAuth2Tokens, SessionOptions};
use rand::seq::IndexedRandom;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;

struct InnerClients {
    it: Option<Innertube>,
    player_it: Option<Innertube>,
    cookie: String,
    oauth_tokens: Option<OAuth2Tokens>,
    country: String,
}

#[derive(Clone)]
pub struct YtmBackend {
    clients: Arc<RwLock<InnerClients>>,
    cache_dir: PathBuf,
}

impl std::fmt::Debug for YtmBackend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("YtmBackend")
            .field("cache_dir", &self.cache_dir)
            .finish()
    }
}

impl YtmBackend {
    pub async fn new(
        cache_dir: PathBuf,
        initial_cookie: String,
        initial_oauth: Option<OAuth2Tokens>,
    ) -> Result<Self> {
        let it = build_innertube(&initial_cookie, initial_oauth.as_ref(), None).await?;
        Ok(Self {
            clients: Arc::new(RwLock::new(InnerClients {
                it: Some(it),
                player_it: None,
                cookie: initial_cookie,
                oauth_tokens: initial_oauth,
                country: "US".to_string(),
            })),
            cache_dir,
        })
    }

    /// Switches the session to these credentials (both empty means signed out).
    /// A cookie takes precedence over OAuth tokens. Does nothing if unchanged.
    pub async fn set_credentials(
        &self,
        cookie: String,
        oauth: Option<OAuth2Tokens>,
    ) -> Result<()> {
        let oauth = if cookie.trim().is_empty() { oauth } else { None };
        let country = {
            let guard = self.clients.read().await;
            let same_oauth = serde_json::to_value(&guard.oauth_tokens).ok()
                == serde_json::to_value(&oauth).ok();
            if guard.it.is_some() && guard.cookie == cookie && same_oauth {
                return Ok(());
            }
            guard.country.clone()
        };
        let it = build_innertube(&cookie, oauth.as_ref(), Some(country.as_str())).await?;
        let mut guard = self.clients.write().await;
        guard.it = Some(it);
        guard.cookie = cookie;
        guard.oauth_tokens = oauth;
        Ok(())
    }

    pub async fn request_device_code(&self) -> Result<(OAuth2ClientID, DeviceAndUserCode)> {
        let it = self.ensure_innertube().await?;
        it.request_oauth_code()
            .await
            .map_err(|e| anyhow!("Google device code request failed: {e}"))
    }

    pub async fn poll_device_oauth(
        &self,
        client: OAuth2ClientID,
        code: DeviceAndUserCode,
    ) -> Result<OAuth2Tokens> {
        let it = self.ensure_innertube().await?;
        it.poll_oauth_token(&client, &code)
            .await
            .map_err(|e| anyhow!("Google authorization failed: {e}"))
    }

    async fn ensure_innertube(&self) -> Result<Innertube> {
        let (existing, cookie, oauth, country) = {
            let guard = self.clients.read().await;
            (
                guard.it.clone(),
                guard.cookie.clone(),
                guard.oauth_tokens.clone(),
                guard.country.clone(),
            )
        };
        if let Some(it) = existing {
            return Ok(it);
        }
        let it = build_innertube(&cookie, oauth.as_ref(), Some(country.as_str())).await?;
        self.clients.write().await.it = Some(it.clone());
        Ok(it)
    }

    /// Dedicated cookie-free InnerTube client for `/player` stream resolution.
    /// Mobile/VR player clients (`VISIONOS`, `ANDROID_VR`) reject web `Cookie` /
    /// `SAPISIDHASH` headers with `400 INVALID_ARGUMENT`.
    async fn ensure_player_innertube(&self) -> Result<Innertube> {
        let (existing, country) = {
            let guard = self.clients.read().await;
            (guard.player_it.clone(), guard.country.clone())
        };
        if let Some(it) = existing {
            return Ok(it);
        }
        let it = build_innertube("", None, Some(country.as_str())).await?;
        self.clients.write().await.player_it = Some(it.clone());
        Ok(it)
    }

    async fn post_ytmusic(&self, endpoint: &str, payload: Value) -> Result<Value> {
        let it = self.ensure_innertube().await?;
        let resp = it
            .session
            .post_innertube_client("YTMUSIC", endpoint, payload)
            .await
            .map_err(|e| anyhow!("YTMUSIC {endpoint} failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(anyhow!("YTMUSIC {endpoint} returned HTTP {}", resp.status()));
        }
        let val: Value = resp
            .json()
            .await
            .map_err(|e| anyhow!("Invalid JSON from YTMUSIC {endpoint}: {e}"))?;
        Ok(val)
    }

    pub async fn load_home(&self, country_code: &str) -> Result<HomeFeedData> {
        let normalized_country = normalize_country_code(country_code);
        if self.clients.read().await.country != normalized_country {
            self.clients.write().await.country = normalized_country.clone();
        }
        let it = self.ensure_innertube().await?;

        let home_fut = async { it.music().get_home().await };
        let explore_fut = self.post_ytmusic("/browse", json!({ "browseId": "FEmusic_explore" }));
        let charts_fut = self.post_ytmusic(
            "/browse",
            json!({
                "browseId": "FEmusic_charts",
                "formData": { "selectedValues": [normalized_country] }
            }),
        );
        let genres_fut = self.post_ytmusic(
            "/browse",
            json!({ "browseId": "FEmusic_moods_and_genres" }),
        );

        let (home_feed, explore_res, charts_res, genres_res) =
            tokio::join!(home_fut, explore_fut, charts_fut, genres_fut);

        if let (Err(e), Err(_), Err(_), Err(_)) =
            (&home_feed, &explore_res, &charts_res, &genres_res)
        {
            return Err(anyhow!("{e}"));
        }

        let mut shelves = Vec::new();
        if let Ok(feed) = home_feed {
            for shelf in feed.shelves {
                let items: Vec<ShelfItem> = shelf
                    .items
                    .into_iter()
                    .map(|item| match item {
                        MusicHomeItem::Track(t) => ShelfItem::Track(map_it_track(t)),
                        MusicHomeItem::Album(a) => ShelfItem::Album(map_it_album(a)),
                        MusicHomeItem::Artist(a) => ShelfItem::Artist(map_it_artist(a)),
                        MusicHomeItem::Playlist(p) => ShelfItem::Playlist(map_it_playlist(p)),
                    })
                    .collect();
                if !items.is_empty() {
                    shelves.push(HomeShelf {
                        title: shelf.title,
                        subtitle: shelf.subtitle,
                        items,
                    });
                }
            }
        }

        let (trending_tracks, new_albums) = match explore_res {
            Ok(raw) => parse_explore_json(&raw),
            Err(_) => (Vec::new(), Vec::new()),
        };

        let (mut chart_tracks, chart_artists, chart_playlists) = match charts_res {
            Ok(raw) => parse_charts_json(&raw),
            Err(_) => (Vec::new(), Vec::new(), Vec::new()),
        };

        if chart_tracks.is_empty() {
            chart_tracks = trending_tracks;
        }

        if !chart_playlists.is_empty() {
            shelves.push(HomeShelf {
                title: "Chart Playlists".to_string(),
                subtitle: None,
                items: chart_playlists.into_iter().map(ShelfItem::Playlist).collect(),
            });
        }

        let moods_genres = genres_res
            .map(|raw| parse_moods_genres_json(&raw))
            .unwrap_or_default();

        Ok(HomeFeedData {
            shelves,
            chart_tracks,
            chart_artists,
            new_albums,
            moods_genres,
        })
    }

    pub async fn search_suggestions(&self, query: &str) -> Vec<String> {
        if query.trim().is_empty() {
            return Vec::new();
        }
        let Ok(it) = self.ensure_innertube().await else {
            return Vec::new();
        };
        match it.music().get_search_suggestions(query).await {
            Ok(res) => res.suggestions,
            Err(_) => Vec::new(),
        }
    }

    pub async fn search(&self, query: &str, category: SearchCategory) -> Result<SearchResultsData> {
        let query = query.trim().to_string();
        if query.is_empty() {
            return Ok(SearchResultsData::default());
        }

        match category {
            SearchCategory::Playlists => {
                let (feat_res, comm_res) = tokio::join!(
                    self.post_ytmusic(
                        "/search",
                        json!({
                            "query": &query,
                            "params": MusicSearchFilter::FeaturedPlaylists.to_param_str(),
                        })
                    ),
                    self.post_ytmusic(
                        "/search",
                        json!({
                            "query": &query,
                            "params": MusicSearchFilter::CommunityPlaylists.to_param_str(),
                        })
                    )
                );

                let mut data = SearchResultsData {
                    query: query.clone(),
                    category,
                    ..Default::default()
                };
                let responses = match (feat_res, comm_res) {
                    (Err(e), Err(_)) => return Err(e),
                    (a, b) => [a, b],
                };
                let mut seen_ids = HashSet::new();
                for raw in responses.into_iter().flatten() {
                    let parsed = parse_search_json(&query, category, &raw);
                    if data.corrected_query.is_none() {
                        data.corrected_query = parsed.corrected_query;
                    }
                    for p in parsed.playlists {
                        if seen_ids.insert(p.id.clone()) {
                            data.playlists.push(p);
                        }
                    }
                }
                Ok(data)
            }
            _ => {
                let mut payload = json!({ "query": &query });
                let filter = match category {
                    SearchCategory::All => None,
                    SearchCategory::Songs => Some(MusicSearchFilter::Songs),
                    SearchCategory::Videos => Some(MusicSearchFilter::Videos),
                    SearchCategory::Albums => Some(MusicSearchFilter::Albums),
                    SearchCategory::Artists => Some(MusicSearchFilter::Artists),
                    SearchCategory::Playlists => Some(MusicSearchFilter::Playlists),
                };
                if let Some(f) = filter {
                    payload["params"] = json!(f.to_param_str());
                }
                let raw = self.post_ytmusic("/search", payload).await?;
                Ok(parse_search_json(&query, category, &raw))
            }
        }
    }

    pub async fn get_album(&self, album_id: &str) -> Result<AlbumDetail> {
        let it = self.ensure_innertube().await?;
        let album = it
            .music()
            .get_album(album_id)
            .await
            .map_err(|e| anyhow!("Failed to load album {album_id}: {e}"))?;
        let cover = album.thumbnail.map(|u| upgrade_thumb_url(&u));

        let mut artists: Vec<ArtistRef> = album
            .artists
            .into_iter()
            .map(|a| ArtistRef {
                id: a.browse_id,
                name: a.name,
            })
            .collect();
        if artists.is_empty() {
            if let Some(name) = album.artist {
                artists.push(ArtistRef { id: None, name });
            }
        }

        let canonical_id = if album.browse_id.is_empty() {
            album_id.to_string()
        } else {
            album.browse_id
        };

        let album_ref = AlbumRef {
            id: canonical_id.clone(),
            name: album.title.clone(),
        };

        let tracks = album
            .tracks
            .into_iter()
            .map(|t| {
                let mut mapped = map_it_track(t);
                if mapped.thumbnail_url.is_none() {
                    mapped.thumbnail_url = cover.clone();
                }
                if mapped.album.is_none() {
                    mapped.album = Some(album_ref.clone());
                }
                if mapped.artists.is_empty() {
                    mapped.artists = artists.clone();
                }
                mapped
            })
            .collect();

        Ok(AlbumDetail {
            id: canonical_id,
            playlist_id: album.audio_playlist_id,
            title: album.title,
            artists,
            description: album.description,
            album_type: album.album_type.unwrap_or_else(|| "Album".to_string()),
            year: album.year.and_then(|y| y.parse().ok()),
            thumbnail_url: cover,
            tracks,
        })
    }

    pub async fn get_artist(&self, artist_id: &str) -> Result<ArtistDetail> {
        let it = self.ensure_innertube().await?;
        let page = it
            .music()
            .get_artist(artist_id)
            .await
            .map_err(|e| anyhow!("Failed to load artist {artist_id}: {e}"))?;

        let artist_id_clean = page.id.clone();
        let artist_name = page.name.clone();

        let top_tracks = page
            .top_songs
            .into_iter()
            .map(|t| {
                let mut mapped = map_it_track(t);
                if mapped.artists.is_empty() {
                    mapped.artists.push(ArtistRef {
                        id: Some(artist_id_clean.clone()),
                        name: artist_name.clone(),
                    });
                }
                mapped
            })
            .collect();

        let mut albums: Vec<AlbumSummary> = page.albums.into_iter().map(map_it_album).collect();
        for s in page.singles {
            let mut mapped = map_it_album(s);
            mapped.album_type = "Single".to_string();
            albums.push(mapped);
        }

        let subscriber_text = page.subscribers.or(page.monthly_listeners);

        Ok(ArtistDetail {
            id: artist_id_clean,
            name: artist_name,
            description: page.description,
            subscriber_text,
            thumbnail_url: page.thumbnail.map(|u| upgrade_thumb_url(&u)),
            top_tracks,
            albums,
            playlists: page.featured_on.into_iter().map(map_it_playlist).collect(),
            similar_artists: page
                .similar_artists
                .into_iter()
                .map(map_it_artist)
                .collect(),
            tracks_playlist_id: page.songs_playlist_id,
            radio_id: page.radio_id,
        })
    }

    pub async fn get_playlist(&self, playlist_id: &str) -> Result<PlaylistDetail> {
        let it = self.ensure_innertube().await?;
        let clean_id = playlist_id.strip_prefix("VL").unwrap_or(playlist_id);

        let view = it
            .music()
            .get_playlist_details(clean_id)
            .await
            .map_err(|e| anyhow!("Failed to load playlist {playlist_id}: {e}"))?;

        let mut seen = HashSet::new();
        let mut tracks = Vec::new();
        for t in view.tracks {
            if seen.insert(t.video_id.clone()) {
                tracks.push(map_it_track(t));
            }
        }

        let target_count = view.track_count.map(|c| c as usize).unwrap_or(tracks.len());
        if tracks.len() < target_count && tracks.len() < 200 {
            if let Ok(mut page) = it.music().get_playlist_page(clean_id).await {
                for t in page.tracks {
                    if seen.insert(t.video_id.clone()) {
                        tracks.push(map_it_track(t));
                    }
                }
                let mut pages_fetched = 0;
                while let Some(token) = page.continuation_token {
                    if tracks.len() >= 200 || pages_fetched >= 3 {
                        break;
                    }
                    pages_fetched += 1;
                    match it
                        .music()
                        .get_playlist_continuation(&token, page.is_collaborative)
                        .await
                    {
                        Ok(next_page) => {
                            for t in next_page.tracks {
                                if seen.insert(t.video_id.clone()) {
                                    tracks.push(map_it_track(t));
                                }
                            }
                            page.continuation_token = next_page.continuation_token;
                        }
                        Err(_) => break,
                    }
                }
            }
        }

        Ok(PlaylistDetail {
            id: view.id,
            title: view.title,
            author: view.author.map(|a| a.name),
            description: view.description,
            thumbnail_url: view.thumbnail.map(|u| upgrade_thumb_url(&u)),
            track_count: view.track_count.map(u64::from),
            tracks,
            is_local: false,
        })
    }

    pub async fn get_genre(&self, genre_id: &str) -> Result<GenreDetail> {
        let (browse_id, params) = match genre_id.split_once("::") {
            Some((b, p)) => (b, p),
            None => ("FEmusic_moods_and_genres_category", genre_id),
        };
        let raw = self
            .post_ytmusic(
                "/browse",
                json!({
                    "browseId": browse_id,
                    "params": params,
                }),
            )
            .await?;
        Ok(parse_genre_detail_json(genre_id, &raw))
    }

    pub async fn get_radio_tracks(&self, video_id: &str) -> Result<Vec<Track>> {
        let it = self.ensure_innertube().await?;
        let page = it
            .music()
            .get_radio_page(video_id, None)
            .await
            .map_err(|e| anyhow!("Failed to load radio for {video_id}: {e}"))?;
        Ok(page.tracks.into_iter().map(map_it_track).collect())
    }

    /// Asks YouTube Music what to play after a queue has finished, based on all of it
    /// instead of its last track: the playlist's (or album's) own radio, or else the
    /// radios of several tracks picked from `seeds`. Tracks in `exclude` are left out.
    pub async fn get_recommendations(
        &self,
        playlist_id: Option<&str>,
        seeds: &[String],
        exclude: &HashSet<String>,
    ) -> Result<Vec<Track>> {
        if let Some(radio_id) = playlist_id.and_then(playlist_radio_id) {
            match self.get_playlist_radio(&radio_id).await {
                Ok(tracks) => {
                    let tracks = interleave_tracks(vec![tracks], exclude);
                    if !tracks.is_empty() {
                        return Ok(tracks);
                    }
                }
                Err(e) => tracing::warn!("Playlist radio failed, using track radios: {e}"),
            }
        }
        let picked: Vec<&String> = seeds.choose_multiple(&mut rand::rng(), RADIO_SEEDS).collect();
        let radios = picked.iter().map(|id| self.get_radio_tracks(id));
        let mut lists = Vec::new();
        let mut last_err = None;
        for result in futures::future::join_all(radios).await {
            match result {
                Ok(tracks) => lists.push(tracks),
                Err(e) => last_err = Some(e),
            }
        }
        match last_err {
            Some(e) if lists.is_empty() => Err(e),
            _ => {
                let mut tracks = interleave_tracks(lists, exclude);
                tracks.truncate(50);
                Ok(tracks)
            }
        }
    }

    async fn get_playlist_radio(&self, radio_id: &str) -> Result<Vec<Track>> {
        let raw = self.fetch_radio(radio_id).await?;
        if is_generic_radio(&raw) {
            return Err(anyhow!("YouTube Music has no radio for {radio_id}"));
        }
        parse_radio(&raw, radio_id)
    }

    pub async fn get_artist_radio(&self, radio_id: &str) -> Result<Vec<Track>> {
        parse_radio(&self.fetch_radio(radio_id).await?, radio_id)
    }

    async fn fetch_radio(&self, radio_id: &str) -> Result<Value> {
        self.post_ytmusic(
            "/next",
            json!({
                "enablePersistentPlaylistPanel": true,
                "isAudioOnly": true,
                "playlistId": radio_id,
                "tunerSettingValue": "AUTOMIX_SETTING_NORMAL",
            }),
        )
        .await
    }

    /// Likes a track in the account, or takes the like back.
    pub async fn rate_track(&self, video_id: &str, liked: bool) -> Result<()> {
        let endpoint = if liked { "/like/like" } else { "/like/removelike" };
        self.post_ytmusic(endpoint, json!({ "target": { "videoId": video_id } }))
            .await
            .map(|_| ())
    }

    /// ID and title of the playlists the account can add this track to.
    pub async fn own_playlists(&self, video_id: &str) -> Result<Vec<(String, String)>> {
        let payload = json!({ "videoIds": [video_id], "excludeWatchLater": true });
        let raw = self.post_ytmusic("/playlist/get_add_to_playlist", payload).await?;
        let mut playlists = Vec::new();
        collect_playlist_options(&raw, &mut playlists);
        Ok(playlists)
    }

    pub async fn add_to_playlist(&self, playlist_id: &str, video_id: &str) -> Result<()> {
        let id = playlist_id.strip_prefix("VL").unwrap_or(playlist_id);
        let payload = json!({
            "playlistId": id,
            "actions": [{ "action": "ACTION_ADD_VIDEO", "addedVideoId": video_id }]
        });
        let raw = self.post_ytmusic("/browse/edit_playlist", payload).await?;
        match raw.get("status").and_then(Value::as_str) {
            Some("STATUS_SUCCEEDED") => Ok(()),
            // Also the answer if the track is in the playlist already.
            _ => Err(anyhow!("YouTube Music refused; the song may already be in it")),
        }
    }

    pub async fn get_ytm_lyrics(&self, track: &Track) -> Option<LyricsData> {
        let it = self.ensure_innertube().await.ok()?;
        let ytm = it.music().get_lyrics(&track.id).await.ok()?;
        let text = ytm.lyrics_text.trim();
        if text.is_empty() {
            return None;
        }
        let lines = text
            .lines()
            .map(|l| LyricLine {
                start_ms: 0,
                end_ms: None,
                text: l.trim_end().to_string(),
                words: Vec::new(),
            })
            .collect();
        Some(LyricsData {
            track_id: track.id.clone(),
            title: track.title.clone(),
            artist: track.artist_line(),
            source: LyricsSource::YouTubeMusic,
            instrumental: false,
            lines,
            plain_text: text.to_string(),
        })
    }

    pub async fn verify_authenticated(&self) -> Result<YtmAccountLibrary> {
        let (has_cookie, has_oauth) = {
            let guard = self.clients.read().await;
            (!guard.cookie.trim().is_empty(), guard.oauth_tokens.is_some())
        };
        if !has_cookie && !has_oauth {
            return Err(anyhow!("YouTube Music sign-in is required."));
        }
        let it = self.ensure_innertube().await?;
        if !it.session.is_authenticated() {
            return Err(anyhow!(
                "Session did not recognize credentials (sign in again with YouTube Music)."
            ));
        }

        let m = it.music();
        let (liked, albums, artists, playlists, history) = tokio::join!(
            m.get_library_page(MusicLibraryKind::Songs, None),
            m.get_library_page(MusicLibraryKind::Albums, None),
            m.get_library_page(MusicLibraryKind::Artists, None),
            m.get_library_page(MusicLibraryKind::Playlists, None),
            m.get_history()
        );

        let any_ok = liked.is_ok()
            || albums.is_ok()
            || artists.is_ok()
            || playlists.is_ok()
            || history.is_ok();
        if !any_ok {
            let reason = history
                .err()
                .or_else(|| liked.err())
                .map(|e| e.to_string())
                .unwrap_or_else(|| "authentication rejected by YouTube Music".to_string());
            if has_oauth && !has_cookie {
                return Err(anyhow!(
                    "Google Device Code authorized, but YouTube Music web library rejected TV OAuth tokens ({reason}). Use 'Sign in with YouTube Music' or import cookies.txt."
                ));
            }
            return Err(anyhow!("YouTube Music login verification failed: {reason}"));
        }

        let liked_tracks = liked
            .map(|p| p.songs.into_iter().map(map_it_track).collect())
            .unwrap_or_default();
        let saved_albums = albums
            .map(|p| p.albums.into_iter().map(map_it_album).collect())
            .unwrap_or_default();
        let saved_artists = artists
            .map(|p| p.artists.into_iter().map(map_it_artist).collect())
            .unwrap_or_default();
        let saved_playlists = playlists
            .map(|p| p.playlists.into_iter().map(map_it_playlist).collect())
            .unwrap_or_default();
        let history_tracks = history
            .map(|h| {
                h.entries
                    .into_iter()
                    .map(|e| map_it_track(e.track))
                    .collect()
            })
            .unwrap_or_default();

        Ok(YtmAccountLibrary {
            liked_tracks,
            saved_albums,
            saved_artists,
            saved_playlists,
            history: history_tracks,
        })
    }

    pub async fn get_user_library(&self) -> Result<YtmAccountLibrary> {
        let is_signed_in = {
            let guard = self.clients.read().await;
            !guard.cookie.trim().is_empty() || guard.oauth_tokens.is_some()
        };
        if !is_signed_in {
            return Ok(YtmAccountLibrary::default());
        }
        self.verify_authenticated().await
    }

    pub async fn resolve_stream(&self, video_id: &str, quality: AudioQuality) -> Result<StreamInfo> {
        let it = self.ensure_player_innertube().await?;
        let mut last_err: Option<anyhow::Error> = None;

        for (client_name, user_agent) in [
            ("VISIONOS", clients::VISIONOS_USER_AGENT),
            ("ANDROID_VR", clients::ANDROID_VR_USER_AGENT),
        ] {
            match resolve_stream_for_client(&it, video_id, quality, client_name, user_agent).await {
                Ok(info) => return Ok(info),
                Err(e) => {
                    tracing::warn!("Stream resolution via {client_name} failed for {video_id}: {e}");
                    last_err = Some(e);
                }
            }
        }

        // The player session may have gone stale; build a new one next time.
        self.clients.write().await.player_it = None;
        Err(last_err.unwrap_or_else(|| anyhow!("No playable stream found for {video_id}")))
    }
}

async fn resolve_stream_for_client(
    it: &Innertube,
    video_id: &str,
    quality: AudioQuality,
    client_name: &str,
    user_agent: &str,
) -> Result<StreamInfo> {
    let mut payload = json!({
        "videoId": video_id,
        "contentCheckOk": true,
        "racyCheckOk": true,
        "playbackContext": {
            "contentPlaybackContext": {
                "vis": 0,
                "splay": false,
                "lactMilliseconds": "-1",
                "html5Preference": "HTML5_PREF_WANTS",
                "signatureTimestamp": it.player.decipherer.signature_timestamp,
            }
        }
    });
    if let Some(ref pot) = it.session.po_token {
        payload["serviceIntegrityDimensions"] = json!({ "poToken": pot });
    }

    let resp = it
        .session
        .post_innertube_client(client_name, "/player", payload)
        .await
        .with_context(|| format!("Failed to fetch YouTube player info ({client_name})"))?;

    if !resp.status().is_success() {
        return Err(anyhow!(
            "YouTube /player ({client_name}) returned HTTP {}",
            resp.status()
        ));
    }

    let raw: Value = resp
        .json()
        .await
        .context("Failed to decode /player JSON")?;

    let loudness_db = raw
        .pointer("/playerConfig/audioConfig/loudnessDb")
        .and_then(Value::as_f64)
        .map(|f| f as f32);

    let player_response: PlayerResponse =
        serde_json::from_value(raw).context("Failed to parse PlayerResponse")?;

    if player_response.playability_status.status != "OK" {
        let reason = player_response
            .playability_status
            .reason
            .clone()
            .unwrap_or_else(|| player_response.playability_status.status.clone());
        return Err(anyhow!("Track unplayable ({client_name}): {reason}"));
    }

    let sd = player_response
        .streaming_data
        .as_ref()
        .ok_or_else(|| anyhow!("No streaming data returned for {video_id}"))?;

    let selected = select_compatible_audio_format(&sd.adaptive_formats, quality)
        .ok_or_else(|| anyhow!("No Symphonia-compatible audio stream found for {video_id}"))?;

    let url = resolve_stream_url(selected, &it.player.decipherer)
        .context("Failed to decipher stream URL")?;

    let content_length: u64 = selected
        .content_length
        .as_deref()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let duration_ms: Option<u64> = selected
        .approx_duration_ms
        .as_deref()
        .and_then(|s| s.parse::<u64>().ok())
        .or_else(|| {
            player_response
                .video_details
                .as_ref()
                .and_then(|v| v.length_seconds.parse::<u64>().ok())
                .map(|s| s * 1000)
        })
        .filter(|&ms| ms > 0);

    let is_opus = selected.mime_type.contains("opus") || selected.mime_type.contains("webm");
    let bitrate_kbps = ((selected.average_bitrate.unwrap_or(selected.bitrate)) / 1000) as u32;
    let codec_label = if is_opus {
        format!("OPUS {bitrate_kbps}")
    } else {
        format!("AAC {bitrate_kbps}")
    };
    let container_ext = if is_opus { "webm" } else { "m4a" }.to_string();

    Ok(StreamInfo {
        track_id: video_id.to_string(),
        itag: selected.itag,
        url,
        user_agent: user_agent.to_string(),
        codec_label,
        container_ext,
        bitrate_kbps,
        content_length,
        duration_ms,
        loudness_db,
    })
}

pub(crate) fn select_compatible_audio_format(
    formats: &[StreamingFormat],
    quality: AudioQuality,
) -> Option<&StreamingFormat> {
    // Exclude HE-AAC (mp4a.40.5, itag 139/599) since Symphonia's AAC decoder only supports AAC-LC (mp4a.40.2).
    let compatible: Vec<&StreamingFormat> = formats
        .iter()
        .filter(|f| {
            f.is_audio_only()
                && (f.url.is_some() || f.signature_cipher.is_some() || f.cipher.is_some())
                && !f.mime_type.contains("mp4a.40.5")
                && f.itag != 139
                && f.itag != 599
        })
        .collect();

    if compatible.is_empty() {
        return None;
    }

    let preference_order: &[u32] = match quality {
        AudioQuality::BestOpus => &[251, 140, 250, 249],
        AudioQuality::BalancedAac => &[140, 251, 250, 249],
        AudioQuality::DataSaver => &[249, 250, 600, 140, 251],
    };

    for &itag in preference_order {
        if let Some(found) = compatible.iter().copied().find(|f| f.itag == itag) {
            return Some(found);
        }
    }

    match quality {
        AudioQuality::DataSaver => compatible.into_iter().min_by_key(|f| f.bitrate),
        _ => compatible.into_iter().max_by_key(|f| f.bitrate),
    }
}

async fn build_innertube(
    cookie: &str,
    oauth: Option<&OAuth2Tokens>,
    country: Option<&str>,
) -> Result<Innertube> {
    let trimmed = cookie.trim();
    let opts = SessionOptions {
        cookie: (!trimmed.is_empty()).then(|| trimmed.to_string()),
        location: country.map(ToString::to_string),
        ..Default::default()
    };
    let it = Innertube::with_options(opts)
        .await
        .map_err(|e| anyhow!("InnerTube init failed: {e}"))?;
    if trimmed.is_empty() {
        if let Some(tokens) = oauth {
            it.session
                .sign_in_with_tokens(tokens.clone())
                .await
                .map_err(|e| anyhow!("OAuth session sign-in failed: {e}"))?;
        }
    }
    Ok(it)
}

fn normalize_country_code(code: &str) -> String {
    let upper = code.trim().to_uppercase();
    if upper == "UK" {
        "GB".to_string()
    } else if upper.len() == 2 && upper.chars().all(|c| c.is_ascii_alphabetic()) {
        upper
    } else {
        "US".to_string()
    }
}

fn section_list_contents(raw: &Value) -> &[Value] {
    raw.pointer("/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents")
        .or_else(|| raw.pointer("/contents/tabbedSearchResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents"))
        .or_else(|| raw.pointer("/continuationContents/sectionListContinuation/contents"))
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn runs_text(val: &Value) -> String {
    if let Some(s) = val.get("simpleText").and_then(Value::as_str) {
        return s.to_string();
    }
    val.get("runs")
        .and_then(Value::as_array)
        .map(|runs| {
            runs.iter()
                .filter_map(|r| r.get("text").and_then(Value::as_str))
                .collect::<String>()
        })
        .unwrap_or_default()
}

fn best_thumb_in(val: &Value) -> Option<String> {
    val.get("thumbnails")
        .and_then(Value::as_array)
        .and_then(|arr| {
            arr.iter()
                .max_by_key(|t| {
                    let w = t.get("width").and_then(Value::as_u64).unwrap_or(0);
                    let h = t.get("height").and_then(Value::as_u64).unwrap_or(0);
                    w.max(1) * h.max(1)
                })
                .and_then(|t| t.get("url").and_then(Value::as_str))
        })
        .map(upgrade_thumb_url)
}

fn renderer_thumbnail(target: &Value) -> Option<String> {
    target
        .pointer("/thumbnailRenderer/musicThumbnailRenderer/thumbnail")
        .or_else(|| target.pointer("/thumbnail/musicThumbnailRenderer/thumbnail"))
        .or_else(|| target.get("thumbnail"))
        .and_then(best_thumb_in)
}

fn browse_page_type(endpoint: &Value) -> Option<&str> {
    endpoint
        .pointer("/browseEndpoint/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType")
        .and_then(Value::as_str)
}

fn parse_duration_secs(text: &str) -> Option<u32> {
    let parts: Vec<&str> = text.trim().split(':').collect();
    match parts.len() {
        2 => {
            let m: u32 = parts[0].parse().ok()?;
            let s: u32 = parts[1].parse().ok()?;
            Some(m * 60 + s)
        }
        3 => {
            let h: u32 = parts[0].parse().ok()?;
            let m: u32 = parts[1].parse().ok()?;
            let s: u32 = parts[2].parse().ok()?;
            Some(h * 3600 + m * 60 + s)
        }
        _ => None,
    }
}

fn parse_track_count_str(text: &str) -> Option<u64> {
    let lower = text.to_ascii_lowercase();
    if !lower.contains("song") && !lower.contains("track") {
        return None;
    }
    let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

fn parse_year_str(text: &str) -> Option<u16> {
    let t = text.trim();
    if t.len() == 4 && t.chars().all(|c| c.is_ascii_digit()) {
        let y: u16 = t.parse().ok()?;
        if (1900..=2100).contains(&y) {
            return Some(y);
        }
    }
    None
}

enum ParsedMusicItem {
    Track(Track),
    Album(AlbumSummary),
    Artist(ArtistSummary),
    Playlist(PlaylistSummary),
}

fn parse_runs_metadata(runs: &[Value]) -> (Vec<ArtistRef>, Option<AlbumRef>, Option<u32>, Option<u16>, Option<u64>) {
    let mut artists = Vec::new();
    let mut album = None;
    let mut duration_secs = None;
    let mut year = None;
    let mut track_count = None;

    for run in runs {
        let text = run.get("text").and_then(Value::as_str).unwrap_or("").trim();
        if text.is_empty() || matches!(text, "•" | "&" | ",") {
            continue;
        }
        if let Some(browse) = run.pointer("/navigationEndpoint/browseEndpoint") {
            let bid = browse.get("browseId").and_then(Value::as_str).unwrap_or("");
            let pt = browse
                .pointer("/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType")
                .and_then(Value::as_str)
                .unwrap_or("");
            if matches!(
                pt,
                "MUSIC_PAGE_TYPE_ARTIST" | "MUSIC_PAGE_TYPE_USER_CHANNEL" | "MUSIC_PAGE_TYPE_UNKNOWN"
            ) || bid.starts_with("UC")
            {
                artists.push(ArtistRef {
                    id: (!bid.is_empty()).then(|| bid.to_string()),
                    name: text.to_string(),
                });
            } else if matches!(pt, "MUSIC_PAGE_TYPE_ALBUM" | "MUSIC_PAGE_TYPE_AUDIOBOOK")
                || bid.starts_with("MPREb_")
            {
                if !bid.is_empty() {
                    album = Some(AlbumRef {
                        id: bid.to_string(),
                        name: text.to_string(),
                    });
                }
            }
        } else {
            if duration_secs.is_none() {
                duration_secs = parse_duration_secs(text);
            }
            if year.is_none() {
                year = parse_year_str(text);
            }
            if track_count.is_none() {
                track_count = parse_track_count_str(text);
            }
        }
    }

    (artists, album, duration_secs, year, track_count)
}

fn parse_responsive_item(val: &Value, shelf_hint: Option<&str>) -> Option<ParsedMusicItem> {
    let target = val.get("musicResponsiveListItemRenderer")?;
    let flex_cols = target.get("flexColumns").and_then(Value::as_array)?;
    let title = flex_cols
        .first()
        .and_then(|c| c.pointer("/musicResponsiveListItemFlexColumnRenderer/text"))
        .map(runs_text)
        .unwrap_or_default();
    if title.is_empty() {
        return None;
    }

    let thumb = renderer_thumbnail(target);
    let mut all_runs = Vec::new();
    for col in flex_cols.iter().skip(1) {
        if let Some(runs) = col
            .pointer("/musicResponsiveListItemFlexColumnRenderer/text/runs")
            .and_then(Value::as_array)
        {
            all_runs.extend(runs.iter().cloned());
        }
    }

    let first_kind = all_runs
        .first()
        .and_then(|r| r.get("text").and_then(Value::as_str))
        .map(str::trim)
        .unwrap_or("");
    if matches!(first_kind, "Episode" | "Podcast" | "Audiobook") {
        return None;
    }

    let nav_endpoint = target
        .get("navigationEndpoint")
        .or_else(|| target.pointer("/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text/runs/0/navigationEndpoint"));
    let page_type = nav_endpoint.and_then(browse_page_type);
    let browse_id = target
        .pointer("/navigationEndpoint/browseEndpoint/browseId")
        .and_then(Value::as_str);

    let (mut artists, album, mut duration_secs, year, track_count) =
        parse_runs_metadata(&all_runs);

    if duration_secs.is_none() {
        if let Some(fixed) = target
            .pointer("/fixedColumns/0/musicResponsiveListItemFixedColumnRenderer/text")
            .map(runs_text)
        {
            duration_secs = parse_duration_secs(&fixed);
        }
    }

    let is_artist = page_type == Some("MUSIC_PAGE_TYPE_ARTIST")
        || first_kind == "Artist"
        || shelf_hint.is_some_and(|h| h.to_ascii_lowercase().contains("artist"))
            && browse_id.is_some_and(|id| id.starts_with("UC"));

    if is_artist {
        let id = browse_id?.to_string();
        let subtitle = flex_cols
            .get(1)
            .and_then(|c| c.pointer("/musicResponsiveListItemFlexColumnRenderer/text"))
            .map(runs_text)
            .map(|s| s.trim_start_matches("Artist • ").trim().to_string())
            .filter(|s| !s.is_empty() && s != "Artist");
        return Some(ParsedMusicItem::Artist(ArtistSummary {
            id,
            name: title,
            subtitle,
            thumbnail_url: thumb,
        }));
    }

    if matches!(page_type, Some("MUSIC_PAGE_TYPE_USER_CHANNEL" | "MUSIC_PAGE_TYPE_PODCAST_SHOW_DETAIL_PAGE"))
        || first_kind == "Profile"
    {
        return None;
    }

    if page_type == Some("MUSIC_PAGE_TYPE_ALBUM") || first_kind == "Album" {
        let id = browse_id?.to_string();
        fallback_artist_from_runs(&all_runs, &mut artists);
        let album_type = if matches!(first_kind, "EP" | "Single" | "Album") {
            first_kind.to_string()
        } else {
            "Album".to_string()
        };
        return Some(ParsedMusicItem::Album(AlbumSummary {
            id,
            title,
            artists,
            year,
            album_type,
            thumbnail_url: thumb,
        }));
    }

    if page_type == Some("MUSIC_PAGE_TYPE_PLAYLIST") || first_kind == "Playlist" {
        let id = browse_id?.to_string();
        let author = all_runs.iter().find_map(|r| {
            let t = r.get("text").and_then(Value::as_str)?.trim();
            if t.is_empty()
                || matches!(t, "•" | "&" | "," | "Playlist")
                || parse_track_count_str(t).is_some()
            {
                None
            } else {
                Some(t.to_string())
            }
        });
        return Some(ParsedMusicItem::Playlist(PlaylistSummary {
            id,
            title,
            author,
            track_count,
            thumbnail_url: thumb,
        }));
    }

    let video_id = target
        .pointer("/playlistItemData/videoId")
        .or_else(|| target.pointer("/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text/runs/0/navigationEndpoint/watchEndpoint/videoId"))
        .or_else(|| target.pointer("/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId"))
        .and_then(Value::as_str)?;

    fallback_artist_from_runs(&all_runs, &mut artists);

    let is_explicit = target
        .pointer("/badges/0/musicInlineBadgeRenderer/icon/iconType")
        .and_then(Value::as_str)
        == Some("MUSIC_EXPLICIT_BADGE");

    let video_type = target
        .pointer("/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text/runs/0/navigationEndpoint/watchEndpoint/watchEndpointMusicSupportedConfigs/watchEndpointMusicConfig/musicVideoType")
        .and_then(Value::as_str);
    let is_video = first_kind == "Video"
        || shelf_hint.is_some_and(|h| h.eq_ignore_ascii_case("Videos"))
        || matches!(video_type, Some("MUSIC_VIDEO_TYPE_OMV" | "MUSIC_VIDEO_TYPE_UGC"));

    Some(ParsedMusicItem::Track(Track {
        id: video_id.to_string(),
        title,
        artists,
        album,
        duration_secs,
        thumbnail_url: thumb,
        is_explicit,
        is_video,
    }))
}

fn fallback_artist_from_runs(runs: &[Value], artists: &mut Vec<ArtistRef>) {
    if !artists.is_empty() {
        return;
    }
    for run in runs {
        let text = run.get("text").and_then(Value::as_str).unwrap_or("").trim();
        if text.is_empty()
            || matches!(text, "•" | "&" | "," | "Song" | "Video" | "Album" | "EP" | "Single")
            || parse_duration_secs(text).is_some()
            || parse_year_str(text).is_some()
            || text.ends_with("plays")
            || text.ends_with("views")
        {
            continue;
        }
        artists.push(ArtistRef {
            id: run
                .pointer("/navigationEndpoint/browseEndpoint/browseId")
                .and_then(Value::as_str)
                .map(ToString::to_string),
            name: text.to_string(),
        });
        break;
    }
}

fn parse_two_row_card(val: &Value) -> Option<ParsedMusicItem> {
    let target = val.get("musicTwoRowItemRenderer")?;
    let title = target.get("title").map(runs_text).unwrap_or_default();
    if title.is_empty() {
        return None;
    }
    let thumb = renderer_thumbnail(target);
    let subtitle_runs = target
        .pointer("/subtitle/runs")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let (mut artists, album, duration_secs, year, track_count) =
        parse_runs_metadata(subtitle_runs);

    let nav = target
        .pointer("/title/runs/0/navigationEndpoint")
        .or_else(|| target.get("navigationEndpoint"));
    let page_type = nav.and_then(browse_page_type);

    if let Some(video_id) = target
        .pointer("/navigationEndpoint/watchEndpoint/videoId")
        .and_then(Value::as_str)
    {
        fallback_artist_from_runs(subtitle_runs, &mut artists);
        return Some(ParsedMusicItem::Track(Track {
            id: video_id.to_string(),
            title,
            artists,
            album,
            duration_secs,
            thumbnail_url: thumb,
            is_explicit: false,
            is_video: false,
        }));
    }

    let browse_id = target
        .pointer("/title/runs/0/navigationEndpoint/browseEndpoint/browseId")
        .or_else(|| target.pointer("/navigationEndpoint/browseEndpoint/browseId"))
        .or_else(|| target.pointer("/navigationEndpoint/watchPlaylistEndpoint/playlistId"))
        .and_then(Value::as_str)?;

    match page_type {
        Some("MUSIC_PAGE_TYPE_ALBUM" | "MUSIC_PAGE_TYPE_AUDIOBOOK") => {
            fallback_artist_from_runs(subtitle_runs, &mut artists);
            let album_type = subtitle_runs
                .first()
                .and_then(|r| r.get("text").and_then(Value::as_str))
                .filter(|s| matches!(*s, "Album" | "EP" | "Single"))
                .unwrap_or("Album")
                .to_string();
            Some(ParsedMusicItem::Album(AlbumSummary {
                id: browse_id.to_string(),
                title,
                artists,
                year,
                album_type,
                thumbnail_url: thumb,
            }))
        }
        Some("MUSIC_PAGE_TYPE_ARTIST") => Some(ParsedMusicItem::Artist(ArtistSummary {
            id: browse_id.to_string(),
            name: title,
            subtitle: target.get("subtitle").map(runs_text).filter(|s| !s.is_empty()),
            thumbnail_url: thumb,
        })),
        Some("MUSIC_PAGE_TYPE_PLAYLIST") | None => {
            let author = subtitle_runs
                .iter()
                .filter_map(|r| r.get("text").and_then(Value::as_str).map(str::trim))
                .find(|s| !s.is_empty() && !matches!(*s, "•" | "&" | ",") && parse_track_count_str(s).is_none())
                .map(ToString::to_string);
            Some(ParsedMusicItem::Playlist(PlaylistSummary {
                id: browse_id.to_string(),
                title,
                author,
                track_count,
                thumbnail_url: thumb,
            }))
        }
        Some(_) => None,
    }
}

pub(crate) fn parse_explore_json(raw: &Value) -> (Vec<Track>, Vec<AlbumSummary>) {
    let mut trending_tracks = Vec::new();
    let mut new_albums = Vec::new();

    for sec in section_list_contents(raw) {
        let Some(carousel) = sec.get("musicCarouselShelfRenderer") else {
            continue;
        };
        let header_title = carousel
            .pointer("/header/musicCarouselShelfBasicHeaderRenderer/title")
            .map(runs_text)
            .unwrap_or_default()
            .to_ascii_lowercase();

        for item in carousel
            .get("contents")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if header_title.contains("album") || header_title.contains("single") || header_title.contains("release") {
                if let Some(ParsedMusicItem::Album(a)) = parse_two_row_card(item) {
                    new_albums.push(a);
                }
            } else if header_title.contains("trending") {
                if let Some(ParsedMusicItem::Track(t)) = parse_responsive_item(item, Some("Trending")) {
                    trending_tracks.push(t);
                }
            }
        }
    }

    new_albums.truncate(24);
    (trending_tracks, new_albums)
}

pub(crate) fn parse_charts_json(raw: &Value) -> (Vec<Track>, Vec<ArtistSummary>, Vec<PlaylistSummary>) {
    let mut tracks = Vec::new();
    let mut artists = Vec::new();
    let mut playlists = Vec::new();

    for sec in section_list_contents(raw) {
        let shelf = sec
            .get("musicCarouselShelfRenderer")
            .or_else(|| sec.get("musicShelfRenderer"));
        let Some(shelf) = shelf else {
            continue;
        };
        let title = shelf
            .pointer("/header/musicCarouselShelfBasicHeaderRenderer/title")
            .or_else(|| shelf.pointer("/header/musicShelfHeaderRenderer/title"))
            .or_else(|| shelf.get("title"))
            .map(runs_text)
            .unwrap_or_default();
        let lower = title.to_ascii_lowercase();
        if lower.contains("podcast") {
            continue;
        }

        for item in shelf
            .get("contents")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(parsed) = parse_responsive_item(item, Some(&title))
                .or_else(|| parse_two_row_card(item))
            {
                match parsed {
                    ParsedMusicItem::Track(t) => tracks.push(t),
                    ParsedMusicItem::Artist(a) => artists.push(a),
                    ParsedMusicItem::Playlist(p) if lower.contains("chart") || lower.contains("video") => {
                        playlists.push(p);
                    }
                    _ => {}
                }
            }
        }
    }

    (tracks, artists, playlists)
}

pub(crate) fn parse_moods_genres_json(raw: &Value) -> Vec<MoodGenre> {
    let mut items = Vec::new();
    for sec in section_list_contents(raw) {
        let Some(grid) = sec.get("gridRenderer") else {
            continue;
        };
        let header = grid
            .pointer("/header/gridHeaderRenderer/title")
            .map(runs_text)
            .unwrap_or_default()
            .to_ascii_lowercase();
        let is_mood = header.contains("mood");

        for entry in grid
            .get("items")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(btn) = entry.get("musicNavigationButtonRenderer") else {
                continue;
            };
            let Some(name) = btn.get("buttonText").map(runs_text).filter(|s| !s.is_empty()) else {
                continue;
            };
            let browse_id = btn
                .pointer("/clickCommand/browseEndpoint/browseId")
                .and_then(Value::as_str)
                .unwrap_or("FEmusic_moods_and_genres_category");
            let params = btn
                .pointer("/clickCommand/browseEndpoint/params")
                .and_then(Value::as_str)
                .unwrap_or("");
            if params.is_empty() {
                continue;
            }
            let color = btn
                .pointer("/solid/leftStripeColor")
                .and_then(Value::as_i64)
                .or_else(|| {
                    btn.pointer("/solid/leftStripeColor")
                        .and_then(Value::as_u64)
                        .map(|u| u as i64)
                })
                .unwrap_or(0xFF446688_u32 as i64);

            items.push(MoodGenre {
                id: format!("{browse_id}::{params}"),
                name,
                is_mood,
                color_rgb: [
                    ((color >> 16) & 0xFF) as u8,
                    ((color >> 8) & 0xFF) as u8,
                    (color & 0xFF) as u8,
                ],
            });
        }
    }
    items
}

pub(crate) fn parse_genre_detail_json(genre_id: &str, raw: &Value) -> GenreDetail {
    let name = raw
        .pointer("/header/musicHeaderRenderer/title")
        .map(runs_text)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Genre".to_string());

    let mut sections = Vec::new();
    for sec in section_list_contents(raw) {
        if let Some(carousel) = sec.get("musicCarouselShelfRenderer") {
            let sec_name = carousel
                .pointer("/header/musicCarouselShelfBasicHeaderRenderer/title")
                .map(runs_text)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Playlists".to_string());
            let mut playlists = Vec::new();
            for item in carousel
                .get("contents")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if let Some(ParsedMusicItem::Playlist(p)) = parse_two_row_card(item) {
                    playlists.push(p);
                }
            }
            if !playlists.is_empty() {
                sections.push((sec_name, playlists));
            }
        } else if let Some(grid) = sec.get("gridRenderer") {
            let sec_name = grid
                .pointer("/header/gridHeaderRenderer/title")
                .map(runs_text)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Featured".to_string());
            let mut playlists = Vec::new();
            for item in grid
                .get("items")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if let Some(ParsedMusicItem::Playlist(p)) = parse_two_row_card(item) {
                    playlists.push(p);
                }
            }
            if !playlists.is_empty() {
                sections.push((sec_name, playlists));
            }
        }
    }

    GenreDetail {
        id: genre_id.to_string(),
        name,
        sections,
    }
}

pub(crate) fn parse_search_json(
    query: &str,
    category: SearchCategory,
    raw: &Value,
) -> SearchResultsData {
    let mut data = SearchResultsData {
        query: query.to_string(),
        category,
        ..Default::default()
    };

    for sec in section_list_contents(raw) {
        if let Some(card) = sec.get("musicCardShelfRenderer") {
            if let Some(item) = parse_top_result_card(card) {
                push_search_item(&mut data, item, category);
            }
        } else if let Some(item_sec) = sec.get("itemSectionRenderer") {
            for content in item_sec
                .get("contents")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if data.corrected_query.is_none() {
                    data.corrected_query = content
                        .pointer("/showingResultsForRenderer/correctedQuery")
                        .or_else(|| content.pointer("/didYouMeanRenderer/correctedQuery"))
                        .map(runs_text)
                        .filter(|s| !s.is_empty());
                }
                if let Some(item) = parse_responsive_item(content, None) {
                    push_search_item(&mut data, item, category);
                }
            }
        } else if let Some(shelf) = sec.get("musicShelfRenderer") {
            let shelf_title = shelf.get("title").map(runs_text);
            for content in shelf
                .get("contents")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if let Some(item) = parse_responsive_item(content, shelf_title.as_deref()) {
                    push_search_item(&mut data, item, category);
                }
            }
        }
    }

    data
}

fn parse_top_result_card(card: &Value) -> Option<ParsedMusicItem> {
    let title = card.get("title").map(runs_text).unwrap_or_default();
    if title.is_empty() {
        return None;
    }
    let thumb = renderer_thumbnail(card);
    let subtitle_runs = card
        .pointer("/subtitle/runs")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let (mut artists, album, duration_secs, year, track_count) =
        parse_runs_metadata(subtitle_runs);

    let nav = card
        .get("onTap")
        .or_else(|| card.pointer("/title/runs/0/navigationEndpoint"))?;

    if let Some(video_id) = nav.pointer("/watchEndpoint/videoId").and_then(Value::as_str) {
        fallback_artist_from_runs(subtitle_runs, &mut artists);
        return Some(ParsedMusicItem::Track(Track {
            id: video_id.to_string(),
            title,
            artists,
            album,
            duration_secs,
            thumbnail_url: thumb,
            is_explicit: false,
            is_video: false,
        }));
    }

    let page_type = browse_page_type(nav);
    let browse_id = nav.pointer("/browseEndpoint/browseId").and_then(Value::as_str)?;
    match page_type {
        Some("MUSIC_PAGE_TYPE_ARTIST") => Some(ParsedMusicItem::Artist(ArtistSummary {
            id: browse_id.to_string(),
            name: title,
            subtitle: card.get("subtitle").map(runs_text).filter(|s| !s.is_empty()),
            thumbnail_url: thumb,
        })),
        Some("MUSIC_PAGE_TYPE_ALBUM" | "MUSIC_PAGE_TYPE_AUDIOBOOK") => {
            fallback_artist_from_runs(subtitle_runs, &mut artists);
            Some(ParsedMusicItem::Album(AlbumSummary {
                id: browse_id.to_string(),
                title,
                artists,
                year,
                album_type: "Album".to_string(),
                thumbnail_url: thumb,
            }))
        }
        Some("MUSIC_PAGE_TYPE_PLAYLIST") => Some(ParsedMusicItem::Playlist(PlaylistSummary {
            id: browse_id.to_string(),
            title,
            author: None,
            track_count,
            thumbnail_url: thumb,
        })),
        _ => None,
    }
}

fn push_search_item(data: &mut SearchResultsData, item: ParsedMusicItem, category: SearchCategory) {
    match (category, item) {
        (SearchCategory::Videos, ParsedMusicItem::Track(mut t)) => {
            t.is_video = true;
            data.tracks.push(t);
        }
        (_, ParsedMusicItem::Track(t)) => data.tracks.push(t),
        (_, ParsedMusicItem::Album(a)) => data.albums.push(a),
        (_, ParsedMusicItem::Artist(a)) => data.artists.push(a),
        (_, ParsedMusicItem::Playlist(p)) => data.playlists.push(p),
    }
}

fn upgrade_thumb_url(url: &str) -> String {
    if url.contains("lh3.googleusercontent.com") && url.contains("=w") {
        if let Some(base) = url.split("=w").next() {
            return format!("{base}=w544-h544-l90-rj");
        }
    }
    url.to_string()
}

fn map_it_track(t: MusicTrackItem) -> Track {
    Track {
        id: t.video_id,
        title: t.title,
        artists: t
            .artists
            .into_iter()
            .map(|a| ArtistRef {
                id: a.browse_id,
                name: a.name,
            })
            .collect(),
        album: t
            .album
            .and_then(|a| a.browse_id.map(|id| AlbumRef { id, name: a.title })),
        duration_secs: t.duration_ms.map(|ms| (ms / 1000) as u32),
        thumbnail_url: t.thumbnail.map(|u| upgrade_thumb_url(&u)),
        is_explicit: t.is_explicit,
        is_video: false,
    }
}

fn parse_radio(raw: &Value, radio_id: &str) -> Result<Vec<Track>> {
    let page = parse_music_watch_response(raw, true)
        .map_err(|e| anyhow!("Failed to parse radio {radio_id}: {e}"))?;
    Ok(page.tracks.into_iter().map(map_it_track).collect())
}

/// For playlists it cannot see (deleted, or private to another account), YouTube Music
/// answers with current hits instead of an error. Only the queue's title gives that
/// away: "Your Queue" rather than "<playlist> Mix".
fn is_generic_radio(raw: &Value) -> bool {
    fn header(val: &Value) -> Option<&Value> {
        match val {
            Value::Object(map) => map
                .get("musicQueueHeaderRenderer")
                .or_else(|| map.values().find_map(header)),
            Value::Array(items) => items.iter().find_map(header),
            _ => None,
        }
    }
    header(raw)
        .and_then(|h| h.pointer("/subtitle/runs/0/text"))
        .and_then(Value::as_str)
        .is_some_and(|title| title == "Your Queue")
}

/// Finds each playlist once, in the order the account lists them.
fn collect_playlist_options(raw: &Value, out: &mut Vec<(String, String)>) {
    match raw {
        Value::Object(map) => {
            if let Some(option) = map.get("playlistAddToOptionRenderer") {
                let id = option.get("playlistId").and_then(Value::as_str);
                let title = option.get("title").and_then(|t| {
                    t.pointer("/runs/0/text").or_else(|| t.get("simpleText"))?.as_str()
                });
                if let (Some(id), Some(title)) = (id, title) {
                    if !out.iter().any(|(known, _)| known == id) {
                        out.push((id.to_string(), title.to_string()));
                    }
                }
            }
            map.values().for_each(|v| collect_playlist_options(v, out));
        }
        Value::Array(items) => items.iter().for_each(|v| collect_playlist_options(v, out)),
        _ => {}
    }
}

/// How many tracks of a queue to base recommendations on when it has no playlist.
const RADIO_SEEDS: usize = 5;

/// ID of the radio YouTube Music offers for a whole playlist or album.
fn playlist_radio_id(playlist_id: &str) -> Option<String> {
    let id = playlist_id.strip_prefix("VL").unwrap_or(playlist_id);
    // "Liked Music" and "Episodes for later" are lists private to the account.
    if id.is_empty() || matches!(id, "LM" | "SE") {
        return None;
    }
    Some(format!("RDAMPL{id}"))
}

/// Takes one track from each list in turn, skipping repeats and `exclude`.
fn interleave_tracks(lists: Vec<Vec<Track>>, exclude: &HashSet<String>) -> Vec<Track> {
    let mut seen = exclude.clone();
    let mut out = Vec::new();
    let mut lists: Vec<_> = lists.into_iter().map(Vec::into_iter).collect();
    while !lists.is_empty() {
        lists.retain_mut(|list| match list.find(|t| seen.insert(t.id.clone())) {
            Some(track) => {
                out.push(track);
                true
            }
            None => false,
        });
    }
    out
}

fn map_it_album(a: MusicAlbumItem) -> AlbumSummary {
    let mut artists: Vec<ArtistRef> = a
        .artists
        .into_iter()
        .map(|ar| ArtistRef {
            id: ar.browse_id,
            name: ar.name,
        })
        .collect();
    if artists.is_empty() {
        if let Some(name) = a.artist {
            artists.push(ArtistRef { id: None, name });
        }
    }
    AlbumSummary {
        id: a.browse_id,
        title: a.title,
        artists,
        year: a.year.and_then(|y| y.parse().ok()),
        album_type: "Album".to_string(),
        thumbnail_url: a.thumbnail.map(|u| upgrade_thumb_url(&u)),
    }
}

fn map_it_artist(a: MusicArtistItem) -> ArtistSummary {
    ArtistSummary {
        id: a.browse_id,
        name: a.name,
        subtitle: a.subscribers,
        thumbnail_url: a.thumbnail.map(|u| upgrade_thumb_url(&u)),
    }
}

fn map_it_playlist(p: MusicPlaylistItem) -> PlaylistSummary {
    PlaylistSummary {
        id: p.browse_id,
        title: p.title,
        author: p.author,
        track_count: p.track_count.map(u64::from),
        thumbnail_url: p.thumbnail.map(|u| upgrade_thumb_url(&u)),
    }
}

pub fn parse_ytm_cookie_input(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(anyhow!("Paste your music.youtube.com Cookie header or Netscape cookies.txt."));
    }

    // Netscape cookies.txt format: domain \t flag \t path \t secure \t exp \t name \t value
    // Exporters mark HttpOnly cookies (SID, HSID, ...) with a `#HttpOnly_` domain
    // prefix; those lines are not comments. Google sets same-named cookies on
    // google.com, so youtube.com values win.
    let mut netscape_pairs: Vec<(&str, &str, bool)> = Vec::new();
    for line in trimmed.lines() {
        let l = line.trim();
        let l = l.strip_prefix("#HttpOnly_").unwrap_or(l);
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = l.split('\t').collect();
        if cols.len() < 7 {
            continue;
        }
        let domain = cols[0].trim_start_matches('.').to_ascii_lowercase();
        let in_domain = |root: &str| {
            domain
                .strip_suffix(root)
                .is_some_and(|sub| sub.is_empty() || sub.ends_with('.'))
        };
        let is_youtube = in_domain("youtube.com");
        let (name, val) = (cols[5].trim(), cols[6].trim());
        if name.is_empty() || !(is_youtube || in_domain("google.com")) {
            continue;
        }
        match netscape_pairs.iter_mut().find(|(n, _, _)| *n == name) {
            Some(existing) if is_youtube || !existing.2 => *existing = (name, val, is_youtube),
            Some(_) => {}
            None => netscape_pairs.push((name, val, is_youtube)),
        }
    }

    let normalized = if !netscape_pairs.is_empty() {
        netscape_pairs
            .iter()
            .map(|(name, val, _)| format!("{name}={val}"))
            .collect::<Vec<_>>()
            .join("; ")
    } else {
        let stripped = trimmed
            .strip_prefix("Cookie:")
            .or_else(|| trimmed.strip_prefix("cookie:"))
            .unwrap_or(trimmed)
            .trim();
        stripped
            .lines()
            .map(str::trim)
            .collect::<Vec<_>>()
            .join(" ")
    };

    let has_sapisid = normalized.contains("SAPISID=")
        || normalized.contains("__Secure-3PAPISID=")
        || normalized.contains("__Secure-1PAPISID=")
        || normalized.contains("SID=");

    if !has_sapisid {
        return Err(anyhow!(
            "Invalid cookie: missing YouTube auth cookies (SAPISID / __Secure-3PAPISID / SID)."
        ));
    }

    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn track(id: &str) -> Track {
        Track {
            id: id.into(),
            title: id.into(),
            artists: Vec::new(),
            album: None,
            duration_secs: None,
            thumbnail_url: None,
            is_explicit: false,
            is_video: false,
        }
    }

    #[test]
    fn recommendations_mix_radios_without_repeats() {
        let list = |ids: &str| ids.split(' ').map(track).collect::<Vec<_>>();
        let exclude = HashSet::from(["b".to_string()]);
        let mixed = interleave_tracks(vec![list("a b c d"), list("x"), list("a y")], &exclude);
        let ids: Vec<&str> = mixed.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["a", "x", "y", "c", "d"]);
    }

    #[test]
    fn generic_radios_are_recognised_by_their_title() {
        let raw = |title: &str| {
            json!({ "contents": [{ "x": { "musicQueueHeaderRenderer": {
                "subtitle": { "runs": [{ "text": title }] }
            }}}]})
        };
        assert!(is_generic_radio(&raw("Your Queue")));
        assert!(!is_generic_radio(&raw("Eurodance 90s Mix")));
        assert!(!is_generic_radio(&json!({})));
    }

    #[tokio::test]
    #[ignore = "downloads a song from YouTube"]
    async fn downloads_a_whole_song() {
        let dir = std::env::temp_dir().join(format!("tuner-song-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let backend = YtmBackend::new(dir.clone(), String::new(), None).await.unwrap();
        let stream = backend.resolve_stream("dQw4w9WgXcQ", AudioQuality::BestOpus).await.unwrap();
        let path = dir.join("song.webm");
        crate::audio::download_stream(&stream, &path).await.unwrap();
        let data = std::fs::read(&path).unwrap();
        println!("{} bytes of {}", data.len(), stream.codec_label);
        assert_eq!(data.len() as u64, stream.content_length);
        assert_eq!(&data[..4], b"\x1aE\xdf\xa3", "not a WebM file");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn own_playlists_are_listed_once() {
        let option = |id: &str, title: &str| {
            json!({ "playlistAddToOptionRenderer": {
                "playlistId": id, "title": { "runs": [{ "text": title }] }
            }})
        };
        let raw = json!({ "a": [option("PL1", "One"), option("PL2", "Two")], "b": option("PL1", "One") });
        let mut found = Vec::new();
        collect_playlist_options(&raw, &mut found);
        assert_eq!(found, [("PL1".into(), "One".into()), ("PL2".into(), "Two".into())]);
    }

    #[test]
    fn private_lists_have_no_radio() {
        assert_eq!(playlist_radio_id("VLPL1").as_deref(), Some("RDAMPLPL1"));
        assert_eq!(playlist_radio_id("LM"), None);
        assert_eq!(playlist_radio_id("VLSE"), None);
    }

    #[tokio::test]
    #[ignore = "talks to YouTube Music"]
    async fn recommends_from_playlists_and_from_mixed_queues() {
        let dir = std::env::temp_dir().join(format!("tuner-ytm-test-{}", std::process::id()));
        let backend = YtmBackend::new(dir.clone(), String::new(), None).await.unwrap();
        let playlist = backend
            .get_playlist("PLvZVm5v9C-k_oUkgi2d8I2y3nTL7jrZBx")
            .await
            .unwrap();
        let ids: Vec<String> = playlist.tracks.iter().map(|t| t.id.clone()).collect();
        let exclude: HashSet<String> = ids.iter().cloned().collect();
        assert!(backend.get_playlist_radio("RDAMPLPLdoesnotexist").await.is_err());
        for (name, id, seeds) in [
            ("playlist", Some(playlist.id.as_str()), &ids[..]),
            ("seeds only", None, &ids[..]),
            ("bad playlist falls back", Some("PLdoesnotexist"), &ids[..]),
        ] {
            let tracks = backend.get_recommendations(id, seeds, &exclude).await.unwrap();
            println!("{name}: {}", tracks.len());
            for t in tracks.iter().take(8) {
                println!("   {} - {}", t.title, t.artist_line());
            }
            assert!(tracks.len() >= 10, "{name}: only {}", tracks.len());
            assert!(tracks.iter().all(|t| !exclude.contains(&t.id)));
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn parses_header_and_netscape_cookies() {
        let hdr = "Cookie: SID=abc; SAPISID=xyz; HSID=123";
        let out = parse_ytm_cookie_input(hdr).unwrap();
        assert_eq!(out, "SID=abc; SAPISID=xyz; HSID=123");

        let netscape = "\
# Netscape HTTP Cookie File
.youtube.com\tTRUE\t/\tTRUE\t1800000000\tSAPISID\tval123
.music.youtube.com\tTRUE\t/\tTRUE\t1800000000\t__Secure-3PAPISID\tval456
.example.com\tTRUE\t/\tFALSE\t1800000000\tIGNORED\tfoo";
        let out2 = parse_ytm_cookie_input(netscape).unwrap();
        assert_eq!(out2, "SAPISID=val123; __Secure-3PAPISID=val456");

        assert!(parse_ytm_cookie_input("PREF=tz=Europe.Berlin").is_err());
    }

    #[test]
    fn netscape_import_keeps_http_only_and_prefers_youtube_cookies() {
        let raw = "\
# Netscape HTTP Cookie File
#HttpOnly_.youtube.com\tTRUE\t/\tTRUE\t1800000000\tSID\tyt
.google.com\tTRUE\t/\tTRUE\t1800000000\tSID\tgoogle
.google.com\tTRUE\t/\tTRUE\t1800000000\tSAPISID\tgoogle
.youtube.com\tTRUE\t/\tTRUE\t1800000000\tSAPISID\tyt
.notyoutube.com\tTRUE\t/\tTRUE\t1800000000\tHSID\tevil";
        assert_eq!(parse_ytm_cookie_input(raw).unwrap(), "SID=yt; SAPISID=yt");
    }

    #[test]
    fn parses_moods_and_genres_tiles() {
        let sample = json!({
            "contents": {
                "singleColumnBrowseResultsRenderer": {
                    "tabs": [{
                        "tabRenderer": {
                            "content": {
                                "sectionListRenderer": {
                                    "contents": [
                                        {
                                            "gridRenderer": {
                                                "header": { "gridHeaderRenderer": { "title": { "runs": [{ "text": "Moods & moments" }] } } },
                                                "items": [{
                                                    "musicNavigationButtonRenderer": {
                                                        "buttonText": { "runs": [{ "text": "Chill" }] },
                                                        "solid": { "leftStripeColor": 4288988671_i64 },
                                                        "clickCommand": {
                                                            "browseEndpoint": {
                                                                "browseId": "FEmusic_moods_and_genres_category",
                                                                "params": "ggMPOg1uX1JOQWZFeDByc2Jm"
                                                            }
                                                        }
                                                    }
                                                }]
                                            }
                                        },
                                        {
                                            "gridRenderer": {
                                                "header": { "gridHeaderRenderer": { "title": { "runs": [{ "text": "Genres" }] } } },
                                                "items": [{
                                                    "musicNavigationButtonRenderer": {
                                                        "buttonText": { "runs": [{ "text": "Electronic" }] },
                                                        "solid": { "leftStripeColor": 4278232339_i64 },
                                                        "clickCommand": {
                                                            "browseEndpoint": {
                                                                "browseId": "FEmusic_moods_and_genres_category",
                                                                "params": "ggMPOg1uX0UzWGxlRE5jMDVk"
                                                            }
                                                        }
                                                    }
                                                }]
                                            }
                                        }
                                    ]
                                }
                            }
                        }
                    }]
                }
            }
        });

        let parsed = parse_moods_genres_json(&sample);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].name, "Chill");
        assert!(parsed[0].is_mood);
        assert_eq!(
            parsed[0].id,
            "FEmusic_moods_and_genres_category::ggMPOg1uX1JOQWZFeDByc2Jm"
        );
        assert_eq!(parsed[1].name, "Electronic");
        assert!(!parsed[1].is_mood);
    }

    #[test]
    fn parses_mixed_search_results() {
        let sample = json!({
            "contents": {
                "tabbedSearchResultsRenderer": {
                    "tabs": [{
                        "tabRenderer": {
                            "content": {
                                "sectionListRenderer": {
                                    "contents": [
                                        {
                                            "musicCardShelfRenderer": {
                                                "title": { "runs": [{ "text": "Daft Punk" }] },
                                                "subtitle": { "runs": [{ "text": "Artist" }] },
                                                "onTap": {
                                                    "browseEndpoint": {
                                                        "browseId": "UCRr1xG_2WIDs18a6cIiCxeA",
                                                        "browseEndpointContextSupportedConfigs": {
                                                            "browseEndpointContextMusicConfig": { "pageType": "MUSIC_PAGE_TYPE_ARTIST" }
                                                        }
                                                    }
                                                }
                                            }
                                        },
                                        {
                                            "itemSectionRenderer": {
                                                "contents": [{
                                                    "musicResponsiveListItemRenderer": {
                                                        "playlistItemData": { "videoId": "qe8Q7mjxjig" },
                                                        "flexColumns": [
                                                            { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Veridis Quo" }] } } },
                                                            { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [
                                                                { "text": "Song" },
                                                                { "text": " • " },
                                                                { "text": "Daft Punk", "navigationEndpoint": { "browseEndpoint": { "browseId": "UCRr1xG_2WIDs18a6cIiCxeA" } } }
                                                            ] } } }
                                                        ]
                                                    }
                                                }]
                                            }
                                        }
                                    ]
                                }
                            }
                        }
                    }]
                }
            }
        });

        let res = parse_search_json("daft punk", SearchCategory::All, &sample);
        assert_eq!(res.artists.len(), 1);
        assert_eq!(res.artists[0].id, "UCRr1xG_2WIDs18a6cIiCxeA");
        assert_eq!(res.tracks.len(), 1);
        assert_eq!(res.tracks[0].id, "qe8Q7mjxjig");
        assert_eq!(res.tracks[0].artist_line(), "Daft Punk");
    }

    #[test]
    fn excludes_he_aac_formats_in_selector() {
        let formats: Vec<StreamingFormat> = serde_json::from_value(json!([
            {
                "itag": 139,
                "mimeType": "audio/mp4; codecs=\"mp4a.40.5\"",
                "bitrate": 48000,
                "url": "https://example.com/139"
            },
            {
                "itag": 140,
                "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                "bitrate": 128000,
                "url": "https://example.com/140"
            },
            {
                "itag": 251,
                "mimeType": "audio/webm; codecs=\"opus\"",
                "bitrate": 160000,
                "url": "https://example.com/251"
            }
        ]))
        .unwrap();

        let best = select_compatible_audio_format(&formats, AudioQuality::BestOpus).unwrap();
        assert_eq!(best.itag, 251);
        let aac = select_compatible_audio_format(&formats, AudioQuality::BalancedAac).unwrap();
        assert_eq!(aac.itag, 140);
        let saver = select_compatible_audio_format(&formats, AudioQuality::DataSaver).unwrap();
        assert_eq!(saver.itag, 140);
    }
}
