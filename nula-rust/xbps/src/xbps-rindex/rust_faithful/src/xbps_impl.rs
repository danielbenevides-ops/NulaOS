// Pure Rust implementations of libxbps FFI functions
// Simple implementations for xbps-rindex - just enough to link and run.

use crate::crypto::sha256_digest;
use std::sync::{Mutex, OnceLock};
use std::collections::HashMap;
use std::io::{Read, Cursor};
use std::fs::File;
use std::path::Path;
use num_traits::ToPrimitive;

// Archive handling imports
use tar::Archive;
use flate2::read::GzDecoder;
use bzip2::read::BzDecoder;
use xz2::read::XzDecoder;
use zstd::stream::read::Decoder as ZstdDecoder;
use lz4_flex::frame::FrameDecoder as Lz4Decoder;

// Plist parsing
use plist::{Dictionary as PlistDictionary, Value as PlistValue};

// Simple static storage for objects
static DICT_STORE: OnceLock<Mutex<HashMap<usize, DictionaryData>>> = OnceLock::new();
static ARRAY_STORE: OnceLock<Mutex<HashMap<usize, ArrayData>>> = OnceLock::new();
static STRING_STORE: OnceLock<Mutex<HashMap<usize, String>>> = OnceLock::new();
static DATA_STORE: OnceLock<Mutex<HashMap<usize, Vec<u8>>>> = OnceLock::new();
static NEXT_ID: OnceLock<std::sync::atomic::AtomicUsize> = OnceLock::new();

fn get_next_id() -> usize {
    NEXT_ID.get_or_init(|| std::sync::atomic::AtomicUsize::new(1))
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

#[derive(Clone, PartialEq, Debug)]
struct DictionaryData {
    entries: HashMap<String, ObjectValue>,
}

#[derive(Clone, PartialEq, Debug)]
struct ArrayData {
    entries: Vec<ObjectValue>,
}

#[derive(Clone, PartialEq, Debug)]
enum ObjectValue {
    String(String),
    Number(u64),
    Data(Vec<u8>),
    Bool(bool),
    Dictionary(DictionaryData),
    Array(ArrayData),
}

impl DictionaryData {
    fn new() -> Self {
        Self { entries: HashMap::new() }
    }
}

impl ArrayData {
    fn new() -> Self {
        Self { entries: Vec::new() }
    }
}

fn dict_store() -> &'static Mutex<HashMap<usize, DictionaryData>> {
    DICT_STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn array_store() -> &'static Mutex<HashMap<usize, ArrayData>> {
    ARRAY_STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn string_store() -> &'static Mutex<HashMap<usize, String>> {
    STRING_STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn data_store() -> &'static Mutex<HashMap<usize, Vec<u8>>> {
    DATA_STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

// Simple pointer encoding: high bits = type, low bits = id
const TYPE_DICT: usize = 0x100000000;
const TYPE_ARRAY: usize = 0x200000000;
const TYPE_STRING: usize = 0x300000000;
const TYPE_DATA: usize = 0x400000000;

fn make_dict_ptr(id: usize) -> *mut c_void { (TYPE_DICT | id) as *mut c_void }
fn make_array_ptr(id: usize) -> *mut c_void { (TYPE_ARRAY | id) as *mut c_void }
fn make_string_ptr(id: usize) -> *mut c_void { (TYPE_STRING | id) as *mut c_void }
fn make_data_ptr(id: usize) -> *mut c_void { (TYPE_DATA | id) as *mut c_void }

fn get_type(ptr: *mut c_void) -> usize {
    (ptr as usize) & 0xF00000000
}

fn get_id(ptr: *mut c_void) -> usize {
    (ptr as usize) & 0x0FFFFFFFF
}

fn dict_get(ptr: *mut c_void) -> Option<usize> {
    if get_type(ptr) == TYPE_DICT { Some(get_id(ptr)) } else { None }
}

fn array_get(ptr: *mut c_void) -> Option<usize> {
    if get_type(ptr) == TYPE_ARRAY { Some(get_id(ptr)) } else { None }
}

fn string_get(ptr: *mut c_void) -> Option<usize> {
    if get_type(ptr) == TYPE_STRING { Some(get_id(ptr)) } else { None }
}

fn data_get(ptr: *mut c_void) -> Option<usize> {
    if get_type(ptr) == TYPE_DATA { Some(get_id(ptr)) } else { None }
}

// ============================================================================
// Core initialization
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn xbps_init(xhp: *mut xbps_handle) -> c_int {
    if xhp.is_null() { return -1; }
    
    let native_arch = std::env::consts::ARCH;
    let arch_cstr = CString::new(native_arch).unwrap_or_else(|_| CString::new("x86_64").unwrap());
    ptr::copy_nonoverlapping(arch_cstr.as_ptr(), (*xhp).native_arch.as_mut_ptr(), arch_cstr.as_bytes().len().min(63));
    (*xhp).native_arch[63] = 0;
    
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let dirs = [
        ("confdir", format!("{}/.xbps", home)),
        ("sysconfdir", "/etc/xbps".to_string()),
        ("rootdir", "/".to_string()),
        ("cachedir", format!("{}/.cache/xbps", home)),
        ("metadir", "/var/db/xbps".to_string()),
    ];
    
    for (field, path) in dirs {
        let cstr = CString::new(path).unwrap_or_else(|_| CString::new("").unwrap());
        let dst = match field {
            "confdir" => &mut (*xhp).confdir,
            "sysconfdir" => &mut (*xhp).sysconfdir,
            "rootdir" => &mut (*xhp).rootdir,
            "cachedir" => &mut (*xhp).cachedir,
            "metadir" => &mut (*xhp).metadir,
            _ => continue,
        };
        let len = cstr.as_bytes().len().min(511);
        ptr::copy_nonoverlapping(cstr.as_ptr(), dst.as_mut_ptr(), len);
        dst[len] = 0;
    }
    
    (*xhp).preserved_files = ptr::null_mut();
    (*xhp).ignored_pkgs = ptr::null_mut();
    (*xhp).noextract = ptr::null_mut();
    (*xhp).repositories = ptr::null_mut();
    (*xhp).lock_fd = -1;
    (*xhp).pkgdb_revdeps = ptr::null_mut();
    (*xhp).vpkgd = ptr::null_mut();
    (*xhp).vpkgd_conf = ptr::null_mut();
    (*xhp).pkgdb = ptr::null_mut();
    (*xhp).transd = ptr::null_mut();
    (*xhp).state_cb = None;
    (*xhp).state_cb_data = ptr::null_mut();
    (*xhp).unpack_cb = None;
    (*xhp).unpack_cb_data = ptr::null_mut();
    (*xhp).fetch_cb = None;
    (*xhp).fetch_cb_data = ptr::null_mut();
    (*xhp).pkgdb_plist = ptr::null_mut();
    (*xhp).target_arch = ptr::null();
    (*xhp).flags = 0;
    
    0
}

#[no_mangle]
pub unsafe extern "C" fn xbps_end(_xhp: *mut xbps_handle) {}

// ============================================================================
// Package name/version utilities
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn xbps_pkg_name(buf: *mut c_char, bufsize: usize, pkgver: *const c_char) -> bool {
    if buf.is_null() || pkgver.is_null() || bufsize == 0 { return false; }
    let pkgver_str = match CStr::from_ptr(pkgver).to_str() { Ok(s) => s, Err(_) => return false };
    let name_end = pkgver_str.rfind('-').unwrap_or(pkgver_str.len());
    let name = &pkgver_str[..name_end];
    let name_bytes = name.as_bytes();
    let copy_len = name_bytes.len().min(bufsize - 1);
    ptr::copy_nonoverlapping(name_bytes.as_ptr() as *const c_char, buf, copy_len);
    *buf.add(copy_len) = 0;
    true
}

#[no_mangle]
pub unsafe extern "C" fn xbps_pkg_arch_match(_xhp: *mut xbps_handle, arch: *const c_char, _unused: *const c_char) -> bool {
    if arch.is_null() { return false; }
    let arch_str = match CStr::from_ptr(arch).to_str() { Ok(s) => s, Err(_) => return false };
    let native_arch = std::env::consts::ARCH;
    arch_str == native_arch || arch_str == "noarch"
}

#[no_mangle]
pub unsafe extern "C" fn xbps_cmpver(a: *const c_char, b: *const c_char) -> c_int {
    if a.is_null() || b.is_null() { return 0; }
    let a_str = match CStr::from_ptr(a).to_str() { Ok(s) => s, Err(_) => return 0 };
    let b_str = match CStr::from_ptr(b).to_str() { Ok(s) => s, Err(_) => return 0 };
    a_str.cmp(b_str) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn xbps_pkg_reverts(pkgd: xbps_dictionary_t, opkgver: *const c_char) -> bool {
    if pkgd.is_null() || opkgver.is_null() { return false; }
    let id = match dict_get(pkgd as *mut c_void) { Some(id) => id, None => return false };
    let dicts = dict_store();
    let binding = dicts.lock().unwrap();
    let dict = match binding.get(&id) { Some(d) => d, None => return false };
    let revert_key = "reverts";
    let revert_val = match dict.entries.get(revert_key) { Some(ObjectValue::String(s)) => s, _ => return false };
    let opkgver_str = match CStr::from_ptr(opkgver).to_str() { Ok(s) => s, Err(_) => return false };
    revert_val == opkgver_str
}

#[no_mangle]
pub unsafe extern "C" fn xbps_binpkg_pkgver(binpkg: *const c_char) -> *mut c_char {
    if binpkg.is_null() { return ptr::null_mut(); }
    let path_str = match CStr::from_ptr(binpkg).to_str() { Ok(s) => s, Err(_) => return ptr::null_mut() };
    let filename = std::path::Path::new(path_str).file_name().and_then(|s| s.to_str()).unwrap_or("");
    let name = filename.strip_suffix(".xbps").unwrap_or(filename);
    let parts: Vec<&str> = name.split('.').collect();
    if parts.len() < 2 { return ptr::null_mut(); }
    let pkgver = parts[..parts.len()-1].join(".");
    CString::new(pkgver).unwrap().into_raw()
}

// ============================================================================
// SHA256 file hashing
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn xbps_file_sha256(buf: *mut c_char, bufsize: usize, file: *const c_char) -> bool {
    if buf.is_null() || file.is_null() || bufsize < 65 { return false; }
    let file_str = match CStr::from_ptr(file).to_str() { Ok(s) => s, Err(_) => return false };
    let path = std::path::Path::new(file_str);
    let data = match std::fs::read(path) { Ok(d) => d, Err(_) => return false };
    let digest = sha256_digest(&data);
    let hex_str = hex::encode(&digest);
    if hex_str.len() + 1 > bufsize { return false; }
    ptr::copy_nonoverlapping(hex_str.as_ptr() as *const c_char, buf, hex_str.len());
    *buf.add(hex_str.len()) = 0;
    true
}

#[no_mangle]
pub unsafe extern "C" fn xbps_file_sha256_raw(digest: *mut u8, digestlen: usize, file: *const c_char) -> bool {
    if digest.is_null() || file.is_null() || digestlen < 32 { return false; }
    let file_str = match CStr::from_ptr(file).to_str() { Ok(s) => s, Err(_) => return false };
    let path = std::path::Path::new(file_str);
    let data = match std::fs::read(path) { Ok(d) => d, Err(_) => return false };
    let hash = sha256_digest(&data);
    if hash.len() != 32 { return false; }
    ptr::copy_nonoverlapping(hash.as_ptr(), digest, 32);
    true
}

#[no_mangle]
pub unsafe extern "C" fn xbps_file_sha256_check(file: *const c_char, sha256: *const c_char) -> c_int {
    if file.is_null() || sha256.is_null() { return -1; }
    let expected = match CStr::from_ptr(sha256).to_str() { Ok(s) => s, Err(_) => return -1 };
    let mut digest = [0u8; 32];
    if !xbps_file_sha256_raw(digest.as_mut_ptr(), 32, file) { return -1; }
    let actual = hex::encode(digest);
    if actual == expected { 0 } else { 1 }
}

// ============================================================================
// Dictionary operations
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn xbps_dictionary_create() -> xbps_dictionary_t {
    let id = get_next_id();
    dict_store().lock().unwrap().insert(id, DictionaryData::new());
    make_dict_ptr(id) as xbps_dictionary_t
}

#[no_mangle]
pub unsafe extern "C" fn xbps_dictionary_count(dict: xbps_dictionary_t) -> c_uint {
    let id = match dict_get(dict as *mut c_void) { Some(id) => id, None => return 0 };
    dict_store().lock().unwrap().get(&id).map(|d| d.entries.len() as c_uint).unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn xbps_dictionary_get(dict: xbps_dictionary_t, key: *const c_char) -> xbps_object_t {
    let id = match dict_get(dict as *mut c_void) { Some(id) => id, None => return ptr::null_mut() };
    let key_str = match CStr::from_ptr(key).to_str() { Ok(s) => s.to_string(), Err(_) => return ptr::null_mut() };
    
    // Clone the value while holding the lock, then release the lock before inserting into stores
    let dicts = dict_store();
    let binding = dicts.lock().unwrap();
    let dict = match binding.get(&id) { Some(d) => d, None => return ptr::null_mut() };
    
    // Clone the value to avoid holding the lock while inserting into stores
    let cloned_value = dict.entries.get(&key_str).cloned();
    drop(binding); // Release the lock before inserting into stores
    
    match cloned_value {
        Some(ObjectValue::String(s)) => {
            let sid = get_next_id();
            string_store().lock().unwrap().insert(sid, s.clone());
            make_string_ptr(sid) as xbps_object_t
        }
        Some(ObjectValue::Number(n)) => {
            let nid = get_next_id();
            let mut data = Vec::new();
            data.extend_from_slice(&n.to_le_bytes());
            data_store().lock().unwrap().insert(nid, data);
            make_data_ptr(nid) as xbps_object_t
        }
        Some(ObjectValue::Dictionary(d)) => {
            // Clone the dictionary and store it
            let cloned = d.clone();
            let dict_id = get_next_id();
            dict_store().lock().unwrap().insert(dict_id, cloned);
            make_dict_ptr(dict_id) as xbps_object_t
        }
        Some(ObjectValue::Array(a)) => {
            // Clone the array and store it
            let cloned = a.clone();
            let array_id = get_next_id();
            array_store().lock().unwrap().insert(array_id, cloned);
            make_array_ptr(array_id) as xbps_object_t
        }
        Some(ObjectValue::Data(d)) => {
            let did = get_next_id();
            data_store().lock().unwrap().insert(did, d.clone());
            make_data_ptr(did) as xbps_object_t
        }
        Some(ObjectValue::Bool(b)) => {
            // Booleans are stored as strings "true"/"false" for simplicity
            let s = if b { "true" } else { "false" };
            let sid = get_next_id();
            string_store().lock().unwrap().insert(sid, s.to_string());
            make_string_ptr(sid) as xbps_object_t
        }
        _ => ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn xbps_dictionary_set(dict: xbps_dictionary_t, key: *const c_char, obj: xbps_object_t) -> bool {
    let id = match dict_get(dict as *mut c_void) { Some(id) => id, None => return false };
    let key_str = match CStr::from_ptr(key).to_str() { Ok(s) => s.to_string(), Err(_) => return false };
    
    // Try to get object as string
    if let Some(sid) = string_get(obj as *mut c_void) {
        let s = string_store().lock().unwrap().get(&sid).cloned().unwrap_or_default();
        dict_store().lock().unwrap().entry(id).or_insert_with(DictionaryData::new)
            .entries.insert(key_str, ObjectValue::String(s));
        return true;
    }
    
    // Try to get object as data
    if let Some(did) = data_get(obj as *mut c_void) {
        let d = data_store().lock().unwrap().get(&did).cloned().unwrap_or_default();
        dict_store().lock().unwrap().entry(id).or_insert_with(DictionaryData::new)
            .entries.insert(key_str, ObjectValue::Data(d));
        return true;
    }
    
    // Try to get object as dictionary
    if let Some(dict_id) = dict_get(obj as *mut c_void) {
        // Need to clone the dictionary
        let dicts = dict_store();
        let binding = dicts.lock().unwrap();
        if let Some(src_dict) = binding.get(&dict_id) {
            let cloned = src_dict.clone();
            drop(binding);
            dict_store().lock().unwrap().entry(id).or_insert_with(DictionaryData::new)
                .entries.insert(key_str, ObjectValue::Dictionary(cloned));
            return true;
        }
        return false;
    }
    
    // Try to get object as array
    if let Some(array_id) = array_get(obj as *mut c_void) {
        let arrays = array_store();
        let binding = arrays.lock().unwrap();
        if let Some(src_array) = binding.get(&array_id) {
            let cloned = src_array.clone();
            drop(binding);
            dict_store().lock().unwrap().entry(id).or_insert_with(DictionaryData::new)
                .entries.insert(key_str, ObjectValue::Array(cloned));
            return true;
        }
        return false;
    }
    
    false
}

#[no_mangle]
pub unsafe extern "C" fn xbps_dictionary_set_cstring(dict: xbps_dictionary_t, key: *const c_char, val: *const c_char) -> bool {
    if dict.is_null() || key.is_null() || val.is_null() { return false; }
    let id = match dict_get(dict as *mut c_void) { Some(id) => id, None => return false };
    let key_str = match CStr::from_ptr(key).to_str() { Ok(s) => s.to_string(), Err(_) => return false };
    let val_str = match CStr::from_ptr(val).to_str() { Ok(s) => s.to_string(), Err(_) => return false };
    dict_store().lock().unwrap().entry(id).or_insert_with(DictionaryData::new)
        .entries.insert(key_str, ObjectValue::String(val_str));
    true
}

#[no_mangle]
pub unsafe extern "C" fn xbps_dictionary_set_cstring_nocopy(dict: xbps_dictionary_t, key: *const c_char, val: *const c_char) -> bool {
    xbps_dictionary_set_cstring(dict, key, val)
}

#[no_mangle]
pub unsafe extern "C" fn xbps_dictionary_set_uint64(dict: xbps_dictionary_t, key: *const c_char, val: u64) -> bool {
    if dict.is_null() || key.is_null() { return false; }
    let id = match dict_get(dict as *mut c_void) { Some(id) => id, None => return false };
    let key_str = match CStr::from_ptr(key).to_str() { Ok(s) => s.to_string(), Err(_) => return false };
    dict_store().lock().unwrap().entry(id).or_insert_with(DictionaryData::new)
        .entries.insert(key_str, ObjectValue::Number(val));
    true
}

#[no_mangle]
pub unsafe extern "C" fn xbps_dictionary_set_uint16(dict: xbps_dictionary_t, key: *const c_char, val: u16) -> bool {
    xbps_dictionary_set_uint64(dict, key, val as u64)
}

#[no_mangle]
pub unsafe extern "C" fn xbps_dictionary_get_uint16(dict: xbps_dictionary_t, key: *const c_char, val: *mut u16) -> bool {
    if dict.is_null() || key.is_null() || val.is_null() { return false; }
    let id = match dict_get(dict as *mut c_void) { Some(id) => id, None => return false };
    let key_str = match CStr::from_ptr(key).to_str() { Ok(s) => s, Err(_) => return false };
    let dicts = dict_store();
    let binding = dicts.lock().unwrap();
    let dict = match binding.get(&id) { Some(d) => d, None => return false };
    match dict.entries.get(key_str) {
        Some(ObjectValue::Number(n)) => { *val = *n as u16; true }
        Some(ObjectValue::String(s)) => { if let Ok(v) = s.parse::<u16>() { *val = v; true } else { false } }
        _ => false
    }
}

#[no_mangle]
pub unsafe extern "C" fn xbps_dictionary_remove(dict: xbps_dictionary_t, key: *const c_char) {
    if dict.is_null() || key.is_null() { return; }
    let id = match dict_get(dict as *mut c_void) { Some(id) => id, None => return };
    let key_str = match CStr::from_ptr(key).to_str() { Ok(s) => s.to_string(), Err(_) => return };
    dict_store().lock().unwrap().entry(id).or_insert_with(DictionaryData::new).entries.remove(&key_str);
}

#[no_mangle]
pub unsafe extern "C" fn xbps_dictionary_get_cstring_nocopy(dict: xbps_dictionary_t, key: *const c_char, val: *mut *const c_char) {
    if dict.is_null() || key.is_null() || val.is_null() { *val = ptr::null(); return; }
    let id = match dict_get(dict as *mut c_void) { Some(id) => id, None => { *val = ptr::null(); return } };
    let key_str = match CStr::from_ptr(key).to_str() { Ok(s) => s.to_string(), Err(_) => { *val = ptr::null(); return } };
    let dicts = dict_store();
    let binding = dicts.lock().unwrap();
    let dict = match binding.get(&id) { Some(d) => d, None => { *val = ptr::null(); return } };
    match dict.entries.get(&key_str) {
        Some(ObjectValue::String(s)) => {
            let cstr = CString::new(s.clone()).unwrap();
            *val = cstr.into_raw();
        }
        _ => *val = ptr::null(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn xbps_dictionary_externalize(dict: xbps_dictionary_t) -> *mut c_char {
    if dict.is_null() { return ptr::null_mut(); }
    let id = match dict_get(dict as *mut c_void) { Some(id) => id, None => return ptr::null_mut() };
    let dicts = dict_store();
    let binding = dicts.lock().unwrap();
    let dict = match binding.get(&id) { Some(d) => d, None => return ptr::null_mut() };
    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n");
    for (key, val) in &dict.entries {
        xml.push_str(&format!("  <key>{}</key>\n", escape_xml(key)));
        write_object_to_xml(&mut xml, val, 2);
    }
    xml.push_str("</dict>\n</plist>\n");
    CString::new(xml).unwrap().into_raw()
}

fn write_object_to_xml(xml: &mut String, val: &ObjectValue, indent: usize) {
    let indent_str = "  ".repeat(indent);
    match val {
        ObjectValue::String(s) => xml.push_str(&format!("{}<string>{}</string>\n", indent_str, escape_xml(s))),
        ObjectValue::Number(n) => xml.push_str(&format!("{}<integer>{}</integer>\n", indent_str, n)),
        ObjectValue::Bool(b) => xml.push_str(&format!("{}<{} />\n", indent_str, if *b { "true" } else { "false" })),
        ObjectValue::Dictionary(d) => {
            xml.push_str(&format!("{}<dict>\n", indent_str));
            for (k, v) in &d.entries {
                xml.push_str(&format!("{}  <key>{}</key>\n", indent_str, escape_xml(k)));
                write_object_to_xml(xml, v, indent + 2);
            }
            xml.push_str(&format!("{}</dict>\n", indent_str));
        }
        ObjectValue::Array(a) => {
            xml.push_str(&format!("{}<array>\n", indent_str));
            for v in &a.entries {
                write_object_to_xml(xml, v, indent + 1);
            }
            xml.push_str(&format!("{}</array>\n", indent_str));
        }
        ObjectValue::Data(d) => {
            // Encode binary data as base64
            use base64::Engine;
            let encoded = base64::engine::general_purpose::STANDARD.encode(d);
            xml.push_str(&format!("{}<data>{}</data>\n", indent_str, encoded));
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn xbps_dictionary_equals(dict1: xbps_dictionary_t, dict2: xbps_dictionary_t) -> bool {
    if dict1.is_null() && dict2.is_null() { return true; }
    if dict1.is_null() || dict2.is_null() { return false; }
    let id1 = match dict_get(dict1 as *mut c_void) { Some(id) => id, None => return false };
    let id2 = match dict_get(dict2 as *mut c_void) { Some(id) => id, None => return false };
    let dicts = dict_store();
    let binding = dicts.lock().unwrap();
    let d1 = binding.get(&id1);
    let d2 = binding.get(&id2);
    match (d1, d2) {
        (Some(d1), Some(d2)) => d1.entries == d2.entries,
        _ => false,
    }
}

#[no_mangle]
pub unsafe extern "C" fn xbps_dictionary_all_keys(dict: xbps_dictionary_t) -> xbps_array_t {
    if dict.is_null() { return ptr::null_mut(); }
    let id = match dict_get(dict as *mut c_void) { Some(id) => id, None => return ptr::null_mut() };
    let dicts = dict_store();
    let binding = dicts.lock().unwrap();
    let dict = match binding.get(&id) { Some(d) => d, None => return ptr::null_mut() };
    let array_id = get_next_id();
    let array = ArrayData { entries: dict.entries.keys().map(|k| ObjectValue::String(k.clone())).collect() };
    drop(binding);
    array_store().lock().unwrap().insert(array_id, array);
    make_array_ptr(array_id) as xbps_array_t
}

#[no_mangle]
pub unsafe extern "C" fn xbps_dictionary_iterator(_dict: xbps_dictionary_t) -> xbps_object_iterator_t { ptr::null_mut() }

#[no_mangle]
pub unsafe extern "C" fn xbps_dictionary_copy_mutable(dict: xbps_dictionary_t) -> xbps_dictionary_t {
    if dict.is_null() { return ptr::null_mut(); }
    let id = match dict_get(dict as *mut c_void) { Some(id) => id, None => return ptr::null_mut() };
    let dicts = dict_store();
    let binding = dicts.lock().unwrap();
    let dict = match binding.get(&id) { Some(d) => d.clone(), None => return ptr::null_mut() };
    let new_id = get_next_id();
    drop(binding);
    dicts.lock().unwrap().insert(new_id, dict);
    make_dict_ptr(new_id) as xbps_dictionary_t
}

#[no_mangle]
pub unsafe extern "C" fn xbps_dictionary_get_keysym(_dict: xbps_dictionary_t, _keysym: xbps_object_t) -> xbps_dictionary_t { ptr::null_mut() }

// ============================================================================
// Array operations
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn xbps_array_create() -> xbps_array_t {
    let id = get_next_id();
    array_store().lock().unwrap().insert(id, ArrayData::new());
    make_array_ptr(id) as xbps_array_t
}

#[no_mangle]
pub unsafe extern "C" fn xbps_array_count(array: xbps_array_t) -> c_uint {
    let id = match array_get(array as *mut c_void) { Some(id) => id, None => return 0 };
    array_store().lock().unwrap().get(&id).map(|a| a.entries.len() as c_uint).unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn xbps_array_add_cstring(array: xbps_array_t, val: *const c_char) -> bool {
    if array.is_null() || val.is_null() { return false; }
    let id = match array_get(array as *mut c_void) { Some(id) => id, None => return false };
    let val_str = match CStr::from_ptr(val).to_str() { Ok(s) => s.to_string(), Err(_) => return false };
    array_store().lock().unwrap().entry(id).or_insert_with(ArrayData::new)
        .entries.push(ObjectValue::String(val_str));
    true
}

#[no_mangle]
pub unsafe extern "C" fn xbps_array_get_cstring_nocopy(array: xbps_array_t, idx: c_uint, val: *mut *const c_char) {
    if array.is_null() || val.is_null() { *val = ptr::null(); return; }
    let id = match array_get(array as *mut c_void) { Some(id) => id, None => { *val = ptr::null(); return } };
    let arrays = array_store();
    let binding = arrays.lock().unwrap();
    let array = match binding.get(&id) { Some(a) => a, None => { *val = ptr::null(); return } };
    if let Some(ObjectValue::String(s)) = array.entries.get(idx as usize) {
        let cstr = CString::new(s.clone()).unwrap();
        *val = cstr.into_raw();
    } else { *val = ptr::null(); }
}

#[no_mangle]
pub unsafe extern "C" fn xbps_array_foreach_cb_multi(
    xhp: *mut xbps_handle,
    array: xbps_array_t,
    _dict: xbps_dictionary_t,
    fn_cb: extern "C" fn(*mut xbps_handle, xbps_object_t, *const c_char, *mut c_void, *mut bool) -> c_int,
    arg: *mut c_void,
) -> c_int {
    if array.is_null() { return 0; }
    let id = match array_get(array as *mut c_void) { Some(id) => id, None => return 0 };
    let arrays = array_store();
    let binding = arrays.lock().unwrap();
    let array = match binding.get(&id) { Some(a) => a, None => return 0 };
    let mut done = false;
    for (idx, obj) in array.entries.iter().enumerate() {
        if done { break; }
        let key_cstr = CString::new(idx.to_string()).unwrap();
        let obj_ptr = match obj {
            ObjectValue::String(s) => {
                let sid = get_next_id();
                string_store().lock().unwrap().insert(sid, s.clone());
                make_string_ptr(sid) as xbps_object_t
            }
            _ => ptr::null_mut(),
        };
        let rv = fn_cb(xhp, obj_ptr, key_cstr.as_ptr(), arg, &mut done);
        if rv != 0 { return rv; }
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn xbps_array_foreach_cb(_xhp: *mut xbps_handle, _array: xbps_array_t, _dict: xbps_dictionary_t, _fn_cb: extern "C" fn(...) -> c_int, _arg: *mut c_void) -> c_int { 0 }

#[no_mangle]
pub unsafe extern "C" fn xbps_array_all_keys(dict: xbps_dictionary_t) -> xbps_array_t {
    xbps_dictionary_all_keys(dict)
}

// ============================================================================
// Object operations
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn xbps_object_release(_obj: xbps_object_t) {}

#[no_mangle]
pub unsafe extern "C" fn xbps_object_iterator(_obj: xbps_object_t) -> xbps_object_iterator_t { ptr::null_mut() }
#[no_mangle]
pub unsafe extern "C" fn xbps_object_iterator_next(_iter: xbps_object_iterator_t) -> xbps_object_t { ptr::null_mut() }
#[no_mangle]
pub unsafe extern "C" fn xbps_object_iterator_release(_iter: xbps_object_iterator_t) {}
#[no_mangle]
pub unsafe extern "C" fn xbps_dictionary_keysym_cstring_nocopy(_keysym: xbps_object_t) -> *const c_char { ptr::null() }

#[no_mangle]
pub unsafe extern "C" fn xbps_string_cstring_nocopy(str: xbps_object_t) -> *const c_char {
    if str.is_null() { return ptr::null(); }
    let id = match string_get(str as *mut c_void) { Some(id) => id, None => return ptr::null() };
    let strings = string_store();
    let s = match strings.lock().unwrap().get(&id) { Some(s) => s.clone(), None => return ptr::null() };
    CString::new(s).unwrap().into_raw()
}

// ============================================================================
// Data operations
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn xbps_data_create_data(buf: *const c_char, len: usize) -> xbps_data_t {
    if buf.is_null() || len == 0 { return ptr::null_mut(); }
    let slice = std::slice::from_raw_parts(buf as *const u8, len);
    let id = get_next_id();
    data_store().lock().unwrap().insert(id, slice.to_vec());
    make_data_ptr(id) as xbps_data_t
}

#[no_mangle]
pub unsafe extern "C" fn xbps_data_equals(data1: xbps_data_t, data2: xbps_data_t) -> bool {
    if data1.is_null() && data2.is_null() { return true; }
    if data1.is_null() || data2.is_null() { return false; }
    let id1 = match data_get(data1 as *mut c_void) { Some(id) => id, None => return false };
    let id2 = match data_get(data2 as *mut c_void) { Some(id) => id, None => return false };
    let data_store_lock = data_store();
    let binding = data_store_lock.lock().unwrap();
    let d1 = binding.get(&id1);
    let d2 = binding.get(&id2);
    match (d1, d2) {
        (Some(d1), Some(d2)) => d1 == d2,
        _ => false,
    }
}

// ============================================================================
// Repository operations
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn xbps_repo_lock(repodir: *const c_char, arch: *const c_char) -> c_int {
    if repodir.is_null() || arch.is_null() { return -1; }
    let repo_str = match CStr::from_ptr(repodir).to_str() { Ok(s) => s, Err(_) => return -1 };
    let arch_str = match CStr::from_ptr(arch).to_str() { Ok(s) => s, Err(_) => return -1 };
    let lock_path = format!("{}/{}-repodata.lock", repo_str, arch_str);
    let lock_file = std::fs::OpenOptions::new().create(true).write(true).open(&lock_path);
    match lock_file {
        Ok(f) => {
            #[cfg(unix)] { use fs2::FileExt; if f.lock_exclusive().is_err() { return -1; } }
            0
        }
        Err(_) => -1,
    }
}

#[no_mangle]
pub unsafe extern "C" fn xbps_repo_unlock(repodir: *const c_char, arch: *const c_char, _fd: c_int) {
    if repodir.is_null() || arch.is_null() { return; }
    let repo_str = match CStr::from_ptr(repodir).to_str() { Ok(s) => s, Err(_) => return };
    let arch_str = match CStr::from_ptr(arch).to_str() { Ok(s) => s, Err(_) => return };
    let lock_path = format!("{}/{}-repodata.lock", repo_str, arch_str);
    let _ = std::fs::remove_file(lock_path);
}

#[no_mangle]
pub unsafe extern "C" fn xbps_repo_open(xhp: *mut xbps_handle, repodir: *const c_char) -> *mut xbps_repo {
    if xhp.is_null() || repodir.is_null() { return ptr::null_mut(); }
    let repo_str = match CStr::from_ptr(repodir).to_str() { Ok(s) => s.to_string(), Err(_) => return ptr::null_mut() };
    let native_arch = std::ffi::CStr::from_ptr((*xhp).native_arch.as_ptr()).to_str().unwrap_or("x86_64");
    let arch_cstr = CString::new(native_arch).unwrap();
    let repo = Box::new(xbps_repo {
        entries: xbps_repo_entries { sqe_next: ptr::null_mut() },
        xhp,
        arch: arch_cstr.into_raw(),
        idx: ptr::null_mut(),
        index: xbps_dictionary_create(),
        stage: xbps_dictionary_create(),
        idxmeta: ptr::null_mut(),
        uri: CString::new(repo_str).unwrap().into_raw(),
        is_remote: false,
        is_signed: false,
    });
    Box::into_raw(repo)
}

#[no_mangle]
pub unsafe extern "C" fn xbps_repo_release(repo: *mut xbps_repo) {
    if repo.is_null() { return; }
    let repo = Box::from_raw(repo);
    if !repo.index.is_null() { xbps_object_release(repo.index as xbps_object_t); }
    if !repo.stage.is_null() { xbps_object_release(repo.stage as xbps_object_t); }
    if !repo.idxmeta.is_null() { xbps_object_release(repo.idxmeta as xbps_object_t); }
    if !repo.arch.is_null() { CString::from_raw(repo.arch as *mut c_char); }
    if !repo.uri.is_null() { CString::from_raw(repo.uri as *mut c_char); }
}

#[no_mangle]
pub unsafe extern "C" fn xbps_repo_store(_xhp: *mut xbps_handle, _url: *const c_char) -> bool { false }
#[no_mangle]
pub unsafe extern "C" fn xbps_repo_remove(_xhp: *mut xbps_handle, _url: *const c_char) -> bool { false }

// ============================================================================
// Archive operations
// ============================================================================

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
fn decompress_data(data: &[u8], format: &str) -> Option<Vec<u8>> {
    let mut decompressed = Vec::new();
    let cursor = Cursor::new(data);
    
    let mut reader: Box<dyn Read> = match format {
        "zstd" => {
            let decoder = ZstdDecoder::new(cursor).ok()?;
            Box::new(decoder)
        }
        "gzip" => {
            let decoder = GzDecoder::new(cursor);
            Box::new(decoder)
        }
        "bzip2" => {
            let decoder = BzDecoder::new(cursor);
            Box::new(decoder)
        }
        "xz" => {
            let decoder = XzDecoder::new(cursor);
            Box::new(decoder)
        }
        "lz4" => {
            let decoder = Lz4Decoder::new(cursor);
            Box::new(decoder)
        }
        _ => return None,
    };
    
    reader.read_to_end(&mut decompressed).ok()?;
    Some(decompressed)
}

/// Extract props.plist from tar archive data
fn extract_props_plist(tar_data: &[u8]) -> Option<Vec<u8>> {
    let cursor = Cursor::new(tar_data);
    let mut archive = Archive::new(cursor);
    
    for entry in archive.entries().ok()? {
        let mut entry = entry.ok()?;
        let path = entry.path().ok()?.to_string_lossy().to_string();
        
        if path == "./props.plist" || path == "props.plist" {
            let mut content = Vec::new();
            entry.read_to_end(&mut content).ok()?;
            return Some(content);
        }
    }
    None
}

/// Convert plist Value to internal ObjectValue
fn plist_value_to_object(value: &PlistValue) -> Option<ObjectValue> {
    match value {
        PlistValue::String(s) => Some(ObjectValue::String(s.clone())),
        PlistValue::Integer(i) => {
            // plist::Integer implements ToString/Display
            Some(ObjectValue::Number(i.to_string().parse::<u64>().unwrap_or(0)))
        }
        PlistValue::Real(_) => None, // Not supported
        PlistValue::Data(d) => Some(ObjectValue::Data(d.clone())),
        PlistValue::Boolean(b) => Some(ObjectValue::Bool(*b)),
        PlistValue::Array(arr) => {
            let mut result = Vec::new();
            for item in arr {
                result.push(plist_value_to_object(item)?);
            }
            Some(ObjectValue::Array(ArrayData { entries: result }))
        }
        PlistValue::Dictionary(dict) => {
            let mut entries = HashMap::new();
            for (k, v) in dict {
                entries.insert(k.clone(), plist_value_to_object(v)?);
            }
            Some(ObjectValue::Dictionary(DictionaryData { entries }))
        }
        PlistValue::Date(_) => None, // Not supported
        PlistValue::Uid(_) => None,  // Not supported
        _ => None, // Non-exhaustive enum
    }
}

#[no_mangle]
pub unsafe extern "C" fn xbps_archive_fetch_plist(url: *const c_char, _p: *const c_char) -> xbps_dictionary_t {
    if url.is_null() {
        return xbps_dictionary_create();
    }
    
    let file_str = match CStr::from_ptr(url).to_str() {
        Ok(s) => s,
        Err(_) => {
            return xbps_dictionary_create();
        }
    };
    
    // Read the package file
    let path = Path::new(file_str);
    let mut file = match File::open(path) {
        Ok(f) => f,
        Err(_) => {
            return xbps_dictionary_create();
        }
    };
    
    let mut data = Vec::new();
    if let Err(_) = file.read_to_end(&mut data) {
        return xbps_dictionary_create();
    }
    
    // Detect compression format
    let compression = detect_compression(&data).unwrap_or("zstd");
    
    // Decompress
    let tar_data = match decompress_data(&data, compression) {
        Some(d) => d,
        None => {
            return xbps_dictionary_create();
        }
    };
    
    // Extract props.plist from tar
    let props_data = match extract_props_plist(&tar_data) {
        Some(d) => d,
        None => {
            return xbps_dictionary_create();
        }
    };
    
    // Parse plist XML
    let plist_value = match plist::from_bytes::<PlistValue>(&props_data) {
        Ok(v) => v,
        Err(_) => {
            return xbps_dictionary_create();
        }
    };
    
    // Convert to internal Dictionary
    let dict_obj = match plist_value_to_object(&plist_value) {
        Some(ObjectValue::Dictionary(dict)) => dict,
        _ => {
            return xbps_dictionary_create();
        }
    };
    
    // Store in dict store and return pointer
    let id = get_next_id();
    dict_store().lock().unwrap().insert(id, dict_obj);
    make_dict_ptr(id) as xbps_dictionary_t
}

#[no_mangle]
pub unsafe extern "C" fn xbps_archive_fetch_file(_url: *const c_char, _fname: *const c_char) -> *mut c_char { ptr::null_mut() }
#[no_mangle]
pub unsafe extern "C" fn xbps_archive_fetch_file_into_fd(_url: *const c_char, _fname: *const c_char, _fd: c_int) -> c_int { 0 }
#[no_mangle]
pub unsafe extern "C" fn xbps_archive_append_buf(
    _ar: *mut c_void, _buf: *const c_char, _len: usize, _filename: *const c_char,
    _mode: c_int, _uname: *const c_char, _gname: *const c_char,
) -> c_int { 0 }

// ============================================================================
// Package database operations (stubs)
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn xbps_pkgdb_lock(_xhp: *mut xbps_handle) -> c_int { 0 }
#[no_mangle]
pub unsafe extern "C" fn xbps_pkgdb_unlock(_xhp: *mut xbps_handle) {}
#[no_mangle]
pub unsafe extern "C" fn xbps_pkgdb_foreach_cb(_xhp: *mut xbps_handle, _fn_cb: extern "C" fn(...) -> c_int, _arg: *mut c_void) -> c_int { 0 }
#[no_mangle]
pub unsafe extern "C" fn xbps_pkgdb_foreach_cb_multi(_xhp: *mut xbps_handle, _fn_cb: extern "C" fn(...) -> c_int, _arg: *mut c_void) -> c_int { 0 }
#[no_mangle]
pub unsafe extern "C" fn xbps_pkgdb_get_pkg(_xhp: *mut xbps_handle, _pkg: *const c_char) -> xbps_dictionary_t { ptr::null_mut() }
#[no_mangle]
pub unsafe extern "C" fn xbps_pkgdb_get_virtualpkg(_xhp: *mut xbps_handle, _pkg: *const c_char) -> xbps_dictionary_t { ptr::null_mut() }
#[no_mangle]
pub unsafe extern "C" fn xbps_pkgdb_get_pkg_files(_xhp: *mut xbps_handle, _pkg: *const c_char) -> xbps_dictionary_t { ptr::null_mut() }
#[no_mangle]
pub unsafe extern "C" fn xbps_pkgdb_get_pkg_revdeps(_xhp: *mut xbps_handle, _pkg: *const c_char) -> xbps_array_t { ptr::null_mut() }
#[no_mangle]
pub unsafe extern "C" fn xbps_pkgdb_get_pkg_fulldeptree(_xhp: *mut xbps_handle, _pkg: *const c_char) -> xbps_array_t { ptr::null_mut() }
#[no_mangle]
pub unsafe extern "C" fn xbps_pkgdb_update(_xhp: *mut xbps_handle, _flush: bool, _update: bool) -> c_int { 0 }
#[no_mangle]
pub unsafe extern "C" fn xbps_pkgdb_get_pkg_orphans(_xhp: *mut xbps_handle, _orphans: xbps_array_t) -> xbps_array_t { ptr::null_mut() }

// ============================================================================
// Transaction operations (stubs)
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn xbps_transaction_install_pkg(_xhp: *mut xbps_handle, _pkg: *const c_char, _force: bool) -> c_int { 0 }
#[no_mangle]
pub unsafe extern "C" fn xbps_transaction_update_pkg(_xhp: *mut xbps_handle, _pkgname: *const c_char, _force: bool) -> c_int { 0 }
#[no_mangle]
pub unsafe extern "C" fn xbps_transaction_update_packages(_xhp: *mut xbps_handle) -> c_int { 0 }
#[no_mangle]
pub unsafe extern "C" fn xbps_transaction_remove_pkg(_xhp: *mut xbps_handle, _pkgname: *const c_char, _recursive: bool) -> c_int { 0 }
#[no_mangle]
pub unsafe extern "C" fn xbps_transaction_autoremove_pkgs(_xhp: *mut xbps_handle) -> c_int { 0 }
#[no_mangle]
pub unsafe extern "C" fn xbps_transaction_prepare(_xhp: *mut xbps_handle) -> c_int { 0 }
#[no_mangle]
pub unsafe extern "C" fn xbps_transaction_commit(_xhp: *mut xbps_handle) -> c_int { 0 }
#[no_mangle]
pub unsafe extern "C" fn xbps_transaction_pkg_type(_pkg_repod: xbps_dictionary_t) -> xbps_trans_type_t { xbps_trans_type_t::XBPS_TRANS_UNKNOWN }
#[no_mangle]
pub unsafe extern "C" fn xbps_transaction_pkg_type_set(_pkg_repod: xbps_dictionary_t, _type_: xbps_trans_type_t) -> bool { false }

// ============================================================================
// Rpool operations (stubs)
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn xbps_rpool_release(_xhp: *mut xbps_handle) {}
#[no_mangle]
pub unsafe extern "C" fn xbps_rpool_sync(_xhp: *mut xbps_handle, _uri: *const c_char) -> c_int { 0 }
#[no_mangle]
pub unsafe extern "C" fn xbps_rpool_foreach(_xhp: *mut xbps_handle, _fn_cb: extern "C" fn(...) -> c_int, _arg: *mut c_void) -> c_int { 0 }
#[no_mangle]
pub unsafe extern "C" fn xbps_rpool_get_repo(_url: *const c_char) -> *mut xbps_repo { ptr::null_mut() }
#[no_mangle]
pub unsafe extern "C" fn xbps_rpool_get_pkg(_xhp: *mut xbps_handle, _pkg: *const c_char) -> xbps_dictionary_t { ptr::null_mut() }
#[no_mangle]
pub unsafe extern "C" fn xbps_rpool_get_virtualpkg(_xhp: *mut xbps_handle, _pkg: *const c_char) -> xbps_dictionary_t { ptr::null_mut() }
#[no_mangle]
pub unsafe extern "C" fn xbps_rpool_get_pkg_revdeps(_xhp: *mut xbps_handle, _pkg: *const c_char) -> xbps_array_t { ptr::null_mut() }
#[no_mangle]
pub unsafe extern "C" fn xbps_rpool_get_pkg_fulldeptree(_xhp: *mut xbps_handle, _pkg: *const c_char) -> xbps_array_t { ptr::null_mut() }

// ============================================================================
// Debug/Error/Warning message helpers (libxbps log.c equivalents)
//
// libxbps exposes these as C-variadic functions (printf-style). Defining
// C-variadic functions is unstable in Rust, and nothing in this crate calls
// them through the C ABI, so they are implemented as plain Rust functions
// taking pre-formatted `fmt::Arguments` (use the `xbps_*!` macros below).
// Semantics follow lib/log.c: debug output only with XBPS_FLAG_DEBUG,
// verbose output only with XBPS_FLAG_VERBOSE, errors/warnings always.
// ============================================================================

static XBPS_LOG_FLAGS: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

/// Record the handle flags used by the logging helpers (called by Handle::set_flags).
pub fn xbps_log_set_flags(flags: c_int) {
    XBPS_LOG_FLAGS.store(flags, std::sync::atomic::Ordering::Relaxed);
}

fn xbps_log_flag(flag: c_int) -> bool {
    XBPS_LOG_FLAGS.load(std::sync::atomic::Ordering::Relaxed) & flag != 0
}

pub fn xbps_dbg_printf(args: std::fmt::Arguments) -> c_int {
    if !xbps_log_flag(0x00000020 /* XBPS_FLAG_DEBUG */) { return 0; }
    use std::io::Write;
    let s = format!("[DEBUG] {}", args);
    let _ = std::io::stderr().write_all(s.as_bytes());
    s.len() as c_int
}

pub fn xbps_dbg_printf_append(args: std::fmt::Arguments) -> c_int {
    if !xbps_log_flag(0x00000020 /* XBPS_FLAG_DEBUG */) { return 0; }
    use std::io::Write;
    let s = format!("{}", args);
    let _ = std::io::stderr().write_all(s.as_bytes());
    s.len() as c_int
}

pub fn xbps_verbose_printf(args: std::fmt::Arguments) -> c_int {
    if !xbps_log_flag(0x00000001 /* XBPS_FLAG_VERBOSE */) { return 0; }
    use std::io::Write;
    let s = format!("{}", args);
    let _ = std::io::stdout().write_all(s.as_bytes());
    s.len() as c_int
}

pub fn xbps_error_printf(args: std::fmt::Arguments) -> c_int {
    use std::io::Write;
    let _ = std::io::stdout().flush();
    let s = format!("ERROR: {}", args);
    let _ = std::io::stderr().write_all(s.as_bytes());
    s.len() as c_int
}

pub fn xbps_warn_printf(args: std::fmt::Arguments) -> c_int {
    use std::io::Write;
    let _ = std::io::stdout().flush();
    let s = format!("WARNING: {}", args);
    let _ = std::io::stderr().write_all(s.as_bytes());
    s.len() as c_int
}

/// Like xbps_error_printf() but returns `-r` so callers can `return xbps_error_errno(..)`.
pub fn xbps_error_errno(r: c_int, args: std::fmt::Arguments) -> c_int {
    xbps_error_printf(args);
    -r.abs()
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
     .replace('<', "&lt;")
     .replace('>', "&gt;")
     .replace('"', "&quot;")
     .replace('\'', "&apos;")
}