#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Build a self-contained GTK4 AppImage using linuxdeploy and its GTK plugin.
# Requirements: cargo, pkg-config, GTK4/libadwaita development files,
# patchelf, curl, and a working C toolchain.

set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
WORK=${WORK_DIR:-$ROOT/packaging/rust/.work}
TOOLS=${TOOLS_DIR:-$ROOT/packaging/rust/.tools}
APPDIR=$WORK/AppDir
FEATURES=${FEATURES:-"gexiv2"}
mkdir -p "$WORK" "$TOOLS"

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)
VERSION=${VERSION:-0.2.0}
PRODUCT_NAME=$(sed -n 's/^pub const PRODUCT_NAME: &str = "\(.*\)";/\1/p' \
    "$ROOT/crates/core/src/branding.rs" | head -1)
PRODUCT_NAME=${PRODUCT_NAME:-Importal}
PRODUCT_NAME=${PRODUCT_NAME// /_}

if ! command -v patchelf >/dev/null 2>&1; then
    printf 'patchelf is required (install it with your package manager).\n' >&2
    exit 1
fi

download() {
    local url=$1 output=$2
    if [[ ! -x "$output" ]]; then
        printf 'Downloading %s\n' "$url"
        curl -L --fail --silent --show-error -o "$output" "$url"
        chmod +x "$output"
    fi
}

download \
    https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/linuxdeploy-x86_64.AppImage \
    "$TOOLS/linuxdeploy-x86_64.AppImage"
download \
    https://raw.githubusercontent.com/linuxdeploy/linuxdeploy-plugin-gtk/master/linuxdeploy-plugin-gtk.sh \
    "$TOOLS/linuxdeploy-plugin-gtk.sh"
download \
    https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage \
    "$TOOLS/appimagetool-x86_64.AppImage"

build_args=(--release -p import-gui -p import-cli)
if [[ -n "$FEATURES" ]]; then
    build_args+=(--features "$FEATURES")
fi
# Allow a build-time sysroot for development headers, but deploy against the
# host prefix so the GTK plugin finds schemas and icons.
BUILD_SYSROOT=${PKG_CONFIG_SYSROOT_DIR:-}
if [[ -n "$BUILD_SYSROOT" ]]; then
    export PKG_CONFIG_SYSROOT_DIR="$BUILD_SYSROOT"
fi
cargo build "${build_args[@]}"
unset PKG_CONFIG_SYSROOT_DIR

rm -rf "$APPDIR"
install -Dm755 "$ROOT/target/release/importal-gui" "$APPDIR/usr/bin/importal-gui"
install -Dm755 "$ROOT/target/release/importal" "$APPDIR/usr/bin/importal"
install -Dm644 "$ROOT/packaging/io.github.importal.Importal.desktop.in" \
    "$APPDIR/usr/share/applications/io.github.importal.Importal.desktop"
install -Dm644 "$ROOT/packaging/importal.svg" \
    "$APPDIR/usr/share/icons/hicolor/scalable/apps/importal.svg"
cp "$APPDIR/usr/share/applications/io.github.importal.Importal.desktop" \
    "$APPDIR/io.github.importal.Importal.desktop"
cp "$ROOT/packaging/importal.svg" "$APPDIR/importal.svg"

export PATH="$TOOLS:$PATH"
export LINUXDEPLOY="$TOOLS/linuxdeploy-x86_64.AppImage"
export DEPLOY_GTK_VERSION=4
export APPIMAGE_EXTRACT_AND_RUN=1

# The GTK plugin looks up GTK at its pkg-config prefix. Do not use a sysroot
# here unless the matching share/glib-2.0/schemas and icons are also present.
"$LINUXDEPLOY" --appdir "$APPDIR" --plugin gtk \
    --desktop-file "$APPDIR/io.github.importal.Importal.desktop" \
    --icon-file "$APPDIR/importal.svg"

OUTPUT=$ROOT/packaging/rust/$PRODUCT_NAME-$VERSION-x86_64.AppImage
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$TOOLS/appimagetool-x86_64.AppImage" \
    "$APPDIR" "$OUTPUT"

printf 'Built %s\n' "$OUTPUT"
