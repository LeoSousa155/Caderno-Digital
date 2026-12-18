#!/usr/bin/env bash
# Builds a macOS .pkg installer for Caderno Digital.
# Usage: build_pkg.sh <version> <binary> <output.pkg>
set -euo pipefail

if [ "$#" -ne 3 ]; then
    echo "Usage: $0 <version> <binary> <output.pkg>" >&2
    exit 1
fi

VERSION="${1#v}"
BINARY="$2"
OUTPUT="$3"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

if [ ! -f "$BINARY" ]; then
    echo "Binary not found: $BINARY" >&2
    exit 1
fi

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

ROOT="$STAGE/root"
APP="$ROOT/Applications/Caderno Digital.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

install -m 0755 "$BINARY" "$APP/Contents/MacOS/CadernoDigital"
sed "s/__VERSION__/${VERSION}/g" "$SCRIPT_DIR/Info.plist" > "$APP/Contents/Info.plist"

ICON_SOURCE="$REPO_ROOT/crates/app_ui/assets/icon.png"
if [ -f "$ICON_SOURCE" ] && command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1; then
    ICONSET="$STAGE/AppIcon.iconset"
    mkdir -p "$ICONSET"
    for size in 16 32 128 256 512; do
        sips -z "$size" "$size" "$ICON_SOURCE" --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
        sips -z "$((size * 2))" "$((size * 2))" "$ICON_SOURCE" --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
    done
    iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns"
fi

if command -v codesign >/dev/null 2>&1; then
    codesign --force --deep --sign - "$APP" >/dev/null 2>&1 || true
fi

install -m 0755 "$SCRIPT_DIR/uninstall.command" \
    "$ROOT/Applications/Desinstalar Caderno Digital.command"
chmod +x "$ROOT/Applications/Desinstalar Caderno Digital.command"

mkdir -p "$(dirname "$OUTPUT")"
pkgbuild \
    --root "$ROOT" \
    --identifier com.cadernodigital.app \
    --version "$VERSION" \
    --install-location / \
    "$OUTPUT"

echo "Built $OUTPUT"
