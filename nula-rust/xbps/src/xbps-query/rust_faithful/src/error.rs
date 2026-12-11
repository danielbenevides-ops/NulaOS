use thiserror::Error;

#[derive(Debug, Error)]
pub enum PkgDbError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("PLIST parsing error: {0}")]
    Plist(#[from] plist::Error),
    #[error("Invalid data: {0}")]
    InvalidData(String),
    #[error("Package not found: {0}")]
    PackageNotFound(String),
    #[error("System error: {0}")]
    System(i32),
}

#[derive(Debug, Error)]
pub enum RepoError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Repository not found: {0}")]
    NotFound(String),
    #[error("Invalid repository data: {0}")]
    InvalidData(String),
}

#[derive(Debug, Error)]
pub enum XbpsQueryError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Package database error: {0}")]
    PkgDb(#[from] PkgDbError),

    #[error("Repository error: {0}")]
    Repository(#[from] RepoError),

    #[error("Invalid argument: {0}")]
    InvalidArgument(String),

    #[error("Package not found: {0}")]
    PackageNotFound(String),

    #[error("Repository mode required for this operation")]
    RepoModeRequired,

    #[error("Regular expression error: {0}")]
    Regex(#[from] regex::Error),

    #[error("Property not found: {0}")]
    PropertyNotFound(String),

    #[error("UTF-8 conversion error: {0}")]
    Utf8(#[from] std::string::FromUtf8Error),

    #[error("PLIST parsing error: {0}")]
    Plist(#[from] plist::Error),

    #[error("Archive error: {0}")]
    Archive(String),
}

pub type Result<T> = std::result::Result<T, XbpsQueryError>;