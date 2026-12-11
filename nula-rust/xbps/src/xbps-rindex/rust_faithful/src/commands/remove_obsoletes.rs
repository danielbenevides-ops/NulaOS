//! `xbps-rindex -r repodir` (bin/xbps-rindex/remove-obsoletes.c):
//! delete package files (and their .sig/.sig2) that are not the version
//! registered in the index or stage.

use crate::repodata::{self, dict_str};
use plist::Dictionary;

fn index_match_pkgver(index: &Dictionary, pkgname: &str, pkgver: &str) -> bool {
    index
        .get(pkgname)
        .and_then(|v| v.as_dictionary())
        .and_then(|d| dict_str(d, "pkgver"))
        .map(|p| p == pkgver)
        .unwrap_or(false)
}

fn remove_file(path: &str, what: &str) {
    if let Err(e) = std::fs::remove_file(path) {
        if e.kind() != std::io::ErrorKind::NotFound {
            eprintln!("ERROR: failed to remove {}: {}: {}", what, path, e);
        }
    }
}

pub fn remove_obsoletes(repodir: &str, verbose: bool) -> i32 {
    let arch = repodata::repo_arch();
    let repo = match repodata::repo_open(repodir, &arch) {
        Ok(Some(r)) => r,
        Ok(None) => return 0,
        Err(_) => return 1,
    };
    let rd = match std::fs::read_dir(repodir) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("ERROR: xbps-rindex: failed to open {}: {}", repodir, e);
            return 1;
        }
    };
    let suffix = format!(".{}.xbps", arch);
    let mut files: Vec<String> = rd
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.') && (n.ends_with(&suffix) || n.ends_with(".noarch.xbps")))
        .collect();
    files.sort();

    for binpkg in files {
        let pkgver = match repodata::binpkg_pkgver(&binpkg) {
            Some(p) => p,
            None => {
                eprintln!("WARNING: {}: invalid pkgver in xbps filename", binpkg);
                continue;
            }
        };
        let pkgname = match repodata::pkg_name(&pkgver) {
            Some(n) => n,
            None => {
                eprintln!("WARNING: {}: invalid pkgver in xbps filename", binpkg);
                continue;
            }
        };
        if verbose {
            println!("checking {} ({})", pkgver, binpkg);
        }
        if index_match_pkgver(&repo.stage, &pkgname, &pkgver)
            || index_match_pkgver(&repo.index, &pkgname, &pkgver)
        {
            continue;
        }
        remove_file(&format!("{}/{}", repo.uri, binpkg), "package file");
        remove_file(&format!("{}/{}.sig", repo.uri, binpkg), "signature file");
        remove_file(&format!("{}/{}.sig2", repo.uri, binpkg), "signature file");
        println!("Removed obsolete package `{}'.", binpkg);
    }
    0
}
