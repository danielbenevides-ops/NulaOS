//! Minimal pure-Rust subset of libxbps needed by xbps-checkvers:
//! logging, handle init (rootdir/confdir/metadir/arch), xbps.d config parsing
//! (repository=, architecture=, staging=, include=), repository pool
//! (local `<arch>-repodata` archives + stage merge), pkgdb, and dewey
//! version comparison (port of lib/external/dewey.c).

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub const XBPS_RELVER: &str = "XBPS: 0.60.5 API: 20250629 GIT: b834536";
pub const XBPS_SYSCONF_PATH: &str = "/etc/xbps.d";
pub const XBPS_SYSDEFCONF_PATH: &str = "/usr/share/xbps.d";
pub const XBPS_META_PATH: &str = "var/db/xbps";
pub const XBPS_CACHE_PATH: &str = "var/cache/xbps";
pub const XBPS_PKGDB: &str = "pkgdb-0.38.plist";
pub const XBPS_REPODATA_INDEX: &str = "index.plist";
pub const XBPS_REPODATA_META: &str = "index-meta.plist";
pub const XBPS_REPODATA_STAGE: &str = "stage.plist";

pub const XBPS_FLAG_DEBUG: u32 = 1 << 1;
pub const XBPS_FLAG_IGNORE_CONF_REPOS: u32 = 1 << 13;
pub const XBPS_FLAG_USE_STAGE: u32 = 1 << 15;
pub const XBPS_FLAG_BESTMATCH: u32 = 1 << 14;

static DEBUG: AtomicBool = AtomicBool::new(false);

/* ---------------------------------------------------------------- log.c */

pub fn error_printf(msg: &str) {
    eprint!("ERROR: {}", msg);
}

pub fn dbg_printf(msg: &str) {
    if DEBUG.load(Ordering::Relaxed) {
        eprint!("[DEBUG] {}", msg);
    }
}

/// Approximation of strerror(errno) for an io::Error.
pub fn strerror(e: &io::Error) -> String {
    use io::ErrorKind::*;
    match e.kind() {
        NotFound => "No such file or directory".into(),
        PermissionDenied => "Permission denied".into(),
        AlreadyExists => "File exists".into(),
        NotADirectory => "Not a directory".into(),
        IsADirectory => "Is a directory".into(),
        InvalidInput | InvalidData => "Invalid argument".into(),
        OutOfMemory => "Cannot allocate memory".into(),
        _ => e.to_string(),
    }
}

/* ------------------------------------------------------------ paths ---- */

/// realpath(3) replacement: canonicalize and strip the Windows verbatim
/// prefix, using forward slashes so output matches POSIX tooling.
pub fn realpath(p: &str) -> io::Result<String> {
    let c = fs::canonicalize(p)?;
    Ok(clean_display(&c))
}

pub fn clean_display(p: &Path) -> String {
    let mut s = p.to_string_lossy().into_owned();
    if let Some(r) = s.strip_prefix(r"\\?\UNC\") {
        s = format!(r"\\{}", r);
    } else if let Some(r) = s.strip_prefix(r"\\?\") {
        s = r.to_string();
    }
    s.replace('\\', "/")
}

fn is_abs(p: &str) -> bool {
    p.starts_with('/') || Path::new(p).is_absolute()
}

/// xbps_path_join + xbps_path_clean (simplified: collapse duplicate '/').
fn path_join(a: &str, b: &str) -> String {
    let mut s = String::new();
    s.push_str(a.trim_end_matches('/'));
    s.push('/');
    s.push_str(b.trim_start_matches('/'));
    path_clean(&s)
}

fn path_clean(p: &str) -> String {
    let lead = p.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for c in p.split('/') {
        match c {
            "" | "." => {}
            ".." => {
                if parts.last().map_or(false, |l| *l != "..") {
                    parts.pop();
                } else if !lead {
                    parts.push("..");
                }
            }
            x => parts.push(x),
        }
    }
    let j = parts.join("/");
    if lead {
        format!("/{}", j)
    } else if j.is_empty() {
        ".".into()
    } else {
        j
    }
}

/* ----------------------------------------------------------- dewey.c --- */

const ALPHA: i32 = -3;
const BETA: i32 = -2;
const RC: i32 = -1;
const DOT: i32 = 0;

const DEWEY_LT: i32 = 0;
const DEWEY_GT: i32 = 4;

struct ArrT {
    v: Vec<i32>,
    revision: i32,
}

fn strncasecmp_prefix(s: &[u8], pat: &[u8]) -> bool {
    if s.len() < pat.len() {
        return false;
    }
    s[..pat.len()].eq_ignore_ascii_case(pat)
}

const MODIFIERS: &[(&[u8], i32)] = &[
    (b"alpha", ALPHA),
    (b"beta", BETA),
    (b"pre", RC),
    (b"rc", RC),
    (b"pl", DOT),
    (b".", DOT),
];

fn mkcomponent(ap: &mut ArrT, num: &[u8]) -> usize {
    if num[0].is_ascii_digit() {
        let mut n: i32 = 0;
        let mut i = 0;
        while i < num.len() && num[i].is_ascii_digit() {
            n = n.wrapping_mul(10).wrapping_add((num[i] - b'0') as i32);
            i += 1;
        }
        ap.v.push(n);
        return i;
    }
    for (s, t) in MODIFIERS {
        if strncasecmp_prefix(num, s) {
            ap.v.push(*t);
            return s.len();
        }
    }
    if num[0] == b'_' {
        let mut n: i32 = 0;
        let mut i = 1;
        while i < num.len() && num[i].is_ascii_digit() {
            n = n.wrapping_mul(10).wrapping_add((num[i] - b'0') as i32);
            i += 1;
        }
        ap.revision = n;
        return i;
    }
    if num[0].is_ascii_alphabetic() {
        ap.v.push(DOT);
        ap.v.push((num[0].to_ascii_lowercase() - b'a') as i32 + 1);
        return 1;
    }
    1
}

fn mkversion(num: &[u8]) -> ArrT {
    let mut ap = ArrT { v: Vec::new(), revision: 0 };
    let mut i = 0;
    while i < num.len() {
        i += mkcomponent(&mut ap, &num[i..]);
    }
    ap
}

fn result(cmp: i32, tst: i32) -> bool {
    match tst {
        DEWEY_LT => cmp < 0,
        DEWEY_GT => cmp > 0,
        _ => false,
    }
}

fn vtest(lhs: &ArrT, tst: i32, rhs: &ArrT) -> bool {
    let c = lhs.v.len().max(rhs.v.len());
    for i in 0..c {
        let l = lhs.v.get(i).copied().unwrap_or(0);
        let r = rhs.v.get(i).copied().unwrap_or(0);
        let cmp = l.wrapping_sub(r);
        if cmp != 0 {
            return result(cmp, tst);
        }
    }
    result(lhs.revision.wrapping_sub(rhs.revision), tst)
}

fn dewey_cmp(lhs: &str, op: i32, rhs: &str) -> bool {
    let l = mkversion(lhs.as_bytes());
    let r = mkversion(rhs.as_bytes());
    vtest(&l, op, &r)
}

pub fn cmpver(pkg1: &str, pkg2: &str) -> i32 {
    if dewey_cmp(pkg1, DEWEY_LT, pkg2) {
        -1
    } else if dewey_cmp(pkg1, DEWEY_GT, pkg2) {
        1
    } else {
        0
    }
}

/* --------------------------------------------------------- plist utils - */

pub type Dict = plist::Dictionary;

pub fn dict_get_str<'a>(d: &'a Dict, key: &str) -> Option<&'a str> {
    d.get(key).and_then(|v| v.as_string())
}

/// xbps_dictionary_all_keys(): proplib dictionaries are key-sorted.
pub fn all_keys(d: &Dict) -> Vec<String> {
    let mut k: Vec<String> = d.keys().cloned().collect();
    k.sort();
    k
}

pub fn internalize_from_file(path: &str) -> Option<Dict> {
    plist::Value::from_file(path).ok()?.into_dictionary()
}

fn internalize_bytes(buf: &[u8]) -> Option<Dict> {
    plist::Value::from_reader(io::Cursor::new(buf)).ok()?.into_dictionary()
}

fn sort_value(v: plist::Value) -> plist::Value {
    match v {
        plist::Value::Dictionary(d) => plist::Value::Dictionary(sorted_dict(d)),
        plist::Value::Array(a) => plist::Value::Array(a.into_iter().map(sort_value).collect()),
        x => x,
    }
}

fn sorted_dict(d: Dict) -> Dict {
    let mut m: BTreeMap<String, plist::Value> = BTreeMap::new();
    for (k, v) in d {
        m.insert(k, sort_value(v));
    }
    let mut out = Dict::new();
    for (k, v) in m {
        out.insert(k, v);
    }
    out
}

pub fn externalize_to_file(d: &Dict, path: &str) -> bool {
    let v = sort_value(plist::Value::Dictionary(d.clone()));
    v.to_file_xml(path).is_ok()
}

/* ----------------------------------------------------------- util.c ---- */

pub fn repository_is_remote(uri: &str) -> bool {
    uri.starts_with("http://") || uri.starts_with("https://") || uri.starts_with("ftp://")
}

/// xbps_get_remote_repo_string (fetchParseURL simplified).
fn get_remote_repo_string(uri: &str) -> Option<String> {
    let (scheme, rest) = uri.split_once("://")?;
    let (hostport, doc) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let hostport = hostport.rsplit('@').next().unwrap_or(hostport);
    let p = format!("{}://{}{}", scheme, hostport, doc);
    Some(p.chars().map(|c| if c == '.' || c == '/' || c == ':' { '_' } else { c }).collect())
}

fn is_revision(s: &[u8]) -> bool {
    if s.is_empty() || !s[0].is_ascii_digit() {
        return false;
    }
    let mut i = 0;
    while i < s.len() && s[i].is_ascii_digit() {
        i += 1;
    }
    i == s.len()
}

/// xbps_pkg_name(): strip "-<version>_<rev>".
pub fn pkg_name(pkg: &str) -> Option<String> {
    let b = pkg.as_bytes();
    let dash = pkg.rfind('-')?;
    let p = &b[dash..];
    let mut valid = false;
    for i in 1..p.len() {
        if p[i] == b'_' {
            break;
        }
        if p[i].is_ascii_digit() {
            if let Some(r) = p[i + 1..].iter().position(|&c| c == b'_') {
                valid = is_revision(&p[i + 1 + r + 1..]);
                break;
            }
        }
    }
    if valid {
        Some(pkg[..dash].to_string())
    } else {
        None
    }
}

fn pkg_version(pkg: &str) -> bool {
    let b = pkg.as_bytes();
    let Some(dash) = pkg.rfind('-') else { return false };
    let p = &b[dash + 1..];
    for i in 0..p.len() {
        if p[i] == b'_' {
            break;
        }
        if p[i].is_ascii_digit() {
            if let Some(r) = p[i + 1..].iter().position(|&c| c == b'_') {
                if !is_revision(&p[i + 1 + r + 1..]) {
                    break;
                }
                return true;
            }
        }
    }
    false
}

/// xbps_find_pkg_in_dict (patterns unsupported; pkgver or bare pkgname).
fn find_pkg_in_dict<'a>(d: &'a Dict, pkg: &str) -> Option<&'a Dict> {
    if pkg.contains(|c| "><*?[]".contains(c)) {
        dbg_printf(&format!("pkgpattern lookup not supported: {}\n", pkg));
        return None;
    }
    if pkg_version(pkg) {
        let name = pkg_name(pkg)?;
        let pd = d.get(&name)?.as_dictionary()?;
        if dict_get_str(pd, "pkgver") == Some(pkg) {
            return Some(pd);
        }
        return None;
    }
    d.get(pkg)?.as_dictionary()
}

/* ------------------------------------------------------------ repo.c --- */

pub struct Repo {
    pub uri: String,
    pub idx: Dict,
}

fn decompress(raw: Vec<u8>) -> io::Result<Vec<u8>> {
    if raw.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
        // NulaOS: libzstd via crate zstd (~2,5x mais rápido que ruzstd)
        zstd::stream::decode_all(io::Cursor::new(raw))
    } else if raw.starts_with(&[0x1f, 0x8b]) {
        let mut out = Vec::new();
        flate2::read::MultiGzDecoder::new(io::Cursor::new(raw)).read_to_end(&mut out)?;
        Ok(out)
    } else if raw.starts_with(&[0xfd, b'7', b'z', b'X', b'Z', 0]) {
        let mut out = Vec::new();
        lzma_rs::xz_decompress(&mut io::BufReader::new(io::Cursor::new(raw)), &mut out)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{:?}", e)))?;
        Ok(out)
    } else {
        Ok(raw)
    }
}

fn repo_read_archive(uri: &str, path: &str) -> Result<(Dict, Dict), ()> {
    let raw = match fs::read(path) {
        Ok(r) => r,
        Err(e) => {
            if e.kind() != io::ErrorKind::NotFound {
                error_printf(&format!("failed to open repodata: {}: {}\n", path, strerror(&e)));
            }
            return Err(());
        }
    };
    let data = match decompress(raw) {
        Ok(d) => d,
        Err(e) => {
            error_printf(&format!("failed to open repodata: {}: {}\n", path, strerror(&e)));
            return Err(());
        }
    };
    let mut ar = tar::Archive::new(io::Cursor::new(data));
    let entries = match ar.entries() {
        Ok(e) => e,
        Err(_) => {
            error_printf(&format!("failed to read repository: {}: archive error\n", uri));
            return Err(());
        }
    };
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for ent in entries {
        let mut ent = match ent {
            Ok(e) => e,
            Err(_) => break,
        };
        let name = ent.path().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        let mut buf = Vec::new();
        let _ = ent.read_to_end(&mut buf);
        files.push((name, buf));
    }
    let mut it = files.into_iter();
    // index.plist must be first entry.
    let index = match it.next() {
        Some((n, b)) if n == XBPS_REPODATA_INDEX => {
            if b.is_empty() {
                Dict::new()
            } else {
                match internalize_bytes(&b) {
                    Some(d) => d,
                    None => {
                        error_printf(&format!(
                            "failed to open repository: {}: failed to parse index: Invalid argument\n",
                            uri
                        ));
                        return Err(());
                    }
                }
            }
        }
        _ => {
            error_printf(&format!(
                "failed to read repository index: {}: unexpected archive entry\n",
                uri
            ));
            return Err(());
        }
    };
    // index-meta.plist (ignored contents), then optional stage.plist.
    let mut stage = Dict::new();
    if let Some((n, _)) = it.next() {
        if n != XBPS_REPODATA_META {
            error_printf(&format!(
                "failed to read repository metadata: {}: unexpected archive entry\n",
                uri
            ));
            return Err(());
        }
        if let Some((n, b)) = it.next() {
            if n != XBPS_REPODATA_STAGE {
                error_printf(&format!(
                    "failed to read repository stage: {}: unexpected archive entry\n",
                    uri
                ));
                return Err(());
            }
            if !b.is_empty() {
                match internalize_bytes(&b) {
                    Some(d) => stage = d,
                    None => {
                        error_printf(&format!(
                            "failed to open repository: {}: reading stage: parse error\n",
                            uri
                        ));
                        return Err(());
                    }
                }
            }
        }
    }
    Ok((index, stage))
}

/* ------------------------------------------------------------ handle --- */

pub struct Handle {
    pub flags: u32,
    pub rootdir: String,
    pub confdir: String,
    pub sysconfdir: String,
    pub metadir: String,
    pub cachedir: String,
    pub native_arch: String,
    pub target_arch: Option<String>,
    pub repositories: Vec<String>,
    rpool: Vec<Repo>,
    pkgdb: Option<Dict>,
}

impl Handle {
    pub fn new() -> Self {
        Handle {
            flags: 0,
            rootdir: String::new(),
            confdir: String::new(),
            sysconfdir: String::new(),
            metadir: String::new(),
            cachedir: String::new(),
            native_arch: String::new(),
            target_arch: None,
            repositories: Vec::new(),
            rpool: Vec::new(),
            pkgdb: None,
        }
    }

    /// xbps_repo_store()
    pub fn repo_store(&mut self, repo: &str) -> bool {
        let mut url: Option<String> = None;
        if !repository_is_remote(repo) && !repo.starts_with('/') && !repo.is_empty() {
            match realpath(repo) {
                Ok(u) => url = Some(u),
                Err(_) => dbg_printf(&format!("[repo] repo_store: realpath {}\n", repo)),
            }
        }
        let r = url.unwrap_or_else(|| repo.to_string());
        if self.repositories.iter().any(|x| *x == r) {
            dbg_printf(&format!("[repo] `{}' already stored\n", r));
            return false;
        }
        dbg_printf(&format!("[repo] `{}' stored successfully\n", r));
        self.repositories.push(r);
        true
    }

    /// xbps_init()
    pub fn init(&mut self) -> i32 {
        if self.flags & XBPS_FLAG_DEBUG != 0 {
            DEBUG.store(true, Ordering::Relaxed);
        }
        let cwd = std::env::current_dir().map(|p| clean_display(&p)).unwrap_or_default();
        if self.rootdir.is_empty() {
            self.rootdir = "/".into();
        } else if !is_abs(&self.rootdir) {
            self.rootdir = format!("{}/{}", cwd, self.rootdir);
        }
        self.rootdir = self.rootdir.replace('\\', "/");
        if !self.rootdir.contains(':') {
            self.rootdir = path_clean(&self.rootdir);
        }
        if self.confdir.is_empty() {
            self.confdir = path_join(&self.rootdir, XBPS_SYSCONF_PATH);
        } else if !is_abs(&self.confdir) {
            self.confdir = path_join(&self.rootdir, &self.confdir);
        }
        if self.sysconfdir.is_empty() {
            self.sysconfdir = path_join(&self.rootdir, XBPS_SYSDEFCONF_PATH);
        }
        self.conf_init();

        self.target_arch = std::env::var("XBPS_TARGET_ARCH").ok().filter(|s| !s.is_empty());
        if let Ok(a) = std::env::var("XBPS_ARCH") {
            if !a.is_empty() {
                self.native_arch = a;
            }
        }
        if self.native_arch.is_empty() {
            // uname(2) machine
            self.native_arch = match std::env::consts::ARCH {
                "x86" => "i686".into(),
                "arm" => "armv7l".into(),
                a => a.to_string(),
            };
        }
        if self.cachedir.is_empty() {
            self.cachedir = path_join(&self.rootdir, XBPS_CACHE_PATH);
        } else if !is_abs(&self.cachedir) {
            self.cachedir = path_join(&self.rootdir, &self.cachedir);
        }
        if self.metadir.is_empty() {
            self.metadir = path_join(&self.rootdir, XBPS_META_PATH);
        }
        if let Ok(p) = std::env::var("XBPS_STAGING") {
            // NB: inverted exactly as in initend.c
            if p.eq_ignore_ascii_case("true") {
                self.flags &= !XBPS_FLAG_USE_STAGE;
            } else if p.eq_ignore_ascii_case("false") {
                self.flags |= XBPS_FLAG_USE_STAGE;
            }
        }
        if self.flags & XBPS_FLAG_DEBUG != 0 {
            for (i, r) in self.repositories.iter().enumerate() {
                dbg_printf(&format!("Repository[{}]={}\n", i, r));
            }
        }
        0
    }

    /* ------------------------------------------------------ conf.c ----- */

    fn conf_init(&mut self) {
        let mut seen: Vec<String> = Vec::new();
        if !self.confdir.is_empty() {
            dbg_printf(&format!("Processing configuration directory: {}\n", self.confdir));
            let d = self.confdir.clone();
            self.parse_files_glob(Some(&mut seen), &d, "*.conf", false);
        }
        if !self.sysconfdir.is_empty() {
            dbg_printf(&format!("Processing system configuration directory: {}\n", self.sysconfdir));
            let d = self.sysconfdir.clone();
            self.parse_files_glob(Some(&mut seen), &d, "*.conf", false);
        }
    }

    fn parse_files_glob(&mut self, mut seen: Option<&mut Vec<String>>, cwd: &str, pat: &str, nested: bool) {
        let full = if pat.starts_with('/') {
            format!("{}/{}", self.rootdir.trim_end_matches('/'), pat)
        } else {
            format!("{}/{}", cwd, pat)
        };
        for path in glob_simple(&full) {
            if let Some(seen) = seen.as_deref_mut() {
                let fname = path.rsplit('/').next().unwrap_or(&path).to_string();
                if seen.contains(&fname) {
                    continue;
                }
                seen.push(fname);
            }
            self.parse_file(&path, nested);
        }
    }

    fn parse_file(&mut self, path: &str, nested: bool) {
        let content = match fs::read(path) {
            Ok(c) => c,
            Err(e) => {
                error_printf(&format!("cannot read configuration file {}: {}\n", path, strerror(&e)));
                return;
            }
        };
        dbg_printf(&format!("Parsing configuration file: {}\n", path));
        let text = String::from_utf8_lossy(&content);
        for (nlines, raw) in text.split_inclusive('\n').enumerate() {
            let nlines = nlines + 1;
            let line = raw.strip_suffix('\n').unwrap_or(raw);
            let line = line.trim_start_matches(|c| c == ' ' || c == '\t');
            if line.starts_with('#') || line.is_empty() {
                continue;
            }
            let Some(sep) = line.find(|c| c == ' ' || c == '\t' || c == '=') else {
                dbg_printf(&format!("{}: ignoring invalid option at line {}\n", path, nlines));
                continue;
            };
            let key = &line[..sep];
            let rest = line[sep..].trim_start_matches(|c| c == ' ' || c == '\t');
            let Some(rest) = rest.strip_prefix('=') else {
                dbg_printf(&format!("{}: ignoring invalid option at line {}\n", path, nlines));
                continue;
            };
            let val = rest
                .trim_start_matches(|c| c == ' ' || c == '\t')
                .trim_end_matches(|c| c == ' ' || c == '\t' || c == '\r');
            match key {
                "repository" => {
                    if self.flags & XBPS_FLAG_IGNORE_CONF_REPOS == 0 && self.repo_store(val) {
                        dbg_printf(&format!("{}: added repository {}\n", path, val));
                    }
                }
                "architecture" => {
                    self.native_arch = val.to_string();
                    dbg_printf(&format!("{}: native architecture set to {}\n", path, val));
                }
                "rootdir" => self.rootdir = val.to_string(),
                "cachedir" => self.cachedir = val.to_string(),
                "staging" => {
                    if val.eq_ignore_ascii_case("true") {
                        self.flags |= XBPS_FLAG_USE_STAGE;
                    } else {
                        self.flags &= !XBPS_FLAG_USE_STAGE;
                    }
                }
                "bestmatching" => {
                    if val.eq_ignore_ascii_case("true") {
                        self.flags |= XBPS_FLAG_BESTMATCH;
                    } else {
                        self.flags &= !XBPS_FLAG_BESTMATCH;
                    }
                }
                "include" => {
                    if nested {
                        dbg_printf(&format!("{}: ignoring nested include\n", path));
                        continue;
                    }
                    let dir = match path.rfind('/') {
                        Some(i) => path[..i].to_string(),
                        None => ".".into(),
                    };
                    self.parse_files_glob(None, &dir, val, true);
                }
                "virtualpkg" | "preserve" | "keepconf" | "syslog" | "ignorepkg" | "noextract" => {
                    dbg_printf(&format!("{}: option '{}' not used by checkvers\n", path, key));
                }
                _ => dbg_printf(&format!("{}: ignoring invalid option at line {}\n", path, nlines)),
            }
        }
    }

    /* ----------------------------------------------------- rpool.c ----- */

    fn repo_open(&self, url: &str) -> Option<Repo> {
        let arch = self.target_arch.clone().unwrap_or_else(|| self.native_arch.clone());
        let is_remote = repository_is_remote(url);
        let path = if is_remote {
            let Some(cd) = get_remote_repo_string(url) else {
                error_printf(&format!("failed to open repository: {}: invalid repository url\n", url));
                return None;
            };
            format!("{}/{}/{}-repodata", self.metadir, cd, arch)
        } else {
            format!("{}/{}-repodata", url, arch)
        };
        let (index, stage) = repo_read_archive(url, &path).ok()?;
        let idx = if stage.is_empty() || (is_remote && self.flags & XBPS_FLAG_USE_STAGE == 0) {
            index
        } else {
            let mut idx = index;
            for (k, v) in stage {
                idx.insert(k, v);
            }
            idx
        };
        Some(Repo { uri: url.to_string(), idx })
    }

    /// Opens every repository once (xbps_rpool_foreach registration),
    /// removing those that fail to open.
    fn rpool_sync(&mut self) {
        let mut n = 0;
        while n < self.repositories.len() {
            let uri = self.repositories[n].clone();
            dbg_printf(&format!("[rpool] checking `{}' at index {}\n", uri, n));
            if self.rpool.iter().any(|r| r.uri == uri) {
                n += 1;
                continue;
            }
            match self.repo_open(&uri) {
                Some(r) => {
                    self.rpool.push(r);
                    dbg_printf(&format!("[rpool] `{}' registered.\n", uri));
                    n += 1;
                }
                None => {
                    self.repositories.remove(n);
                    dbg_printf(&format!("[repo] `{}' removed\n", uri));
                }
            }
        }
    }

    pub fn rpool_repos(&mut self) -> &[Repo] {
        self.rpool_sync();
        &self.rpool
    }

    /// xbps_rpool_get_pkg(): returns a copy of pkgd with "repository" set.
    pub fn rpool_get_pkg(&mut self, pkg: &str) -> Option<Dict> {
        self.rpool_sync();
        let best = self.flags & XBPS_FLAG_BESTMATCH != 0;
        let mut found: Option<Dict> = None;
        let mut bestver: Option<String> = None;
        for repo in &self.rpool {
            let Some(pd) = find_pkg_in_dict(&repo.idx, pkg) else {
                dbg_printf(&format!(
                    "[rpool] Package '{}' not found in repository '{}'.\n",
                    pkg, repo.uri
                ));
                continue;
            };
            let mut pd = pd.clone();
            if !(pd.contains_key("repository") && pd.contains_key("pkgname")) {
                pd.insert("repository".into(), plist::Value::String(repo.uri.clone()));
                if let Some(pv) = dict_get_str(&pd, "pkgver").map(|s| s.to_string()) {
                    if let Some(n) = pkg_name(&pv) {
                        pd.insert("pkgname".into(), plist::Value::String(n));
                    }
                    dbg_printf(&format!("xbps_repo_get_pkg: found {}\n", pv));
                }
            }
            if !best {
                return Some(pd);
            }
            let pv = dict_get_str(&pd, "pkgver").unwrap_or("").to_string();
            match &bestver {
                None => {
                    bestver = Some(pv);
                    found = Some(pd);
                }
                Some(b) => {
                    if cmpver(&pv, b) == 1 {
                        bestver = Some(pv);
                        found = Some(pd);
                    }
                }
            }
        }
        found
    }

    /* ----------------------------------------------------- pkgdb.c ----- */

    fn pkgdb_init(&mut self) {
        if self.pkgdb.is_none() {
            let p = format!("{}/{}", self.metadir, XBPS_PKGDB);
            let d = internalize_from_file(&p).unwrap_or_default();
            dbg_printf(&format!("[pkgdb] initialized ok.\n"));
            self.pkgdb = Some(d);
        }
    }

    pub fn pkgdb_get_pkg(&mut self, pkg: &str) -> Option<Dict> {
        self.pkgdb_init();
        find_pkg_in_dict(self.pkgdb.as_ref().unwrap(), pkg).cloned()
    }

    /// Keys of pkgdb, sorted, excluding internal "_XBPS_" objects
    /// (xbps_array_foreach_cb semantics).
    pub fn pkgdb_keys(&mut self) -> Vec<String> {
        self.pkgdb_init();
        all_keys(self.pkgdb.as_ref().unwrap())
            .into_iter()
            .filter(|k| !k.starts_with("_XBPS_"))
            .collect()
    }
}

/// Tiny glob(3): wildcards ('*', '?') only in the final path component.
fn glob_simple(pattern: &str) -> Vec<String> {
    let (dir, pat) = match pattern.rfind('/') {
        Some(i) => (&pattern[..i], &pattern[i + 1..]),
        None => (".", pattern),
    };
    if !pat.contains(|c| c == '*' || c == '?') {
        return if Path::new(pattern).exists() { vec![pattern.to_string()] } else { vec![] };
    }
    let mut out: Vec<String> = Vec::new();
    if let Ok(rd) = fs::read_dir(PathBuf::from(if dir.is_empty() { "/" } else { dir })) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n.starts_with('.') && !pat.starts_with('.') {
                continue;
            }
            if wild(pat.as_bytes(), n.as_bytes()) {
                out.push(format!("{}/{}", dir, n));
            }
        }
    }
    out.sort();
    out
}

fn wild(p: &[u8], t: &[u8]) -> bool {
    if p.is_empty() {
        return t.is_empty();
    }
    match p[0] {
        b'*' => wild(&p[1..], t) || (!t.is_empty() && wild(p, &t[1..])),
        b'?' => !t.is_empty() && wild(&p[1..], &t[1..]),
        c => !t.is_empty() && t[0] == c && wild(&p[1..], &t[1..]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dewey() {
        assert_eq!(cmpver("1.0_1", "1.0_2"), -1);
        assert_eq!(cmpver("1.0_1", "1.0_1"), 0);
        assert_eq!(cmpver("1.0rc1_1", "1.0_1"), -1);
        assert_eq!(cmpver("1.0a_1", "1.0_1"), 1);
        assert_eq!(cmpver("2.0_1", "10.0_1"), -1);
        assert_eq!(cmpver("1.0.0_1", "1.0_1"), 0);
    }
}
