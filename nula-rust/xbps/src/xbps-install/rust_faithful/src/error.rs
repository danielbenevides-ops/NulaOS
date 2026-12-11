//! Error types for xbps-install

use thiserror::Error;
use std::io;
use std::path::PathBuf;

#[derive(Error, Debug)]
pub enum XbpsInstallError {
    #[error("I/O error: {0}")]
    IoError(#[from] io::Error),

    #[error("Invalid argument: {0}")]
    InvalidArgument(String),

    #[error("Package not found: {0}")]
    PackageNotFound(String),

    #[error("Package already installed: {0}")]
    PackageAlreadyInstalled(String),

    #[error("Repository not found: {0}")]
    RepositoryNotFound(String),

    #[error("Dependency resolution failed: {0}")]
    DependencyResolutionFailed(String),

    #[error("Transaction preparation failed: {0}")]
    TransactionPreparationFailed(String),

    #[error("Transaction commit failed: {0}")]
    TransactionCommitFailed(String),

    #[error("Transaction rollback failed: {0}")]
    TransactionRollbackFailed(String),

    #[error("Package unpacking failed: {0}")]
    UnpackFailed(String),

    #[error("Insufficient disk space: need {need}, have {have}")]
    InsufficientDiskSpace { need: u64, have: u64 },

    #[error("File conflict: {0}")]
    FileConflict(String),

    #[error("Missing dependencies: {0}")]
    MissingDependencies(String),

    #[error("Missing shlibs: {0}")]
    MissingShlibs(String),

    #[error("Conflicting packages: {0}")]
    ConflictingPackages(String),

    #[error("Invalid package format: {0}")]
    InvalidPackageFormat(String),

    #[error("Checksum mismatch for {path}: expected {expected}, got {actual}")]
    ChecksumMismatch { path: PathBuf, expected: String, actual: String },

    #[error("Lock failed: {0}")]
    LockFailed(String),

    #[error("Repository sync failed: {0}")]
    RepoSyncFailed(String),

    #[error("XBPS internal error: {0}")]
    Internal(String),

    #[error("dependency graph error: {0}")]
    DgraphError(#[from] xbps_depgraph::DepGraphError),

    #[error("plist error: {0}")]
    PlistError(#[from] plist::Error),

    #[error("tar error: {0}")]
    TarError(String),

    #[error("hex error: {0}")]
    HexError(#[from] hex::FromHexError),

    #[error("regex error: {0}")]
    RegexError(#[from] regex::Error),

    #[error("UTF-8 error: {0}")]
    Utf8Error(#[from] std::str::Utf8Error),

    #[error("CString error: {0}")]
    CStringError(#[from] std::ffi::NulError),

    #[error("Errno error: {0}")]
    ErrnoError(i32),
}

impl From<i32> for XbpsInstallError {
    fn from(errno: i32) -> Self {
        XbpsInstallError::ErrnoError(errno)
    }
}

pub type Result<T> = std::result::Result<T, XbpsInstallError>;