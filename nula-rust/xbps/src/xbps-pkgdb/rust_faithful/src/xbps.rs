//! Pure-Rust subset of libxbps (void-linux/xbps b834536) needed by xbps-pkgdb.
//!
//! Every function here mirrors a libxbps routine (named in the doc comment),
//! keeping its return conventions (errno-style ints, NULL -> None).

use plist::{Dictionary, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

pub const XBPS_PKGDB: &str = "pkgdb-0.38.plist";
pub const XBPS_META_PATH: &str = "var/db/xbps";
pub const XBPS_SYSCONF_PATH: &str = "etc/xbps.d";
pub const XBPS_SYSDEFCONF_PATH: &str = "usr/share/xbps.d";
pub const XBPS_RELVER: &str = "XBPS: 0.60.5 API: 20250629 GIT: b834536";

pub const XBPS_FLAG_VERBOSE: u32 = 1 << 0;
pub const XBPS_FLAG_DEBUG: u32 = 1 << 1;

// errno values (Linux numbering, as the C code compares against them)
pub const ENOENT: i32 = 2;
pub const EIO: i32 = 5;
pub const ENOMEM: i32 = 12;
pub const EACCES: i32 = 13;
pub const EEXIST: i32 = 17;
pub const ENOTDIR: i32 = 20;
pub const EISDIR: i32 = 21;
pub const EINVAL: i32 = 22;
pub const ERANGE: i32 = 34;
pub const EWOULDBLOCK: i32 = 11;
pub const ELOOP: i32 = 40;

pub static DEBUG_LEVEL: AtomicU32 = AtomicU32::new(0);
pub static VERBOSE_LEVEL: AtomicU32 = AtomicU32::new(0);

/// strerror(3) with glibc/musl wording.
pub fn strerror(e: i32) -> &'static str {
    match e {
        0 => "Success",
        ENOENT => "No such file or directory",
        EIO => "Input/output error",
        ENOMEM => "Out of memory",
        EACCES => "Permission denied",
        EEXIST => "File exists",
        ENOTDIR => "Not a directory",
        EISDIR => "Is a directory",
        EINVAL => "Invalid argument",
        ERANGE => "Result not representable",
        EWOULDBLOCK => "Resource temporarily unavailable",
        ELOOP => "Symbolic link loop",
        _ => "Unknown error",
    }
}

/// Map a Rust io::Error onto the errno the C code would have seen.
pub fn errno_of(e: &io::Error) -> i32 {
    #[cfg(unix)]
    if let Some(r) = e.raw_os_error() {
        return r;
    }
    match e.kind() {
        io::ErrorKind::NotFound => ENOENT,
        io::ErrorKind::PermissionDenied => EACCES,
        io::ErrorKind::AlreadyExists => EEXIST,
        io::ErrorKind::InvalidInput | io::ErrorKind::InvalidData => EINVAL,
        io::ErrorKind::NotADirectory => ENOTDIR,
        io::ErrorKind::IsADirectory => EISDIR,
        io::ErrorKind::WouldBlock => EWOULDBLOCK,
        io::ErrorKind::OutOfMemory => ENOMEM,
        _ => {
            // Windows: ERROR_PATH_NOT_FOUND (3) behaves like ENOENT.
            #[cfg(windows)]
            if e.raw_os_error() == Some(3) {
                return ENOENT;
            }
            EIO
        }
    }
}

// ---------------------------------------------------------------------------
// log.c
// ---------------------------------------------------------------------------

#[macro_export]
macro_rules! xbps_error_printf {
    ($($a:tt)*) => {{ eprint!("ERROR: "); eprint!($($a)*); }};
}
#[macro_export]
macro_rules! xbps_warn_printf {
    ($($a:tt)*) => {{ eprint!("WARNING: "); eprint!($($a)*); }};
}
#[macro_export]
macro_rules! xbps_dbg_printf {
    ($($a:tt)*) => {{
        if $crate::xbps::DEBUG_LEVEL.load(std::sync::atomic::Ordering::Relaxed) != 0 {
            eprint!("[DEBUG] "); eprint!($($a)*);
        }
    }};
}
#[macro_export]
macro_rules! xbps_verbose_printf {
    ($($a:tt)*) => {{
        if $crate::xbps::VERBOSE_LEVEL.load(std::sync::atomic::Ordering::Relaxed) != 0 {
            eprint!($($a)*);
        }
    }};
}

/// xbps_error_errno(): prints "ERROR: ..." and returns -|r|.
pub fn xbps_error_errno(r: i32, msg: String) -> i32 {
    eprint!("ERROR: {}", msg);
    -r.abs()
}

// ---------------------------------------------------------------------------
// Host path helpers (Windows host adaptation; never alters printed strings)
// ---------------------------------------------------------------------------

/// Turn an xbps-style '/'-joined path into an OS path. Duplicate slashes are
/// collapsed (POSIX treats "a//b" as "a/b"; Win32 is less forgiving).
pub fn hp(s: &str) -> PathBuf {
    let mut out = String::with_capacity(s.len());
    let mut prev_slash = false;
    for (i, c) in s.chars().enumerate() {
        if c == '/' {
            if prev_slash && i > 1 {
                continue;
            }
            prev_slash = true;
        } else {
            prev_slash = false;
        }
        out.push(c);
    }
    PathBuf::from(out)
}

fn to_slash(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    if let Some(r) = s.strip_prefix("//?/UNC/") {
        return format!("//{}", r);
    }
    s.strip_prefix("//?/").map(|r| r.to_string()).unwrap_or(s)
}

/// realpath(3)
pub fn realpath(p: &str) -> Option<String> {
    fs::canonicalize(hp(p)).ok().map(|c| to_slash(&c))
}

/// readlink(2), normalised to '/' separators.
pub fn readlink(p: &str) -> Result<String, i32> {
    match fs::read_link(hp(p)) {
        Ok(t) => Ok(t.to_string_lossy().replace('\\', "/")),
        Err(e) => {
            // readlink on a non-symlink is EINVAL on Linux.
            if fs::symlink_metadata(hp(p)).is_ok() {
                Err(EINVAL)
            } else {
                Err(errno_of(&e))
            }
        }
    }
}

/// xbps_path_clean(): remove "//", "/./" and resolve "/../" lexically.
pub fn path_clean(s: &str) -> String {
    let (prefix, rest) = split_root(s);
    let mut parts: Vec<&str> = Vec::new();
    for seg in rest.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            x => parts.push(x),
        }
    }
    let joined = parts.join("/");
    if prefix.is_empty() {
        if joined.is_empty() { ".".into() } else { joined }
    } else if joined.is_empty() {
        prefix
    } else if prefix.ends_with('/') {
        format!("{}{}", prefix, joined)
    } else {
        format!("{}/{}", prefix, joined)
    }
}

fn split_root(s: &str) -> (String, &str) {
    let b = s.as_bytes();
    if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
        // "H:/foo"
        let r = &s[2..];
        return (format!("{}/", &s[..2]), r.trim_start_matches('/'));
    }
    if s.starts_with('/') {
        return ("/".into(), &s[1..]);
    }
    (String::new(), s)
}

pub fn is_abs(s: &str) -> bool {
    s.starts_with('/') || Path::new(s).is_absolute()
}

/// POSIX dirname(3)
pub fn dirname(s: &str) -> String {
    if s.is_empty() {
        return ".".into();
    }
    let t = s.trim_end_matches('/');
    if t.is_empty() {
        return "/".into();
    }
    match t.rfind('/') {
        None => ".".into(),
        Some(i) => {
            let d = t[..i].trim_end_matches('/');
            if d.is_empty() { "/".into() } else { d.into() }
        }
    }
}

/// xbps_sanitize_path(): collapse "//" into "/".
pub fn sanitize_path(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let b = src.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'/' && i + 1 < b.len() && b[i + 1] == b'/' {
            i += 1;
            continue;
        }
        out.push(b[i] as char);
        i += 1;
    }
    out
}

// ---------------------------------------------------------------------------
// fnmatch(3) (flags 0 / FNM_PERIOD-equivalent for our uses)
// ---------------------------------------------------------------------------

pub fn fnmatch(pat: &str, s: &str) -> bool {
    fn bracket(p: &[u8], c: u8) -> Option<(bool, usize)> {
        // p starts after '['; returns (matched, consumed incl. ']')
        let mut i = 0;
        let neg = i < p.len() && (p[i] == b'!' || p[i] == b'^');
        if neg {
            i += 1;
        }
        let mut matched = false;
        let mut first = true;
        while i < p.len() && (first || p[i] != b']') {
            first = false;
            let lo = p[i];
            if i + 2 < p.len() && p[i + 1] == b'-' && p[i + 2] != b']' {
                if lo <= c && c <= p[i + 2] {
                    matched = true;
                }
                i += 3;
            } else {
                if lo == c {
                    matched = true;
                }
                i += 1;
            }
        }
        if i >= p.len() {
            return None;
        }
        Some((matched != neg, i + 1))
    }
    fn rec(p: &[u8], s: &[u8]) -> bool {
        if p.is_empty() {
            return s.is_empty();
        }
        match p[0] {
            b'*' => (0..=s.len()).any(|k| rec(&p[1..], &s[k..])),
            b'?' => !s.is_empty() && rec(&p[1..], &s[1..]),
            b'[' => {
                if s.is_empty() {
                    return false;
                }
                match bracket(&p[1..], s[0]) {
                    Some((true, n)) => rec(&p[1 + n..], &s[1..]),
                    Some((false, _)) => false,
                    None => s[0] == b'[' && rec(&p[1..], &s[1..]),
                }
            }
            b'\\' if p.len() > 1 => !s.is_empty() && s[0] == p[1] && rec(&p[2..], &s[1..]),
            c => !s.is_empty() && s[0] == c && rec(&p[1..], &s[1..]),
        }
    }
    rec(pat.as_bytes(), s.as_bytes())
}

/// xbps_patterns_match()
pub fn patterns_match(patterns: Option<&Vec<String>>, path: &str) -> bool {
    let Some(pats) = patterns else { return false };
    let mut m = false;
    for p in pats {
        let mut pat = p.as_str();
        let negate = pat.starts_with('!');
        if negate || pat.starts_with('\\') {
            pat = &pat[1..];
        }
        if fnmatch(pat, path) {
            m = !negate;
        }
    }
    m
}

// ---------------------------------------------------------------------------
// util.c: pkgver / pattern parsing
// ---------------------------------------------------------------------------

fn is_revision(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    s.bytes().all(|b| b.is_ascii_digit() || b == b'_')
}

/// xbps_pkg_name()
pub fn pkg_name(pkg: &str) -> Option<String> {
    let dash = pkg.rfind('-')?;
    let p = &pkg.as_bytes()[dash..];
    let mut valid = false;
    for i in 1..p.len() {
        if p[i] == b'_' {
            break;
        }
        if p[i].is_ascii_digit() {
            if let Some(r) = pkg[dash + i + 1..].find('_') {
                valid = is_revision(&pkg[dash + i + 1 + r + 1..]);
                break;
            }
        }
    }
    if !valid {
        return None;
    }
    Some(pkg[..dash].to_string())
}

/// xbps_pkg_version()
pub fn pkg_version(pkg: &str) -> Option<&str> {
    let dash = pkg.rfind('-')?;
    let p = &pkg[dash + 1..];
    let b = p.as_bytes();
    for i in 0..b.len() {
        if b[i] == b'_' {
            break;
        }
        if b[i].is_ascii_digit() {
            if let Some(r) = p[i + 1..].find('_') {
                if !is_revision(&p[i + 1 + r + 1..]) {
                    break;
                }
                return Some(p);
            }
        }
    }
    None
}

const PATTERN_CHARS: &[char] = &['>', '<', '*', '?', '[', ']'];

/// xbps_pkgpattern_name()
pub fn pkgpattern_name(pkg: &str) -> Option<String> {
    let idx = pkg.find(PATTERN_CHARS)?;
    let mut plen = idx + 1;
    if plen >= 2 && pkg.as_bytes()[plen - 2] == b'-' {
        plen -= 1;
    }
    Some(pkg[..plen - 1].to_string())
}

/// xbps_pkgpattern_version()
pub fn pkgpattern_version(pkg: &str) -> Option<&str> {
    pkg.find(PATTERN_CHARS).map(|i| &pkg[i..])
}

/// xbps_pkgpattern_match()
pub fn pkgpattern_match(pkg: &str, pattern: &str) -> i32 {
    if pattern == pkg {
        return 1;
    }
    if pattern.contains(['<', '>']) {
        return dewey_match(pattern, pkg);
    }
    if pattern.contains(['*', '?', '[', ']']) && fnmatch(pattern, pkg) {
        return 1;
    }
    0
}

// ---------------------------------------------------------------------------
// external/dewey.c
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Op {
    Lt,
    Le,
    Eq,
    Ge,
    Gt,
    Ne,
}

fn dewey_mktest(t: &str) -> Option<(Op, usize)> {
    const TESTS: &[(&str, Op)] = &[
        ("<=", Op::Le),
        ("<", Op::Lt),
        (">=", Op::Ge),
        (">", Op::Gt),
        ("==", Op::Eq),
        ("!=", Op::Ne),
    ];
    for (s, op) in TESTS {
        if t.len() >= s.len() && t[..s.len()].eq_ignore_ascii_case(s) {
            return Some((*op, s.len()));
        }
    }
    None
}

struct Arr {
    v: Vec<i32>,
    revision: i32,
}

fn mkversion(num: &str) -> Arr {
    const MODS: &[(&str, i32)] = &[("alpha", -3), ("beta", -2), ("pre", -1), ("rc", -1), ("pl", 0), (".", 0)];
    let b = num.as_bytes();
    let mut a = Arr { v: Vec::new(), revision: 0 };
    let mut i = 0;
    'outer: while i < b.len() {
        if b[i].is_ascii_digit() {
            let mut n: i32 = 0;
            while i < b.len() && b[i].is_ascii_digit() {
                n = n.wrapping_mul(10).wrapping_add((b[i] - b'0') as i32);
                i += 1;
            }
            a.v.push(n);
            continue;
        }
        for (s, t) in MODS {
            let sb = s.as_bytes();
            if b.len() - i >= sb.len() && b[i..i + sb.len()].eq_ignore_ascii_case(sb) {
                a.v.push(*t);
                i += sb.len();
                continue 'outer;
            }
        }
        if b[i] == b'_' {
            i += 1;
            let mut n: i32 = 0;
            while i < b.len() && b[i].is_ascii_digit() {
                n = n.wrapping_mul(10).wrapping_add((b[i] - b'0') as i32);
                i += 1;
            }
            a.revision = n;
            continue;
        }
        if b[i].is_ascii_alphabetic() {
            a.v.push(0);
            a.v.push((b[i].to_ascii_lowercase() - b'a') as i32 + 1);
        }
        i += 1;
    }
    a
}

fn result(cmp: i32, op: Op) -> bool {
    match op {
        Op::Lt => cmp < 0,
        Op::Le => cmp <= 0,
        Op::Gt => cmp > 0,
        Op::Ge => cmp >= 0,
        Op::Eq => cmp == 0,
        Op::Ne => cmp != 0,
    }
}

fn dewey_cmp(lhs: &str, op: Op, rhs: &str) -> bool {
    let l = mkversion(lhs);
    let r = mkversion(rhs);
    let c = l.v.len().max(r.v.len());
    for i in 0..c {
        let x = l.v.get(i).copied().unwrap_or(0);
        let y = r.v.get(i).copied().unwrap_or(0);
        if x - y != 0 {
            return result(x - y, op);
        }
    }
    result(l.revision - r.revision, op)
}

/// xbps_cmpver()
#[allow(dead_code)]
pub fn cmpver(a: &str, b: &str) -> i32 {
    if dewey_cmp(a, Op::Lt, b) {
        -1
    } else if dewey_cmp(a, Op::Gt, b) {
        1
    } else {
        0
    }
}

/// dewey_match()
pub fn dewey_match(pattern: &str, pkg: &str) -> i32 {
    let Some(vidx) = pkg.rfind('-') else { return 0 };
    let Some(sidx) = pattern.find(['<', '>']) else { return -1 };
    if sidx != vidx || pkg.as_bytes()[..vidx] != pattern.as_bytes()[..vidx] {
        return 0;
    }
    let version = &pkg[vidx + 1..];
    let Some((op, n)) = dewey_mktest(&pattern[sidx..]) else { return 0 };
    let sep = &pattern[sidx + n..];
    let mut sep2: Option<usize> = None;
    if op == Op::Gt || op == Op::Ge {
        if let Some(j) = sep.find('<') {
            let Some((op2, n2)) = dewey_mktest(&sep[j..]) else { return 0 };
            if !dewey_cmp(version, op2, &sep[j + n2..]) {
                return 0;
            }
            sep2 = Some(j);
        }
    }
    let lower = match sep2 {
        Some(j) => &sep[..j],
        None => sep,
    };
    if dewey_cmp(version, op, lower) { 1 } else { 0 }
}

// ---------------------------------------------------------------------------
// util_hash.c
// ---------------------------------------------------------------------------

/// xbps_file_sha256_check(): 0 match, ERANGE mismatch, errno otherwise.
pub fn file_sha256_check(file: &str, sha256: &str) -> i32 {
    let mut f = match fs::File::open(hp(file)) {
        Ok(f) => f,
        Err(e) => return errno_of(&e),
    };
    if let Ok(m) = f.metadata() {
        if m.is_dir() {
            return EISDIR;
        }
    }
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 65536];
    loop {
        match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => h.update(&buf[..n]),
            Err(e) => return errno_of(&e),
        }
    }
    let digest = h.finalize();
    let hex: String = digest.iter().map(|b| format!("{:02x}", b)).collect();
    if sha256.len() != 64 || sha256 != hex {
        return ERANGE;
    }
    0
}

// ---------------------------------------------------------------------------
// proplib wrappers
// ---------------------------------------------------------------------------

/// xbps_dictionary_internalize_from_file(); Err(errno) on failure.
pub fn dict_internalize(path: &str) -> Result<Dictionary, i32> {
    let data = fs::read(hp(path)).map_err(|e| errno_of(&e))?;
    match Value::from_reader_xml(io::Cursor::new(data)) {
        Ok(Value::Dictionary(d)) => Ok(d),
        _ => Err(EINVAL),
    }
}

/// xbps_plist_dictionary_from_file()
pub fn plist_dictionary_from_file(path: &str) -> Option<Dictionary> {
    match dict_internalize(path) {
        Ok(d) => Some(d),
        Err(_) => {
            xbps_dbg_printf!("xbps: failed to internalize dict from {}\n", path);
            None
        }
    }
}

fn sorted(v: &Value) -> Value {
    match v {
        Value::Dictionary(d) => {
            let mut keys: Vec<&String> = d.keys().collect();
            keys.sort();
            let mut nd = Dictionary::new();
            for k in keys {
                nd.insert(k.clone(), sorted(&d[k.as_str()]));
            }
            Value::Dictionary(nd)
        }
        Value::Array(a) => Value::Array(a.iter().map(sorted).collect()),
        x => x.clone(),
    }
}

/// xbps_dictionary_externalize_to_file(): atomic write, keys sorted like proplib.
pub fn dict_externalize(d: &Dictionary, path: &str) -> Result<(), i32> {
    let v = sorted(&Value::Dictionary(d.clone()));
    let mut buf: Vec<u8> = Vec::new();
    v.to_writer_xml(&mut buf).map_err(|_| EINVAL)?;
    buf.push(b'\n');
    let tmp = format!("{}.XXXXXXXXXX", path);
    {
        let mut f = fs::File::create(hp(&tmp)).map_err(|e| errno_of(&e))?;
        f.write_all(&buf).map_err(|e| errno_of(&e))?;
        f.sync_all().ok();
    }
    fs::rename(hp(&tmp), hp(path)).map_err(|e| {
        let _ = fs::remove_file(hp(&tmp));
        errno_of(&e)
    })
}

pub fn dget_str<'a>(d: &'a Dictionary, k: &str) -> Option<&'a str> {
    d.get(k).and_then(|v| v.as_string())
}

pub fn dget_bool(d: &Dictionary, k: &str) -> Option<bool> {
    d.get(k).and_then(|v| v.as_boolean())
}

pub fn dget_dict<'a>(d: &'a Dictionary, k: &str) -> Option<&'a Dictionary> {
    d.get(k).and_then(|v| v.as_dictionary())
}

pub fn dget_array<'a>(d: &'a Dictionary, k: &str) -> Option<&'a Vec<Value>> {
    d.get(k).and_then(|v| v.as_array())
}

#[allow(dead_code)]
/// xbps_array_count() over an optional array object.
pub fn array_count(a: Option<&Vec<Value>>) -> usize {
    a.map(|a| a.len()).unwrap_or(0)
}

fn arr_strs(a: &[Value]) -> impl Iterator<Item = &str> {
    a.iter().map(|v| v.as_string().unwrap_or(""))
}

/// xbps_match_string_in_array()
pub fn match_string_in_array(a: &[Value], s: &str) -> bool {
    arr_strs(a).any(|x| x == s)
}

/// match_string_in_array(mode 1): pkgname against array of pkgvers.
fn match_pkgname_in_array(a: &[Value], name: &str) -> bool {
    for x in arr_strs(a) {
        match pkg_name(x) {
            None => return false,
            Some(n) if n == name => return true,
            _ => {}
        }
    }
    false
}

/// xbps_match_virtual_pkg_in_array()
pub fn match_virtual_pkg_in_array(a: &[Value], s: &str) -> bool {
    if pkgversion_or_pattern(s) {
        arr_strs(a).any(|dep| pkgpattern_match(s, dep) != 0)
            || arr_strs(a).any(|dep| pkgpattern_match(dep, s) != 0)
    } else if pkg_version(s).is_some() {
        match_string_in_array(a, s)
    } else {
        match_pkgname_in_array(a, s)
    }
}

fn pkgversion_or_pattern(s: &str) -> bool {
    pkgpattern_version(s).is_some()
}

/// xbps_remove_string_from_array(): removes first exact match.
pub fn remove_string_from_array(a: &mut Vec<Value>, s: &str) -> bool {
    if let Some(i) = a.iter().position(|v| v.as_string() == Some(s)) {
        a.remove(i);
        true
    } else {
        false
    }
}

// ---------------------------------------------------------------------------
// struct xbps_handle + initend.c / conf.c / pkgdb.c
// ---------------------------------------------------------------------------

pub struct Handle {
    pub rootdir: String,
    pub confdir: String,
    pub sysconfdir: String,
    pub metadir: String,
    pub flags: u32,
    pub pkgdb_plist: Option<String>,
    pub pkgdb: Option<Dictionary>,
    /// vpkgname -> { vpkg(provides entry) -> pkgname }
    pub vpkgd: BTreeMap<String, BTreeMap<String, String>>,
    pub ignored_pkgs: Option<Vec<String>>,
    pub noextract: Option<Vec<String>>,
    lock_fd: Option<fs::File>,
    cached_rv: i32,
    /// emulates the C global errno for routines that "return NULL + errno".
    pub errno: i32,
}

impl Handle {
    pub fn new() -> Self {
        Handle {
            rootdir: String::new(),
            confdir: String::new(),
            sysconfdir: String::new(),
            metadir: String::new(),
            flags: 0,
            pkgdb_plist: None,
            pkgdb: None,
            vpkgd: BTreeMap::new(),
            ignored_pkgs: None,
            noextract: None,
            lock_fd: None,
            cached_rv: 0,
            errno: 0,
        }
    }

    /// xbps_init()
    pub fn init(&mut self) -> i32 {
        if self.flags & XBPS_FLAG_DEBUG != 0 {
            DEBUG_LEVEL.store(1, Ordering::Relaxed);
        }
        if self.flags & XBPS_FLAG_VERBOSE != 0 {
            VERBOSE_LEVEL.store(1, Ordering::Relaxed);
        }
        let cwd = match std::env::current_dir() {
            Ok(c) => to_slash(&c),
            Err(e) => return errno_of(&e),
        };
        // rootdir
        if self.rootdir.is_empty() {
            self.rootdir = "/".into();
        } else {
            self.rootdir = self.rootdir.replace('\\', "/");
            if !is_abs(&self.rootdir) {
                self.rootdir = format!("{}/{}", cwd, self.rootdir);
            }
        }
        self.rootdir = path_clean(&self.rootdir);
        // confdir
        if self.confdir.is_empty() {
            self.confdir = format!("{}/{}", self.rootdir, XBPS_SYSCONF_PATH);
        } else {
            self.confdir = self.confdir.replace('\\', "/");
            if !is_abs(&self.confdir) {
                self.confdir = format!("{}/{}", self.rootdir, self.confdir);
            }
        }
        self.confdir = path_clean(&self.confdir);
        // sysconfdir
        self.sysconfdir = path_clean(&format!("{}/{}", self.rootdir, XBPS_SYSDEFCONF_PATH));

        let rv = self.parse_dirs();
        if rv != 0 {
            return rv;
        }
        // metadir
        self.metadir = path_clean(&format!("{}/{}", self.rootdir, XBPS_META_PATH));

        xbps_dbg_printf!("rootdir={}\n", self.rootdir);
        xbps_dbg_printf!("metadir={}\n", self.metadir);
        xbps_dbg_printf!("confdir={}\n", self.confdir);
        xbps_dbg_printf!("sysconfdir={}\n", self.sysconfdir);
        0
    }

    /// conf.c xbps_conf_init(): confdir files override sysconfdir files
    /// with the same basename. Only keys used by xbps-pkgdb are applied.
    fn parse_dirs(&mut self) -> i32 {
        let mut files: BTreeMap<String, PathBuf> = BTreeMap::new();
        for dir in [&self.sysconfdir, &self.confdir] {
            if let Ok(rd) = fs::read_dir(hp(dir)) {
                for e in rd.flatten() {
                    let name = e.file_name().to_string_lossy().into_owned();
                    if name.ends_with(".conf") {
                        // later (confdir) entries replace sysconfdir ones
                        files.insert(name, e.path());
                    }
                }
            }
        }
        for (_, p) in files {
            let Ok(txt) = fs::read_to_string(&p) else { continue };
            xbps_dbg_printf!("Parsing configuration file: {}\n", to_slash(&p));
            for line in txt.lines() {
                let line = line.split('#').next().unwrap_or("").trim();
                let Some((k, v)) = line.split_once('=') else { continue };
                let (k, v) = (k.trim(), v.trim());
                match k {
                    "ignorepkg" => {
                        self.ignored_pkgs.get_or_insert_with(Vec::new).push(v.to_string());
                        xbps_dbg_printf!("Added ignored package: {}\n", v);
                    }
                    "noextract" => {
                        self.noextract.get_or_insert_with(Vec::new).push(v.to_string());
                        xbps_dbg_printf!("Added noextract pattern: {}\n", v);
                    }
                    _ => {}
                }
            }
        }
        0
    }

    /// xbps_end()
    pub fn end(&mut self) {
        // xbps_pkgdb_release()
        self.lock_fd = None;
        self.pkgdb = None;
        xbps_dbg_printf!("[pkgdb] released ok.\n");
    }

    /// xbps_pkgdb_lock()
    pub fn pkgdb_lock(&mut self) -> i32 {
        let path = format!("{}/lock", self.metadir);
        if let Err(e) = fs::create_dir_all(hp(&self.metadir)) {
            let en = errno_of(&e);
            if en != EEXIST {
                return xbps_error_errno(en, format!("failed to create metadir: {}: {}\n", self.metadir, strerror(en)));
            }
        }
        let f = match fs::OpenOptions::new().create(true).write(true).truncate(false).open(hp(&path)) {
            Ok(f) => f,
            Err(e) => {
                let en = errno_of(&e);
                return xbps_error_errno(en, format!("failed to lock package database: {}\n", strerror(en)));
            }
        };
        match f.try_lock() {
            Ok(()) => {}
            Err(std::fs::TryLockError::WouldBlock) => {
                xbps_warn_printf!("package database locked, waiting...\n");
                if let Err(e) = f.lock() {
                    let en = errno_of(&e);
                    return xbps_error_errno(en, format!("failed to lock file: {}: {}\n", path, strerror(en)));
                }
            }
            Err(std::fs::TryLockError::Error(e)) => {
                let en = errno_of(&e);
                return xbps_error_errno(en, format!("failed to lock file: {}: {}\n", path, strerror(en)));
            }
        }
        self.lock_fd = Some(f);
        0
    }

    /// xbps_pkgdb_update()
    pub fn pkgdb_update(&mut self, flush: bool, update: bool) -> i32 {
        let mut rv = 0;
        if self.cached_rv != 0 && !flush {
            return self.cached_rv;
        }
        let plist = self
            .pkgdb_plist
            .get_or_insert_with(|| format!("{}/{}", self.metadir, XBPS_PKGDB))
            .clone();
        if flush {
            if let Some(pkgdb) = self.pkgdb.take() {
                let storage = dict_internalize(&plist).ok();
                if storage.as_ref() != Some(&pkgdb) {
                    if let Err(e) = dict_externalize(&pkgdb, &plist) {
                        self.pkgdb = Some(pkgdb);
                        return e;
                    }
                }
                self.cached_rv = 0;
            }
        }
        if !update {
            return rv;
        }
        match dict_internalize(&plist) {
            Ok(d) => self.pkgdb = Some(d),
            Err(e) => {
                rv = e;
                if rv == ENOENT {
                    self.pkgdb = Some(Dictionary::new());
                } else {
                    xbps_error_printf!("cannot access to pkgdb: {}\n", strerror(rv));
                }
                self.errno = e;
                self.cached_rv = e;
                rv = e;
            }
        }
        rv
    }

    /// xbps_pkgdb_init()
    pub fn pkgdb_init(&mut self) -> i32 {
        if self.pkgdb.is_some() {
            return 0;
        }
        if self.pkgdb_plist.is_none() {
            self.pkgdb_plist = Some(format!("{}/{}", self.metadir, XBPS_PKGDB));
        }
        let rv = self.pkgdb_update(false, true);
        if rv != 0 {
            if rv != ENOENT {
                xbps_error_printf!("failed to initialize pkgdb: {}\n", strerror(rv));
            }
            return rv;
        }
        let rv = self.pkgdb_map_names();
        if rv != 0 {
            xbps_dbg_printf!("[pkgdb] pkgdb_map_names {}\n", strerror(rv));
            return rv;
        }
        self.pkgdb_map_vpkgs();
        xbps_dbg_printf!("[pkgdb] initialized ok.\n");
        0
    }

    fn pkgdb_map_names(&mut self) -> i32 {
        let pkgdb = self.pkgdb.as_mut().unwrap();
        let mut keys: Vec<String> = pkgdb.keys().cloned().collect();
        keys.sort();
        for k in keys {
            let Some(pkgd) = pkgdb.get_mut(&k).and_then(|v| v.as_dictionary_mut()) else { continue };
            let Some(pkgver) = dget_str(pkgd, "pkgver").map(|s| s.to_string()) else { continue };
            let Some(name) = pkg_name(&pkgver) else { return EINVAL };
            pkgd.insert("pkgname".into(), Value::String(name));
        }
        0
    }

    fn pkgdb_map_vpkgs(&mut self) {
        let pkgdb = self.pkgdb.as_ref().unwrap();
        let mut keys: Vec<&String> = pkgdb.keys().collect();
        keys.sort();
        for k in keys {
            let Some(pkgd) = pkgdb.get(k).and_then(|v| v.as_dictionary()) else { continue };
            let Some(provides) = dget_array(pkgd, "provides") else { continue };
            if provides.is_empty() {
                continue;
            }
            let pkgver = dget_str(pkgd, "pkgver").unwrap_or("(null)");
            let pkgname = dget_str(pkgd, "pkgname").unwrap_or("").to_string();
            for v in provides {
                let vpkg = v.as_string().unwrap_or("");
                let Some(vname) = pkg_name(vpkg) else {
                    xbps_warn_printf!("{}: invalid provides: {}\n", pkgver, vpkg);
                    continue;
                };
                self.vpkgd.entry(vname).or_default().insert(vpkg.to_string(), pkgname.clone());
                xbps_dbg_printf!("[pkgdb] added vpkg {} for {}\n", vpkg, pkgname);
            }
        }
    }

    /// xbps_pkgdb_get_pkg(): returns the pkgdb key of the matching pkg.
    pub fn pkgdb_get_pkg(&mut self, pkg: &str) -> Option<String> {
        let rv = self.pkgdb_init();
        if rv != 0 {
            self.errno = rv;
            return None;
        }
        let r = find_pkg_in_dict(self.pkgdb.as_ref().unwrap(), pkg, &mut self.errno);
        if r.is_none() {
            self.errno = ENOENT;
        }
        r
    }

    /// xbps_pkgdb_get_virtualpkg()
    pub fn pkgdb_get_virtualpkg(&mut self, vpkg: &str) -> Option<String> {
        let rv = self.pkgdb_init();
        if rv != 0 {
            self.errno = rv;
            return None;
        }
        self.find_virtualpkg_in_pkgdb(vpkg)
    }

    /// vpkg_user_conf()
    fn vpkg_user_conf(&self, vpkg: &str) -> Option<String> {
        #[derive(PartialEq)]
        enum M {
            Pattern,
            Pkgver,
            Pkgname,
        }
        let (m, pkgname) = if let Some(n) = pkgpattern_name(vpkg) {
            (M::Pattern, n)
        } else if let Some(n) = pkg_name(vpkg) {
            (M::Pkgver, n)
        } else {
            (M::Pkgname, vpkg.to_string())
        };
        let providers = self.vpkgd.get(&pkgname)?;
        for (vpkg_conf, pkg) in providers {
            let vpkgname = if pkg_version(vpkg_conf).is_some() {
                pkg_name(vpkg_conf).expect("unreachable")
            } else {
                vpkg_conf.clone()
            };
            match m {
                M::Pattern => {
                    if pkg_version(vpkg_conf).is_some() {
                        if pkgpattern_match(vpkg_conf, vpkg) == 0 {
                            continue;
                        }
                    } else {
                        xbps_warn_printf!("invalid: {}\n", vpkg_conf);
                    }
                }
                M::Pkgver => {
                    // C compares `buf` (only set when vpkg_conf has a version)
                    if pkgname != vpkgname {
                        continue;
                    }
                }
                M::Pkgname => {
                    if vpkg != vpkgname {
                        continue;
                    }
                }
            }
            xbps_dbg_printf!("vpkg_user_conf: vpkg_conf {} pkg {} vpkgname {}\n", vpkg_conf, pkg, vpkgname);
            return Some(pkg.clone());
        }
        None
    }

    /// xbps_find_virtualpkg_in_dict(xhp, xhp->pkgdb, pkg)
    fn find_virtualpkg_in_pkgdb(&mut self, pkg: &str) -> Option<String> {
        if let Some(vpkg) = self.vpkg_user_conf(pkg) {
            if let Some(k) = find_pkg_in_dict(self.pkgdb.as_ref().unwrap(), &vpkg, &mut self.errno) {
                return Some(k);
            }
        }
        let d = self.pkgdb.as_ref().unwrap();
        let mut keys: Vec<&String> = d.keys().collect();
        keys.sort();
        for k in keys {
            let Some(pkgd) = d.get(k).and_then(|v| v.as_dictionary()) else { continue };
            if let Some(prov) = dget_array(pkgd, "provides") {
                if match_virtual_pkg_in_array(prov, pkg) {
                    return Some(k.clone());
                }
            }
        }
        None
    }

    pub fn pkgd(&self, key: &str) -> Option<&Dictionary> {
        self.pkgdb.as_ref()?.get(key)?.as_dictionary()
    }

    pub fn pkgd_mut(&mut self, key: &str) -> Option<&mut Dictionary> {
        self.pkgdb.as_mut()?.get_mut(key)?.as_dictionary_mut()
    }

    /// xbps_pkg_is_installed(): 1 installed, 0 not, -1 error.
    pub fn pkg_is_installed(&mut self, pkg: &str) -> i32 {
        let key = match self.pkgdb_get_virtualpkg(pkg) {
            Some(k) => k,
            None => match self.pkgdb_get_pkg(pkg) {
                Some(k) => k,
                None => return 0,
            },
        };
        let Some(d) = self.pkgd(&key) else { return 0 };
        match dget_str(d, "state") {
            Some("installed") | Some("unpacked") => 1,
            Some("broken") | Some("half-removed") | Some("not-installed") => 0,
            _ => -1,
        }
    }

    /// xbps_pkg_is_ignored()
    pub fn pkg_is_ignored(&self, pkg: &str) -> bool {
        let Some(ign) = &self.ignored_pkgs else { return false };
        let name = pkgpattern_name(pkg).or_else(|| pkg_name(pkg));
        let s = name.as_deref().unwrap_or(pkg);
        ign.iter().any(|x| x == s)
    }

    /// xbps_symlink_target()
    pub fn symlink_target(&self, path: &str, tgt: &str) -> Option<String> {
        if fs::symlink_metadata(hp(path)).is_err() {
            return None;
        }
        let lnk = readlink(path).ok()?;
        if !tgt.starts_with('/') {
            return Some(lnk);
        }
        let rootdir = realpath(&self.rootdir)?;
        let res;
        if lnk.contains("./") {
            let Some(p) = realpath(path) else {
                return Some(tgt.to_string());
            };
            if rootdir == "/" {
                res = p;
            } else {
                let p1 = p.get(rootdir.len()..).unwrap_or("").to_string();
                res = sanitize_path(&p1);
            }
        } else if !lnk.starts_with('/') {
            let dname = dirname(path);
            if rootdir == "/" {
                res = sanitize_path(&format!("{}/{}", dname, lnk));
            } else {
                let p1 = dname.get(rootdir.len()..).unwrap_or("").to_string();
                res = sanitize_path(&format!("{}/{}", p1, lnk));
            }
        } else {
            res = lnk;
        }
        Some(res)
    }
}

/// xbps_find_pkg_in_dict(): returns key.
pub fn find_pkg_in_dict(d: &Dictionary, pkg: &str, errno: &mut i32) -> Option<String> {
    if pkgpattern_version(pkg).is_some() {
        match_pkg_by_pattern(d, pkg, errno)
    } else if pkg_version(pkg).is_some() {
        match_pkg_by_pkgver(d, pkg, errno)
    } else if d.get(pkg).and_then(|v| v.as_dictionary()).is_some() {
        Some(pkg.to_string())
    } else {
        None
    }
}

fn match_pkg_by_pkgver(d: &Dictionary, p: &str, errno: &mut i32) -> Option<String> {
    let Some(name) = pkg_name(p) else {
        xbps_error_printf!("invalid pkgver: {}\n", p);
        *errno = EINVAL;
        return None;
    };
    let Some(pd) = dget_dict(d, &name) else {
        *errno = ENOENT;
        return None;
    };
    let Some(pkgver) = dget_str(pd, "pkgver") else {
        xbps_error_printf!("missing `pkgver` property\n");
        *errno = EINVAL;
        return None;
    };
    if pkgver != p {
        *errno = ENOENT;
        return None;
    }
    Some(name)
}

fn match_pkg_by_pattern(d: &Dictionary, p: &str, errno: &mut i32) -> Option<String> {
    let Some(name) = pkgpattern_name(p) else {
        if pkg_name(p).is_some() {
            return match_pkg_by_pkgver(d, p, errno);
        }
        xbps_error_printf!("invalid pkgpattern: {}\n", p);
        *errno = EINVAL;
        return None;
    };
    let Some(pd) = dget_dict(d, &name) else {
        *errno = ENOENT;
        return None;
    };
    let Some(pkgver) = dget_str(pd, "pkgver") else {
        xbps_error_printf!("missing `pkgver` property`\n");
        *errno = EINVAL;
        return None;
    };
    if pkgpattern_match(pkgver, p) == 0 {
        *errno = ENOENT;
        return None;
    }
    Some(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        assert_eq!(pkg_name("foo-1.0_1").as_deref(), Some("foo"));
        assert_eq!(pkg_name("foo"), None);
        assert_eq!(pkgpattern_name("foo>=1.0").as_deref(), Some("foo"));
        assert_eq!(pkgpattern_name("foo-1.0*").as_deref(), Some("foo-1.0"));
        assert_eq!(pkgpattern_match("foo-1.2_1", "foo>=1.0"), 1);
        assert_eq!(pkgpattern_match("foo-0.9_1", "foo>=1.0"), 0);
        assert_eq!(pkgpattern_match("foo-1.2_1", "foo>=1.0<2"), 1);
        assert_eq!(cmpver("1.0_1", "1.0_2"), -1);
        assert_eq!(dirname("/usr/bin/vi"), "/usr/bin");
        assert_eq!(dirname("vi"), ".");
        assert!(fnmatch("/usr/share/man/*", "/usr/share/man/man1/x.1"));
    }
}
