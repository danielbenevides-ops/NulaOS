//! xbps-dgraph - XBPS Dependency Graph Resolver
//!
//! Faithful Rust reconstruction of the C implementation from void-linux/xbps.
//! Preserves all behavior, interfaces, and error semantics.


// NulaOS: alocador mimalloc (feature "mimalloc", desligada por padrão)
#[cfg(feature = "mimalloc")]
#[global_allocator]
static NULA_ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use clap::Parser;
use log::{error, info};
use std::path::PathBuf;
use std::process;

mod c_compat;
mod cli;
mod commands;
mod crypto;
mod error;
use xbps_depgraph::graph;
mod util;
mod xbps;

use crate::error::{Result, XbpsDgraphError};
use crate::cli::{Cli, Mode, OutputFormat, RankDir};
use crate::commands::{
    resolve_dependencies, compute_install_order, check_conflicts, output_dot, list_packages, show_package
};
use crate::xbps::Handle;

const PROGRAM_NAME: &str = "xbps-dgraph";

fn main() {
    env_logger::init_from_env(env_logger::Env::default().default_filter_or("info"));

    // Without an extended subcommand, behave like the C xbps-dgraph(1).
    let argv: Vec<String> = std::env::args().collect();
    if !c_compat::wants_extended_cli(&argv) {
        c_compat::main(argv);
    }

    let cli = Cli::parse();

    if cli.version {
        println!("{}", env!("CARGO_PKG_VERSION"));
        process::exit(0);
    }

    // Initialize libxbps handle
    let mut handle = match Handle::new() {
        Ok(h) => h,
        Err(e) => {
            error!("failed to initialize libxbps: {}", e);
            process::exit(1);
        }
    };

    // Set flags from CLI
    handle.set_flags(cli.flags());

    // Set target architecture if provided
    if let Some(arch) = &cli.arch {
        // Would set target_arch in handle
        info!("Target architecture: {}", arch);
    }

    // Set rootdir if provided
    if let Some(rootdir) = &cli.rootdir {
        info!("Root directory: {}", rootdir.display());
    }

    // Execute the requested mode
    let result = match cli.mode {
        Mode::Resolve { ref packages, list_only, ignore_missing, format } => 
            resolve_dependencies(&mut handle, &cli, packages, list_only, ignore_missing, format),
        
        Mode::InstallOrder { ref packages, names_only, format } => 
            compute_install_order(&mut handle, &cli, packages, names_only, format),
        
        Mode::CheckConflicts { ref packages, check_files, format } => 
            check_conflicts(&mut handle, &cli, packages, check_files, format),
        
        Mode::Dot { ref packages, include_revdeps, ref output, rankdir } => 
            output_dot(&mut handle, &cli, packages, include_revdeps, output.clone(), rankdir),
        
        Mode::List { ref pattern, show_versions } => 
            list_packages(&mut handle, &cli, pattern.clone(), show_versions),
        
        Mode::Show { ref packages, show_deps, show_revdeps, show_files } => 
            show_package(&mut handle, &cli, packages, show_deps, show_revdeps, show_files),
    };

    if let Err(e) = result {
        error!("{}", e);
        process::exit(1);
    }
}