//! Command-line interface definitions for xbps-digest

use clap::{Parser, ValueEnum};
use std::path::PathBuf;

/// Main CLI structure
#[derive(Parser, Debug)]
#[command(
    name = "xbps-digest",
    version,
    about = "XBPS utility to generate message digests",
    long_about = None,
    disable_help_subcommand = true,
    arg_required_else_help = false
)]
pub struct Cli {
    /// Selects the digest mode, sha256 (default)
    #[arg(short = 'm', long = "mode", value_enum, default_value_t = DigestMode::Sha256)]
    pub mode: DigestMode,

    /// Show usage
    #[arg(short = 'h', long = "help")]
    pub help: bool,

    /// Show XBPS version
    #[arg(short = 'V', long = "version")]
    pub version: bool,

    /// Files to hash (if empty, reads from stdin)
    #[arg(required = false, num_args = 0..)]
    pub files: Vec<PathBuf>,
}

/// Digest mode
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum DigestMode {
    /// SHA256 (default)
    #[value(name = "sha256")]
    Sha256,
}