//! Command-line interface definitions for xbps-fbulk

use clap::Parser;
use std::path::PathBuf;

/// Main CLI structure
#[derive(Parser, Debug)]
#[command(
    name = "xbps-fbulk",
    version,
    about = "XBPS utility to perform a fast bulk build of void-packages",
    long_about = None,
    disable_help_subcommand = true,
    arg_required_else_help = false
)]
pub struct Cli {
    /// Number of parallel builds
    #[arg(short = 'j', long = "jobs", default_value = "1")]
    pub jobs: usize,

    /// Path to store logs
    #[arg(short = 'l', long = "logdir", value_name = "PATH")]
    pub logdir: Option<PathBuf>,

    /// System rebuild mode
    #[arg(short = 's', long = "system")]
    pub system: bool,

    /// Enable verbose mode
    #[arg(short = 'v', long = "verbose")]
    pub verbose: bool,

    /// Show XBPS version
    #[arg(short = 'V', long = "version")]
    pub version: bool,

    /// Show usage
    #[arg(short = 'h', long = "help")]
    pub help: bool,

    /// Path to void-packages
    #[arg(required = false)]
    pub void_packages: Option<PathBuf>,

    /// Packages to build
    #[arg(required = false, num_args = 0..)]
    pub packages: Vec<String>,
}