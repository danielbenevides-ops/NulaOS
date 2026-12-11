//! Ports of libxbps string helpers: lib/util.c (pkg_name, pkg_version,
//! pkgpattern_*), lib/external/dewey.c (dewey_match/xbps_cmpver) and a
//! glibc-compatible strerror(3) table.

pub const XBPS_NAME_SIZE: usize = 64;

/// util.c: is_revision()
fn is_revision(s: &[u8]) -> bool {
    if s.is_empty() {
        return false;
    }
    s.iter().all(|c| c.is_ascii_digit() || *c == b'_')
}

/// util.c: xbps_pkg_name(). Returns pkgname of a "name-version_rev" string.
pub fn pkg_name(pkg: &str) -> Option<String> {
    let b = pkg.as_bytes();
    let dash = pkg.rfind('-')?;
    let p = &b[dash..];
    let mut valid = false;
    for i in 1..p.len() {
        if p[i] == b'_' {
            break;
        }
        if p[i].is_ascii_digit() {
            if let Some(off) = p[i + 1..].iter().position(|c| *c == b'_') {
                let r = i + 1 + off;
                valid = is_revision(&p[r + 1..]);
                break;
            }
        }
    }
    if !valid {
        return None;
    }
    let plen = dash + 1;
    if plen > XBPS_NAME_SIZE {
        return None;
    }
    Some(pkg[..dash].to_string())
}

/// util.c: xbps_pkg_version()
pub fn pkg_version(pkg: &str) -> Option<&str> {
    let dash = pkg.rfind('-')?;
    let p = &pkg.as_bytes()[dash + 1..];
    for i in 0..p.len() {
        if p[i] == b'_' {
            break;
        }
        if p[i].is_ascii_digit() {
            if let Some(off) = p[i + 1..].iter().position(|c| *c == b'_') {
                let r = i + 1 + off;
                if !is_revision(&p[r + 1..]) {
                    break;
                }
                return Some(&pkg[dash + 1..]);
            }
        }
    }
    None
}

fn strpbrk(s: &str, set: &str) -> Option<usize> {
    s.bytes().position(|c| set.as_bytes().contains(&c))
}

/// util.c: xbps_pkgpattern_name()
pub fn pkgpattern_name(pkg: &str) -> Option<String> {
    let idx = strpbrk(pkg, "><*?[]")?;
    // plen = idx + 1; `strlen(pkg) < plen-2` with size_t underflow when idx==0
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

/// util.c: xbps_pkgpattern_version()
pub fn pkgpattern_version(pkg: &str) -> Option<&str> {
    strpbrk(pkg, "><*?[]").map(|i| &pkg[i..])
}

// ---------------------------------------------------------------- dewey.c

#[derive(Clone, Copy, PartialEq)]
enum Op {
    Lt,
    Le,
    Eq,
    Ge,
    Gt,
    Ne,
}

const TESTS: &[(&str, Op)] = &[
    ("<=", Op::Le),
    ("<", Op::Lt),
    (">=", Op::Ge),
    (">", Op::Gt),
    ("==", Op::Eq),
    ("!=", Op::Ne),
];

const ALPHA: i64 = -3;
const BETA: i64 = -2;
const RC: i64 = -1;
const DOT: i64 = 0;

const MODIFIERS: &[(&str, i64)] = &[
    ("alpha", ALPHA),
    ("beta", BETA),
    ("pre", RC),
    ("rc", RC),
    ("pl", DOT),
    (".", DOT),
];

fn starts_with_ci(s: &[u8], p: &str) -> bool {
    s.len() >= p.len() && s[..p.len()].eq_ignore_ascii_case(p.as_bytes())
}

fn dewey_mktest(test: &[u8]) -> Option<(Op, usize)> {
    TESTS
        .iter()
        .find(|(s, _)| starts_with_ci(test, s))
        .map(|(s, op)| (*op, s.len()))
}

struct Arr {
    v: Vec<i64>,
    revision: i64,
}

fn mkversion(num: &[u8]) -> Arr {
    let mut a = Arr { v: Vec::new(), revision: 0 };
    let mut i = 0;
    'outer: while i < num.len() {
        let s = &num[i..];
        if s[0].is_ascii_digit() {
            let mut n: i64 = 0;
            let mut j = 0;
            while j < s.len() && s[j].is_ascii_digit() {
                n = n.wrapping_mul(10).wrapping_add((s[j] - b'0') as i64);
                j += 1;
            }
            a.v.push(n);
            i += j;
            continue;
        }
        for (m, val) in MODIFIERS {
            if starts_with_ci(s, m) {
                a.v.push(*val);
                i += m.len();
                continue 'outer;
            }
        }
        if s[0] == b'_' {
            let mut n: i64 = 0;
            let mut j = 1;
            while j < s.len() && s[j].is_ascii_digit() {
                n = n.wrapping_mul(10).wrapping_add((s[j] - b'0') as i64);
                j += 1;
            }
            a.revision = n;
            i += j;
            continue;
        }
        if s[0].is_ascii_alphabetic() {
            a.v.push(DOT);
            a.v.push((s[0].to_ascii_lowercase() - b'a') as i64 + 1);
        }
        i += 1;
    }
    a
}

fn result(cmp: i64, op: Op) -> bool {
    match op {
        Op::Lt => cmp < 0,
        Op::Le => cmp <= 0,
        Op::Gt => cmp > 0,
        Op::Ge => cmp >= 0,
        Op::Eq => cmp == 0,
        Op::Ne => cmp != 0,
    }
}

fn dewey_cmp(lhs: &[u8], op: Op, rhs: &[u8]) -> bool {
    let l = mkversion(lhs);
    let r = mkversion(rhs);
    let c = l.v.len().max(r.v.len());
    for i in 0..c {
        let a = l.v.get(i).copied().unwrap_or(0);
        let b = r.v.get(i).copied().unwrap_or(0);
        if a - b != 0 {
            return result(a - b, op);
        }
    }
    result(l.revision - r.revision, op)
}

/// dewey.c: xbps_cmpver()
#[allow(dead_code)]
pub fn cmpver(a: &str, b: &str) -> i32 {
    if dewey_cmp(a.as_bytes(), Op::Lt, b.as_bytes()) {
        -1
    } else if dewey_cmp(a.as_bytes(), Op::Gt, b.as_bytes()) {
        1
    } else {
        0
    }
}

/// dewey.c: dewey_match() (1 match, 0 no match, -1 error)
fn dewey_match(pattern: &str, pkg: &str) -> i32 {
    let version = match pkg.rfind('-') {
        Some(v) => v,
        None => return 0,
    };
    let sep = match strpbrk(pattern, "<>") {
        Some(s) => s,
        None => return -1,
    };
    if sep != version || pkg.as_bytes()[..version] != pattern.as_bytes()[..version] {
        return 0;
    }
    let ver = &pkg.as_bytes()[version + 1..];
    let pb = pattern.as_bytes();
    let (op, n) = match dewey_mktest(&pb[sep..]) {
        Some(x) => x,
        None => return 0,
    };
    let sep = sep + n;
    let mut sep2 = None;
    if op == Op::Gt || op == Op::Ge {
        if let Some(off) = pb[sep..].iter().position(|c| *c == b'<') {
            let s2 = sep + off;
            let (op2, n2) = match dewey_mktest(&pb[s2..]) {
                Some(x) => x,
                None => return 0,
            };
            if !dewey_cmp(ver, op2, &pb[s2 + n2..]) {
                return 0;
            }
            sep2 = Some(s2);
        }
    }
    let rhs = match sep2 {
        Some(s2) => &pb[sep..s2.min(sep + 1023)],
        None => &pb[sep..],
    };
    if dewey_cmp(ver, op, rhs) {
        1
    } else {
        0
    }
}

/// fnmatch(3) with FNM_PERIOD (leading '.' must be matched literally).
fn fnmatch(p: &[u8], t: &[u8], at_start: bool) -> bool {
    if p.is_empty() {
        return t.is_empty();
    }
    let leading_dot = at_start && !t.is_empty() && t[0] == b'.';
    match p[0] {
        b'*' => {
            if leading_dot {
                return false;
            }
            fnmatch(&p[1..], t, false) || (!t.is_empty() && fnmatch(p, &t[1..], false))
        }
        b'?' => !t.is_empty() && !leading_dot && fnmatch(&p[1..], &t[1..], false),
        b'[' => {
            if t.is_empty() || leading_dot {
                return false;
            }
            let mut i = 1;
            let negate = i < p.len() && (p[i] == b'!' || p[i] == b'^');
            if negate {
                i += 1;
            }
            let mut matched = false;
            let mut first = true;
            while i < p.len() && (p[i] != b']' || first) {
                first = false;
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
                // unterminated bracket: literal '['
                return t[0] == b'[' && fnmatch(&p[1..], &t[1..], false);
            }
            matched != negate && fnmatch(&p[i + 1..], &t[1..], false)
        }
        c => !t.is_empty() && t[0] == c && fnmatch(&p[1..], &t[1..], false),
    }
}

/// util.c: xbps_pkgpattern_match(pkg, pattern)
pub fn pkgpattern_match(pkg: &str, pattern: &str) -> i32 {
    if pattern == pkg {
        return 1;
    }
    if strpbrk(pattern, "<>").is_some() {
        return dewey_match(pattern, pkg);
    }
    if strpbrk(pattern, "*?[]").is_some() && fnmatch(pattern.as_bytes(), pkg.as_bytes(), true) {
        return 1;
    }
    0
}

// ---------------------------------------------------------------- errno

pub const ENOENT: i32 = 2;
pub const EIO: i32 = 5;
pub const EINVAL: i32 = 22;
pub const ENODEV: i32 = 19;

/// glibc strerror(3) text.
pub fn strerror(e: i32) -> String {
    let s = match e {
        0 => "Success",
        1 => "Operation not permitted",
        2 => "No such file or directory",
        3 => "No such process",
        4 => "Interrupted system call",
        5 => "Input/output error",
        6 => "No such device or address",
        7 => "Argument list too long",
        8 => "Exec format error",
        9 => "Bad file descriptor",
        10 => "No child processes",
        11 => "Resource temporarily unavailable",
        12 => "Cannot allocate memory",
        13 => "Permission denied",
        14 => "Bad address",
        15 => "Block device required",
        16 => "Device or resource busy",
        17 => "File exists",
        18 => "Invalid cross-device link",
        19 => "No such device",
        20 => "Not a directory",
        21 => "Is a directory",
        22 => "Invalid argument",
        23 => "Too many open files in system",
        24 => "Too many open files",
        25 => "Inappropriate ioctl for device",
        26 => "Text file busy",
        27 => "File too large",
        28 => "No space left on device",
        29 => "Illegal seek",
        30 => "Read-only file system",
        31 => "Too many links",
        32 => "Broken pipe",
        33 => "Numerical argument out of domain",
        34 => "Numerical result out of range",
        35 => "Resource deadlock avoided",
        36 => "File name too long",
        37 => "No locks available",
        38 => "Function not implemented",
        39 => "Directory not empty",
        40 => "Too many levels of symbolic links",
        _ => return format!("Unknown error {}", e),
    };
    s.to_string()
}

/// Map a std::io::Error to a POSIX errno value.
pub fn io_errno(e: &std::io::Error) -> i32 {
    #[cfg(unix)]
    if let Some(c) = e.raw_os_error() {
        return c;
    }
    use std::io::ErrorKind::*;
    match e.kind() {
        NotFound => ENOENT,
        PermissionDenied => 13,
        AlreadyExists => 17,
        InvalidInput | InvalidData => EINVAL,
        WouldBlock => 11,
        _ => EIO,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        assert_eq!(pkg_name("foo-1.0_1").as_deref(), Some("foo"));
        assert_eq!(pkg_name("foo-bar-2.3_12").as_deref(), Some("foo-bar"));
        assert_eq!(pkg_name("foo"), None);
        assert_eq!(pkg_version("foo-1.0_1"), Some("1.0_1"));
        assert_eq!(pkgpattern_name("glibc>=2.0_1").as_deref(), Some("glibc"));
        assert_eq!(pkgpattern_name("foo-[0-9]*").as_deref(), Some("foo"));
        assert_eq!(pkgpattern_match("glibc-2.39_1", "glibc>=2.0_1"), 1);
        assert_eq!(pkgpattern_match("glibc-1.9_1", "glibc>=2.0_1"), 0);
        assert_eq!(pkgpattern_match("glibc-2.5_1", "glibc>=2.0<3"), 1);
        assert_eq!(pkgpattern_match("foo-1.0_1", "foo-[0-9]*"), 1);
        assert_eq!(cmpver("1.0_2", "1.0_1"), 1);
        assert_eq!(cmpver("1.0rc1_1", "1.0_1"), -1);
    }
}
