//! Utility functions for xbps-dgraph

use std::path::{Path, PathBuf};
use regex::Regex;
use std::cmp::Ordering;
use crate::error::{Result, XbpsDgraphError};

/// Parse a package version string into name and version
pub fn parse_pkgver(pkgver: &str) -> Option<(String, String)> {
    // Find the last '-' which separates name from version
    let idx = pkgver.rfind('-')?;
    let name = pkgver[..idx].to_string();
    let version = pkgver[idx+1..].to_string();
    Some((name, version))
}

/// Extract package name from pkgver
pub fn pkg_name(pkgver: &str) -> String {
    parse_pkgver(pkgver).map(|(name, _)| name).unwrap_or_else(|| pkgver.to_string())
}

/// Extract package version from pkgver
pub fn pkg_version(pkgver: &str) -> String {
    parse_pkgver(pkgver).map(|(_, version)| version).unwrap_or_default()
}

/// Compare two version strings using xbps version comparison rules
/// (libxbps dewey.c, shared with xbps-install via xbps-depgraph).
pub fn cmpver(a: &str, b: &str) -> Ordering {
    xbps_depgraph::version::cmpver_ordering(a, b)
}

/// Check if a version satisfies a dependency constraint
/// Constraints can be: "", ">=ver", "<=ver", ">ver", "<ver", "=ver", ">=a<b"
pub fn check_version_constraint(version: &str, constraint: &str) -> bool {
    xbps_depgraph::version::check_version_constraint(version, constraint)
}

/// Parse a dependency string like "pkg>=1.0" into (package_name, constraint)
pub fn parse_dependency(dep: &str) -> Option<(String, String)> {
    // Dependencies can be: pkg, pkg>=ver, pkg<=ver, pkg>ver, pkg<ver, pkg=ver
    let re = Regex::new(r"^([^<>=\s]+)((?:>=|<=|>|<|=).+)?$").unwrap();
    if let Some(caps) = re.captures(dep.trim()) {
        let name = caps.get(1)?.as_str().to_string();
        let constraint = caps.get(2).map(|m| m.as_str().to_string()).unwrap_or_default();
        Some((name, constraint))
    } else {
        None
    }
}

/// Read a plist file and return as a dictionary
pub fn read_plist<P: AsRef<Path>>(path: P) -> Result<plist::Dictionary> {
    let file = std::fs::File::open(path)?;
    let dict = plist::Value::from_reader(file)?
        .into_dictionary()
        .ok_or_else(|| XbpsDgraphError::Parse("Expected dictionary at root of plist".to_string()))?;
    Ok(dict)
}

/// Write a dictionary as a plist file
pub fn write_plist<P: AsRef<Path>>(path: P, dict: &plist::Dictionary) -> Result<()> {
    let file = std::fs::File::create(path)?;
    plist::Value::Dictionary(dict.clone()).to_writer_xml(file)?;
    Ok(())
}

/// Get all package files from a repository directory
pub fn get_repo_packages<P: AsRef<Path>>(repodir: P) -> Result<Vec<std::path::PathBuf>> {
    let mut packages = Vec::new();
    for entry in walkdir::WalkDir::new(repodir).into_iter().filter_map(|e| e.ok()) {
        if entry.path().extension().map(|s| s == "xbps").unwrap_or(false) {
            packages.push(entry.path().to_path_buf());
        }
    }
    packages.sort();
    Ok(packages)
}

/// Get repository paths from xbps configuration files
/// Reads /etc/xbps.d/*.conf, /usr/share/xbps.d/*.conf, and ${rootdir}/etc/xbps.d/*.conf
pub fn get_repo_paths_from_config(rootdir: Option<&Path>) -> Result<Vec<std::path::PathBuf>> {
    let mut repos = Vec::new();
    let mut seen = std::collections::HashSet::new();
    
    // Default config directories
    let config_dirs = vec![
        PathBuf::from("/etc/xbps.d"),
        PathBuf::from("/usr/share/xbps.d"),
    ];
    
    // Add rootdir/etc/xbps.d if rootdir is provided
    if let Some(root) = rootdir {
        let mut root_conf = root.to_path_buf();
        root_conf.push("etc/xbps.d");
        if root_conf.exists() {
            repos.push(root_conf);
        }
    }
    
    // Add default config dirs
    for dir in config_dirs {
        if dir.exists() {
            repos.push(dir);
        }
    }
    
    // Read repository= lines from config files
    let mut repo_paths = Vec::new();
    for conf_dir in repos {
        if let Ok(entries) = std::fs::read_dir(&conf_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().map(|s| s == "conf").unwrap_or(false) {
                    if let Ok(content) = std::fs::read_to_string(&path) {
                        for line in content.lines() {
                            let line = line.trim();
                            if line.starts_with("repository=") {
                                let repo_path = line["repository=".len()..].trim();
                                let repo_path = repo_path.trim_matches('"');
                                let repo_path = PathBuf::from(repo_path);
                                if repo_path.exists() && seen.insert(repo_path.clone()) {
                                    repo_paths.push(repo_path);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    
    Ok(repo_paths)
}

/// Extract package properties from a .xbps archive
pub fn extract_pkg_props<P: AsRef<Path>>(pkg_path: P) -> Result<plist::Dictionary> {
    use std::io::Read;
    let file = std::fs::File::open(pkg_path)?;
    let mut archive = tar::Archive::new(file);
    for entry in archive.entries()? {
        let mut entry = entry?;
        if entry.path()?.file_name().and_then(|s| s.to_str()) == Some("props.plist") {
            let mut contents = Vec::new();
            entry.read_to_end(&mut contents)?;
            let dict = plist::Value::from_reader(std::io::Cursor::new(contents))?
                .into_dictionary()
                .ok_or_else(|| XbpsDgraphError::Parse("props.plist is not a dictionary".to_string()))?;
            return Ok(dict);
        }
    }
    Err(XbpsDgraphError::PackageNotFound("props.plist not found in package".to_string()))
}

/// Extract package files list from a .xbps archive
pub fn extract_pkg_files<P: AsRef<Path>>(pkg_path: P) -> Result<plist::Dictionary> {
    use std::io::Read;
    let file = std::fs::File::open(pkg_path)?;
    let mut archive = tar::Archive::new(file);
    for entry in archive.entries()? {
        let mut entry = entry?;
        if entry.path()?.file_name().and_then(|s| s.to_str()) == Some("files.plist") {
            let mut contents = Vec::new();
            entry.read_to_end(&mut contents)?;
            let dict = plist::Value::from_reader(std::io::Cursor::new(contents))?
                .into_dictionary()
                .ok_or_else(|| XbpsDgraphError::Parse("files.plist is not a dictionary".to_string()))?;
            return Ok(dict);
        }
    }
    Err(XbpsDgraphError::PackageNotFound("files.plist not found in package".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_pkgver() {
        assert_eq!(parse_pkgver("foo-1.0_1"), Some(("foo".to_string(), "1.0_1".to_string())));
        assert_eq!(parse_pkgver("libfoo-1.2.3_1"), Some(("libfoo".to_string(), "1.2.3_1".to_string())));
        assert_eq!(parse_pkgver("foo-bar-1.0_1"), Some(("foo-bar".to_string(), "1.0_1".to_string())));
    }

    #[test]
    fn test_cmpver() {
        assert_eq!(cmpver("1.0", "1.0"), std::cmp::Ordering::Equal);
        assert_eq!(cmpver("1.0", "2.0"), std::cmp::Ordering::Less);
        assert_eq!(cmpver("2.0", "1.0"), std::cmp::Ordering::Greater);
    }

    #[test]
    fn test_check_version_constraint() {
        assert!(check_version_constraint("1.0.0", "=1.0.0"));
        assert!(check_version_constraint("1.0.0", ">=1.0.0"));
        assert!(check_version_constraint("2.0.0", ">=1.0.0"));
        assert!(check_version_constraint("0.9.0", "<=1.0.0"));
        assert!(check_version_constraint("1.0.0", "<=1.0.0"));
        assert!(!check_version_constraint("1.0.0", ">1.0.0"));
        assert!(!check_version_constraint("1.0.0", "<1.0.0"));
    }

    #[test]
    fn test_parse_dependency() {
        assert_eq!(parse_dependency("foo"), Some(("foo".to_string(), "".to_string())));
        assert_eq!(parse_dependency("foo>=1.0"), Some(("foo".to_string(), ">=1.0".to_string())));
        assert_eq!(parse_dependency("foo<=2.0"), Some(("foo".to_string(), "<=2.0".to_string())));
        assert_eq!(parse_dependency("foo>1.0"), Some(("foo".to_string(), ">1.0".to_string())));
        assert_eq!(parse_dependency("foo<2.0"), Some(("foo".to_string(), "<2.0".to_string())));
        assert_eq!(parse_dependency("foo=1.0"), Some(("foo".to_string(), "=1.0".to_string())));
    }
}