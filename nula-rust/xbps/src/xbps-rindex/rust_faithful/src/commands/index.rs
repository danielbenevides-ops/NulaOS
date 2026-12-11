//! Index manipulation: add (bin/xbps-rindex/index-add.c) and clean
//! (bin/xbps-rindex/index-clean.c), ported to plain Rust on top of
//! `crate::repodata`. Return values follow the C code: EXIT_SUCCESS (0) or
//! EXIT_FAILURE (1).

use crate::repodata::{self, dict_str, Repo};
use plist::{Dictionary, Value};
use std::path::Path;
use xbps_depgraph::version::cmpver;

const EXIT_SUCCESS: i32 = 0;
const EXIT_FAILURE: i32 = 1;

fn strerror(e: &std::io::Error) -> String {
    match e.raw_os_error() {
        Some(n) => unsafe { std::ffi::CStr::from_ptr(libc::strerror(n)) }
            .to_string_lossy()
            .into_owned(),
        None => e.to_string(),
    }
}

fn shlibs(pkg: Option<&Value>, key: &str) -> Vec<String> {
    pkg.and_then(|p| p.as_dictionary())
        .and_then(|d| d.get(key))
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|s| s.as_string().map(String::from)).collect())
        .unwrap_or_default()
}

/// repodata_commit(): move the stage into the index unless that would leave
/// shared libraries required by other packages unprovided.
fn repodata_commit(
    repodir: &str,
    repoarch: &str,
    index: &mut Dictionary,
    stage: Dictionary,
    meta: Option<&Dictionary>,
    compression: Option<&str>,
) -> std::io::Result<()> {
    if stage.is_empty() {
        return Ok(());
    }
    // old shlib-provides of the packages being replaced: shlib -> pkgname
    let mut oldshlibs: Vec<(String, String)> = Vec::new();
    for pkgname in stage.keys() {
        for shlib in shlibs(index.get(pkgname), "shlib-provides") {
            oldshlibs.retain(|(s, _)| *s != shlib);
            oldshlibs.push((shlib, pkgname.clone()));
        }
    }
    // users of those shlibs: shlib -> [pkgname]
    let mut usedshlibs: Vec<(String, Vec<String>)> = Vec::new();
    for pkgname in index.keys() {
        let pkg = stage.get(pkgname).or_else(|| index.get(pkgname));
        for shlib in shlibs(pkg, "shlib-requires") {
            if !oldshlibs.iter().any(|(s, _)| *s == shlib) {
                continue;
            }
            match usedshlibs.iter_mut().find(|(s, _)| *s == shlib) {
                Some((_, users)) => users.push(pkgname.clone()),
                None => usedshlibs.push((shlib, vec![pkgname.clone()])),
            }
        }
    }
    // shlibs still provided by index packages not being replaced
    for (pkgname, pkg) in index.iter() {
        if stage.contains_key(pkgname) {
            continue;
        }
        for shlib in shlibs(Some(pkg), "shlib-provides") {
            usedshlibs.retain(|(s, _)| *s != shlib);
        }
    }
    // shlibs provided by the stage
    for pkg in stage.values() {
        for shlib in shlibs(Some(pkg), "shlib-provides") {
            usedshlibs.retain(|(s, _)| *s != shlib);
        }
    }

    let mut keys: Vec<&String> = stage.keys().collect();
    keys.sort();
    if !usedshlibs.is_empty() {
        println!("Inconsistent shlibs:");
        usedshlibs.sort();
        for (shlib, users) in &usedshlibs {
            let provider = oldshlibs
                .iter()
                .find(|(s, _)| s == shlib)
                .map(|(_, p)| p.as_str())
                .unwrap_or("(null)");
            println!("  {} (provided by: {}; used by: {})", shlib, provider, users.join(", "));
        }
        for k in &keys {
            let pkg = stage[*k].as_dictionary();
            let pkgver = pkg.and_then(|d| dict_str(d, "pkgver")).unwrap_or("");
            let arch = pkg.and_then(|d| dict_str(d, "architecture")).unwrap_or("");
            println!("stage: added `{}' ({})", pkgver, arch);
        }
        repodata::repodata_flush(repodir, repoarch, index, Some(&stage), meta, compression)
    } else {
        for k in &keys {
            let pkg = stage[*k].clone();
            {
                let d = pkg.as_dictionary();
                let pkgver = d.and_then(|d| dict_str(d, "pkgver")).unwrap_or("");
                let arch = d.and_then(|d| dict_str(d, "architecture")).unwrap_or("");
                println!("index: added `{}' ({}).", pkgver, arch);
            }
            index.insert((*k).clone(), pkg);
        }
        repodata::repodata_flush(repodir, repoarch, index, None, meta, compression)
    }
}

/// index_add_pkg(). Err(()) is a fatal error (C: r < 0).
fn index_add_pkg(index: &Dictionary, stage: &mut Dictionary, file: &str, force: bool) -> Result<(), ()> {
    let mut binpkgd = match repodata::fetch_props_plist(file) {
        Some(d) => d,
        None => {
            eprintln!("ERROR: index: failed to read props.plist metadata for `{}', skipping!", file);
            return Ok(());
        }
    };
    let arch = dict_str(&binpkgd, "architecture").unwrap_or("").to_string();
    let pkgver = dict_str(&binpkgd, "pkgver").unwrap_or("").to_string();
    if !repodata::pkg_arch_match(&arch) {
        eprintln!("index: ignoring {}, unmatched arch ({})", pkgver, arch);
        return Ok(());
    }
    let pkgname = match repodata::pkg_name(&pkgver) {
        Some(n) => n,
        None => {
            eprintln!("ERROR: index: invalid pkgver `{}' in {}", pkgver, file);
            return Err(());
        }
    };

    let curpkgd = stage
        .get(&pkgname)
        .or_else(|| index.get(&pkgname))
        .and_then(|v| v.as_dictionary());
    if let (Some(cur), false) = (curpkgd, force) {
        let opkgver = dict_str(cur, "pkgver").unwrap_or("");
        let mut cmp = cmpver(&pkgver, opkgver);
        if cmp < 0 && repodata::pkg_reverts(&binpkgd, opkgver) {
            cmp = 1;
        } else if cmp > 0 && repodata::pkg_reverts(cur, &pkgver) {
            cmp = -1;
        }
        if cmp <= 0 {
            eprintln!("index: skipping `{}' ({}), already registered.", pkgver, arch);
            return Ok(());
        }
    }

    let sha256 = match repodata::file_sha256(file) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("ERROR: index: {}: {}", file, strerror(&e));
            return Err(());
        }
    };
    let size = match std::fs::metadata(file) {
        Ok(m) => m.len(),
        Err(e) => {
            eprintln!("ERROR: index: {}: {}", file, strerror(&e));
            return Err(());
        }
    };
    binpkgd.insert("filename-sha256".into(), Value::String(sha256));
    binpkgd.insert("filename-size".into(), Value::Integer(size.into()));
    binpkgd.remove("pkgname");
    binpkgd.remove("version");
    binpkgd.remove("packaged-with");

    stage.insert(pkgname, Value::Dictionary(binpkgd));
    Ok(())
}

/// index_add(): `xbps-rindex -a pkg.xbps ...` — the repository is the
/// directory of the first package.
pub fn index_add(files: &[String], force: bool, compression: Option<&str>) -> i32 {
    let repodir = match Path::new(&files[0]).parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_string_lossy().into_owned(),
        _ => ".".to_string(),
    };
    let repoarch = repodata::repo_arch();

    let lock = match repodata::repo_lock(&repodir, &repoarch) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("ERROR: xbps-rindex: cannot lock repository {}: {}", repodir, strerror(&e));
            return EXIT_FAILURE;
        }
    };
    let repo = match repodata::repo_open(&repodir, &repoarch) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("ERROR: failed to open repodata: {}: {}", repodir, strerror(&e));
            repodata::repo_unlock(&repodir, &repoarch, lock);
            return EXIT_FAILURE;
        }
    };
    let (mut index, mut stage, meta) = match repo {
        Some(Repo { index, stage, idxmeta, .. }) => (index, stage, idxmeta),
        None => (Dictionary::new(), Dictionary::new(), None),
    };

    for f in files {
        if index_add_pkg(&index, &mut stage, f, force).is_err() {
            repodata::repo_unlock(&repodir, &repoarch, lock);
            return EXIT_FAILURE;
        }
    }

    if let Err(e) = repodata_commit(&repodir, &repoarch, &mut index, stage, meta.as_ref(), compression) {
        eprintln!("ERROR: failed to write repodata: {}", strerror(&e));
        repodata::repo_unlock(&repodir, &repoarch, lock);
        return EXIT_FAILURE;
    }
    println!("index: {} packages registered.", index.len());
    repodata::repo_unlock(&repodir, &repoarch, lock);
    EXIT_SUCCESS
}

/// idx_cleaner_cb() over every entry of `dict`.
fn clean_dict(repodir: &str, hashcheck: bool, dict: &mut Dictionary, debug: bool) -> Result<(), ()> {
    let mut keys: Vec<String> = dict.keys().cloned().collect();
    keys.sort();
    for key in keys {
        let (arch, pkgver, sha) = {
            let d = match dict.get(&key).and_then(|v| v.as_dictionary()) {
                Some(d) => d,
                None => continue,
            };
            (
                dict_str(d, "architecture").unwrap_or("").to_string(),
                dict_str(d, "pkgver").unwrap_or("").to_string(),
                dict_str(d, "filename-sha256").unwrap_or("").to_string(),
            )
        };
        if debug {
            eprintln!("[DEBUG] {}: checking {} [{}] ...", repodir, pkgver, arch);
        }
        let path = format!("{}/{}.{}.xbps", repodir, pkgver, arch);
        let cpath = std::ffi::CString::new(path.clone()).map_err(|_| ())?;
        let mut remove = unsafe { libc::access(cpath.as_ptr(), libc::R_OK) } == -1;
        if !remove && hashcheck {
            remove = repodata::file_sha256(&path).map(|s| s != sha).unwrap_or(true);
        }
        if remove {
            let pkgname = match repodata::pkg_name(&pkgver) {
                Some(n) => n,
                None => {
                    eprintln!("ERROR: invalid pkgver: {}", pkgver);
                    return Err(());
                }
            };
            dict.remove(&pkgname);
            println!("index: removed pkg {}", pkgver);
        }
    }
    Ok(())
}

/// index_clean(): `xbps-rindex -c repodir`
pub fn index_clean(repodir: &str, hashcheck: bool, compression: Option<&str>, debug: bool) -> i32 {
    let arch = repodata::repo_arch();
    let lock = match repodata::repo_lock(repodir, &arch) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("ERROR: cannot lock repository: {}", strerror(&e));
            return EXIT_FAILURE;
        }
    };
    let repo = match repodata::repo_open(repodir, &arch) {
        Ok(Some(r)) => r,
        Ok(None) => {
            repodata::repo_unlock(repodir, &arch, lock);
            return EXIT_SUCCESS;
        }
        Err(e) => {
            eprintln!("ERROR: cannot read repository data: {}", strerror(&e));
            repodata::repo_unlock(repodir, &arch, lock);
            return EXIT_FAILURE;
        }
    };
    println!("Cleaning `{}' index, please wait...", repodir);

    let mut index = repo.index.clone();
    let mut stage = repo.stage.clone();
    let mut rv = EXIT_SUCCESS;
    if clean_dict(repodir, hashcheck, &mut index, debug).is_err()
        || clean_dict(repodir, hashcheck, &mut stage, debug).is_err()
    {
        rv = EXIT_FAILURE;
    } else if index != repo.index || stage != repo.stage {
        match repodata::repodata_flush(repodir, &arch, &index, Some(&stage), repo.idxmeta.as_ref(), compression) {
            Ok(()) => {
                println!("stage: {} packages registered.", stage.len());
                println!("index: {} packages registered.", index.len());
            }
            Err(e) => {
                eprintln!("ERROR: failed to write repodata: {}", strerror(&e));
                rv = EXIT_FAILURE;
            }
        }
    }
    repodata::repo_unlock(repodir, &arch, lock);
    rv
}
