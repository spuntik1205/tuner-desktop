#!/usr/bin/env bash
set -euo pipefail

REPO_URL="${TUNER_REPO_URL:-https://github.com/spuntik1205/tuner-desktop.git}"
TARGET_TAG=""

while [[ $# -gt 0 ]]; do
    case "$1" in
        --tag)
            TARGET_TAG="${2:?Missing value for --tag}"
            shift 2
            ;;
        -h|--help)
            cat <<EOF
Usage: ./update.sh [--tag <tag>]

Fetches the latest Tuner source from GitHub, builds in release mode,
and reinstalls via install.sh while reporting progress.
EOF
            exit 0
            ;;
        *)
            echo "Unknown option: $1" >&2
            exit 1
            ;;
    esac
done

progress() {
    echo "TUNER_PROGRESS:$1:$2"
}

progress 5 "Preparing update workspace..."

# True when switching versions in checkout $1 cannot lose work: no uncommitted
# changes to tracked files (Cargo.lock is rewritten by builds, so it is ignored).
is_clean_checkout() {
    local changes
    changes="$(git -C "$1" status --porcelain --untracked-files=no -- . ':(exclude)Cargo.lock')" || return 1
    [[ -z "$changes" ]]
}

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
if [[ -d "${SCRIPT_DIR}/.git" && -f "${SCRIPT_DIR}/install.sh" ]] && is_clean_checkout "$SCRIPT_DIR"; then
    SRC_DIR="$SCRIPT_DIR"
else
    if [[ "$(uname -s)" == "Darwin" ]]; then
        SRC_DIR="$HOME/Library/Caches/tuner/src"
    else
        SRC_DIR="${XDG_CACHE_HOME:-$HOME/.cache}/tuner/src"
    fi
fi

if [[ ! -d "${SRC_DIR}/.git" ]]; then
    progress 15 "Cloning Tuner repository..."
    mkdir -p "$(dirname "$SRC_DIR")"
    rm -rf "$SRC_DIR"
    git clone "$REPO_URL" "$SRC_DIR"
fi

cd "$SRC_DIR"
progress 25 "Fetching latest changes from GitHub..."
git fetch --tags origin

if [[ -n "$TARGET_TAG" ]]; then
    if git rev-parse "refs/tags/${TARGET_TAG}" >/dev/null 2>&1; then
        progress 35 "Checking out ${TARGET_TAG}..."
        git checkout -f "refs/tags/${TARGET_TAG}"
    else
        progress 35 "Pulling latest main..."
        git checkout -f main
        git pull --ff-only origin main
    fi
else
    progress 35 "Pulling latest main..."
    git checkout -f main
    git pull --ff-only origin main
fi

progress 45 "Building & installing Tuner..."
chmod +x ./install.sh
./install.sh

progress 100 "Update installed! Restart Tuner to apply."
