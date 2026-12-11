//! bin/xbps-remove/clean-cache.c

use crate::xbps_impl::*;
use std::fs;
use std::path::Path;

/// binpkg_parse(): "<pkgver>.<arch>.xbps" -> (pkgver, arch)
fn binpkg_parse(path: &str) -> Result<(String, String), i32> {
    if path.len() >= 4096 {
        return Err(ENOBUFS);
    }
    let base = &path[..path.len() - ".xbps".len()];
    let dot = match base.rfind('.') {
        Some(d) if d > 0 => d,
        _ => return Err(EINVAL),
    };
    let pkgver = &base[..dot];
    if pkg_version(pkgver).is_none() {
        return Err(EINVAL);
    }
    Ok((pkgver.to_string(), base[dot + 1..].to_string()))
}

fn cleaner_cb(xhp: &mut Handle, cachedir: &str, binpkg: &str, dry: bool, uninstalled: bool) -> i32 {
    let (binpkgver, binpkgarch) = match binpkg_parse(binpkg) {
        Ok(v) => v,
        Err(r) => {
            error_printf(&format!("Binary package filename: {}: {}\n", binpkg, strerror(r)));
            return 0;
        }
    };
    let arch = xhp.target_arch.clone().unwrap_or_else(|| xhp.native_arch.clone());
    if binpkgarch != arch && binpkgarch != "noarch" {
        xhp.dbg(&format!("{}: ignoring binpkg with unmatched arch\n", binpkg));
        return 0;
    }
    let pkgd = if uninstalled {
        xhp.pkgdb_get_pkg(&binpkgver)
    } else {
        xhp.rpool_get_pkg(&binpkgver).or_else(|| xhp.pkgdb_get_pkg(&binpkgver))
    };
    let full = Path::new(cachedir).join(binpkg);
    if let Some(pkgd) = pkgd {
        let r = match dget_str(&pkgd, "filename-sha256") {
            Some(sha) => file_sha256_check(&full, sha),
            None => ERANGE,
        };
        if r == 0 {
            return 0;
        }
        if r != ERANGE {
            error_printf(&format!("Failed to checksum `{}': {}\n", binpkg, strerror(r)));
            return 0;
        }
    }
    let sig = format!("{}.sig", binpkg);
    let sig2 = format!("{}.sig2", binpkg);
    let res = if dry { Ok(()) } else { fs::remove_file(&full) };
    match res {
        Err(e) => error_printf(&format!(
            "Failed to remove `{}': {}\n",
            binpkg,
            strerror(io_errno(&e))
        )),
        Ok(()) => println!("Removed {} from cachedir (obsolete)", binpkg),
    }
    for s in [&sig, &sig2] {
        if !dry {
            if let Err(e) = fs::remove_file(Path::new(cachedir).join(s)) {
                let en = io_errno(&e);
                if en != ENOENT {
                    error_printf(&format!("Failed to remove `{}': {}\n", s, strerror(en)));
                }
            }
        }
    }
    0
}

/// clean_cachedir()
pub fn clean_cachedir(xhp: &mut Handle, uninstalled: bool, drun: bool) -> i32 {
    if uninstalled {
        let _ = xhp.pkgdb_get_pkg("package-that-wont-exist");
    } else {
        let _ = xhp.rpool_get_pkg("package-that-wont-exist-so-it-loads-all-repos");
        let _ = xhp.pkgdb_get_pkg("package-that-wont-exist");
    }
    let cachedir = xhp.cachedir.clone();
    let rd = match fs::read_dir(&cachedir) {
        Ok(rd) => rd,
        Err(e) => {
            let en = io_errno(&e);
            if en == ENOENT {
                return 0;
            }
            error_printf(&format!(
                "failed to change to cache directory: {}: {}\n",
                cachedir,
                strerror(en)
            ));
            return -en;
        }
    };
    let mut array: Vec<String> = Vec::new();
    for ent in rd.flatten() {
        let name = ent.file_name().to_string_lossy().into_owned();
        let Some(dot) = name.rfind('.') else { continue };
        if &name[dot..] != ".xbps" {
            xhp.dbg(&format!("ignoring unknown file: {}\n", name));
            continue;
        }
        array.push(name);
    }
    // xbps_array_foreach_cb_multi(): threaded in C; sequential here.
    let mut r = 0;
    for b in array.iter() {
        r = cleaner_cb(xhp, &cachedir, b, drun, uninstalled);
        if r != 0 {
            break;
        }
    }
    r
}
