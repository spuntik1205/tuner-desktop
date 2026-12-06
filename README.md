# Tuner

A native, pure-Rust desktop YouTube Music player with synced LRCLIB lyrics and low-overhead GPU rendering built with [`iced`](https://iced.rs/).

## Features

- **YouTube Music Integration (`innertube-rs`)**: Home feed, Search with live suggestions, Library (Liked Music, Albums, Artists, Playlists), Radio autoplay, and local playlist management.
- **Native Sign-In**: Isolated `wry` + `tao` webview sign-in window (`--auth-window`), with fallback Google Device-Code OAuth2 and `cookies.txt` import.
- **Synced & Word-Synced Lyrics**: Fetches enhanced LRC, word-level YAML `lyricsfile`, and standard LRC from [LRCLIB](https://lrclib.net/) with automatic YouTube Music lyrics fallback, manual timing offset, and a fullscreen cinema lyrics mode.
- **Pure-Rust Audio Engine**: `symphonia` + `symphonia-opus` decoding, `cpal` output device selection, `-14 LUFS` loudness normalization, configurable crossfade (`0–10s`), progressive disk caching, and a 24-band Goertzel frequency visualizer.
- **OS Media Controls**: Linux MPRIS D-Bus and Windows SMTC integration via `souvlaki`.
- **Customizable UI**:
  - **App Font**: Uses your system default sans-serif font (`System Default`) out of the box, or switch live in Settings to any installed system font.
  - **Accent Presets**: `Crimson Red` (default), `Pistachio Mint`, `Indigo`, `Emerald`, `Amber`, and `Rose`.
  - **Smooth Animations**: Animated toggle switches, drawer/panel slides, view transitions, and fullscreen cinema lyrics open/close animations.
  - **Custom Rounded Window (Linux)**: Borderless `16px` rounded window with custom window controls and drag region.

## Tech Stack

- **UI**: `iced 0.14.0` (`wgpu` + `tiny-skia` + `canvas` + `svg`)
- **Audio**: `symphonia 0.6.1`, `symphonia-opus 0.1.3`, `cpal 0.18`
- **API & Auth**: `innertube-rs 0.12.1`, `wry 0.58.2`, `tao 0.38.0`, `reqwest 0.12`
- **Media Keys**: `souvlaki 0.9.3`

## Installing on Your Native Platform

### Linux / macOS

```bash
./install.sh
```

Builds Tuner natively in release mode, embeds the build version (`Cargo.toml` version + git short SHA, or `--version X.Y.Z`), and installs the binary (`~/.local/bin/tuner`), icon, and desktop entry (`~/.local/share/applications/tuner.desktop` on Linux or `~/Applications/Tuner.app` on macOS).

### Windows (PowerShell)

```powershell
.\install.ps1
```

Builds Tuner natively in release mode, embeds the build version, installs `tuner.exe` to `%LOCALAPPDATA%\Programs\Tuner`, adds it to your User `PATH`, and creates a Start Menu shortcut.

## Building & Running Manually

### Linux

Requires GTK3 and WebKitGTK 4.1 development libraries (`gtk+-3.0`, `webkit2gtk-4.1`, `javascriptcoregtk-4.1`):

```bash
cargo test
cargo build --release
./target/release/tuner
```

### Windows

Native build (MSVC toolchain; uses Edge WebView2 which is standard on Windows 10/11):

```powershell
cargo test
cargo build --release
.\target\release\tuner.exe
```

Cross-compiling for Windows from Linux using `cargo-xwin`:

```bash
cargo xwin build --release --target x86_64-pc-windows-msvc
```

The compiled executable is output to `target/x86_64-pc-windows-msvc/release/tuner.exe`.

### macOS

Build natively on macOS with Xcode Command Line Tools (`cargo build --release`).

## License

`GPL-3.0-or-later`
