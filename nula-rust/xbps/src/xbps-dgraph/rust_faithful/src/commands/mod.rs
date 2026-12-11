//! Command implementations for xbps-dgraph

pub mod resolve;
pub mod install_order;
pub mod check_conflicts;
pub mod dot;
pub mod list;
pub mod show;

use crate::error::{Result, XbpsDgraphError};

pub use resolve::resolve_dependencies;
pub use install_order::compute_install_order;
pub use check_conflicts::check_conflicts;
pub use dot::output_dot;
pub use list::list_packages;
pub use show::show_package;