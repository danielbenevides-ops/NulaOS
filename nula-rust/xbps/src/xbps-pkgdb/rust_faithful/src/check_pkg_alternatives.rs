//! check_pkg_alternatives.c
use crate::xbps::*;
use crate::xbps_error_printf;
use plist::{Dictionary, Value};

/// normpath(): in-place lexical normalisation, byte-for-byte port.
fn normpath(v: &mut Vec<u8>) {
    let mut seg: Option<usize> = None;
    let mut i = 0;
    while i < v.len() {
        let rest = &v[i..];
        if rest.starts_with(b"/../") || rest == b"/.." {
            let dst = seg.unwrap_or(i);
            v.drain(dst..i + 3);
            return normpath(v);
        } else if rest.starts_with(b"/./") || rest == b"/." {
            v.drain(i..i + 2);
        } else if rest.starts_with(b"//") || rest == b"/" {
            v.drain(i..i + 1);
        }
        if i < v.len() && v[i] == b'/' {
            seg = Some(i);
        }
        i += 1;
    }
}

/// relpath(): relative path from `from` (a link path) to `to`.
fn relpath(from: &str, to: &str) -> String {
    assert!(from.starts_with('/'));
    assert!(to.starts_with('/'));
    let mut f = from.as_bytes().to_vec();
    let mut t = to.as_bytes().to_vec();
    normpath(&mut f);
    normpath(&mut t);
    let mut k = 0;
    let mut p = 0;
    while k < f.len() && k < t.len() && f[k] == t[k] {
        if t[k] == b'/' {
            p = k;
        }
        k += 1;
    }
    let up = f[k.min(f.len())..].iter().filter(|&&c| c == b'/').count();
    let mut rel = "../".repeat(up);
    if p < t.len() {
        rel.push_str(&String::from_utf8_lossy(&t[p + 1..]));
    }
    rel
}

fn check_symlinks(xhp: &Handle, pkgname: &str, a: &[Value], grname: &str) -> i32 {
    let mut rv = 0;
    for v in a {
        let alternative = v.as_string().unwrap_or("");
        let mut toks = alternative.split(':').filter(|s| !s.is_empty());
        let (Some(tok1), Some(tok2)) = (toks.next(), toks.next()) else {
            return -1;
        };
        let mut target = tok2.to_string();
        let dir = dirname(tok2);
        /* add target dir to relative links */
        let linkpath = if !tok1.starts_with('/') {
            format!("{}/{}/{}", xhp.rootdir, dir, tok1)
        } else {
            format!("{}/{}", xhp.rootdir, tok1)
        };
        if target.starts_with('/') {
            target = relpath(&linkpath[xhp.rootdir.len()..], &target);
        }
        let p = if linkpath.starts_with("//") { &linkpath[1..] } else { &linkpath[..] };
        match readlink(&linkpath) {
            Err(e) => {
                xbps_error_printf!("{}: alternatives group {} symlink {}: {}\n", pkgname, grname, p, strerror(e));
                rv = 1;
            }
            Ok(path) => {
                // strncmp(path, target, l): compare first l bytes
                let l = path.len();
                let tb = target.as_bytes();
                let tl = &tb[..l.min(tb.len())];
                if path.as_bytes()[..tl.len()] != *tl || (tb.len() < l) {
                    xbps_error_printf!("{}: alternatives group {} symlink {} has wrong target.\n", pkgname, grname, p);
                    rv = 1;
                }
            }
        }
    }
    rv
}

/// Check alternative symlinks for groups where pkgname is the current provider.
pub fn check_pkg_alternatives(xhp: &Handle, pkgname: &str, pkg_propsd: &Dictionary) -> i32 {
    let mut rv = 0;
    let Some(alternatives) = xhp.pkgdb.as_ref().and_then(|d| dget_dict(d, "_XBPS_ALTERNATIVES_")) else {
        return 0;
    };
    let Some(pkg_alternatives) = dget_dict(pkg_propsd, "alternatives") else { return 0 };
    if pkg_alternatives.is_empty() {
        return 0;
    }
    let mut allkeys: Vec<&String> = pkg_alternatives.keys().collect();
    allkeys.sort();
    for group in allkeys {
        let Some(array) = dget_array(alternatives, group) else { continue };
        /* if pkgname is the first entry its set as alternative */
        let first = array.first().and_then(|v| v.as_string()).unwrap_or("");
        if pkgname != first {
            continue;
        }
        let array = dget_array(pkg_alternatives, group).map(|a| a.as_slice()).unwrap_or(&[]);
        if check_symlinks(xhp, pkgname, array, group) != 0 {
            rv = 1;
        }
    }
    rv
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rel() {
        assert_eq!(relpath("/usr/bin/vi", "/usr/bin/nvim"), "nvim");
        assert_eq!(relpath("/usr/share/man/man1/vi.1", "/usr/share/man/man1/nvim.1"), "nvim.1");
        assert_eq!(relpath("/usr/bin/vi", "/opt/nvim/bin/nvim"), "../../opt/nvim/bin/nvim");
    }
}
