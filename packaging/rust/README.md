# Rust desktop packaging

This directory contains the distribution path for the Rust GUI.

## AppImage

The tested artifact is:

```text
packaging/rust/Importal-0.2.0-x86_64.AppImage
```

It bundles the GTK4/libadwaita stack, libgexiv2 and the Rust binaries with
`linuxdeploy` and its GTK plugin.

SHA-256:

```text
51197d5df50124687cccdc8e2f06c3cd6b4e6e7901e8f0e3f644fdde15781e01
```

### Build

Requirements:

- Rust stable and a C toolchain
- GTK 4.12+ development files
- libadwaita 1.4+ development files
- libgexiv2/libexiv2 development files for the `gexiv2` feature
- `patchelf`
- `curl`

Fedora:

```bash
sudo dnf install gtk4-devel libadwaita-devel libgexiv2-devel \
                 exiv2-devel patchelf curl
```

Debian/Ubuntu:

```bash
sudo apt install libgtk-4-dev libadwaita-1-dev libgexiv2-dev \
                 libexiv2-dev patchelf curl
```

Build:

```bash
FEATURES="gexiv2" ./packaging/rust/build-appimage.sh
```

The script downloads `linuxdeploy`, `linuxdeploy-plugin-gtk` and
`appimagetool` into `packaging/rust/.tools` and places intermediate files in
`packaging/rust/.work`.

Set `FEATURES=""` to build without the optional GExiv2 RAW-preview path.

### Run

```bash
chmod +x packaging/rust/Importal-0.2.0-x86_64.AppImage
./packaging/rust/Importal-0.2.0-x86_64.AppImage
```

In environments without FUSE:

```bash
APPIMAGE_EXTRACT_AND_RUN=1 packaging/rust/Importal-0.2.0-x86_64.AppImage
```

### Packaging notes

- The desktop entry uses the canonical application id
  `io.github.importal.Importal`, `Exec=importal-gui` and
  `StartupWMClass=importal-gui`.
- Mounted removable media must be readable by the user.
- Video thumbnails use the host `ffmpeg` binary; install ffmpeg to see them.
- The AppImage was smoke-tested on the build host with
  `APPIMAGE_EXTRACT_AND_RUN=1`; it launched and remained running.
- The AppImage is not signed and has no update metadata.

## Local install

Build the release binaries, then install to `$HOME/.local`:

```bash
cargo build --release -p import-gui -p import-cli --features "gexiv2"
./packaging/rust/install.sh
```

Override the prefix:

```bash
PREFIX=/usr/local ./packaging/rust/install.sh
```

The installer places:

```text
$PREFIX/bin/importal
$PREFIX/bin/importal-gui
$PREFIX/share/applications/io.github.importal.Importal.desktop
$PREFIX/share/icons/hicolor/scalable/apps/importal.svg
```
