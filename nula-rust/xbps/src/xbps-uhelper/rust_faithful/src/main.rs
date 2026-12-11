//! xbps-uhelper - XBPS User Helper Utilities
//!
//! Faithful Rust reconstruction of the C implementation from void-linux/xbps.
//! Preserves all behavior, interfaces, and error semantics.


// NulaOS: alocador mimalloc (feature "mimalloc", desligada por padrão)
#[cfg(feature = "mimalloc")]
#[global_allocator]
static NULA_ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use clap::{Parser, Subcommand, ValueEnum};
use log::{error, info};
use std::path::PathBuf;
use std::process;

mod cli;
mod commands;
mod error;
mod util;
mod xbps;

use crate::error::{Result, XbpsUhelperError};
use crate::cli::{Cli, Mode};

const PROGRAM_NAME: &str = "xbps-uhelper";

fn main() {
    env_logger::init_from_env(env_logger::Env::default().default_filter_or("info"));

    let cli = Cli::parse();

    if cli.version {
        println!("{}", env!("CARGO_PKG_VERSION"));
        process::exit(0);
    }

    // Initialize libxbps handle (only for modes that need it)
    let mut handle = match xbps::Handle::new() {
        Ok(h) => h,
        Err(e) => {
            error!("failed to initialize libxbps: {}", e);
            process::exit(1);
        }
    };

    // Set flags from CLI
    handle.set_flags(cli.flags());

    // Execute the requested mode
    let result = match cli.mode {
        Mode::Arch => commands::arch(&mut handle),
        Mode::BinPkgArch { packages } => commands::binpkgarch(&packages),
        Mode::BinPkgVer { packages } => commands::binpkgver(&packages),
        Mode::CmpVer { v1, v2 } => commands::cmpver(v1, v2, cli.verbose),
        Mode::GetName { args } => commands::getname(&args),
        Mode::GetPkgDepName { deps } => commands::getpkgdepname(&deps),
        Mode::GetPkgDepVersion { deps } => commands::getpkgdepversion(&deps),
        Mode::GetPkgName { pkgvers } => commands::getpkgname(&pkgvers),
        Mode::GetPkgRevision { pkgvers } => commands::getpkgrevision(&pkgvers),
        Mode::GetPkgVersion { pkgvers } => commands::getpkgversion(&pkgvers),
        Mode::GetVersion { args } => commands::getversion(&args),
        Mode::PkgMatch { pkgver, dep } => commands::pkgmatch(pkgver, dep, cli.verbose),
        Mode::RealVersion { pkgvers } => commands::real_version(&mut handle, &pkgvers),
        Mode::Version { pkgvers } => commands::version(&mut handle, &pkgvers),
        Mode::GetSystemDir => commands::getsystemdir(),
        Mode::Digest { files } => commands::digest(&files),
        Mode::Fetch { urls } => commands::fetch(&mut handle, &urls),
    };

    if let Err(e) = result {
        error!("{}", e);
        process::exit(1);
    }
}