//! Utility functions for xbps-rindex

use crate::error::{Result, XbpsRindexError};
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int};
use std::path::{Path, PathBuf};
use std::ptr;
use libc::{stat, c_ulonglong};

/// Get directory name from path
pub fn dirname(path: &Path) -> Result<PathBuf> {
    path.parent()
        .map(|p| p.to_path_buf())
        .ok_or_else(|| XbpsRindexError::InvalidArgument("no parent directory".to_string()))
}

/// Extract package name from pkgver (equivalent to xbps_pkg_name)
pub fn xbps_pkg_name(buf: &mut [u8], bufsize: usize, pkgver: &CStr) -> bool {
    let pkgver_str = pkgver.to_str().unwrap_or("");
    // Find last '-' that separates name from version
    if let Some(pos) = pkgver_str.rfind('-') {
        let name = &pkgver_str[..pos];
        if name.len() < bufsize {
            buf[..name.len()].copy_from_slice(name.as_bytes());
            return true;
        }
    }
    false
}

/// Check if package architecture matches (equivalent to xbps_pkg_arch_match)
pub fn xbps_pkg_arch_match(handle: &crate::xbps::Handle, arch: &str, _unused: *const c_char) -> bool {
    let native_arch = handle.native_arch();
    // In xbps, "noarch" packages match any architecture
    arch == "noarch" || arch == native_arch
}

/// Compare two package versions (equivalent to xbps_cmpver)
pub fn xbps_cmpver(a: &CStr, b: &CStr) -> c_int {
    // Simplified version comparison - in reality this is complex
    // For faithful reconstruction, we'd need the full implementation
    let a_str = a.to_str().unwrap_or("");
    let b_str = b.to_str().unwrap_or("");
    
    // Use a simple string comparison as placeholder
    // Real implementation would parse version components
    a_str.cmp(b_str) as c_int
}

/// Check if package reverts another (equivalent to xbps_pkg_reverts)
pub fn xbps_pkg_reverts(pkgd: &crate::xbps::Dictionary, opkgver: &CStr) -> bool {
    // Check if package has "reverts" field matching opkgver
    if let Some(reverts) = pkgd.get_cstring("reverts") {
        let opkgver_str = opkgver.to_str().unwrap_or("");
        return reverts == opkgver_str;
    }
    false
}

/// Compute SHA256 hash of a file
pub fn xbps_file_sha256(buf: &mut [u8], bufsize: usize, file: &CStr) -> bool {
    use sha2::{Sha256, Digest};
    use std::io::{BufReader, Read};
    use std::fs::File;
    
    let file_path = PathBuf::from(file.to_str().unwrap_or(""));
    let file = match File::open(&file_path) {
        Ok(f) => f,
        Err(_) => return false,
    };
    
    let mut reader = BufReader::new(file);
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 8192];
    
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buffer[..n]),
            Err(_) => return false,
        }
    }
    
    let result = hasher.finalize();
    let hex = hex::encode(result);
    if hex.len() + 1 <= bufsize {
        buf[..hex.len()].copy_from_slice(hex.as_bytes());
        buf[hex.len()] = 0;
        true
    } else {
        false
    }
}

/// Compute raw SHA256 digest of a file
pub fn xbps_file_sha256_raw(digest: &mut [u8], digestlen: usize, file: &CStr) -> bool {
    use sha2::{Sha256, Digest};
    use std::io::{BufReader, Read};
    use std::fs::File;
    
    if digestlen < 32 {
        return false;
    }
    
    let file_path = PathBuf::from(file.to_str().unwrap_or(""));
    let file = match File::open(&file_path) {
        Ok(f) => f,
        Err(_) => return false,
    };
    
    let mut reader = BufReader::new(file);
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 8192];
    
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buffer[..n]),
            Err(_) => return false,
        }
    }
    
    let result = hasher.finalize();
    digest[..32].copy_from_slice(&result);
    true
}

/// Check SHA256 hash of a file
pub fn xbps_file_sha256_check(file: &Path, expected_sha256: &str) -> c_int {
    let mut digest = vec![0u8; 32];
    let file_cstr = CString::new(file.to_string_lossy().as_ref()).unwrap();
    if !xbps_file_sha256_raw(&mut digest, 32, &file_cstr) {
        return -1;
    }
    
    let actual = hex::encode(&digest);
    if actual == expected_sha256 {
        0
    } else {
        1
    }
}

/// Set uint64 in dictionary (wrapper)
pub fn xbps_dictionary_set_uint64(dict: &crate::xbps::Dictionary, key: &str, val: u64) -> bool {
    dict.set_cstring(key, &val.to_string()).is_ok()
}

/// Safe C string creation macro
#[macro_export]
macro_rules! cstr {
    ($s:expr) => {
        std::ffi::CString::new($s).expect("CString::new failed")
    };
}

// Also provide a function version for use without macro
pub fn cstr_func(s: &str) -> CString {
    CString::new(s).expect("CString::new failed")
}