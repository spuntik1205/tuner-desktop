<p align="center">
  <img src="assets/logo.png" alt="Tuner Logo" width="88" />
</p>

<h1 align="center">Tuner</h1>

<p align="center">
  A desktop YouTube Music player written in Rust with <a href="https://iced.rs/">iced</a>.
</p>

## Features

- Home feed, search, library (liked songs, albums, artists, playlists), radio, and local playlists
- Synced lyrics, including word-by-word, with a YouTube Music fallback, a timing offset, and a fullscreen lyrics view
- Sign in through a webview window, Google device-code OAuth, or a `cookies.txt` import
- Audio decoding with symphonia, 10-band biquad equalizer with presets, output device selection, loudness normalization, crossfade, disk caching, and a spectrum visualizer
- Media key support through MPRIS (Linux) and SMTC (Windows)
- Basic & reactive Gradient UI modes, system font selection, accent presets, and an always-on-top Pop-Up Mini Player window
- Discord Rich Presence status showing what you're currently playing

## Screenshots

| Home | Home (Gradient) |
| --- | --- |
| ![Main Player](assets/main.png) | ![Main Player Gradient](assets/main-gradient.png) |

| Lyrics Panel | Lyrics Panel (Gradient) |
| --- | --- |
| ![Main Player with Lyrics](assets/main-with-lyrics.png) | ![Main Player with Lyrics Gradient](assets/main-with-lyrics-gradient.png) |

| Fullscreen Lyrics | Sign In | Sign In (Gradient) |
| --- | --- | --- |
| ![Fullscreen Lyrics](assets/lyrics-fullscreen.png) | ![Sign In](assets/signin.png) | ![Sign In Gradient](assets/signin-gradient.png) |

## Install

Linux / macOS:

```bash
./install.sh
```

Windows (PowerShell):

```powershell
.\install.ps1
```

Both scripts build a release binary and install it for the current user. On Linux and macOS it goes to `~/.local/bin/tuner`, plus a desktop entry or app bundle. On Windows it goes to `%LOCALAPPDATA%\Programs\Tuner`, gets added to your `PATH`, and gets a Start Menu shortcut (`install.ps1` also installs Rust via `rustup` if missing).

## Update

Tuner automatically checks GitHub Releases on startup (can be disabled in **Settings → Check for Updates on Startup**) and lets you download and install updates in-app with a progress bar, or you can run the update script directly:

- Linux / macOS: `./update.sh`
- Windows (PowerShell): `.\update.ps1`

## Uninstall

Linux / macOS:

```bash
./uninstall.sh        # add --purge to also remove settings, library, and cache
```

Windows (PowerShell):

```powershell
.\uninstall.ps1       # add -Purge to also remove settings, library, and cache
```

## Building manually

```bash
cargo test
cargo build --release
```

The binary ends up in `target/release/tuner`.

- **Linux:** needs the GTK3 and WebKitGTK 4.1 dev packages (`gtk+-3.0`, `webkit2gtk-4.1`, `javascriptcoregtk-4.1`).
- **Windows:** use the MSVC toolchain. The sign-in window uses WebView2, which ships with Windows 10/11.
- **macOS:** needs the Xcode Command Line Tools.
- **Cross-compiling to Windows from Linux:** `cargo xwin build --release --target x86_64-pc-windows-msvc`. The exe lands in `target/x86_64-pc-windows-msvc/release/`.

## License

GPL-3.0-or-later