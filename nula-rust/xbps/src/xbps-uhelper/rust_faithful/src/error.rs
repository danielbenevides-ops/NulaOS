//! Error types for xbps-uhelper

use std::fmt;
use std::io;
use thiserror::Error;

/// Result type alias for xbps-uhelper operations
pub type Result<T> = std::result::Result<T, XbpsUhelperError>;

/// Main error type for xbps-uhelper
#[derive(Error, Debug)]
pub enum XbpsUhelperError {
    #[error("libxbps initialization failed: {0}")]
    InitFailed(String),

    #[error("package not found: {0}")]
    PackageNotFound(String),

    #[error("invalid package string: {0}")]
    InvalidPackageString(String),

    #[error("invalid dependency string: {0}")]
    InvalidDependencyString(String),

    #[error("version comparison failed: {0}")]
    VersionCompare(String),

    #[error("SHA256 computation failed: {0}")]
    Sha256Error(String),

    #[error("fetch failed: {0}")]
    FetchError(String),

    #[error("I/O error: {0}")]
    IoError(#[from] io::Error),

    #[error("UTF-8 conversion error: {0}")]
    Utf8Error(#[from] std::str::Utf8Error),

    #[error("nul byte in string: {0}")]
    NulError(#[from] std::ffi::NulError),

    #[error("path error: {0}")]
    PathError(String),

    #[error("invalid argument: {0}")]
    InvalidArgument(String),

    #[error("permission denied: {0}")]
    PermissionDenied(String),

    #[error("file not found: {0}")]
    FileNotFound(String),

    #[error("operation not supported: {0}")]
    NotSupported(String),

    #[error("internal error: {0}")]
    Internal(String),

    #[error("XBPS library error: {code}: {message}")]
    XbpsError { code: i32, message: String },
}

impl XbpsUhelperError {
    /// Create an error from an errno value
    pub fn from_errno(errno: i32, context: &str) -> Self {
        use std::io::Error;
        let io_error = Error::from_raw_os_error(errno);
        Self::IoError(io_error)
    }
}