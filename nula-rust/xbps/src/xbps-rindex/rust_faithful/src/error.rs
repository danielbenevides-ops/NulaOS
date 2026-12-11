//! Error types for xbps-rindex

use std::fmt;
use std::io;
use thiserror::Error;

/// Result type alias for xbps-rindex operations
pub type Result<T> = std::result::Result<T, XbpsRindexError>;

/// Main error type for xbps-rindex
#[derive(Error, Debug)]
pub enum XbpsRindexError {
    #[error("libxbps initialization failed: {0}")]
    InitFailed(String),

    #[error("repository lock failed: {0}")]
    RepoLockFailed(String),

    #[error("repository open failed: {0}")]
    RepoOpenFailed(String),

    #[error("repository not found: {0}")]
    RepoNotFound(String),

    #[error("invalid repository: {0}")]
    InvalidRepo(String),

    #[error("package index error: {0}")]
    IndexError(String),

    #[error("package file error: {0}")]
    PackageFileError(String),

    #[error("signature error: {0}")]
    SignatureError(String),

    #[error("crypto error: {0}")]
    CryptoError(String),

    #[error("archive error: {0}")]
    ArchiveError(String),

    #[error("compression error: {0}")]
    CompressionError(String),

    #[error("I/O error: {0}")]
    IoError(#[from] io::Error),

    #[error("UTF-8 conversion error: {0}")]
    Utf8Error(#[from] std::str::Utf8Error),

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

    #[error("multiple modes specified")]
    MultipleModes,

    #[error("no mode specified")]
    NoMode,

    #[error("missing required argument: {0}")]
    MissingArgument(String),

    #[error("version comparison failed: {0}")]
    VersionCompare(String),
}

impl XbpsRindexError {
    /// Create an error from an errno value
    pub fn from_errno(errno: i32, _context: &str) -> Self {
        use std::io::Error;
        let io_error = Error::from_raw_os_error(errno);
        Self::IoError(io_error)
    }

    /// Check if this is a "file not found" type error
    pub fn is_not_found(&self) -> bool {
        match self {
            Self::FileNotFound(_) => true,
            Self::IoError(e) => e.kind() == io::ErrorKind::NotFound,
            _ => false,
        }
    }

    /// Check if this is a permission error
    pub fn is_permission_denied(&self) -> bool {
        match self {
            Self::PermissionDenied(_) => true,
            Self::IoError(e) => e.kind() == io::ErrorKind::PermissionDenied,
            _ => false,
        }
    }
}

impl From<plist::Error> for XbpsRindexError {
    fn from(err: plist::Error) -> Self {
        Self::Internal(format!("plist error: {}", err))
    }
}

impl From<bzip2::Compression> for XbpsRindexError {
    fn from(err: bzip2::Compression) -> Self {
        Self::CompressionError(format!("bzip2 compression error: {:?}", err))
    }
}

impl From<std::ffi::NulError> for XbpsRindexError {
    fn from(err: std::ffi::NulError) -> Self {
        Self::InvalidArgument(format!("null byte in string: {}", err))
    }
}

impl From<ring::error::Unspecified> for XbpsRindexError {
    fn from(err: ring::error::Unspecified) -> Self {
        Self::CryptoError(err.to_string())
    }
}

impl From<base64::DecodeError> for XbpsRindexError {
    fn from(err: base64::DecodeError) -> Self {
        Self::CryptoError(err.to_string())
    }
}