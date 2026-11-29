// SPDX-FileCopyrightText: 2026 Importal contributors
// SPDX-License-Identifier: GPL-3.0-or-later

use thiserror::Error;

/// Errors produced by the core library.
#[derive(Debug, Error)]
pub enum Error {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("configuration error: {0}")]
    Config(String),

    #[error("unable to walk the source: {0}")]
    Walk(#[from] walkdir::Error),
}

/// Convenience result type for the core library.
pub type Result<T> = std::result::Result<T, Error>;
