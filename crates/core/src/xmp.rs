// SPDX-FileCopyrightText: 2026 Importal contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! XMP sidecar discovery.
//!
//! Both common naming conventions are supported:
//!
//! * Lightroom: `IMG_0001.xmp`
//! * darktable: `IMG_0001.NEF.xmp`

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

/// How an XMP sidecar is named.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum XmpStyle {
    Lightroom,
    Darktable,
}

/// A discovered XMP sidecar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct XmpSidecar {
    pub path: PathBuf,
    pub style: XmpStyle,
}

/// A case-insensitive index of the files in one directory.
#[derive(Debug, Default)]
pub struct XmpIndex {
    entries: HashMap<String, PathBuf>,
}

impl XmpIndex {
    /// Index a directory for XMP lookups.
    pub fn read_dir(directory: &Path) -> std::io::Result<Self> {
        let mut entries = HashMap::new();
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            if let Some(name) = entry.file_name().to_str() {
                // If a directory contains names that differ only by case,
                // whichever entry is encountered last wins. This is fine for
                // XMP sidecars and avoids a second lookup pass.
                entries.insert(name.to_ascii_lowercase(), entry.path());
            }
        }
        Ok(Self { entries })
    }

    /// Find the XMP sidecar for a photo or video.
    ///
    /// Lightroom naming is preferred when both naming styles exist.
    pub fn find(&self, media: &Path) -> Option<XmpSidecar> {
        let file_name = media.file_name()?.to_str()?;
        let stem = media.file_stem()?.to_str()?;

        let candidates = [
            (format!("{stem}.xmp"), XmpStyle::Lightroom),
            (format!("{file_name}.xmp"), XmpStyle::Darktable),
        ];

        for (candidate, style) in candidates {
            if let Some(path) = self.entries.get(&candidate.to_ascii_lowercase()) {
                return Some(XmpSidecar {
                    path: path.clone(),
                    style,
                });
            }
        }
        None
    }
}

/// Find an XMP sidecar by reading the media file's directory.
///
/// Prefer [`XmpIndex`] when scanning multiple files in the same directory.
pub fn find(media: &Path) -> Option<XmpSidecar> {
    let directory = media.parent()?;
    let index = XmpIndex::read_dir(directory).ok()?;
    index.find(media)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;

    fn touch(path: &Path) {
        File::create(path).unwrap();
    }

    #[test]
    fn finds_lightroom_and_darktable_sidecars() {
        let temp = tempfile::tempdir().unwrap();
        let lightroom_photo = temp.path().join("IMG_0001.NEF");
        let darktable_photo = temp.path().join("IMG_0002.NEF");
        let unrelated = temp.path().join("IMG_0003.NEF");
        for path in [&lightroom_photo, &darktable_photo, &unrelated] {
            touch(path);
        }
        touch(&temp.path().join("IMG_0001.xmp"));
        touch(&temp.path().join("IMG_0002.NEF.XMP"));

        let index = XmpIndex::read_dir(temp.path()).unwrap();

        let lightroom = index.find(&lightroom_photo).unwrap();
        assert_eq!(lightroom.style, XmpStyle::Lightroom);
        assert_eq!(lightroom.path, temp.path().join("IMG_0001.xmp"));

        let darktable = index.find(&darktable_photo).unwrap();
        assert_eq!(darktable.style, XmpStyle::Darktable);
        assert_eq!(darktable.path, temp.path().join("IMG_0002.NEF.XMP"));

        assert!(index.find(&unrelated).is_none());
    }

    #[test]
    fn prefers_lightroom_when_both_exist() {
        let temp = tempfile::tempdir().unwrap();
        let photo = temp.path().join("IMG_0001.NEF");
        touch(&photo);
        touch(&temp.path().join("IMG_0001.xmp"));
        touch(&temp.path().join("IMG_0001.NEF.xmp"));

        let sidecar = find(&photo).unwrap();
        assert_eq!(sidecar.style, XmpStyle::Lightroom);
    }
}
