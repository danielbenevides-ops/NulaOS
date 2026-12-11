// Pure Rust implementations of the libxbps C API used by xbps-digest.
//
// This file is `include!`d into `xbps.rs`, so it shares that module's
// imports (CStr, CString, c_char, c_int, ptr).

use sha2::{Digest, Sha256};

// ============================================================================
// SHA256 file hashing
// ============================================================================

pub unsafe extern "C" fn xbps_file_sha256(
    buf: *mut c_char,
    bufsize: usize,
    file: *const c_char,
) -> bool {
    if buf.is_null() || bufsize < 65 {
        return false;
    }
    let path = match c_to_str(file) {
        Some(s) => s,
        None => return false,
    };
    let data = match std::fs::read(path) {
        Ok(d) => d,
        Err(_) => return false,
    };
    let mut hasher = Sha256::new();
    hasher.update(&data);
    let hex_str = hex::encode(hasher.finalize());
    if hex_str.len() + 1 > bufsize {
        return false;
    }
    ptr::copy_nonoverlapping(hex_str.as_ptr() as *const c_char, buf, hex_str.len());
    *buf.add(hex_str.len()) = 0;
    true
}

pub unsafe extern "C" fn xbps_file_sha256_raw(
    digest: *mut u8,
    digestlen: usize,
    file: *const c_char,
) -> bool {
    if digest.is_null() || file.is_null() || digestlen < 32 {
        return false;
    }
    let path = match c_to_str(file) {
        Some(s) => s,
        None => return false,
    };
    let data = match std::fs::read(path) {
        Ok(d) => d,
        Err(_) => return false,
    };
    let mut hasher = Sha256::new();
    hasher.update(&data);
    let hash = hasher.finalize();
    if hash.len() != 32 {
        return false;
    }
    ptr::copy_nonoverlapping(hash.as_ptr(), digest, 32);
    true
}

pub unsafe extern "C" fn xbps_file_sha256_check(
    file: *const c_char,
    sha256: *const c_char,
) -> c_int {
    if file.is_null() || sha256.is_null() {
        return -1;
    }
    let expected = match c_to_str(sha256) {
        Some(s) => s,
        None => return -1,
    };
    let mut digest = [0u8; 32];
    if !xbps_file_sha256_raw(digest.as_mut_ptr(), 32, file) {
        return -1;
    }
    let actual = hex::encode(digest);
    if actual == expected {
        0
    } else {
        1
    }
}

fn c_to_str<'a>(p: *const c_char) -> Option<&'a str> {
    if p.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(p) }.to_str().ok()
}