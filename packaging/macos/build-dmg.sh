#!/usr/bin/env bash
# Builds a universal Tuner.app and a disk image to drag it to Applications from, into
# dist/. Needs both Apple Rust targets.
#
# Set MACOS_SIGN_IDENTITY to a "Developer ID Application" certificate to sign the app
# properly. Without it the app is only signed ad hoc, and macOS asks people to confirm
# the first start under System Settings > Privacy & Security.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

VERSION="$(sed -nE 's/^version *= *"([^"]+)"/\1/p' Cargo.toml | head -n1)"
export TUNER_PACKAGED=1 MACOSX_DEPLOYMENT_TARGET=11.0
export TUNER_BUILD_VERSION="${TUNER_BUILD_VERSION:-$VERSION}"

for target in aarch64-apple-darwin x86_64-apple-darwin; do
    cargo build --release --locked --target "$target"
done

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
APP="$STAGE/dmg/Tuner.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$STAGE/Tuner.iconset" dist

lipo -create -output "$APP/Contents/MacOS/tuner" \
    target/aarch64-apple-darwin/release/tuner target/x86_64-apple-darwin/release/tuner

for size in 16 32 128 256 512; do
    sips -z "$size" "$size" assets/logo.png --out "$STAGE/Tuner.iconset/icon_${size}x${size}.png" >/dev/null
    sips -z $((size * 2)) $((size * 2)) assets/logo.png --out "$STAGE/Tuner.iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$STAGE/Tuner.iconset" -o "$APP/Contents/Resources/Tuner.icns"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>Tuner</string>
    <key>CFBundleDisplayName</key><string>Tuner</string>
    <key>CFBundleIdentifier</key><string>dev.tuner.player</string>
    <key>CFBundleExecutable</key><string>tuner</string>
    <key>CFBundleIconFile</key><string>Tuner</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>${VERSION}</string>
    <key>CFBundleVersion</key><string>${VERSION}</string>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>LSApplicationCategoryType</key><string>public.app-category.music</string>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

if [[ -n "${MACOS_SIGN_IDENTITY:-}" ]]; then
    codesign --force --options runtime --timestamp --sign "$MACOS_SIGN_IDENTITY" "$APP"
else
    # Apple silicon refuses to run apps without any signature.
    codesign --force --sign - "$APP"
fi

ln -s /Applications "$STAGE/dmg/Applications"
hdiutil create -volname "Tuner" -srcfolder "$STAGE/dmg" -fs HFS+ -format UDZO -ov \
    "dist/Tuner-${VERSION}-macos-universal.dmg"
