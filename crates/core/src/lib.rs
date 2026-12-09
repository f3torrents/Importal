// SPDX-FileCopyrightText: 2026 Importal contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Core library for Importal.
//!
//! The library is intentionally UI-independent and uses functional crate
//! names so the product can be renamed without a workspace-wide refactor.

pub mod branding;
pub mod config;
pub mod copy;
pub mod error;
pub mod fileformats;
pub mod metadata;
pub mod metadata_cache;
pub mod naming;
pub mod scan;
pub mod state;
pub mod thumbnail;
pub mod xmp;

pub use config::{AccentColor, Config, GridDensity};
pub use copy::{
    CopyError, CopyOptions, ImportFailure, ImportReport, ImportedFile, Importer, SkippedFile,
};
pub use error::{Error, Result};
pub use metadata::{read_metadata, MediaMetadata, MetadataSource};
pub use metadata_cache::MetadataCache;
pub use naming::{GeneratedName, NameGenerator, NamingConfig, NamingError};
pub use scan::{scan, ScanOptions, ScanReport, ScannedMedia};
pub use state::{ImportRecord, StateDb, StateError, StoredImport};
pub use thumbnail::{ThumbnailCache, ThumbnailError};
