# Changelog

All notable changes to Importal are documented here.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

Importal uses a three-part version with a single-digit patch component:
`0.2.0` … `0.2.9`, then `0.3.0`. This avoids versions like `0.1.10`.

## [0.2.8] - 2026-12-09

### Performance

- The file list is shown immediately after filesystem discovery; metadata
  extraction and capture-date sorting continue in the background.
- Added a persistent metadata cache keyed by path, size and modification time.
  Re-scanning an unchanged 948-file card dropped from about 11.6 seconds to
  about 0.008 seconds for metadata.
- Metadata cache progress is saved periodically so closing the app during a
  long first scan does not discard all work.
- Thumbnail generation now requests only the visible viewport instead of
  almost the entire card (14 thumbnails instead of 934 on the test card).
- Fast scrolling now derives the thumbnail range from the actual scrollbar
  position, so end-of-list thumbnails load correctly.

### Fixed

- Fixed a stale grid/list builder race that could leave the collection view
  empty after repeated scans.
- Preview scans reuse cached metadata, avoiding unnecessary unrotated
  thumbnail generation before the final metadata pass.

## [0.2.7] - 2026-12-02

### Changed

- Renamed the “Open preferences” shortcut entry to “Preferences”.

### Fixed

- Import completion summaries no longer open with their text shown as
  selected.

## [0.2.6] - 2026-12-02

### Changed

- Preferences now move long explanations into tooltips and add tooltips to the
  Error handling choices.
- The backup conflict choices have their own separated section for clearer
  spacing.

### Fixed

- Accent color now applies to combo boxes, radio choices and other
  theme-derived widgets.

## [0.2.5] - 2026-12-01

### Fixed

- Thumbnails now apply EXIF orientation, so portrait photos are shown upright.
  Existing thumbnails are invalidated once so previously cached unrotated
  previews are regenerated.

## [0.2.4] - 2026-12-01

### Changed

- Photo ordering now uses embedded capture time when available, falling back to
  file modification time. RAW and paired JPEG files are grouped under the same
  timestamp so they stay adjacent in the grid.
- The GUI now watches the source directory handles and automatically rescans
  when files are created, deleted, moved or renamed.

### Fixed

- Files deleted from a memory card while Importal is open disappear after the
  automatic rescan instead of remaining importable.

## [0.2.3] - 2026-12-01

### Fixed

- Changing “Ignore JPEGs with a RAW counterpart” now rescans the current
  source, so already-loaded previews and the import list update immediately
  instead of waiting for the next manual scan.

## [0.2.2] - 2026-11-30

### Fixed

- The AppImage now bundles the Adwaita icon theme, so toolbar, density and
  folder icons no longer disappear on distributions that do not ship it.
- The header logo is now a symbolic icon and follows the configured accent
  color.
- The scrollbar active state now uses the configured accent color instead of
  the desktop theme's default blue.

## [0.2.1] - 2026-11-29

### Fixed

- AppImage builds now enforce an Ubuntu 24.04 / glibc 2.39 baseline. The
  previous local build bundled Fedora 45 libraries requiring GLIBC_2.43/2.44,
  which prevented startup on Debian 13 (glibc 2.41).
- Added a glibc compatibility check that fails packaging if bundled ELF files
  require a newer baseline.

## [0.2.0] - 2026-11-28

### Changed

- Expanded the README with the focused use case, design goals, platform
  support, reference application and fresh screenshots.
- Documented the single-digit patch versioning rule.

### Fixed

- Thumbnail requests now derive the grid row height from the actual scroll
  range instead of fixed per-density estimates. The old estimate drifted on
  compact layouts, so halfway down large collections the requested rows fell
  below the visible area and at the very bottom the request range became empty.
- Stuck thumbnail entries expire and visible thumbnails retry automatically;
  unsupported previews are remembered while transient read/decode errors are
  not.
- RAW preview extraction is serialized across thumbnail workers to avoid
  GExiv2 concurrency stalls.

## [0.1.9] - 2026-11-28

### Fixed

- Thumbnail loading in large RAW collections no longer stalls after fast
  scrolling or when scrolling back up. Visible rows are requested first, four
  workers generate RAW previews in parallel, slow video extraction is capped at
  two seconds, and the queue is released after a short deadline while late
  results still replace the correct cards.

## [0.1.8] - 2026-11-28

### Added

- Version tooltip on the header logo.

### Changed

- The sidebar version label is aligned to the bottom of the sidebar.
- Grid and list population uses larger batches and disables scrolling while
  initial cards are inserted, preventing the scrollbar from drifting on large
  collections.
- Thumbnail work is coalesced into one active worker; stale workers are
  cancelled so fast scrolling prioritizes the current view.

### Fixed

- Thumbnail loading inconsistency while scrolling large RAW collections.

## [0.1.7] - 2026-11-28

### Added

- GitHub CI, tagged AppImage releases, issue/PR templates, contributing,
  security, code-of-conduct and changelog files.

### Changed

- Removed the Display preferences page; thumbnail density remains available
  from the media-header slider.
- The media area now extends to the right window edge, with header controls
  keeping their end padding and the scrollbar at the edge.

### Fixed

- Thumbnail loading during fast scrolling is more reliable: visible ranges
  include a row cushion, layout changes trigger requests, populated views
  request thumbnails, and stale pending/path state is cleared on rescans.

## [0.1.6] - 2026-11-28

### Changed

- Enlarged the header logo and centered the Select all / Deselect controls
  between the media heading and the density/view/stat controls.
- Removed unused core helpers and the always-hidden status-bar/status-message
  plumbing; diagnostics now go to stderr.

## [0.1.5] - 2026-11-28

### Added

- Custom accent color picker in Preferences → Appearance, persisted as a hex
  value and applied live with derived hover/active shades.
- Header logo and text-based Select all / Deselect buttons.
- Grey, selectable subfolder preview paths.

### Changed

- Updated preferences page styling and tab titles.

## [0.1.4] - 2026-11-28

### Changed

- Added extra vertical spacing between multi-section preference groups.

## [0.1.3] - 2026-11-28

### Changed

- Reviewed preference separators; unsupported standalone separators were
  removed in favor of Adwaita group spacing.

## [0.1.2] - 2026-11-28

### Changed

- Made the sidebar compactable and removed the inset dark-panel look by moving
  its background to the full-height scroller.
- Polished preferences grouping, descriptions and labels.

### Fixed

- Long device labels and paths no longer force the sidebar wide.

## [0.1.1] - 2026-11-28

### Fixed

- Grid columns reflow correctly when resizing the window, removing the clipped
  header controls and the empty right-side gap.

## [0.1.0] - 2026-11-25

### Added

- Initial importal core, CLI, GTK4/libadwaita desktop interface, thumbnail
  cache, removable-media scanning, naming/copy pipeline, import history and
  AppImage packaging.
