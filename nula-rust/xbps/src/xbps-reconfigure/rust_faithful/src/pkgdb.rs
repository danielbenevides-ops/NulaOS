//! Port of the libxbps pieces xbps-reconfigure touches: xbps_init (subset),
//! lib/pkgdb.c (lock, init, update/flush, get_pkg, get_virtualpkg),
//! lib/plist_find.c lookups, lib/package_state.c, lib/log.c, lib/cb_util.c.

use crate::util::*;
use plist::{Dictionary, Value};
use std::fs::{self, File, OpenOptions};
use std::io::Write;

pub const XBPS_META_PATH: &str = "var/db/xbps";
pub const XBPS_PKGDB: &str = "pkgdb-0.38.plist";
pub const XBPS_SYSCONF_PATH: &str = "etc/xbps.d";
pub const XBPS_SYSDEFCONF_PATH: &str = "usr/share/xbps.d";

pub const XBPS_FLAG_VERBOSE: i32 = 0x0000_0001;
pub const XBPS_FLAG_FORCE_CONFIGURE: i32 = 0x0000_0002;
pub const XBPS_FLAG_DEBUG: i32 = 0x0000_0020;
pub const XBPS_FLAG_DISABLE_SYSLOG: i32 = 0x0000_0080;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PkgState {
    Unpacked = 1,
    Installed,
    Broken,
    HalfRemoved,
    NotInstalled,
}

const STATES: &[(&str, PkgState)] = &[
    ("unpacked", PkgState::Unpacked),
    ("installed", PkgState::Installed),
    ("broken", PkgState::Broken),
    ("half-removed", PkgState::HalfRemoved),
    ("not-installed", PkgState::NotInstalled),
];

#[derive(Clone, Copy)]
pub enum CbState {
    Configure,
    ConfigureDone,
    ConfigureFail,
}

pub struct CbData<'a> {
    pub state: CbState,
    pub arg: &'a str,
    pub desc: Option<String>,
}

pub type StateCb = fn(&Handle, &CbData);

pub struct Handle {
    pub rootdir: String,
    pub confdir: String,
    pub metadir: String,
    pub pkgdb_plist: Option<String>,
    pub flags: i32,
    pub native_arch: String,
    pub target_arch: Option<String>,
    pub pkgdb: Option<Dictionary>,
    pub state_cb: Option<StateCb>,
    lock: Option<File>,
    cached_rv: i32,
}

// ------------------------------------------------------------------ log.c

pub fn error_printf(msg: &str) {
    eprint!("ERROR: {}", msg);
}
pub fn warn_printf(msg: &str) {
    eprint!("WARNING: {}", msg);
}

impl Handle {
    pub fn new() -> Self {
        Handle {
            rootdir: String::new(),
            confdir: String::new(),
            metadir: String::new(),
            pkgdb_plist: None,
            flags: 0,
            native_arch: String::new(),
            target_arch: None,
            pkgdb: None,
            state_cb: None,
            lock: None,
            cached_rv: 0,
        }
    }

    pub fn dbg(&self, msg: &str) {
        if self.flags & XBPS_FLAG_DEBUG != 0 {
            eprint!("[DEBUG] {}", msg);
        }
    }

    /// cb_util.c: xbps_set_cb_state()
    pub fn set_cb_state(&self, state: CbState, arg: &str, desc: Option<String>) {
        if let Some(cb) = self.state_cb {
            cb(self, &CbData { state, arg, desc });
        }
    }

    // -------------------------------------------------------- initend.c

    /// initend.c: xbps_init() — subset (paths, arch, xbps.d syslog/architecture).
    pub fn init(&mut self) -> i32 {
        if self.flags & XBPS_FLAG_DEBUG != 0 {
            // xbps_debug_level = 1
        }
        // rootdir
        if self.rootdir.is_empty() {
            self.rootdir = "/".to_string();
        } else if !is_abs(&self.rootdir) {
            let cwd = match std::env::current_dir() {
                Ok(c) => c.to_string_lossy().replace('\\', "/"),
                Err(e) => return io_errno(&e),
            };
            self.rootdir = format!("{}/{}", cwd, self.rootdir);
        }
        self.rootdir = path_clean(&self.rootdir);
        // confdir
        if self.confdir.is_empty() {
            self.confdir = join(&self.rootdir, XBPS_SYSCONF_PATH);
        } else if !is_abs(&self.confdir) {
            self.confdir = path_clean(&join(&self.rootdir, &self.confdir));
        }
        let sysconfdir = join(&self.rootdir, XBPS_SYSDEFCONF_PATH);

        // native arch: XBPS_ARCH env, else uname(2) machine
        self.native_arch = std::env::var("XBPS_ARCH").unwrap_or_else(|_| uname_machine());
        self.load_conf(&sysconfdir);
        self.load_conf(&self.confdir.clone());
        if let Ok(a) = std::env::var("XBPS_ARCH") {
            self.native_arch = a;
        }
        if let Ok(t) = std::env::var("XBPS_TARGET_ARCH") {
            if !t.is_empty() {
                self.target_arch = Some(t);
            }
        }
        // metadir
        if self.metadir.is_empty() {
            self.metadir = join(&self.rootdir, XBPS_META_PATH);
        }
        self.metadir = path_clean(&self.metadir);

        self.dbg(&format!("rootdir={}\n", self.rootdir));
        self.dbg(&format!("metadir={}\n", self.metadir));
        self.dbg(&format!("confdir={}\n", self.confdir));
        self.dbg(&format!("sysconfdir={}\n", sysconfdir));
        self.dbg(&format!("syslog={}\n", if self.flags & XBPS_FLAG_DISABLE_SYSLOG != 0 { "false" } else { "true" }));
        self.dbg(&format!("Architecture: {}\n", self.native_arch));
        self.dbg(&format!("Target Architecture: {}\n", self.target_arch.as_deref().unwrap_or("(null)")));
        0
    }

    /// conf.c subset: only `architecture=` and `syslog=` keys are honoured.
    fn load_conf(&mut self, dir: &str) {
        let mut files: Vec<_> = match fs::read_dir(dir) {
            Ok(rd) => rd
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().map(|x| x == "conf").unwrap_or(false))
                .collect(),
            Err(_) => return,
        };
        files.sort();
        for f in files {
            let path = f.to_string_lossy().replace('\\', "/");
            let Ok(txt) = fs::read_to_string(&f) else { continue };
            for line in txt.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let Some((k, v)) = line.split_once('=') else { continue };
                let (k, v) = (k.trim(), v.trim());
                match k {
                    "architecture" => {
                        self.native_arch = v.to_string();
                        self.dbg(&format!("{}: native architecture set to {}\n", path, v));
                    }
                    "syslog" => {
                        if v.eq_ignore_ascii_case("true") {
                            self.flags &= !XBPS_FLAG_DISABLE_SYSLOG;
                            self.dbg(&format!("{}: syslog enabled\n", path));
                        } else {
                            self.flags |= XBPS_FLAG_DISABLE_SYSLOG;
                            self.dbg(&format!("{}: syslog disabled\n", path));
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// initend.c: xbps_end()
    pub fn end(&mut self) {
        self.pkgdb_release();
    }

    // ---------------------------------------------------------- pkgdb.c

    /// pkgdb.c: xbps_pkgdb_lock()
    pub fn pkgdb_lock(&mut self) -> i32 {
        let path = join(&self.metadir, "lock");
        if let Err(e) = fs::create_dir_all(&self.metadir) {
            let r = io_errno(&e);
            if r != 17 {
                error_printf(&format!("failed to create metadir: {}: {}\n", self.metadir, strerror(r)));
                return -r;
            }
        }
        let f = match OpenOptions::new().create(true).write(true).truncate(false).open(&path) {
            Ok(f) => f,
            Err(e) => {
                let r = io_errno(&e);
                error_printf(&format!("failed to lock package database: {}\n", strerror(r)));
                return -r;
            }
        };
        match f.try_lock() {
            Ok(()) => {}
            Err(fs::TryLockError::WouldBlock) => {
                warn_printf("package database locked, waiting...\n");
                if let Err(e) = f.lock() {
                    let r = io_errno(&e);
                    error_printf(&format!("failed to lock file: {}: {}\n", path, strerror(r)));
                    return -r;
                }
            }
            Err(fs::TryLockError::Error(e)) => {
                let r = io_errno(&e);
                error_printf(&format!("failed to lock file: {}: {}\n", path, strerror(r)));
                return -r;
            }
        }
        self.lock = Some(f);
        0
    }

    fn pkgdb_release(&mut self) {
        if let Some(f) = self.lock.take() {
            let _ = f.unlock();
        }
        self.pkgdb = None;
    }

    /// pkgdb.c: xbps_pkgdb_init()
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
                error_printf(&format!("failed to initialize pkgdb: {}\n", strerror(rv)));
            }
            return rv;
        }
        let rv = self.pkgdb_map_names();
        if rv != 0 {
            self.dbg(&format!("[pkgdb] pkgdb_map_names {}\n", strerror(rv)));
            return rv;
        }
        self.pkgdb_map_vpkgs();
        self.dbg("[pkgdb] initialized ok.\n");
        0
    }

    /// pkgdb.c: pkgdb_map_names() — adds "pkgname" to every pkg dict.
    fn pkgdb_map_names(&mut self) -> i32 {
        let Some(db) = self.pkgdb.as_mut() else { return 0 };
        for k in sorted_keys(db) {
            let Some(Value::Dictionary(pkgd)) = db.get_mut(&k) else { continue };
            let Some(pkgver) = pkgd.get("pkgver").and_then(|v| v.as_string()).map(str::to_string) else {
                continue;
            };
            let Some(name) = pkg_name(&pkgver) else { return EINVAL };
            pkgd.insert("pkgname".to_string(), Value::String(name));
        }
        0
    }

    /// pkgdb.c: pkgdb_map_vpkgs() — only the diagnostics; virtual lookups
    /// are resolved by scanning "provides" (vpkg_user_conf not supported).
    fn pkgdb_map_vpkgs(&self) {
        let Some(db) = self.pkgdb.as_ref() else { return };
        for k in sorted_keys(db) {
            let Some(pkgd) = db.get(&k).and_then(|v| v.as_dictionary()) else { continue };
            let Some(prov) = pkgd.get("provides").and_then(|v| v.as_array()) else { continue };
            let pkgver = gets(pkgd, "pkgver").unwrap_or("(null)");
            let pkgname = gets(pkgd, "pkgname").unwrap_or("(null)");
            for v in prov.iter().filter_map(|v| v.as_string()) {
                if pkg_name(v).is_none() {
                    warn_printf(&format!("{}: invalid provides: {}\n", pkgver, v));
                    continue;
                }
                self.dbg(&format!("[pkgdb] added vpkg {} for {}\n", v, pkgname));
            }
        }
    }

    /// pkgdb.c: xbps_pkgdb_update(flush, update)
    pub fn pkgdb_update(&mut self, flush: bool, update: bool) -> i32 {
        if self.cached_rv != 0 && !flush {
            return self.cached_rv;
        }
        let plist = self.pkgdb_plist.clone().unwrap_or_else(|| format!("{}/{}", self.metadir, XBPS_PKGDB));
        if flush {
            if let Some(db) = self.pkgdb.take() {
                let storage = read_dict(&plist).ok();
                if storage.as_ref() != Some(&db) {
                    if let Err(e) = write_dict(&plist, &db) {
                        let r = io_errno(&e);
                        self.pkgdb = Some(db);
                        return r;
                    }
                }
                self.cached_rv = 0;
            }
        }
        if !update {
            return 0;
        }
        match read_dict(&plist) {
            Ok(d) => {
                self.pkgdb = Some(d);
                0
            }
            Err(rv) => {
                if rv == ENOENT {
                    self.pkgdb = Some(Dictionary::new());
                } else {
                    error_printf(&format!("cannot access to pkgdb: {}\n", strerror(rv)));
                }
                self.cached_rv = rv;
                rv
            }
        }
    }

    /// pkgdb.c: xbps_pkgdb_get_pkg() — returns the pkgdb key.
    pub fn pkgdb_get_pkg(&mut self, pkg: &str) -> Result<String, i32> {
        if self.pkgdb_init() != 0 {
            return Err(ENOENT);
        }
        find_pkg_in_dict(self.pkgdb.as_ref().unwrap(), pkg).ok_or(ENOENT)
    }

    /// pkgdb.c: xbps_pkgdb_get_virtualpkg()
    pub fn pkgdb_get_virtualpkg(&mut self, vpkg: &str) -> Option<String> {
        if self.pkgdb_init() != 0 {
            return None;
        }
        let db = self.pkgdb.as_ref().unwrap();
        for k in sorted_keys(db) {
            let Some(pkgd) = db.get(&k).and_then(|v| v.as_dictionary()) else { continue };
            if match_virtual_pkg_in_dict(pkgd, vpkg) {
                return Some(k);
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
}

// ----------------------------------------------------------- plist_find.c

pub fn gets<'a>(d: &'a Dictionary, k: &str) -> Option<&'a str> {
    d.get(k).and_then(|v| v.as_string())
}

/// proplib keeps dictionary keys sorted; iterate in that order.
pub fn sorted_keys(d: &Dictionary) -> Vec<String> {
    let mut v: Vec<String> = d.keys().cloned().collect();
    v.sort();
    v
}

fn match_pkg_by_pkgver(d: &Dictionary, p: &str) -> Option<String> {
    let Some(name) = pkg_name(p) else {
        error_printf(&format!("invalid pkgver: {}\n", p));
        return None;
    };
    let pkgd = d.get(&name)?.as_dictionary()?;
    let Some(pkgver) = gets(pkgd, "pkgver") else {
        error_printf("missing `pkgver` property\n");
        return None;
    };
    (pkgver == p).then_some(name)
}

fn match_pkg_by_pattern(d: &Dictionary, p: &str) -> Option<String> {
    let Some(name) = pkgpattern_name(p) else {
        if pkg_name(p).is_some() {
            return match_pkg_by_pkgver(d, p);
        }
        error_printf(&format!("invalid pkgpattern: {}\n", p));
        return None;
    };
    let pkgd = d.get(&name)?.as_dictionary()?;
    let Some(pkgver) = gets(pkgd, "pkgver") else {
        error_printf("missing `pkgver` property`\n");
        return None;
    };
    (pkgpattern_match(pkgver, p) != 0).then_some(name)
}

/// plist_find.c: xbps_find_pkg_in_dict()
pub fn find_pkg_in_dict(d: &Dictionary, pkg: &str) -> Option<String> {
    if pkgpattern_version(pkg).is_some() {
        match_pkg_by_pattern(d, pkg)
    } else if pkg_version(pkg).is_some() {
        match_pkg_by_pkgver(d, pkg)
    } else {
        d.get(pkg).and_then(|v| v.as_dictionary()).map(|_| pkg.to_string())
    }
}

/// plist_match.c: xbps_match_virtual_pkg_in_dict()
fn match_virtual_pkg_in_dict(pkgd: &Dictionary, s: &str) -> bool {
    let Some(prov) = pkgd.get("provides").and_then(|v| v.as_array()) else { return false };
    let pattern = pkgpattern_version(s).is_some();
    for v in prov.iter().filter_map(|v| v.as_string()) {
        if pattern {
            if pkgpattern_match(v, s) != 0 {
                return true;
            }
        } else if v == s || pkg_name(v).as_deref() == Some(s) {
            return true;
        }
    }
    false
}

/// plist_match.c: match_string_in_array() modes 0 (string) and 2 (pkgver vs pkgname).
pub fn match_string_in_array(arr: &[String], s: &str) -> bool {
    arr.iter().any(|x| x == s)
}
pub fn match_pkgver_in_array(arr: &[String], pkgver: &str) -> bool {
    for x in arr {
        let Some(name) = pkg_name(pkgver) else { return false };
        if &name == x {
            return true;
        }
    }
    false
}

// --------------------------------------------------------- package_state.c

/// package_state.c: xbps_pkg_state_dictionary()
pub fn pkg_state_dictionary(d: &Dictionary) -> Result<PkgState, i32> {
    let s = gets(d, "state").ok_or(EINVAL)?;
    STATES.iter().find(|(n, _)| *n == s).map(|(_, st)| *st).ok_or(EINVAL)
}

/// package_state.c: xbps_set_pkg_state_dictionary()
pub fn set_pkg_state_dictionary(d: &mut Dictionary, st: PkgState) -> i32 {
    let s = STATES.iter().find(|(_, x)| *x == st).map(|(n, _)| *n).unwrap();
    d.insert("state".into(), Value::String(s.into()));
    0
}

// ------------------------------------------------------------ plist I/O

fn read_dict(path: &str) -> Result<Dictionary, i32> {
    let bytes = fs::read(path).map_err(|e| io_errno(&e))?;
    match Value::from_reader(std::io::Cursor::new(bytes)) {
        Ok(Value::Dictionary(d)) => Ok(d),
        _ => Err(EINVAL),
    }
}

fn xml_escape(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
fn base64(data: &[u8], out: &mut String) {
    for ch in data.chunks(3) {
        let b = [ch[0], *ch.get(1).unwrap_or(&0), *ch.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        out.push(if ch.len() > 1 { B64[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if ch.len() > 2 { B64[n as usize & 63] as char } else { '=' });
    }
}

fn ext_value(v: &Value, depth: usize, out: &mut String) {
    let ind = "\t".repeat(depth);
    match v {
        Value::Dictionary(d) => {
            if d.is_empty() {
                out.push_str(&format!("{}<dict/>\n", ind));
                return;
            }
            out.push_str(&format!("{}<dict>\n", ind));
            for k in sorted_keys(d) {
                out.push_str(&format!("{}\t<key>", ind));
                xml_escape(&k, out);
                out.push_str("</key>\n");
                ext_value(&d[&k], depth + 1, out);
            }
            out.push_str(&format!("{}</dict>\n", ind));
        }
        Value::Array(a) => {
            if a.is_empty() {
                out.push_str(&format!("{}<array/>\n", ind));
                return;
            }
            out.push_str(&format!("{}<array>\n", ind));
            for x in a {
                ext_value(x, depth + 1, out);
            }
            out.push_str(&format!("{}</array>\n", ind));
        }
        Value::String(s) => {
            out.push_str(&format!("{}<string>", ind));
            xml_escape(s, out);
            out.push_str("</string>\n");
        }
        Value::Boolean(b) => out.push_str(&format!("{}<{}/>\n", ind, if *b { "true" } else { "false" })),
        Value::Integer(i) => out.push_str(&format!("{}<integer>{}</integer>\n", ind, i)),
        Value::Data(d) => {
            out.push_str(&format!("{}<data>", ind));
            base64(d, out);
            out.push_str("</data>\n");
        }
        Value::Real(r) => out.push_str(&format!("{}<real>{}</real>\n", ind, r)),
        Value::Date(d) => out.push_str(&format!("{}<date>{}</date>\n", ind, d.to_xml_format())),
        _ => {}
    }
}

/// proplib prop_dictionary_externalize_to_file(): XML, tab indent, sorted
/// keys, written to a temp file and renamed over the target.
fn write_dict(path: &str, d: &Dictionary) -> std::io::Result<()> {
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n",
    );
    ext_value(&Value::Dictionary(d.clone()), 0, &mut s);
    s.push_str("</plist>\n");
    let tmp = format!("{}.tmp", path);
    {
        let mut f = File::create(&tmp)?;
        f.write_all(s.as_bytes())?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path)
}

// ------------------------------------------------------------ path helpers

pub fn is_abs(p: &str) -> bool {
    p.starts_with('/') || std::path::Path::new(p).is_absolute()
}

pub fn join(a: &str, b: &str) -> String {
    if a.ends_with('/') || a.ends_with('\\') {
        format!("{}{}", a, b)
    } else {
        format!("{}/{}", a, b)
    }
}

/// util_path.c: xbps_path_clean() (normalises '\\' to '/' on Windows too).
pub fn path_clean(p: &str) -> String {
    let p = p.replace('\\', "/");
    let (prefix, rest) = if p.len() >= 2 && p.as_bytes()[1] == b':' {
        (p[..2].to_string(), &p[2..])
    } else {
        (String::new(), &p[..])
    };
    let abs = rest.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for c in rest.split('/') {
        match c {
            "" | "." => {}
            ".." => {
                if parts.last().map(|x| *x != "..").unwrap_or(false) {
                    parts.pop();
                } else if !abs {
                    parts.push("..");
                }
            }
            c => parts.push(c),
        }
    }
    let body = parts.join("/");
    if abs {
        format!("{}/{}", prefix, body)
    } else if body.is_empty() {
        format!("{}.", prefix)
    } else {
        format!("{}{}", prefix, body)
    }
}

fn uname_machine() -> String {
    // xbps_init(): uname(2).machine (+ "-musl" on musl builds)
    let m = match std::env::consts::ARCH {
        "x86" => "i686",
        "arm" => "armv7l",
        other => other,
    };
    if cfg!(target_env = "musl") {
        format!("{}-musl", m)
    } else {
        m.to_string()
    }
}
