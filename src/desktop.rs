//! Starting with the computer, and desktop notifications.

use anyhow::{Context, Result};
use std::path::PathBuf;

/// Start in the background, without a window.
pub const HIDDEN_FLAG: &str = "--hidden";

fn program() -> Result<PathBuf> {
    std::env::current_exe().context("Could not find Tuner's program file")
}

#[cfg(target_os = "linux")]
fn autostart_file() -> Result<PathBuf> {
    let dir = dirs::config_dir().context("No configuration folder")?;
    Ok(dir.join("autostart/tuner.desktop"))
}

#[cfg(target_os = "macos")]
fn autostart_file() -> Result<PathBuf> {
    let home = dirs::home_dir().context("No home folder")?;
    Ok(home.join("Library/LaunchAgents/dev.tuner.player.plist"))
}

#[cfg(not(target_os = "windows"))]
pub fn set_autostart(enabled: bool) -> Result<()> {
    let file = autostart_file()?;
    if !enabled {
        return match std::fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        };
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&file, autostart_entry(&program()?.to_string_lossy()))?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
#[cfg_attr(target_os = "windows", allow(dead_code))]
fn autostart_entry(program: &str) -> String {
    // Quoting rules of the Desktop Entry specification.
    let mut quoted = String::new();
    for c in program.chars() {
        match c {
            '"' | '`' | '$' => {
                quoted.push_str("\\\\");
                quoted.push(c);
            }
            '\\' => quoted.push_str("\\\\\\\\"),
            '%' => quoted.push_str("%%"),
            c => quoted.push(c),
        }
    }
    format!(
        "[Desktop Entry]\nType=Application\nName=Tuner\nIcon=tuner\n\
         Exec=\"{quoted}\" {HIDDEN_FLAG}\nTerminal=false\n"
    )
}

#[cfg(target_os = "macos")]
fn autostart_entry(program: &str) -> String {
    let program = program.replace('&', "&amp;").replace('<', "&lt;");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\"><dict>\n\
         <key>Label</key><string>dev.tuner.player</string>\n\
         <key>ProgramArguments</key><array><string>{program}</string>\
         <string>{HIDDEN_FLAG}</string></array>\n\
         <key>RunAtLoad</key><true/>\n</dict></plist>\n"
    )
}

#[cfg(target_os = "windows")]
pub fn set_autostart(enabled: bool) -> Result<()> {
    let key = windows_registry::CURRENT_USER
        .create("Software\\Microsoft\\Windows\\CurrentVersion\\Run")?;
    if enabled {
        key.set_string("Tuner", format!("\"{}\" {HIDDEN_FLAG}", program()?.display()))?;
    } else if key.get_string("Tuner").is_ok() {
        key.remove_value("Tuner")?;
    }
    Ok(())
}

/// Shows a desktop notification, replacing Tuner's previous one. Blocks briefly.
pub fn notify(title: &str, body: &str, cover: Option<PathBuf>) -> Result<()> {
    let mut notification = notify_rust::Notification::new();
    notification.summary(title).body(body);
    #[cfg(target_os = "linux")]
    {
        use std::sync::atomic::{AtomicU32, Ordering};
        static LAST: AtomicU32 = AtomicU32::new(0);
        notification
            .appname("Tuner")
            .icon("tuner")
            .hint(notify_rust::Hint::DesktopEntry("tuner".into()))
            .hint(notify_rust::Hint::Transient(true));
        if let Some(cover) = cover {
            notification.image_path(&cover.to_string_lossy());
        }
        let last = LAST.load(Ordering::Relaxed);
        if last != 0 {
            notification.id(last);
        }
        LAST.store(notification.show()?.id(), Ordering::Relaxed);
    }
    #[cfg(target_os = "windows")]
    {
        const APP_ID: &str = "Tuner.Player";
        // Windows only shows notifications of registered apps under their own name.
        windows_registry::CURRENT_USER
            .create(format!("Software\\Classes\\AppUserModelId\\{APP_ID}"))?
            .set_string("DisplayName", "Tuner")?;
        notification.app_id(APP_ID);
        if let Some(cover) = cover {
            notification.image_path(&cover.to_string_lossy());
        }
        notification.show()?;
    }
    #[cfg(target_os = "macos")]
    {
        let _ = cover;
        notification.show()?;
    }
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn autostart_paths_are_quoted() {
        let entry = autostart_entry("/opt/my $apps/100%/tuner");
        assert!(entry.contains("Exec=\"/opt/my \\\\$apps/100%%/tuner\" --hidden\n"), "{entry}");
    }
}
