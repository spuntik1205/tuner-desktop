use crate::model::{AppSettings, LibraryData, LyricsData};
use anyhow::Result;
use serde::{de::DeserializeOwned, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    #[allow(dead_code)]
    pub cache_dir: PathBuf,
    pub covers_dir: PathBuf,
    pub lyrics_dir: PathBuf,
    pub audio_cache_dir: PathBuf,
    pub ytm_cache_dir: PathBuf,
    pub downloads_dir: PathBuf,
}

impl AppPaths {
    pub fn detect() -> Self {
        let config_base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        let data_base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
        let cache_base = dirs::cache_dir().unwrap_or_else(|| PathBuf::from("."));

        Self::new(
            config_base.join("tuner"),
            data_base.join("tuner"),
            cache_base.join("tuner"),
        )
    }

    #[cfg(test)]
    pub fn in_dir(dir: &Path) -> Self {
        Self::new(dir.join("config"), dir.join("data"), dir.join("cache"))
    }

    fn new(config_dir: PathBuf, data_dir: PathBuf, cache_dir: PathBuf) -> Self {
        let downloads_dir = data_dir.join("downloads");
        let covers_dir = cache_dir.join("covers");
        let lyrics_dir = cache_dir.join("lyrics");
        let audio_cache_dir = cache_dir.join("audio");
        let ytm_cache_dir = cache_dir.join("ytm");

        for dir in [
            &config_dir,
            &data_dir,
            &cache_dir,
            &covers_dir,
            &lyrics_dir,
            &audio_cache_dir,
            &ytm_cache_dir,
            &downloads_dir,
        ] {
            let _ = fs::create_dir_all(dir);
        }

        Self {
            config_dir,
            data_dir,
            cache_dir,
            covers_dir,
            lyrics_dir,
            audio_cache_dir,
            ytm_cache_dir,
            downloads_dir,
        }
    }

    pub fn settings_file(&self) -> PathBuf {
        self.config_dir.join("settings.json")
    }

    pub fn library_file(&self) -> PathBuf {
        self.data_dir.join("library.json")
    }

    pub fn session_file(&self) -> PathBuf {
        self.data_dir.join("session.json")
    }

    /// Last.fm scrobbles that still have to be sent.
    pub fn scrobbles_file(&self) -> PathBuf {
        self.data_dir.join("scrobbles.json")
    }

    pub fn lyrics_extras_path(&self, track_id: &str, lang: &str) -> PathBuf {
        let safe = sanitize_id(track_id);
        self.lyrics_dir.join(format!("{safe}.{}.extras.json", sanitize_id(lang)))
    }

    pub fn cover_path(&self, url: &str) -> PathBuf {
        let hash = fnv1a_64(url.as_bytes());
        self.covers_dir.join(format!("{hash:016x}.img"))
    }

    pub fn lyrics_path(&self, track_id: &str) -> PathBuf {
        let safe = sanitize_id(track_id);
        self.lyrics_dir.join(format!("{safe}.json"))
    }

    pub fn audio_path(&self, track_id: &str, itag: u32, ext: &str) -> PathBuf {
        let safe = sanitize_id(track_id);
        self.audio_cache_dir
            .join(format!("{safe}_{itag}.{ext}"))
    }

    pub fn webview_profile_dir(&self) -> PathBuf {
        self.ytm_cache_dir.join("webview_profile")
    }

    pub fn clear_webview_profile(&self) {
        let _ = fs::remove_dir_all(self.webview_profile_dir());
    }
}

pub fn load_settings(paths: &AppPaths) -> AppSettings {
    read_json(&paths.settings_file()).unwrap_or_default()
}

pub fn save_settings(paths: &AppPaths, settings: &AppSettings) -> Result<()> {
    write_json_atomic(&paths.settings_file(), settings)
}

pub fn load_library(paths: &AppPaths) -> LibraryData {
    read_json(&paths.library_file()).unwrap_or_default()
}

pub fn save_library(paths: &AppPaths, library: &LibraryData) -> Result<()> {
    write_json_atomic(&paths.library_file(), library)
}

pub fn load_cached_lyrics(paths: &AppPaths, track_id: &str) -> Option<LyricsData> {
    read_json(&paths.lyrics_path(track_id))
}

pub fn save_cached_lyrics(paths: &AppPaths, lyrics: &LyricsData) {
    let _ = write_json_atomic(&paths.lyrics_path(&lyrics.track_id), lyrics);
}

pub fn load_cached_cover(paths: &AppPaths, url: &str) -> Option<Vec<u8>> {
    fs::read(paths.cover_path(url)).ok()
}

pub fn save_cached_cover(paths: &AppPaths, url: &str, bytes: &[u8]) {
    let _ = write_atomic(&paths.cover_path(url), bytes);
}

pub fn prune_audio_cache(paths: &AppPaths, max_mb: u32) {
    let max_bytes = u64::from(max_mb) * 1024 * 1024;
    if max_bytes == 0 {
        clear_dir(&paths.audio_cache_dir);
        return;
    }

    let Ok(entries) = fs::read_dir(&paths.audio_cache_dir) else {
        return;
    };
    let mut files: Vec<(PathBuf, u64, SystemTime)> = entries
        .flatten()
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            if !meta.is_file() {
                return None;
            }
            let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            Some((e.path(), meta.len(), modified))
        })
        .collect();

    let mut total: u64 = files.iter().map(|(_, len, _)| *len).sum();
    if total <= max_bytes {
        return;
    }

    files.sort_by_key(|(_, _, modified)| *modified);
    for (path, len, _) in files {
        if total <= max_bytes {
            break;
        }
        if fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}

pub fn cache_usage_bytes(paths: &AppPaths) -> (u64, u64, u64) {
    (
        dir_size(&paths.audio_cache_dir),
        dir_size(&paths.covers_dir),
        dir_size(&paths.lyrics_dir),
    )
}

pub fn clear_all_caches(paths: &AppPaths) {
    clear_dir(&paths.audio_cache_dir);
    clear_dir(&paths.covers_dir);
    clear_dir(&paths.lyrics_dir);
}

fn dir_size(path: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    entries
        .flatten()
        .filter_map(|e| e.metadata().ok().map(|m| if m.is_file() { m.len() } else { 0 }))
        .sum()
}

fn clear_dir(path: &Path) {
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                let _ = fs::remove_file(p);
            }
        }
    }
}

/// Reads a JSON file. An unparsable file is set aside as `<name>.corrupt` so the
/// next save cannot silently overwrite data that might be recoverable.
pub fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let raw = fs::read_to_string(path).ok()?;
    match serde_json::from_str(&raw) {
        Ok(value) => Some(value),
        Err(e) => {
            tracing::warn!("Could not parse {}: {e}", path.display());
            let _ = fs::rename(path, path.with_extension("corrupt"));
            None
        }
    }
}

pub fn write_json_atomic<T: Serialize>(path: &Path, data: &T) -> Result<()> {
    write_atomic(path, &serde_json::to_vec_pretty(data)?)
}

/// Writes through a temporary file so readers never see partial content. The
/// file is readable only by the current user, since settings hold credentials.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(&tmp)?.write_all(bytes)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

pub fn sanitize_id(input: &str) -> String {
    input
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tuner-test-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn json_round_trips_and_is_private() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("settings.json");
        write_json_atomic(&path, &vec![1, 2, 3]).unwrap();
        assert_eq!(read_json::<Vec<i32>>(&path), Some(vec![1, 2, 3]));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn corrupt_json_is_kept_for_recovery() {
        let dir = temp_dir("corrupt");
        let path = dir.join("library.json");
        fs::write(&path, "{ not json").unwrap();
        assert_eq!(read_json::<Vec<i32>>(&path), None);
        assert!(!path.exists());
        assert_eq!(fs::read_to_string(dir.join("library.corrupt")).unwrap(), "{ not json");
        fs::remove_dir_all(dir).unwrap();
    }
}
