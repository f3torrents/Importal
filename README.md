<p align="center">
  <img src="docs/app-icon.png" width="120" alt="Importal logo">
</p>

<h1 align="center">Importal</h1>

<p align="center">
  <strong>Simple file importer for Linux photographers.</strong><br>
  Insert card, choose the keepers, import.
</p>

<p align="center">
  <a href="https://github.com/f3torrents/importal/actions/workflows/ci.yml"><img src="https://github.com/f3torrents/importal/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/f3torrents/importal/releases/latest"><img src="https://img.shields.io/github/v/release/f3torrents/importal" alt="Download Latest release"></a>
</p>

<p align="center">
  <img src="docs/gui.png" width="800" alt="Importal logo">
</p>

Importal is a focused photo and video importer for photographers. It does one job:
Select the files from a memory card, copy them to your defined
folder structure, and remember what has already been imported.

It is deliberately small and should feel at home on any potato.

Made with Deepseek, Rust and GTK4. [Rapid Photo Downloader](https://github.com/damonlynch/rapid-photo-downloader) is the main reference for this app.

## Features

- Remembers already imported files
- Detects and scans mounted removable media
- Option to ignore JPGs when paired with a RAW file
- Filename and subfolder templates
- Lightroom (`.xmp`) and darktable (`.NEF.xmp`) sidecar handling

## Download

Grab the latest Linux x86_64 AppImage from
[GitHub Releases](https://github.com/f3torrents/importal/releases/latest):

If FUSE is unavailable:

```bash
APPIMAGE_EXTRACT_AND_RUN=1 ./Importal-*-x86_64.AppImage
```

## Platform support

Linux AppImage only. A Windows port is possible but for the time being I have no plans for it.

## Build from source

Importal needs a Rust toolchain (stable, 1.85 or newer). The CLI alone has no
GTK requirement:

```bash
cargo build -p import-cli
cargo test -p import-core
cargo run -p import-cli -- --help
```

For the desktop GUI, install GTK4 and libadwaita development packages:

```bash
# Fedora
sudo dnf install gtk4-devel libadwaita-devel ffmpeg

# Debian / Ubuntu
sudo apt install libgtk-4-dev libadwaita-1-dev ffmpeg

cargo run -p import-gui
```

The optional `gexiv2` feature enables fast embedded RAW preview extraction:

```bash
# Fedora
sudo dnf install libgexiv2-devel exiv2-devel

# Debian / Ubuntu
sudo apt install libgexiv2-dev libexiv2-dev

cargo run -p import-gui --features gexiv2
```

Without `gexiv2`, RAW files fall back to a category icon. Release AppImages are
built with `gexiv2` enabled.

To build an AppImage locally, see
[packaging/rust/README.md](packaging/rust/README.md).

## License

GPL-3.0-or-later, matching the upstream reference application. See
[LICENSE](LICENSE).
>
> **Name note:** *Importal* is a personal working name. There is an existing
> trade-compliance product with the same name; this project is not affiliated
> with it. But it sounds awesome.
