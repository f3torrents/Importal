#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Install Importal from the local release build into ~/.local (or $PREFIX).
# Build first with:
#   cargo build --release -p import-gui -p import-cli --features "gexiv2"

set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
PREFIX=${PREFIX:-$HOME/.local}
BINDIR=${BINDIR:-$PREFIX/bin}
APPDIR=${APPDIR:-$PREFIX/share/applications}
ICONDIR=${ICONDIR:-$PREFIX/share/icons/hicolor/scalable/apps}

for binary in importal importal-gui; do
    if [[ ! -x "$ROOT/target/release/$binary" ]]; then
        printf 'Missing %s; run the release build first.\n' "$binary" >&2
        exit 1
    fi
done

install -d "$BINDIR" "$APPDIR" "$ICONDIR"
install -m 0755 "$ROOT/target/release/importal" "$BINDIR/importal"
install -m 0755 "$ROOT/target/release/importal-gui" "$BINDIR/importal-gui"
install -m 0644 "$ROOT/packaging/io.github.importal.Importal.desktop.in" \
    "$APPDIR/io.github.importal.Importal.desktop"
install -m 0644 "$ROOT/packaging/importal.svg" "$ICONDIR/importal.svg"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APPDIR" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "$PREFIX/share/icons/hicolor" >/dev/null 2>&1 || true
fi

printf 'Installed Importal to %s\n' "$PREFIX"
printf 'Launch with: importal-gui\n'
