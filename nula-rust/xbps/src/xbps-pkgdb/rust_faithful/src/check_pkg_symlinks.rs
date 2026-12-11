//! check_pkg_symlinks.c
use crate::xbps::*;
use crate::{xbps_error_printf, xbps_warn_printf};
use plist::Dictionary;

/// Check that package symlinks still point to their recorded target.
pub fn check_pkg_symlinks(xhp: &Handle, pkgname: &str, filesd: Option<&Dictionary>) -> i32 {
    let mut rv = 0;
    let Some(array) = filesd.and_then(|d| dget_array(d, "links")) else { return 0 };
    for obj in array {
        let Some(obj) = obj.as_dictionary() else { continue };
        let Some(file) = dget_str(obj, "file") else { continue };
        /* skip noextract files */
        if xhp.noextract.is_some() && patterns_match(xhp.noextract.as_ref(), file) {
            continue;
        }
        let Some(tgt) = dget_str(obj, "target") else {
            xbps_warn_printf!("{}: `{}' symlink with empty target object!\n", pkgname, file);
            continue;
        };
        if tgt.is_empty() {
            xbps_warn_printf!("{}: `{}' symlink with empty target object!\n", pkgname, file);
            continue;
        }
        let path = format!("{}/{}", xhp.rootdir, file);
        let Some(lnk) = xhp.symlink_target(&path, tgt) else {
            xbps_error_printf!("{}: broken symlink {} (target: {})\n", pkgname, file, tgt);
            rv = -1;
            continue;
        };
        if lnk != tgt {
            xbps_warn_printf!("{}: modified symlink {} points to {} (shall be {})\n", pkgname, file, lnk, tgt);
            rv = -1;
        }
    }
    rv
}
