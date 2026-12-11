//! lib/util.c, lib/external/dewey.c, lib/compat/humanize_number.c, fnmatch(3)

use super::obj::{Dict, DictExt};

pub const XBPS_NAME_SIZE: usize = 64;

fn is_revision(s: &[u8]) -> bool {
    if s.is_empty() {
        return false;
    }
    s.iter().all(|c| c.is_ascii_digit() || *c == b'_')
}

/// Returns index (into the '-' tail) validation as in xbps_pkg_version().
pub fn pkg_version(pkg: &str) -> Option<&str> {
    let pos = pkg.rfind('-')?;
    let p = &pkg.as_bytes()[pos + 1..];
    for i in 0..p.len() {
        if p[i] == b'_' {
            break;
        }
        if p[i].is_ascii_digit() {
            if let Some(r) = p[i + 1..].iter().position(|c| *c == b'_') {
                let r = i + 1 + r;
                if !is_revision(&p[r + 1..]) {
                    break;
                }
                return Some(&pkg[pos + 1..]);
            }
        }
    }
    None
}

pub fn pkg_revision(pkg: &str) -> Option<&str> {
    let v = pkg_version(pkg)?;
    v.rfind('_').map(|i| &v[i + 1..])
}

/// xbps_pkg_name()
pub fn pkg_name(pkg: &str) -> Option<String> {
    let pos = pkg.rfind('-')?;
    let p = &pkg.as_bytes()[pos..];
    let mut valid = false;
    for i in 1..p.len() {
        if p[i] == b'_' {
            break;
        }
        if p[i].is_ascii_digit() {
            if let Some(r) = p[i + 1..].iter().position(|c| *c == b'_') {
                valid = is_revision(&p[i + 1 + r + 1..]);
                break;
            }
        }
    }
    if !valid {
        return None;
    }
    if pos + 1 > XBPS_NAME_SIZE {
        return None;
    }
    Some(pkg[..pos].to_string())
}

/// xbps_pkgpattern_version()
pub fn pkgpattern_version(pkg: &str) -> Option<&str> {
    pkg.find(|c| "><*?[]".contains(c)).map(|i| &pkg[i..])
}

/// xbps_pkgpattern_name()
pub fn pkgpattern_name(pkg: &str) -> Option<String> {
    let idx = pkg.find(|c| "><*?[]".contains(c))?;
    if idx == 0 {
        return None;
    }
    let mut plen = idx + 1;
    if pkg.as_bytes()[plen - 2] == b'-' {
        plen -= 1;
    }
    if plen > XBPS_NAME_SIZE {
        return None;
    }
    Some(pkg[..plen - 1].to_string())
}

/// pkgpattern_name || pkg_name
pub fn pattern_or_name(s: &str) -> Option<String> {
    pkgpattern_name(s).or_else(|| pkg_name(s))
}

pub fn repository_is_remote(uri: &str) -> bool {
    uri.starts_with("http://") || uri.starts_with("https://") || uri.starts_with("ftp://")
}

/// xbps_get_remote_repo_string()
pub fn get_remote_repo_string(uri: &str) -> Option<String> {
    let (scheme, rest) = uri.split_once("://")?;
    let (hostport, doc) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let hp = match hostport.rsplit_once(':') {
        Some((h, p)) if p.parse::<u16>().map(|v| v == 0).unwrap_or(false) => h.to_string(),
        _ => hostport.to_string(),
    };
    let p = format!("{}://{}{}", scheme, hp, doc);
    Some(p.chars().map(|c| if c == '.' || c == '/' || c == ':' { '_' } else { c }).collect())
}

/// xbps_pkg_reverts()
pub fn pkg_reverts(pkg: &Dict, pkgver: &str) -> bool {
    let reverts = match pkg.strs("reverts") {
        Some(r) if !r.is_empty() => r,
        _ => return false,
    };
    let version = pkg_version(pkgver).expect("unreachable");
    reverts.iter().any(|r| r == version)
}

// ------------------------------------------------------------------ dewey

const DEWEY_LT: i32 = 0;
const DEWEY_LE: i32 = 1;
const DEWEY_EQ: i32 = 2;
const DEWEY_GE: i32 = 3;
const DEWEY_GT: i32 = 4;
const DEWEY_NE: i32 = 5;

fn ncase(a: &[u8], b: &str) -> bool {
    a.len() >= b.len() && a[..b.len()].eq_ignore_ascii_case(b.as_bytes())
}

fn dewey_mktest(test: &[u8]) -> Option<(i32, usize)> {
    for (s, t) in [("<=", DEWEY_LE), ("<", DEWEY_LT), (">=", DEWEY_GE), (">", DEWEY_GT), ("==", DEWEY_EQ), ("!=", DEWEY_NE)] {
        if ncase(test, s) {
            return Some((t, s.len()));
        }
    }
    None
}

struct Arr {
    v: Vec<i32>,
    revision: i32,
}

fn mkversion(num: &[u8]) -> Arr {
    let mut ap = Arr { v: Vec::new(), revision: 0 };
    let mut i = 0;
    'outer: while i < num.len() {
        let s = &num[i..];
        if s[0].is_ascii_digit() {
            let mut n: i32 = 0;
            let mut j = 0;
            while j < s.len() && s[j].is_ascii_digit() {
                n = n.wrapping_mul(10).wrapping_add((s[j] - b'0') as i32);
                j += 1;
            }
            ap.v.push(n);
            i += j;
            continue;
        }
        for (m, t) in [("alpha", -3), ("beta", -2), ("pre", -1), ("rc", -1), ("pl", 0), (".", 0)] {
            if ncase(s, m) {
                ap.v.push(t);
                i += m.len();
                continue 'outer;
            }
        }
        if s[0] == b'_' {
            let mut n: i32 = 0;
            let mut j = 1;
            while j < s.len() && s[j].is_ascii_digit() {
                n = n.wrapping_mul(10).wrapping_add((s[j] - b'0') as i32);
                j += 1;
            }
            ap.revision = n;
            i += j;
            continue;
        }
        if s[0].is_ascii_alphabetic() {
            ap.v.push(0);
            ap.v.push((s[0].to_ascii_lowercase() - b'a') as i32 + 1);
            i += 1;
            continue;
        }
        i += 1;
    }
    ap
}

fn result(cmp: i32, tst: i32) -> bool {
    match tst {
        DEWEY_LT => cmp < 0,
        DEWEY_LE => cmp <= 0,
        DEWEY_GT => cmp > 0,
        DEWEY_GE => cmp >= 0,
        DEWEY_EQ => cmp == 0,
        DEWEY_NE => cmp != 0,
        _ => false,
    }
}

fn dewey_cmp(lhs: &[u8], op: i32, rhs: &[u8]) -> bool {
    let l = mkversion(lhs);
    let r = mkversion(rhs);
    let c = l.v.len().max(r.v.len());
    for i in 0..c {
        let a = *l.v.get(i).unwrap_or(&0);
        let b = *r.v.get(i).unwrap_or(&0);
        let cmp = a.wrapping_sub(b);
        if cmp != 0 {
            return result(cmp, op);
        }
    }
    result(l.revision - r.revision, op)
}

/// xbps_cmpver()
pub fn cmpver(a: &str, b: &str) -> i32 {
    if dewey_cmp(a.as_bytes(), DEWEY_LT, b.as_bytes()) {
        -1
    } else if dewey_cmp(a.as_bytes(), DEWEY_GT, b.as_bytes()) {
        1
    } else {
        0
    }
}

fn dewey_match(pattern: &str, pkg: &str) -> i32 {
    let vpos = match pkg.rfind('-') {
        Some(v) => v,
        None => return 0,
    };
    let sep = match pattern.find(|c| c == '<' || c == '>') {
        Some(s) => s,
        None => return -1,
    };
    if sep != vpos || pkg.as_bytes()[..vpos] != pattern.as_bytes()[..vpos] {
        return 0;
    }
    let version = &pkg.as_bytes()[vpos + 1..];
    let pb = pattern.as_bytes();
    let (op, n) = match dewey_mktest(&pb[sep..]) {
        Some(x) => x,
        None => return 0,
    };
    let s = sep + n;
    let mut sep2 = None;
    if op == DEWEY_GT || op == DEWEY_GE {
        if let Some(i) = pb[s..].iter().position(|c| *c == b'<') {
            let i2 = s + i;
            let (op2, n2) = match dewey_mktest(&pb[i2..]) {
                Some(x) => x,
                None => return 0,
            };
            if !dewey_cmp(version, op2, &pb[i2 + n2..]) {
                return 0;
            }
            sep2 = Some(i2);
        }
    }
    let lower = match sep2 {
        Some(i2) => &pb[s..i2],
        None => &pb[s..],
    };
    if dewey_cmp(version, op, lower) {
        1
    } else {
        0
    }
}

/// fnmatch(3) with FNM_PERIOD and no FNM_PATHNAME.
pub fn fnmatch(pat: &str, s: &str, period: bool) -> bool {
    let p = pat.as_bytes();
    let t = s.as_bytes();
    if period && !t.is_empty() && t[0] == b'.' && !p.is_empty() && p[0] != b'.' {
        return false;
    }
    fm(p, t)
}

fn fm(p: &[u8], t: &[u8]) -> bool {
    if p.is_empty() {
        return t.is_empty();
    }
    match p[0] {
        b'*' => {
            for i in 0..=t.len() {
                if fm(&p[1..], &t[i..]) {
                    return true;
                }
            }
            false
        }
        b'?' => !t.is_empty() && fm(&p[1..], &t[1..]),
        b'[' => {
            if t.is_empty() {
                return false;
            }
            let mut i = 1;
            let neg = i < p.len() && (p[i] == b'!' || p[i] == b'^');
            if neg {
                i += 1;
            }
            let mut matched = false;
            let start = i;
            while i < p.len() && (p[i] != b']' || i == start) {
                if i + 2 < p.len() && p[i + 1] == b'-' && p[i + 2] != b']' {
                    if p[i] <= t[0] && t[0] <= p[i + 2] {
                        matched = true;
                    }
                    i += 3;
                } else {
                    if p[i] == t[0] {
                        matched = true;
                    }
                    i += 1;
                }
            }
            if i >= p.len() {
                // no closing bracket: literal '['
                return t[0] == b'[' && fm(&p[1..], &t[1..]);
            }
            matched != neg && fm(&p[i + 1..], &t[1..])
        }
        b'\\' if p.len() > 1 => !t.is_empty() && t[0] == p[1] && fm(&p[2..], &t[1..]),
        c => !t.is_empty() && t[0] == c && fm(&p[1..], &t[1..]),
    }
}

/// xbps_pkgpattern_match(): 1 match, 0 no match, -1 error
pub fn pkgpattern_match(pkg: &str, pattern: &str) -> i32 {
    if pattern == pkg {
        return 1;
    }
    if pattern.contains(|c| c == '<' || c == '>') {
        return dewey_match(pattern, pkg);
    }
    if pattern.contains(|c| "*?[]".contains(c)) && fnmatch(pattern, pkg, true) {
        return 1;
    }
    0
}

/// xbps_humanize_number(): humanize_number(buf, 7, bytes, "B", HN_AUTOSCALE, HN_DECIMAL|HN_NOSPACE)
pub fn humanize_number(bytes: i64) -> Option<String> {
    const LEN: usize = 7;
    let prefixes = ["", "K", "M", "G", "T", "P", "E"];
    let maxscale = 7;
    let (sign, mut b, mut baselen) = if bytes < 0 {
        (-1i64, (bytes as i128) * -100, 3usize)
    } else {
        (1i64, (bytes as i128) * 100, 2usize)
    };
    baselen += 1; // strlen("B")
    if LEN < baselen + 1 {
        return None;
    }
    let mut max: i128 = 100;
    let mut i = (LEN - baselen) as i64;
    while i > 0 {
        max *= 10;
        i -= 1;
    }
    let mut sc = 0usize;
    while b >= max - 50 && sc < maxscale {
        b /= 1024;
        sc += 1;
    }
    let s = if b < 995 && sc > 0 {
        if LEN < baselen + 1 + 2 {
            return None;
        }
        let bb = (b as i64 + 5) / 10;
        let s1 = bb / 10;
        let s2 = bb % 10;
        format!("{}.{}{}B", sign * s1, s2, prefixes[sc.min(6)])
    } else {
        format!("{}{}B", sign * ((b as i64 + 50) / 100), prefixes[sc.min(6)])
    };
    // snprintf truncation to len-1
    Some(s.chars().take(LEN - 1).collect())
}

/// sha256 of a file in hex, None on error
pub fn file_sha256(path: &str) -> Result<String, i32> {
    use sha2::Digest;
    let data = std::fs::read(path).map_err(|e| super::errno_of(&e))?;
    let mut h = sha2::Sha256::new();
    h.update(&data);
    Ok(hex::encode(h.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        assert_eq!(pkg_name("foo-bar-1.0_1").as_deref(), Some("foo-bar"));
        assert_eq!(pkg_version("foo-1.0_1"), Some("1.0_1"));
        assert_eq!(pkg_name("foo"), None);
        assert_eq!(pkgpattern_name("foo>=1.0").as_deref(), Some("foo"));
        assert_eq!(pkgpattern_name("foo-[0-9]*").as_deref(), Some("foo"));
        assert_eq!(cmpver("foo-1.1_1", "foo-1.0_1"), 1);
        assert_eq!(cmpver("1.0_2", "1.0_1"), 1);
        assert_eq!(pkgpattern_match("foo-1.2_1", "foo>=1.0<2"), 1);
        assert_eq!(pkgpattern_match("foo-2.2_1", "foo>=1.0<2"), 0);
        assert_eq!(humanize_number(512).unwrap(), "512B");
        assert_eq!(humanize_number(10240).unwrap(), "10KB");
        assert_eq!(humanize_number(1536).unwrap(), "1536B");
        assert_eq!(humanize_number(15 * 1024 * 1024 / 10).unwrap(), "1536KB");
    }
}
