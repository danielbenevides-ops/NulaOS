//! xbps-uhelper library crate
//!
//! Faithful Rust reconstruction of the XBPS user helper utilities.

pub mod cli;
pub mod commands;
pub mod error;
pub mod util;
pub mod xbps;

// Re-export main types
pub use error::{Result, XbpsUhelperError};
pub use cli::{Cli, Mode};

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_cli_parsing() {
        let cli = Cli::try_parse_from(["xbps-uhelper", "--version"]).unwrap();
        assert!(cli.version);
    }

    #[test]
    fn test_compression_default() {
        // No compression enum in uhelper
    }
}