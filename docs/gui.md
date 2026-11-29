# Desktop GUI

The desktop frontend is built with GTK4 and libadwaita. It is intentionally
simpler than the original PyQt application: the focus is a clear source →
review → import workflow.

![Importal desktop interface](gui.png)

![Importal preferences](preferences.png)

## Layout

- **Header** — preferences gear, product name, subtitle and the primary Import
  action.
- **Sidebar** — removable-device source with folder chooser, read-only
  destination summary, removable-device picker and refresh button. Paths are
  edited only in Preferences → Destinations.
- **Media** — scanned photos and videos. Grid view is the default: large
  thumbnails, filename only, and a checkbox for import selection. A header
  toggle switches to list view. The icon-only density control opens a
  three-level slider, and the number of columns reflows when the window is
  resized.
- **Media header** — total photos/videos and the number currently marked for
  import.
- **Empty state** — guidance when no source has been scanned.

The app forces Adwaita dark and applies its own `#222222` window, sidebar and
card palette, so the KDE/GNOME host GTK theme does not change its appearance.
Accent colors are configurable separately.

## Workflow

1. Mount an SD card or USB SSD. It appears automatically under **Devices**;
   the first detected device is scanned automatically. Devices plugged in
   later are detected and scanned while the app is open.
2. Choose the photo and video destinations.
3. **Scan removable media** is available for a manual rescan. Scanning reads
   filenames and thumbnails only — no embedded metadata. Results are sorted
   newest first.
4. Grid view appears immediately; thumbnails stream in and cards show only the
   filename. Use the list toggle or the density slider for compact/normal/large
   cards.
5. Click a card to select it; Shift-click another card to highlight a range.
   Clicking any checkbox in the range applies that checked state to the whole
   selection. Right-click on the highlighted range for batch marking.
6. Right-click opens **Mark as already imported** and **Mark as not imported**.
   Marked files are dimmed, persisted in the SQLite state database, and
   excluded from imports.
7. Import. The Import button becomes a percentage progress bar while copying
   runs in a worker thread.
8. Use the header gear to edit destinations, backups, naming templates,
   extension casing, verification, JPEG pairing, symlinks, accent color and
   post-import ejection. Changes are saved when the preferences window closes.

Destination paths are edited only in Preferences → Destinations, where each
of the four path rows has a folder-picker button. The sidebar shows the
resulting photo/video paths as read-only text.

## Shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+A` | Highlight all photos and videos (does not change import checkboxes) |
| `Ctrl+D` | Clear the highlight (does not change import checkboxes) |
| `Ctrl+I` | Start import |
| `Ctrl+,` | Open preferences |
| `Ctrl+Q` | Quit |

## Build requirements

- GTK 4.12 or newer
- libadwaita 1.4 or newer
- Rust stable 1.85+
- ffmpeg for video thumbnails

Fedora:

```bash
sudo dnf install gtk4-devel libadwaita-devel ffmpeg
```

Debian / Ubuntu:

```bash
sudo apt install libgtk-4-dev libadwaita-1-dev ffmpeg
```

Run:

```bash
cargo run -p import-gui
```

For RAW previews, add `--features gexiv2`.

## Thumbnails

Thumbnails are generated on demand for the visible grid/list range as you
scroll, in background workers, and cached below
`$XDG_CACHE_HOME/importal/thumbnails`.

- JPEG, PNG and TIFF images are decoded with the Rust `image` crate.
- RAW files use their embedded thumbnail/preview when built with
  `--features gexiv2`; otherwise they fall back to a category icon.
- HEIF/HEIC support depends on the available image decoders and currently
  falls back to an icon.
- Cache identity includes the source path, size, modification time and
  thumbnail size.

## Removable media

The **Devices** section updates from the GIO volume monitor when SD cards and
USB SSDs are mounted or unmounted. Selecting a device fills the read-only
source path; **Scan removable media** starts the scan.

Fixed filesystem folders and cameras are not offered. Importal is intentionally
limited to mounted removable media.

## Photo subfolders

Preferences → Subfolders contains separate photo and video subfolder editors:

- Enable or disable subfolder generation independently.
- Choose presets such as Year / Date, Year / Month / Day, Date only,
  Year / Month, **Year / Month name**, **Year / Month name / Day**,
  Date and time, or Year / Compact date.
- `{month}` renders January, February, March… and `{month_short}` renders
  Jan, Feb, Mar….
- Select **Custom template** to enter tokens such as `{date:%Y}/{month}`.
- The live preview shows the destination path for a sample photo or video.
- The **Available variables** panel lists all supported tokens and their
  meanings.

The selected presets or custom templates are saved into the naming
configuration.

Videos have their own destination and their own subfolder pattern.

## Selection and already-imported marks

Use the checkbox on a grid card or list row to include a file. Click one item,
then Shift-click another to select the range. Right-click offers **Mark as
already imported** and **Mark as not imported**. Marked files are dimmed and
excluded from imports. The marks are stored in the SQLite state database and
survive restarts.

## Appearance

The theme is forced to dark Adwaita with preset accent color swatches plus a
custom color picker. Thumbnail density is available from the icon-only density
slider in the media header. The preferences window is a resizable standalone
window.

## Current limitations

- Import selection itself is not persisted; “already imported” marks are.
- Source ejection is only available automatically after import; there is no
  separate eject button.
- Preferences do not expose duplicate policy.
- Progress is shown as a percentage on the Import button; core live events are
  wired into that progress display.
- The AppImage is unsigned and has no update metadata.

Debug builds include test hooks (`IMPORTAL_SOURCE`, `IMPORTAL_AUTO_SCAN`,
`IMPORTAL_AUTO_IMPORT`, `IMPORTAL_GRID`, `IMPORTAL_OPEN_PREFERENCES`) used to
capture screenshots and exercise the workflow. They are compiled out of release
builds.
