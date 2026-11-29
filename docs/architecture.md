# Architecture

## Principle

The core library must be usable without a GUI. The CLI is the first consumer;
the GTK4 frontend will be the second. This keeps scanning, metadata, naming,
copying, and backup testable and avoids coupling business rules to a toolkit.

## Workspace

```text
crates/core/   import-core
crates/cli/    import-cli  -> binary `importal`
crates/gui/    import-gui  -> binary `importal-gui`
```

Planned later:

```text
crates/devices/  removable-media integration (currently GIO in the GUI)
```

Crate names are functional rather than branded, so a product rename does not
require reference updates across the workspace.

## Modules

| Module | Responsibility |
|---|---|
| `branding` | Product name, slug, app id, binary name, version |
| `config` | TOML configuration below the XDG config directory |
| `fileformats` | Extension classification and default ignore lists |
| `metadata` | GExiv2 reader plus ExifTool fallback |
| `naming` | Filename/subfolder templates, sanitization, sequence numbers |
| `copy` | Atomic copies, verification, backups and XMP sidecars |
| `state` | SQLite history, BLAKE3 duplicate detection and source tracking |
| `thumbnail` | Cached image/RAW/video thumbnail generation |
| `xmp` | Case-insensitive Lightroom/darktable XMP discovery |
| `scan` | Walk sources, pair media with XMP, apply JPEG filtering |

## Desktop GUI

`crates/gui` is a GTK4/libadwaita binary that depends only on `import-core`.
Scanning and importing run on worker threads; results return to the main loop.
The CLI and GUI share the same naming, copy, metadata and state code.

## Scan pipeline

1. Walk the source, skipping configured directory names.
2. Group media files by directory.
3. Build a case-insensitive file index and a set of RAW stems per directory.
4. For each photo/video:
   - classify the extension;
   - optionally skip JPEGs paired with a RAW;
   - read size/modification time;
   - read embedded metadata when enabled;
   - find a Lightroom or darktable XMP sidecar;
   - record the result.
5. Return a `ScanReport` suitable for human or JSON output.

## Completed milestones

1. **Local scan** — filesystem/mounted-card walking, media classification,
   RAW/JPEG filtering, XMP sidecars.
2. **Metadata layer** — optional GExiv2 fast path plus ExifTool fallback for
   photos and videos.
3. **Naming engine** — template rendering, date/camera/sequence tokens,
   sanitization, collision numbering and a dry-run preview.
4. **Copy/backup** — atomic copies, size verification, XMP handling, collision
   resolution and optional backup destinations.
5. **Import state** — SQLite history, BLAKE3 content identity, duplicate
   prevention and source/destination tracking.
6. **Import safety** — checksum/size verification, source-change detection,
   rollback on partial failure and live progress events.
7. **Desktop GUI** — GTK4/libadwaita shell with source/destination panes,
   scanning, media list, import and history count.
8. **Thumbnails** — cached JPEG/PNG/TIFF, embedded RAW previews and ffmpeg video
   frames in the GUI.
9. **Removable-media support** — GIO volume detection and mounted-card scans.
10. **Preferences GUI** — destinations, backups, naming templates, extension
    casing and import behavior.
11. **Packaging** — GTK4 AppImage, local installer, desktop entry and icon.

## Next milestones

1. **Media polish** — reliable SSD detection, ejection controls and mount
   change handling.
2. **Preferences polish** — duplicate policy, theme selection, template preview
   and validation.
3. **Deduplicate XMP handling** — include XMP content in duplicate identity and
   add checksum verification for sidecars.
4. **Release hardening** — code signing, AppImage update metadata and broader
   distro testing.

## Dependencies policy

System C libraries are acceptable where they provide the mature implementation:
GExiv2/Exiv2 for RAW previews, GStreamer/libmediainfo and UDisks2.

GExiv2 is behind the optional `gexiv2` feature so the workspace remains
buildable without development headers. ExifTool is the fallback and the default
when that feature is disabled. The core should not spawn `exiftool` for every
file when a library call is available; subprocess fallback is for formats the
libraries cannot read.
