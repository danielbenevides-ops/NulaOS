//! Error types for xbps-dgraph

use std::fmt;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum XbpsDgraphError {
    #[error("Initialization failed: {0}")]
    InitFailed(String),

    #[error("Invalid argument: {0}")]
    InvalidArgument(String),

    #[error("Internal error: {0}")]
    Internal(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Parse error: {0}")]
    Parse(String),

    #[error("Package not found: {0}")]
    PackageNotFound(String),

    #[error("Version conflict: {0}")]
    VersionConflict(String),

    #[error("File conflict: {0}")]
    FileConflict(String),

    #[error("Circular dependency detected: {0}")]
    CircularDependency(String),

    #[error("Unsatisfiable dependency: {0}")]
    UnsatisfiableDependency(String),

    #[error("Virtual package resolution failed: {0}")]
    VirtualPackageError(String),

    #[error("Alternative package resolution failed: {0}")]
    AlternativePackageError(String),

    #[error("Graph error: {0}")]
    GraphError(String),

    #[error("SAT solver error: {0}")]
    SatSolverError(String),

    #[error("CString conversion error: {0}")]
    CStringError(#[from] std::ffi::NulError),

    #[error("UTF-8 conversion error: {0}")]
    Utf8Error(#[from] std::str::Utf8Error),

    #[error("JSON error: {0}")]
    JsonError(#[from] serde_json::Error),

    #[error("Plist error: {0}")]
    PlistError(#[from] plist::Error),
}

/// Map errors from the shared dependency graph crate onto the existing variants.
impl From<xbps_depgraph::DepGraphError> for XbpsDgraphError {
    fn from(e: xbps_depgraph::DepGraphError) -> Self {
        use xbps_depgraph::DepGraphError as D;
        match e {
            D::PackageNotFound(s) => XbpsDgraphError::PackageNotFound(s),
            D::CircularDependency(s) => XbpsDgraphError::CircularDependency(s),
            D::UnsatisfiableDependency(s) => XbpsDgraphError::UnsatisfiableDependency(s),
            D::VirtualPackageError(s) => XbpsDgraphError::VirtualPackageError(s),
        }
    }
}

impl From<XbpsDgraphError> for std::io::Error {
    fn from(err: XbpsDgraphError) -> Self {
        std::io::Error::new(std::io::ErrorKind::Other, err)
    }
}

pub type Result<T> = std::result::Result<T, XbpsDgraphError>;