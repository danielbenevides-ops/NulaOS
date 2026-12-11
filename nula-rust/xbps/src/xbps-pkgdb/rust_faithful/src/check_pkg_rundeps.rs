//! check_pkg_rundeps.c
use crate::xbps::*;
use crate::xbps_error_printf;
use plist::Dictionary;

/// Check for missing run time dependencies. 0 ok, -1 otherwise.
pub fn check_pkg_rundeps(xhp: &mut Handle, pkgname: &str, pkg_propsd: &Dictionary) -> i32 {
    let mut rv = 0;
    let deps: Vec<String> = dget_array(pkg_propsd, "run_depends")
        .map(|a| a.iter().map(|v| v.as_string().unwrap_or("").to_string()).collect())
        .unwrap_or_default();
    for reqpkg in &deps {
        if xhp.pkg_is_ignored(reqpkg) {
            continue;
        }
        if xhp.pkg_is_installed(reqpkg) <= 0 {
            xbps_error_printf!("{}: dependency not satisfied: {}\n", pkgname, reqpkg);
            rv = -1;
        }
    }
    rv
}
