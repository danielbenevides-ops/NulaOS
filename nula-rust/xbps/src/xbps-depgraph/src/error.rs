//! Errors produced by the dependency graph.

use thiserror::Error;

pub type Result<T> = std::result::Result<T, DepGraphError>;

#[derive(Debug, Error)]
pub enum DepGraphError {
    #[error("Package not found: {0}")]
    PackageNotFound(String),

    #[error("Circular dependency detected: {0}")]
    CircularDependency(String),

    #[error("Unsatisfiable dependency: {0}")]
    UnsatisfiableDependency(String),

    #[error("Virtual package error: {0}")]
    VirtualPackageError(String),
}
