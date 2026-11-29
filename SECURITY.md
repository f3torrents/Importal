# Security Policy

## Supported versions

Security fixes are provided for the latest 0.1.x release. Pre-release or
locally modified builds may not receive backports.

## Reporting a vulnerability

Please report vulnerabilities privately through GitHub Security Advisories:

<https://github.com/f3torrents/importal/security/advisories/new>

Do **not** open a public issue for a vulnerability. Include:

- the affected version and how it was installed;
- a description of the impact;
- reproduction steps or a minimal proof of concept;
- any suggested mitigation.

Please avoid attaching personal photos, private filenames or full filesystem
paths. Synthetic media and redacted logs are sufficient.

## Scope

Importal is a local desktop application that reads removable media and copies
selected files to user-chosen destinations. Security-relevant areas include:

- path handling and filename/subfolder template sanitization;
- copying, backup, verification and rollback behavior;
- parsing of media files, XMP sidecars and embedded metadata;
- subprocesses used for optional ExifTool, `ffmpeg`, mount/eject and thumbnail
  generation;
- reference of untrusted files through the GTK4 interface.

General bugs, UI problems and feature requests belong in the public issue
tracker instead.
