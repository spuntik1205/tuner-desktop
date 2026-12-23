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
- Basic & reactive Gradient UI modes (in your accent color or the album cover's colors), system font selection, accent presets, and an always-on-top Pop-Up Mini Player window
- Picks up where you left off: queue, song and position are restored on the next start
- Downloads for offline listening, on songs, albums and playlists
- Likes sync with your YouTube Music account, and songs can be added to its playlists
- Optional background playback with a tray icon, start with the computer, and song notifications
- Sleep timer (after some minutes, or at the end of the song)
- Lyrics romanization and translation through Google Translate (off by default)
- Last.fm scrobbling (see [below](#lastfm))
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

Download the installer for your system from the [latest release](https://github.com/spuntik1205/tuner-desktop/releases/latest):

| System | File | How |
| --- | --- | --- |
| Windows 10/11 | `Tuner-…-windows-x64-setup.exe` | Run it and follow the wizard. No administrator rights needed. |
| macOS 11+ | `Tuner-…-macos-universal.dmg` | Open it and drag Tuner to Applications. |
| Debian, Ubuntu, Mint | `Tuner-…-linux-x64.deb` | Open it with your software center, or `sudo apt install ./Tuner-*.deb` |
| Fedora, openSUSE | `Tuner-…-linux-x64.rpm` | Open it with your software center, or `sudo dnf install ./Tuner-*.rpm` |
| Arch, CachyOS, Manjaro | `Tuner-…-linux-x64.pkg.tar.zst` | `sudo pacman -U Tuner-*.pkg.tar.zst` |

The installers are not signed with a paid certificate yet, so Windows and macOS may ask for confirmation the first time:

- **Windows:** choose **More info → Run anyway**.
- **macOS:** try to open Tuner once, then choose **Open Anyway** under **System Settings → Privacy & Security**.

### From source

`./install.sh` (Linux, macOS) or `.\install.ps1` (Windows PowerShell) builds Tuner and installs it for the current user. On Linux and macOS it goes to `~/.local/bin/tuner`, plus a desktop entry or app bundle. On Windows it goes to `%LOCALAPPDATA%\Programs\Tuner`, gets added to your `PATH`, and gets a Start Menu shortcut (`install.ps1` also installs Rust via `rustup` if missing).

On Linux, run `./uninstall.sh` before switching to a package, as the copy in your home folder takes precedence.

## Update

Tuner checks GitHub Releases on startup (can be disabled in **Settings → Check for Updates on Startup**) and can update itself. Installed copies download the new installer and check it before opening it; copies built from source are rebuilt with `./update.sh` or `.\update.ps1`, which you can also run yourself.

## Uninstall

If you used an installer, remove Tuner like any other app: **Settings → Apps** on Windows, move it to the Trash on macOS, or use your software center on Linux. If you built it from source:

Linux / macOS:

```bash
./uninstall.sh        # add --purge to also remove settings, library, and cache
```

Windows (PowerShell):

```powershell
.\uninstall.ps1       # add -Purge to also remove settings, library, and cache
```

## Last.fm

Last.fm asks every app for an API account. If your build has none, create a free one at <https://www.last.fm/api/account/create>, enter its key and secret under **Settings → Last.fm**, and choose **Connect**.

To ship a build with a key of its own, set `TUNER_LASTFM_API_KEY` and `TUNER_LASTFM_API_SECRET` when compiling. The release workflow takes them from the repository secrets of the same names. Anyone can extract them from the program, which is usual for Last.fm apps.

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

## Releasing

Every push to `main` builds the installers for all platforms. Download them from the run's page under **Actions**. To make a release:

1. Set the new version in `Cargo.toml` and run `cargo check` so `Cargo.lock` follows.
2. Commit, then push a matching tag such as `v1.3.0`.
3. GitHub Actions builds every installer into a draft release. Check it, then publish it.

The packaging files are in `packaging/`.

## License

GPL-3.0-or-later