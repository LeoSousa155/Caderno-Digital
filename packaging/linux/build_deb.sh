#!/usr/bin/env bash
# Builds a Debian/Ubuntu .deb package for Caderno Digital.
# Usage: build_deb.sh <version> <deb-arch> <binary> <output.deb>
set -euo pipefail

if [ "$#" -ne 4 ]; then
    echo "Usage: $0 <version> <deb-arch> <binary> <output.deb>" >&2
    exit 1
fi

VERSION="${1#v}"
DEB_ARCH="$2"
BINARY="$3"
OUTPUT="$4"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

if [ ! -f "$BINARY" ]; then
    echo "Binary not found: $BINARY" >&2
    exit 1
fi

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

PKG_DIR="$STAGE/caderno-digital_${VERSION}_${DEB_ARCH}"
mkdir -p \
    "$PKG_DIR/DEBIAN" \
    "$PKG_DIR/usr/bin" \
    "$PKG_DIR/usr/share/applications" \
    "$PKG_DIR/usr/share/icons/hicolor/256x256/apps" \
    "$PKG_DIR/usr/share/doc/caderno-digital"

install -m 0755 "$BINARY" "$PKG_DIR/usr/bin/caderno-digital"
install -m 0755 "$SCRIPT_DIR/caderno-digital-uninstall" "$PKG_DIR/usr/bin/caderno-digital-uninstall"
install -m 0644 "$SCRIPT_DIR/caderno-digital.desktop" \
    "$PKG_DIR/usr/share/applications/caderno-digital.desktop"

ICON_PATH="$REPO_ROOT/crates/app_ui/assets/icon.png"
if [ -f "$ICON_PATH" ]; then
    install -m 0644 "$ICON_PATH" \
        "$PKG_DIR/usr/share/icons/hicolor/256x256/apps/caderno-digital.png"
fi

if [ -f "$REPO_ROOT/README.md" ]; then
    install -m 0644 "$REPO_ROOT/README.md" \
        "$PKG_DIR/usr/share/doc/caderno-digital/README.md"
fi

INSTALLED_SIZE="$(du -sk "$PKG_DIR" | awk '{print $1}')"

cat > "$PKG_DIR/DEBIAN/control" <<EOF
Package: caderno-digital
Version: ${VERSION}
Section: graphics
Priority: optional
Architecture: ${DEB_ARCH}
Installed-Size: ${INSTALLED_SIZE}
Depends: libc6, libgtk-3-0 | libgtk-3-0t64
Maintainer: Leonardo Sousa <leonardodavid.dev@gmail.com>
Description: Digital notebooks with a realistic physical notebook feel
 Caderno Digital is a cross-platform desktop application for digital
 notebooks, written in Rust, with an MVVM architecture and mixed
 handwriting support.
EOF

mkdir -p "$(dirname "$OUTPUT")"
dpkg-deb --build --root-owner-group "$PKG_DIR" "$OUTPUT"
echo "Built $OUTPUT"
