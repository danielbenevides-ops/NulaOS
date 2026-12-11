//! xbps-rindex library crate
//!
//! Faithful Rust reconstruction of the XBPS repository index management tool.

pub mod cli;
pub mod commands;
pub mod crypto;
pub mod error;
pub mod repo;
pub mod repodata;
pub mod util;
pub mod xbps;

// Re-export main types
pub use error::{Result, XbpsRindexError};
pub use cli::{Cli, Mode};

// cstr macro is exported at crate root via #[macro_export] in util.rs

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cli_parsing() {
        let cli = cli::parse(["-V".to_string()]).unwrap();
        assert!(cli.version);
        let cli = cli::parse(["-af".to_string(), "x/a-1.0_1.x86_64.xbps".to_string()]).unwrap();
        assert_eq!(cli.modes, vec![Mode::Add]);
        assert!(cli.force);
        assert_eq!(cli.args.len(), 1);
    }

    #[test]
    fn test_pkgver_helpers() {
        assert_eq!(repodata::pkg_name("foo-bar-1.0_1").as_deref(), Some("foo-bar"));
        assert_eq!(repodata::pkg_version("foo-1.0_1"), Some("1.0_1"));
        assert_eq!(repodata::binpkg_pkgver("foo-1.0_1.x86_64.xbps").as_deref(), Some("foo-1.0_1"));
        assert!(repodata::pkg_name("foo").is_none());
    }
}
