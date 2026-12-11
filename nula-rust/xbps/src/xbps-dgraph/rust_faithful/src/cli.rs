//! Command-line interface definitions for xbps-dgraph

use clap::{Parser, Subcommand, ValueEnum, Arg, ArgAction};
use std::path::PathBuf;

/// Output format for graph visualization
#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum OutputFormat {
    Text,
    Dot,
    Json,
}

impl Default for OutputFormat {
    fn default() -> Self {
        OutputFormat::Text
    }
}

/// Main CLI structure
#[derive(Parser, Debug)]
#[command(
    name = "xbps-dgraph",
    version,
    about = "XBPS dependency graph resolver",
    long_about = "Resolve dependencies, compute install order, check conflicts, and visualize dependency graphs for XBPS packages.",
    disable_help_subcommand = true,
    arg_required_else_help = true
)]
pub struct Cli {
    /// Debug mode shown to stderr
    #[arg(short = 'd', long = "debug", global = true)]
    pub debug: bool,

    /// Verbose messages
    #[arg(short = 'v', long = "verbose", global = true)]
    pub verbose: bool,

    /// Repository directory (can be specified multiple times)
    #[arg(short = 'r', long = "repository", global = true, value_name = "DIR")]
    pub repositories: Vec<PathBuf>,

    /// Root directory for package database
    #[arg(long = "rootdir", global = true, value_name = "DIR")]
    pub rootdir: Option<PathBuf>,

    /// Target architecture
    #[arg(long = "arch", global = true, value_name = "ARCH")]
    pub arch: Option<String>,

    /// Show version
    #[arg(short = 'V', long = "version", global = true)]
    pub version: bool,

    /// Operation mode
    #[command(subcommand)]
    pub mode: Mode,
}

impl Cli {
    /// Convert CLI flags to libxbps flags
    pub fn flags(&self) -> u32 {
        let mut flags = 0;
        if self.debug {
            flags |= crate::xbps::XBPS_FLAG_DEBUG as u32;
        }
        if self.verbose {
            flags |= crate::xbps::XBPS_FLAG_VERBOSE as u32;
        }
        flags
    }
}

/// Operation modes
#[derive(Debug, Subcommand)]
pub enum Mode {
    /// Resolve dependencies for a list of packages
    #[command(name = "resolve", alias = "R")]
    Resolve {
        /// Package(s) to resolve dependencies for
        #[arg(required = true, num_args = 1.., value_name = "PKG")]
        packages: Vec<String>,

        /// Show only the resolved package list (no version info)
        #[arg(long = "list-only")]
        list_only: bool,

        /// Ignore missing packages
        #[arg(long = "ignore-missing")]
        ignore_missing: bool,

        /// Output format
        #[arg(long = "format", value_enum, default_value = "text")]
        format: OutputFormat,
    },

    /// Compute installation order for packages
    #[command(name = "install-order", alias = "I")]
    InstallOrder {
        /// Package(s) to compute install order for
        #[arg(required = true, num_args = 1.., value_name = "PKG")]
        packages: Vec<String>,

        /// Show only package names (no versions)
        #[arg(long = "names-only")]
        names_only: bool,

        /// Output format
        #[arg(long = "format", value_enum, default_value = "text")]
        format: OutputFormat,
    },

    /// Check for conflicts in a set of packages
    #[command(name = "check-conflicts", alias = "C")]
    CheckConflicts {
        /// Package(s) to check for conflicts
        #[arg(required = true, num_args = 1.., value_name = "PKG")]
        packages: Vec<String>,

        /// Also check file conflicts (requires package files)
        #[arg(long = "files")]
        check_files: bool,

        /// Output format
        #[arg(long = "format", value_enum, default_value = "text")]
        format: OutputFormat,
    },

    /// Output dependency graph in DOT format for visualization
    #[command(name = "dot", alias = "D")]
    Dot {
        /// Package(s) to include in graph
        #[arg(required = true, num_args = 1.., value_name = "PKG")]
        packages: Vec<String>,

        /// Include reverse dependencies
        #[arg(long = "revdeps")]
        include_revdeps: bool,

        /// Output file (default: stdout)
        #[arg(short = 'o', long = "output")]
        output: Option<PathBuf>,

        /// Graph layout direction
        #[arg(long = "rankdir", value_enum, default_value = "LR")]
        rankdir: RankDir,
    },

    /// List all available packages in repositories
    #[command(name = "list", alias = "L")]
    List {
        /// Filter by package name pattern
        #[arg(value_name = "PATTERN")]
        pattern: Option<String>,

        /// Show package versions
        #[arg(long = "versions")]
        show_versions: bool,
    },

    /// Show package information
    #[command(name = "show", alias = "S")]
    Show {
        /// Package(s) to show information for
        #[arg(required = true, num_args = 1.., value_name = "PKG")]
        packages: Vec<String>,

        /// Show dependencies
        #[arg(long = "deps")]
        show_deps: bool,

        /// Show reverse dependencies
        #[arg(long = "revdeps")]
        show_revdeps: bool,

        /// Show files
        #[arg(long = "files")]
        show_files: bool,
    },
}

/// Graph layout direction
#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum RankDir {
    TB,
    BT,
    LR,
    RL,
}

impl From<RankDir> for &'static str {
    fn from(r: RankDir) -> Self {
        match r {
            RankDir::TB => "TB",
            RankDir::BT => "BT",
            RankDir::LR => "LR",
            RankDir::RL => "RL",
        }
    }
}