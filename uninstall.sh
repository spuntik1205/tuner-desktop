#!/usr/bin/env bash
set -euo pipefail

PREFIX="${PREFIX:-$HOME/.local}"
PURGE=0

while [[ $# -gt 0 ]]; do
    case "$1" in
        --prefix)
            PREFIX="${2:?Missing value for --prefix}"
            shift 2
            ;;
        --purge)
            PURGE=1
            shift
            ;;
        -h|--help)
            cat <<EOF
Usage: ./uninstall.sh [--prefix <dir>] [--purge]

Removes the installed Tuner binary, desktop entry / app bundle, and icon.
Pass --purge to also delete saved settings, library data, and caches.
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
BIN_PATH="${PREFIX}/bin/tuner"

if [[ -e "$BIN_PATH" ]]; then
    rm -f "$BIN_PATH"
    echo "Removed ${BIN_PATH}"
fi

case "$OS" in
    Linux)
        DESKTOP_FILE="${XDG_DATA_HOME:-$HOME/.local/share}/applications/tuner.desktop"
        ICON_FILE="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/256x256/apps/tuner.png"
        [[ -e "$DESKTOP_FILE" ]] && rm -f "$DESKTOP_FILE" && echo "Removed ${DESKTOP_FILE}"
        [[ -e "$ICON_FILE" ]] && rm -f "$ICON_FILE" && echo "Removed ${ICON_FILE}"
        command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "${XDG_DATA_HOME:-$HOME/.local/share}/applications" >/dev/null 2>&1 || true
        command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -f -t "${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor" >/dev/null 2>&1 || true

        if [[ "$PURGE" -eq 1 ]]; then
            for dir in \
                "${XDG_CONFIG_HOME:-$HOME/.config}/tuner" \
                "${XDG_DATA_HOME:-$HOME/.local/share}/tuner" \
                "${XDG_CACHE_HOME:-$HOME/.cache}/tuner"; do
                if [[ -d "$dir" ]]; then
                    rm -rf "$dir"
                    echo "Purged ${dir}"
                fi
            done
        fi
        ;;
    Darwin)
        APP_BUNDLE="$HOME/Applications/Tuner.app"
        if [[ -d "$APP_BUNDLE" ]]; then
            rm -rf "$APP_BUNDLE"
            echo "Removed ${APP_BUNDLE}"
        fi
        if [[ "$PURGE" -eq 1 ]]; then
            for dir in \
                "$HOME/Library/Application Support/tuner" \
                "$HOME/Library/Caches/tuner"; do
                if [[ -d "$dir" ]]; then
                    rm -rf "$dir"
                    echo "Purged ${dir}"
                fi
            done
        fi
        ;;
    *)
        echo "Unsupported OS for uninstall.sh: ${OS}. Use uninstall.ps1 on Windows." >&2
        exit 1
        ;;
esac

echo "Tuner uninstalled."
