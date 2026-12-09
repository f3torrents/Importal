// SPDX-FileCopyrightText: 2026 Importal contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Persistent cache for embedded metadata.
//!
//! Reading EXIF from every file is the slow part of scanning memory cards.
//! Entries are keyed by path, size and modification time so unchanged files
//! can skip GExiv2/ExifTool entirely on later scans.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::branding;
use crate::metadata::MediaMetadata;

const CACHE_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CacheEntry {
    size: u64,
    modified: Option<u64>,
    metadata: MediaMetadata,
}

#[derive(Debug, Serialize, Deserialize)]
struct CacheFile {
    version: u32,
    entries: HashMap<String, CacheEntry>,
}

impl Default for CacheFile {
    fn default() -> Self {
        Self {
            version: CACHE_VERSION,
            entries: HashMap::new(),
        }
    }
}

#[derive(Debug)]
pub struct MetadataCache {
    path: PathBuf,
    entries: Mutex<HashMap<String, CacheEntry>>,
    dirty: AtomicBool,
}

impl MetadataCache {
    /// Open the per-user metadata cache, returning `None` if the cache
    /// directory cannot be determined.
    pub fn open_default() -> Option<Self> {
        let base = dirs::cache_dir()?;
        Some(Self::open(
            base.join(branding::SLUG).join("metadata-cache.json"),
        ))
    }

    /// Open a cache at an explicit path. Unreadable or outdated caches are
    /// treated as empty rather than failing the scan.
    pub fn open(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let entries = fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<CacheFile>(&bytes).ok())
            .filter(|file| file.version == CACHE_VERSION)
            .map(|file| file.entries)
            .unwrap_or_default();
        Self {
            path,
            entries: Mutex::new(entries),
            dirty: AtomicBool::new(false),
        }
    }

    /// Return cached metadata when the file is unchanged.
    pub fn get(&self, path: &Path, size: u64, modified: Option<u64>) -> Option<MediaMetadata> {
        let entries = self.entries.lock().ok()?;
        let entry = entries.get(&cache_key(path))?;
        if entry.size != size || entry.modified != modified {
            return None;
        }
        Some(entry.metadata.clone())
    }

    /// Store metadata for a file.
    pub fn insert(&self, path: &Path, size: u64, modified: Option<u64>, metadata: MediaMetadata) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.insert(
                cache_key(path),
                CacheEntry {
                    size,
                    modified,
                    metadata,
                },
            );
            self.dirty.store(true, Ordering::Relaxed);
        }
    }

    /// Persist the cache, writing atomically so a crash cannot truncate it.
    pub fn save(&self) {
        if !self.dirty.swap(false, Ordering::Relaxed) {
            return;
        }
        let Some(parent) = self.path.parent() else {
            return;
        };
        if fs::create_dir_all(parent).is_err() {
            return;
        }
        let file = {
            let Ok(entries) = self.entries.lock() else {
                return;
            };
            CacheFile {
                version: CACHE_VERSION,
                entries: entries.clone(),
            }
        };
        let Ok(bytes) = serde_json::to_vec(&file) else {
            return;
        };
        let temporary = self.path.with_extension("json.tmp");
        if fs::write(&temporary, bytes).is_ok() {
            let _ = fs::rename(&temporary, &self.path);
        } else {
            let _ = fs::remove_file(&temporary);
        }
    }
}

fn cache_key(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata::MetadataSource;

    #[test]
    fn cache_roundtrip_and_invalidation() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("metadata-cache.json");
        let file = Path::new("/photos/IMG_0001.JPG");
        let metadata = MediaMetadata {
            source: Some(MetadataSource::Exiv2),
            orientation: Some(6),
            camera_model: Some("Nikon Z 7".to_owned()),
            ..MediaMetadata::default()
        };

        let cache = MetadataCache::open(&path);
        assert!(cache.get(file, 100, Some(1)).is_none());
        cache.insert(file, 100, Some(1), metadata.clone());
        assert_eq!(cache.get(file, 100, Some(1)).unwrap().orientation, Some(6));
        assert!(cache.get(file, 101, Some(1)).is_none());
        assert!(cache.get(file, 100, Some(2)).is_none());
        cache.save();

        let reopened = MetadataCache::open(&path);
        let cached = reopened.get(file, 100, Some(1)).unwrap();
        assert_eq!(cached.orientation, Some(6));
        assert_eq!(cached.camera_model.as_deref(), Some("Nikon Z 7"));
    }
}
