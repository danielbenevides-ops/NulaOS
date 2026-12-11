//! Repository data fetching and parsing for xbps-install
//!
//! This module handles downloading and parsing repository index.plist files,
//! supporting both local and remote repositories with various compression formats.

use crate::xbps::{PlistDictionary, internalize, internalize_to_plist, repository_is_remote, get_remote_repo_string, XBPS_FLAG_VERBOSE, Handle, pkg_name, pkg_version};
use crate::error::{Result, XbpsInstallError};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Cursor};
use std::path::{Path, PathBuf};
use tar::Archive;
use flate2::read::GzDecoder;
use bzip2::read::BzDecoder;
use xz2::read::XzDecoder;
use zstd::stream::read::Decoder as ZstdDecoder;
// lz4 support disabled for now - lz4_flex API changed

const XBPS_REPODATA_INDEX: &str = "index.plist";
const XBPS_REPODATA_STAGE: &str = "stage.plist";
const XBPS_REPODATA_META: &str = "index-meta.plist";

/// Repository metadata
#[derive(Debug, Clone)]
pub struct RepoData {
    pub uri: String,
    pub arch: String,
    pub index: PlistDictionary,
    pub stage: PlistDictionary,
    pub meta: Option<PlistDictionary>,
    pub packages: BTreeMap<String, RepoPackage>,
}

/// Package information from repository
#[derive(Debug, Clone)]
pub struct RepoPackage {
    pub pkgver: String,
    pub name: String,
    pub version: String,
    pub arch: String,
    pub build_date: String,
    pub size: u64,
    pub installed_size: u64,
    pub sha256: String,
    pub depends: Vec<String>,
    pub provides: Vec<String>,
    pub conflicts: Vec<String>,
    pub replaces: Vec<String>,
    pub files: PlistDictionary,
    pub preserve: Vec<String>,
    pub alternatives: Vec<String>,
    pub run_depends: Vec<String>,
    pub build_depends: Vec<String>,
    pub shortcut: Option<String>,
    pub description: String,
    pub homepage: String,
    pub license: String,
    pub maintainer: String,
    /// The package dictionary exactly as found in the repository index.
    pub raw: PlistDictionary,
}

/// Fetch and parse repository data for a given architecture
pub fn fetch_repodata(handle: &Handle, arch: &str) -> Result<RepoData> {
    let mut repo_data = RepoData {
        uri: String::new(),
        arch: arch.to_string(),
        index: PlistDictionary::new(),
        stage: PlistDictionary::new(),
        meta: None,
        packages: BTreeMap::new(),
    };
    
    // Find repository configuration
    let repo_uri = find_repository(handle)?;
    repo_data.uri = repo_uri.clone();
    
    // Fetch index.plist
    let index_path = fetch_index(handle, &repo_uri, arch)?;
    
    // Parse index.plist
    let index_dict = parse_index_plist(&index_path)?;
    repo_data.index = index_dict;
    
    // Parse packages from index
    parse_packages(&mut repo_data)?;
    
    // Fetch and parse stage.plist if exists
    if let Ok(stage_path) = fetch_stage(handle, &repo_uri, arch) {
        if let Ok(stage_dict) = parse_plist_file(&stage_path) {
            repo_data.stage = stage_dict;
        }
    }
    
    // Fetch and parse meta.plist if exists
    if let Ok(meta_path) = fetch_meta(handle, &repo_uri, arch) {
        if let Ok(meta_dict) = parse_plist_file(&meta_path) {
            repo_data.meta = Some(meta_dict);
        }
    }
    
    Ok(repo_data)
}

/// Find the repository URI from configuration
fn find_repository(handle: &Handle) -> Result<String> {
    // First check if repository URI was provided via CLI
    if let Some(repo_uri) = &handle.repo_uri {
        return Ok(repo_uri.clone());
    }
    
    // Check confdir for repository configuration
    let confdir = Path::new(&handle.confdir);
    if confdir.exists() {
        for entry in fs::read_dir(confdir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("conf") {
                if let Ok(content) = fs::read_to_string(&path) {
                    for line in content.lines() {
                        let line = line.trim();
                        if line.starts_with("repository=") {
                            return Ok(line["repository=".len()..].trim().to_string());
                        }
                    }
                }
            }
        }
    }
    
    // Check sysconfdir
    let sysconfdir = Path::new(&handle.sysconfdir);
    if sysconfdir.exists() {
        for entry in fs::read_dir(sysconfdir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("conf") {
                if let Ok(content) = fs::read_to_string(&path) {
                    for line in content.lines() {
                        let line = line.trim();
                        if line.starts_with("repository=") {
                            return Ok(line["repository=".len()..].trim().to_string());
                        }
                    }
                }
            }
        }
    }
    
    // Default to local repository
    Err(XbpsInstallError::RepositoryNotFound("No repository configured".into()))
}

/// Fetch index.plist from repository
fn fetch_index(handle: &Handle, repo_uri: &str, arch: &str) -> Result<PathBuf> {
    let filename = format!("{}-repodata", arch);
    let mut local_path = Path::new(&handle.cachedir).join(&filename);
    
    // Ensure cachedir exists
    fs::create_dir_all(&handle.cachedir)?;
    
    if repository_is_remote(repo_uri) {
        // Remote repository - download
        download_repodata(handle, repo_uri, arch, &local_path)?;
    } else {
        // Local repository - strip file:// prefix if present
        let mut local_repo_path = if repo_uri.starts_with("file://") {
            &repo_uri[7..]
        } else {
            repo_uri
        };
        
        // On Windows, file:// URIs may have a leading slash like /H:/path
        // Convert to proper Windows path by stripping leading slash
        #[cfg(windows)]
        {
            if local_repo_path.starts_with('/') && local_repo_path.len() >= 3 && local_repo_path.as_bytes()[2] == b':' {
                local_repo_path = &local_repo_path[1..];
            }
        }
        
        let repo_path = Path::new(local_repo_path).join(&filename);
        if repo_path.exists() {
            // local repos are read in place (like libxbps), not copied to cachedir
            local_path = repo_path.clone();
        } else {
            // Check if there's a direct index.plist in the repository
            let index_path = Path::new(local_repo_path).join(XBPS_REPODATA_INDEX);
            if index_path.exists() {
                return Ok(index_path);
            }
            return Err(XbpsInstallError::RepositoryNotFound(format!("Repository data not found: {}", repo_path.display())));
        }
    }
    
    // Extract index.plist from the repodata archive
    extract_index_plist(&local_path)
}

/// Download repodata from remote repository
fn download_repodata(handle: &Handle, repo_uri: &str, arch: &str, dest: &Path) -> Result<()> {
    let _remote_name = get_remote_repo_string(repo_uri).ok_or_else(|| XbpsInstallError::RepositoryNotFound("Invalid repository URI".into()))?;
    let url = format!("{}/{}-repodata", repo_uri.trim_end_matches('/'), arch);
    
    if handle.flags & XBPS_FLAG_VERBOSE != 0 {
        eprintln!("Downloading: {}", url);
    }
    
    // Use a simple HTTP client (in a real implementation, this would use reqwest or similar)
    // For now, we'll use a placeholder that creates an empty file
    // TODO: Implement actual HTTP download
    fs::create_dir_all(dest.parent().unwrap())?;
    fs::write(dest, b"")?;
    
    Ok(())
}

/// Detect compression format from magic bytes
fn detect_compression(data: &[u8]) -> Option<&'static str> {
    if data.len() < 4 {
        return None;
    }
    // zstd: 0x28 0xb5 0x2f 0xfd (little-endian magic)
    if data[0..4] == [0x28, 0xb5, 0x2f, 0xfd] {
        return Some("zstd");
    }
    // gzip: 0x1f 0x8b
    if data[0..2] == [0x1f, 0x8b] {
        return Some("gzip");
    }
    // bzip2: 0x42 0x5a 0x68 ("BZh")
    if data[0..3] == [0x42, 0x5a, 0x68] {
        return Some("bzip2");
    }
    // xz: 0xfd 0x37 0x7a 0x58 0x5a 0x00 ("\xfd7zXZ\0")
    if data.len() >= 6 && data[0..6] == [0xfd, 0x37, 0x7a, 0x58, 0x5a, 0x00] {
        return Some("xz");
    }
    // lz4: 0x04 0x22 0x4d 0x18 (little-endian magic for lz4 frame)
    if data[0..4] == [0x04, 0x22, 0x4d, 0x18] {
        return Some("lz4");
    }
    // Also check for legacy lz4 magic: 0x02 0x21 0x4c 0x18
    if data[0..4] == [0x02, 0x21, 0x4c, 0x18] {
        return Some("lz4");
    }
    None
}

/// Decompress data based on compression format
fn decompress_data(data: &[u8], format: &str) -> Result<Vec<u8>> {
    let mut decompressed = Vec::new();
    let cursor = io::Cursor::new(data);
    
    let mut reader: Box<dyn io::Read> = match format {
        "zstd" => {
            let decoder = zstd::stream::read::Decoder::new(cursor)
                .map_err(|e| XbpsInstallError::IoError(io::Error::new(io::ErrorKind::Other, e)))?;
            Box::new(decoder)
        }
        "gzip" => {
            Box::new(flate2::read::GzDecoder::new(cursor))
        }
        "bzip2" => {
            Box::new(bzip2::read::BzDecoder::new(cursor))
        }
        "xz" => {
            Box::new(xz2::read::XzDecoder::new(cursor))
        }
        "lz4" => {
            // lz4 support disabled for now
            return Err(XbpsInstallError::InvalidPackageFormat("lz4 compression not supported".into()));
        }
        _ => return Err(XbpsInstallError::InvalidPackageFormat("unknown compression format".into())),
    };
    
    reader.read_to_end(&mut decompressed)?;
    Ok(decompressed)
}

/// Extract index.plist from repodata archive
fn extract_index_plist(archive_path: &Path) -> Result<PathBuf> {
    // Read the entire file to detect compression
    let data = fs::read(archive_path)?;
    
    // Detect compression format
    let compression = detect_compression(&data).unwrap_or("zstd");
    
    // Decompress if needed
    let tar_data = decompress_data(&data, compression)?;
    
    // Read tar archive from decompressed data
    let mut archive = Archive::new(io::Cursor::new(tar_data));
    
    let temp_dir = tempfile::tempdir()?;
    let index_path = temp_dir.path().join(XBPS_REPODATA_INDEX);
    
    for entry in archive.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.to_string_lossy().to_string();
        
        if path == XBPS_REPODATA_INDEX || path.ends_with("/index.plist") {
            entry.unpack(&index_path)?;
            // Keep temp dir alive by leaking it
            std::mem::forget(temp_dir);
            return Ok(index_path);
        }
    }
    
    Err(XbpsInstallError::InvalidPackageFormat("index.plist not found in repodata".into()))
}

/// Fetch stage.plist from repository
fn fetch_stage(handle: &Handle, repo_uri: &str, arch: &str) -> Result<PathBuf> {
    let filename = format!("{}-repodata", arch);
    let mut local_path = Path::new(&handle.cachedir).join(&filename);
    
    if repository_is_remote(repo_uri) {
        download_repodata(handle, repo_uri, arch, &local_path)?;
    } else {
        // Strip file:// prefix if present
        let mut local_repo_path = if repo_uri.starts_with("file://") {
            &repo_uri[7..]
        } else {
            repo_uri
        };
        
        // On Windows, file:// URIs may have a leading slash like /H:/path
        #[cfg(windows)]
        {
            if local_repo_path.starts_with('/') && local_repo_path.len() >= 3 && local_repo_path.as_bytes()[2] == b':' {
                local_repo_path = &local_repo_path[1..];
            }
        }
        
        let repo_path = Path::new(local_repo_path).join(&filename);
        if repo_path.exists() {
            // local repos are read in place (like libxbps), not copied to cachedir
            local_path = repo_path.clone();
        } else {
            return Err(XbpsInstallError::RepositoryNotFound("Repository data not found".into()));
        }
    }
    
    extract_stage_plist(&local_path)
}

/// Extract stage.plist from repodata archive
fn extract_stage_plist(archive_path: &Path) -> Result<PathBuf> {
    let file = fs::File::open(archive_path)?;
    let mut archive = Archive::new(file);
    
    let temp_dir = tempfile::tempdir()?;
    let stage_path = temp_dir.path().join(XBPS_REPODATA_STAGE);
    
    for entry in archive.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.to_string_lossy().to_string();
        
        if path == XBPS_REPODATA_STAGE || path.ends_with("/stage.plist") {
            entry.unpack(&stage_path)?;
            std::mem::forget(temp_dir);
            return Ok(stage_path);
        }
    }
    
    Err(XbpsInstallError::InvalidPackageFormat("stage.plist not found in repodata".into()))
}

/// Fetch meta.plist from repository
fn fetch_meta(handle: &Handle, repo_uri: &str, arch: &str) -> Result<PathBuf> {
    let filename = format!("{}-repodata", arch);
    let mut local_path = Path::new(&handle.cachedir).join(&filename);
    
    if repository_is_remote(repo_uri) {
        download_repodata(handle, repo_uri, arch, &local_path)?;
    } else {
        // Strip file:// prefix if present
        let mut local_repo_path = if repo_uri.starts_with("file://") {
            &repo_uri[7..]
        } else {
            repo_uri
        };
        
        // On Windows, file:// URIs may have a leading slash like /H:/path
        #[cfg(windows)]
        {
            if local_repo_path.starts_with('/') && local_repo_path.len() >= 3 && local_repo_path.as_bytes()[2] == b':' {
                local_repo_path = &local_repo_path[1..];
            }
        }
        
        let repo_path = Path::new(local_repo_path).join(&filename);
        if repo_path.exists() {
            // local repos are read in place (like libxbps), not copied to cachedir
            local_path = repo_path.clone();
        } else {
            return Err(XbpsInstallError::RepositoryNotFound("Repository data not found".into()));
        }
    }
    
    extract_meta_plist(&local_path)
}

/// Extract meta.plist from repodata archive
fn extract_meta_plist(archive_path: &Path) -> Result<PathBuf> {
    let file = fs::File::open(archive_path)?;
    let mut archive = Archive::new(file);
    
    let temp_dir = tempfile::tempdir()?;
    let meta_path = temp_dir.path().join(XBPS_REPODATA_META);
    
    for entry in archive.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.to_string_lossy().to_string();
        
        if path == XBPS_REPODATA_META || path.ends_with("/index-meta.plist") {
            entry.unpack(&meta_path)?;
            std::mem::forget(temp_dir);
            return Ok(meta_path);
        }
    }
    
    Err(XbpsInstallError::InvalidPackageFormat("index-meta.plist not found in repodata".into()))
}

/// Parse index.plist file
fn parse_index_plist(path: &Path) -> Result<PlistDictionary> {
    parse_plist_file(path)
}

/// Parse a plist file into a Dictionary
fn parse_plist_file(path: &Path) -> Result<PlistDictionary> {
    let data = fs::read(path)?;
    internalize_to_plist(&data).ok_or_else(|| XbpsInstallError::InvalidPackageFormat("Failed to parse plist".into()))
}

/// Parse packages from index dictionary.
///
/// Real XBPS repodata (index.plist) is keyed by *pkgname*; each value holds
/// `pkgver`, `architecture`, `run_depends`, `filename-sha256`,
/// `filename-size`, `installed_size`, `short_desc`, ... (see
/// bin/xbps-rindex/index-add.c). `packages` is keyed by pkgver.
fn parse_packages(repo_data: &mut RepoData) -> Result<()> {
    for (key, val) in &repo_data.index {
        if let Some(pkg_dict) = val.as_dictionary() {
            let pkg = parse_package_dict(key, pkg_dict)?;
            repo_data.packages.insert(pkg.pkgver.clone(), pkg);
        }
    }
    Ok(())
}

fn str_array(dict: &PlistDictionary, keys: &[&str]) -> Vec<String> {
    for k in keys {
        if let Some(a) = dict.get(*k).and_then(|v| v.as_array()) {
            return a.iter().filter_map(|v| v.as_string()).map(|s| s.to_string()).collect();
        }
    }
    Vec::new()
}

fn first_str(dict: &PlistDictionary, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| dict.get(*k).and_then(|v| v.as_string()).map(|s| s.to_string()))
}

fn first_u64(dict: &PlistDictionary, keys: &[&str]) -> u64 {
    keys.iter()
        .find_map(|k| {
            dict.get(*k).and_then(|v| {
                v.as_unsigned_integer()
                    .or_else(|| v.as_signed_integer().map(|i| i as u64))
                    .or_else(|| v.as_string().and_then(|s| s.parse().ok()))
            })
        })
        .unwrap_or(0)
}

/// Parse a single package dictionary. `key` is the index key (pkgname in
/// real repodata; older code in this crate used pkgver).
fn parse_package_dict(key: &str, dict: &PlistDictionary) -> Result<RepoPackage> {
    let pkgver = first_str(dict, &["pkgver"]).unwrap_or_else(|| key.to_string());
    let name = first_str(dict, &["pkgname"])
        .or_else(|| pkg_name(&pkgver))
        .unwrap_or_else(|| key.to_string());
    let version = first_str(dict, &["version"])
        .or_else(|| pkg_version(&pkgver).map(|v| v.to_string()))
        .unwrap_or_default();
    let arch = first_str(dict, &["architecture"]).unwrap_or_else(|| "x86_64".to_string());
    let build_date = first_str(dict, &["build-date"]).unwrap_or_default();
    let size = first_u64(dict, &["filename-size", "size"]);
    let installed_size = first_u64(dict, &["installed_size", "installed-size"]);
    let sha256 = first_str(dict, &["filename-sha256", "sha256"]).unwrap_or_default();
    let description = first_str(dict, &["short_desc", "description"]).unwrap_or_default();
    let homepage = first_str(dict, &["homepage"]).unwrap_or_default();
    let license = first_str(dict, &["license"]).unwrap_or_default();
    let maintainer = first_str(dict, &["maintainer"]).unwrap_or_default();
    let shortcut = first_str(dict, &["shortcut"]);

    let run_depends = str_array(dict, &["run_depends", "run-depends"]);
    let depends = {
        let d = str_array(dict, &["depends"]);
        if d.is_empty() { run_depends.clone() } else { d }
    };
    let provides = str_array(dict, &["provides"]);
    let conflicts = str_array(dict, &["conflicts"]);
    let replaces = str_array(dict, &["replaces"]);
    let preserve = str_array(dict, &["preserve"]);
    let alternatives = str_array(dict, &["alternatives"]);
    let build_depends = str_array(dict, &["build-depends"]);
    
    let files = dict.get("files").and_then(|v| v.as_dictionary()).cloned().unwrap_or_default();
    
    Ok(RepoPackage {
        pkgver: pkgver.to_string(),
        name,
        version,
        arch,
        build_date,
        size,
        installed_size,
        sha256,
        depends,
        provides,
        conflicts,
        replaces,
        files,
        preserve,
        alternatives,
        run_depends,
        build_depends,
        shortcut,
        description,
        homepage,
        license,
        maintainer,
        raw: dict.clone(),
    })
}

/// Open a compressed repodata file with appropriate decoder
pub fn open_repodata(path: &Path) -> Result<Box<dyn Read + Send>> {
    let file = fs::File::open(path)?;
    let path_str = path.to_string_lossy();
    
    let reader: Box<dyn Read + Send> = if path_str.ends_with(".zst") || path_str.ends_with(".zstd") {
        Box::new(ZstdDecoder::new(file)?)
    } else if path_str.ends_with(".gz") {
        Box::new(GzDecoder::new(file))
    } else if path_str.ends_with(".bz2") {
        Box::new(BzDecoder::new(file))
    } else if path_str.ends_with(".xz") {
        Box::new(XzDecoder::new(file))
    } else {
        Box::new(file)
    };
    
    Ok(reader)
}

/// Read and decompress a repodata file directly to extract index.plist
pub fn read_repodata_index(path: &Path) -> Result<PlistDictionary> {
    let file = fs::File::open(path)?;
    let path_str = path.to_string_lossy();
    
    let reader: Box<dyn Read + Send> = if path_str.ends_with(".zst") || path_str.ends_with(".zstd") {
        Box::new(ZstdDecoder::new(file)?)
    } else if path_str.ends_with(".gz") {
        Box::new(GzDecoder::new(file))
    } else if path_str.ends_with(".bz2") {
        Box::new(BzDecoder::new(file))
    } else if path_str.ends_with(".xz") {
        Box::new(XzDecoder::new(file))
    } else {
        Box::new(file)
    };
    
    let mut archive = Archive::new(reader);
    
    for entry in archive.entries()? {
        let mut entry = entry?;
        let entry_path = entry.path()?.to_string_lossy().to_string();
        
        if entry_path == XBPS_REPODATA_INDEX || entry_path.ends_with("/index.plist") {
            let mut data = Vec::new();
            entry.read_to_end(&mut data)?;
            return internalize_to_plist(&data).ok_or_else(|| XbpsInstallError::InvalidPackageFormat("Failed to parse index.plist".into()));
        }
    }
    
    Err(XbpsInstallError::InvalidPackageFormat("index.plist not found in repodata".into()))
}

/// Find latest version of a package in repository data
pub fn find_latest_version<'a>(repo_data: &'a RepoData, name: &'a str) -> Option<&'a RepoPackage> {
    repo_data.packages.values()
        .filter(|p| p.name == name)
        .max_by(|a, b| crate::xbps::cmpver_ordering(&a.version, &b.version))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xbps::obj::Dict;
    
    #[test]
    fn test_parse_package_dict() {
        let mut dict = Dict::new();
        dict.set_s("pkgname", "test-pkg");
        dict.set_s("version", "1.0");
        dict.set_s("architecture", "x86_64");
        dict.set_s("build-date", "2024-01-01");
        dict.set_u64("size", 1024);
        dict.set_u64("installed-size", 4096);
        dict.set_s("sha256", "abc123");
        dict.set_s("description", "Test package");
        dict.set_s("homepage", "https://example.com");
        dict.set_s("license", "MIT");
        dict.set_s("maintainer", "Test <test@example.com>");
        
        let pkg = parse_package_dict("test-pkg-1.0_1", &dict).unwrap();
        assert_eq!(pkg.name, "test-pkg");
        assert_eq!(pkg.version, "1.0");
        assert_eq!(pkg.arch, "x86_64");
        assert_eq!(pkg.size, 1024);
        assert_eq!(pkg.installed_size, 4096);
    }
}