//! Last.fm scrobbling (https://www.last.fm/api/scrobbling).

use crate::model::Track;
use anyhow::{anyhow, Context, Result};
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

const API_URL: &str = "https://ws.audioscrobbler.com/2.0/";

/// An API account identifies the application, not the user. Release builds can include
/// one; otherwise it is entered in the settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiAccount {
    pub key: String,
    pub secret: String,
}

impl ApiAccount {
    pub fn built_in() -> Option<Self> {
        let key = option_env!("TUNER_LASTFM_API_KEY")?;
        let secret = option_env!("TUNER_LASTFM_API_SECRET")?;
        Self::new(key, secret)
    }

    pub fn new(key: &str, secret: &str) -> Option<Self> {
        let (key, secret) = (key.trim(), secret.trim());
        (!key.is_empty() && !secret.is_empty())
            .then(|| Self { key: key.to_string(), secret: secret.to_string() })
    }

    pub fn approval_url(&self, token: &str) -> String {
        format!("https://www.last.fm/api/auth/?api_key={}&token={token}", self.key)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scrobble {
    pub artist: String,
    pub title: String,
    pub album: Option<String>,
    pub duration_secs: Option<u32>,
    pub started_at: i64,
}

impl Scrobble {
    pub fn new(track: &Track, started_at: i64) -> Option<Self> {
        Some(Self {
            artist: track.artists.first()?.name.clone(),
            title: track.title.clone(),
            album: track.album.as_ref().map(|a| a.name.clone()),
            duration_secs: track.duration_secs,
            started_at,
        })
    }
}

/// Whether enough of a track was heard: half of it or four minutes, and never for
/// tracks of 30 seconds or less.
pub fn counts_as_played(listened_ms: u64, duration_ms: u64) -> bool {
    duration_ms > 30_000 && listened_ms >= (duration_ms / 2).min(240_000)
}

type Params = BTreeMap<String, String>;

fn sign(params: &Params, secret: &str) -> String {
    let mut text: String = params.iter().map(|(k, v)| format!("{k}{v}")).collect();
    text.push_str(secret);
    Md5::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

async fn call(
    http: &reqwest::Client,
    api: &ApiAccount,
    method: &str,
    mut params: Params,
) -> Result<Value> {
    params.insert("method".into(), method.into());
    params.insert("api_key".into(), api.key.clone());
    let signature = sign(&params, &api.secret);
    params.insert("api_sig".into(), signature);
    params.insert("format".into(), "json".into());
    let resp = http.post(API_URL).form(&params).send().await.context("Could not reach Last.fm")?;
    let reply: Value = resp.json().await.context("Unexpected answer from Last.fm")?;
    if let Some(message) = reply.get("message").and_then(Value::as_str) {
        return Err(anyhow!("Last.fm: {message}"));
    }
    Ok(reply)
}

/// A token for the user to approve in the browser at `approval_url`.
pub async fn request_token(http: &reqwest::Client, api: &ApiAccount) -> Result<String> {
    let reply = call(http, api, "auth.getToken", Params::new()).await?;
    reply["token"].as_str().map(String::from).context("Last.fm sent no token")
}

/// Trades an approved token for the user's name and a lasting session key.
pub async fn finish_login(
    http: &reqwest::Client,
    api: &ApiAccount,
    token: &str,
) -> Result<(String, String)> {
    let params = Params::from([("token".into(), token.into())]);
    let reply = call(http, api, "auth.getSession", params).await?;
    let field = |name: &str| reply["session"][name].as_str().map(String::from);
    field("name").zip(field("key")).context("Last.fm sent no session")
}

fn track_params(item: &Scrobble, suffix: &str, params: &mut Params) {
    params.insert(format!("artist{suffix}"), item.artist.clone());
    params.insert(format!("track{suffix}"), item.title.clone());
    if let Some(album) = &item.album {
        params.insert(format!("album{suffix}"), album.clone());
    }
    if let Some(secs) = item.duration_secs {
        params.insert(format!("duration{suffix}"), secs.to_string());
    }
}

pub async fn now_playing(
    http: &reqwest::Client,
    api: &ApiAccount,
    session: &str,
    item: &Scrobble,
) -> Result<()> {
    let mut params = Params::from([("sk".into(), session.into())]);
    track_params(item, "", &mut params);
    call(http, api, "track.updateNowPlaying", params).await.map(|_| ())
}

/// Most scrobbles Last.fm accepts in one call.
pub const BATCH: usize = 50;

pub async fn scrobble(
    http: &reqwest::Client,
    api: &ApiAccount,
    session: &str,
    items: &[Scrobble],
) -> Result<()> {
    let mut params = Params::from([("sk".into(), session.into())]);
    for (i, item) in items.iter().take(BATCH).enumerate() {
        let suffix = format!("[{i}]");
        track_params(item, &suffix, &mut params);
        params.insert(format!("timestamp{suffix}"), item.started_at.to_string());
    }
    call(http, api, "track.scrobble", params).await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_are_signed_in_key_order() {
        let params = Params::from([("b".into(), "2".into()), ("a".into(), "1".into())]);
        // md5("a1b2secret")
        assert_eq!(sign(&params, "secret"), "670699129dd49818b5abd9e7c2fd6569");
    }

    #[test]
    fn only_tracks_heard_long_enough_count() {
        assert!(!counts_as_played(30_000, 30_000));
        assert!(!counts_as_played(99_000, 200_000));
        assert!(counts_as_played(100_000, 200_000));
        assert!(counts_as_played(240_000, 3_600_000));
    }

    #[tokio::test]
    #[ignore = "talks to Last.fm"]
    async fn wrong_api_keys_are_reported() {
        let api = ApiAccount::new("0", "0").unwrap();
        let err = request_token(&reqwest::Client::new(), &api).await.unwrap_err();
        assert!(err.to_string().contains("Invalid API key"), "{err}");
    }
}
