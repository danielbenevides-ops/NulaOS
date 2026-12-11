//! check_pkg_unneeded.c
use crate::xbps::*;
use plist::{Dictionary, Value};

/// Removes "unneeded" objects from a pkgdb pkg dictionary. Always returns 0.
pub fn check_pkg_unneeded(_xhp: &Handle, pkgname: &str, pkgd: &mut Dictionary) -> i32 {
    pkgd.remove("download");
    pkgd.remove("remove-and-update");
    pkgd.remove("transaction");
    pkgd.remove("skip-obsoletes");
    pkgd.remove("packaged-with");
    if let Some(repo) = dget_str(pkgd, "repository-origin").map(|s| s.to_string()) {
        pkgd.insert("repository".into(), Value::String(repo));
        pkgd.remove("repository-origin");
    }
    /* Remove self replacement when applicable. */
    let mut empty = false;
    if let Some(replaces) = pkgd.get_mut("replaces").and_then(|v| v.as_array_mut()) {
        let buf = format!("{}>=0", pkgname);
        remove_string_from_array(replaces, &buf);
        empty = replaces.is_empty();
    }
    if empty {
        pkgd.remove("replaces");
    }
    0
}
