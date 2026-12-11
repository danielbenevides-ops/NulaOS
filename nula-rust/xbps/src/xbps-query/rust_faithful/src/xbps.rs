//! Shared XBPS constants and utility functions

use std::io::Write;

pub const XBPS_RELVER: &str = "XBPS: 0.60.5 API: 20250629 GIT: b834536";
pub const XBPS_PKGDB: &str = "pkgdb-0.38.plist";
pub const XBPS_META_PATH: &str = "var/db/xbps";
pub const XBPS_SYSCONF_PATH: &str = "etc/xbps.d";
pub const XBPS_SYSDEFCONF_PATH: &str = "usr/share/xbps.d";

pub const XBPS_FLAG_VERBOSE: u32 = 1 << 0;
pub const XBPS_FLAG_DEBUG: u32 = 1 << 1;
pub const XBPS_FLAG_IGNORE_CONF_REPOS: u32 = 1 << 8;
pub const XBPS_FLAG_REPOS_MEMSYNC: u32 = 1 << 10;
pub const XBPS_FLAG_USE_STAGE: u32 = 1 << 17;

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

pub static DEBUG_LEVEL: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
pub static VERBOSE_LEVEL: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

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

pub fn errno_of(e: &std::io::Error) -> i32 {
    #[cfg(unix)]
    if let Some(r) = e.raw_os_error() {
        return r;
    }
    match e.kind() {
        std::io::ErrorKind::NotFound => ENOENT,
        std::io::ErrorKind::PermissionDenied => EACCES,
        std::io::ErrorKind::AlreadyExists => EEXIST,
        std::io::ErrorKind::InvalidInput | std::io::ErrorKind::InvalidData => EINVAL,
        std::io::ErrorKind::NotADirectory => ENOTDIR,
        std::io::ErrorKind::IsADirectory => EISDIR,
        std::io::ErrorKind::WouldBlock => EWOULDBLOCK,
        std::io::ErrorKind::OutOfMemory => ENOMEM,
        _ => {
            #[cfg(windows)]
            if e.raw_os_error() == Some(3) {
                return ENOENT;
            }
            EIO
        }
    }
}

/// Turn an xbps-style '/'-joined path into an OS path
pub fn hp(s: &str) -> std::path::PathBuf {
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
    std::path::PathBuf::from(out)
}

fn to_slash(p: &std::path::Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    if let Some(r) = s.strip_prefix("//?/UNC/") {
        return format!("//{}", r);
    }
    s.strip_prefix("//?/").map(|r| r.to_string()).unwrap_or(s)
}

pub fn realpath(p: &str) -> Option<String> {
    std::fs::canonicalize(hp(p)).ok().map(|c| to_slash(&c))
}

pub fn readlink(p: &str) -> Result<String, i32> {
    match std::fs::read_link(hp(p)) {
        Ok(t) => Ok(t.to_string_lossy().replace('\\', "/")),
        Err(e) => {
            if std::fs::symlink_metadata(hp(p)).is_ok() {
                Err(EINVAL)
            } else {
                Err(errno_of(&e))
            }
        }
    }
}

pub fn path_clean(s: &str) -> String {
    let (prefix, rest) = split_root(s);
    let mut parts: Vec<&str> = Vec::new();
    for seg in rest.split('/') {
        match seg {
            "" | "." => {}
            ".." => { parts.pop(); }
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
        let r = &s[2..];
        return (format!("{}/", &s[..2]), r.trim_start_matches('/'));
    }
    if s.starts_with('/') {
        return ("/".into(), &s[1..]);
    }
    (String::new(), s)
}

pub fn is_abs(s: &str) -> bool {
    s.starts_with('/') || std::path::Path::new(s).is_absolute()
}

pub fn dirname(s: &str) -> String {
    if s.is_empty() { return ".".into(); }
    let t = s.trim_end_matches('/');
    if t.is_empty() { return "/".into(); }
    match t.rfind('/') {
        None => ".".into(),
        Some(i) => {
            let d = t[..i].trim_end_matches('/');
            if d.is_empty() { "/".into() } else { d.into() }
        }
    }
}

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

// fnmatch implementation
pub fn fnmatch(pat: &str, s: &str) -> bool {
    fn bracket(p: &[u8], c: u8) -> Option<(bool, usize)> {
        let mut i = 0;
        let neg = i < p.len() && (p[i] == b'!' || p[i] == b'^');
        if neg { i += 1; }
        let mut matched = false;
        let mut first = true;
        while i < p.len() && (first || p[i] != b']') {
            first = false;
            let lo = p[i];
            if i + 2 < p.len() && p[i + 1] == b'-' && p[i + 2] != b']' {
                if lo <= c && c <= p[i + 2] { matched = true; }
                i += 3;
            } else {
                if lo == c { matched = true; }
                i += 1;
            }
        }
        if i >= p.len() { return None; }
        Some((matched != neg, i + 1))
    }
    fn rec(p: &[u8], s: &[u8]) -> bool {
        if p.is_empty() { return s.is_empty(); }
        match p[0] {
            b'*' => (0..=s.len()).any(|k| rec(&p[1..], &s[k..])),
            b'?' => !s.is_empty() && rec(&p[1..], &s[1..]),
            b'[' => {
                if s.is_empty() { return false; }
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

// pkgver/pattern parsing
fn is_revision(s: &str) -> bool {
    if s.is_empty() { return false; }
    s.bytes().all(|b| b.is_ascii_digit() || b == b'_')
}

pub fn pkg_name(pkg: &str) -> Option<String> {
    let dash = pkg.rfind('-')?;
    let p = &pkg.as_bytes()[dash..];
    let mut valid = false;
    for i in 1..p.len() {
        if p[i] == b'_' { break; }
        if p[i].is_ascii_digit() {
            if let Some(r) = pkg[dash + i + 1..].find('_') {
                valid = is_revision(&pkg[dash + i + 1 + r + 1..]);
                break;
            }
        }
    }
    if !valid { return None; }
    Some(pkg[..dash].to_string())
}

pub fn pkg_version(pkg: &str) -> Option<&str> {
    let dash = pkg.rfind('-')?;
    let p = &pkg[dash + 1..];
    let b = p.as_bytes();
    for i in 0..b.len() {
        if b[i] == b'_' { break; }
        if b[i].is_ascii_digit() {
            if let Some(r) = p[i + 1..].find('_') {
                if !is_revision(&p[i + 1 + r + 1..]) { break; }
                return Some(p);
            }
        }
    }
    None
}

const PATTERN_CHARS: &[char] = &['>', '<', '*', '?', '[', ']'];

pub fn pkgpattern_name(pkg: &str) -> Option<String> {
    let idx = pkg.find(PATTERN_CHARS)?;
    let mut plen = idx + 1;
    if plen >= 2 && pkg.as_bytes()[plen - 2] == b'-' { plen -= 1; }
    Some(pkg[..plen - 1].to_string())
}

pub fn pkgpattern_version(pkg: &str) -> Option<&str> {
    pkg.find(PATTERN_CHARS).map(|i| &pkg[i..])
}

pub fn pkgpattern_match(pkg: &str, pattern: &str) -> i32 {
    if pattern == pkg { return 1; }
    if pattern.contains(['<', '>']) { return dewey_match(pattern, pkg); }
    if pattern.contains(['*', '?', '[', ']']) && fnmatch(pattern, pkg) { return 1; }
    0
}

#[derive(Clone, Copy, PartialEq)]
enum Op { Lt, Le, Eq, Ge, Gt, Ne }

fn dewey_mktest(t: &str) -> Option<(Op, usize)> {
    const TESTS: &[(&str, Op)] = &[
        ("<=", Op::Le), ("<", Op::Lt), (">=", Op::Ge), (">", Op::Gt), ("==", Op::Eq), ("!=", Op::Ne),
    ];
    for (s, op) in TESTS {
        if t.len() >= s.len() && t[..s.len()].eq_ignore_ascii_case(s) {
            return Some((*op, s.len()));
        }
    }
    None
}

struct Arr { v: Vec<i32>, revision: i32 }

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
        Op::Lt => cmp < 0, Op::Le => cmp <= 0, Op::Gt => cmp > 0,
        Op::Ge => cmp >= 0, Op::Eq => cmp == 0, Op::Ne => cmp != 0,
    }
}

fn dewey_cmp(lhs: &str, op: Op, rhs: &str) -> bool {
    let l = mkversion(lhs);
    let r = mkversion(rhs);
    let c = l.v.len().max(r.v.len());
    for i in 0..c {
        let x = l.v.get(i).copied().unwrap_or(0);
        let y = r.v.get(i).copied().unwrap_or(0);
        if x - y != 0 { return result(x - y, op); }
    }
    result(l.revision - r.revision, op)
}

fn dewey_match(pattern: &str, pkg: &str) -> i32 {
    let Some(vidx) = pkg.rfind('-') else { return 0 };
    let Some(sidx) = pattern.find(['<', '>']) else { return 0 };
    if sidx != vidx || pkg.as_bytes()[..vidx] != pattern.as_bytes()[..vidx] { return 0; }
    let version = &pkg[vidx + 1..];
    let Some((op, n)) = dewey_mktest(&pattern[sidx..]) else { return 0 };
    let sep = &pattern[sidx + n..];
    let mut sep2: Option<usize> = None;
    if matches!(op, Op::Gt | Op::Ge) {
        if let Some(j) = sep.find('<') {
            let Some((op2, n2)) = dewey_mktest(&sep[j..]) else { return 0 };
            if !dewey_cmp(version, op2, &sep[j + n2..]) { return 0; }
            sep2 = Some(j);
        }
    }
    let lower = match sep2 { Some(j) => &sep[..j], None => sep };
    if dewey_cmp(version, op, lower) { 1 } else { 0 }
}

// plist helpers
pub fn dict_internalize(path: &str) -> Result<plist::Dictionary, i32> {
    let data = std::fs::read(hp(path)).map_err(|e| errno_of(&e))?;
    match plist::Value::from_reader_xml(std::io::Cursor::new(data)) {
        Ok(plist::Value::Dictionary(d)) => Ok(d),
        _ => Err(EINVAL),
    }
}

pub fn dict_externalize(d: &plist::Dictionary, path: &str) -> Result<(), i32> {
    fn sorted(v: &plist::Value) -> plist::Value {
        match v {
            plist::Value::Dictionary(d) => {
                let mut keys: Vec<&String> = d.keys().collect();
                keys.sort();
                let mut nd = plist::Dictionary::new();
                for k in keys {
                    nd.insert(k.clone(), sorted(&d[k.as_str()]));
                }
                plist::Value::Dictionary(nd)
            }
            plist::Value::Array(a) => plist::Value::Array(a.iter().map(sorted).collect()),
            x => x.clone(),
        }
    }
    let v = sorted(&plist::Value::Dictionary(d.clone()));
    let mut buf: Vec<u8> = Vec::new();
    v.to_writer_xml(&mut buf).map_err(|_| EINVAL)?;
    buf.push(b'\n');
    let tmp = format!("{}.XXXXXXXXXX", path);
    {
        let mut f = std::fs::File::create(hp(&tmp)).map_err(|e| errno_of(&e))?;
        f.write_all(&buf).map_err(|e| errno_of(&e))?;
        f.sync_all().ok();
    }
    std::fs::rename(hp(&tmp), hp(path)).map_err(|e| {
        let _ = std::fs::remove_file(hp(&tmp));
        errno_of(&e)
    })
}

pub fn dget_str<'a>(d: &'a plist::Dictionary, k: &str) -> Option<&'a str> {
    d.get(k).and_then(|v| v.as_string())
}

pub fn dget_bool(d: &plist::Dictionary, k: &str) -> Option<bool> {
    d.get(k).and_then(|v| v.as_boolean())
}

pub fn dget_dict<'a>(d: &'a plist::Dictionary, k: &str) -> Option<&'a plist::Dictionary> {
    d.get(k).and_then(|v| v.as_dictionary())
}

pub fn dget_array<'a>(d: &'a plist::Dictionary, k: &str) -> Option<&'a Vec<plist::Value>> {
    d.get(k).and_then(|v| v.as_array())
}

pub fn array_count(a: Option<&Vec<plist::Value>>) -> usize {
    a.map(|a| a.len()).unwrap_or(0)
}

pub fn match_string_in_array(a: &[plist::Value], s: &str) -> bool {
    a.iter().any(|v| v.as_string() == Some(s))
}

fn match_pkgname_in_array(a: &[plist::Value], name: &str) -> bool {
    for x in a.iter().filter_map(|v| v.as_string()) {
        match pkg_name(x) {
            None => return false,
            Some(n) if n == name => return true,
            _ => {}
        }
    }
    false
}

pub fn match_virtual_pkg_in_array(a: &[plist::Value], s: &str) -> bool {
    if pkgversion_or_pattern(s) {
        a.iter().any(|dep| pkgpattern_match(s, dep.as_string().unwrap_or("")) != 0)
            || a.iter().any(|dep| pkgpattern_match(dep.as_string().unwrap_or(""), s) != 0)
    } else if pkg_version(s).is_some() {
        match_string_in_array(a, s)
    } else {
        match_pkgname_in_array(a, s)
    }
}

fn pkgversion_or_pattern(s: &str) -> bool {
    pkgpattern_version(s).is_some()
}

// Logging macros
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
        if DEBUG_LEVEL.load(std::sync::atomic::Ordering::Relaxed) != 0 {
            eprint!("[DEBUG] "); eprint!($($a)*);
        }
    }};
}
#[macro_export]
macro_rules! xbps_verbose_printf {
    ($($a:tt)*) => {{
        if VERBOSE_LEVEL.load(std::sync::atomic::Ordering::Relaxed) != 0 {
            eprint!($($a)*);
        }
    }};
}