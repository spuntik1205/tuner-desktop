# Tuner

A desktop YouTube Music player written in Rust with [iced](https://iced.rs/).

## Features

- Home feed, search, library (liked songs, albums, artists, playlists), radio, and local playlists
- Synced lyrics, including word-by-word, with a YouTube Music fallback, a timing offset, and a fullscreen lyrics view
- Sign in through a webview window, Google device-code OAuth, or a `cookies.txt` import
- Audio decoding with symphonia, output device selection, loudness normalization, crossfade, disk caching, and a spectrum visualizer
- Media key support through MPRIS (Linux) and SMTC (Windows)
- Pick any installed system font and one of a few accent colors

## Install

Linux / macOS:

```bash
./install.sh
```

Windows (PowerShell):

```powershell
.\install.ps1
```

Both scripts build a release binary and install it for the current user. On Linux and macOS it goes to `~/.local/bin/tuner`, plus a desktop entry or app bundle. On Windows it goes to `%LOCALAPPDATA%\Programs\Tuner`, gets added to your `PATH`, and gets a Start Menu shortcut.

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