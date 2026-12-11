//! check.c
use crate::check_pkg_alternatives::check_pkg_alternatives;
use crate::check_pkg_files::check_pkg_files;
use crate::check_pkg_rundeps::check_pkg_rundeps;
use crate::check_pkg_symlinks::check_pkg_symlinks;
use crate::check_pkg_unneeded::check_pkg_unneeded;
use crate::xbps::*;
use crate::{xbps_error_printf, xbps_verbose_printf};

pub const CHECK_FILES: u32 = 1 << 0;
pub const CHECK_DEPENDENCIES: u32 = 1 << 1;
pub const CHECK_ALTERNATIVES: u32 = 1 << 2;
pub const CHECK_PKGDB: u32 = 1 << 3;

/// check_all(): xbps_pkgdb_foreach_cb_multi(check_cb). The C version may run
/// the callback in several threads; here it runs serially in key order.
pub fn check_all(xhp: &mut Handle, checks: u32) -> i32 {
    let mut errors = 0;
    let r = xhp.pkgdb_init();
    if r != 0 {
        return if errors != 0 { -1 } else { 0 };
    }
    let mut keys: Vec<String> = xhp.pkgdb.as_ref().unwrap().keys().cloned().collect();
    keys.sort();
    
    for key in keys {
        /* ignore internal objs */
        if key.starts_with("_XBPS_") {
            continue;
        }
        // check_cb()
        let pkgver = xhp.pkgd(&key).and_then(|d| dget_str(d, "pkgver")).map(|s| s.to_string());
        xbps_verbose_printf!("Checking {} ...\n", pkgver.as_deref().unwrap_or("(null)"));
        let Some(pkgname) = pkgver.as_deref().and_then(pkg_name) else {
            xbps_error_printf!("check.c:{} check_cb: code should not be reached\n", 59);
            std::process::abort();
        };
        if check_pkg(xhp, Some(&key), &pkgname, checks) != 0 {
            errors += 1;
        }
    }
    if errors != 0 { -1 } else { 0 }
}

/// check_pkg(): returns 0 ok, 1 if any check failed, -errno on fatal error.
pub fn check_pkg(xhp: &mut Handle, pkgd: Option<&str>, pkgname: &str, checks: u32) -> i32 {
    let mut errors = 0;
    let mut filesd = None;

    /* find real pkg by name */
    let key = match pkgd {
        Some(k) => k.to_string(),
        None => match xhp.pkgdb_get_pkg(pkgname).or_else(|| xhp.pkgdb_get_virtualpkg(pkgname)) {
            Some(k) => k,
            None => {
                println!("Package {} is not installed.", pkgname);
                return 0;
            }
        },
    };

    /* Check pkg files metadata signature. */
    let sha256 = xhp.pkgd(&key).and_then(|d| dget_str(d, "metafile-sha256")).map(|s| s.to_string());
    if let Some(sha256) = sha256 {
        let buf = format!("{}/.{}-files.plist", xhp.metadir, pkgname);
        filesd = plist_dictionary_from_file(&buf);
        if filesd.is_none() {
            xbps_error_printf!("{}: cannot read {}, ignoring...\n", pkgname, buf);
            return -ENOENT;
        }
        let rv = file_sha256_check(&buf, &sha256);
        if rv == ENOENT {
            if let Some(d) = xhp.pkgd_mut(&key) {
                d.remove("metafile-sha256");
            }
            xbps_error_printf!("{}: unexistent metafile, updating pkgdb.\n", pkgname);
        } else if rv == ERANGE {
            xbps_error_printf!("{}: metadata file has been modified!\n", pkgname);
            return -rv;
        }
    }

    if checks & CHECK_FILES != 0 {
        if check_pkg_files(xhp, pkgname, filesd.as_ref()) != 0 {
            errors += 1;
        }
        if check_pkg_symlinks(xhp, pkgname, filesd.as_ref()) != 0 {
            errors += 1;
        }
    }
    if checks & CHECK_DEPENDENCIES != 0 {
        let opkgd = xhp.pkgd(&key).cloned().unwrap_or_default();
        if check_pkg_rundeps(xhp, pkgname, &opkgd) != 0 {
            errors += 1;
        }
    }
    if checks & CHECK_ALTERNATIVES != 0 {
        let opkgd = xhp.pkgd(&key).cloned().unwrap_or_default();
        if check_pkg_alternatives(xhp, pkgname, &opkgd) != 0 {
            errors += 1;
        }
    }
    if checks & CHECK_PKGDB != 0 {
        let mut opkgd = xhp.pkgd(&key).cloned().unwrap_or_default();
        let r = check_pkg_unneeded(xhp, pkgname, &mut opkgd);
        if let Some(d) = xhp.pkgd_mut(&key) {
            *d = opkgd;
        }
        if r != 0 {
            errors += 1;
        }
    }

    (errors != 0) as i32
}
