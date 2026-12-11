//! FFI bindings to libxbps - Pure Rust implementation
//!
//! This module provides Rust implementations of the libxbps C library API,
//! maintaining 1:1 functional compatibility with the original C implementation.

use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int, c_uint, c_void};
use std::ptr;
#[cfg(unix)]
use libc::{c_ulong, c_ushort, off_t, mode_t, FILE};
#[cfg(windows)]
use libc::{c_ulong, c_ushort, off_t, FILE};
#[cfg(windows)]
type mode_t = u32; // Windows doesn't have mode_t, use u32
use crate::{XbpsDgraphError, Result};

// Include the implementations
include!("xbps_impl.rs");

// Re-export commonly used types
pub type xbps_array_t = *mut c_void;
pub type xbps_dictionary_t = *mut c_void;
pub type xbps_object_t = *mut c_void;
pub type xbps_object_iterator_t = *mut c_void;
pub type xbps_data_t = *mut c_void;
pub type xbps_string_t = *mut c_void;
pub type xbps_number_t = *mut c_void;
pub type xbps_bool_t = *mut c_void;

// Safe wrapper for xbps_data_t
pub struct Data {
    ptr: xbps_data_t,
    owned: bool,
}

impl Data {
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let ptr = unsafe { xbps_data_create_data(bytes.as_ptr() as *const c_char, bytes.len()) };
        if ptr.is_null() {
            None
        } else {
            Some(Self { ptr, owned: true })
        }
    }

    pub fn from_ptr(ptr: xbps_data_t) -> Self {
        Self { ptr, owned: false }
    }

    pub fn as_ptr(&self) -> xbps_data_t {
        self.ptr
    }
}

impl Drop for Data {
    fn drop(&mut self) {
        if self.owned && !self.ptr.is_null() {
            unsafe { xbps_object_release(self.ptr as xbps_object_t) }
        }
    }
}

// XBPS Handle structure
#[repr(C)]
pub struct xbps_handle {
    pub preserved_files: xbps_array_t,
    pub ignored_pkgs: xbps_array_t,
    pub noextract: xbps_array_t,
    pub repositories: xbps_array_t,
    pub lock_fd: c_int,
    pub pkgdb_revdeps: xbps_dictionary_t,
    pub vpkgd: xbps_dictionary_t,
    pub vpkgd_conf: xbps_dictionary_t,
    pub pkgdb: xbps_dictionary_t,
    pub transd: xbps_dictionary_t,
    pub state_cb: Option<extern "C" fn(*const xbps_state_cb_data, *mut c_void) -> c_int>,
    pub state_cb_data: *mut c_void,
    pub unpack_cb: Option<extern "C" fn(*const xbps_unpack_cb_data, *mut c_void)>,
    pub unpack_cb_data: *mut c_void,
    pub fetch_cb: Option<extern "C" fn(*const xbps_fetch_cb_data, *mut c_void)>,
    pub fetch_cb_data: *mut c_void,
    pub pkgdb_plist: *mut c_char,
    pub target_arch: *const c_char,
    pub confdir: [c_char; 512],
    pub sysconfdir: [c_char; 512],
    pub rootdir: [c_char; 512],
    pub cachedir: [c_char; 512],
    pub metadir: [c_char; 512],
    pub native_arch: [c_char; 64],
    pub flags: c_int,
}

// State callback data
#[repr(C)]
pub struct xbps_state_cb_data {
    pub xhp: *mut xbps_handle,
    pub desc: *const c_char,
    pub arg: *const c_char,
    pub err: c_int,
    pub state: xbps_state_t,
}

// Unpack callback data
#[repr(C)]
pub struct xbps_unpack_cb_data {
    pub xhp: *mut xbps_handle,
    pub pkgver: *const c_char,
    pub entry: *const c_char,
    pub entry_size: i64,
    pub entry_extract_count: isize,
    pub entry_total_count: isize,
    pub entry_is_conf: bool,
}

// Fetch callback data
#[repr(C)]
pub struct xbps_fetch_cb_data {
    pub xhp: *mut xbps_handle,
    pub file_size: off_t,
    pub file_offset: off_t,
    pub file_dloaded: off_t,
    pub file_name: *const c_char,
    pub cb_start: bool,
    pub cb_update: bool,
    pub cb_end: bool,
}

// State enumeration
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum xbps_state_t {
    XBPS_STATE_UNKNOWN = 0,
    XBPS_STATE_TRANS_DOWNLOAD,
    XBPS_STATE_TRANS_VERIFY,
    XBPS_STATE_TRANS_FILES,
    XBPS_STATE_TRANS_RUN,
    XBPS_STATE_TRANS_CONFIGURE,
    XBPS_STATE_TRANS_FAIL,
    XBPS_STATE_DOWNLOAD,
    XBPS_STATE_VERIFY,
    XBPS_STATE_FILES,
    XBPS_STATE_REMOVE,
    XBPS_STATE_REMOVE_DONE,
    XBPS_STATE_REMOVE_FILE,
    XBPS_STATE_REMOVE_FILE_OBSOLETE,
    XBPS_STATE_PURGE,
    XBPS_STATE_PURGE_DONE,
    XBPS_STATE_REPLACE,
    XBPS_STATE_INSTALL,
    XBPS_STATE_INSTALL_DONE,
    XBPS_STATE_UPDATE,
    XBPS_STATE_UPDATE_DONE,
    XBPS_STATE_UNPACK,
    XBPS_STATE_CONFIGURE,
    XBPS_STATE_CONFIG_FILE,
    XBPS_STATE_REPOSYNC,
    XBPS_STATE_VERIFY_FAIL,
    XBPS_STATE_FILES_FAIL,
    XBPS_STATE_DOWNLOAD_FAIL,
    XBPS_STATE_REMOVE_FAIL,
    XBPS_STATE_REMOVE_FILE_FAIL,
    XBPS_STATE_REMOVE_FILE_HASH_FAIL,
    XBPS_STATE_REMOVE_FILE_OBSOLETE_FAIL,
    XBPS_STATE_PURGE_FAIL,
    XBPS_STATE_CONFIGURE_FAIL,
    XBPS_STATE_CONFIG_FILE_FAIL,
    XBPS_STATE_UPDATE_FAIL,
    XBPS_STATE_UNPACK_FAIL,
    XBPS_STATE_REPOSYNC_FAIL,
    XBPS_STATE_CONFIGURE_DONE,
    XBPS_STATE_REPO_KEY_IMPORT,
    XBPS_STATE_INVALID_DEP,
    XBPS_STATE_UNPACK_FILE_PRESERVED,
    XBPS_STATE_PKGDB,
    XBPS_STATE_PKGDB_DONE,
    XBPS_STATE_TRANS_ADDPKG,
    XBPS_STATE_ALTGROUP_ADDED,
    XBPS_STATE_ALTGROUP_REMOVED,
    XBPS_STATE_ALTGROUP_SWITCHED,
    XBPS_STATE_ALTGROUP_LINK_ADDED,
    XBPS_STATE_ALTGROUP_LINK_REMOVED,
}

// Transaction types
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum xbps_trans_type_t {
    XBPS_TRANS_UNKNOWN = 0,
    XBPS_TRANS_INSTALL,
    XBPS_TRANS_REINSTALL,
    XBPS_TRANS_UPDATE,
    XBPS_TRANS_CONFIGURE,
    XBPS_TRANS_REMOVE,
    XBPS_TRANS_HOLD,
    XBPS_TRANS_DOWNLOAD,
}

// Repository structure
#[repr(C)]
pub struct xbps_repo {
    pub entries: xbps_repo_entries,
    pub xhp: *mut xbps_handle,
    pub arch: *const c_char,
    pub idx: xbps_dictionary_t,
    pub index: xbps_dictionary_t,
    pub stage: xbps_dictionary_t,
    pub idxmeta: xbps_dictionary_t,
    pub uri: *const c_char,
    pub is_remote: bool,
    pub is_signed: bool,
}

#[repr(C)]
pub struct xbps_repo_entries {
    pub sqe_next: *mut xbps_repo,
}

// Constants
pub const XBPS_MAXPATH: usize = 512;
pub const XBPS_NAME_SIZE: usize = 64;
pub const XBPS_SHA256_DIGEST_SIZE: usize = 32;
pub const XBPS_SHA256_SIZE: usize = XBPS_SHA256_DIGEST_SIZE * 2 + 1;

pub const XBPS_PKGPROPS: &str = "props.plist";
pub const XBPS_PKGFILES: &str = "files.plist";
pub const XBPS_REPODATA_INDEX: &str = "index.plist";
pub const XBPS_REPODATA_STAGE: &str = "stage.plist";
pub const XBPS_REPODATA_META: &str = "index-meta.plist";

// Flag definitions
pub const XBPS_FLAG_VERBOSE: c_int = 0x00000001;
pub const XBPS_FLAG_FORCE_CONFIGURE: c_int = 0x00000002;
pub const XBPS_FLAG_FORCE_REMOVE_FILES: c_int = 0x00000004;
pub const XBPS_FLAG_INSTALL_AUTO: c_int = 0x00000010;
pub const XBPS_FLAG_DEBUG: c_int = 0x00000020;
pub const XBPS_FLAG_FORCE_UNPACK: c_int = 0x00000040;
pub const XBPS_FLAG_DISABLE_SYSLOG: c_int = 0x00000080;
pub const XBPS_FLAG_BESTMATCH: c_int = 0x00000100;
pub const XBPS_FLAG_IGNORE_CONF_REPOS: c_int = 0x00000200;
pub const XBPS_FLAG_REPOS_MEMSYNC: c_int = 0x00000400;
pub const XBPS_FLAG_FORCE_REMOVE_REVDEPS: c_int = 0x00000800;
pub const XBPS_FLAG_UNPACK_ONLY: c_int = 0x00001000;
pub const XBPS_FLAG_DOWNLOAD_ONLY: c_int = 0x00002000;
pub const XBPS_FLAG_IGNORE_FILE_CONFLICTS: c_int = 0x00004000;
pub const XBPS_FLAG_INSTALL_REPRO: c_int = 0x00008000;
pub const XBPS_FLAG_KEEP_CONFIG: c_int = 0x00010000;
pub const XBPS_FLAG_USE_STAGE: c_int = 0x00020000;

// Safe Rust wrapper for xbps_handle
pub struct Handle {
    inner: xbps_handle,
}

impl Handle {
    pub fn new() -> Result<Self> {
        let mut handle = xbps_handle {
            preserved_files: ptr::null_mut(),
            ignored_pkgs: ptr::null_mut(),
            noextract: ptr::null_mut(),
            repositories: ptr::null_mut(),
            lock_fd: 0,
            pkgdb_revdeps: ptr::null_mut(),
            vpkgd: ptr::null_mut(),
            vpkgd_conf: ptr::null_mut(),
            pkgdb: ptr::null_mut(),
            transd: ptr::null_mut(),
            state_cb: None,
            state_cb_data: ptr::null_mut(),
            unpack_cb: None,
            unpack_cb_data: ptr::null_mut(),
            fetch_cb: None,
            fetch_cb_data: ptr::null_mut(),
            pkgdb_plist: ptr::null_mut(),
            target_arch: ptr::null(),
            confdir: [0; 512],
            sysconfdir: [0; 512],
            rootdir: [0; 512],
            cachedir: [0; 512],
            metadir: [0; 512],
            native_arch: [0; 64],
            flags: 0,
        };

        unsafe {
            let rv = xbps_init(&mut handle);
            if rv != 0 {
                return Err(crate::error::XbpsDgraphError::InitFailed(
                    format!("xbps_init returned {}", rv)
                ));
            }
        }

        Ok(Handle { inner: handle })
    }

    pub fn set_flags(&mut self, flags: u32) {
        xbps_log_set_flags(flags as c_int);
        self.inner.flags = flags as c_int;
    }

    pub fn target_arch(&self) -> Option<String> {
        if self.inner.target_arch.is_null() {
            None
        } else {
            unsafe { CStr::from_ptr(self.inner.target_arch).to_str().ok().map(|s| s.to_string()) }
        }
    }

    pub fn native_arch(&self) -> String {
        unsafe { CStr::from_ptr(self.inner.native_arch.as_ptr()).to_str().unwrap_or("x86_64").to_string() }
    }

    pub fn as_mut_ptr(&mut self) -> *mut xbps_handle {
        &mut self.inner
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            xbps_end(&mut self.inner);
        }
    }
}

// Safe wrapper for xbps_dictionary_t
pub struct Dictionary {
    ptr: xbps_dictionary_t,
    owned: bool,
}

impl Dictionary {
    pub fn new() -> Option<Self> {
        let ptr = unsafe { xbps_dictionary_create() };
        if ptr.is_null() {
            None
        } else {
            Some(Self { ptr, owned: true })
        }
    }

    pub fn from_ptr(ptr: xbps_dictionary_t) -> Self {
        Self { ptr, owned: false }
    }

    pub fn as_ptr(&self) -> xbps_dictionary_t {
        self.ptr
    }

    pub fn count(&self) -> u32 {
        unsafe { xbps_dictionary_count(self.ptr) }
    }

    pub fn get(&self, key: &str) -> Option<Dictionary> {
        let c_key = CString::new(key).ok()?;
        let obj = unsafe { xbps_dictionary_get(self.ptr, c_key.as_ptr()) };
        if obj.is_null() {
            None
        } else {
            Some(Self { ptr: obj as xbps_dictionary_t, owned: false })
        }
    }

    pub fn set_cstring(&self, key: &str, val: &str) -> Result<()> {
        let c_key = CString::new(key).map_err(|_| XbpsDgraphError::InvalidArgument("invalid key".to_string()))?;
        let c_val = CString::new(val).map_err(|_| XbpsDgraphError::InvalidArgument("invalid value".to_string()))?;
        if unsafe { xbps_dictionary_set_cstring(self.ptr, c_key.as_ptr(), c_val.as_ptr()) } {
            Ok(())
        } else {
            Err(XbpsDgraphError::Internal("failed to set cstring".to_string()))
        }
    }

    pub fn set_uint16(&self, key: &str, val: u16) -> Result<()> {
        let c_key = CString::new(key).map_err(|_| XbpsDgraphError::InvalidArgument("invalid key".to_string()))?;
        if unsafe { xbps_dictionary_set_uint16(self.ptr, c_key.as_ptr(), val) } {
            Ok(())
        } else {
            Err(XbpsDgraphError::Internal("failed to set uint16".to_string()))
        }
    }

    pub fn set_data(&self, key: &str, data: &[u8]) -> Result<()> {
        let c_key = CString::new(key).map_err(|_| XbpsDgraphError::InvalidArgument("invalid key".to_string()))?;
        let data_ptr = unsafe { crate::xbps::xbps_data_create_data(data.as_ptr() as *const c_char, data.len()) };
        if data_ptr.is_null() {
            return Err(XbpsDgraphError::Internal("failed to create data".to_string()));
        }
        if unsafe { xbps_dictionary_set(self.ptr, c_key.as_ptr(), data_ptr as *mut c_void) } {
            Ok(())
        } else {
            Err(XbpsDgraphError::Internal("failed to set data".to_string()))
        }
    }

    pub fn remove(&self, key: &str) {
        let c_key = CString::new(key).ok();
        if let Some(c_key) = c_key {
            unsafe { xbps_dictionary_remove(self.ptr, c_key.as_ptr()) }
        }
    }

    pub fn get_cstring(&self, key: &str) -> Option<String> {
        let c_key = CString::new(key).ok()?;
        let mut val: *const c_char = ptr::null();
        unsafe { xbps_dictionary_get_cstring_nocopy(self.ptr, c_key.as_ptr(), &mut val) };
        if val.is_null() {
            None
        } else {
            unsafe { CStr::from_ptr(val).to_str().ok().map(|s| s.to_string()) }
        }
    }

    pub fn get_uint16(&self, key: &str) -> Option<u16> {
        let c_key = CString::new(key).ok()?;
        let mut val: u16 = 0;
        if unsafe { xbps_dictionary_get_uint16(self.ptr, c_key.as_ptr(), &mut val) } {
            Some(val)
        } else {
            None
        }
    }
}

impl Drop for Dictionary {
    fn drop(&mut self) {
        if self.owned && !self.ptr.is_null() {
            unsafe { xbps_object_release(self.ptr as xbps_object_t) }
        }
    }
}

// Safe wrapper for xbps_array_t
pub struct Array {
    ptr: xbps_array_t,
    owned: bool,
}

impl Array {
    pub fn new() -> Option<Self> {
        let ptr = unsafe { xbps_array_create() };
        if ptr.is_null() {
            None
        } else {
            Some(Self { ptr, owned: true })
        }
    }

    pub fn from_ptr(ptr: xbps_array_t) -> Self {
        Self { ptr, owned: false }
    }

    pub fn as_ptr(&self) -> xbps_array_t {
        self.ptr
    }

    pub fn count(&self) -> u32 {
        unsafe { xbps_array_count(self.ptr) }
    }

    pub fn add_cstring(&self, val: &str) -> Result<()> {
        let c_val = CString::new(val)
            .map_err(|_| XbpsDgraphError::InvalidArgument("invalid string".to_string()))?;
        if unsafe { xbps_array_add_cstring(self.ptr, c_val.as_ptr()) } {
            Ok(())
        } else {
            Err(XbpsDgraphError::Internal("failed to add cstring to array".to_string()))
        }
    }
}

impl Drop for Array {
    fn drop(&mut self) {
        if self.owned && !self.ptr.is_null() {
            unsafe { xbps_object_release(self.ptr as xbps_object_t) }
        }
    }
}

// Safe wrapper for xbps_repo
pub struct Repo {
    ptr: *mut xbps_repo,
}

impl Repo {
    pub fn from_ptr(ptr: *mut xbps_repo) -> Self {
        Self { ptr }
    }

    pub fn as_ptr(&self) -> *mut xbps_repo {
        self.ptr
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe { xbps_repo_release(self.ptr) }
        }
    }
}