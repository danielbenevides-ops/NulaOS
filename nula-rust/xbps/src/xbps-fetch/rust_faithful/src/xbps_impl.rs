//! XBPS implementation details shared with libxbps
//! This module mirrors the C structures and constants from xbps

use std::ffi::CStr;
use std::os::raw::c_char;

/// XBPS package name pattern
pub const XBPS_PKG_PATTERN: &str = r"^[a-z0-9][a-z0-9._+-]*$";

/// XBPS version pattern
pub const XBPS_VER_PATTERN: &str = r"^[0-9][a-z0-9._+-]*$";

/// XBPS revision pattern
pub const XBPS_REV_PATTERN: &str = r"^[0-9]+$";

/// Default repository path
pub const XBPS_DEFAULT_REPOPATH: &str = "/var/db/xbps";

/// Default cache path
pub const XBPS_DEFAULT_CACHEDIR: &str = "/var/cache/xbps";

/// Package file extension
pub const XBPS_BINPKG_EXT: &str = ".xbps";

/// Signature file extension
pub const XBPS_SIG_EXT: &str = ".sig";

/// Repodata file name
pub const XBPS_REPODATA_NAME: &str = "repodata";

/// Maximum package name length
pub const XBPS_MAX_PKGNAME_LEN: usize = 128;

/// Maximum version length
pub const XBPS_MAX_VER_LEN: usize = 64;

/// SHA256 digest length
pub const XBPS_SHA256_DIGEST_LEN: usize = 32;

/// SHA256 hex string length
pub const XBPS_SHA256_HEXLEN: usize = 64;

/// File fetch flags
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XbpsFetchFlags {
    /// No flags
    None = 0,
    /// Verify SHA256
    VerifySha256 = 1 << 0,
    /// Verify signature
    VerifySignature = 1 << 1,
    /// Force download
    Force = 1 << 2,
    /// Resume partial download
    Resume = 1 << 3,
    /// Quiet mode
    Quiet = 1 << 4,
    /// Verbose mode
    Verbose = 1 << 5,
    /// Dry run
    DryRun = 1 << 6,
    /// Progress display
    Progress = 1 << 7,
}

/// File fetch status
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XbpsFetchStatus {
    /// Success
    Success = 0,
    /// File already exists
    Exists = 1,
    /// Download failed
    Failed = 2,
    /// Checksum mismatch
    ChecksumMismatch = 3,
    /// Signature verification failed
    SigVerifyFailed = 4,
    /// Interrupted
    Interrupted = 5,
    /// Not found
    NotFound = 6,
    /// Invalid URL
    InvalidUrl = 7,
    /// Timeout
    Timeout = 8,
}

/// Convert C string to Rust string
pub fn cstr_to_str(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(ptr).to_str().ok().map(|s| s.to_string()) }
}

/// Convert Rust string to C string
pub fn str_to_cstr(s: &str) -> std::ffi::CString {
    std::ffi::CString::new(s).unwrap()
}

/// Parse package name, version, revision from filename
pub fn parse_pkg_filename(filename: &str) -> Option<(String, String, String, String)> {
    // Remove extension
    let name = filename.strip_suffix(XBPS_BINPKG_EXT)?;
    
    // Find architecture separator (last dot before arch)
    let arch_start = name.rfind('.')?;
    let (name_ver_rev, arch) = name.split_at(arch_start);
    let arch = &arch[1..]; // skip dot
    
    // Find version-revision separator (last underscore)
    let rev_start = name_ver_rev.rfind('_')?;
    let (name_ver, revision) = name_ver_rev.split_at(rev_start);
    let revision = &revision[1..]; // skip underscore
    
    // Find pkgname-version separator (last dash)
    let ver_start = name_ver.rfind('-')?;
    let (pkgname, version) = name_ver.split_at(ver_start);
    let version = &version[1..]; // skip dash
    
    Some((pkgname.to_string(), version.to_string(), revision.to_string(), arch.to_string()))
}

/// Format package name with version and revision
pub fn format_pkg_name(pkgname: &str, version: &str, revision: &str) -> String {
    format!("{}-{}_{}", pkgname, version, revision)
}

/// Format full package filename with architecture
pub fn format_pkg_filename(pkgname: &str, version: &str, revision: &str, arch: &str) -> String {
    format!("{}-{}_{}.{}.xbps", pkgname, version, revision, arch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_pkg_filename() {
        let result = parse_pkg_filename("bash-5.2.15_3.x86_64.xbps");
        assert_eq!(result, Some(("bash".to_string(), "5.2.15".to_string(), "3".to_string(), "x86_64".to_string())));
    }

    #[test]
    fn test_format_pkg_name() {
        assert_eq!(format_pkg_name("bash", "5.2.15", "3"), "bash-5.2.15_3");
    }

    #[test]
    fn test_format_pkg_filename() {
        assert_eq!(format_pkg_filename("bash", "5.2.15", "3", "x86_64"), "bash-5.2.15_3.x86_64.xbps");
    }
}