#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT_DIR"

CRATE_VERSION="$(sed -nE 's/^version[[:space:]]*=[[:space:]]*"([^"]+)"/\1/p' Cargo.toml | head -n1)"
if [[ -z "$CRATE_VERSION" ]]; then
    echo "Error: could not read version from Cargo.toml" >&2
    exit 1
fi

GIT_SHA=""
if command -v git >/dev/null 2>&1 && git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
    GIT_SHA="$(git rev-parse --short HEAD 2>/dev/null || true)"
fi

BUILD_VERSION="${TUNER_BUILD_VERSION:-$CRATE_VERSION${GIT_SHA:++$GIT_SHA}}"
PREFIX="${PREFIX:-$HOME/.local}"

while [[ $# -gt 0 ]]; do
    case "$1" in
        --version)
            BUILD_VERSION="${2:?Missing value for --version}"
            shift 2
            ;;
        --prefix)
            PREFIX="${2:?Missing value for --prefix}"
            shift 2
            ;;
        -h|--help)
            cat <<EOF
Usage: ./install.sh [--version <version>] [--prefix <dir>]

Builds Tuner natively in release mode with TUNER_BUILD_VERSION embedded
and installs the binary + desktop entry/icon for your native OS.
EOF
            exit 0
            ;;
        *)
            echo "Unknown option: $1" >&2
            exit 1
            ;;
    esac
done

OS="$(uname -s)"

if ! command -v cargo >/dev/null 2>&1; then
    echo "Error: 'cargo' (Rust toolchain) is not installed or not in your PATH." >&2
    case "$OS" in
        Darwin)
            if command -v brew >/dev/null 2>&1; then
                echo "Install it via Homebrew with:" >&2
                echo "  brew install rust" >&2
            else
                echo "Install Homebrew first (https://brew.sh), then run:" >&2
                echo "  brew install rust" >&2
            fi
            ;;
        Linux)
            if command -v apt-get >/dev/null 2>&1; then
                echo "Install it with: sudo apt update && sudo apt install -y cargo rustc" >&2
            elif command -v dnf >/dev/null 2>&1; then
                echo "Install it with: sudo dnf install -y cargo rust" >&2
            elif command -v pacman >/dev/null 2>&1; then
                echo "Install it with: sudo pacman -S --needed rust" >&2
            elif command -v zypper >/dev/null 2>&1; then
                echo "Install it with: sudo zypper install -y cargo rust" >&2
            elif command -v apk >/dev/null 2>&1; then
                echo "Install it with: sudo apk add cargo rust" >&2
            elif command -v xbps-install >/dev/null 2>&1; then
                echo "Install it with: sudo xbps-install -S rust cargo" >&2
            elif command -v emerge >/dev/null 2>&1; then
                echo "Install it with: sudo emerge --ask dev-lang/rust" >&2
            else
                echo "Install Rust via your distribution's package manager or rustup (https://rustup.rs)." >&2
            fi
            ;;
        *)
            echo "Install Rust via your system package manager or rustup (https://rustup.rs)." >&2
            ;;
    esac
    exit 1
fi

export TUNER_BUILD_VERSION="$BUILD_VERSION"
echo "Building Tuner v${BUILD_VERSION}..."
cargo build --release

BIN_DIR="${PREFIX}/bin"
mkdir -p "$BIN_DIR"

case "$OS" in
    Linux)
        BIN_PATH="${BIN_DIR}/tuner"
        install -Dm755 "target/release/tuner" "$BIN_PATH"

        ICON_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/256x256/apps"
        APP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
        mkdir -p "$ICON_DIR" "$APP_DIR"
        install -Dm644 "assets/logo.png" "${ICON_DIR}/tuner.png"

        cat > "${APP_DIR}/tuner.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Tuner
Comment=Native YouTube Music player with synced lyrics
Exec=${BIN_PATH}
Icon=tuner
Terminal=false
Categories=AudioVideo;Audio;Music;Player;
StartupWMClass=tuner
X-Tuner-Version=${CRATE_VERSION}
X-Tuner-Build=${BUILD_VERSION}
EOF

        command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
        command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -f -t "${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor" >/dev/null 2>&1 || true
        echo "Installed Tuner v${BUILD_VERSION} to ${BIN_PATH}"
        echo "Installed desktop entry to ${APP_DIR}/tuner.desktop"
        ;;
    Darwin)
        BIN_PATH="${BIN_DIR}/tuner"
        install -m 755 "target/release/tuner" "$BIN_PATH"

        APP_BUNDLE="$HOME/Applications/Tuner.app"
        RESOURCES_DIR="${APP_BUNDLE}/Contents/Resources"
        mkdir -p "${APP_BUNDLE}/Contents/MacOS" "$RESOURCES_DIR"
        cp "target/release/tuner" "${APP_BUNDLE}/Contents/MacOS/tuner"
        chmod +x "${APP_BUNDLE}/Contents/MacOS/tuner"

        if command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1 && [[ -f "assets/logo.png" ]]; then
            TMP_ICONSET="$(mktemp -d)/Tuner.iconset"
            mkdir -p "$TMP_ICONSET"
            for size in 16 32 128 256 512; do
                sips -z "$size" "$size" "assets/logo.png" --out "${TMP_ICONSET}/icon_${size}x${size}.png" >/dev/null
                double=$((size * 2))
                sips -z "$double" "$double" "assets/logo.png" --out "${TMP_ICONSET}/icon_${size}x${size}@2x.png" >/dev/null
            done
            iconutil -c icns "$TMP_ICONSET" -o "${RESOURCES_DIR}/Tuner.icns"
            rm -rf "$(dirname "$TMP_ICONSET")"
        fi

        cat > "${APP_BUNDLE}/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>Tuner</string>
    <key>CFBundleDisplayName</key>
    <string>Tuner</string>
    <key>CFBundleIdentifier</key>
    <string>dev.tuner.player</string>
    <key>CFBundleExecutable</key>
    <string>tuner</string>
    <key>CFBundleIconFile</key>
    <string>Tuner</string>
    <key>CFBundleShortVersionString</key>
    <string>${CRATE_VERSION}</string>
    <key>CFBundleVersion</key>
    <string>${BUILD_VERSION}</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
</dict>
</plist>
EOF
        touch "$APP_BUNDLE"
        echo "Installed Tuner v${BUILD_VERSION} to ${BIN_PATH} and ${APP_BUNDLE}"
        ;;
    *)
        echo "Unsupported OS for install.sh: ${OS}. Use install.ps1 on Windows." >&2
        exit 1
        ;;
esac

case ":${PATH}:" in
    *":${BIN_DIR}:"*) ;;
    *)
        echo "Note: ${BIN_DIR} is not in your PATH. Add it to launch 'tuner' from any terminal."
        ;;
esac
