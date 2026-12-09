// SPDX-FileCopyrightText: 2026 Importal contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Scan sources for photos, videos and paired XMP sidecars.
//!
//! This first implementation walks local filesystems, including mounted memory
//! cards and mounted removable drives.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use serde::Serialize;
use walkdir::WalkDir;

use crate::config::Config;
use crate::error::{Error, Result};
use crate::fileformats::{
    extension, is_jpeg_extension, is_raw_extension, kind_from_extension, MediaKind,
    DEFAULT_IGNORED_DIRECTORIES,
};
use crate::metadata::{read_metadata, MediaMetadata};
use crate::metadata_cache::MetadataCache;
use crate::xmp::{XmpIndex, XmpSidecar};

/// Options controlling a source scan.
#[derive(Debug, Clone)]
pub struct ScanOptions {
    pub source: PathBuf,
    pub ignore_jpeg_when_raw_exists: bool,
    pub scan_specific_folders: bool,
    pub folders_to_scan: Vec<String>,
    pub follow_symlinks: bool,
    pub extract_metadata: bool,
    pub metadata_cache: Option<Arc<MetadataCache>>,
    pub ignored_directories: Vec<String>,
}

impl ScanOptions {
    /// Create scan options with defaults for a source.
    pub fn new(source: impl Into<PathBuf>) -> Self {
        Self {
            source: source.into(),
            ignore_jpeg_when_raw_exists: false,
            scan_specific_folders: false,
            folders_to_scan: Vec::new(),
            follow_symlinks: false,
            extract_metadata: false,
            metadata_cache: None,
            ignored_directories: DEFAULT_IGNORED_DIRECTORIES
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
        }
    }

    /// Apply destination-independent settings from the configuration.
    pub fn with_config(mut self, config: &Config) -> Self {
        self.ignore_jpeg_when_raw_exists = config.ignore_jpeg_when_raw_exists;
        self.scan_specific_folders = config.scan_specific_folders;
        self.folders_to_scan = config.folders_to_scan.clone();
        self.follow_symlinks = config.follow_symlinks;
        for directory in &config.ignored_directories {
            if !self.ignored_directories.contains(directory) {
                self.ignored_directories.push(directory.clone());
            }
        }
        self
    }
}

/// A photo or video discovered during a scan.
#[derive(Debug, Clone, Serialize)]
pub struct ScannedMedia {
    pub path: PathBuf,
    pub kind: MediaKind,
    pub extension: String,
    pub size: u64,
    /// Modification time as seconds since the Unix epoch.
    pub modified: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xmp: Option<XmpSidecar>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<MediaMetadata>,
}

/// Result of scanning a source.
#[derive(Debug, Clone, Serialize)]
pub struct ScanReport {
    pub source: PathBuf,
    pub media: Vec<ScannedMedia>,
    pub ignored_jpegs: Vec<PathBuf>,
    pub warnings: Vec<String>,
}

impl ScanReport {
    pub fn photo_count(&self) -> usize {
        self.media
            .iter()
            .filter(|media| media.kind == MediaKind::Photo)
            .count()
    }

    pub fn video_count(&self) -> usize {
        self.media
            .iter()
            .filter(|media| media.kind == MediaKind::Video)
            .count()
    }

    pub fn xmp_count(&self) -> usize {
        self.media
            .iter()
            .filter(|media| media.xmp.is_some())
            .count()
    }

    pub fn metadata_count(&self) -> usize {
        self.media
            .iter()
            .filter(|media| media.metadata.is_some())
            .count()
    }
}

fn ignored_directory_filter(options: &ScanOptions) -> HashSet<String> {
    options
        .ignored_directories
        .iter()
        .map(|name| name.to_ascii_lowercase())
        .collect()
}

/// Scan a local source.
pub fn scan(options: &ScanOptions) -> Result<ScanReport> {
    if !options.source.is_dir() {
        return Err(Error::Config(format!(
            "source is not a directory: {}",
            options.source.display()
        )));
    }

    let ignored = ignored_directory_filter(options);
    let mut files_by_directory: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
    let mut warnings = Vec::new();

    // Device scans mirror Rapid Photo Downloader: when configured, only
    // descend into the named base-level folders (DCIM, PRIVATE, MP_ROOT by
    // default). Fall back to the source root if none of those folders exist,
    // so selecting an already-opened folder still works.
    let mut roots = vec![options.source.clone()];
    if options.scan_specific_folders && !options.folders_to_scan.is_empty() {
        let wanted: HashSet<String> = options
            .folders_to_scan
            .iter()
            .map(|name| name.to_ascii_lowercase())
            .collect();
        roots.clear();
        if let Ok(entries) = fs::read_dir(&options.source) {
            for entry in entries.flatten() {
                let path = entry.path();
                let matches = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| wanted.contains(&name.to_ascii_lowercase()));
                if matches && path.is_dir() {
                    roots.push(path);
                }
            }
        }
        if roots.is_empty() {
            warnings.push(format!(
                "none of the configured folders were found; scanning {} instead",
                options.source.display()
            ));
            roots.push(options.source.clone());
        }
    }

    for root in roots {
        let walker = WalkDir::new(root)
            .follow_links(options.follow_symlinks)
            .into_iter()
            .filter_entry(|entry| {
                if entry.depth() == 0 || !entry.file_type().is_dir() {
                    return true;
                }
                entry
                    .file_name()
                    .to_str()
                    .map(|name| !ignored.contains(&name.to_ascii_lowercase()))
                    .unwrap_or(true)
            });

        for entry in walker {
            match entry {
                Ok(entry) => {
                    if entry.file_type().is_file() {
                        let path = entry.into_path();
                        if let Some(parent) = path.parent() {
                            files_by_directory
                                .entry(parent.to_path_buf())
                                .or_default()
                                .push(path);
                        }
                    }
                }
                Err(error) => warnings.push(format!("walk error: {error}")),
            }
        }
    }

    let mut media = Vec::new();
    let mut ignored_jpegs = Vec::new();
    let mut new_metadata_entries = 0usize;

    for (directory, mut files) in files_by_directory {
        files.sort();
        let xmp_index = match XmpIndex::read_dir(&directory) {
            Ok(index) => Some(index),
            Err(error) => {
                warnings.push(format!(
                    "unable to index {} for XMP sidecars: {error}",
                    directory.display()
                ));
                None
            }
        };

        let raw_stems: HashSet<String> = files
            .iter()
            .filter_map(|path| {
                let ext = extension(path)?;
                if !is_raw_extension(&ext) {
                    return None;
                }
                path.file_stem()
                    .and_then(|stem| stem.to_str())
                    .map(|stem| stem.to_ascii_lowercase())
            })
            .collect();

        for path in files {
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                warnings.push(format!("ignoring non-UTF-8 file name: {}", path.display()));
                continue;
            };
            let Some(ext) = extension(&path) else {
                continue;
            };
            let Some(kind) = kind_from_extension(&ext) else {
                continue;
            };

            if kind == MediaKind::Photo
                && is_jpeg_extension(&ext)
                && options.ignore_jpeg_when_raw_exists
            {
                let stem = Path::new(name)
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .map(|stem| stem.to_ascii_lowercase());
                if stem.as_ref().is_some_and(|stem| raw_stems.contains(stem)) {
                    ignored_jpegs.push(path);
                    continue;
                }
            }

            let metadata = match fs::metadata(&path) {
                Ok(metadata) => metadata,
                Err(error) => {
                    warnings.push(format!("unable to read {}: {error}", path.display()));
                    continue;
                }
            };
            if metadata.len() == 0 {
                warnings.push(format!("ignoring zero-length file: {}", path.display()));
                continue;
            }
            let file_size = metadata.len();

            let xmp = xmp_index.as_ref().and_then(|index| index.find(&path));
            let modified = metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|duration| duration.as_secs());
            let cached_metadata = options
                .metadata_cache
                .as_ref()
                .and_then(|cache| cache.get(&path, file_size, modified));
            let embedded_metadata = if let Some(metadata) = cached_metadata {
                // Cached metadata is cheap and lets the fast preview use the
                // same sort order and orientation as the final scan.
                Some(metadata)
            } else if options.extract_metadata {
                let metadata = read_metadata(&path);
                if let (Some(cache), Some(metadata)) =
                    (options.metadata_cache.as_ref(), metadata.as_ref())
                {
                    cache.insert(&path, file_size, modified, metadata.clone());
                    new_metadata_entries += 1;
                    // Persist progress while scanning large, cold cards so a
                    // later scan can resume if the app is closed early.
                    if new_metadata_entries % 64 == 0 {
                        cache.save();
                    }
                }
                metadata
            } else {
                None
            };

            media.push(ScannedMedia {
                path,
                kind,
                extension: ext,
                size: metadata.len(),
                modified,
                xmp,
                metadata: embedded_metadata,
            });
        }
    }

    if let Some(cache) = &options.metadata_cache {
        cache.save();
    }

    Ok(ScanReport {
        source: options.source.clone(),
        media,
        ignored_jpegs,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xmp::XmpStyle;
    use std::fs::File;

    fn touch(path: &Path, contents: &[u8]) {
        File::create(path).unwrap().write_all(contents).unwrap();
    }

    use std::io::Write;

    #[test]
    fn scans_media_and_pairing() {
        let temp = tempfile::tempdir().unwrap();
        touch(&temp.path().join("IMG_0001.NEF"), b"raw");
        touch(&temp.path().join("IMG_0001.JPG"), b"jpeg");
        touch(&temp.path().join("IMG_0001.xmp"), b"xmp");
        touch(&temp.path().join("IMG_0002.NEF"), b"raw");
        touch(&temp.path().join("IMG_0002.NEF.xmp"), b"xmp");
        touch(&temp.path().join("VID_0001.MP4"), b"video");
        touch(&temp.path().join("notes.txt"), b"ignore");

        let mut options = ScanOptions::new(temp.path());
        options.extract_metadata = false;
        let report = scan(&options).unwrap();
        assert_eq!(report.photo_count(), 3);
        assert_eq!(report.video_count(), 1);
        assert_eq!(report.xmp_count(), 3);
        assert!(report.ignored_jpegs.is_empty());

        let first_raw = report
            .media
            .iter()
            .find(|media| media.path.ends_with("IMG_0001.NEF"))
            .unwrap();
        assert_eq!(first_raw.xmp.as_ref().unwrap().style, XmpStyle::Lightroom);

        let second_raw = report
            .media
            .iter()
            .find(|media| media.path.ends_with("IMG_0002.NEF"))
            .unwrap();
        assert_eq!(second_raw.xmp.as_ref().unwrap().style, XmpStyle::Darktable);
    }

    #[test]
    fn ignores_paired_jpegs_when_requested() {
        let temp = tempfile::tempdir().unwrap();
        touch(&temp.path().join("IMG_0001.NEF"), b"raw");
        touch(&temp.path().join("IMG_0001.JPG"), b"jpeg");
        touch(&temp.path().join("IMG_0002.JPG"), b"jpeg-only");

        let mut options = ScanOptions::new(temp.path());
        options.extract_metadata = false;
        options.ignore_jpeg_when_raw_exists = true;
        let report = scan(&options).unwrap();

        assert_eq!(report.photo_count(), 2);
        assert_eq!(report.ignored_jpegs.len(), 1);
        assert!(report.ignored_jpegs[0].ends_with("IMG_0001.JPG"));
        assert!(report
            .media
            .iter()
            .any(|media| media.path.ends_with("IMG_0002.JPG")));
    }

    #[test]
    fn keeps_paired_jpegs_when_not_requested() {
        let temp = tempfile::tempdir().unwrap();
        touch(&temp.path().join("IMG_0001.NEF"), b"raw");
        touch(&temp.path().join("IMG_0001.JPG"), b"jpeg");

        let mut options = ScanOptions::new(temp.path());
        options.extract_metadata = false;
        options.ignore_jpeg_when_raw_exists = false;
        let report = scan(&options).unwrap();

        assert_eq!(report.photo_count(), 2);
        assert!(report.ignored_jpegs.is_empty());
        assert!(report
            .media
            .iter()
            .any(|media| media.path.ends_with("IMG_0001.JPG")));
        assert!(report
            .media
            .iter()
            .any(|media| media.path.ends_with("IMG_0001.NEF")));
    }

    #[test]
    fn scans_only_configured_folders() {
        let temp = tempfile::tempdir().unwrap();
        let dcim = temp.path().join("DCIM");
        fs::create_dir(&dcim).unwrap();
        touch(&dcim.join("IMG_0001.JPG"), b"jpeg");
        touch(&temp.path().join("OTHER.JPG"), b"jpeg");

        let mut options = ScanOptions::new(temp.path());
        options.extract_metadata = false;
        options.scan_specific_folders = true;
        options.folders_to_scan = vec!["DCIM".to_owned()];
        let report = scan(&options).unwrap();

        assert_eq!(report.photo_count(), 1);
        assert!(report.media[0].path.ends_with("DCIM/IMG_0001.JPG"));
    }

    #[test]
    fn falls_back_to_source_when_configured_folders_are_absent() {
        let temp = tempfile::tempdir().unwrap();
        touch(&temp.path().join("IMG_0001.JPG"), b"jpeg");

        let mut options = ScanOptions::new(temp.path());
        options.extract_metadata = false;
        options.scan_specific_folders = true;
        options.folders_to_scan = vec!["DCIM".to_owned()];
        let report = scan(&options).unwrap();

        assert_eq!(report.photo_count(), 1);
        assert!(report
            .warnings
            .iter()
            .any(|warning| warning.contains("none of the configured folders")));
    }

    #[test]
    fn skips_ignored_directories() {
        let temp = tempfile::tempdir().unwrap();
        touch(&temp.path().join("IMG_0001.JPG"), b"jpeg");
        let ignored = temp.path().join(".thumbnails");
        fs::create_dir(&ignored).unwrap();
        touch(&ignored.join("hidden.jpg"), b"jpeg");

        let mut options = ScanOptions::new(temp.path());
        options.extract_metadata = false;
        let report = scan(&options).unwrap();
        assert_eq!(report.photo_count(), 1);
    }
}
