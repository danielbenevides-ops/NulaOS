//! xbps-fbulk - XBPS fast bulk build utility
//!
//! Faithful Rust reconstruction of the C implementation from void-linux/xbps.
//! Preserves all behavior, interfaces, and error semantics.


// NulaOS: alocador mimalloc (feature "mimalloc", desligada por padrão)
#[cfg(feature = "mimalloc")]
#[global_allocator]
static NULA_ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use clap::{Parser, CommandFactory};
use log::error;
use std::path::PathBuf;
use std::process;

mod cli;
mod error;
mod bulk;

use crate::error::{Result, XbpsFbulkError};
use crate::cli::Cli;

fn main() {
    env_logger::init_from_env(env_logger::Env::default().default_filter_or("info"));

    let cli = Cli::parse();

    if cli.version {
        println!("{}", env!("CARGO_PKG_VERSION"));
        process::exit(0);
    }

    if cli.help {
        Cli::command().print_help().unwrap();
        println!();
        process::exit(0);
    }

    if let Err(e) = run(cli) {
        error!("{}", e);
        process::exit(1);
    }
}

fn run(cli: Cli) -> Result<()> {
    let void_packages = cli.void_packages.ok_or_else(|| 
        XbpsFbulkError::InvalidArgument("missing void-packages path".to_string()))?;
    
    // Make path absolute
    let void_packages = if void_packages.is_absolute() {
        void_packages
    } else {
        std::env::current_dir()?.join(void_packages)
    };

    let void_packages = std::fs::canonicalize(&void_packages)
        .map_err(|e| XbpsFbulkError::InvalidArgument(format!("realpath void-packages: {}", e)))?;

    // Check masterdir is initialized
    let masterdir_init = void_packages.join("masterdir/.xbps_chroot_init");
    if !masterdir_init.exists() {
        return Err(XbpsFbulkError::InvalidArgument(
            format!("{} not initialized, run binary-bootstrap first", void_packages.display())
        ));
    }

    // Setup log directory
    let log_dir = if let Some(logdir) = cli.logdir {
        std::fs::canonicalize(logdir)?
    } else {
        let cwd = std::env::current_dir()?;
        let logdir = cwd.join(format!("fbulk-log.{}", std::process::id()));
        std::fs::create_dir_all(&logdir)?;
        std::fs::canonicalize(logdir)?
    };

    // Create subdirectories
    for subdir in &["good", "bad", "run", "deps", "skipped"] {
        std::fs::create_dir_all(log_dir.join(subdir))?;
    }

    bulk::run_bulk(
        &void_packages,
        &log_dir,
        &cli.packages,
        cli.jobs,
        cli.verbose,
        cli.system,
    )
}