//! Updates for copies installed from a release installer: download the matching
//! installer, verify it, and hand over to it. Copies built from source are updated
//! by `update.sh` / `update.ps1` instead.

use crate::model::ReleaseAsset;
use anyhow::{anyhow, bail, Context, Result};
use futures::StreamExt;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt;

/// Set by the release build scripts in `packaging/`.
pub fn is_packaged() -> bool {
    option_env!("TUNER_PACKAGED").is_some()
}

/// File name ending of the installer for this machine, as named by `packaging/`.
pub fn installer_suffix() -> Option<&'static str> {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some("-windows-x64-setup.exe")
    } else if cfg!(target_os = "macos") {
        Some("-macos-universal.dmg")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        linux_package_suffix(&std::fs::read_to_string("/etc/os-release").unwrap_or_default())
    } else {
        None
    }
}

fn linux_package_suffix(os_release: &str) -> Option<&'static str> {
    let ids: Vec<&str> = os_release
        .lines()
        .filter_map(|l| l.strip_prefix("ID=").or_else(|| l.strip_prefix("ID_LIKE=")))
        .flat_map(|v| v.trim_matches(['"', '\'']).split_whitespace())
        .collect();
    let any = |names: &[&str]| ids.iter().any(|id| names.contains(id));
    if any(&["debian", "ubuntu"]) {
        Some("-linux-x64.deb")
    } else if any(&["fedora", "rhel", "centos", "suse", "opensuse"]) {
        Some("-linux-x64.rpm")
    } else if any(&["arch"]) {
        Some("-linux-x64.pkg.tar.zst")
    } else {
        None
    }
}

/// Finds the installer in a GitHub release. Assets without a checksum are skipped,
/// as there would be nothing to verify the download against.
pub fn pick_asset(release: &serde_json::Value, suffix: &str) -> Option<ReleaseAsset> {
    release.get("assets")?.as_array()?.iter().find_map(|a| {
        let name = a.get("name")?.as_str()?;
        let url = a.get("browser_download_url")?.as_str()?;
        let sha256 = a.get("digest")?.as_str()?.strip_prefix("sha256:")?;
        let safe_name = name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.+".contains(c));
        (safe_name && name.ends_with(suffix) && url.starts_with("https://")).then(|| ReleaseAsset {
            name: name.to_string(),
            url: url.to_string(),
            sha256: sha256.to_ascii_lowercase(),
        })
    })
}

/// Downloads `asset` into `dir`, reporting progress from 0 to 1. The file only gets
/// its final name once its checksum matches.
pub async fn download(
    http: &reqwest::Client,
    asset: &ReleaseAsset,
    dir: &Path,
    mut on_progress: impl FnMut(f32),
) -> Result<PathBuf> {
    // Drop installers left over from earlier updates.
    let _ = tokio::fs::remove_dir_all(dir).await;
    tokio::fs::create_dir_all(dir).await?;
    let partial = dir.join(format!("{}.part", asset.name));
    let resp = http
        .get(&asset.url)
        // The shared client's limit is meant for small requests.
        .timeout(std::time::Duration::from_secs(30 * 60))
        .header(
            reqwest::header::USER_AGENT,
            format!("Tuner/{}", crate::model::APP_VERSION),
        )
        .send()
        .await
        .context("Could not download the update")?;
    if !resp.status().is_success() {
        bail!("Could not download the update (HTTP {})", resp.status().as_u16());
    }
    let total = resp.content_length().unwrap_or(0);
    let mut file = tokio::fs::File::create(&partial).await?;
    let mut hasher = Sha256::new();
    let mut done = 0u64;
    let mut reported = 0.0f32;
    let mut body = resp.bytes_stream();
    while let Some(chunk) = body.next().await {
        let chunk = chunk.context("The update download was interrupted")?;
        hasher.update(&chunk);
        file.write_all(&chunk).await?;
        done += chunk.len() as u64;
        let progress = if total > 0 { done as f32 / total as f32 } else { 0.0 };
        if progress - reported >= 0.01 {
            reported = progress;
            on_progress(progress);
        }
    }
    file.flush().await?;
    drop(file);

    let actual: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if actual != asset.sha256 {
        let _ = tokio::fs::remove_file(&partial).await;
        bail!("The downloaded update is damaged. Please try again.");
    }
    let path = dir.join(&asset.name);
    tokio::fs::rename(&partial, &path).await?;
    Ok(path)
}

/// Starts the downloaded installer. The caller must quit Tuner afterwards, since the
/// installer replaces the running program.
pub fn launch_installer(path: &Path) -> Result<()> {
    #[cfg(target_os = "windows")]
    let mut cmd = {
        // Silent: the setup program waits for Tuner to close, updates it in place
        // and starts it again.
        let mut c = std::process::Command::new(path);
        c.args(["/S", "/RELAUNCH"]);
        c
    };
    #[cfg(not(target_os = "windows"))]
    let mut cmd = {
        let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        let mut c = std::process::Command::new(opener);
        c.arg(path);
        c
    };
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| anyhow!("Could not open {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tokio::io::AsyncReadExt;

    #[test]
    fn picks_the_package_for_each_distribution() {
        let pick = linux_package_suffix;
        assert_eq!(pick("ID=ubuntu\nID_LIKE=debian\n"), Some("-linux-x64.deb"));
        assert_eq!(pick("ID=linuxmint\nID_LIKE=\"ubuntu debian\""), Some("-linux-x64.deb"));
        assert_eq!(pick("ID=\"opensuse-leap\"\nID_LIKE=\"suse opensuse\""), Some("-linux-x64.rpm"));
        assert_eq!(pick("ID=fedora"), Some("-linux-x64.rpm"));
        assert_eq!(pick("ID=cachyos\nID_LIKE=arch"), Some("-linux-x64.pkg.tar.zst"));
        assert_eq!(pick("ID=nixos"), None);
    }

    #[test]
    fn only_verifiable_https_installers_are_picked() {
        let asset = |name: &str, url: &str, digest: serde_json::Value| {
            json!({ "assets": [{ "name": name, "browser_download_url": url, "digest": digest }] })
        };
        let ok = asset("Tuner-1.3.0-linux-x64.deb", "https://x/a", json!("sha256:AB"));
        assert_eq!(pick_asset(&ok, "-linux-x64.deb").unwrap().sha256, "ab");
        assert!(pick_asset(&ok, "-linux-x64.rpm").is_none());
        for bad in [
            asset("Tuner-1.3.0-linux-x64.deb", "http://x/a", json!("sha256:ab")),
            asset("Tuner-1.3.0-linux-x64.deb", "https://x/a", json!(null)),
            asset("../../x-linux-x64.deb", "https://x/a", json!("sha256:ab")),
        ] {
            assert!(pick_asset(&bad, "-linux-x64.deb").is_none());
        }
    }

    #[tokio::test]
    async fn damaged_downloads_are_rejected() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut sock, _)) = listener.accept().await {
                let _ = sock.read(&mut [0u8; 2048]).await;
                let _ = sock
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello")
                    .await;
            }
        });
        let dir = std::env::temp_dir().join(format!("tuner-update-test-{}", std::process::id()));
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        let mut asset = ReleaseAsset {
            name: "setup.exe".into(),
            url: format!("http://{addr}/"),
            sha256: "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824".into(),
        };
        let path = download(&http, &asset, &dir, |_| {}).await.unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"hello");

        asset.sha256 = "00".into();
        assert!(download(&http, &asset, &dir, |_| {}).await.is_err());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
