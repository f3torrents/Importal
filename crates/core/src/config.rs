// SPDX-FileCopyrightText: 2026 Importal contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! User configuration.
//!
//! The configuration format is TOML and lives below the XDG config directory.
//! It is intentionally independent of the original Python application's
//! QSettings file; an importer can be added later.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::branding;
use crate::error::{Error, Result};
use crate::fileformats::DEFAULT_IGNORED_DIRECTORIES;
use crate::naming::NamingConfig;

/// Base-level device folders that are scanned by default. These mirror the
/// defaults used by Rapid Photo Downloader.
pub const DEFAULT_FOLDERS_TO_SCAN: &[&str] = &["DCIM", "PRIVATE", "MP_ROOT"];

/// Accent color used by the desktop interface.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AccentColor {
    #[default]
    Orange,
    Blue,
    Green,
    Purple,
    Pink,
    Custom,
}

impl AccentColor {
    pub fn colors(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Self::Orange => ("#f28c28", "#ff9f45", "#d97714", "#1f1f1f"),
            Self::Blue => ("#3584e4", "#62a0ea", "#1c71d8", "#ffffff"),
            Self::Green => ("#2ec27e", "#57d9a3", "#26a269", "#0f1f18"),
            Self::Purple => ("#9141ac", "#c061cb", "#813d9c", "#ffffff"),
            Self::Pink => ("#e43991", "#f062a8", "#c01c7c", "#ffffff"),
            // Custom colors are resolved against `Config::accent_custom_color`.
            Self::Custom => ("#f28c28", "#ff9f45", "#d97714", "#1f1f1f"),
        }
    }
}

/// Thumbnail grid density.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum GridDensity {
    Compact,
    Normal,
    #[default]
    Large,
}

impl GridDensity {
    pub fn thumbnail_size(self) -> u32 {
        match self {
            Self::Compact => 140,
            Self::Normal => 200,
            Self::Large => 300,
        }
    }

    pub fn card_width(self) -> i32 {
        match self {
            Self::Compact => 150,
            Self::Normal => 215,
            Self::Large => 320,
        }
    }
}

/// What to do when a destination file already exists.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ConflictResolution {
    /// Leave the existing destination untouched and skip the source file.
    #[default]
    Skip,
    /// Append a numeric suffix until a free destination name is found.
    AddIdentifier,
}

/// User-editable configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Default destination for photos.
    pub photo_destination: Option<PathBuf>,

    /// Default destination for videos.
    pub video_destination: Option<PathBuf>,

    /// Optional backup destination for photos.
    pub photo_backup_destination: Option<PathBuf>,

    /// Optional backup destination for videos.
    pub video_backup_destination: Option<PathBuf>,

    /// Verify copied file sizes before committing them.
    pub verify_copies: bool,

    /// Hide JPEGs that have a RAW counterpart during scanning.
    pub ignore_jpeg_when_raw_exists: bool,

    /// Follow symbolic links while scanning.
    pub follow_symlinks: bool,

    /// Eject the source device after a successful import.
    pub eject_after_import: bool,

    /// Directory names that should never be scanned.
    pub ignored_directories: Vec<String>,

    /// Only scan the base folders listed in `folders_to_scan`.
    pub scan_specific_folders: bool,

    /// Base-level folders that should be scanned for photos and videos.
    pub folders_to_scan: Vec<String>,

    /// What to do when a destination file already exists.
    pub conflict_resolution: ConflictResolution,

    /// Overwrite an existing file at the backup destination instead of
    /// skipping the backup copy.
    pub backup_duplicate_overwrite: bool,

    /// Filename and subfolder generation preferences.
    pub naming: NamingConfig,

    /// Thumbnail grid density.
    pub grid_density: GridDensity,

    /// Accent color for the desktop interface.
    pub accent_color: AccentColor,

    /// Custom accent color as `#rrggbb`, used when `accent_color` is `Custom`.
    pub accent_custom_color: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            photo_destination: None,
            video_destination: None,
            photo_backup_destination: None,
            video_backup_destination: None,
            verify_copies: true,
            ignore_jpeg_when_raw_exists: false,
            follow_symlinks: false,
            eject_after_import: false,
            ignored_directories: DEFAULT_IGNORED_DIRECTORIES
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
            scan_specific_folders: true,
            folders_to_scan: DEFAULT_FOLDERS_TO_SCAN
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
            conflict_resolution: ConflictResolution::Skip,
            backup_duplicate_overwrite: false,
            naming: NamingConfig::default(),
            grid_density: GridDensity::default(),
            accent_color: AccentColor::default(),
            accent_custom_color: "#f28c28".to_owned(),
        }
    }
}

impl Config {
    /// Return the configuration file path.
    pub fn path() -> Result<PathBuf> {
        let base = dirs::config_dir().ok_or_else(|| {
            Error::Config("unable to determine the user configuration directory".into())
        })?;
        Ok(base.join(branding::CONFIG_DIR_NAME).join("config.toml"))
    }

    /// Load the configuration, returning defaults when no file exists.
    pub fn load() -> Result<Self> {
        let path = Self::path()?;
        match fs::read_to_string(&path) {
            Ok(contents) => toml::from_str(&contents)
                .map_err(|error| Error::Config(format!("{}: {error}", path.display()))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(Error::Io(error)),
        }
    }

    /// Save the configuration, creating the parent directory if needed.
    pub fn save(&self) -> Result<()> {
        let path = Self::path()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let contents = toml::to_string_pretty(self).map_err(|error| {
            Error::Config(format!("unable to serialize configuration: {error}"))
        })?;
        fs::write(path, contents)?;
        Ok(())
    }

    /// Create a configuration file with default values if it does not exist.
    ///
    /// Returns the path and whether a file was created.
    pub fn init() -> Result<(PathBuf, bool)> {
        let path = Self::path()?;
        if path.exists() {
            return Ok((path, false));
        }
        Self::default().save()?;
        Ok((path, true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_toml() {
        let config = Config {
            photo_destination: Some("/photos".into()),
            ignore_jpeg_when_raw_exists: true,
            accent_color: AccentColor::Custom,
            accent_custom_color: "#336699".to_owned(),
            ..Config::default()
        };
        let text = toml::to_string_pretty(&config).unwrap();
        let decoded: Config = toml::from_str(&text).unwrap();
        assert_eq!(decoded.photo_destination, config.photo_destination);
        assert!(decoded.ignore_jpeg_when_raw_exists);
        assert_eq!(decoded.accent_color, AccentColor::Custom);
        assert_eq!(decoded.accent_custom_color, "#336699");
        assert!(decoded
            .ignored_directories
            .contains(&".thumbnails".to_owned()));
    }
}
