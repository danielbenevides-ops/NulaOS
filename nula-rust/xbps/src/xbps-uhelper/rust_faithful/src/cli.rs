//! Command-line interface definitions for xbps-uhelper

use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

/// Main CLI structure
#[derive(Parser, Debug)]
#[command(
    name = "xbps-uhelper",
    version,
    about = "XBPS user helper utilities",
    long_about = None,
    disable_help_subcommand = true,
    arg_required_else_help = true
)]
pub struct Cli {
    /// Path to confdir (xbps.d)
    #[arg(short = 'C', long = "config")]
    pub config: Option<PathBuf>,

    /// Debug mode shown to stderr
    #[arg(short = 'd', long = "debug")]
    pub debug: bool,

    /// Full path to rootdir
    #[arg(short = 'r', long = "rootdir")]
    pub rootdir: Option<PathBuf>,

    /// Verbose messages
    #[arg(short = 'v', long = "verbose")]
    pub verbose: bool,

    /// Show XBPS version
    #[arg(short = 'V', long = "version")]
    pub version: bool,

    /// Mode of operation
    #[command(subcommand)]
    pub mode: Mode,
}

impl Cli {
    /// Convert CLI flags to libxbps flags
    pub fn flags(&self) -> u32 {
        let mut flags: u32 = 0;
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
    /// Prints the configured XBPS architecture
    #[command(name = "arch")]
    Arch,

    /// Prints the architecture of binpkg names
    #[command(name = "binpkgarch")]
    BinPkgArch {
        /// Package files
        #[arg(required = true, num_args = 1..)]
        packages: Vec<String>,
    },

    /// Prints the pkgver of binpkg names
    #[command(name = "binpkgver")]
    BinPkgVer {
        /// Package files
        #[arg(required = true, num_args = 1..)]
        packages: Vec<String>,
    },

    /// Compare two version strings
    #[command(name = "cmpver")]
    CmpVer {
        /// First version
        v1: String,
        /// Second version
        v2: String,
    },

    /// Prints pkgname from pkgvers or dependencies
    #[command(name = "getname")]
    GetName {
        /// Package versions or dependencies
        #[arg(required = true, num_args = 1..)]
        args: Vec<String>,
    },

    /// Prints pkgname from dependencies
    #[command(name = "getpkgdepname")]
    GetPkgDepName {
        /// Dependencies
        #[arg(required = true, num_args = 1..)]
        deps: Vec<String>,
    },

    /// Prints version constraint from dependencies
    #[command(name = "getpkgdepversion")]
    GetPkgDepVersion {
        /// Dependencies
        #[arg(required = true, num_args = 1..)]
        deps: Vec<String>,
    },

    /// Prints pkgname from pkgvers
    #[command(name = "getpkgname")]
    GetPkgName {
        /// Package versions
        #[arg(required = true, num_args = 1..)]
        pkgvers: Vec<String>,
    },

    /// Prints revision from pkgvers
    #[command(name = "getpkgrevision")]
    GetPkgRevision {
        /// Package versions
        #[arg(required = true, num_args = 1..)]
        pkgvers: Vec<String>,
    },

    /// Prints version from pkgvers
    #[command(name = "getpkgversion")]
    GetPkgVersion {
        /// Package versions
        #[arg(required = true, num_args = 1..)]
        pkgvers: Vec<String>,
    },

    /// Prints version from patterns or pkgvers
    #[command(name = "getversion")]
    GetVersion {
        /// Package versions or dependencies
        #[arg(required = true, num_args = 1..)]
        args: Vec<String>,
    },

    /// Match pkgver against dependency
    #[command(name = "pkgmatch")]
    PkgMatch {
        /// Package version
        pkgver: String,
        /// Dependency pattern
        dep: String,
    },

    /// Prints version of installed real packages
    #[command(name = "real-version")]
    RealVersion {
        /// Package names
        #[arg(required = true, num_args = 1..)]
        pkgvers: Vec<String>,
    },

    /// Prints version of installed packages
    #[command(name = "version")]
    Version {
        /// Package names
        #[arg(required = true, num_args = 1..)]
        pkgvers: Vec<String>,
    },

    /// Prints the system xbps.d directory
    #[command(name = "getsystemdir")]
    GetSystemDir,

    /// Prints SHA256 hashes for specified files
    #[command(name = "digest")]
    Digest {
        /// Files to hash
        #[arg(required = true, num_args = 1..)]
        files: Vec<PathBuf>,
    },

    /// Fetch a file from specified URL
    #[command(name = "fetch")]
    Fetch {
        /// URLs to fetch
        #[arg(required = true, num_args = 1..)]
        urls: Vec<String>,
    },
}