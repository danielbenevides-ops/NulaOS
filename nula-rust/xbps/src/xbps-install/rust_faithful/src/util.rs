//! Utility functions for xbps-install
//!
//! Additional utilities not in xbps/util.rs

use crate::xbps::util::{humanize_number, pkg_name, pkg_version, cmpver};
use crate::error::Result;
use std::path::Path;
use std::fs;

/// Format bytes as human readable string
pub fn format_bytes(bytes: u64) -> String {
    humanize_number(bytes as i64).unwrap_or_else(|| format!("{}B", bytes))
}

/// Format bytes per second as human readable string
pub fn format_bps(bytes_per_sec: f64) -> String {
    if bytes_per_sec >= 1024.0 * 1024.0 * 1024.0 {
        format!("{:.1} GB/s", bytes_per_sec / (1024.0 * 1024.0 * 1024.0))
    } else if bytes_per_sec >= 1024.0 * 1024.0 {
        format!("{:.1} MB/s", bytes_per_sec / (1024.0 * 1024.0))
    } else if bytes_per_sec >= 1024.0 {
        format!("{:.1} KB/s", bytes_per_sec / 1024.0)
    } else {
        format!("{:.0} B/s", bytes_per_sec)
    }
}

/// Calculate disk space available
pub fn disk_space_available(path: &Path) -> Result<u64> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let metadata = fs::metadata(path)?;
        let stat = metadata;
        let blocks = stat.blocks();
        let block_size = stat.blksize();
        Ok(blocks as u64 * block_size as u64)
    }
    #[cfg(not(unix))]
    {
        // Windows fallback
        let _ = path;
        Ok(u64::MAX)
    }
}

/// Check if there's enough disk space
pub fn check_disk_space(path: &Path, needed: u64) -> Result<bool> {
    let available = disk_space_available(path)?;
    Ok(available >= needed)
}

/// Verify file checksum
pub fn verify_file_sha256(path: &Path, expected: &str) -> Result<bool> {
    use sha2::{Digest, Sha256};
    let data = fs::read(path)?;
    let mut hasher = Sha256::new();
    hasher.update(&data);
    let actual = hex::encode(hasher.finalize());
    Ok(actual == expected)
}

/// Create directory with parents
pub fn create_dir_all(path: &Path) -> Result<()> {
    fs::create_dir_all(path).map_err(Into::into)
}

/// Atomic write to file
pub fn atomic_write(path: &Path, data: &[u8]) -> Result<()> {
    let tmp_path = path.with_extension("tmp");
    fs::write(&tmp_path, data)?;
    fs::rename(tmp_path, path)?;
    Ok(())
}

/// Read file to string
pub fn read_to_string(path: &Path) -> Result<String> {
    fs::read_to_string(path).map_err(Into::into)
}

/// Write string to file
pub fn write_string(path: &Path, content: &str) -> Result<()> {
    fs::write(path, content).map_err(Into::into)
}

/// Get file modification time
pub fn file_mtime(path: &Path) -> Result<std::time::SystemTime> {
    let metadata = fs::metadata(path)?;
    Ok(metadata.modified()?)
}

/// Get file size
pub fn file_size(path: &Path) -> Result<u64> {
    let metadata = fs::metadata(path)?;
    Ok(metadata.len())
}

/// Check if path exists
pub fn path_exists(path: &Path) -> bool {
    path.exists()
}

/// Check if path is a file
pub fn is_file(path: &Path) -> bool {
    path.is_file()
}

/// Check if path is a directory
pub fn is_dir(path: &Path) -> bool {
    path.is_dir()
}

/// Get canonical path
pub fn canonicalize(path: &Path) -> Result<PathBuf> {
    fs::canonicalize(path).map_err(Into::into)
}

/// Join paths
pub fn join_paths(base: &Path, rel: &str) -> PathBuf {
    base.join(rel)
}

use std::path::PathBuf;

/// Compare two version strings
pub fn compare_versions(a: &str, b: &str) -> i32 {
    cmpver(a, b)
}

/// Check if version satisfies constraint
pub fn version_satisfies(version: &str, constraint: &str) -> bool {
    if constraint.is_empty() {
        return true;
    }
    
    // Simple constraint matching: >=, <=, >, <, =
    if constraint.starts_with(">=") {
        compare_versions(version, &constraint[2..]) >= 0
    } else if constraint.starts_with("<=") {
        compare_versions(version, &constraint[2..]) <= 0
    } else if constraint.starts_with('>') {
        compare_versions(version, &constraint[1..]) > 0
    } else if constraint.starts_with('<') {
        compare_versions(version, &constraint[1..]) < 0
    } else if constraint.starts_with('=') {
        compare_versions(version, &constraint[1..]) == 0
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_format_bytes() {
        assert_eq!(format_bytes(512), "512B");
        assert_eq!(format_bytes(1024), "1KB");
        assert_eq!(format_bytes(1024 * 1024), "1MB");
        assert_eq!(format_bytes(1024 * 1024 * 1024), "1GB");
    }
    
    #[test]
    fn test_version_satisfies() {
        assert!(version_satisfies("1.2.3", ">=1.0"));
        assert!(version_satisfies("1.2.3", "<=2.0"));
        assert!(version_satisfies("1.2.3", ">1.0"));
        assert!(version_satisfies("1.2.3", "<2.0"));
        assert!(version_satisfies("1.2.3", "=1.2.3"));
        assert!(!version_satisfies("1.2.3", "=1.2.4"));
        assert!(!version_satisfies("1.2.3", ">2.0"));
    }
}