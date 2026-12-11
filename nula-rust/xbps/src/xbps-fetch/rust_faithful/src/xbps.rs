//! XBPS data structures

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Repository index (repodata) structure
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Repodata {
    #[serde(rename = "packages")]
    pub packages: HashMap<String, PackageEntry>,

    #[serde(rename = "repo")]
    pub repo: String,

    #[serde(rename = "architecture")]
    pub architecture: String,

    #[serde(rename = "branch")]
    pub branch: Option<String>,
}

/// Individual package entry in repodata
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageEntry {
    /// Package name
    #[serde(rename = "pkgname")]
    pub pkgname: String,

    /// Package version
    #[serde(rename = "version")]
    pub version: String,

    /// Package revision
    #[serde(rename = "revision")]
    pub revision: String,

    /// Package architecture
    #[serde(rename = "architecture")]
    pub architecture: String,

    /// Short description
    #[serde(rename = "short_desc")]
    pub short_desc: String,

    /// Long description
    #[serde(rename = "long_desc")]
    pub long_desc: Option<String>,

    /// License
    #[serde(rename = "license")]
    pub license: String,

    /// Maintainer
    #[serde(rename = "maintainer")]
    pub maintainer: String,

    /// Build date (Unix timestamp)
    #[serde(rename = "build_date")]
    pub build_date: i64,

    /// Package size in bytes
    #[serde(rename = "size")]
    pub size: u64,

    /// Installed size in bytes
    #[serde(rename = "installed_size")]
    pub installed_size: u64,

    /// SHA256 checksum of the package file
    #[serde(rename = "sha256")]
    pub sha256: String,

    /// Package filename
    #[serde(rename = "filename")]
    pub filename: String,

    /// Dependencies
    #[serde(rename = "run_depends")]
    pub run_depends: Vec<String>,

    /// Build dependencies
    #[serde(rename = "build_depends")]
    pub build_depends: Option<Vec<String>>,

    /// Provides
    #[serde(rename = "provides")]
    pub provides: Option<Vec<String>>,

    /// Conflicts
    #[serde(rename = "conflicts")]
    pub conflicts: Option<Vec<String>>,

    /// Replaces
    #[serde(rename = "replaces")]
    pub replaces: Option<Vec<String>>,

    /// Homepage
    #[serde(rename = "homepage")]
    pub homepage: Option<String>,

    /// Package groups
    #[serde(rename = "groups")]
    pub groups: Option<Vec<String>>,

    /// Signature (base64 encoded)
    #[serde(rename = "signature")]
    pub signature: Option<String>,

    /// Signature type
    #[serde(rename = "signature_type")]
    pub signature_type: Option<String>,
}

/// Package index entry for local cache
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageIndexEntry {
    pub pkgname: String,
    pub version: String,
    pub revision: String,
    pub architecture: String,
    pub filename: String,
    pub sha256: String,
    pub size: u64,
    pub repo: String,
}

/// Download result
#[derive(Debug, Clone)]
pub struct DownloadResult {
    pub package: PackageEntry,
    pub local_path: std::path::PathBuf,
    pub bytes_downloaded: u64,
    pub resumed: bool,
}