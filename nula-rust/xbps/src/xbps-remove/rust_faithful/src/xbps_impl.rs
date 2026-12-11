//! Pure-Rust subset of libxbps needed by xbps-remove.
//!
//! Mirrors (void-linux/xbps b834536):
//!   lib/initend.c, lib/pkgdb.c, lib/package_orphans.c, lib/transaction_ops.c,
//!   lib/transaction_store.c, lib/transaction_prepare.c,
//!   lib/transaction_check_revdeps.c, lib/transaction_check_shlibs.c,
//!   lib/transaction_files.c (removal path), lib/transaction_commit.c (removal
//!   path), lib/package_remove.c, lib/util.c, lib/util_hash.c,
//!   lib/compat/humanize_number.c, lib/log.c.
//!
//! No FFI, no extern "C", no openssl. Everything operates relative to the
//! handle's rootdir; the real host is never touched unless rootdir says so.

#![allow(dead_code)]

use plist::{Dictionary, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// errno (Linux values, so exit codes match the C program)
// ---------------------------------------------------------------------------
pub const EPERM: i32 = 1;
pub const ENOENT: i32 = 2;
pub const EIO: i32 = 5;
pub const ENOEXEC: i32 = 8;
pub const EAGAIN: i32 = 11;
pub const ENOMEM: i32 = 12;
pub const EACCES: i32 = 13;
pub const EBUSY: i32 = 16;
pub const EEXIST: i32 = 17;
pub const ENODEV: i32 = 19;
pub const ENOTDIR: i32 = 20;
pub const EISDIR: i32 = 21;
pub const EINVAL: i32 = 22;
pub const ENOSPC: i32 = 28;
pub const ERANGE: i32 = 34;
pub const ENOTEMPTY: i32 = 39;
pub const ENOBUFS: i32 = 105;
pub const ENOTSUP: i32 = 95;
pub const ENXIO: i32 = 6;

/// glibc strerror(3) strings.
pub fn strerror(e: i32) -> String {
    match e {
        0 => "Success".into(),
        EPERM => "Operation not permitted".into(),
        ENOENT => "No such file or directory".into(),
        EIO => "Input/output error".into(),
        ENXIO => "No such device or address".into(),
        ENOEXEC => "Exec format error".into(),
        EAGAIN => "Resource temporarily unavailable".into(),
        ENOMEM => "Cannot allocate memory".into(),
        EACCES => "Permission denied".into(),
        EBUSY => "Device or resource busy".into(),
        EEXIST => "File exists".into(),
        ENODEV => "No such device".into(),
        ENOTDIR => "Not a directory".into(),
        EISDIR => "Is a directory".into(),
        EINVAL => "Invalid argument".into(),
        ENOSPC => "No space left on device".into(),
        ERANGE => "Numerical result out of range".into(),
        ENOTEMPTY => "Directory not empty".into(),
        ENOTSUP => "Operation not supported".into(),
        ENOBUFS => "No buffer space available".into(),
        n => format!("Unknown error {}", n),
    }
}

/// Map a std::io::Error to a Linux errno.
pub fn io_errno(e: &io::Error) -> i32 {
    use io::ErrorKind::*;
    match e.kind() {
        NotFound => ENOENT,
        PermissionDenied => EACCES,
        AlreadyExists => EEXIST,
        DirectoryNotEmpty => ENOTEMPTY,
        NotADirectory => ENOTDIR,
        IsADirectory => EISDIR,
        ResourceBusy => EBUSY,
        InvalidInput => EINVAL,
        OutOfMemory => ENOMEM,
        StorageFull => ENOSPC,
        _ => {
            // Windows: ERROR_DIR_NOT_EMPTY (145) => ENOTEMPTY
            match e.raw_os_error() {
                Some(145) => ENOTEMPTY,
                Some(32) | Some(33) => EBUSY,
                _ => EIO,
            }
        }
    }
}

// ---------------------------------------------------------------------------
// constants (include/xbps.h.in)
// ---------------------------------------------------------------------------
pub const XBPS_VERSION: &str = "0.60.5";
pub const XBPS_API_VERSION: &str = "20250629";
pub const XBPS_GIT: &str = "b834536";
pub fn xbps_relver() -> String {
    format!("XBPS: {} API: {} GIT: {}", XBPS_VERSION, XBPS_API_VERSION, XBPS_GIT)
}
pub const XBPS_META_PATH: &str = "var/db/xbps";
pub const XBPS_CACHE_PATH: &str = "var/cache/xbps";
pub const XBPS_PKGDB: &str = "pkgdb-0.38.plist";
pub const XBPS_SYSCONF_PATH: &str = "etc/xbps.d";
pub const XBPS_SYSDEFCONF_PATH: &str = "usr/share/xbps.d";

pub const XBPS_FLAG_VERBOSE: u32 = 0x00000001;
pub const XBPS_FLAG_FORCE_CONFIGURE: u32 = 0x00000002;
pub const XBPS_FLAG_FORCE_REMOVE_FILES: u32 = 0x00000004;
pub const XBPS_FLAG_DEBUG: u32 = 0x00000008;
pub const XBPS_FLAG_INSTALL_AUTO: u32 = 0x00000010;
pub const XBPS_FLAG_INSTALL_REPRO: u32 = 0x00000020;
pub const XBPS_FLAG_FORCE_UNPACK: u32 = 0x00000040;
pub const XBPS_FLAG_DISABLE_SYSLOG: u32 = 0x00000080;
pub const XBPS_FLAG_BESTMATCH: u32 = 0x00000100;
pub const XBPS_FLAG_IGNORE_CONF_REPOS: u32 = 0x00000200;
pub const XBPS_FLAG_REPOS_MEMSYNC: u32 = 0x00000400;
pub const XBPS_FLAG_FORCE_REMOVE_REVDEPS: u32 = 0x00000800;
pub const XBPS_FLAG_UNPACK_ONLY: u32 = 0x00001000;
pub const XBPS_FLAG_DOWNLOAD_ONLY: u32 = 0x00002000;
pub const XBPS_FLAG_IGNORE_FILE_CONFLICTS: u32 = 0x00004000;
pub const XBPS_FLAG_KEEP_CONFIG: u32 = 0x00010000;

/// xbps_trans_type_t
pub const XBPS_TRANS_UNKNOWN: u8 = 0;
pub const XBPS_TRANS_INSTALL: u8 = 1;
pub const XBPS_TRANS_REINSTALL: u8 = 2;
pub const XBPS_TRANS_UPDATE: u8 = 3;
pub const XBPS_TRANS_CONFIGURE: u8 = 4;
pub const XBPS_TRANS_REMOVE: u8 = 5;
pub const XBPS_TRANS_HOLD: u8 = 6;
pub const XBPS_TRANS_DOWNLOAD: u8 = 7;

/// xbps_state_t (subset used by the removal path)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    TransAddPkg,
    TransFiles,
    TransRun,
    TransFail,
    Files,
    FilesFail,
    Remove,
    RemoveFile,
    RemoveFileObsolete,
    RemoveDone,
    RemoveFail,
    RemoveFileFail,
    RemoveFileHashFail,
    RemoveFileObsoleteFail,
    AltGroupAdded,
    AltGroupRemoved,
    AltGroupSwitched,
    AltGroupLinkAdded,
    AltGroupLinkRemoved,
}

pub struct StateCbData<'a> {
    pub state: State,
    pub err: i32,
    pub arg: Option<&'a str>,
    pub desc: Option<&'a str>,
    pub flags: u32,
    pub rootdir: &'a str,
}

pub type StateCb = fn(&StateCbData) -> i32;

// ---------------------------------------------------------------------------
// logging (lib/log.c)
// ---------------------------------------------------------------------------
pub fn error_printf(msg: &str) {
    eprint!("ERROR: {}", msg);
}
pub fn warn_printf(msg: &str) {
    eprint!("WARNING: {}", msg);
}

// ---------------------------------------------------------------------------
// plist helpers
// ---------------------------------------------------------------------------
pub fn dget_str<'a>(d: &'a Dictionary, k: &str) -> Option<&'a str> {
    d.get(k).and_then(|v| v.as_string())
}
pub fn dget_bool(d: &Dictionary, k: &str) -> bool {
    d.get(k).and_then(|v| v.as_boolean()).unwrap_or(false)
}
pub fn dget_u64(d: &Dictionary, k: &str) -> u64 {
    d.get(k)
        .and_then(|v| v.as_unsigned_integer().or_else(|| v.as_signed_integer().map(|x| x as u64)))
        .unwrap_or(0)
}
pub fn dget_strarray(d: &Dictionary, k: &str) -> Vec<String> {
    match d.get(k).and_then(|v| v.as_array()) {
        Some(a) => a.iter().filter_map(|v| v.as_string().map(String::from)).collect(),
        None => Vec::new(),
    }
}
pub fn pkg_type(d: &Dictionary) -> u8 {
    dget_u64(d, "transaction") as u8
}
pub fn pkg_type_set(d: &mut Dictionary, t: u8) {
    d.insert("transaction".into(), Value::Integer((t as u64).into()));
}

// ---------------------------------------------------------------------------
// pkgver / pattern utilities (lib/util.c, lib/dewey.c, lib/plist_match.c)
// ---------------------------------------------------------------------------

/// xbps_pkg_version(): returns "<version>_<revision>" part of a pkgver.
pub fn pkg_version(pkgver: &str) -> Option<&str> {
    let dash = pkgver.rfind('-')?;
    let ver = &pkgver[dash + 1..];
    let us = ver.rfind('_')?;
    let rev = &ver[us + 1..];
    if rev.is_empty() || !rev.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if ver.is_empty() || ver.starts_with('_') {
        return None;
    }
    if ver.contains(|c| c == '<' || c == '>' || c == '*' || c == '?' || c == '[') {
        return None;
    }
    Some(ver)
}

/// xbps_pkg_name(): returns pkgname part of a pkgver.
pub fn pkg_name(pkgver: &str) -> Option<&str> {
    pkg_version(pkgver)?;
    let dash = pkgver.rfind('-')?;
    if dash == 0 {
        return None;
    }
    Some(&pkgver[..dash])
}

/// xbps_pkgpattern_name()
pub fn pkgpattern_name(pattern: &str) -> Option<&str> {
    let idx = pattern.find(|c| c == '<' || c == '>' || c == '*' || c == '?' || c == '[')?;
    let mut end = idx;
    if end > 0 && pattern.as_bytes()[end - 1] == b'-' {
        end -= 1;
    }
    if end == 0 {
        return None;
    }
    Some(&pattern[..end])
}

fn ver_tokens(s: &str) -> Vec<i64> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_digit() {
            let mut n: i64 = 0;
            while i < b.len() && b[i].is_ascii_digit() {
                n = n.saturating_mul(10).saturating_add((b[i] - b'0') as i64);
                i += 1;
            }
            out.push(n);
        } else if c.is_ascii_alphabetic() {
            let rest = &s[i..];
            let mods: [(&str, i64); 5] =
                [("alpha", -3), ("beta", -2), ("pre", -1), ("rc", -1), ("pl", 0)];
            let mut matched = false;
            for (w, v) in mods.iter() {
                if rest.len() >= w.len() && rest[..w.len()].eq_ignore_ascii_case(w) {
                    out.push(*v);
                    i += w.len();
                    matched = true;
                    break;
                }
            }
            if !matched {
                // dewey: a letter is treated as ".N" where a=1
                out.push(0);
                out.push((c.to_ascii_lowercase() - b'a') as i64 + 1);
                i += 1;
            }
        } else {
            i += 1; // '.', '+', etc. are separators
        }
    }
    out
}

fn cmp_tokens(a: &[i64], b: &[i64]) -> i32 {
    let n = a.len().max(b.len());
    for k in 0..n {
        let x = *a.get(k).unwrap_or(&0);
        let y = *b.get(k).unwrap_or(&0);
        if x != y {
            return if x > y { 1 } else { -1 };
        }
    }
    0
}

/// xbps_cmpver(): -1, 0, 1. Version may carry a "_<revision>".
pub fn cmpver(a: &str, b: &str) -> i32 {
    fn split(v: &str) -> (&str, i64) {
        match v.rfind('_') {
            Some(i) if v[i + 1..].bytes().all(|c| c.is_ascii_digit()) && i + 1 < v.len() => {
                (&v[..i], v[i + 1..].parse().unwrap_or(0))
            }
            _ => (v, 0),
        }
    }
    let (va, ra) = split(a);
    let (vb, rb) = split(b);
    let r = cmp_tokens(&ver_tokens(va), &ver_tokens(vb));
    if r != 0 {
        return r;
    }
    if ra != rb {
        return if ra > rb { 1 } else { -1 };
    }
    0
}

fn glob_match(p: &[u8], t: &[u8]) -> bool {
    if p.is_empty() {
        return t.is_empty();
    }
    match p[0] {
        b'*' => glob_match(&p[1..], t) || (!t.is_empty() && glob_match(p, &t[1..])),
        b'?' => !t.is_empty() && glob_match(&p[1..], &t[1..]),
        c => !t.is_empty() && t[0] == c && glob_match(&p[1..], &t[1..]),
    }
}

/// xbps_pkgpattern_match(): 1 match, 0 no match.
pub fn pkgpattern_match(pkgver: &str, pattern: &str) -> bool {
    if pkgver == pattern {
        return true;
    }
    let opidx = match pattern.find(|c| c == '<' || c == '>') {
        Some(i) => i,
        None => {
            if pattern.contains(|c| c == '*' || c == '?' || c == '[') {
                return glob_match(pattern.as_bytes(), pkgver.as_bytes());
            }
            return false;
        }
    };
    let pname = &pattern[..opidx];
    let name = match pkg_name(pkgver) {
        Some(n) => n,
        None => return false,
    };
    if pname != name {
        return false;
    }
    let ver = pkg_version(pkgver).unwrap_or("");
    // one or two constraints: e.g. ">=1.0_1" or ">=1.0<2.0"
    let mut rest = &pattern[opidx..];
    while !rest.is_empty() {
        let (op, r) = if let Some(r) = rest.strip_prefix(">=") {
            (">=", r)
        } else if let Some(r) = rest.strip_prefix("<=") {
            ("<=", r)
        } else if let Some(r) = rest.strip_prefix('>') {
            (">", r)
        } else if let Some(r) = rest.strip_prefix('<') {
            ("<", r)
        } else {
            return false;
        };
        let end = r.find(|c| c == '<' || c == '>').unwrap_or(r.len());
        let pv = &r[..end];
        rest = &r[end..];
        let c = cmpver(ver, pv);
        let ok = match op {
            ">=" => c >= 0,
            "<=" => c <= 0,
            ">" => c > 0,
            "<" => c < 0,
            _ => false,
        };
        if !ok {
            return false;
        }
    }
    true
}

/// Resolve a dependency string (pattern or pkgver or bare name) to a pkgname.
pub fn dep_name(dep: &str) -> &str {
    pkgpattern_name(dep).or_else(|| pkg_name(dep)).unwrap_or(dep)
}

/// xbps_find_pkg_in_array(): by pkgver, pattern or pkgname; ttype 0 = any.
pub fn find_pkg_in_array<'a>(arr: &'a [Dictionary], s: &str, ttype: u8) -> Option<usize> {
    for (i, d) in arr.iter().enumerate() {
        if ttype != 0 && pkg_type(d) != ttype {
            continue;
        }
        let pkgver = dget_str(d, "pkgver").unwrap_or("");
        let matched = if pkg_version(s).is_some() {
            pkgver == s
        } else if pkgpattern_name(s).is_some() {
            pkgpattern_match(pkgver, s)
        } else {
            dget_str(d, "pkgname").or_else(|| pkg_name(pkgver)) == Some(s)
        };
        if matched {
            return Some(i);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// hashing / humanize
// ---------------------------------------------------------------------------
pub fn file_sha256(path: &Path) -> io::Result<String> {
    use sha2::{Digest, Sha256};
    let mut f = File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

/// xbps_file_sha256_check(): 0 match, ERANGE mismatch, errno otherwise.
pub fn file_sha256_check(path: &Path, sha256: &str) -> i32 {
    match file_sha256(path) {
        Ok(h) => {
            if h.eq_ignore_ascii_case(sha256) {
                0
            } else {
                ERANGE
            }
        }
        Err(e) => io_errno(&e),
    }
}

/// xbps_humanize_number(): humanize_number(buf, 7, bytes, "B",
/// HN_AUTOSCALE, HN_DECIMAL|HN_NOSPACE)
pub fn humanize_number(bytes: i64) -> String {
    let prefixes = ["", "K", "M", "G", "T", "P", "E"];
    let len: i64 = 7;
    let (sign, mut b, baselen): (i64, i64, i64) = if bytes < 0 {
        (-1, bytes.saturating_mul(-100), 3)
    } else {
        (1, bytes.saturating_mul(100), 2)
    };
    let baselen = baselen + 1; // suffix "B"
    let mut max: i64 = 100;
    let mut i = len - baselen;
    while i > 0 {
        max *= 10;
        i -= 1;
    }
    let mut sc = 0usize;
    while b >= max - 50 && sc < 7 {
        b /= 1024;
        sc += 1;
    }
    if b < 995 && sc > 0 {
        let bb = (b + 5) / 10;
        format!("{}.{}{}B", sign * (bb / 10), bb % 10, prefixes[sc])
    } else {
        format!("{}{}B", sign * ((b + 50) / 100), prefixes[sc.min(6)])
    }
}

// ---------------------------------------------------------------------------
// handle
// ---------------------------------------------------------------------------
#[derive(Default)]
pub struct Trans {
    pub packages: Vec<Dictionary>,
    pub missing_deps: Option<Vec<String>>,
    pub missing_shlibs: Option<Vec<String>>,
    pub conflicts: Option<Vec<String>>,
    pub obsolete_files: Option<BTreeMap<String, Vec<String>>>,
    pub total_download_pkgs: u32,
    pub total_install_pkgs: u32,
    pub total_update_pkgs: u32,
    pub total_configure_pkgs: u32,
    pub total_remove_pkgs: u32,
    pub total_hold_pkgs: u32,
    pub total_download_size: u64,
    pub total_installed_size: u64,
    pub total_removed_size: u64,
    pub disk_free_size: u64,
}

pub struct Handle {
    pub rootdir: String,
    pub metadir: String,
    pub cachedir: String,
    pub confdir: String,
    pub native_arch: String,
    pub target_arch: Option<String>,
    pub flags: u32,
    pub state_cb: Option<StateCb>,
    pub transd: Option<Trans>,
    pkgdb: Option<BTreeMap<String, Value>>,
    pkgdb_rv: i32,
    pkgdb_revdeps: Option<BTreeMap<String, Vec<String>>>,
    lock: Option<File>,
    ignored_pkgs: Vec<String>,
    preserved_files: Vec<String>,
}

/// xbps_sanitize_path(): collapse repeated slashes.
fn sanitize_path(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    for c in src.chars() {
        if c == '/' && out.ends_with('/') {
            continue;
        }
        out.push(c);
    }
    out
}

/// xbps_symlink_target() (lib/util.c): read the symlink at `path` (rootdir
/// included) and return its target in the same form xbps-create stores it,
/// i.e. absolute and relative to rootdir when `tgt` is absolute.
fn symlink_target(rootdir: &str, path: &str, tgt: &str) -> std::io::Result<String> {
    let lnk = fs::read_link(path)?.to_string_lossy().into_owned();
    if !tgt.starts_with('/') {
        // stored target is relative: compare as is
        return Ok(lnk);
    }
    let root_real = fs::canonicalize(rootdir)?.to_string_lossy().into_owned();
    let strip_root = |p: &str| -> String {
        if root_real == "/" {
            p.to_string()
        } else {
            p.strip_prefix(root_real.as_str())
                .or_else(|| p.strip_prefix(rootdir.trim_end_matches('/')))
                .unwrap_or(p)
                .to_string()
        }
    };
    if lnk.contains("./") {
        // relative references: resolve on disk
        return Ok(match fs::canonicalize(path) {
            Ok(p) => sanitize_path(&strip_root(&p.to_string_lossy())),
            Err(_) => tgt.to_string(), // dangling symlink, use target
        });
    }
    if !lnk.starts_with('/') {
        let dname = Path::new(path).parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
        return Ok(sanitize_path(&format!("{}/{}", strip_root(&dname), lnk)));
    }
    Ok(lnk)
}

fn join(base: &str, rel: &str) -> String {
    let rel = rel.trim_start_matches('/');
    if base.ends_with('/') || base.ends_with('\\') {
        format!("{}{}", base, rel)
    } else {
        format!("{}/{}", base, rel)
    }
}

fn is_abs(p: &str) -> bool {
    Path::new(p).is_absolute() || p.starts_with('/')
}

impl Handle {
    pub fn new() -> Self {
        Handle {
            rootdir: String::new(),
            metadir: String::new(),
            cachedir: String::new(),
            confdir: String::new(),
            native_arch: String::new(),
            target_arch: None,
            flags: 0,
            state_cb: None,
            transd: None,
            pkgdb: None,
            pkgdb_rv: 0,
            pkgdb_revdeps: None,
            lock: None,
            ignored_pkgs: Vec::new(),
            preserved_files: Vec::new(),
        }
    }

    pub fn dbg(&self, msg: &str) {
        if self.flags & XBPS_FLAG_DEBUG != 0 {
            eprint!("[DEBUG] {}", msg);
        }
    }

    pub fn set_cb_state(&self, state: State, err: i32, arg: Option<&str>, desc: Option<String>) {
        if let Some(cb) = self.state_cb {
            let d = StateCbData {
                state,
                err,
                arg,
                desc: desc.as_deref(),
                flags: self.flags,
                rootdir: &self.rootdir,
            };
            cb(&d);
        }
    }

    /// xbps_init() (lib/initend.c), restricted to what xbps-remove uses.
    pub fn init(&mut self) -> i32 {
        if self.flags & XBPS_FLAG_DEBUG != 0 {
            // xbps_debug_level = 1
        }
        if self.rootdir.is_empty() {
            self.rootdir = "/".into();
        } else if !is_abs(&self.rootdir) {
            match std::env::current_dir() {
                Ok(cwd) => self.rootdir = cwd.join(&self.rootdir).to_string_lossy().replace('\\', "/"),
                Err(e) => return io_errno(&e),
            }
        }
        // xbps_path_clean
        while self.rootdir.len() > 1 && (self.rootdir.ends_with('/') || self.rootdir.ends_with('\\')) {
            self.rootdir.pop();
        }
        if self.confdir.is_empty() {
            self.confdir = join(&self.rootdir, XBPS_SYSCONF_PATH);
        } else if !is_abs(&self.confdir) {
            self.confdir = join(&self.rootdir, &self.confdir.clone());
        }
        // parse config files (subset: architecture, cachedir, syslog,
        // ignorepkg, preserve, keepconf)
        let mut conf_cachedir: Option<String> = None;
        for dir in [self.confdir.clone(), join(&self.rootdir, XBPS_SYSDEFCONF_PATH)] {
            let mut files: Vec<PathBuf> = match fs::read_dir(&dir) {
                Ok(rd) => rd
                    .filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| p.extension().map(|x| x == "conf").unwrap_or(false))
                    .collect(),
                Err(_) => Vec::new(),
            };
            files.sort();
            for f in files {
                let Ok(s) = fs::read_to_string(&f) else { continue };
                for line in s.lines() {
                    let line = line.split('#').next().unwrap_or("").trim();
                    let Some((k, v)) = line.split_once('=') else { continue };
                    let (k, v) = (k.trim(), v.trim());
                    match k {
                        "architecture" => self.native_arch = v.into(),
                        "cachedir" => conf_cachedir = Some(v.into()),
                        "syslog" => {
                            if v.eq_ignore_ascii_case("false") {
                                self.flags |= XBPS_FLAG_DISABLE_SYSLOG;
                            }
                        }
                        "ignorepkg" => self.ignored_pkgs.push(v.into()),
                        "preserve" => self.preserved_files.push(v.into()),
                        "keepconf" => {
                            if v.eq_ignore_ascii_case("true") {
                                self.flags |= XBPS_FLAG_KEEP_CONFIG;
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        if self.cachedir.is_empty() {
            self.cachedir = conf_cachedir.unwrap_or_else(|| XBPS_CACHE_PATH.into());
        }
        if !is_abs(&self.cachedir) || self.cachedir.starts_with('/') {
            // relative (or "/"-rooted) cachedir is relative to rootdir
            self.cachedir = join(&self.rootdir, &self.cachedir.clone());
        }
        self.metadir = join(&self.rootdir, XBPS_META_PATH);
        if self.native_arch.is_empty() {
            self.native_arch = std::env::var("XBPS_ARCH").unwrap_or_else(|_| {
                match std::env::consts::ARCH {
                    "x86" => "i686".into(),
                    a => a.into(),
                }
            });
        }
        self.target_arch = std::env::var("XBPS_TARGET_ARCH").ok().filter(|s| !s.is_empty());

        self.dbg(&format!("{}\n", xbps_relver()));
        self.dbg(&format!("rootdir={}\n", self.rootdir));
        self.dbg(&format!("metadir={}\n", self.metadir));
        self.dbg(&format!("cachedir={}\n", self.cachedir));
        self.dbg(&format!("confdir={}\n", self.confdir));
        self.dbg(&format!(
            "syslog={}\n",
            if self.flags & XBPS_FLAG_DISABLE_SYSLOG != 0 { "false" } else { "true" }
        ));
        self.dbg(&format!("Architecture: {}\n", self.native_arch));
        self.dbg(&format!(
            "Target Architecture: {}\n",
            self.target_arch.as_deref().unwrap_or("(null)")
        ));
        0
    }

    pub fn end(&mut self) {
        self.lock = None;
    }

    pub fn pkgdb_plist(&self) -> String {
        join(&self.metadir, XBPS_PKGDB)
    }

    /// xbps_pkgdb_init(): load pkgdb and map "pkgname" into each pkg dict.
    pub fn pkgdb_init(&mut self) -> i32 {
        if self.pkgdb.is_some() {
            return 0;
        }
        if self.pkgdb_rv != 0 {
            return self.pkgdb_rv;
        }
        let path = self.pkgdb_plist();
        match Value::from_file(&path) {
            Ok(Value::Dictionary(d)) => {
                let mut m = BTreeMap::new();
                for (k, mut v) in d.into_iter() {
                    if let Value::Dictionary(ref mut pd) = v {
                        if !k.starts_with("_XBPS_") && dget_str(pd, "pkgver").is_some() {
                            pd.insert("pkgname".into(), Value::String(k.clone()));
                        }
                    }
                    m.insert(k, v);
                }
                self.pkgdb = Some(m);
                self.dbg(&format!("pkgdb loaded: {}\n", path));
                0
            }
            Ok(_) => {
                self.pkgdb_rv = EINVAL;
                error_printf(&format!("cannot access to pkgdb: {}\n", strerror(EINVAL)));
                EINVAL
            }
            Err(e) => {
                let rv = e.as_io().map(io_errno).unwrap_or(EINVAL);
                if rv != ENOENT {
                    error_printf(&format!("cannot access to pkgdb: {}\n", strerror(rv)));
                }
                self.pkgdb_rv = rv;
                self.dbg(&format!("[pkgdb] cannot internalize pkgdb dictionary: {}\n", strerror(rv)));
                rv
            }
        }
    }

    /// Iterate pkgdb (sorted keys, like proplib).
    pub fn pkgdb_pkgs(&mut self) -> Vec<(String, Dictionary)> {
        if self.pkgdb_init() != 0 {
            return Vec::new();
        }
        self.pkgdb
            .as_ref()
            .unwrap()
            .iter()
            .filter_map(|(k, v)| v.as_dictionary().map(|d| (k.clone(), d.clone())))
            .collect()
    }

    /// xbps_pkgdb_get_pkg(): by pkgname, pkgver or pattern.
    pub fn pkgdb_get_pkg(&mut self, pkg: &str) -> Option<Dictionary> {
        if self.pkgdb_init() != 0 {
            return None;
        }
        let db = self.pkgdb.as_ref().unwrap();
        let get = |n: &str| db.get(n).and_then(|v| v.as_dictionary()).cloned();
        if pkg_version(pkg).is_some() {
            let n = pkg_name(pkg)?;
            let d = get(n)?;
            if dget_str(&d, "pkgver") == Some(pkg) {
                return Some(d);
            }
            return None;
        }
        if let Some(n) = pkgpattern_name(pkg) {
            let d = get(n)?;
            if pkgpattern_match(dget_str(&d, "pkgver").unwrap_or(""), pkg) {
                return Some(d);
            }
            return None;
        }
        get(pkg)
    }

    /// generate_full_revdeps_tree() + xbps_pkgdb_get_pkg_revdeps()
    pub fn pkgdb_get_pkg_revdeps(&mut self, pkg: &str) -> Vec<String> {
        let pkgver = match self.pkgdb_get_pkg(pkg) {
            Some(d) => dget_str(&d, "pkgver").unwrap_or("").to_string(),
            None => return Vec::new(),
        };
        if self.pkgdb_revdeps.is_none() {
            let mut tree: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for (_k, d) in self.pkgdb_pkgs() {
                let rundeps = dget_strarray(&d, "run_depends");
                let pv = dget_str(&d, "pkgver").unwrap_or("").to_string();
                for dep in rundeps {
                    let n = dep_name(&dep).to_string();
                    let e = tree.entry(n).or_default();
                    if !e.contains(&pv) {
                        e.push(pv.clone());
                    }
                }
            }
            self.pkgdb_revdeps = Some(tree);
        }
        let name = match pkg_name(&pkgver) {
            Some(n) => n.to_string(),
            None => return Vec::new(),
        };
        self.pkgdb_revdeps.as_ref().unwrap().get(&name).cloned().unwrap_or_default()
    }

    /// Resolve a run_depends entry to an installed pkg (real or virtual).
    fn resolve_installed_dep(&mut self, dep: &str) -> Option<Dictionary> {
        let name = dep_name(dep).to_string();
        if let Some(d) = self.pkgdb_get_pkg(&name) {
            return Some(d);
        }
        // virtual package: search "provides"
        for (_k, d) in self.pkgdb_pkgs() {
            for p in dget_strarray(&d, "provides") {
                if dep_name(&p) == name {
                    return Some(d);
                }
            }
        }
        None
    }

    /// xbps_pkgdb_get_pkg_fulldeptree(): all (recursive) run deps, deps first.
    pub fn pkgdb_get_pkg_fulldeptree(&mut self, pkg: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();
        if let Some(d) = self.pkgdb_get_pkg(pkg) {
            seen.insert(dget_str(&d, "pkgver").unwrap_or("").to_string());
            self.fulldeptree_rec(&d, &mut seen, &mut out);
        }
        out
    }

    fn fulldeptree_rec(&mut self, d: &Dictionary, seen: &mut BTreeSet<String>, out: &mut Vec<String>) {
        for dep in dget_strarray(d, "run_depends") {
            if let Some(dd) = self.resolve_installed_dep(&dep) {
                let pv = dget_str(&dd, "pkgver").unwrap_or("").to_string();
                if seen.insert(pv.clone()) {
                    self.fulldeptree_rec(&dd, seen, out);
                    out.push(pv);
                }
            }
        }
    }

    /// xbps_pkgdb_get_pkg_files(): metadir/.<pkgname>-files.plist
    pub fn pkgdb_get_pkg_files(&self, pkgname: &str) -> Option<Dictionary> {
        let p = join(&self.metadir, &format!(".{}-files.plist", pkgname));
        match Value::from_file(&p) {
            Ok(Value::Dictionary(d)) => Some(d),
            _ => None,
        }
    }

    pub fn pkg_is_ignored(&self, pkgver: &str) -> bool {
        let name = pkg_name(pkgver).unwrap_or(pkgver);
        self.ignored_pkgs.iter().any(|i| i == name || pkgpattern_match(pkgver, i))
    }

    /// xbps_pkgdb_lock()
    pub fn pkgdb_lock(&mut self) -> i32 {
        use fs2::FileExt;
        let path = join(&self.metadir, "lock");
        if let Err(e) = fs::create_dir_all(&self.metadir) {
            let rv = io_errno(&e);
            error_printf(&format!("failed to create metadir: {}: {}\n", self.metadir, strerror(rv)));
            return -rv;
        }
        let f = match fs::OpenOptions::new().create(true).write(true).open(&path) {
            Ok(f) => f,
            Err(e) => {
                let rv = io_errno(&e);
                error_printf(&format!("failed to lock package database: {}\n", strerror(rv)));
                return -rv;
            }
        };
        if f.try_lock_exclusive().is_err() {
            warn_printf("package database locked, waiting...\n");
            if let Err(e) = f.lock_exclusive() {
                let rv = io_errno(&e);
                error_printf(&format!("failed to lock file: {}: {}\n", path, strerror(rv)));
                return -rv;
            }
        }
        self.lock = Some(f);
        0
    }

    /// xbps_pkgdb_update(xhp, flush=true, update=...)
    pub fn pkgdb_flush(&mut self) -> i32 {
        let Some(db) = self.pkgdb.as_ref() else { return 0 };
        let mut d = Dictionary::new();
        for (k, v) in db.iter() {
            d.insert(k.clone(), v.clone());
        }
        let newv = Value::Dictionary(d);
        let path = self.pkgdb_plist();
        if let Ok(old) = Value::from_file(&path) {
            if old == newv {
                return 0;
            }
        }
        let tmp = format!("{}.tmp", path);
        if let Err(e) = newv.to_file_xml(&tmp) {
            return e.as_io().map(io_errno).unwrap_or(EIO);
        }
        if let Err(e) = fs::rename(&tmp, &path) {
            return io_errno(&e);
        }
        0
    }

    // -----------------------------------------------------------------------
    // transactions
    // -----------------------------------------------------------------------
    pub fn transaction_init(&mut self) -> i32 {
        if self.transd.is_some() {
            return 0;
        }
        self.transd = Some(Trans {
            missing_deps: Some(Vec::new()),
            missing_shlibs: Some(Vec::new()),
            conflicts: Some(Vec::new()),
            obsolete_files: Some(BTreeMap::new()),
            ..Default::default()
        });
        0
    }

    /// xbps_transaction_store()
    fn transaction_store(&mut self, pkgrd: &Dictionary, autoinst: bool) -> bool {
        let Some(pkgver) = dget_str(pkgrd, "pkgver").map(String::from) else { return false };
        let Some(pkgname) = dget_str(pkgrd, "pkgname").map(String::from) else { return false };
        let pkgs = &mut self.transd.as_mut().unwrap().packages;
        if let Some(i) = find_pkg_in_array(pkgs, &pkgname, 0) {
            let cur = dget_str(&pkgs[i], "pkgver").unwrap_or("").to_string();
            let rv = cmpver(&pkgver, &cur);
            if rv == 0 || rv == -1 {
                return true;
            }
            pkgs.remove(i);
            self.dbg(&format!("[trans] replaced {} with {}\n", cur, pkgver));
        }
        let mut pkgd = pkgrd.clone();
        if autoinst {
            pkgd.insert("automatic-install".into(), Value::Boolean(true));
        }
        let mut replaces: Vec<Value> = match pkgd.get("replaces").and_then(|v| v.as_array()) {
            Some(a) => a.clone(),
            None => Vec::new(),
        };
        replaces.push(Value::String(format!("{}>=0", pkgname)));
        pkgd.insert("replaces".into(), Value::Array(replaces));
        let repo = dget_str(&pkgd, "repository").unwrap_or("(null)").to_string();
        self.transd.as_mut().unwrap().packages.push(pkgd);
        self.set_cb_state(
            State::TransAddPkg,
            0,
            Some(&pkgver),
            Some(format!("Found {} in repository {}", pkgver, repo)),
        );
        self.dbg(&format!(
            "[trans] `{}' stored{} ({})\n",
            pkgver,
            if autoinst { " as automatic install" } else { "" },
            repo
        ));
        true
    }

    /// xbps_find_pkg_orphans()
    pub fn find_pkg_orphans(&mut self, orphans_user: Option<&[String]>) -> Option<Vec<Dictionary>> {
        if self.pkgdb_init() != 0 {
            return None;
        }
        let mut array: Vec<Dictionary> = Vec::new();
        let Some(user) = orphans_user else {
            // automatic mode (xbps-query -O, xbps-remove -o)
            let all = self.pkgdb_pkgs();
            loop {
                let mut added = false;
                for (_k, pkgd) in all.iter() {
                    let Some(pkgver) = dget_str(pkgd, "pkgver") else { continue };
                    self.dbg(&format!(" xbps_find_pkg_orphans checking {}\n", pkgver));
                    if !dget_bool(pkgd, "automatic-install") {
                        self.dbg(&format!(" {} skipped (!automatic)\n", pkgver));
                        continue;
                    }
                    if find_pkg_in_array(&array, pkgver, 0).is_some() {
                        self.dbg(&format!(" {} orphan (queued)\n", pkgver));
                        continue;
                    }
                    let revdeps = self.pkgdb_get_pkg_revdeps(pkgver);
                    if revdeps.is_empty() {
                        added = true;
                        array.push(pkgd.clone());
                        self.dbg(&format!(" {} orphan (automatic and !revdeps)\n", pkgver));
                        continue;
                    }
                    let cnt = revdeps
                        .iter()
                        .filter(|r| find_pkg_in_array(&array, r, 0).is_some())
                        .count();
                    if cnt == revdeps.len() {
                        added = true;
                        array.push(pkgd.clone());
                        self.dbg(&format!(" {} orphan (automatic and all revdeps)\n", pkgver));
                    }
                }
                self.dbg(&format!(
                    "orphans pkgdb iter: added {}\n",
                    if added { "true" } else { "false" }
                ));
                if !added {
                    break;
                }
            }
            return Some(array);
        };

        // Recursive removal mode (xbps-remove -R).
        for p in user {
            if let Some(d) = self.pkgdb_get_pkg(p) {
                array.push(d);
            }
        }
        let mut i = 0;
        while i < array.len() {
            let pkgver = dget_str(&array[i], "pkgver").unwrap_or("").to_string();
            let rdeps = self.pkgdb_get_pkg_fulldeptree(&pkgver);
            i += 1;
            if rdeps.is_empty() {
                continue;
            }
            self.dbg(&format!(" processing rdeps for {}\n", pkgver));
            for deppkgver in rdeps {
                if find_pkg_in_array(&array, &deppkgver, 0).is_some() {
                    self.dbg(&format!(" rdep {} already queued\n", deppkgver));
                    continue;
                }
                let Some(deppkgd) = self.pkgdb_get_pkg(&deppkgver) else { continue };
                if !dget_bool(&deppkgd, "automatic-install") {
                    self.dbg(&format!(" rdep {} skipped (!automatic)\n", deppkgver));
                    continue;
                }
                let reqby = self.pkgdb_get_pkg_revdeps(&deppkgver);
                let mut cnt = 0;
                for r in reqby.iter() {
                    self.dbg(&format!(" {} processing revdep {}\n", pkgver, r));
                    if find_pkg_in_array(&array, r, 0).is_some() {
                        cnt += 1;
                    }
                }
                if cnt == reqby.len() {
                    array.push(deppkgd);
                    self.dbg(&format!(" added {} orphan\n", deppkgver));
                }
            }
        }
        Some(array)
    }

    /// xbps_transaction_remove_pkg()
    pub fn transaction_remove_pkg(&mut self, pkgname: &str, recursive: bool) -> i32 {
        let Some(mut pkgd) = self.pkgdb_get_pkg(pkgname) else { return ENOENT };
        let rv = self.transaction_init();
        if rv != 0 {
            return rv;
        }
        if !recursive {
            pkg_type_set(&mut pkgd, XBPS_TRANS_REMOVE);
            if !self.transaction_store(&pkgd, false) {
                return EINVAL;
            }
            return 0;
        }
        let Some(orphans) = self.find_pkg_orphans(Some(&[pkgname.to_string()])) else {
            return EINVAL;
        };
        for mut o in orphans {
            pkg_type_set(&mut o, XBPS_TRANS_REMOVE);
            if !self.transaction_store(&o, false) {
                return EINVAL;
            }
        }
        0
    }

    /// xbps_transaction_autoremove_pkgs()
    pub fn transaction_autoremove_pkgs(&mut self) -> i32 {
        let orphans = self.find_pkg_orphans(None).unwrap_or_default();
        if orphans.is_empty() {
            return 0;
        }
        let rv = self.transaction_init();
        if rv != 0 {
            return rv;
        }
        for mut o in orphans {
            pkg_type_set(&mut o, XBPS_TRANS_REMOVE);
            if !self.transaction_store(&o, false) {
                return EINVAL;
            }
        }
        0
    }

    /// xbps_transaction_check_revdeps() (removal-relevant semantics)
    fn transaction_check_revdeps(&mut self) -> bool {
        let pkgs = self.transd.as_ref().unwrap().packages.clone();
        let mut mdeps: Vec<String> = Vec::new();
        for obj in pkgs.iter() {
            let ttype = pkg_type(obj);
            if ttype == XBPS_TRANS_HOLD {
                continue;
            }
            let Some(pkgver) = dget_str(obj, "pkgver") else { return false };
            let Some(pkgname) = pkg_name(pkgver) else { return false };
            if ttype == XBPS_TRANS_INSTALL {
                continue;
            }
            let pkgrdeps = self.pkgdb_get_pkg_revdeps(pkgname);
            if pkgrdeps.is_empty() {
                continue;
            }
            if self.pkg_is_ignored(pkgver) {
                continue;
            }
            for curpkgver in pkgrdeps.iter() {
                let Some(rname) = pkg_name(curpkgver) else { return false };
                if let Some(i) = find_pkg_in_array(&pkgs, rname, 0) {
                    if pkg_type(&pkgs[i]) == XBPS_TRANS_REMOVE {
                        continue;
                    }
                }
                if ttype == XBPS_TRANS_REMOVE {
                    if obj.get("replaced").is_some() {
                        continue;
                    }
                    if find_pkg_in_array(&pkgs, rname, XBPS_TRANS_REMOVE).is_some() {
                        continue;
                    }
                    mdeps.push(format!(
                        "{} in transaction breaks installed pkg `{}'",
                        pkgver, curpkgver
                    ));
                    continue;
                }
                // update/install revdep validation is not reachable from
                // xbps-remove (only REMOVE transactions are queued).
            }
        }
        let t = self.transd.as_mut().unwrap();
        t.missing_deps.as_mut().unwrap().extend(mdeps);
        if t.missing_deps.as_ref().map(|m| m.is_empty()).unwrap_or(true) {
            t.missing_deps = None;
        }
        true
    }

    /// xbps_transaction_check_shlibs()
    fn transaction_check_shlibs(&mut self) -> bool {
        let pkgs = self.transd.as_ref().unwrap().packages.clone();
        let mut provided: BTreeSet<String> = BTreeSet::new();
        let mut seen: BTreeSet<String> = BTreeSet::new();
        for pkgd in pkgs.iter() {
            let t = pkg_type(pkgd);
            if t == XBPS_TRANS_HOLD {
                continue;
            }
            let Some(n) = dget_str(pkgd, "pkgname") else {
                error_printf("invalid package: missing `pkgname` property\n");
                return false;
            };
            seen.insert(n.to_string());
            if t == XBPS_TRANS_REMOVE {
                continue;
            }
            provided.extend(dget_strarray(pkgd, "shlib-provides"));
        }
        let all = self.pkgdb_pkgs();
        for (k, d) in all.iter() {
            if k.starts_with("_XBPS_") || seen.contains(k) {
                continue;
            }
            provided.extend(dget_strarray(d, "shlib-provides"));
        }
        let mut missing = Vec::new();
        for pkgd in pkgs.iter() {
            let t = pkg_type(pkgd);
            if t == XBPS_TRANS_HOLD || t == XBPS_TRANS_REMOVE {
                continue;
            }
            for s in dget_strarray(pkgd, "shlib-requires") {
                if !provided.contains(&s) {
                    missing.push(format!(
                        "{}: broken, unresolvable shlib `{}'",
                        dget_str(pkgd, "pkgver").unwrap_or(""),
                        s
                    ));
                }
            }
        }
        for (k, d) in all.iter() {
            if k.starts_with("_XBPS_") || seen.contains(k) {
                continue;
            }
            for s in dget_strarray(d, "shlib-requires") {
                if !provided.contains(&s) {
                    missing.push(format!(
                        "{}: broken, unresolvable shlib `{}'",
                        dget_str(d, "pkgver").unwrap_or(""),
                        s
                    ));
                }
            }
        }
        let t = self.transd.as_mut().unwrap();
        t.missing_shlibs = if missing.is_empty() { None } else { Some(missing) };
        true
    }

    /// compute_transaction_stats()
    fn compute_transaction_stats(&mut self) -> i32 {
        let pkgs = self.transd.as_ref().unwrap().packages.clone();
        let (mut inst, mut up, mut cf, mut rm, mut hold) = (0u32, 0u32, 0u32, 0u32, 0u32);
        let (mut instsize, mut rmsize) = (0u64, 0u64);
        for obj in pkgs.iter() {
            let t = pkg_type(obj);
            match t {
                XBPS_TRANS_REMOVE => rm += 1,
                XBPS_TRANS_CONFIGURE => cf += 1,
                XBPS_TRANS_INSTALL | XBPS_TRANS_REINSTALL => inst += 1,
                XBPS_TRANS_UPDATE => up += 1,
                XBPS_TRANS_HOLD => hold += 1,
                _ => {}
            }
            // remote downloads: not reachable for removals.
            if t != XBPS_TRANS_REMOVE && t != XBPS_TRANS_HOLD && t != XBPS_TRANS_CONFIGURE {
                instsize += dget_u64(obj, "installed_size");
            }
            if t == XBPS_TRANS_REMOVE || (t == XBPS_TRANS_UPDATE && !dget_bool(obj, "preserve")) {
                // C passes the *pkgver* to xbps_pkgdb_get_pkg here.
                let pv = dget_str(obj, "pkgver").unwrap_or("").to_string();
                if let Some(m) = self.pkgdb_get_pkg(&pv) {
                    rmsize += dget_u64(&m, "installed_size");
                }
            }
        }
        if instsize > rmsize {
            instsize -= rmsize;
            rmsize = 0;
        } else if rmsize > instsize {
            rmsize -= instsize;
            instsize = 0;
        } else {
            instsize = 0;
            rmsize = 0;
        }
        // statvfs(rootdir) -> f_bavail * f_bsize
        let free = fs2::available_space(&self.rootdir).unwrap_or(0);
        let t = self.transd.as_mut().unwrap();
        t.total_install_pkgs = inst;
        t.total_update_pkgs = up;
        t.total_configure_pkgs = cf;
        t.total_remove_pkgs = rm;
        t.total_hold_pkgs = hold;
        t.total_download_pkgs = 0;
        t.total_installed_size = instsize;
        t.total_download_size = 0;
        t.total_removed_size = rmsize;
        t.disk_free_size = free;
        if instsize > free {
            return ENOSPC;
        }
        0
    }

    /// xbps_transaction_prepare()
    pub fn transaction_prepare(&mut self) -> i32 {
        let rv = self.transaction_init();
        if rv != 0 {
            return rv;
        }
        self.dbg("xbps_transaction_prepare: processing deps\n");
        // Only REMOVE transactions exist here: no deps to collect.
        let pkgs = &self.transd.as_ref().unwrap().packages;
        let all_on_hold = pkgs.iter().all(|p| pkg_type(p) == XBPS_TRANS_HOLD);
        if self.flags & XBPS_FLAG_DOWNLOAD_ONLY == 0 && !all_on_hold {
            self.dbg("xbps_transaction_prepare: checking on hold pkgs\n");
            self.dbg("xbps_transaction_prepare: checking replaces\n");
            self.dbg("xbps_transaction_prepare: checking revdeps\n");
            if !self.transaction_check_revdeps() {
                self.transd = None;
                return EINVAL;
            }
            if self.transd.as_ref().unwrap().missing_deps.is_some() {
                if self.flags & XBPS_FLAG_FORCE_REMOVE_REVDEPS != 0 {
                    self.dbg("[trans] continuing with broken reverse dependencies!");
                } else {
                    return ENODEV;
                }
            }
            self.dbg("xbps_transaction_prepare: checking conflicts\n");
            // conflicts are only raised by packages being installed.
            self.transd.as_mut().unwrap().conflicts = None;
            self.dbg("xbps_transaction_prepare: checking shlibs\n");
            if !self.transaction_check_shlibs() {
                self.transd = None;
                return EINVAL;
            }
            if self.transd.as_ref().unwrap().missing_shlibs.is_some() {
                if self.flags & XBPS_FLAG_FORCE_REMOVE_REVDEPS != 0 {
                    self.dbg("[trans] continuing with unresolved shared libraries!");
                } else {
                    return ENOEXEC;
                }
            }
        }
        self.dbg("xbps_transaction_prepare: computing stats\n");
        self.compute_transaction_stats()
    }

    // -----------------------------------------------------------------------
    // files (lib/transaction_files.c, removal path)
    // -----------------------------------------------------------------------
    fn transaction_files(&mut self) -> i32 {
        #[derive(Clone)]
        struct Item {
            file: String, // "./path"
            ftype: u8,    // 1 file, 2 conffile, 3 link, 4 dir
            pkgname: String,
            pkgver: String,
            index: usize,
            sha256: Option<String>,
            target: Option<String>,
            preserve: bool,
            removepkg: bool,
        }
        const TYPE_FILE: u8 = 1;
        const TYPE_CONFFILE: u8 = 2;
        const TYPE_LINK: u8 = 3;
        const TYPE_DIR: u8 = 4;

        let pkgs = self.transd.as_ref().unwrap().packages.clone();
        let mut items: Vec<Item> = Vec::new();
        let mut idx = 0usize;
        for obj in pkgs.iter() {
            idx += 1;
            let ttype = pkg_type(obj);
            if ttype == XBPS_TRANS_HOLD || ttype == XBPS_TRANS_CONFIGURE {
                continue;
            }
            let Some(pkgver) = dget_str(obj, "pkgver").map(String::from) else { return EINVAL };
            let Some(pkgname) = dget_str(obj, "pkgname").map(String::from) else { return EINVAL };
            let Some(pkgd) = self.pkgdb_get_pkg(&pkgname) else { continue };
            let oldpkgver = dget_str(&pkgd, "pkgver").unwrap_or("").to_string();
            let preserve = dget_bool(obj, "preserve");
            let removepkg = ttype == XBPS_TRANS_REMOVE;
            let Some(filesd) = self.pkgdb_get_pkg_files(&pkgname) else { continue };
            self.set_cb_state(
                State::Files,
                0,
                Some(&oldpkgver),
                Some(format!("{}: collecting files...", oldpkgver)),
            );
            for (key, ft) in [
                ("files", TYPE_FILE),
                ("conf_files", TYPE_CONFFILE),
                ("links", TYPE_LINK),
                ("dirs", TYPE_DIR),
            ] {
                let Some(arr) = filesd.get(key).and_then(|v| v.as_array()) else { continue };
                for fv in arr {
                    let Some(fd) = fv.as_dictionary() else { continue };
                    let Some(file) = dget_str(fd, "file") else { continue };
                    let it = Item {
                        file: format!(".{}", file),
                        ftype: ft,
                        pkgname: pkgname.clone(),
                        pkgver: pkgver.clone(),
                        index: idx,
                        sha256: if ft == TYPE_FILE || ft == TYPE_CONFFILE {
                            dget_str(fd, "sha256").map(String::from)
                        } else {
                            None
                        },
                        target: dget_str(fd, "target").map(String::from),
                        preserve,
                        removepkg,
                    };
                    if let Some(ex) = items.iter_mut().find(|i| i.file == it.file) {
                        // multiple packages removing the same entry: the
                        // last package (highest index) removes it.
                        if it.index < ex.index || ex.preserve {
                            continue;
                        }
                        *ex = it;
                    } else {
                        items.push(it);
                    }
                }
            }
        }
        // pathcmp: longest paths first
        items.sort_by(|a, b| b.file.len().cmp(&a.file.len()));

        // collect_obsoletes()
        let basesymlinks = [
            "/bin", "/sbin", "/usr/sbin", "/lib", "/lib32", "/lib64", "/usr/lib32", "/usr/lib64",
            "/var/run",
        ];
        let mut obsd: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for item in items.iter() {
            if self.preserved_files.iter().any(|p| {
                let f = &item.file[1..];
                f == p || glob_match(p.as_bytes(), f.as_bytes())
            }) {
                self.dbg(&format!(
                    "[obsoletes] {}: file exists on disk and must be preserved: {}\n",
                    item.pkgver, item.file
                ));
                continue;
            }
            if item.preserve {
                self.dbg(&format!("[files] {}: skipping `preserve` {}\n", item.pkgver, item.file));
                continue;
            }
            if basesymlinks.contains(&&item.file[1..]) {
                continue;
            }
            let abs = join(&self.rootdir, &item.file[2..]);
            if let Some(sha) = &item.sha256 {
                match file_sha256_check(Path::new(&abs), sha) {
                    0 => {}
                    ENOENT => continue,
                    ERANGE => {
                        if item.removepkg && self.flags & XBPS_FLAG_FORCE_REMOVE_FILES != 0 {
                            self.dbg(&format!(
                                "[obsoletes] {}: SHA256 mismatch, force remove {}\n",
                                item.pkgname,
                                &item.file[1..]
                            ));
                        } else {
                            self.dbg(&format!(
                                "[obsoletes] {}: SHA256 mismatch, skipping remove {}\n",
                                item.pkgname,
                                &item.file[1..]
                            ));
                            continue;
                        }
                    }
                    _ => {}
                }
            }
            if item.ftype == TYPE_LINK
                && item.removepkg
                && self.flags & XBPS_FLAG_FORCE_REMOVE_FILES == 0
            {
                let tgt = item.target.clone().unwrap_or_default();
                let lnk = match symlink_target(&self.rootdir, &abs, &tgt) {
                    Ok(l) => l,
                    Err(e) => {
                        self.dbg(&format!(
                            "[obsoletes] {} symlink_target: {}\n",
                            &item.file[1..],
                            strerror(io_errno(&e))
                        ));
                        continue;
                    }
                };
                if lnk != tgt {
                    self.dbg(&format!(
                        "[obsoletes] {}: skipping modified symlink (stored `{}' current `{}'): {}\n",
                        item.pkgname,
                        tgt,
                        lnk,
                        &item.file[1..]
                    ));
                    continue;
                }
            }
            self.dbg(&format!("[obsoletes] {}: removes {}\n", item.pkgname, &item.file[1..]));
            obsd.entry(item.pkgname.clone()).or_default().push(item.file.clone());
        }
        self.transd.as_mut().unwrap().obsolete_files = Some(obsd);
        0
    }

    /// xbps_remove_pkg() (lib/package_remove.c)
    fn remove_pkg(&mut self, pkgver: &str, update: bool) -> i32 {
        let pkgname = pkg_name(pkgver).unwrap_or(pkgver).to_string();
        let mut rv;
        'out: {
            let Some(pkgd) = self.pkgdb_get_pkg(&pkgname) else {
                rv = ENOENT;
                self.dbg(&format!("[remove] cannot find {} in pkgdb: {}\n", pkgver, strerror(rv)));
                break 'out;
            };
            let state = dget_str(&pkgd, "state").unwrap_or("installed").to_string();
            self.dbg(&format!("attempting to remove {} state {}\n", pkgver, state));
            if !update {
                self.set_cb_state(State::Remove, 0, Some(pkgver), None);
            }
            if !Path::new(&self.rootdir).is_dir() {
                rv = ENOENT;
                self.set_cb_state(
                    State::RemoveFail,
                    rv,
                    Some(pkgver),
                    Some(format!(
                        "{}: [remove] failed to chdir to rootdir `{}': {}",
                        pkgver,
                        self.rootdir,
                        strerror(rv)
                    )),
                );
                break 'out;
            }
            if state != "half-removed" {
                // xbps_alternatives_unregister(): not reconstructed (no
                // alternatives in fixture); see NOTES.md.
                if update {
                    return 0;
                }
                let obsoletes = self
                    .transd
                    .as_ref()
                    .and_then(|t| t.obsolete_files.as_ref())
                    .and_then(|o| o.get(&pkgname))
                    .cloned()
                    .unwrap_or_default();
                // check_remove_pkg_files(): euid==0 semantics (no uid on Windows)
                for file in obsoletes.iter() {
                    let abs = join(&self.rootdir, &file[2..]);
                    let p = Path::new(&abs);
                    let res = match fs::symlink_metadata(p) {
                        Ok(m) if m.is_dir() => fs::remove_dir(p),
                        Ok(_) => fs::remove_file(p),
                        Err(e) => Err(e),
                    };
                    match res {
                        Ok(()) => self.set_cb_state(
                            State::RemoveFile,
                            0,
                            Some(pkgver),
                            Some(format!("Removed `{}'", file)),
                        ),
                        Err(e) => {
                            let en = io_errno(&e);
                            self.set_cb_state(
                                State::RemoveFileFail,
                                en,
                                Some(pkgver),
                                Some(format!(
                                    "{}: failed to remove `{}': {}",
                                    pkgver,
                                    file,
                                    strerror(en)
                                )),
                            )
                        }
                    }
                }
                // set state to half-removed
                if let Some(Value::Dictionary(d)) =
                    self.pkgdb.as_mut().and_then(|db| db.get_mut(&pkgname))
                {
                    d.insert("state".into(), Value::String("half-removed".into()));
                }
            }
            // purge:
            rv = 0;
            let metafile = join(&self.metadir, &format!(".{}-files.plist", pkgname));
            if let Err(e) = fs::remove_file(&metafile) {
                let en = io_errno(&e);
                if en != ENOENT {
                    self.set_cb_state(
                        State::RemoveFail,
                        rv,
                        Some(pkgver),
                        Some(format!("{}: failed to remove metadata file: {}", pkgver, strerror(en))),
                    );
                }
            }
            self.dbg(&format!("[remove] unregister {} returned {}\n", pkgver, rv));
            self.set_cb_state(State::RemoveDone, 0, Some(pkgver), None);
            if let Some(db) = self.pkgdb.as_mut() {
                db.remove(&pkgname);
            }
        }
        if rv != 0 {
            self.set_cb_state(
                State::RemoveFail,
                rv,
                Some(pkgver),
                Some(format!("{}: failed to remove package: {}", pkgver, strerror(rv))),
            );
        }
        rv
    }

    /// xbps_transaction_commit() (removal path)
    pub fn transaction_commit(&mut self) -> i32 {
        let pkgs = self.transd.as_ref().unwrap().packages.clone();
        // pre-remove scripts: not executed (see NOTES.md)
        for obj in pkgs.iter() {
            if pkg_type(obj) == XBPS_TRANS_REMOVE {
                self.dbg(&format!(
                    "xbps_transaction_commit: [stub] skipping REMOVE pre script for {}\n",
                    dget_str(obj, "pkgver").unwrap_or("")
                ));
            }
        }
        self.set_cb_state(State::TransFiles, 0, None, None);
        let rv = self.transaction_files();
        if rv != 0 {
            return rv;
        }
        self.set_cb_state(State::TransRun, 0, None, None);
        for obj in pkgs.iter() {
            if pkg_type(obj) != XBPS_TRANS_REMOVE {
                continue;
            }
            let pkgver = dget_str(obj, "pkgver").unwrap_or("").to_string();
            let pkgname = dget_str(obj, "pkgname").unwrap_or("").to_string();
            let update = dget_bool(obj, "remove-and-update");
            let replaced = dget_bool(obj, "replaced");
            if replaced && self.pkgdb_get_pkg(&pkgname).is_none() {
                continue;
            }
            let rv = self.remove_pkg(&pkgver, update);
            if rv != 0 {
                self.dbg(&format!("[trans] failed to remove {}: {}\n", pkgver, strerror(rv)));
                return rv;
            }
        }
        let rv = self.pkgdb_flush();
        if rv != 0 {
            return rv;
        }
        0
    }

    // -----------------------------------------------------------------------
    // repository pool (stub): no remote/local repo index reading.
    // -----------------------------------------------------------------------
    pub fn rpool_get_pkg(&mut self, _pkg: &str) -> Option<Dictionary> {
        None
    }
}
