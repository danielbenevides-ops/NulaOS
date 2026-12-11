//! Error types for xbps-digest

use thiserror::Error;

/// Result type for xbps-digest
pub type Result<T> = std::result::Result<T, XbpsDigestError>;

/// xbps-digest error types
#[derive(Debug, Error)]
pub enum XbpsDigestError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Invalid argument: {0}")]
    InvalidArgument(String),

    #[error("Unsupported digest mode: {0}")]
    UnsupportedMode(String),
}