//! xbps-uchroot - XBPS utility to chroot and bind mount with Linux namespaces
//!
//! Faithful Rust reconstruction of the C implementation from void-linux/xbps.
//! Preserves all behavior, interfaces, and error semantics.

use clap::{Parser, CommandFactory};
use log::error;
use std::fs;
use std::path::PathBuf;
use std::process;

mod cli;
mod error;
mod linux_impl;

use crate::error::{Result, XbpsUchrootError};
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
    let chroot_dir = cli.chroot_dir.ok_or_else(|| 
        XbpsUchrootError::InvalidArgument("missing chroot directory".to_string()))?;
    let cmd = cli.command.ok_or_else(|| 
        XbpsUchrootError::InvalidArgument("missing command".to_string()))?;
    let cmd_args = cli.command_args;

    // Never allow chrootdir == /
    if chroot_dir == PathBuf::from("/") {
        return Err(XbpsUchrootError::InvalidArgument(
            "/ is not allowed to be used as chrootdir".to_string(),
        ));
    }

    // Make chrootdir absolute
    let chroot_dir = if chroot_dir.is_absolute() {
        chroot_dir
    } else {
        std::env::current_dir()?.join(chroot_dir)
    };

    let chroot_dir = fs::canonicalize(&chroot_dir)
        .map_err(|e| XbpsUchrootError::InvalidArgument(format!("realpath rootdir: {}", e)))?;

    #[cfg(target_os = "linux")]
    {
        linux_impl::run_uchroot(&chroot_dir, &cmd, &cmd_args, &cli.bind_ro, &cli.bind_rw, cli.overlayfs, cli.tmpfs, cli.tmpfs_opts)
    }

    #[cfg(not(target_os = "linux"))]
    {
        Err(XbpsUchrootError::UnsupportedPlatform(
            "xbps-uchroot requires Linux with namespace support".to_string()
        ))
    }
}