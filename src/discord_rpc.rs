use serde_json::json;
use std::io::{Read, Write};
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

pub const DISCORD_APP_ID: &str = "1579598544975700058";

#[derive(Debug, Clone)]
pub struct DiscordPresenceUpdate {
    pub enabled: bool,
    pub client_id: String,
    pub is_playing: bool,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub cover_url: Option<String>,
    pub position_ms: u64,
    pub duration_ms: u64,
}

#[derive(Clone)]
pub struct DiscordRpcHandle {
    tx: Sender<DiscordPresenceUpdate>,
}

impl DiscordRpcHandle {
    pub fn spawn() -> Self {
        let (tx, rx) = mpsc::channel::<DiscordPresenceUpdate>();
        thread::Builder::new()
            .name("tuner-discord-rpc".to_string())
            .spawn(move || {
                let mut client = DiscordIpcClient::default();
                while let Ok(mut update) = rx.recv() {
                    while let Ok(newer) = rx.try_recv() {
                        update = newer;
                    }
                    client.apply(update);
                }
            })
            .expect("failed to spawn discord rpc thread");
        Self { tx }
    }

    pub fn update(&self, payload: DiscordPresenceUpdate) {
        let _ = self.tx.send(payload);
    }
}

#[derive(Default)]
struct DiscordIpcClient {
    connected_client_id: Option<String>,
    #[cfg(unix)]
    stream: Option<std::os::unix::net::UnixStream>,
    #[cfg(windows)]
    pipe: Option<std::fs::File>,
}

impl DiscordIpcClient {
    fn disconnect(&mut self) {
        self.connected_client_id = None;
        #[cfg(unix)]
        {
            self.stream = None;
        }
        #[cfg(windows)]
        {
            self.pipe = None;
        }
    }

    fn ensure_connected(&mut self, client_id: &str) -> bool {
        if self.connected_client_id.as_deref() == Some(client_id) {
            #[cfg(unix)]
            if self.stream.is_some() {
                return true;
            }
            #[cfg(windows)]
            if self.pipe.is_some() {
                return true;
            }
        }
        self.disconnect();

        #[cfg(unix)]
        {
            let dirs = [
                std::env::var_os("XDG_RUNTIME_DIR"),
                std::env::var_os("TMPDIR"),
                std::env::var_os("TMP"),
                Some(std::ffi::OsString::from("/tmp")),
            ];
            for dir_opt in dirs.into_iter().flatten() {
                let base = std::path::PathBuf::from(dir_opt);
                for idx in 0..10 {
                    let sock_path = base.join(format!("discord-ipc-{idx}"));
                    if let Ok(mut stream) = std::os::unix::net::UnixStream::connect(&sock_path) {
                        let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(400)));
                        let _ = stream.set_write_timeout(Some(std::time::Duration::from_millis(400)));
                        let hs = json!({ "v": 1, "client_id": client_id });
                        if write_frame(&mut stream, 0, &hs.to_string()).is_ok() {
                            let _ = read_frame(&mut stream);
                            self.stream = Some(stream);
                            self.connected_client_id = Some(client_id.to_string());
                            return true;
                        }
                    }
                }
            }
        }

        #[cfg(windows)]
        {
            use std::fs::OpenOptions;
            for idx in 0..10 {
                let pipe_path = format!(r"\\.\pipe\discord-ipc-{idx}");
                if let Ok(mut file) = OpenOptions::new().read(true).write(true).open(&pipe_path) {
                    let hs = json!({ "v": 1, "client_id": client_id });
                    if write_frame(&mut file, 0, &hs.to_string()).is_ok() {
                        let _ = read_frame(&mut file);
                        self.pipe = Some(file);
                        self.connected_client_id = Some(client_id.to_string());
                        return true;
                    }
                }
            }
        }

        false
    }

    fn send_json(&mut self, payload: &serde_json::Value) -> bool {
        let text = payload.to_string();
        #[cfg(unix)]
        if let Some(stream) = self.stream.as_mut() {
            if write_frame(stream, 1, &text).is_ok() && reply_received(read_frame(stream)) {
                return true;
            }
            self.disconnect();
        }
        #[cfg(windows)]
        if let Some(pipe) = self.pipe.as_mut() {
            if write_frame(pipe, 1, &text).is_ok() && reply_received(read_frame(pipe)) {
                return true;
            }
            self.disconnect();
        }
        false
    }

    fn apply(&mut self, upd: DiscordPresenceUpdate) {
        let client_id = upd.client_id.trim();
        if !upd.enabled || client_id.is_empty() {
            if self.connected_client_id.is_some() {
                let clear = json!({
                    "cmd": "SET_ACTIVITY",
                    "args": { "pid": std::process::id(), "activity": serde_json::Value::Null },
                    "nonce": nonce_str()
                });
                let _ = self.send_json(&clear);
                self.disconnect();
            }
            return;
        }

        if !self.ensure_connected(client_id) {
            return;
        }

        let payload = if !upd.is_playing || upd.title.trim().is_empty() {
            json!({
                "cmd": "SET_ACTIVITY",
                "args": {
                    "pid": std::process::id(),
                    "activity": serde_json::Value::Null
                },
                "nonce": nonce_str()
            })
        } else {
            let now_secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let start = now_secs.saturating_sub(upd.position_ms / 1000);
            let mut timestamps = json!({ "start": start });
            if upd.duration_ms > 0 {
                let end = start + upd.duration_ms / 1000;
                timestamps["end"] = json!(end);
            }

            let mut assets = json!({
                "large_text": presence_text(upd.album.as_deref().unwrap_or("Tuner"))
            });
            if let Some(url) = upd.cover_url.filter(|u| !u.is_empty()) {
                assets["large_image"] = json!(url);
            }

            let state_line = if upd.artist.trim().is_empty() {
                "Tuner".to_string()
            } else {
                format!("by {}", upd.artist.trim())
            };

            json!({
                "cmd": "SET_ACTIVITY",
                "args": {
                    "pid": std::process::id(),
                    "activity": {
                        "type": 2,
                        "details": presence_text(&upd.title),
                        "state": presence_text(&state_line),
                        "timestamps": timestamps,
                        "assets": assets
                    }
                },
                "nonce": nonce_str()
            })
        };

        if !self.send_json(&payload) && self.ensure_connected(client_id) {
            let _ = self.send_json(&payload);
        }
    }
}

/// Discord rejects the whole activity unless its texts are 2 to 128 characters.
fn presence_text(raw: &str) -> String {
    const MAX: usize = 128;
    let trimmed = raw.trim();
    let mut out: String = if trimmed.chars().count() > MAX {
        trimmed.chars().take(MAX - 1).chain(['…']).collect()
    } else {
        trimmed.to_string()
    };
    while out.chars().count() < 2 {
        out.push('\u{200b}');
    }
    out
}

/// A slow reply is fine; a closed connection means Discord quit or restarted.
fn reply_received(result: std::io::Result<()>) -> bool {
    match result {
        Ok(()) => true,
        Err(e) => matches!(
            e.kind(),
            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
        ),
    }
}

fn nonce_str() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("tuner-{nanos}")
}

fn write_frame<W: Write>(w: &mut W, opcode: u32, payload: &str) -> std::io::Result<()> {
    let bytes = payload.as_bytes();
    w.write_all(&opcode.to_le_bytes())?;
    w.write_all(&(bytes.len() as u32).to_le_bytes())?;
    w.write_all(bytes)?;
    w.flush()
}

fn read_frame<R: Read>(r: &mut R) -> std::io::Result<()> {
    let mut header = [0u8; 8];
    r.read_exact(&mut header)?;
    let len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
    if len > 0 && len <= 65_536 {
        let mut buf = vec![0u8; len];
        r.read_exact(&mut buf)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presence_text_fits_discord_limits() {
        assert_eq!(presence_text(" Song "), "Song");
        assert_eq!(presence_text("X").chars().count(), 2);
        assert_eq!(presence_text(&"é".repeat(300)).chars().count(), 128);
    }
}
