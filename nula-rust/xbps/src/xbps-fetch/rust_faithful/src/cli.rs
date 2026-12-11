//! CLI argument parsing for xbps-fetch

use clap::{Parser, ValueEnum};
use std::path::PathBuf;

#[derive(Parser, Debug, Clone)]
#[command(name = "xbps-fetch", version, about = "XBPS file fetcher - HTTP/HTTPS/FTP with resume and verification", disable_version_flag = true)]
pub struct Cli {
    /// Repository URL to fetch from
    #[arg(value_name = "REPOSITORY", index = 1)]
    pub repository: String,

    /// Packages to fetch
    #[arg(value_name = "PACKAGE", num_args = 0.., index = 2)]
    pub packages: Vec<String>,

    /// Root directory for cache
    #[arg(short = 'r', long = "rootdir", value_name = "DIR", default_value = "/var/cache/xbps")]
    pub rootdir: PathBuf,

    /// Output directory for downloaded packages
    #[arg(short = 'o', long = "output", value_name = "DIR")]
    pub output_dir: Option<PathBuf>,

    /// Number of parallel downloads
    #[arg(short = 'j', long = "jobs", value_name = "N", default_value = "4")]
    pub jobs: usize,

    /// Force download even if file exists
    #[arg(short = 'f', long = "force")]
    pub force: bool,

    /// Verify SHA256 checksums
    #[arg(long = "verify-sha256", default_value = "true")]
    pub verify_sha256: bool,

    /// Verify signatures
    #[arg(long = "verify-signature", default_value = "true")]
    pub verify_signature: bool,

    /// Show progress bar
    #[arg(short = 'p', long = "progress", default_value = "true")]
    pub progress: bool,

    /// Quiet mode (no progress)
    #[arg(short = 'q', long = "quiet")]
    pub quiet: bool,

    /// Verbose output
    #[arg(short = 'v', long = "verbose")]
    pub verbose: bool,

    /// Dry run (don't actually download)
    #[arg(long = "dry-run")]
    pub dry_run: bool,

    /// Continue partial downloads
    #[arg(short = 'c', long = "continue", default_value = "true")]
    pub resume: bool,

    /// Timeout in seconds
    #[arg(long = "timeout", value_name = "SECS", default_value = "300")]
    pub timeout: u64,

    /// Maximum file size in bytes
    #[arg(long = "max-size", value_name = "BYTES")]
    pub max_size: Option<u64>,

    /// Output format
    #[arg(long = "output-format", value_enum, default_value = "default")]
    pub output_format: OutputFormat,

    /// Path to public key for signature verification
    #[arg(long = "pubkey", value_name = "FILE")]
    pub pubkey: Option<PathBuf>,

    /// Path to trusted CA bundle
    #[arg(long = "ca-bundle", value_name = "FILE")]
    pub ca_bundle: Option<PathBuf>,

    /// Disable TLS verification (insecure)
    #[arg(long = "insecure")]
    pub insecure: bool,

    /// User agent string
    #[arg(long = "user-agent", value_name = "STRING", default_value = "xbps-fetch/0.1.0")]
    pub user_agent: String,

    /// Print version and exit
    #[arg(short = 'V', long = "version")]
    pub version: bool,
}

#[derive(ValueEnum, Clone, Debug, Default, PartialEq, Eq)]
pub enum OutputFormat {
    #[default]
    Default,
    Json,
    Quiet,
}