//! xbps-rindex - XBPS Repository Index Management Tool
//!
//! Rust reconstruction of bin/xbps-rindex from void-linux/xbps.
//! Same command line and exit codes as the C tool.


// NulaOS: alocador mimalloc (feature "mimalloc", desligada por padrão)
#[cfg(feature = "mimalloc")]
#[global_allocator]
static NULA_ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::path::PathBuf;
use std::process;

mod cli;
mod commands;
mod crypto;
mod error;
mod repo;
mod repodata;
mod util;
mod xbps;

use crate::cli::Mode;
// xbps.rs (emulated libxbps, used by sign) refers to these at the crate root
#[allow(unused_imports)]
use crate::error::{Result, XbpsRindexError};

/// XBPS release this tool tracks (C: XBPS_RELVER)
const XBPS_RELVER: &str = "0.60.7";

fn usage(fail: bool) -> ! {
    print!("{}", cli::USAGE);
    process::exit(if fail { 1 } else { 0 });
}

fn main() {
    let cli = match cli::parse(std::env::args().skip(1)) {
        Ok(c) => c,
        Err(msg) => {
            eprintln!("xbps-rindex: {}", msg);
            usage(true);
        }
    };
    if cli.help {
        usage(false);
    }
    if cli.version {
        println!("{}", XBPS_RELVER);
        process::exit(0);
    }
    if cli.args.is_empty() || cli.modes.is_empty() {
        usage(true);
    }
    let mut modes = cli.modes.clone();
    modes.dedup();
    if modes.iter().any(|m| *m != modes[0]) {
        eprintln!("ERROR: Only one mode can be specified: add, clean, remove-obsoletes, sign or sign-pkg.");
        process::exit(1);
    }

    let compression = cli.compression.as_deref();
    let rv = match modes[0] {
        Mode::Add => commands::index::index_add(&cli.args, cli.force, compression),
        Mode::Clean => commands::index::index_clean(&cli.args[0], cli.hashcheck, compression, cli.debug),
        Mode::RemoveObsoletes => commands::remove_obsoletes::remove_obsoletes(&cli.args[0], cli.verbose),
        Mode::Sign | Mode::SignPkg => run_sign(&cli, modes[0]),
    };
    process::exit(rv);
}

/// Signing still goes through the older emulated-libxbps code path.
fn run_sign(cli: &cli::Cli, mode: Mode) -> i32 {
    let mut flags = 0u32;
    if cli.debug {
        flags |= xbps::XBPS_FLAG_DEBUG as u32;
    }
    if cli.verbose {
        flags |= xbps::XBPS_FLAG_VERBOSE as u32;
    }
    let mut handle = match xbps::Handle::new() {
        Ok(h) => h,
        Err(e) => {
            eprintln!("ERROR: failed to initialize libxbps: {}", e);
            return 1;
        }
    };
    handle.set_flags(flags);
    let privkey = cli.privkey.as_ref().map(PathBuf::from);
    let r = match mode {
        Mode::Sign => commands::sign::sign_repo(
            &mut handle,
            std::path::Path::new(&cli.args[0]),
            privkey,
            cli.signedby.clone(),
            cli.compression.clone(),
        ),
        _ => {
            let pkgs: Vec<PathBuf> = cli.args.iter().map(PathBuf::from).collect();
            commands::sign::sign_pkgs(&mut handle, &pkgs, privkey, cli.force)
        }
    };
    match r {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("ERROR: {}", e);
            1
        }
    }
}
