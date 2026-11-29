# Naming templates

Filenames and subfolders are generated from templates. The extension is
appended automatically, so templates normally describe only the filename stem.

## Default

```toml
[naming]
filename_template = "{name}"
subfolder_template = "{date:%Y}/{date:%Y%m%d}"
extension_case = "original"
sequence_start = 1
sequence_padding = 4
```

This preserves the original filename and creates a `year/YYYYMMDD` subfolder.

## Preview

```bash
importal name /media/card \
  --filename-template '{date:%Y%m%d}_{name}' \
  --subfolder-template '{date:%Y}/{date:%Y%m%d}'

importal name /media/card --json
```

Nothing is copied. `name` only scans and reports the paths that would be used.

## Tokens

| Token | Meaning |
|---|---|
| `{name}` | Original filename without extension |
| `{ext}` | Original extension without the leading dot |
| `{date}` | Capture date, falling back to the file modification time |
| `{date:%Y-%m-%d}` | Capture date with a `strftime` format |
| `{today}` | Current local date |
| `{today:%Y}` | Current local year |
| `{yesterday}` | Local date one day ago |
| `{seq}` | Sequence number, padded with `sequence_padding` |
| `{seq:04}` | Sequence number padded to four digits |
| `{image_number}` | Trailing digits in the original filename |
| `{image_number:4}` | Last four trailing digits |
| `{camera_make}` | Camera manufacturer |
| `{camera_model}` | Camera model |
| `{camera_model_short}` | Model with a leading manufacturer name removed |
| `{month}` | Full month name, e.g. January |
| `{month_short}` | Abbreviated month name, e.g. Jan |
| `{lens}` | Lens model |
| `{iso}` | ISO value |
| `{aperture}` | Aperture, e.g. `2.8` |
| `{focal_length}` | Focal length in millimetres, rounded |
| `{exposure_time}` | `200` for 1/200 s, or `2.5s` for long exposures |
| `{width}` | Pixel width |
| `{height}` | Pixel height |

Examples:

```text
{date:%Y%m%d}_{name}            20260912_IMG_1000
{date:%Y}_{camera_model_short}  2026_Z 7
{seq:04}_{name}                 0001_IMG_1000
{date:%Y%m%d}_{seq:3}           20260912_001
```

Literal braces are escaped as `{{` and `}}`.

## Sanitization

- `/`, `\`, `:`, `*`, `?`, `"`, `<`, `>`, `|`, NUL and line breaks are removed.
- Leading and trailing whitespace is trimmed.
- Empty filename components are rejected.
- Subfolder components named `.` are skipped; `..` is rejected.
- An absolute-looking subfolder template is treated as relative; the resulting
  path is always below the chosen destination.

## Sequences and collisions

`sequence_start` controls the first number. The generator increments once per
successfully named file.

The copy pipeline inserts `_1`, `_2`, … before the extension when the target
already exists, checking the primary destination, XMP sidecar and backup
destination together before copying.

## Not yet implemented

- Job-code tokens
- Download-time tokens
- Per-token uppercase/lowercase filters (only `extension_case` is configurable)
- Month names are English-language (`January`, `February`, …)
- Full parity with the Python preference-list editor
