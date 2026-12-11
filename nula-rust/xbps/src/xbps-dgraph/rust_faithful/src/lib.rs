//! xbps-dgraph - XBPS Dependency Graph Resolver Library
//!
//! This library provides the core functionality for resolving XBPS package dependencies,
//! computing installation order, checking conflicts, and visualizing dependency graphs.

pub mod cli;
pub mod commands;
pub mod crypto;
pub mod error;
pub use xbps_depgraph::graph;
pub mod util;
pub mod xbps;

pub use error::{Result, XbpsDgraphError};
pub use xbps::Handle;