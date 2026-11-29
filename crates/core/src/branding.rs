// SPDX-FileCopyrightText: 2026 Importal contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Product-facing names.
//!
//! This is the single source of truth for the application's name. Changing
//! the product name should almost always be a change to this file plus the
//! binary name in `crates/cli/Cargo.toml`. See `docs/renaming.md`.

/// Human-readable product name.
pub const PRODUCT_NAME: &str = "Importal";

/// Lowercase identifier used for config directories, desktop files and
/// packaging names.
pub const SLUG: &str = "importal";

/// Reverse-DNS application id, used by Wayland and desktop integration.
pub const APP_ID: &str = "io.github.importal.Importal";

/// Name of the installed executable.
pub const BINARY_NAME: &str = "importal";

/// Directory name below the user's config directory.
pub const CONFIG_DIR_NAME: &str = SLUG;

/// One-line description.
pub const DESCRIPTION: &str = "Import photos and videos from removable media";

/// Application version, taken from the package metadata.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
