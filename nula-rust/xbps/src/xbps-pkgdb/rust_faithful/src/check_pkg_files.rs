//! check_pkg_files.c
use crate::xbps::*;
use crate::xbps_error_printf;
use plist::Dictionary;
use std::fs;

/// Check missing files, sha256 of non-mutable files and missing conf files.
/// Returns 0 if ok, -1 otherwise.
pub fn check_pkg_files(xhp: &Handle, pkgname: &str, pkg_filesd: Option<&Dictionary>) -> i32 {
    let mut test_broken = false;
    let mut errors = 0;

    if let Some(array) = pkg_filesd.and_then(|d| dget_array(d, "files")) {
        for obj in array {
            let Some(obj) = obj.as_dictionary() else { continue };
            let file = dget_str(obj, "file").unwrap_or("(null)");
            /* skip noextract files */
            if xhp.noextract.is_some() && patterns_match(xhp.noextract.as_ref(), file) {
                continue;
            }
            let path = format!("{}/{}", xhp.rootdir, file);
            let sha256 = dget_str(obj, "sha256").unwrap_or("");
            let rv = file_sha256_check(&path, sha256);
            match rv {
                0 => {}
                ENOENT => {
                    xbps_error_printf!("{}: unexistent file {}.\n", pkgname, file);
                    test_broken = true;
                }
                ERANGE => {
                    let mutable = dget_bool(obj, "mutable").unwrap_or(false);
                    if !mutable {
                        xbps_error_printf!("{}: hash mismatch for {}.\n", pkgname, file);
                        test_broken = true;
                    }
                }
                _ => {
                    xbps_error_printf!("{}: can't check `{}' ({})\n", pkgname, file, strerror(rv));
                }
            }
        }
    }
    if test_broken {
        xbps_error_printf!("{}: files check FAILED.\n", pkgname);
        test_broken = false;
        errors += 1;
    }

    /* Check for missing configuration files. */
    if let Some(array) = pkg_filesd.and_then(|d| dget_array(d, "conf_files")) {
        for obj in array {
            let Some(obj) = obj.as_dictionary() else { continue };
            let file = dget_str(obj, "file").unwrap_or("(null)");
            if xhp.noextract.is_some() && patterns_match(xhp.noextract.as_ref(), file) {
                continue;
            }
            let path = format!("{}/{}", xhp.rootdir, file);
            // access(path, R_OK)
            if let Err(e) = fs::File::open(hp(&path)).or_else(|e| {
                if fs::metadata(hp(&path)).map(|m| m.is_dir()).unwrap_or(false) { Ok(fs::File::open(".").unwrap()) } else { Err(e) }
            }) {
                let en = errno_of(&e);
                if en == ENOENT {
                    xbps_error_printf!("{}: unexistent file {}\n", pkgname, file);
                    test_broken = true;
                } else {
                    xbps_error_printf!("{}: can't check `{}' ({})\n", pkgname, file, strerror(en));
                }
            }
        }
    }
    if test_broken {
        xbps_error_printf!("{}: conf files check FAILED.\n", pkgname);
        errors += 1;
    }

    if errors != 0 { -1 } else { 0 }
}
