//! xbps-install - Faithful pure-Rust reconstruction of Void Linux xbps-install
//!
//! This crate implements the xbps-install command, which handles package installation,
//! updates, and transaction management for the XBPS package manager.

pub mod error;
pub mod pkgdb;
pub mod repodata;
pub mod deps;
pub mod transaction;
pub mod unpack;
pub mod scripts;
pub mod install;
pub mod state_cb;
pub mod fetch_cb;
pub mod question;
pub mod util;
pub mod cli;
pub mod xbps;

pub use error::{XbpsInstallError, Result};
pub use pkgdb::{TransactionAction, TransactionItem, TransactionSummary};
pub use transaction::{Transaction, TransactionExecutor};
pub use deps::{DepResolver, ResolvedDeps};
pub use install::{Installer, InstallOptions};
pub use repodata::{RepoData, RepoPackage, fetch_repodata, find_latest_version};
pub use unpack::{unpack_package, remove_package_files, verify_package, extract_package_metadata};
pub use scripts::{run_script, run_scripts, run_install_scripts, run_remove_scripts, run_update_scripts, ScriptAction};
pub use xbps::{PlistDictionary, DictExt, internalize, internalize_from_file, externalize, externalize_to_file, dict_externalize, Handle, XBPS_FLAG_VERBOSE, XBPS_FLAG_DEBUG, strerror};