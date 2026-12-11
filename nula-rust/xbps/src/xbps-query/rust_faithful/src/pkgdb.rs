use plist::{Dictionary, Value};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::error::{Result, XbpsQueryError};
use crate::xbps::*;
use crate::xbps_error_printf;
use crate::xbps_warn_printf;
use crate::xbps_dbg_printf;
use crate::xbps_verbose_printf;

pub const XBPS_PKGDB: &str = "pkgdb-0.38.plist";
pub const XBPS_META_PATH: &str = "var/db/xbps";
pub const XBPS_SYSCONF_PATH: &str = "etc/xbps.d";
pub const XBPS_SYSDEFCONF_PATH: &str = "usr/share/xbps.d";

pub static DEBUG_LEVEL: AtomicU32 = AtomicU32::new(0);
pub static VERBOSE_LEVEL: AtomicU32 = AtomicU32::new(0);

pub struct PkgDb {
    rootdir: String,
    confdir: String,
    sysconfdir: String,
    metadir: String,
    flags: u32,
    pkgdb_plist: Option<String>,
    pkgdb: Option<Dictionary>,
    vpkgd: BTreeMap<String, BTreeMap<String, String>>,
    ignored_pkgs: Option<Vec<String>>,
    noextract: Option<Vec<String>>,
    errno: i32,
}

impl PkgDb {
    pub fn new(rootdir: Option<&str>, confdir: Option<&str>, cachedir: Option<&str>, flags: u32) -> Result<Self> {
        let mut db = PkgDb {
            rootdir: String::new(),
            confdir: String::new(),
            sysconfdir: String::new(),
            metadir: String::new(),
            flags,
            pkgdb_plist: None,
            pkgdb: None,
            vpkgd: BTreeMap::new(),
            ignored_pkgs: None,
            noextract: None,
            errno: 0,
        };

        if let Some(r) = rootdir {
            db.rootdir = r.replace('\\', "/");
        }
        if let Some(c) = confdir {
            db.confdir = c.replace('\\', "/");
        }
        if let Some(c) = cachedir {
            // cachedir is stored but not used in this implementation
            let _ = c;
        }

        db.init()?;
        Ok(db)
    }

    fn init(&mut self) -> Result<()> {
        if self.flags & XBPS_FLAG_DEBUG != 0 {
            DEBUG_LEVEL.store(1, Ordering::Relaxed);
        }
        if self.flags & XBPS_FLAG_VERBOSE != 0 {
            VERBOSE_LEVEL.store(1, Ordering::Relaxed);
        }

        let cwd = std::env::current_dir()
            .map(|c| c.to_string_lossy().replace('\\', "/"))
            .map_err(XbpsQueryError::Io)?;

        // rootdir
        if self.rootdir.is_empty() {
            self.rootdir = "/".into();
        } else if !is_abs(&self.rootdir) {
            self.rootdir = format!("{}/{}", cwd, self.rootdir);
        }
        self.rootdir = path_clean(&self.rootdir);

        // confdir
        if self.confdir.is_empty() {
            self.confdir = format!("{}/{}", self.rootdir, XBPS_SYSCONF_PATH);
        } else if !is_abs(&self.confdir) {
            self.confdir = format!("{}/{}", self.rootdir, self.confdir);
        }
        self.confdir = path_clean(&self.confdir);

        // sysconfdir
        self.sysconfdir = path_clean(&format!("{}/{}", self.rootdir, XBPS_SYSDEFCONF_PATH));

        // metadir
        self.metadir = path_clean(&format!("{}/{}", self.rootdir, XBPS_META_PATH));

        self.parse_dirs()?;

        xbps_dbg_printf!("rootdir={}\n", self.rootdir);
        xbps_dbg_printf!("metadir={}\n", self.metadir);
        xbps_dbg_printf!("confdir={}\n", self.confdir);
        xbps_dbg_printf!("sysconfdir={}\n", self.sysconfdir);

        Ok(())
    }

    fn parse_dirs(&mut self) -> Result<()> {
        let mut files: BTreeMap<String, PathBuf> = BTreeMap::new();
        for dir in [&self.sysconfdir, &self.confdir] {
            if let Ok(rd) = fs::read_dir(hp(dir)) {
                for e in rd.flatten() {
                    let name = e.file_name().to_string_lossy().into_owned();
                    if name.ends_with(".conf") {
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
        Ok(())
    }

    pub fn pkgdb_init(&mut self) -> Result<()> {
        if self.pkgdb.is_some() {
            return Ok(());
        }
        if self.pkgdb_plist.is_none() {
            self.pkgdb_plist = Some(format!("{}/{}", self.metadir, XBPS_PKGDB));
        }
        self.pkgdb_update(false, true)?;
        self.pkgdb_map_names()?;
        self.pkgdb_map_vpkgs();
        xbps_dbg_printf!("[pkgdb] initialized ok.\n");
        Ok(())
    }

    fn pkgdb_update(&mut self, flush: bool, update: bool) -> Result<()> {
        if self.pkgdb.is_some() && !flush && !update {
            return Ok(());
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
                        return Err(XbpsQueryError::InvalidArgument(format!("failed to write pkgdb: {}", strerror(e))));
                    }
                }
            }
        }

        if !update {
            return Ok(());
        }

        match dict_internalize(&plist) {
            Ok(d) => self.pkgdb = Some(d),
            Err(e) => {
                if e == ENOENT {
                    self.pkgdb = Some(Dictionary::new());
                } else {
                    xbps_error_printf!("cannot access to pkgdb: {}\n", strerror(e));
                    self.errno = e;
                    return Err(XbpsQueryError::PkgDb(crate::error::PkgDbError::System(e)));
                }
            }
        }
        Ok(())
    }

    fn pkgdb_map_names(&mut self) -> Result<()> {
        let pkgdb = self.pkgdb.as_mut().unwrap();
        let mut keys: Vec<String> = pkgdb.keys().cloned().collect();
        keys.sort();
        for k in keys {
            let Some(pkgd) = pkgdb.get_mut(&k).and_then(|v| v.as_dictionary_mut()) else { continue };
            let Some(pkgver) = dget_str(pkgd, "pkgver").map(|s| s.to_string()) else { continue };
            let Some(name) = pkg_name(&pkgver) else { return Err(XbpsQueryError::PkgDb(crate::error::PkgDbError::InvalidData("invalid pkgver".into()))) };
            pkgd.insert("pkgname".into(), Value::String(name));
        }
        Ok(())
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

    pub fn pkgdb_get_pkg(&mut self, pkg: &str) -> Option<String> {
        let _ = self.pkgdb_init();
        let r = find_pkg_in_dict(self.pkgdb.as_ref().unwrap(), pkg, &mut self.errno);
        if r.is_none() {
            self.errno = ENOENT;
        }
        r
    }

    pub fn pkgdb_get_virtualpkg(&mut self, vpkg: &str) -> Option<String> {
        let _ = self.pkgdb_init();
        self.find_virtualpkg_in_pkgdb(vpkg)
    }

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

    pub fn pkgdb_get_pkg_files(&mut self, pkg: &str) -> Option<Dictionary> {
        let key = self.pkgdb_get_pkg(pkg)?;
        let pkgd = self.pkgd(&key)?;
        let pkgname = pkgd.get("pkgname")?.as_string()?;
        // Files are stored as .{pkgname}-files.plist in metadir
        let files_plist = format!("{}/.{}-files.plist", self.metadir, pkgname);
        dict_internalize(&files_plist).ok()
    }

    /// Get the package's own run-time dependencies (forward dependencies)
    pub fn pkgdb_get_pkg_deps(&mut self, pkg: &str) -> Option<Vec<String>> {
        let _ = self.pkgdb_init();
        let key = self.pkgdb_get_pkg(pkg)?;
        let pkgd = self.pkgd(&key)?;
        if let Some(run_depends) = dget_array(pkgd, "run_depends") {
            Some(run_depends.iter().filter_map(|v| v.as_string().map(|s| s.to_string())).collect())
        } else {
            Some(Vec::new())
        }
    }

    /// Get reverse dependencies: packages that depend on the given package
    pub fn pkgdb_get_pkg_revdeps(&mut self, pkg: &str) -> Option<Vec<String>> {
        let _ = self.pkgdb_init();
        // revdeps are looked up by package *name* (generate_full_revdeps_tree)
        let pkg = match self.pkgdb_get_pkg(pkg) {
            Some(key) => self.pkgd(&key).and_then(|d| dget_str(d, "pkgver"))
                .and_then(pkg_name).unwrap_or(key),
            None => return None,
        };
        let pkg = pkg.as_str();
        let pkgdb = self.pkgdb.as_ref().unwrap();
        let mut revdeps = Vec::new();
        let mut keys: Vec<&String> = pkgdb.keys().collect();
        keys.sort();
        for k in keys {
            let Some(pkgd) = pkgdb.get(k).and_then(|v| v.as_dictionary()) else { continue };
            if let Some(run_depends) = dget_array(pkgd, "run_depends") {
                let Some(pkgver) = dget_str(pkgd, "pkgver") else { continue };
                for dep in run_depends {
                    let dep_str = dep.as_string().unwrap_or("");
                    // Extract package name from dependency (e.g., "bar" from "bar>=1.0")
                    let dep_name = pkgpattern_name(dep_str).unwrap_or_else(|| pkg_name(dep_str).unwrap_or_else(|| dep_str.to_string()));
                    // Check if dependency matches the given package name
                    if dep_name == pkg {
                        revdeps.push(pkgver.to_string());
                        break;
                    }
                }
            }
        }
        Some(revdeps)
    }

    /// xbps_pkgdb_get_pkg_fulldeptree() (shared port in xbps-depgraph).
    pub fn pkgdb_get_pkg_fulldeptree(&mut self, pkg: &str) -> Option<Vec<String>> {
        let _ = self.pkgdb_init();
        let key = self.pkgdb_get_pkg(pkg).or_else(|| self.pkgdb_get_virtualpkg(pkg))?;
        let root = node_of(&key, self.pkgd(&key)?);
        let db = self.pkgdb.as_ref()?;
        let lookup = |dep: &str| -> Option<xbps_depgraph::fulldeptree::PkgNode> {
            let mut errno = 0;
            if let Some(k) = find_pkg_in_dict(db, dep, &mut errno) {
                return db.get(&k).and_then(|v| v.as_dictionary()).map(|d| node_of(&k, d));
            }
            // virtual package: first (sorted) package whose provides matches
            let mut keys: Vec<&String> = db.keys().collect();
            keys.sort();
            keys.into_iter().find_map(|k| {
                let d = db.get(k)?.as_dictionary()?;
                let prov = dget_array(d, "provides")?;
                match_virtual_pkg_in_array(prov, dep).then(|| node_of(k, d))
            })
        };
        xbps_depgraph::fulldeptree::fulldeptree(lookup, &root, false).ok()
    }

    pub fn pkgdb_foreach_cb<F>(&mut self, mut cb: F) -> Result<()>
    where
        F: FnMut(&Dictionary, &str) -> Result<bool>,
    {
        let _ = self.pkgdb_init();
        let pkgdb = self.pkgdb.as_ref().unwrap();
        let mut keys: Vec<&String> = pkgdb.keys().collect();
        keys.sort();
        for k in keys {
            let Some(pkgd) = pkgdb.get(k).and_then(|v| v.as_dictionary()) else { continue };
            if pkgd.get("pkgver").is_none() {
                continue; // _XBPS_ALTERNATIVES_
            }
            let done = cb(pkgd, k)?;
            if done {
                break;
            }
        }
        Ok(())
    }

    pub fn pkgdb_foreach_cb_multi<F>(&mut self, mut cb: F) -> Result<()>
    where
        F: FnMut(&Dictionary, &str) -> Result<bool>,
    {
        self.pkgdb_foreach_cb(cb)
    }

    pub fn rootdir(&self) -> &str {
        &self.rootdir
    }

    pub fn metadir(&self) -> &str {
        &self.metadir
    }

    pub fn flags(&self) -> u32 {
        self.flags
    }

    pub fn errno(&self) -> i32 {
        self.errno
    }
}

/// xbps_find_pkg_in_dict(): returns key.
fn find_pkg_in_dict(d: &Dictionary, pkg: &str, errno: &mut i32) -> Option<String> {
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

fn match_virtual_pkg_in_array(a: &[Value], s: &str) -> bool {
    if pkgversion_or_pattern(s) {
        a.iter().any(|dep| pkgpattern_match(s, dep.as_string().unwrap_or("")) != 0)
            || a.iter().any(|dep| pkgpattern_match(dep.as_string().unwrap_or(""), s) != 0)
    } else if pkg_version(s).is_some() {
        a.iter().any(|dep| dep.as_string() == Some(s))
    } else {
        a.iter().any(|dep| pkg_name(dep.as_string().unwrap_or("")).as_deref() == Some(s))
    }
}

fn pkgversion_or_pattern(s: &str) -> bool {
    pkgpattern_version(s).is_some()
}

// ---------------------------------------------------------------------------
// Utility functions (re-exported from xbps-pkgdb's xbps.rs)
// ---------------------------------------------------------------------------

fn hp(s: &str) -> PathBuf {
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

fn is_abs(s: &str) -> bool {
    s.starts_with('/') || Path::new(s).is_absolute()
}

fn path_clean(s: &str) -> String {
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
        let r = &s[2..];
        return (format!("{}/", &s[..2]), r.trim_start_matches('/'));
    }
    if s.starts_with('/') {
        return ("/".into(), &s[1..]);
    }
    (String::new(), s)
}

fn dict_internalize(path: &str) -> std::result::Result<Dictionary, i32> {
    let data = fs::read(hp(path)).map_err(|e| errno_of(&e))?;
    match Value::from_reader_xml(std::io::Cursor::new(data)) {
        Ok(Value::Dictionary(d)) => Ok(d),
        _ => Err(EINVAL),
    }
}

fn dict_externalize(d: &Dictionary, path: &str) -> std::result::Result<(), i32> {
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

fn dget_str<'a>(d: &'a Dictionary, k: &str) -> Option<&'a str> {
    d.get(k).and_then(|v| v.as_string())
}

fn dget_bool(d: &Dictionary, k: &str) -> Option<bool> {
    d.get(k).and_then(|v| v.as_boolean())
}

fn dget_dict<'a>(d: &'a Dictionary, k: &str) -> Option<&'a Dictionary> {
    d.get(k).and_then(|v| v.as_dictionary())
}

fn dget_array<'a>(d: &'a Dictionary, k: &str) -> Option<&'a Vec<Value>> {
    d.get(k).and_then(|v| v.as_array())
}

fn errno_of(e: &std::io::Error) -> i32 {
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

fn strerror(e: i32) -> &'static str {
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

mod xbps {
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
    pub const XBPS_FLAG_VERBOSE: u32 = 1 << 0;
    pub const XBPS_FLAG_DEBUG: u32 = 1 << 1;
    pub const XBPS_FLAG_IGNORE_CONF_REPOS: u32 = 1 << 8;
    pub const XBPS_FLAG_REPOS_MEMSYNC: u32 = 1 << 10;
    pub const XBPS_FLAG_USE_STAGE: u32 = 1 << 17;
}
fn node_of(key: &str, d: &Dictionary) -> xbps_depgraph::fulldeptree::PkgNode {
    let strs = |k: &str| -> Vec<String> {
        dget_array(d, k)
            .map(|a| a.iter().filter_map(|v| v.as_string().map(String::from)).collect())
            .unwrap_or_default()
    };
    xbps_depgraph::fulldeptree::PkgNode {
        pkgname: key.to_string(),
        pkgver: dget_str(d, "pkgver").unwrap_or("").to_string(),
        run_depends: strs("run_depends"),
        provides: strs("provides"),
    }
}
