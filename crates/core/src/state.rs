// SPDX-FileCopyrightText: 2026 Importal contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Persistent import history.
//!
//! The database prevents importing the same content twice, even when the same
//! card is mounted under a different path or copied from a different folder.
//! Content identity is a BLAKE3 hash.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use thiserror::Error;

use crate::branding;
use crate::fileformats::MediaKind;
use crate::scan::ScannedMedia;

/// Metadata stored for each successfully imported file.
#[derive(Debug, Clone, Serialize)]
pub struct ImportRecord {
    pub content_hash: String,
    pub source_path: PathBuf,
    pub source_size: u64,
    pub source_modified: Option<u64>,
    pub media_kind: String,
    pub original_name: String,
    pub captured_at: Option<String>,
    pub camera_make: Option<String>,
    pub camera_model: Option<String>,
    pub destination: PathBuf,
    pub backup: Option<PathBuf>,
    pub xmp_destination: Option<PathBuf>,
    pub xmp_backup: Option<PathBuf>,
    pub imported_at: String,
}

impl ImportRecord {
    /// Build a record from a scanned source and the result of copying it.
    pub fn new(
        media: &ScannedMedia,
        content_hash: String,
        destination: PathBuf,
        backup: Option<PathBuf>,
        xmp_destination: Option<PathBuf>,
        xmp_backup: Option<PathBuf>,
    ) -> Self {
        let metadata = media.metadata.as_ref();
        Self {
            content_hash,
            source_path: media.path.clone(),
            source_size: media.size,
            source_modified: media.modified,
            media_kind: match media.kind {
                MediaKind::Photo => "photo".to_owned(),
                MediaKind::Video => "video".to_owned(),
            },
            original_name: media
                .path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default()
                .to_owned(),
            captured_at: metadata
                .and_then(|metadata| metadata.captured_at)
                .map(|captured| captured.format("%Y-%m-%dT%H:%M:%S").to_string()),
            camera_make: metadata.and_then(|metadata| metadata.camera_make.clone()),
            camera_model: metadata.and_then(|metadata| metadata.camera_model.clone()),
            destination,
            backup,
            xmp_destination,
            xmp_backup,
            imported_at: Utc::now().to_rfc3339(),
        }
    }
}

/// A row read back from the import history.
#[derive(Debug, Clone, Serialize)]
pub struct StoredImport {
    pub id: i64,
    pub content_hash: String,
    pub source_path: PathBuf,
    pub source_size: u64,
    pub source_modified: Option<u64>,
    pub media_kind: String,
    pub original_name: String,
    pub captured_at: Option<String>,
    pub camera_make: Option<String>,
    pub camera_model: Option<String>,
    pub destination: PathBuf,
    pub backup: Option<PathBuf>,
    pub xmp_destination: Option<PathBuf>,
    pub xmp_backup: Option<PathBuf>,
    pub imported_at: String,
}

/// State database errors.
#[derive(Debug, Error)]
pub enum StateError {
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),

    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("unable to determine the user data directory")]
    NoDataDirectory,
}

pub type StateResult<T> = std::result::Result<T, StateError>;

/// SQLite import history.
pub struct StateDb {
    connection: Connection,
}

impl StateDb {
    /// Open the default history database below the XDG data directory.
    pub fn open_default() -> StateResult<Self> {
        let base = dirs::data_dir().ok_or(StateError::NoDataDirectory)?;
        let path = base.join(branding::SLUG).join("importal.db");
        Self::open(path)
    }

    /// Open or create a history database at an explicit path.
    pub fn open(path: impl AsRef<Path>) -> StateResult<Self> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let connection = Connection::open(path)?;
        connection.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS imports (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 content_hash TEXT NOT NULL,
                 source_path TEXT NOT NULL,
                 source_size INTEGER NOT NULL,
                 source_modified INTEGER,
                 media_kind TEXT NOT NULL,
                 original_name TEXT NOT NULL,
                 captured_at TEXT,
                 camera_make TEXT,
                 camera_model TEXT,
                 destination TEXT NOT NULL,
                 backup TEXT,
                 xmp_destination TEXT,
                 xmp_backup TEXT,
                 imported_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_imports_hash ON imports(content_hash);
             CREATE INDEX IF NOT EXISTS idx_imports_source ON imports(source_path);
             CREATE INDEX IF NOT EXISTS idx_imports_imported_at ON imports(imported_at);
             CREATE TABLE IF NOT EXISTS marked_imported (
                 path TEXT PRIMARY KEY,
                 size INTEGER NOT NULL,
                 marked_at TEXT NOT NULL
             );",
        )?;
        Ok(Self { connection })
    }

    /// Return the most recent record for a content hash, if any.
    pub fn find_by_hash(&self, content_hash: &str) -> StateResult<Option<StoredImport>> {
        self.connection
            .query_row(
                "SELECT id, content_hash, source_path, source_size, source_modified,
                        media_kind, original_name, captured_at, camera_make, camera_model,
                        destination, backup, xmp_destination, xmp_backup, imported_at
                 FROM imports
                 WHERE content_hash = ?1
                 ORDER BY id DESC
                 LIMIT 1",
                params![content_hash],
                row_to_stored_import,
            )
            .optional()
            .map_err(StateError::from)
    }

    /// Record a successfully copied file.
    pub fn record(&self, record: &ImportRecord) -> StateResult<i64> {
        self.connection.execute(
            "INSERT INTO imports (
                 content_hash, source_path, source_size, source_modified,
                 media_kind, original_name, captured_at, camera_make, camera_model,
                 destination, backup, xmp_destination, xmp_backup, imported_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                record.content_hash,
                record.source_path.to_string_lossy(),
                record.source_size as i64,
                record.source_modified.map(|value| value as i64),
                record.media_kind,
                record.original_name,
                record.captured_at,
                record.camera_make,
                record.camera_model,
                record.destination.to_string_lossy(),
                record.backup.as_ref().map(|path| path.to_string_lossy()),
                record
                    .xmp_destination
                    .as_ref()
                    .map(|path| path.to_string_lossy()),
                record
                    .xmp_backup
                    .as_ref()
                    .map(|path| path.to_string_lossy()),
                record.imported_at,
            ],
        )?;
        Ok(self.connection.last_insert_rowid())
    }

    /// Return the most recent imports.
    pub fn recent(&self, limit: u32) -> StateResult<Vec<StoredImport>> {
        let mut statement = self.connection.prepare(
            "SELECT id, content_hash, source_path, source_size, source_modified,
                    media_kind, original_name, captured_at, camera_make, camera_model,
                    destination, backup, xmp_destination, xmp_backup, imported_at
             FROM imports
             ORDER BY id DESC
             LIMIT ?1",
        )?;
        let rows = statement.query_map(params![limit as i64], row_to_stored_import)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(StateError::from)
    }

    /// Return source paths manually marked as already imported, with their sizes.
    pub fn marked_imports(&self) -> StateResult<HashMap<PathBuf, u64>> {
        let mut statement = self
            .connection
            .prepare("SELECT path, size FROM marked_imported")?;
        let rows = statement.query_map([], |row| {
            let path: String = row.get(0)?;
            let size: i64 = row.get(1)?;
            Ok((PathBuf::from(path), size.max(0) as u64))
        })?;
        let mut marked = HashMap::new();
        for row in rows {
            let (path, size) = row?;
            marked.insert(path, size);
        }
        Ok(marked)
    }

    /// Remember that a source file was manually marked as already imported.
    pub fn mark_imported(&self, path: &Path, size: u64) -> StateResult<()> {
        self.connection.execute(
            "INSERT INTO marked_imported (path, size, marked_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(path) DO UPDATE SET size = excluded.size, marked_at = excluded.marked_at",
            params![path.to_string_lossy(), size as i64, Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    /// Remove a manual already-imported mark.
    pub fn unmark_imported(&self, path: &Path) -> StateResult<()> {
        self.connection.execute(
            "DELETE FROM marked_imported WHERE path = ?1",
            params![path.to_string_lossy()],
        )?;
        Ok(())
    }

    /// Number of recorded imports.
    pub fn count(&self) -> StateResult<u64> {
        let count: i64 = self
            .connection
            .query_row("SELECT COUNT(*) FROM imports", [], |row| row.get(0))?;
        Ok(count.max(0) as u64)
    }
}

fn row_to_stored_import(row: &rusqlite::Row<'_>) -> rusqlite::Result<StoredImport> {
    let source_modified: Option<i64> = row.get(4)?;
    Ok(StoredImport {
        id: row.get(0)?,
        content_hash: row.get(1)?,
        source_path: PathBuf::from(row.get::<_, String>(2)?),
        source_size: row.get::<_, i64>(3)?.max(0) as u64,
        source_modified: source_modified.map(|value| value.max(0) as u64),
        media_kind: row.get(5)?,
        original_name: row.get(6)?,
        captured_at: row.get(7)?,
        camera_make: row.get(8)?,
        camera_model: row.get(9)?,
        destination: PathBuf::from(row.get::<_, String>(10)?),
        backup: row.get::<_, Option<String>>(11)?.map(PathBuf::from),
        xmp_destination: row.get::<_, Option<String>>(12)?.map(PathBuf::from),
        xmp_backup: row.get::<_, Option<String>>(13)?.map(PathBuf::from),
        imported_at: row.get(14)?,
    })
}

/// Hash a file with BLAKE3.
pub fn hash_file(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = blake3::Hasher::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(hash: &str, destination: &str) -> ImportRecord {
        ImportRecord {
            content_hash: hash.to_owned(),
            source_path: PathBuf::from("/card/IMG_0001.JPG"),
            source_size: 123,
            source_modified: Some(456),
            media_kind: "photo".to_owned(),
            original_name: "IMG_0001.JPG".to_owned(),
            captured_at: Some("2026-09-12T14:31:05".to_owned()),
            camera_make: Some("Nikon".to_owned()),
            camera_model: Some("Z 7".to_owned()),
            destination: PathBuf::from(destination),
            backup: None,
            xmp_destination: None,
            xmp_backup: None,
            imported_at: "2026-09-12T18:00:00+00:00".to_owned(),
        }
    }

    #[test]
    fn records_and_finds_history() {
        let temp = tempfile::tempdir().unwrap();
        let db = StateDb::open(temp.path().join("state.db")).unwrap();
        assert!(db.find_by_hash("abc").unwrap().is_none());
        let id = db.record(&record("abc", "/photos/a.jpg")).unwrap();
        assert!(id > 0);
        assert_eq!(db.count().unwrap(), 1);

        let found = db.find_by_hash("abc").unwrap().unwrap();
        assert_eq!(found.source_path, Path::new("/card/IMG_0001.JPG"));
        assert_eq!(found.destination, Path::new("/photos/a.jpg"));
        assert_eq!(found.camera_model.as_deref(), Some("Z 7"));

        let recent = db.recent(10).unwrap();
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].content_hash, "abc");
    }

    #[test]
    fn allows_multiple_records_for_same_hash() {
        let temp = tempfile::tempdir().unwrap();
        let db = StateDb::open(temp.path().join("state.db")).unwrap();
        db.record(&record("same", "/photos/a.jpg")).unwrap();
        db.record(&record("same", "/photos/b.jpg")).unwrap();
        assert_eq!(db.count().unwrap(), 2);
        assert_eq!(
            db.find_by_hash("same").unwrap().unwrap().destination,
            Path::new("/photos/b.jpg")
        );
    }

    #[test]
    fn hashes_file_contents() {
        let temp = tempfile::tempdir().unwrap();
        let first = temp.path().join("a");
        let second = temp.path().join("b");
        std::fs::write(&first, b"same-content").unwrap();
        std::fs::write(&second, b"same-content").unwrap();
        assert_eq!(hash_file(&first).unwrap(), hash_file(&second).unwrap());
    }
    #[test]
    fn marked_imported_roundtrip() {
        let temp = tempfile::tempdir().unwrap();
        let db = StateDb::open(temp.path().join("state.db")).unwrap();
        let path = Path::new("/card/DCIM/IMG_0001.NEF");
        assert!(db.marked_imports().unwrap().is_empty());
        db.mark_imported(path, 1234).unwrap();
        assert_eq!(db.marked_imports().unwrap().get(path), Some(&1234));
        db.mark_imported(path, 5678).unwrap();
        assert_eq!(db.marked_imports().unwrap().get(path), Some(&5678));
        db.unmark_imported(path).unwrap();
        assert!(db.marked_imports().unwrap().is_empty());
    }
}
