//! Tracks saved for listening without a connection.

use crate::model::{StreamInfo, Track};
use crate::storage::AppPaths;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadedTrack {
    pub track: Track,
    file: String,
    stream: StreamInfo,
}

pub struct Downloads {
    dir: PathBuf,
    index_file: PathBuf,
    /// Newest first.
    pub tracks: Vec<DownloadedTrack>,
    positions: HashMap<String, usize>,
}

/// Where to save a track in `dir` before calling `Downloads::add`.
pub fn target(dir: &Path, track_id: &str, stream: &StreamInfo) -> PathBuf {
    let id = crate::storage::sanitize_id(track_id);
    dir.join(format!("{id}.{}", stream.container_ext))
}

impl Downloads {
    pub fn load(paths: &AppPaths) -> Self {
        let mut downloads = Self {
            dir: paths.downloads_dir.clone(),
            index_file: paths.data_dir.join("downloads.json"),
            tracks: Vec::new(),
            positions: HashMap::new(),
        };
        downloads.tracks =
            crate::storage::read_json(&downloads.index_file).unwrap_or_default();
        // Forget tracks whose file was removed by hand.
        let dir = downloads.dir.clone();
        downloads.tracks.retain(|d| dir.join(&d.file).is_file());
        downloads.reindex();
        downloads
    }

    fn reindex(&mut self) {
        self.positions = self
            .tracks
            .iter()
            .enumerate()
            .map(|(i, d)| (d.track.id.clone(), i))
            .collect();
    }

    fn save(&self) {
        if let Err(e) = crate::storage::write_json_atomic(&self.index_file, &self.tracks) {
            tracing::warn!("Could not save the list of downloads: {e}");
        }
    }

    pub fn contains(&self, track_id: &str) -> bool {
        self.positions.contains_key(track_id)
    }

    /// The saved file and its format, if it is still there.
    pub fn get(&self, track_id: &str) -> Option<(PathBuf, StreamInfo)> {
        let item = &self.tracks[*self.positions.get(track_id)?];
        let path = self.dir.join(&item.file);
        path.is_file().then(|| (path, item.stream.clone()))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn add(&mut self, track: Track, path: &Path, mut stream: StreamInfo) {
        let Some(file) = path.file_name().map(|f| f.to_string_lossy().into_owned()) else {
            return;
        };
        // The link expires and identifies the account's session.
        stream.url.clear();
        stream.content_length = std::fs::metadata(path).map_or(0, |m| m.len());
        self.tracks.retain(|d| d.track.id != track.id);
        self.tracks.insert(0, DownloadedTrack { track, file, stream });
        self.reindex();
        self.save();
    }

    pub fn remove(&mut self, track_id: &str) {
        let Some(at) = self.positions.get(track_id).copied() else {
            return;
        };
        let item = self.tracks.remove(at);
        let _ = std::fs::remove_file(self.dir.join(item.file));
        self.reindex();
        self.save();
    }

    pub fn list(&self) -> Vec<Track> {
        self.tracks.iter().map(|d| d.track.clone()).collect()
    }

    pub fn size_mb(&self) -> f64 {
        let bytes: u64 = self.tracks.iter().map(|d| d.stream.content_length).sum();
        bytes as f64 / (1024.0 * 1024.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downloads_survive_a_restart_and_forget_missing_files() {
        let dir = std::env::temp_dir().join(format!("tuner-dl-test-{}", std::process::id()));
        let paths = AppPaths::in_dir(&dir);
        let stream = StreamInfo {
            url: "https://secret".into(),
            container_ext: "webm".into(),
            ..Default::default()
        };
        let mut downloads = Downloads::load(&paths);
        for id in ["a", "../b"] {
            let path = target(downloads.dir(), id, &stream);
            assert_eq!(path.parent(), Some(paths.downloads_dir.as_path()));
            std::fs::write(&path, b"audio").unwrap();
            downloads.add(Track { id: id.into(), ..Default::default() }, &path, stream.clone());
        }

        let mut reloaded = Downloads::load(&paths);
        let (path, saved) = reloaded.get("a").unwrap();
        assert_eq!((saved.url.as_str(), saved.content_length), ("", 5));
        std::fs::remove_file(path).unwrap();
        assert!(reloaded.get("a").is_none());
        reloaded.remove("../b");
        assert!(Downloads::load(&paths).tracks.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
