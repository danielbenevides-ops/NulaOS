//! Error types for xbps-fetch

use thiserror::Error;

#[derive(Error, Debug)]
pub enum XbpsFetchError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("URL parse error: {0}")]
    UrlParse(#[from] url::ParseError),

    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("UTF-8 conversion error: {0}")]
    Utf8(#[from] std::string::FromUtf8Error),

    #[error("Base64 decode error: {0}")]
    Base64Decode(#[from] base64::DecodeError),

    #[error("Checksum mismatch: expected {expected}, got {actual}")]
    ChecksumMismatch { expected: String, actual: String },

    #[error("Signature verification failed: {0}")]
    SignatureVerification(String),

    #[error("Invalid repodata: {0}")]
    InvalidRepodata(String),

    #[error("Package not found in repository: {0}")]
    PackageNotFound(String),

    #[error("Download failed: {0}")]
    DownloadFailed(String),

    #[error("Resume not supported by server")]
    ResumeNotSupported,

    #[error("Interrupted")]
    Interrupted,

    #[error("Invalid argument: {0}")]
    InvalidArgument(String),

    #[error("Crypto error: {0}")]
    Crypto(String),

    #[error("Timeout: {0}")]
    Timeout(String),

    #[error("Invalid file format: {0}")]
    InvalidFileFormat(String),
}

pub type Result<T> = std::result::Result<T, XbpsFetchError>;