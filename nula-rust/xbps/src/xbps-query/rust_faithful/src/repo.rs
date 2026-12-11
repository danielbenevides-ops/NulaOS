use std::collections::HashMap;
use std::path::PathBuf;

use crate::error::{Result, XbpsQueryError};
use crate::xbps::*;

pub struct Repository {
    pub uri: String,
    pub index: plist::Dictionary,
    pub staged: plist::Dictionary,
    pub meta: plist::Dictionary,
    pub is_signed: bool,
}

pub struct RepoPool {
    pub repositories: Vec<Repository>,
}

impl RepoPool {
    pub fn new(repositories: &[String], rootdir: &str, _cachedir: &str, flags: u32) -> Result<Self> {
        Self::with_confdir(repositories, rootdir, None, flags)
    }

    /// Repositories given on the command line come first; unless
    /// `-i/--ignore-conf-repos` was given, the `repository=` entries of
    /// xbps.d follow (like xbps_rpool_init()).
    pub fn with_confdir(repositories: &[String], rootdir: &str, confdir: Option<&str>, flags: u32) -> Result<Self> {
        let mut uris: Vec<String> = repositories.to_vec();
        if flags & XBPS_FLAG_IGNORE_CONF_REPOS == 0 {
            for r in conf_repositories(rootdir, confdir) {
                if !uris.contains(&r) {
                    uris.push(r);
                }
            }
        }
        let arch = repo_arch();
        let mut repos = Vec::new();
        for uri in &uris {
            if flags & XBPS_FLAG_DEBUG != 0 {
                eprintln!("[DEBUG] [rpool] registered repository `{}'", uri);
            }
            let repo = Self::load_repository(uri, &arch)?;
            repos.push(repo);
        }
        Ok(RepoPool { repositories: repos })
    }

    fn load_repository(uri: &str, arch: &str) -> Result<Repository> {
        let base = uri.strip_prefix("file://").unwrap_or(uri).trim_end_matches('/');
        // <repo>/<arch>-repodata: a (zstd-compressed) tar archive holding
        // index.plist, index-meta.plist and stage.plist.
        let repodata = format!("{}/{}-repodata", base, arch);
        let (index, staged, meta) = match read_repodata(&repodata) {
            Some(t) => t,
            None => {
                // legacy/unpacked layout: plain plist files in the directory
                let get = |name: &str| dict_internalize(&format!("{}/{}", base, name)).ok().unwrap_or_default();
                (get("index.plist"), get("stage.plist"), get("index-meta.plist"))
            }
        };

        let is_signed = meta.get("signature").is_some();
        // The on-disk index is keyed by pkgname; the rest of xbps-query
        // walks repositories by pkgver, so re-key it and add "pkgname" and
        // "repository" like xbps_repo_get_pkg() does.
        let index = rekey_by_pkgver(index, uri);
        let staged = rekey_by_pkgver(staged, uri);

        Ok(Repository {
            uri: uri.to_string(),
            index,
            staged,
            meta,
            is_signed,
        })
    }

    pub fn foreach<F>(&self, mut f: F) -> Result<()>
    where
        F: FnMut(&Repository) -> Result<bool>,
    {
        for repo in &self.repositories {
            let done = f(repo)?;
            if done {
                break;
            }
        }
        Ok(())
    }

    /// xbps_rpool_get_pkg(): `pkg` may be a pkgname, a pkgver or a pattern;
    /// the first repository with a match wins.
    pub fn get_pkg(&self, pkg: &str) -> Option<&plist::Dictionary> {
        let is_pattern = pkg.contains(|c| "<>*?[]".contains(c));
        let matches = |d: &plist::Dictionary| -> bool {
            let pkgver = d.get("pkgver").and_then(|v| v.as_string()).unwrap_or("");
            if is_pattern {
                pkgpattern_match(pkgver, pkg) == 1
            } else if pkg_name(pkg).is_some() {
                pkgver == pkg
            } else {
                d.get("pkgname").and_then(|v| v.as_string()) == Some(pkg)
            }
        };
        for repo in &self.repositories {
            for dict in [&repo.index, &repo.staged] {
                if let Some(d) = dict.values().filter_map(|v| v.as_dictionary()).find(|d| matches(d)) {
                    return Some(d);
                }
            }
        }
        None
    }

    pub fn get_virtualpkg(&self, pkg: &str) -> Option<&plist::Dictionary> {
        for repo in &self.repositories {
            for (_, val) in &repo.index {
                if let Some(pkgd) = val.as_dictionary() {
                    if let Some(provides) = pkgd.get("provides").and_then(|v| v.as_array()) {
                        for v in provides {
                            if v.as_string() == Some(pkg) {
                                return Some(pkgd);
                            }
                        }
                    }
                    if let Some(provides) = pkgd.get("provides").and_then(|v| v.as_array()) {
                        for v in provides {
                            if pkgpattern_match(v.as_string().unwrap_or(""), pkg) != 0 {
                                return Some(pkgd);
                            }
                        }
                    }
                }
            }
        }
        None
    }

    /// xbps_rpool_get_pkg_revdeps() (repo.c revdeps_match): packages whose
    /// run_depends match the target's pkgver (or one of its provides).
    pub fn get_pkg_revdeps(&self, pkg: &str) -> Option<Vec<String>> {
        let target = self.get_pkg(pkg).or_else(|| self.get_virtualpkg(pkg))?.clone();
        let tpkgver = target.get("pkgver").and_then(|v| v.as_string()).unwrap_or("").to_string();
        let provides: Vec<String> = target.get("provides").and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_string().map(String::from)).collect())
            .unwrap_or_default();
        let vpkg = provides.iter().find(|v| pkg_name(v).as_deref() == Some(pkg)).cloned();
        let mut revdeps: Vec<String> = Vec::new();
        for repo in &self.repositories {
            for (pkgver, val) in &repo.index {
                let Some(pkgd) = val.as_dictionary() else { continue };
                if *pkgver == tpkgver {
                    continue;
                }
                let Some(deps) = pkgd.get("run_depends").and_then(|v| v.as_array()) else { continue };
                let hit = |s: &str| deps.iter().any(|d| pkgpattern_match(s, d.as_string().unwrap_or("")) == 1);
                let matched = match &vpkg {
                    Some(v) => hit(v),
                    None => provides.iter().any(|v| hit(v)) || hit(&tpkgver),
                };
                if matched && !revdeps.contains(pkgver) {
                    revdeps.push(pkgver.clone());
                }
            }
        }
        Some(revdeps)
    }

    /// xbps_rpool_get_pkg_fulldeptree() (shared port in xbps-depgraph).
    pub fn get_pkg_fulldeptree(&self, pkg: &str) -> Option<Vec<String>> {
        let root = self.get_pkg(pkg).or_else(|| self.get_virtualpkg(pkg))?;
        let lookup = |dep: &str| self.get_pkg(dep).or_else(|| self.get_virtualpkg(dep)).map(node_of);
        xbps_depgraph::fulldeptree::fulldeptree(lookup, &node_of(root), true).ok()
    }

    /// Path of a package's binary file in a local repository.
    pub fn binpkg_path(&self, pkgd: &plist::Dictionary) -> Option<String> {
        let repo = pkgd.get("repository").and_then(|v| v.as_string())?;
        let pkgver = pkgd.get("pkgver").and_then(|v| v.as_string())?;
        let arch = pkgd.get("architecture").and_then(|v| v.as_string())?;
        let base = repo.strip_prefix("file://").unwrap_or(repo).trim_end_matches('/');
        Some(format!("{}/{}.{}.xbps", base, pkgver, arch))
    }
}

fn dict_internalize(path: &str) -> std::result::Result<plist::Dictionary, i32> {
    // Handle file:// URIs on Windows
    let path = if path.starts_with("file://") {
        let p = &path[7..];
        #[cfg(windows)]
        {
            // Windows file:// URIs may have leading slash: /H:/path -> H:/path
            if p.starts_with('/') && p.len() >= 3 && p.as_bytes()[2] == b':' {
                &p[1..]
            } else {
                p
            }
        }
        #[cfg(not(windows))]
        {
            p
        }
    } else {
        path
    };
    let data = std::fs::read(path).map_err(|e| errno_of(&e))?;
    match plist::Value::from_reader_xml(std::io::Cursor::new(data)) {
        Ok(plist::Value::Dictionary(d)) => Ok(d),
        _ => Err(EINVAL),
    }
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
        _ => EIO,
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
}
/// Architecture used for `<arch>-repodata` (XBPS_TARGET_ARCH, XBPS_ARCH,
/// otherwise the machine name).
fn repo_arch() -> String {
    for var in ["XBPS_TARGET_ARCH", "XBPS_ARCH"] {
        if let Ok(a) = std::env::var(var) {
            if !a.is_empty() {
                return a;
            }
        }
    }
    match std::env::consts::ARCH {
        "x86" => "i686".to_string(),
        a => a.to_string(),
    }
}

/// `repository=` entries from `<rootdir>/usr/share/xbps.d` and the confdir
/// (default `<rootdir>/etc/xbps.d`); confdir files override sysconfdir
/// files with the same name and files are read in name order.
fn conf_repositories(rootdir: &str, confdir: Option<&str>) -> Vec<String> {
    let root = rootdir.trim_end_matches('/');
    let confdir = match confdir {
        Some(c) if c.starts_with('/') => c.to_string(),
        Some(c) => format!("{}/{}", root, c),
        None => format!("{}/etc/xbps.d", root),
    };
    let sysconfdir = format!("{}/usr/share/xbps.d", root);
    let mut files: std::collections::BTreeMap<String, PathBuf> = Default::default();
    for dir in [sysconfdir.as_str(), confdir.as_str()] {
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.ends_with(".conf") {
                    files.insert(name, e.path());
                }
            }
        }
    }
    let mut out = Vec::new();
    for path in files.values() {
        let Ok(text) = std::fs::read_to_string(path) else { continue };
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            if let Some(rest) = line.strip_prefix("repository") {
                if let Some(v) = rest.trim_start().strip_prefix('=') {
                    let v = v.trim();
                    if !v.is_empty() && !out.iter().any(|x: &String| x == v) {
                        out.push(v.to_string());
                    }
                }
            }
        }
    }
    out
}

/// Abre um arquivo que pode estar comprimido com zstd e devolve um leitor em fluxo.
/// NulaOS: libzstd via crate zstd (~2,5x mais rápido que o ruzstd) e sem carregar o
/// arquivo inteiro nem o tar descomprimido na memória.
fn open_maybe_zstd(path: &str) -> Option<Box<dyn std::io::Read>> {
    use std::io::{BufRead, BufReader};
    let mut f = BufReader::with_capacity(1 << 16, std::fs::File::open(path).ok()?);
    let is_zstd = f.fill_buf().ok()?.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]);
    if is_zstd {
        Some(Box::new(zstd::stream::read::Decoder::with_buffer(f).ok()?))
    } else {
        Some(Box::new(f))
    }
}

/// Read index.plist, stage.plist and index-meta.plist from a repodata archive.
fn read_repodata(path: &str) -> Option<(plist::Dictionary, plist::Dictionary, plist::Dictionary)> {
    use std::io::Read;
    let mut ar = tar::Archive::new(open_maybe_zstd(path)?);
    let mut index = plist::Dictionary::new();
    let mut stage = plist::Dictionary::new();
    let mut meta = plist::Dictionary::new();
    for entry in ar.entries().ok()? {
        let mut entry = entry.ok()?;
        let name = entry.path().ok()?.to_string_lossy().trim_start_matches("./").to_string();
        let slot = match name.as_str() {
            "index.plist" => &mut index,
            "stage.plist" => &mut stage,
            "index-meta.plist" => &mut meta,
            _ => continue,
        };
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf).ok()?;
        if buf.is_empty() {
            continue; // empty dictionary is stored as a 0-byte member
        }
        if let Some(d) = plist::Value::from_reader(std::io::Cursor::new(buf)).ok()?.into_dictionary() {
            *slot = d;
        }
    }
    Some((index, stage, meta))
}

fn node_of(d: &plist::Dictionary) -> xbps_depgraph::fulldeptree::PkgNode {
    let strs = |k: &str| -> Vec<String> {
        d.get(k).and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_string().map(String::from)).collect())
            .unwrap_or_default()
    };
    xbps_depgraph::fulldeptree::PkgNode {
        pkgname: d.get("pkgname").and_then(|v| v.as_string()).unwrap_or("").to_string(),
        pkgver: d.get("pkgver").and_then(|v| v.as_string()).unwrap_or("").to_string(),
        run_depends: strs("run_depends"),
        provides: strs("provides"),
    }
}

/// Re-key a repository index from pkgname to pkgver, adding "pkgname" and
/// "repository" to each package dictionary.
fn rekey_by_pkgver(d: plist::Dictionary, uri: &str) -> plist::Dictionary {
    let mut out = plist::Dictionary::new();
    for (key, val) in d {
        let plist::Value::Dictionary(mut pkgd) = val else { continue };
        let pkgver = pkgd.get("pkgver").and_then(|v| v.as_string()).map(String::from);
        let Some(pkgver) = pkgver else {
            out.insert(key, plist::Value::Dictionary(pkgd));
            continue;
        };
        if !pkgd.contains_key("pkgname") {
            let name = pkg_name(&pkgver).unwrap_or_else(|| key.clone());
            pkgd.insert("pkgname".into(), plist::Value::String(name));
        }
        pkgd.insert("repository".into(), plist::Value::String(uri.to_string()));
        out.insert(pkgver, plist::Value::Dictionary(pkgd));
    }
    out
}

/// Read a member (e.g. "files.plist") of a binary package as a dictionary.
pub fn binpkg_plist(path: &str, member: &str) -> Option<plist::Dictionary> {
    use std::io::Read;
    // lê em fluxo e para no membro pedido: o files.plist fica no começo do .xbps,
    // então não precisa descomprimir o pacote inteiro
    let mut ar = tar::Archive::new(open_maybe_zstd(path)?);
    for entry in ar.entries().ok()? {
        let mut entry = entry.ok()?;
        let name = entry.path().ok()?.to_string_lossy().trim_start_matches("./").to_string();
        if name == member {
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf).ok()?;
            return plist::Value::from_reader(std::io::Cursor::new(buf)).ok()?.into_dictionary();
        }
    }
    None
}
