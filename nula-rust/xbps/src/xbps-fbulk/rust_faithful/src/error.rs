//! Error types for xbps-fbulk

use thiserror::Error;

/// Result type for xbps-fbulk
pub type Result<T> = std::result::Result<T, XbpsFbulkError>;

/// xbps-fbulk error types
#[derive(Debug, Error)]
pub enum XbpsFbulkError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Invalid argument: {0}")]
    InvalidArgument(String),

    #[error("Process error: {0}")]
    ProcessError(String),

    #[error("JSON error: {0}")]
    JsonError(#[from] serde_json::Error),

    #[error("Package not found: {0}")]
    PackageNotFound(String),
}