//! xbps-fetch library crate
//!
//! Faithful Rust reconstruction of the XBPS file fetcher tool.
//! Provides HTTP/HTTPS/FTP fetching with resume, SHA256 verification, and signature verification.

pub mod cli;
pub mod crypto;
pub mod error;
pub mod fetch;
pub mod progress;
pub mod verify;
pub mod xbps;
pub mod xbps_impl;

// Re-export commonly used types
pub use error::{Result, XbpsFetchError};
pub use cli::{Cli, OutputFormat};
pub use fetch::{Fetcher, create_download_tasks, DownloadTask, FetchResult};

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn test_cli_parsing() {
        let cli = Cli::try_parse_from(["xbps-fetch", "file:///tmp/repo", "--version"]);
        assert!(cli.is_ok());
        let cli = cli.unwrap();
        assert!(cli.version);
    }

    #[test]
    fn test_output_format_default() {
        let format = OutputFormat::default();
        assert_eq!(format, OutputFormat::Default);
    }
}