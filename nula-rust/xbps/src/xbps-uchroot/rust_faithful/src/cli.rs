//! Command-line interface definitions for xbps-uchroot

use clap::Parser;
use std::path::PathBuf;

/// Main CLI structure
#[derive(Parser, Debug)]
#[command(
    name = "xbps-uchroot",
    version,
    about = "XBPS utility to chroot and bind mount with Linux namespaces",
    long_about = None,
    disable_help_subcommand = true,
    arg_required_else_help = false
)]
pub struct Cli {
    /// Bind mounts <src> into <dir>/<dest> (read-only)
    #[arg(short = 'B', long = "bind-ro", value_name = "SRC:DEST", action = clap::ArgAction::Append)]
    pub bind_ro: Vec<String>,

    /// Bind mounts <src> into <dir>/<dest> (read-write)
    #[arg(short = 'b', long = "bind-rw", value_name = "SRC:DEST", action = clap::ArgAction::Append)]
    pub bind_rw: Vec<String>,

    /// Creates a tempdir and mounts <dir> read-only via overlayfs
    #[arg(short = 'O', long = "overlayfs")]
    pub overlayfs: bool,

    /// Creates a tempdir and mounts <dir> on tmpfs (for use with -O)
    #[arg(short = 't', long = "tmpfs")]
    pub tmpfs: bool,

    /// Options to be passed to the tmpfs mount (for use with -t)
    #[arg(short = 'o', long = "options", value_name = "OPTS")]
    pub tmpfs_opts: Option<String>,

    /// Show XBPS version
    #[arg(short = 'V', long = "version")]
    pub version: bool,

    /// Show usage
    #[arg(short = 'h', long = "help")]
    pub help: bool,

    /// Chroot directory
    #[arg(required = false)]
    pub chroot_dir: Option<PathBuf>,

    /// Command to execute
    #[arg(required = false)]
    pub command: Option<String>,

    /// Command arguments
    #[arg(required = false, num_args = 0..)]
    pub command_args: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct BindMount {
    pub src: String,
    pub dest: String,
    pub ro: bool,
}

impl Cli {
    pub fn bind_mounts(&self) -> Vec<BindMount> {
        let mut mounts = Vec::new();
        
        for bm in &self.bind_ro {
            if let Some(mount) = parse_bind_mount(bm, true) {
                mounts.push(mount);
            }
        }
        
        for bm in &self.bind_rw {
            if let Some(mount) = parse_bind_mount(bm, false) {
                mounts.push(mount);
            }
        }
        
        mounts
    }
}

fn parse_bind_mount(s: &str, ro: bool) -> Option<BindMount> {
    let parts: Vec<&str> = s.splitn(2, ':').collect();
    if parts.len() == 2 && !parts[0].is_empty() && !parts[1].is_empty() {
        Some(BindMount {
            src: parts[0].to_string(),
            dest: parts[1].to_string(),
            ro,
        })
    } else {
        None
    }
}