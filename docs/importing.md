# Importing, copying and backups

`importal import` scans a source, generates destination names, and copies
photos, videos and their XMP sidecars.

## Preview first

```bash
importal import /media/card \
  --photo-destination ~/Pictures \
  --video-destination ~/Videos \
  --dry-run
```

A dry run creates no directories and writes no files. It only prints the plan.

## Destinations

Photo and video destinations are separate. They can be supplied on the command
line or configured:

```toml
photo_destination = "/home/me/Pictures"
video_destination = "/home/me/Videos"
photo_backup_destination = "/home/me/Backup/Pictures"
video_backup_destination = "/home/me/Backup/Videos"
verify_copies = true
```

Command-line destinations override configuration values.

## Copy safety

Each file is copied to a temporary file in its destination directory, flushed,
verified (size, and checksum when available), and then renamed into place.

Current guarantees:

- The source is never modified.
- Existing destination files are not overwritten; `_1`, `_2`, … is appended.
- The primary destination, XMP sidecar and backup candidate are checked
  together so they keep the same basename.
- When history is enabled, the source BLAKE3 hash is also computed while the
  media file is copied and compared with the destination.
- The source size and modification time are checked again before commit, so a
  file that changes during the copy is rejected.
- If any file in one operation fails, files created by that operation are
  removed. This includes rolling back the primary when a backup copy fails.
- A failure is reported per file; the import continues with the remaining
  files.
- Progress is printed as each file succeeds, is skipped, or fails.
- `--no-verify` disables the post-copy size and checksum checks.

With history enabled, successful media copies show `[checksum verified]`.
Without history (`--no-state`), media copies use `[size verified]`.

Current limitations:

- XMP and backup XMP files are size-verified, not checksum-verified.
- Checksum verification is skipped when history is disabled or `--no-verify`
  is used.
- If writing the history record fails, the copied files remain on disk.
- File permissions, ownership and timestamps are not preserved yet.

## XMP sidecars

Sidecars keep the source naming convention:

| Source | Generated |
|---|---|
| `IMG_0001.xmp` + `IMG_0001.JPG` | `NEWNAME.xmp` |
| `IMG_0001.NEF.xmp` + `IMG_0001.NEF` | `NEWNAME.NEF.xmp` |

If the generated media name collides, the same suffix is used for the XMP file:
`NEWNAME_1.JPG` and `NEWNAME_1.xmp`.

## Backups

`--backup-photo` and `--backup-video` copy the same generated relative paths to
a separate backup root. The backup copy is verified with the same rules as the
primary copy.

If a backup destination equals the primary destination, it is skipped.

## Duplicate prevention and history

Each source file is hashed with BLAKE3 before copying. If the hash is already
in the import history, the file is skipped and the previous destination is
reported:

```text
skipped /media/card/IMG_0001.JPG (already imported to ~/Pictures/...)
```

This detects duplicates across different card mount paths and different source
folders, because identity is based on content rather than path.

History is stored in:

```text
$XDG_DATA_HOME/importal/importal.db
```

The database records source path, size, modification time, content hash, media
type, primary destination, backup destination and XMP destinations. Manually
marked “already imported” files are stored in the same database.

```bash
importal history
importal history --limit 50 --json
```

Options:

- `--no-state` disables history and duplicate detection for this run.
- `--allow-duplicates` copies and records content that was already imported.

Current limitations:

- Hashing reads the whole source before copying.
- Duplicate identity covers the media file, not its XMP sidecar.
- The database schema has no migration/version layer yet.
- A history write failure is reported after the file copy has completed.
