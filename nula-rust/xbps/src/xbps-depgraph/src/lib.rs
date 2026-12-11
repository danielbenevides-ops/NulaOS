//! xbps-depgraph — small shared library for the NulaOS XBPS Rust tools.
//!
//! Holds the package dependency graph (formerly `xbps-dgraph/src/graph.rs`)
//! and the dewey version comparison from libxbps (`lib/external/dewey.c`),
//! so that `xbps-dgraph` and `xbps-install` no longer reach into each
//! other's source trees.

pub mod error;
pub mod graph;
pub mod version;
pub mod fulldeptree;

pub use error::{DepGraphError, Result};
