use std::path::PathBuf;

/// Errors produced by the core crate and by providers.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("I/O error at {path}: {source}")]
    IoAt {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("cache database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("could not move to trash: {0}")]
    Trash(String),
    #[error("provider {provider}: {message}")]
    Provider { provider: String, message: String },
    #[error("invalid package {name:?}: {reason}")]
    InvalidPackage { name: String, reason: String },
    #[error("{0}")]
    Refused(String),
}

/// Result alias using [`Error`].
pub type Result<T, E = Error> = std::result::Result<T, E>;
