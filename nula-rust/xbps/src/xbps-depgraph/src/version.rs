//! Version comparison — port of libxbps `lib/external/dewey.c`
//! (`xbps_cmpver()` / dewey matching). Moved here from xbps-install so the
//! dependency graph uses the same rules as the rest of the tools.

use std::cmp::Ordering;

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

/// `xbps_cmpver()` as an `Ordering`.
pub fn cmpver_ordering(a: &str, b: &str) -> Ordering {
    match cmpver(a, b) {
        x if x < 0 => Ordering::Less,
        0 => Ordering::Equal,
        _ => Ordering::Greater,
    }
}

/// Check a bare version against a constraint such as `>=1.0_1`, `<2`, `=1.0_1`
/// or `>=1.0<2.0`. An empty constraint matches everything.
pub fn check_version_constraint(version: &str, constraint: &str) -> bool {
    let c = constraint.trim();
    if c.is_empty() {
        return true;
    }
    let b = c.as_bytes();
    let (op, n) = match dewey_mktest(b) {
        Some(x) => x,
        None => {
            // "=1.0" or bare version: equality
            let v = c.strip_prefix('=').unwrap_or(c);
            return cmpver(version, v) == 0;
        }
    };
    // optional upper bound: ">=1.0<2.0"
    if op == DEWEY_GT || op == DEWEY_GE {
        if let Some(i) = b[n..].iter().position(|ch| *ch == b'<') {
            let i2 = n + i;
            if let Some((op2, n2)) = dewey_mktest(&b[i2..]) {
                return dewey_cmp(version.as_bytes(), op, &b[n..i2])
                    && dewey_cmp(version.as_bytes(), op2, &b[i2 + n2..]);
            }
        }
    }
    dewey_cmp(version.as_bytes(), op, &b[n..])
}

// ---- xbps_pkgpattern_match() (lib/util.c), shared by install and dgraph ----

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

// fnmatch(3) with FNM_PERIOD and no FNM_PATHNAME.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pattern_match() {
        assert_eq!(pkgpattern_match("app-2.0_1", "app>=1.0"), 1);
        assert_eq!(pkgpattern_match("app-2.0_1", "app<1.0"), 0);
        assert_eq!(pkgpattern_match("app-2.0_1", "app-2.0_1"), 1);
        assert_eq!(pkgpattern_match("app-2.0_1", "app-[0-9]*"), 1);
        assert_eq!(pkgpattern_match("libb-0.5_1", "libb>=0.5_1"), 1);
    }

    #[test]
    fn cmpver_basic() {
        assert_eq!(cmpver("1.0_1", "1.0_2"), -1);
        assert_eq!(cmpver("1.0_2", "1.0_1"), 1);
        assert_eq!(cmpver("1.0_1", "1.0_1"), 0);
        assert_eq!(cmpver("1.10_1", "1.9_1"), 1);
        assert_eq!(cmpver("1.0rc1_1", "1.0_1"), -1);
    }

    #[test]
    fn constraints() {
        assert!(check_version_constraint("1.0_1", ">=1.0_1"));
        assert!(!check_version_constraint("0.9_1", ">=1.0_1"));
        assert!(check_version_constraint("1.5_1", ">=1.0<2.0"));
        assert!(!check_version_constraint("2.1_1", ">=1.0<2.0"));
        assert!(check_version_constraint("1.0_1", ""));
        assert!(check_version_constraint("1.0_1", "=1.0_1"));
    }
}
