// Pure Rust implementations of the libxbps C API used by xbps-uhelper.
//
// This file is `include!`d into `xbps.rs`, so it shares that module's
// imports (CStr, CString, c_char, c_int, c_uint, c_void, ptr) and the
// `xbps_handle` / object type definitions that live there.
//
// The goal is to reproduce the *semantics* of the C functions that the
// uhelper subcommands rely on, without linking against a real libxbps.
// Object storage (dictionaries/arrays/strings) uses simple global maps,
// mirroring the approach used by the sibling xbps-rindex reconstruction.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicUsize, Ordering};

// ============================================================================
// Object storage
// ============================================================================

static DICT_STORE: OnceLock<Mutex<HashMap<usize, DictionaryData>>> = OnceLock::new();
static ARRAY_STORE: OnceLock<Mutex<HashMap<usize, ArrayData>>> = OnceLock::new();
static STRING_STORE: OnceLock<Mutex<HashMap<usize, String>>> = OnceLock::new();
static DATA_STORE: OnceLock<Mutex<HashMap<usize, Vec<u8>>>> = OnceLock::new();
static NEXT_ID: OnceLock<AtomicUsize> = OnceLock::new();

fn get_next_id() -> usize {
    NEXT_ID
        .get_or_init(|| AtomicUsize::new(1))
        .fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone, PartialEq)]
struct DictionaryData {
    entries: HashMap<String, ObjectValue>,
}

#[derive(Clone, PartialEq)]
struct ArrayData {
    entries: Vec<ObjectValue>,
}

#[derive(Clone, PartialEq)]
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

// Simple tagged-pointer encoding: high nibble = type, low 32 bits = id.
const TYPE_DICT: usize = 0x1_0000_0000;
const TYPE_ARRAY: usize = 0x2_0000_0000;
const TYPE_STRING: usize = 0x3_0000_0000;
const TYPE_DATA: usize = 0x4_0000_0000;

fn make_dict_ptr(id: usize) -> *mut c_void {
    (TYPE_DICT | id) as *mut c_void
}
fn make_array_ptr(id: usize) -> *mut c_void {
    (TYPE_ARRAY | id) as *mut c_void
}
fn make_string_ptr(id: usize) -> *mut c_void {
    (TYPE_STRING | id) as *mut c_void
}
fn make_data_ptr(id: usize) -> *mut c_void {
    (TYPE_DATA | id) as *mut c_void
}

fn get_type(ptr: *mut c_void) -> usize {
    (ptr as usize) & 0xF_0000_0000
}
fn get_id(ptr: *mut c_void) -> usize {
    (ptr as usize) & 0x0_FFFF_FFFF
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

pub unsafe extern "C" fn xbps_init(xhp: *mut xbps_handle) -> c_int {
    if xhp.is_null() {
        return -1;
    }

    let native_arch = std::env::consts::ARCH;
    let arch_cstr =
        CString::new(native_arch).unwrap_or_else(|_| CString::new("x86_64").unwrap());
    let alen = arch_cstr.as_bytes().len().min(63);
    ptr::copy_nonoverlapping(arch_cstr.as_ptr(), (*xhp).native_arch.as_mut_ptr(), alen);
    (*xhp).native_arch[alen] = 0;

    let home = std::env::var("HOME").unwrap_or_else(|_| "/".to_string());
    let dirs = [
        (&mut (*xhp).confdir as *mut [c_char; 512], format!("{}/.xbps", home)),
        (&mut (*xhp).sysconfdir, "/etc/xbps.d".to_string()),
        (&mut (*xhp).rootdir, "/".to_string()),
        (&mut (*xhp).cachedir, "/var/cache/xbps".to_string()),
        (&mut (*xhp).metadir, "/var/db/xbps".to_string()),
    ];
    for (dst, path) in dirs {
        let cstr = CString::new(path).unwrap_or_else(|_| CString::new("").unwrap());
        let len = cstr.as_bytes().len().min(511);
        ptr::copy_nonoverlapping(cstr.as_ptr(), (*dst).as_mut_ptr(), len);
        (*dst)[len] = 0;
    }

    (*xhp).lock_fd = -1;
    (*xhp).target_arch = ptr::null();
    0
}

pub unsafe extern "C" fn xbps_end(_xhp: *mut xbps_handle) {}

// ============================================================================
// Package name / version helpers
// ============================================================================

fn c_to_str<'a>(p: *const c_char) -> Option<&'a str> {
    if p.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(p) }.to_str().ok()
}

fn is_ascii_digit_byte(b: u8) -> bool {
    b.is_ascii_digit()
}

/// Extract pkgname from a pkgver (`<name>-<version>_<revision>`).
pub unsafe extern "C" fn xbps_pkg_name(
    buf: *mut c_char,
    bufsize: usize,
    pkgver: *const c_char,
) -> bool {
    if buf.is_null() || bufsize == 0 {
        return false;
    }
    let s = match c_to_str(pkgver) {
        Some(s) => s,
        None => return false,
    };
    let bytes = s.as_bytes();
    let dash = match s.rfind('-') {
        Some(d) => d,
        None => return false,
    };
    // The char right after the dash must begin a version (a digit).
    if dash + 1 >= bytes.len() || !is_ascii_digit_byte(bytes[dash + 1]) {
        return false;
    }
    let name = &bytes[..dash];
    if name.len() + 1 > bufsize {
        return false;
    }
    ptr::copy_nonoverlapping(name.as_ptr() as *const c_char, buf, name.len());
    *buf.add(name.len()) = 0;
    true
}

/// Return the version+revision part of a pkgver, or NULL.
pub unsafe extern "C" fn xbps_pkg_version(pkgver: *const c_char) -> *mut c_char {
    let s = match c_to_str(pkgver) {
        Some(s) => s,
        None => return ptr::null_mut(),
    };
    let bytes = s.as_bytes();
    let dash = match s.rfind('-') {
        Some(d) => d,
        None => return ptr::null_mut(),
    };
    let ver = &s[dash + 1..];
    // Must contain a revision separator and start with a digit.
    if !ver.contains('_') {
        return ptr::null_mut();
    }
    if dash + 1 >= bytes.len() || !is_ascii_digit_byte(bytes[dash + 1]) {
        return ptr::null_mut();
    }
    CString::new(ver).unwrap().into_raw()
}

/// Return the revision part (after the last `_`) of a pkgver, or NULL.
pub unsafe extern "C" fn xbps_pkg_revision(pkgver: *const c_char) -> *mut c_char {
    let s = match c_to_str(pkgver) {
        Some(s) => s,
        None => return ptr::null_mut(),
    };
    let bytes = s.as_bytes();
    let us = match s.rfind('_') {
        Some(u) => u,
        None => return ptr::null_mut(),
    };
    if us + 1 >= bytes.len() || !is_ascii_digit_byte(bytes[us + 1]) {
        return ptr::null_mut();
    }
    CString::new(&s[us + 1..]).unwrap().into_raw()
}

/// Extract pkgname from a dependency pattern (`<name><op><version>`).
pub unsafe extern "C" fn xbps_pkgpattern_name(
    buf: *mut c_char,
    bufsize: usize,
    pattern: *const c_char,
) -> bool {
    if buf.is_null() || bufsize == 0 {
        return false;
    }
    let s = match c_to_str(pattern) {
        Some(s) => s,
        None => return false,
    };
    let bytes = s.as_bytes();
    // First of the pattern operator characters.
    let op = match bytes.iter().position(|&b| b == b'>' || b == b'<' || b == b'*') {
        Some(i) => i,
        None => return false,
    };
    let mut end = op;
    // Strip a trailing dash, e.g. "foo-1.*" / "foo->=1".
    if end > 0 && bytes[end - 1] == b'-' {
        end -= 1;
    }
    let name = &bytes[..end];
    if name.len() + 1 > bufsize {
        return false;
    }
    ptr::copy_nonoverlapping(name.as_ptr() as *const c_char, buf, name.len());
    *buf.add(name.len()) = 0;
    true
}

/// Return the version-constraint part of a dependency pattern, or NULL.
pub unsafe extern "C" fn xbps_pkgpattern_version(pattern: *const c_char) -> *mut c_char {
    let s = match c_to_str(pattern) {
        Some(s) => s,
        None => return ptr::null_mut(),
    };
    let bytes = s.as_bytes();
    match bytes.iter().position(|&b| b == b'>' || b == b'<' || b == b'*') {
        Some(i) => CString::new(&s[i..]).unwrap().into_raw(),
        None => ptr::null_mut(),
    }
}

// ---- version comparison (dewey-style) --------------------------------------

const MODIFIERS: &[(&str, i64)] = &[
    ("alpha", -3),
    ("beta", -2),
    ("pre", -1),
    ("rc", -1),
    ("pl", 0),
];

fn next_component(s: &[u8], idx: &mut usize) -> Option<i64> {
    if *idx >= s.len() {
        return None;
    }
    let c = s[*idx];
    if c.is_ascii_digit() {
        let mut n: i64 = 0;
        while *idx < s.len() && s[*idx].is_ascii_digit() {
            n = n.saturating_mul(10).saturating_add((s[*idx] - b'0') as i64);
            *idx += 1;
        }
        return Some(n);
    }
    let rest = &s[*idx..];
    for (word, val) in MODIFIERS {
        let wb = word.as_bytes();
        if rest.len() >= wb.len() && rest[..wb.len()].eq_ignore_ascii_case(wb) {
            *idx += wb.len();
            return Some(*val);
        }
    }
    if c.is_ascii_alphabetic() {
        *idx += 1;
        return Some((c.to_ascii_lowercase() - b'a') as i64 + 1);
    }
    // Separator ('.', '_', '-', ...): counts as a zero component.
    *idx += 1;
    Some(0)
}

fn version_compare(a: &str, b: &str) -> c_int {
    let (ab, bb) = (a.as_bytes(), b.as_bytes());
    let (mut ia, mut ib) = (0usize, 0usize);
    loop {
        let ca = next_component(ab, &mut ia);
        let cb = next_component(bb, &mut ib);
        match (ca, cb) {
            (None, None) => return 0,
            (Some(x), None) => {
                if x != 0 {
                    return if x > 0 { 1 } else { -1 };
                }
            }
            (None, Some(y)) => {
                if y != 0 {
                    return if y > 0 { -1 } else { 1 };
                }
            }
            (Some(x), Some(y)) => {
                if x != y {
                    return if x > y { 1 } else { -1 };
                }
            }
        }
    }
}

pub unsafe extern "C" fn xbps_cmpver(a: *const c_char, b: *const c_char) -> c_int {
    let a = match c_to_str(a) {
        Some(s) => s,
        None => return 0,
    };
    let b = match c_to_str(b) {
        Some(s) => s,
        None => return 0,
    };
    version_compare(a, b)
}

fn glob_match(pattern: &str, text: &str) -> bool {
    // Minimal glob supporting '*' and '?'.
    fn rec(p: &[u8], t: &[u8]) -> bool {
        if p.is_empty() {
            return t.is_empty();
        }
        match p[0] {
            b'*' => rec(&p[1..], t) || (!t.is_empty() && rec(p, &t[1..])),
            b'?' => !t.is_empty() && rec(&p[1..], &t[1..]),
            c => !t.is_empty() && t[0] == c && rec(&p[1..], &t[1..]),
        }
    }
    rec(pattern.as_bytes(), text.as_bytes())
}

/// Match a pkgver against a dependency pattern.
/// Returns 1 on match, 0 on no match, -1 on error.
pub unsafe extern "C" fn xbps_pkgpattern_match(
    pkgver: *const c_char,
    pattern: *const c_char,
) -> c_int {
    let pkg = match c_to_str(pkgver) {
        Some(s) => s,
        None => return -1,
    };
    let pat = match c_to_str(pattern) {
        Some(s) => s,
        None => return -1,
    };

    if pkg == pat {
        return 1;
    }

    // Glob pattern.
    if pat.contains('*') || pat.contains('?') {
        return if glob_match(pat, pkg) { 1 } else { 0 };
    }

    // Dewey pattern: <name><op><version>.
    let op_idx = match pat.find(|c| c == '>' || c == '<' || c == '=') {
        Some(i) => i,
        None => return 0,
    };
    let pat_name = pat[..op_idx].trim_end_matches('-');
    let rest = &pat[op_idx..];
    let (op, pat_ver): (&str, &str) = if let Some(r) = rest.strip_prefix(">=") {
        (">=", r)
    } else if let Some(r) = rest.strip_prefix("<=") {
        ("<=", r)
    } else if let Some(r) = rest.strip_prefix('>') {
        (">", r)
    } else if let Some(r) = rest.strip_prefix('<') {
        ("<", r)
    } else if let Some(r) = rest.strip_prefix('=') {
        ("=", r)
    } else {
        return 0;
    };

    // Extract the pkg's name and version.
    let mut namebuf = [0i8 as c_char; 256];
    if !xbps_pkg_name(namebuf.as_mut_ptr(), namebuf.len(), pkgver) {
        return 0;
    }
    let pkg_name = match CStr::from_ptr(namebuf.as_ptr()).to_str() {
        Ok(s) => s,
        Err(_) => return 0,
    };
    if !pat_name.is_empty() && pkg_name != pat_name {
        return 0;
    }
    let verp = xbps_pkg_version(pkgver);
    if verp.is_null() {
        return 0;
    }
    let pkg_ver = CStr::from_ptr(verp).to_string_lossy().into_owned();

    let cmp = version_compare(&pkg_ver, pat_ver);
    let matched = match op {
        ">=" => cmp >= 0,
        "<=" => cmp <= 0,
        ">" => cmp > 0,
        "<" => cmp < 0,
        "=" => cmp == 0,
        _ => false,
    };
    if matched {
        1
    } else {
        0
    }
}

pub unsafe extern "C" fn xbps_pkg_arch_match(
    _xhp: *mut xbps_handle,
    arch: *const c_char,
    _unused: *const c_char,
) -> bool {
    let a = match c_to_str(arch) {
        Some(s) => s,
        None => return false,
    };
    a == std::env::consts::ARCH || a == "noarch"
}

// ============================================================================
// Binary package name/arch parsing
// ============================================================================

fn binpkg_basename(path: &str) -> Option<&str> {
    let name = std::path::Path::new(path)
        .file_name()
        .and_then(|s| s.to_str())?;
    name.strip_suffix(".xbps").or(Some(name))
}

/// `<name>-<ver>_<rev>.<arch>.xbps` -> `<name>-<ver>_<rev>`.
pub unsafe extern "C" fn xbps_binpkg_pkgver(binpkg: *const c_char) -> *mut c_char {
    let s = match c_to_str(binpkg) {
        Some(s) => s,
        None => return ptr::null_mut(),
    };
    let base = match binpkg_basename(s) {
        Some(b) => b,
        None => return ptr::null_mut(),
    };
    match base.rfind('.') {
        Some(dot) if dot > 0 => CString::new(&base[..dot]).unwrap().into_raw(),
        _ => ptr::null_mut(),
    }
}

/// `<name>-<ver>_<rev>.<arch>.xbps` -> `<arch>`.
pub unsafe extern "C" fn xbps_binpkg_arch(binpkg: *const c_char) -> *mut c_char {
    let s = match c_to_str(binpkg) {
        Some(s) => s,
        None => return ptr::null_mut(),
    };
    let base = match binpkg_basename(s) {
        Some(b) => b,
        None => return ptr::null_mut(),
    };
    match base.rfind('.') {
        Some(dot) if dot + 1 < base.len() => {
            CString::new(&base[dot + 1..]).unwrap().into_raw()
        }
        _ => ptr::null_mut(),
    }
}

// ============================================================================
// SHA256 file hashing
// ============================================================================

pub unsafe extern "C" fn xbps_file_sha256(
    buf: *mut c_char,
    bufsize: usize,
    file: *const c_char,
) -> bool {
    use sha2::{Digest, Sha256};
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
    use sha2::{Digest, Sha256};
    if digest.is_null() || file.is_null() || digestlen < 32 {
        return false;
    }
    let file_str = match c_to_str(file) {
        Some(s) => s,
        None => return false,
    };
    let path = std::path::Path::new(file_str);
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

pub unsafe extern "C" fn xbps_file_sha256_check(file: *const c_char, sha256: *const c_char) -> c_int {
    if file.is_null() || sha256.is_null() { return -1; }
    let expected = match c_to_str(sha256) { Some(s) => s, None => return -1 };
    let mut digest = [0u8; 32];
    if !xbps_file_sha256_raw(digest.as_mut_ptr(), 32, file) { return -1; }
    let actual = hex::encode(digest);
    if actual == expected { 0 } else { 1 }
}

// ============================================================================
// Dictionary operations
// ============================================================================

pub unsafe extern "C" fn xbps_dictionary_create() -> xbps_dictionary_t {
    let id = get_next_id();
    dict_store().lock().unwrap().insert(id, DictionaryData::new());
    make_dict_ptr(id) as xbps_dictionary_t
}

pub unsafe extern "C" fn xbps_dictionary_count(dict: xbps_dictionary_t) -> c_uint {
    let id = match dict_get(dict as *mut c_void) { Some(id) => id, None => return 0 };
    dict_store().lock().unwrap().get(&id).map(|d| d.entries.len() as c_uint).unwrap_or(0)
}

pub unsafe extern "C" fn xbps_dictionary_get(dict: xbps_dictionary_t, key: *const c_char) -> xbps_object_t {
    let id = match dict_get(dict as *mut c_void) { Some(id) => id, None => return ptr::null_mut() };
    let key_str = match c_to_str(key) { Some(s) => s.to_string(), None => return ptr::null_mut() };
    let dicts = dict_store();
    let binding = dicts.lock().unwrap();
    let dict = match binding.get(&id) { Some(d) => d, None => return ptr::null_mut() };
    match dict.entries.get(&key_str) {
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
        _ => ptr::null_mut(),
    }
}

pub unsafe extern "C" fn xbps_dictionary_set(dict: xbps_dictionary_t, key: *const c_char, obj: xbps_object_t) -> bool {
    let id = match dict_get(dict as *mut c_void) { Some(id) => id, None => return false };
    let key_str = match c_to_str(key) { Some(s) => s.to_string(), None => return false };
    let obj_id = match string_get(obj as *mut c_void) {
        Some(sid) => {
            let s = string_store().lock().unwrap().get(&sid).cloned().unwrap_or_default();
            dict_store().lock().unwrap().entry(id).or_insert_with(DictionaryData::new)
                .entries.insert(key_str, ObjectValue::String(s));
            return true;
        }
        None => { let _ = data_get(obj as *mut c_void); }
        _ => return false,
    };
    false
}

pub unsafe extern "C" fn xbps_dictionary_set_cstring(dict: xbps_dictionary_t, key: *const c_char, val: *const c_char) -> bool {
    if dict.is_null() || key.is_null() || val.is_null() { return false; }
    let id = match dict_get(dict as *mut c_void) { Some(id) => id, None => return false };
    let key_str = match c_to_str(key) { Some(s) => s.to_string(), None => return false };
    let val_str = match c_to_str(val) { Some(s) => s.to_string(), None => return false };
    dict_store().lock().unwrap().entry(id).or_insert_with(DictionaryData::new)
        .entries.insert(key_str, ObjectValue::String(val_str));
    true
}

pub unsafe extern "C" fn xbps_dictionary_set_cstring_nocopy(dict: xbps_dictionary_t, key: *const c_char, val: *const c_char) -> bool {
    xbps_dictionary_set_cstring(dict, key, val)
}

pub unsafe extern "C" fn xbps_dictionary_set_uint64(dict: xbps_dictionary_t, key: *const c_char, val: u64) -> bool {
    if dict.is_null() || key.is_null() { return false; }
    let id = match dict_get(dict as *mut c_void) { Some(id) => id, None => return false };
    let key_str = match c_to_str(key) { Some(s) => s.to_string(), None => return false };
    dict_store().lock().unwrap().entry(id).or_insert_with(DictionaryData::new)
        .entries.insert(key_str, ObjectValue::Number(val));
    true
}

pub unsafe extern "C" fn xbps_dictionary_set_uint16(dict: xbps_dictionary_t, key: *const c_char, val: u16) -> bool {
    xbps_dictionary_set_uint64(dict, key, val as u64)
}

pub unsafe extern "C" fn xbps_dictionary_remove(dict: xbps_dictionary_t, key: *const c_char) {
    if dict.is_null() || key.is_null() { return; }
    let id = match dict_get(dict as *mut c_void) { Some(id) => id, None => return };
    let key_str = match c_to_str(key) { Some(s) => s.to_string(), None => return };
    dict_store().lock().unwrap().entry(id).or_insert_with(DictionaryData::new).entries.remove(&key_str);
}

pub unsafe extern "C" fn xbps_dictionary_get_cstring_nocopy(dict: xbps_dictionary_t, key: *const c_char, val: *mut *const c_char) {
    if val.is_null() { return; }
    *val = ptr::null();
    let id = match dict_get(dict as *mut c_void) { Some(id) => id, None => return };
    let key_str = match c_to_str(key) { Some(s) => s.to_string(), None => return };
    let dicts = dict_store();
    let binding = dicts.lock().unwrap();
    let dict = match binding.get(&id) { Some(d) => d, None => return };
    match dict.entries.get(&key_str) {
        Some(ObjectValue::String(s)) => {
            *val = CString::new(s.clone()).unwrap().into_raw();
        }
        _ => *val = ptr::null(),
    }
}

pub unsafe extern "C" fn xbps_dictionary_externalize(dict: xbps_dictionary_t) -> *mut c_char {
    if dict.is_null() { return ptr::null_mut(); }
    let id = match dict_get(dict as *mut c_void) { Some(id) => id, None => return ptr::null_mut() };
    let dicts = dict_store();
    let binding = dicts.lock().unwrap();
    let dict = match binding.get(&id) { Some(d) => d, None => return ptr::null_mut() };
    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n");
    for (key, val) in &dict.entries {
        xml.push_str(&format!("  <key>{}</key>\n", escape_xml(key)));
        match val {
            ObjectValue::String(s) => xml.push_str(&format!("  <string>{}</string>\n", escape_xml(s))),
            ObjectValue::Number(n) => xml.push_str(&format!("  <integer>{}</integer>\n", n)),
            ObjectValue::Bool(b) => xml.push_str(&format!("  <{} />\n", if *b { "true" } else { "false" })),
            _ => {}
        }
    }
    xml.push_str("</dict>\n</plist>\n");
    CString::new(xml).unwrap().into_raw()
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
     .replace('<', "&lt;")
     .replace('>', "&gt;")
     .replace('"', "&quot;")
     .replace('\'', "&apos;")
}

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

pub unsafe extern "C" fn xbps_dictionary_all_keys(dict: xbps_dictionary_t) -> xbps_array_t {
    if dict.is_null() { return ptr::null_mut(); }
    let id = match dict_get(dict as *mut c_void) { Some(id) => id, None => return ptr::null_mut() };
    let dicts = dict_store();
    let binding = dicts.lock().unwrap();
    let dict = match binding.get(&id) { Some(d) => d, None => return ptr::null_mut() };
    let array_id = get_next_id();
    let array = ArrayData { entries: dict.entries.keys().map(|k| ObjectValue::String(k.clone())).collect() };
    array_store().lock().unwrap().insert(array_id, array);
    make_array_ptr(array_id) as xbps_array_t
}

pub unsafe extern "C" fn xbps_dictionary_iterator(_dict: xbps_dictionary_t) -> xbps_object_iterator_t { ptr::null_mut() }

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

pub unsafe extern "C" fn xbps_dictionary_get_keysym(_dict: xbps_dictionary_t, _keysym: xbps_object_t) -> xbps_dictionary_t { ptr::null_mut() }

pub unsafe extern "C" fn xbps_dictionary_get_uint16(dict: xbps_dictionary_t, key: *const c_char, val: *mut u16) -> bool {
    if dict.is_null() || key.is_null() || val.is_null() { return false; }
    let id = match dict_get(dict as *mut c_void) { Some(id) => id, None => return false };
    let key_str = match c_to_str(key) { Some(s) => s, None => return false };
    let dicts = dict_store();
    let binding = dicts.lock().unwrap();
    let dict = match binding.get(&id) { Some(d) => d, None => return false };
    match dict.entries.get(key_str) {
        Some(ObjectValue::Number(n)) => { *val = *n as u16; true }
        Some(ObjectValue::String(s)) => { if let Ok(v) = s.parse::<u16>() { *val = v; true } else { false } }
        _ => false
    }
}

// ============================================================================
// Array operations
// ============================================================================

pub unsafe extern "C" fn xbps_array_create() -> xbps_array_t {
    let id = get_next_id();
    array_store().lock().unwrap().insert(id, ArrayData::new());
    make_array_ptr(id) as xbps_array_t
}

pub unsafe extern "C" fn xbps_array_count(array: xbps_array_t) -> c_uint {
    let id = match array_get(array as *mut c_void) { Some(id) => id, None => return 0 };
    array_store().lock().unwrap().get(&id).map(|a| a.entries.len() as c_uint).unwrap_or(0)
}

pub unsafe extern "C" fn xbps_array_add_cstring(array: xbps_array_t, val: *const c_char) -> bool {
    if array.is_null() || val.is_null() { return false; }
    let id = match array_get(array as *mut c_void) { Some(id) => id, None => return false };
    let val_str = match c_to_str(val) { Some(s) => s.to_string(), None => return false };
    array_store().lock().unwrap().entry(id).or_insert_with(ArrayData::new)
        .entries.push(ObjectValue::String(val_str));
    true
}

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

pub unsafe extern "C" fn xbps_array_foreach_cb(
    _xhp: *mut xbps_handle,
    _array: xbps_array_t,
    _dict: xbps_dictionary_t,
    _fn_cb: extern "C" fn(...) -> c_int,
    _arg: *mut c_void,
) -> c_int { 0 }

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

pub unsafe extern "C" fn xbps_array_all_keys(dict: xbps_dictionary_t) -> xbps_array_t {
    xbps_dictionary_all_keys(dict)
}

// ============================================================================
// Object operations
// ============================================================================

pub unsafe extern "C" fn xbps_object_release(_obj: xbps_object_t) {}

pub unsafe extern "C" fn xbps_object_iterator(_obj: xbps_object_t) -> xbps_object_iterator_t { ptr::null_mut() }
pub unsafe extern "C" fn xbps_object_iterator_next(_iter: xbps_object_iterator_t) -> xbps_object_t { ptr::null_mut() }
pub unsafe extern "C" fn xbps_object_iterator_release(_iter: xbps_object_iterator_t) {}
pub unsafe extern "C" fn xbps_dictionary_keysym_cstring_nocopy(_keysym: xbps_object_t) -> *const c_char { ptr::null() }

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

pub unsafe extern "C" fn xbps_data_create_data(buf: *const c_char, len: usize) -> xbps_data_t {
    if buf.is_null() || len == 0 { return ptr::null_mut(); }
    let slice = std::slice::from_raw_parts(buf as *const u8, len);
    let id = get_next_id();
    data_store().lock().unwrap().insert(id, slice.to_vec());
    make_data_ptr(id) as xbps_data_t
}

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
// Package database (no on-disk pkgdb in this reconstruction)
// ============================================================================

pub unsafe extern "C" fn xbps_pkgdb_get_pkg(
    _xhp: *mut xbps_handle,
    _pkg: *const c_char,
) -> xbps_dictionary_t {
    ptr::null_mut()
}

pub unsafe extern "C" fn xbps_pkgdb_get_virtualpkg(
    _xhp: *mut xbps_handle,
    _pkg: *const c_char,
) -> xbps_dictionary_t {
    ptr::null_mut()
}

pub unsafe extern "C" fn xbps_pkgdb_get_pkg_files(
    _xhp: *mut xbps_handle,
    _pkg: *const c_char,
) -> xbps_dictionary_t {
    ptr::null_mut()
}

pub unsafe extern "C" fn xbps_pkgdb_get_pkg_revdeps(
    _xhp: *mut xbps_handle,
    _pkg: *const c_char,
) -> xbps_array_t {
    ptr::null_mut()
}

pub unsafe extern "C" fn xbps_pkgdb_get_pkg_fulldeptree(
    _xhp: *mut xbps_handle,
    _pkg: *const c_char,
) -> xbps_array_t {
    ptr::null_mut()
}

pub unsafe extern "C" fn xbps_pkgdb_update(_xhp: *mut xbps_handle, _flush: bool, _update: bool) -> c_int { 0 }

// ============================================================================
// File fetching
// ============================================================================

static FETCH_ERR: OnceLock<Mutex<String>> = OnceLock::new();

fn set_fetch_err(msg: &str) {
    *FETCH_ERR
        .get_or_init(|| Mutex::new(String::new()))
        .lock()
        .unwrap() = msg.to_string();
}

pub unsafe extern "C" fn xbps_fetch_error_string() -> *const c_char {
    let msg = FETCH_ERR
        .get_or_init(|| Mutex::new(String::new()))
        .lock()
        .unwrap()
        .clone();
    CString::new(msg)
        .unwrap_or_else(|_| CString::new("fetch error").unwrap())
        .into_raw() as *const c_char
}

/// Fetch `uri` into `filename`.
/// Returns 1 if downloaded, 0 if the local file is identical, -1 on error.
pub unsafe extern "C" fn xbps_fetch_file_dest(
    _xhp: *mut xbps_handle,
    uri: *const c_char,
    filename: *const c_char,
    _flags: *const c_char,
) -> c_int {
    let uri = match c_to_str(uri) {
        Some(s) => s,
        None => {
            set_fetch_err("invalid URI");
            return -1;
        }
    };
    let dest = match c_to_str(filename) {
        Some(s) => s,
        None => {
            set_fetch_err("invalid destination");
            return -1;
        }
    };

    // Only local sources are supported in this reconstruction; network
    // transports (http/https/ftp) require libfetch, which is not linked.
    let src = if let Some(p) = uri.strip_prefix("file://") {
        p.to_string()
    } else if uri.contains("://") {
        set_fetch_err("unsupported URL scheme (no network transport available)");
        return -1;
    } else {
        uri.to_string()
    };

    let data = match std::fs::read(&src) {
        Ok(d) => d,
        Err(e) => {
            set_fetch_err(&format!("{}", e));
            return -1;
        }
    };

    if let Ok(existing) = std::fs::read(dest) {
        if existing == data {
            return 0;
        }
    }

    match std::fs::write(dest, &data) {
        Ok(_) => 1,
        Err(e) => {
            set_fetch_err(&format!("{}", e));
            -1
        }
    }
}

