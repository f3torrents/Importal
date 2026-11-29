// SPDX-FileCopyrightText: 2026 Importal contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Photo and video file-extension classification.

use std::path::Path;

use serde::Serialize;

/// Camera RAW extensions.
pub const RAW_EXTENSIONS: &[&str] = &[
    "3fr", "arw", "cr2", "cr3", "crw", "dcr", "dng", "fff", "iiq", "mef", "mos", "mrw", "nef",
    "nrw", "orf", "ori", "pef", "raf", "raw", "rw2", "sr2", "srw", "x3f",
];

/// JPEG extensions.
pub const JPEG_EXTENSIONS: &[&str] = &["jpe", "jpeg", "jpg"];

/// HEIF-family extensions.
pub const HEIF_EXTENSIONS: &[&str] = &["heic", "heif", "hif"];

/// Video extensions.
pub const VIDEO_EXTENSIONS: &[&str] = &[
    "3gp", "avi", "braw", "crm", "lrv", "m2t", "m2ts", "mod", "mov", "mp4", "mpeg", "mpg", "mts",
    "nev", "tod",
];

/// Directories ignored by default while scanning.
pub const DEFAULT_IGNORED_DIRECTORIES: &[&str] =
    &[".Trash", ".thumbnails", "THMBNL", "__MACOSX", "Screenshots"];

/// Whether the file is a photo or a video.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    Photo,
    Video,
}

/// Return the lowercase extension of a path, without the leading period.
pub fn extension(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
}

/// Classify an extension as a photo or video.
pub fn kind_from_extension(extension: &str) -> Option<MediaKind> {
    if RAW_EXTENSIONS.contains(&extension)
        || JPEG_EXTENSIONS.contains(&extension)
        || HEIF_EXTENSIONS.contains(&extension)
    {
        Some(MediaKind::Photo)
    } else if VIDEO_EXTENSIONS.contains(&extension) {
        Some(MediaKind::Video)
    } else {
        None
    }
}

/// Classify a path as a photo or video.
pub fn kind(path: &Path) -> Option<MediaKind> {
    extension(path).and_then(|ext| kind_from_extension(&ext))
}

/// Whether an extension is a camera RAW extension.
pub fn is_raw_extension(extension: &str) -> bool {
    RAW_EXTENSIONS.contains(&extension)
}

/// Whether an extension is a JPEG extension.
pub fn is_jpeg_extension(extension: &str) -> bool {
    JPEG_EXTENSIONS.contains(&extension)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_known_extensions() {
        assert_eq!(kind_from_extension("nef"), Some(MediaKind::Photo));
        assert_eq!(kind_from_extension("JPG"), None);
        assert_eq!(kind_from_extension("mp4"), Some(MediaKind::Video));
        assert_eq!(kind_from_extension("txt"), None);
        assert!(is_raw_extension("cr3"));
        assert!(is_jpeg_extension("jpeg"));
    }

    #[test]
    fn lowercases_path_extensions() {
        assert_eq!(extension(Path::new("A.NEF")).as_deref(), Some("nef"));
        assert_eq!(extension(Path::new("no-extension")), None);
    }
}
