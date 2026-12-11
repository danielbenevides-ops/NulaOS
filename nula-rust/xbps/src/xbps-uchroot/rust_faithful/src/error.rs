//! Error types for xbps-uchroot

use thiserror::Error;

/// Result type for xbps-uchroot
pub type Result<T> = std::result::Result<T, XbpsUchrootError>;

/// xbps-uchroot error types
#[derive(Debug, Error)]
pub enum XbpsUchrootError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Invalid argument: {0}")]
    InvalidArgument(String),

    #[error("Namespace error: {0}")]
    NamespaceError(String),

    #[error("Mount error: {0}")]
    MountError(String),

    #[error("Chroot error: {0}")]
    ChrootError(String),

    #[error("Exec error: {0}")]
    ExecError(String),

    #[error("Unsupported platform: {0}")]
    UnsupportedPlatform(String),

    #[cfg(target_os = "linux")]
    #[error("Nix error: {0}")]
    Nix(#[from] nix::Error),

    #[error("CString error: {0}")]
    CString(#[from] std::ffi::NulError),

    #[error("Wait error: {0}")]
    WaitError(String),
}