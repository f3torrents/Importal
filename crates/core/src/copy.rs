// SPDX-FileCopyrightText: 2026 Importal contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Safe copy and backup of scanned media.
//!
//! Copies are written to a temporary file in the destination directory,
//! verified, and only then renamed into place. XMP sidecars follow the
//! generated media name and keep their Lightroom/darktable naming style.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Serialize;
use thiserror::Error;

use crate::config::ConflictResolution;
use crate::fileformats::MediaKind;
use crate::naming::{GeneratedName, NameGenerator, NamingConfig, NamingError};
use crate::scan::ScannedMedia;
use crate::state::{hash_file, ImportRecord, StateDb, StateError};
use crate::xmp::XmpStyle;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Options for copying and backing up media.
#[derive(Debug, Clone)]
pub struct CopyOptions {
    pub photo_destination: Option<PathBuf>,
    pub video_destination: Option<PathBuf>,
    pub photo_backup_destination: Option<PathBuf>,
    pub video_backup_destination: Option<PathBuf>,
    pub verify: bool,
    pub dry_run: bool,
    pub conflict_resolution: ConflictResolution,
    pub backup_duplicate_overwrite: bool,
}

impl Default for CopyOptions {
    fn default() -> Self {
        Self {
            photo_destination: None,
            video_destination: None,
            photo_backup_destination: None,
            video_backup_destination: None,
            verify: true,
            dry_run: false,
            // Preserve the historical safe-rename behavior for library
            // callers that do not load a user configuration.
            conflict_resolution: ConflictResolution::AddIdentifier,
            backup_duplicate_overwrite: false,
        }
    }
}

/// A copied photo or video and its optional sidecars/backups.
#[derive(Debug, Clone, Serialize)]
pub struct ImportedFile {
    pub source: PathBuf,
    pub kind: MediaKind,
    pub destination: PathBuf,
    pub backup: Option<PathBuf>,
    pub xmp_destination: Option<PathBuf>,
    pub xmp_backup: Option<PathBuf>,
    pub bytes: u64,
    pub verified: bool,
    pub checksum_verified: bool,
    pub dry_run: bool,
    pub backup_skipped: bool,
}

/// A per-file import failure.
#[derive(Debug, Clone, Serialize)]
pub struct ImportFailure {
    pub source: PathBuf,
    pub message: String,
}

/// Result of importing a batch of media.
#[derive(Debug, Clone, Serialize, Default)]
pub struct ImportReport {
    pub dry_run: bool,
    pub imported: Vec<ImportedFile>,
    pub skipped: Vec<SkippedFile>,
    pub conflicts: Vec<ConflictFile>,
    pub errors: Vec<ImportFailure>,
}

impl ImportReport {
    pub fn imported_count(&self) -> usize {
        self.imported.len()
    }

    pub fn skipped_count(&self) -> usize {
        self.skipped.len()
    }

    pub fn conflict_count(&self) -> usize {
        self.conflicts.len()
    }

    pub fn error_count(&self) -> usize {
        self.errors.len()
    }
}

/// A file skipped because its content was already imported.
#[derive(Debug, Clone, Serialize)]
pub struct SkippedFile {
    pub source: PathBuf,
    pub reason: String,
    pub previous_destination: Option<PathBuf>,
}

/// A destination or backup conflict that was resolved without aborting the
/// whole import.
#[derive(Debug, Clone, Serialize)]
pub struct ConflictFile {
    pub source: PathBuf,
    pub destination: Option<PathBuf>,
    pub reason: String,
}

/// Errors from a single copy operation.
#[derive(Debug, Error)]
pub enum CopyError {
    #[error("no destination configured for {0:?} files")]
    MissingDestination(MediaKind),

    #[error("naming failed: {0}")]
    Naming(#[from] NamingError),

    #[error("source and destination are the same: {0}")]
    SourceIsDestination(PathBuf),

    #[error("unable to create destination directory {path}: {error}")]
    CreateDirectory { path: PathBuf, error: io::Error },

    #[error("unable to copy {source_path} to {destination}: {error}")]
    Copy {
        source_path: PathBuf,
        destination: PathBuf,
        error: io::Error,
    },

    #[error("verification failed for {0}")]
    Verification(PathBuf),

    #[error("checksum mismatch after copying {0}")]
    ChecksumMismatch(PathBuf),

    #[error("source changed while copying {0}")]
    SourceChanged(PathBuf),

    #[error("no free destination name for {0}")]
    NoFreeName(PathBuf),

    #[error("destination already exists: {0}")]
    DestinationExists(PathBuf),

    #[error("state error: {0}")]
    State(#[from] StateError),
}

/// A progress event emitted during a batch import.
#[derive(Debug)]
pub enum ImportProgress<'a> {
    Imported(&'a ImportedFile),
    Skipped(&'a SkippedFile),
    Conflict(&'a ConflictFile),
    Failed(&'a ImportFailure),
}

/// Copies scanned media according to naming and destination settings.
pub struct Importer {
    options: CopyOptions,
    generator: NameGenerator,
    state: Option<StateDb>,
    allow_duplicates: bool,
}

impl Importer {
    pub fn new(options: CopyOptions, naming: NamingConfig) -> Self {
        Self {
            options,
            generator: NameGenerator::new(naming),
            state: None,
            allow_duplicates: false,
        }
    }

    /// Enable persistent history and duplicate detection.
    pub fn with_state(mut self, state: StateDb, allow_duplicates: bool) -> Self {
        self.state = Some(state);
        self.allow_duplicates = allow_duplicates;
        self
    }

    /// Import a batch, collecting errors instead of stopping at the first file.
    pub fn import_all(&mut self, media: &[ScannedMedia]) -> ImportReport {
        self.import_all_with_progress(media, |_| {})
    }

    /// Import a batch and report each result as it happens.
    pub fn import_all_with_progress<F>(
        &mut self,
        media: &[ScannedMedia],
        mut progress: F,
    ) -> ImportReport
    where
        F: for<'a> FnMut(ImportProgress<'a>),
    {
        let mut report = ImportReport {
            dry_run: self.options.dry_run,
            ..ImportReport::default()
        };
        for item in media {
            let content_hash = if self.state.is_some() {
                match hash_file(&item.path) {
                    Ok(hash) => Some(hash),
                    Err(error) => {
                        report.errors.push(ImportFailure {
                            source: item.path.clone(),
                            message: format!("unable to hash source: {error}"),
                        });
                        progress(ImportProgress::Failed(report.errors.last().unwrap()));
                        continue;
                    }
                }
            } else {
                None
            };

            if let (Some(state), Some(hash)) = (&self.state, content_hash.as_ref()) {
                if !self.allow_duplicates {
                    match state.find_by_hash(hash) {
                        Ok(Some(previous)) => {
                            report.skipped.push(SkippedFile {
                                source: item.path.clone(),
                                reason: "content already imported".to_owned(),
                                previous_destination: Some(previous.destination),
                            });
                            progress(ImportProgress::Skipped(report.skipped.last().unwrap()));
                            continue;
                        }
                        Ok(None) => {}
                        Err(error) => {
                            report.errors.push(ImportFailure {
                                source: item.path.clone(),
                                message: format!("unable to query import history: {error}"),
                            });
                            progress(ImportProgress::Failed(report.errors.last().unwrap()));
                            continue;
                        }
                    }
                }
            }

            match self.import_with_hash(item, content_hash.as_deref()) {
                Ok(imported) => {
                    if let (Some(state), Some(hash)) = (&self.state, content_hash.as_ref()) {
                        let record = ImportRecord::new(
                            item,
                            hash.clone(),
                            imported.destination.clone(),
                            imported.backup.clone(),
                            imported.xmp_destination.clone(),
                            imported.xmp_backup.clone(),
                        );
                        if let Err(error) = state.record(&record) {
                            report.errors.push(ImportFailure {
                                source: item.path.clone(),
                                message: format!("unable to record import history: {error}"),
                            });
                            progress(ImportProgress::Failed(report.errors.last().unwrap()));
                        }
                    }
                    if imported.backup_skipped {
                        report.conflicts.push(ConflictFile {
                            source: item.path.clone(),
                            destination: imported.backup.clone(),
                            reason: "backup file already exists".to_owned(),
                        });
                    }
                    report.imported.push(imported);
                    progress(ImportProgress::Imported(report.imported.last().unwrap()));
                }
                Err(CopyError::DestinationExists(destination)) => {
                    report.conflicts.push(ConflictFile {
                        source: item.path.clone(),
                        destination: Some(destination),
                        reason: "destination file already exists".to_owned(),
                    });
                    progress(ImportProgress::Conflict(report.conflicts.last().unwrap()));
                }
                Err(error) => {
                    report.errors.push(ImportFailure {
                        source: item.path.clone(),
                        message: error.to_string(),
                    });
                    progress(ImportProgress::Failed(report.errors.last().unwrap()));
                }
            }
        }
        report
    }

    /// Copy one photo or video, its XMP sidecar, and optional backups.
    pub fn import(&mut self, media: &ScannedMedia) -> Result<ImportedFile, CopyError> {
        self.import_with_hash(media, None)
    }

    fn import_with_hash(
        &mut self,
        media: &ScannedMedia,
        expected_hash: Option<&str>,
    ) -> Result<ImportedFile, CopyError> {
        let generated = self.generator.generate(media)?;
        let (primary_root, backup_root) = self.destinations(media.kind)?;
        let plan = self.plan(media, &generated, &primary_root, backup_root.as_deref())?;

        if self.options.dry_run {
            return Ok(ImportedFile {
                source: media.path.clone(),
                kind: media.kind,
                destination: plan.primary,
                backup: plan.backup,
                xmp_destination: plan.xmp_primary,
                xmp_backup: plan.xmp_backup,
                bytes: media.size,
                verified: false,
                checksum_verified: false,
                dry_run: true,
                backup_skipped: plan.backup_skipped,
            });
        }

        let expected_hash = if self.options.verify {
            expected_hash
        } else {
            None
        };
        let mut created = Vec::new();
        let result = (|| -> Result<(u64, bool), CopyError> {
            let primary = copy_atomic(
                &media.path,
                &plan.primary,
                self.options.verify,
                expected_hash,
            )?;
            created.push(plan.primary.clone());
            let mut checksum_verified = primary.checksum_verified;

            if let (Some(source), Some(destination)) =
                (plan.xmp_source.as_ref(), plan.xmp_primary.as_ref())
            {
                copy_atomic(source, destination, self.options.verify, None)?;
                created.push(destination.clone());
            }
            if let (Some(source), Some(destination)) = (Some(&media.path), plan.backup.as_ref()) {
                let backup = copy_atomic(source, destination, self.options.verify, expected_hash)?;
                created.push(destination.clone());
                checksum_verified &= backup.checksum_verified;
            }
            if let (Some(source), Some(destination)) =
                (plan.xmp_source.as_ref(), plan.xmp_backup.as_ref())
            {
                copy_atomic(source, destination, self.options.verify, None)?;
                created.push(destination.clone());
            }

            Ok((primary.bytes, checksum_verified))
        })();

        if result.is_err() {
            for path in created.iter().rev() {
                let _ = fs::remove_file(path);
            }
        }
        let (bytes, checksum_verified) = result?;

        Ok(ImportedFile {
            source: media.path.clone(),
            kind: media.kind,
            destination: plan.primary,
            backup: plan.backup,
            xmp_destination: plan.xmp_primary,
            xmp_backup: plan.xmp_backup,
            bytes,
            verified: self.options.verify,
            checksum_verified,
            dry_run: false,
            backup_skipped: plan.backup_skipped,
        })
    }

    fn destinations(&self, kind: MediaKind) -> Result<(PathBuf, Option<PathBuf>), CopyError> {
        let (primary, backup) = match kind {
            MediaKind::Photo => (
                self.options.photo_destination.clone(),
                self.options.photo_backup_destination.clone(),
            ),
            MediaKind::Video => (
                self.options.video_destination.clone(),
                self.options.video_backup_destination.clone(),
            ),
        };
        let primary = primary.ok_or(CopyError::MissingDestination(kind))?;
        let backup = backup.filter(|backup| *backup != primary);
        Ok((primary, backup))
    }

    fn plan(
        &self,
        media: &ScannedMedia,
        generated: &GeneratedName,
        primary_root: &Path,
        backup_root: Option<&Path>,
    ) -> Result<CopyPlan, CopyError> {
        let primary_directory = primary_root.join(&generated.subfolder);
        let backup_directory = backup_root.map(|root| root.join(&generated.subfolder));
        let xmp_extension = media
            .xmp
            .as_ref()
            .and_then(|xmp| xmp.path.extension())
            .and_then(|extension| extension.to_str())
            .unwrap_or("xmp");

        for suffix in 0..=9999 {
            let file_name = suffixed_name(&generated.file_name, suffix);
            let xmp_name = media
                .xmp
                .as_ref()
                .map(|xmp| xmp_name(&file_name, xmp.style, xmp_extension));
            let primary = primary_directory.join(&file_name);
            let xmp_primary = xmp_name.as_ref().map(|name| primary_directory.join(name));
            let backup = backup_directory
                .as_ref()
                .map(|directory| directory.join(&file_name));
            let xmp_backup = backup_directory
                .as_ref()
                .and_then(|directory| xmp_name.as_ref().map(|name| directory.join(name)));

            let primary_exists =
                primary.exists() || xmp_primary.as_ref().is_some_and(|path| path.exists());
            if primary_exists {
                match self.options.conflict_resolution {
                    ConflictResolution::Skip => {
                        return Err(CopyError::DestinationExists(primary));
                    }
                    ConflictResolution::AddIdentifier => continue,
                }
            }

            let backup_exists = backup.as_ref().is_some_and(|path| path.exists())
                || xmp_backup.as_ref().is_some_and(|path| path.exists());
            let mut backup_skipped = false;
            let (backup, xmp_backup) = if backup_exists && !self.options.backup_duplicate_overwrite
            {
                backup_skipped = true;
                (None, None)
            } else {
                (backup, xmp_backup)
            };

            return Ok(CopyPlan {
                primary,
                backup,
                xmp_primary,
                xmp_backup,
                xmp_source: media.xmp.as_ref().map(|xmp| xmp.path.clone()),
                backup_skipped,
            });
        }

        Err(CopyError::NoFreeName(primary_directory))
    }
}

struct CopyPlan {
    primary: PathBuf,
    backup: Option<PathBuf>,
    xmp_primary: Option<PathBuf>,
    xmp_backup: Option<PathBuf>,
    xmp_source: Option<PathBuf>,
    backup_skipped: bool,
}

fn suffixed_name(file_name: &str, suffix: u64) -> String {
    if suffix == 0 {
        return file_name.to_owned();
    }
    let path = Path::new(file_name);
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(file_name);
    match path.extension().and_then(|extension| extension.to_str()) {
        Some(extension) => format!("{stem}_{suffix}.{extension}"),
        None => format!("{stem}_{suffix}"),
    }
}

fn xmp_name(file_name: &str, style: XmpStyle, extension: &str) -> String {
    match style {
        XmpStyle::Lightroom => {
            let stem = Path::new(file_name)
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or(file_name);
            format!("{stem}.{extension}")
        }
        XmpStyle::Darktable => format!("{file_name}.{extension}"),
    }
}

struct CopiedFile {
    bytes: u64,
    checksum_verified: bool,
}

fn copy_atomic(
    source: &Path,
    destination: &Path,
    verify_size: bool,
    expected_checksum: Option<&str>,
) -> Result<CopiedFile, CopyError> {
    if source == destination {
        return Err(CopyError::SourceIsDestination(source.to_path_buf()));
    }

    let parent = destination
        .parent()
        .ok_or_else(|| CopyError::SourceIsDestination(destination.to_path_buf()))?;
    fs::create_dir_all(parent).map_err(|error| CopyError::CreateDirectory {
        path: parent.to_path_buf(),
        error,
    })?;

    let file_name = destination
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("import");
    let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let temporary = parent.join(format!(
        ".{file_name}.importal-{}-{counter}.tmp",
        std::process::id()
    ));

    let result = (|| {
        let source_before = fs::metadata(source).map_err(|error| CopyError::Copy {
            source_path: source.to_path_buf(),
            destination: destination.to_path_buf(),
            error,
        })?;
        let source_modified = source_before.modified().ok();

        let mut input = File::open(source).map_err(|error| CopyError::Copy {
            source_path: source.to_path_buf(),
            destination: destination.to_path_buf(),
            error,
        })?;
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(|error| CopyError::Copy {
                source_path: source.to_path_buf(),
                destination: destination.to_path_buf(),
                error,
            })?;

        let mut hasher = expected_checksum.map(|_| blake3::Hasher::new());
        let mut bytes = 0_u64;
        let mut buffer = [0_u8; 128 * 1024];
        loop {
            let read = input.read(&mut buffer).map_err(|error| CopyError::Copy {
                source_path: source.to_path_buf(),
                destination: destination.to_path_buf(),
                error,
            })?;
            if read == 0 {
                break;
            }
            if let Some(hasher) = hasher.as_mut() {
                hasher.update(&buffer[..read]);
            }
            output
                .write_all(&buffer[..read])
                .map_err(|error| CopyError::Copy {
                    source_path: source.to_path_buf(),
                    destination: destination.to_path_buf(),
                    error,
                })?;
            bytes += read as u64;
        }

        output.flush().map_err(|error| CopyError::Copy {
            source_path: source.to_path_buf(),
            destination: destination.to_path_buf(),
            error,
        })?;
        output.sync_all().map_err(|error| CopyError::Copy {
            source_path: source.to_path_buf(),
            destination: destination.to_path_buf(),
            error,
        })?;
        drop(output);

        let source_after = fs::metadata(source).map_err(|error| CopyError::Copy {
            source_path: source.to_path_buf(),
            destination: destination.to_path_buf(),
            error,
        })?;
        if source_after.len() != source_before.len()
            || source_after.modified().ok() != source_modified
        {
            return Err(CopyError::SourceChanged(source.to_path_buf()));
        }
        if bytes != source_before.len() {
            return Err(CopyError::SourceChanged(source.to_path_buf()));
        }

        let mut checksum_verified = false;
        if let (Some(hasher), Some(expected)) = (hasher, expected_checksum) {
            let digest = hasher.finalize().to_hex().to_string();
            if digest != expected {
                return Err(CopyError::ChecksumMismatch(destination.to_path_buf()));
            }
            checksum_verified = true;
        }

        if verify_size {
            let temporary_size = fs::metadata(&temporary)
                .map_err(|error| CopyError::Copy {
                    source_path: source.to_path_buf(),
                    destination: destination.to_path_buf(),
                    error,
                })?
                .len();
            if temporary_size != bytes {
                return Err(CopyError::Verification(destination.to_path_buf()));
            }
        }

        fs::rename(&temporary, destination).map_err(|error| CopyError::Copy {
            source_path: source.to_path_buf(),
            destination: destination.to_path_buf(),
            error,
        })?;
        Ok(CopiedFile {
            bytes,
            checksum_verified,
        })
    })();

    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fileformats::MediaKind;
    use crate::scan::ScannedMedia;
    use crate::xmp::{XmpSidecar, XmpStyle};
    use std::fs;

    fn media(source: &Path, xmp: Option<&Path>, kind: MediaKind) -> ScannedMedia {
        ScannedMedia {
            path: source.to_path_buf(),
            kind,
            extension: source
                .extension()
                .and_then(|extension| extension.to_str())
                .unwrap_or("jpg")
                .to_owned(),
            size: fs::metadata(source).unwrap().len(),
            modified: None,
            xmp: xmp.map(|path| XmpSidecar {
                path: path.to_path_buf(),
                style: if path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.matches('.').count() > 1)
                {
                    XmpStyle::Darktable
                } else {
                    XmpStyle::Lightroom
                },
            }),
            metadata: None,
        }
    }

    fn naming() -> NamingConfig {
        NamingConfig {
            filename_template: "{seq:2}_{name}".to_owned(),
            subfolder_template: String::new(),
            ..NamingConfig::default()
        }
    }

    #[test]
    fn copies_media_and_lightroom_xmp() {
        let source = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        let photo = source.path().join("IMG_0001.JPG");
        let xmp = source.path().join("IMG_0001.xmp");
        fs::write(&photo, b"photo-data").unwrap();
        fs::write(&xmp, b"xmp-data").unwrap();

        let mut importer = Importer::new(
            CopyOptions {
                photo_destination: Some(destination.path().to_path_buf()),
                ..CopyOptions::default()
            },
            naming(),
        );
        let imported = importer
            .import(&media(&photo, Some(&xmp), MediaKind::Photo))
            .unwrap();

        assert_eq!(
            imported.destination,
            destination.path().join("01_IMG_0001.JPG")
        );
        assert_eq!(
            imported.xmp_destination,
            Some(destination.path().join("01_IMG_0001.xmp"))
        );
        assert_eq!(fs::read(&imported.destination).unwrap(), b"photo-data");
        assert_eq!(
            fs::read(imported.xmp_destination.as_ref().unwrap()).unwrap(),
            b"xmp-data"
        );
        assert!(imported.verified);
    }

    #[test]
    fn keeps_darktable_xmp_naming() {
        let source = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        let photo = source.path().join("IMG_0002.NEF");
        let xmp = source.path().join("IMG_0002.NEF.xmp");
        fs::write(&photo, b"raw").unwrap();
        fs::write(&xmp, b"xmp").unwrap();

        let mut importer = Importer::new(
            CopyOptions {
                photo_destination: Some(destination.path().to_path_buf()),
                ..CopyOptions::default()
            },
            naming(),
        );
        let imported = importer
            .import(&media(&photo, Some(&xmp), MediaKind::Photo))
            .unwrap();
        assert_eq!(
            imported.xmp_destination,
            Some(destination.path().join("01_IMG_0002.NEF.xmp"))
        );
    }

    #[test]
    fn copies_to_backup() {
        let source = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        let backup = tempfile::tempdir().unwrap();
        let photo = source.path().join("IMG_0001.JPG");
        fs::write(&photo, b"photo").unwrap();

        let mut importer = Importer::new(
            CopyOptions {
                photo_destination: Some(destination.path().to_path_buf()),
                photo_backup_destination: Some(backup.path().to_path_buf()),
                ..CopyOptions::default()
            },
            naming(),
        );
        let imported = importer
            .import(&media(&photo, None, MediaKind::Photo))
            .unwrap();
        assert_eq!(imported.backup, Some(backup.path().join("01_IMG_0001.JPG")));
        assert_eq!(
            fs::read(imported.backup.as_ref().unwrap()).unwrap(),
            b"photo"
        );
    }

    #[test]
    fn avoids_existing_destinations() {
        let source = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        let photo = source.path().join("IMG_0001.JPG");
        let xmp = source.path().join("IMG_0001.xmp");
        fs::write(&photo, b"photo").unwrap();
        fs::write(&xmp, b"xmp").unwrap();
        fs::write(destination.path().join("01_IMG_0001.JPG"), b"old").unwrap();
        fs::write(destination.path().join("01_IMG_0001.xmp"), b"old").unwrap();

        let mut importer = Importer::new(
            CopyOptions {
                photo_destination: Some(destination.path().to_path_buf()),
                ..CopyOptions::default()
            },
            naming(),
        );
        let imported = importer
            .import(&media(&photo, Some(&xmp), MediaKind::Photo))
            .unwrap();
        assert_eq!(
            imported.destination,
            destination.path().join("01_IMG_0001_1.JPG")
        );
        assert_eq!(
            imported.xmp_destination,
            Some(destination.path().join("01_IMG_0001_1.xmp"))
        );
    }

    #[test]
    fn dry_run_does_not_touch_destination() {
        let source = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        let photo = source.path().join("IMG_0001.JPG");
        fs::write(&photo, b"photo").unwrap();

        let mut importer = Importer::new(
            CopyOptions {
                photo_destination: Some(destination.path().to_path_buf()),
                dry_run: true,
                ..CopyOptions::default()
            },
            naming(),
        );
        let imported = importer
            .import(&media(&photo, None, MediaKind::Photo))
            .unwrap();
        assert!(imported.dry_run);
        assert!(!destination.path().join("01_IMG_0001.JPG").exists());
    }

    #[test]
    fn skips_already_imported_content() {
        let source = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        let state_dir = tempfile::tempdir().unwrap();
        let photo = source.path().join("IMG_0001.JPG");
        fs::write(&photo, b"same-photo").unwrap();
        let state = StateDb::open(state_dir.path().join("state.db")).unwrap();

        let mut importer = Importer::new(
            CopyOptions {
                photo_destination: Some(destination.path().to_path_buf()),
                ..CopyOptions::default()
            },
            naming(),
        )
        .with_state(state, false);

        let first = importer.import_all(&[media(&photo, None, MediaKind::Photo)]);
        assert_eq!(first.imported_count(), 1);
        assert_eq!(first.skipped_count(), 0);
        assert!(first.imported[0].checksum_verified);

        let second = importer.import_all(&[media(&photo, None, MediaKind::Photo)]);
        assert_eq!(second.imported_count(), 0);
        assert_eq!(second.skipped_count(), 1);
        assert_eq!(
            second.skipped[0].previous_destination.as_deref(),
            Some(destination.path().join("01_IMG_0001.JPG").as_path())
        );
        assert!(!destination.path().join("02_IMG_0001.JPG").exists());
    }

    #[test]
    fn allow_duplicates_imports_again_and_records_history() {
        let source = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        let state_dir = tempfile::tempdir().unwrap();
        let photo = source.path().join("IMG_0001.JPG");
        fs::write(&photo, b"same-photo").unwrap();
        let state = StateDb::open(state_dir.path().join("state.db")).unwrap();

        let mut importer = Importer::new(
            CopyOptions {
                photo_destination: Some(destination.path().to_path_buf()),
                ..CopyOptions::default()
            },
            naming(),
        )
        .with_state(state, true);

        let first = importer.import_all(&[media(&photo, None, MediaKind::Photo)]);
        let second = importer.import_all(&[media(&photo, None, MediaKind::Photo)]);
        assert_eq!(first.imported_count(), 1);
        assert_eq!(second.imported_count(), 1);
        assert!(destination.path().join("02_IMG_0001.JPG").exists());
    }

    #[test]
    fn rolls_back_primary_files_when_backup_fails() {
        let source = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        let backup_parent = tempfile::tempdir().unwrap();
        let photo = source.path().join("IMG_0001.JPG");
        let xmp = source.path().join("IMG_0001.xmp");
        fs::write(&photo, b"photo").unwrap();
        fs::write(&xmp, b"xmp").unwrap();
        let backup_file = backup_parent.path().join("not-a-directory");
        fs::write(&backup_file, b"blocker").unwrap();

        let mut importer = Importer::new(
            CopyOptions {
                photo_destination: Some(destination.path().to_path_buf()),
                photo_backup_destination: Some(backup_file),
                ..CopyOptions::default()
            },
            naming(),
        );
        assert!(importer
            .import(&media(&photo, Some(&xmp), MediaKind::Photo))
            .is_err());
        assert!(!destination.path().join("01_IMG_0001.JPG").exists());
        assert!(!destination.path().join("01_IMG_0001.xmp").exists());
    }

    #[test]
    fn emits_progress_events() {
        let source = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        let photo = source.path().join("IMG_0001.JPG");
        fs::write(&photo, b"photo").unwrap();

        let mut importer = Importer::new(
            CopyOptions {
                photo_destination: Some(destination.path().to_path_buf()),
                ..CopyOptions::default()
            },
            naming(),
        );
        let mut events = 0;
        let report =
            importer.import_all_with_progress(&[media(&photo, None, MediaKind::Photo)], |event| {
                events += 1;
                assert!(matches!(event, ImportProgress::Imported(_)));
            });
        assert_eq!(report.imported_count(), 1);
        assert_eq!(events, 1);
    }

    #[test]
    fn reports_missing_destination() {
        let source = tempfile::tempdir().unwrap();
        let photo = source.path().join("IMG_0001.JPG");
        fs::write(&photo, b"photo").unwrap();
        let mut importer = Importer::new(CopyOptions::default(), naming());
        assert!(matches!(
            importer.import(&media(&photo, None, MediaKind::Photo)),
            Err(CopyError::MissingDestination(MediaKind::Photo))
        ));
    }

    #[test]
    fn skips_conflicting_destination_when_configured() {
        let source = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        let photo = source.path().join("IMG_0001.JPG");
        fs::write(&photo, b"photo").unwrap();
        fs::write(destination.path().join("01_IMG_0001.JPG"), b"old").unwrap();

        let mut importer = Importer::new(
            CopyOptions {
                photo_destination: Some(destination.path().to_path_buf()),
                conflict_resolution: ConflictResolution::Skip,
                ..CopyOptions::default()
            },
            naming(),
        );
        let report = importer.import_all(&[media(&photo, None, MediaKind::Photo)]);

        assert_eq!(report.imported_count(), 0);
        assert_eq!(report.conflict_count(), 1);
        assert_eq!(
            fs::read(destination.path().join("01_IMG_0001.JPG")).unwrap(),
            b"old"
        );
    }

    #[test]
    fn skips_existing_backup_when_not_overwriting() {
        let source = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        let backup = tempfile::tempdir().unwrap();
        let photo = source.path().join("IMG_0001.JPG");
        fs::write(&photo, b"photo").unwrap();
        fs::write(backup.path().join("01_IMG_0001.JPG"), b"old-backup").unwrap();

        let mut importer = Importer::new(
            CopyOptions {
                photo_destination: Some(destination.path().to_path_buf()),
                photo_backup_destination: Some(backup.path().to_path_buf()),
                ..CopyOptions::default()
            },
            naming(),
        );
        let report = importer.import_all(&[media(&photo, None, MediaKind::Photo)]);

        assert_eq!(report.imported_count(), 1);
        assert_eq!(report.conflict_count(), 1);
        assert_eq!(report.imported[0].backup, None);
        assert_eq!(
            fs::read(backup.path().join("01_IMG_0001.JPG")).unwrap(),
            b"old-backup"
        );
    }

    #[test]
    fn overwrites_existing_backup_when_configured() {
        let source = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        let backup = tempfile::tempdir().unwrap();
        let photo = source.path().join("IMG_0001.JPG");
        fs::write(&photo, b"photo").unwrap();
        fs::write(backup.path().join("01_IMG_0001.JPG"), b"old-backup").unwrap();

        let mut importer = Importer::new(
            CopyOptions {
                photo_destination: Some(destination.path().to_path_buf()),
                photo_backup_destination: Some(backup.path().to_path_buf()),
                backup_duplicate_overwrite: true,
                ..CopyOptions::default()
            },
            naming(),
        );
        let report = importer.import_all(&[media(&photo, None, MediaKind::Photo)]);

        assert_eq!(report.imported_count(), 1);
        assert_eq!(report.conflict_count(), 0);
        assert_eq!(
            fs::read(backup.path().join("01_IMG_0001.JPG")).unwrap(),
            b"photo"
        );
    }
}
