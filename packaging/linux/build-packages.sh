#!/usr/bin/env bash
# Builds the .deb, .rpm and Arch packages into dist/. Needs nfpm (https://nfpm.goreleaser.com)
# and ImageMagick. Build on the oldest distribution to support (Ubuntu 22.04), since the
# binary needs at least the glibc version it was built with.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

VERSION="$(sed -nE 's/^version *= *"([^"]+)"/\1/p' Cargo.toml | head -n1)"
export VERSION TUNER_PACKAGED=1
export TUNER_BUILD_VERSION="${TUNER_BUILD_VERSION:-$VERSION}"

cargo build --release --locked --features bundled-tls
mkdir -p dist target/package
convert assets/logo.png -resize 256x256 target/package/tuner.png

for pair in deb:deb rpm:rpm archlinux:pkg.tar.zst; do
    nfpm package --config packaging/linux/nfpm.yaml --packager "${pair%%:*}" \
        --target "dist/Tuner-${VERSION}-linux-x64.${pair#*:}"
done
