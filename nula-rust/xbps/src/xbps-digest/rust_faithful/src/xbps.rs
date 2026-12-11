//! FFI bindings to libxbps for xbps-digest (pure Rust implementations)

use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int};
use std::ptr;

include!("xbps_impl.rs");

pub const XBPS_SHA256_DIGEST_SIZE: usize = 32;
pub const XBPS_SHA256_SIZE: usize = XBPS_SHA256_DIGEST_SIZE * 2 + 1;

pub fn init() {}