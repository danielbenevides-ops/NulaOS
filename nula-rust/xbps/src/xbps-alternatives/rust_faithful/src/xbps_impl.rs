// This file is `include!`d into `xbps.rs`.

use plist::{Dictionary, Value};
use std::fs;
use std::io::{self, Write as _};
use std::sync::atomic::{AtomicI32, Ordering};

/* ------------------------------------------------------------------ */
/* include/xbps.h.in                                                   */
/* ------------------------------------------------------------------ */

pub const XBPS_VERSION: &str = "0.60.5";
pub const XBPS_API_VERSION: &str = "20250629";
pub const XBPS_GIT: &str = "b834536";
pub fn xbps_relver() -> String {
    format!("XBPS: {} API: {} GIT: {}", XBPS_VERSION, XBPS_API_VERSION, XBPS_GIT)
}
pub const XBPS_META_PATH: &str = "var/db/xbps";
pub const XBPS_PKGDB: &str = "pkgdb-0.38.plist";
pub const XBPS_SYSCONF_PATH: &str = "/etc/xbps.d";

pub const XBPS_FLAG_VERBOSE: u32 = 0x0000_0001;
pub const XBPS_FLAG_DEBUG: u32 = 0x0000_0004;
pub const XBPS_FLAG_IGNORE_CONF_REPOS: u32 = 0x0000_4000;
pub const XBPS_FLAG_DISABLE_SYSLOG: u32 = 0x0000_8000;

/* errno values (Linux) so that strerror() output matches the C tool */
pub const EPERM: i32 = 1;
pub const ENOENT: i32 = 2;
pub const EIO: i32 = 5;
pub const EACCES: i32 = 13;
pub const EEXIST: i32 = 17;
pub const ENOTDIR: i32 = 20;
pub const EINVAL: i32 = 22;
pub const ENOTSUP: i32 = 95;
pub const ENOBUFS: i32 = 105;

pub fn strerror(e: i32) -> String {
    match e {
        0 => "Success".into(),
        EPERM => "Operation not permitted".into(),
        ENOENT => "No such file or directory".into(),
        EIO => "Input/output error".into(),
        EACCES => "Permission denied".into(),
        EEXIST => "File exists".into(),
        ENOTDIR => "Not a directory".into(),
        EINVAL => "Invalid argument".into(),
        ENOTSUP => "Operation not supported".into(),
        ENOBUFS => "No buffer space available".into(),
        n => format!("Unknown error {}", n),
    }
}

/// Map a host io::Error onto a Linux errno.
pub fn io_errno(e: &io::Error) -> i32 {
    #[cfg(windows)]
    if let Some(1314) = e.raw_os_error() {
        // ERROR_PRIVILEGE_NOT_HELD (symlink creation without privilege)
        return EPERM;
    }
    match e.kind() {
        io::ErrorKind::NotFound => ENOENT,
        io::ErrorKind::PermissionDenied => EACCES,
        io::ErrorKind::AlreadyExists => EEXIST,
        io::ErrorKind::InvalidInput | io::ErrorKind::InvalidData => EINVAL,
        _ => EIO,
    }
}

/* ------------------------------------------------------------------ */
/* lib/log.c                                                           */
/* ------------------------------------------------------------------ */

static XBPS_DEBUG_LEVEL: AtomicI32 = AtomicI32::new(0);
static XBPS_VERBOSE_LEVEL: AtomicI32 = AtomicI32::new(0);

pub fn xbps_dbg_printf(msg: &str) {
    if XBPS_DEBUG_LEVEL.load(Ordering::Relaxed) == 0 {
        return;
    }
    let _ = io::stdout().flush();
    eprint!("[DEBUG] {}", msg);
}

pub fn xbps_error_printf(msg: &str) {
    let _ = io::stdout().flush();
    eprint!("ERROR: {}", msg);
}

pub fn xbps_warn_printf(msg: &str) {
    let _ = io::stdout().flush();
    eprint!("WARNING: {}", msg);
}

/* ------------------------------------------------------------------ */
/* struct xbps_handle                                                  */
/* ------------------------------------------------------------------ */

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XbpsState {
    AltgroupAdded,
    AltgroupRemoved,
    AltgroupSwitched,
    AltgroupLinkAdded,
    AltgroupLinkRemoved,
}

pub struct XbpsStateCbData<'a> {
    pub xhp: &'a XbpsHandle,
    pub state: XbpsState,
    pub desc: Option<&'a str>,
}

pub type StateCb = fn(&XbpsStateCbData<'_>) -> i32;

#[derive(Default)]
pub struct XbpsHandle {
    pub rootdir: String,
    pub confdir: String,
    pub metadir: String,
    pub pkgdb_plist: Option<String>,
    pub pkgdb: Option<Dictionary>,
    pub flags: u32,
    pub state_cb: Option<StateCb>,
    pub repositories: Vec<String>,
    lock: Option<fs::File>,
    cached_rv: i32,
}

/// xbps_set_cb_state(): format desc and forward to the client callback.
pub fn xbps_set_cb_state(xhp: &XbpsHandle, state: XbpsState, desc: &str) {
    if let Some(cb) = xhp.state_cb {
        let d = XbpsStateCbData { xhp, state, desc: Some(desc) };
        cb(&d);
    }
}

/// xbps_repo_store(): append a repository URL (only stored; repository
/// pools are not implemented in this reconstruction).
pub fn xbps_repo_store(xhp: &mut XbpsHandle, url: &str) -> bool {
    if xhp.repositories.iter().any(|r| r == url) {
        return false;
    }
    xhp.repositories.insert(0, url.to_string());
    true
}

/* ------------------------------------------------------------------ */
/* lib/util_path.c                                                     */
/* ------------------------------------------------------------------ */

/// Host adaptation: on Windows an absolute path starts with a drive
/// ("H:/..."); backslashes are normalised to '/' so the C string logic holds.
fn host_norm(p: &str) -> String {
    if cfg!(windows) {
        p.replace('\\', "/")
    } else {
        p.to_string()
    }
}

fn is_abs(p: &str) -> bool {
    if p.starts_with('/') {
        return true;
    }
    let b = p.as_bytes();
    cfg!(windows) && b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

/// xbps_path_clean(): lexical cleanup (port of the Go-style algorithm).
pub fn xbps_path_clean(dst: &str) -> String {
    let src = dst.as_bytes();
    let rooted = src.first() == Some(&b'/');
    let mut d: Vec<u8> = Vec::with_capacity(src.len() + 1);
    let mut p = 0usize;
    let mut dotdot = 0usize;
    if rooted {
        d.push(b'/');
        p = 1;
        dotdot = 1;
    }
    while p < src.len() {
        match src[p] {
            b'/' => p += 1,
            b'.' if p + 1 == src.len() || src[p + 1] == b'/' => p += 1,
            b'.' if src.get(p + 1) == Some(&b'.')
                && (p + 2 == src.len() || src[p + 2] == b'/') =>
            {
                p += 2;
                if d.len() > dotdot {
                    /* can backtrack: d--; for (; d > dotdot && *d != '/'; d--) */
                    let mut ptr = d.len() - 1;
                    while ptr > dotdot && d[ptr] != b'/' {
                        ptr -= 1;
                    }
                    d.truncate(ptr);
                } else if !rooted {
                    if !d.is_empty() {
                        d.push(b'/');
                    }
                    d.push(b'.');
                    d.push(b'.');
                    dotdot = d.len();
                }
            }
            _ => {
                if d.len() > usize::from(rooted) {
                    d.push(b'/');
                }
                while p < src.len() && src[p] != b'/' {
                    d.push(src[p]);
                    p += 1;
                }
            }
        }
    }
    if d.is_empty() {
        d.push(b'.');
    }
    String::from_utf8_lossy(&d).into_owned()
}

/// POSIX dirname(3).
pub fn dirname(path: &str) -> String {
    let b = path.trim_end_matches('/');
    if b.is_empty() {
        return if path.starts_with('/') { "/".into() } else { ".".into() };
    }
    match b.rfind('/') {
        None => ".".into(),
        Some(i) => {
            let d = b[..i].trim_end_matches('/');
            if d.is_empty() { "/".into() } else { d.to_string() }
        }
    }
}

/// xbps_mkpath(path, 0755): returns 0 or an errno.
pub fn xbps_mkpath(path: &str) -> i32 {
    match fs::create_dir_all(path) {
        Ok(()) => 0,
        Err(e) => io_errno(&e),
    }
}

/* ------------------------------------------------------------------ */
/* lib/initend.c                                                       */
/* ------------------------------------------------------------------ */

pub fn xbps_init(xhp: &mut XbpsHandle) -> i32 {
    if xhp.flags & XBPS_FLAG_DEBUG != 0 {
        XBPS_DEBUG_LEVEL.store(1, Ordering::Relaxed);
    }
    if xhp.flags & XBPS_FLAG_VERBOSE != 0 {
        XBPS_VERBOSE_LEVEL.store(1, Ordering::Relaxed);
    }
    xbps_dbg_printf(&format!("{}\n", xbps_relver()));

    /* Set rootdir */
    xhp.rootdir = host_norm(&xhp.rootdir);
    if xhp.rootdir.is_empty() {
        xhp.rootdir = "/".into();
    } else if !is_abs(&xhp.rootdir) {
        let cwd = match std::env::current_dir() {
            Ok(c) => host_norm(&c.to_string_lossy()),
            Err(_) => return ENOBUFS,
        };
        xhp.rootdir = format!("{}/{}", cwd, xhp.rootdir);
    }
    xhp.rootdir = xbps_path_clean(&xhp.rootdir);

    /* set confdir */
    xhp.confdir = host_norm(&xhp.confdir);
    if xhp.confdir.is_empty() {
        xhp.confdir = format!("{}/{}", xhp.rootdir, XBPS_SYSCONF_PATH);
    } else if !is_abs(&xhp.confdir) {
        xhp.confdir = format!("{}/{}", xhp.rootdir, xhp.confdir);
    }
    xhp.confdir = xbps_path_clean(&xhp.confdir);

    /* xbps_conf_init(): xbps.d parsing is not reconstructed (stub). */

    if let Ok(p) = std::env::var("XBPS_SYSLOG") {
        if p.eq_ignore_ascii_case("true") {
            xhp.flags &= !XBPS_FLAG_DISABLE_SYSLOG;
        } else if p.eq_ignore_ascii_case("false") {
            xhp.flags |= XBPS_FLAG_DISABLE_SYSLOG;
        }
    }

    /* Set metadir */
    xhp.metadir = xbps_path_clean(&format!("{}/{}", xhp.rootdir, XBPS_META_PATH));

    if xhp.flags & XBPS_FLAG_DEBUG != 0 {
        for (i, r) in xhp.repositories.iter().enumerate() {
            xbps_dbg_printf(&format!("Repository[{}]={}\n", i, r));
        }
    }
    0
}

pub fn xbps_end(xhp: &mut XbpsHandle) {
    xbps_pkgdb_release(xhp);
}

/* ------------------------------------------------------------------ */
/* lib/util.c                                                          */
/* ------------------------------------------------------------------ */

fn is_revision(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    s.bytes().all(|c| c.is_ascii_digit() || c == b'_')
}

/// xbps_pkg_version(): returns the version part of a pkgver.
pub fn xbps_pkg_version(pkg: &str) -> Option<&str> {
    let i = pkg.rfind('-')?;
    let p = &pkg[i + 1..];
    let b = p.as_bytes();
    for j in 0..b.len() {
        if b[j] == b'_' {
            break;
        }
        if b[j].is_ascii_digit() {
            if let Some(r) = p[j + 1..].find('_') {
                if !is_revision(&p[j + 1 + r + 1..]) {
                    break;
                }
                return Some(p);
            }
        }
    }
    None
}

/// xbps_pkg_name(): returns the pkgname part of a pkgver.
pub fn xbps_pkg_name(pkg: &str) -> Option<String> {
    let i = pkg.rfind('-')?;
    let p = &pkg[i..];
    let b = p.as_bytes();
    let mut valid = false;
    for j in 1..b.len() {
        if b[j] == b'_' {
            break;
        }
        if b[j].is_ascii_digit() {
            if let Some(r) = p[j + 1..].find('_') {
                valid = is_revision(&p[j + 1 + r + 1..]);
                break;
            }
        }
    }
    if !valid {
        return None;
    }
    Some(pkg[..i].to_string())
}

pub fn xbps_pkgpattern_version(pkg: &str) -> bool {
    pkg.contains(|c| "><*?[]".contains(c))
}

/* ------------------------------------------------------------------ */
/* lib/plist_find.c                                                    */
/* ------------------------------------------------------------------ */

/// xbps_find_pkg_in_dict(): returns the pkgdb *key* of the matching pkg.
fn xbps_find_pkg_in_dict(d: &Dictionary, pkg: &str) -> Option<String> {
    if xbps_pkgpattern_version(pkg) {
        /* match_pkg_by_pattern(): pattern matching not reconstructed (stub) */
        return None;
    } else if xbps_pkg_version(pkg).is_some() {
        let pkgname = match xbps_pkg_name(pkg) {
            Some(n) => n,
            None => {
                xbps_error_printf(&format!("invalid pkgver: {}\n", pkg));
                return None;
            }
        };
        let pd = d.get(&pkgname)?.as_dictionary()?;
        let pkgver = match pd.get("pkgver").and_then(Value::as_string) {
            Some(v) => v,
            None => {
                xbps_error_printf("missing `pkgver` property\n");
                return None;
            }
        };
        if pkgver == pkg {
            return Some(pkgname);
        }
        return None;
    }
    d.get(pkg)?.as_dictionary()?;
    Some(pkg.to_string())
}

/* ------------------------------------------------------------------ */
/* lib/pkgdb.c                                                         */
/* ------------------------------------------------------------------ */

fn internalize(path: &str) -> Result<Dictionary, i32> {
    match fs::read(path) {
        Err(e) => Err(io_errno(&e)),
        Ok(buf) => match Value::from_reader(io::Cursor::new(buf)) {
            Ok(Value::Dictionary(d)) => Ok(d),
            _ => Err(EINVAL),
        },
    }
}

fn sort_recursive(v: &mut Value) {
    match v {
        Value::Dictionary(d) => {
            d.sort_keys();
            for (_, x) in d.iter_mut() {
                sort_recursive(x);
            }
        }
        Value::Array(a) => a.iter_mut().for_each(sort_recursive),
        _ => {}
    }
}

/// xbps_dictionary_externalize_to_file(): proplib writes keys sorted and
/// replaces the file atomically via a temp file + rename.
fn externalize(d: &Dictionary, path: &str) -> Result<(), i32> {
    let mut v = Value::Dictionary(d.clone());
    sort_recursive(&mut v);
    let tmp = format!("{}.tmp{}", path, std::process::id());
    let mut buf: Vec<u8> = Vec::new();
    v.to_writer_xml(&mut buf).map_err(|_| EINVAL)?;
    buf.push(b'\n');
    fs::write(&tmp, &buf).map_err(|e| io_errno(&e))?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        io_errno(&e)
    })
}

pub fn xbps_pkgdb_update(xhp: &mut XbpsHandle, flush: bool, update: bool) -> i32 {
    let mut rv = 0;

    if xhp.cached_rv != 0 && !flush {
        return xhp.cached_rv;
    }
    let path = xhp.pkgdb_plist.clone().unwrap_or_default();

    if flush {
        if let Some(pkgdb) = xhp.pkgdb.take() {
            let storage = internalize(&path).ok();
            if storage.as_ref() != Some(&pkgdb) {
                /* flush dictionary to storage */
                if let Err(e) = externalize(&pkgdb, &path) {
                    xhp.pkgdb = Some(pkgdb);
                    return e;
                }
            }
            xhp.cached_rv = 0;
        }
    }
    if !update {
        return rv;
    }

    /* update copy in memory */
    match internalize(&path) {
        Ok(d) => xhp.pkgdb = Some(d),
        Err(e) => {
            rv = e;
            if rv == ENOENT {
                xhp.pkgdb = Some(Dictionary::new());
            } else {
                xbps_error_printf(&format!("cannot access to pkgdb: {}\n", strerror(rv)));
            }
            xhp.cached_rv = rv;
        }
    }
    rv
}

fn pkgdb_map_names(xhp: &mut XbpsHandle) -> i32 {
    let pkgdb = match xhp.pkgdb.as_mut() {
        Some(d) if d.len() > 0 => d,
        _ => return 0,
    };
    for (_, obj) in pkgdb.iter_mut() {
        let pkgd = match obj.as_dictionary_mut() {
            Some(d) => d,
            None => continue,
        };
        let pkgver = match pkgd.get("pkgver").and_then(Value::as_string) {
            Some(p) => p.to_string(),
            None => continue,
        };
        match xbps_pkg_name(&pkgver) {
            Some(n) => {
                pkgd.insert("pkgname".into(), Value::String(n));
            }
            None => return EINVAL,
        }
    }
    0
}

pub fn xbps_pkgdb_init(xhp: &mut XbpsHandle) -> i32 {
    if xhp.pkgdb.is_some() {
        return 0;
    }
    if xhp.pkgdb_plist.is_none() {
        xhp.pkgdb_plist = Some(format!("{}/{}", xhp.metadir, XBPS_PKGDB));
    }
    let rv = xbps_pkgdb_update(xhp, false, true);
    if rv != 0 {
        if rv != ENOENT {
            xbps_error_printf(&format!("failed to initialize pkgdb: {}\n", strerror(rv)));
        }
        return rv;
    }
    let rv = pkgdb_map_names(xhp);
    if rv != 0 {
        xbps_dbg_printf(&format!("[pkgdb] pkgdb_map_names {}\n", strerror(rv)));
        return rv;
    }
    /* pkgdb_map_vpkgs(): virtual packages are not reconstructed (stub). */
    xbps_dbg_printf("[pkgdb] initialized ok.\n");
    0
}

/// xbps_pkgdb_get_pkg(): returns the pkgdb key of the package dictionary.
pub fn xbps_pkgdb_get_pkg(xhp: &mut XbpsHandle, pkg: &str) -> Option<String> {
    if xbps_pkgdb_init(xhp) != 0 {
        return None;
    }
    xbps_find_pkg_in_dict(xhp.pkgdb.as_ref()?, pkg)
}

pub fn pkgdb_dict<'a>(xhp: &'a XbpsHandle, key: &str) -> Option<&'a Dictionary> {
    xhp.pkgdb.as_ref()?.get(key)?.as_dictionary()
}

pub fn xbps_pkgdb_lock(xhp: &mut XbpsHandle) -> i32 {
    let path = format!("{}/lock", xhp.metadir);
    let rv = xbps_mkpath(&xhp.metadir);
    if rv != 0 && rv != EEXIST {
        xbps_error_printf(&format!(
            "failed to create metadir: {}: {}\n", xhp.metadir, strerror(rv)));
        return -rv;
    }
    let f = match fs::OpenOptions::new().create(true).write(true).open(&path) {
        Ok(f) => f,
        Err(e) => {
            let rv = io_errno(&e);
            xbps_error_printf(&format!(
                "failed to lock package database: {}\n", strerror(rv)));
            return -rv;
        }
    };
    if f.try_lock().is_err() {
        xbps_warn_printf("package database locked, waiting...\n");
        if let Err(e) = f.lock() {
            let rv = io_errno(&e);
            xbps_error_printf(&format!(
                "failed to lock file: {}: {}\n", path, strerror(rv)));
            return -rv;
        }
    }
    xhp.lock = Some(f);
    0
}

pub fn xbps_pkgdb_unlock(xhp: &mut XbpsHandle) {
    if let Some(f) = xhp.lock.take() {
        let _ = f.unlock();
    }
}

pub fn xbps_pkgdb_release(xhp: &mut XbpsHandle) {
    xbps_pkgdb_unlock(xhp);
    xhp.pkgdb = None;
    xbps_dbg_printf("[pkgdb] released ok.\n");
}

/* ------------------------------------------------------------------ */
/* proplib helpers                                                     */
/* ------------------------------------------------------------------ */

/// xbps_dictionary_all_keys(): proplib returns keys in sorted order.
pub fn all_keys(d: &Dictionary) -> Vec<String> {
    let mut k: Vec<String> = d.keys().cloned().collect();
    k.sort();
    k
}

pub fn array_cstrings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|x| x.as_string().map(String::from)).collect())
        .unwrap_or_default()
}

/* ------------------------------------------------------------------ */
/* lib/package_alternatives.c                                          */
/* ------------------------------------------------------------------ */

fn left(s: &str) -> Option<String> {
    s.find(':').map(|i| s[..i].to_string())
}

fn right(s: &str) -> Option<&str> {
    s.find(':').map(|i| &s[i + 1..])
}

/// normpath(): exact port of the in-place C routine (including quirks).
fn normpath(path: &mut Vec<u8>) {
    // work on a NUL-terminated buffer to mirror strncmp semantics
    path.push(0);
    'restart: loop {
        let mut p = 0usize;
        let mut seg: Option<usize> = None;
        while path[p] != 0 {
            let rest = &path[p..];
            let starts = |s: &[u8], n: usize| -> bool {
                // strncmp(rest, s, n) == 0, s NUL-padded to n
                for i in 0..n {
                    let a = rest.get(i).copied().unwrap_or(0);
                    let b = s.get(i).copied().unwrap_or(0);
                    if a != b {
                        return false;
                    }
                    if a == 0 {
                        return true;
                    }
                }
                true
            };
            if starts(b"/../", 4) || starts(b"/..", 4) {
                let dst = seg.unwrap_or(p);
                let tail: Vec<u8> = path[p + 3..].to_vec();
                path.truncate(dst);
                path.extend_from_slice(&tail);
                continue 'restart;
            } else if starts(b"/./", 3) || starts(b"/.", 3) {
                let tail: Vec<u8> = path[p + 2..].to_vec();
                path.truncate(p);
                path.extend_from_slice(&tail);
            } else if starts(b"//", 2) || starts(b"/", 2) {
                let tail: Vec<u8> = path[p + 1..].to_vec();
                path.truncate(p);
                path.extend_from_slice(&tail);
            }
            if path[p] == b'/' {
                seg = Some(p);
            }
            if path[p] == 0 {
                break;
            }
            p += 1;
        }
        break;
    }
    path.pop();
}

/// relpath(): exact port of the C routine.
fn relpath(from: &str, to: &str) -> String {
    assert!(from.starts_with('/'));
    assert!(to.starts_with('/'));
    let mut f = from.as_bytes().to_vec();
    let mut t = to.as_bytes().to_vec();
    normpath(&mut f);
    normpath(&mut t);
    f.push(0);
    t.push(0);

    let (mut fi, mut ti) = (0usize, 0usize);
    let mut p = 0usize;
    while f[fi] == t[ti] && t[ti] != 0 {
        if t[ti] == b'/' {
            p = ti;
        }
        fi += 1;
        ti += 1;
    }

    let mut up: i64 = -1;
    let mut cur: Option<usize> = fi.checked_sub(1);
    while let Some(c) = cur {
        if f[c] == 0 {
            break;
        }
        cur = f[c + 1..].iter().position(|&b| b == b'/').map(|i| c + 1 + i);
        up += 1;
    }

    let mut rel = String::new();
    for _ in 0..up.max(0) {
        rel.push_str("../");
    }
    if t[p] != 0 {
        let end = t.len() - 1;
        rel.push_str(&String::from_utf8_lossy(&t[p + 1..end]));
    }
    rel
}

fn is_symlink(path: &str) -> bool {
    fs::symlink_metadata(path).map(|m| m.file_type().is_symlink()).unwrap_or(false)
}

/// unlink(2) of a symlink. On Windows a directory symlink needs rmdir.
fn unlink(path: &str) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) => {
            if cfg!(windows) && is_symlink(path) {
                fs::remove_dir(path)
            } else {
                Err(e)
            }
        }
    }
}

/// symlink(2). Host adaptation on Windows: '/' in the (relative) target is
/// stored as '\' and a dir- vs file-symlink is chosen from the target.
fn symlink(target: &str, linkpath: &str) -> io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, linkpath)
    }
    #[cfg(windows)]
    {
        let wtarget = target.replace('/', "\\");
        let base = std::path::Path::new(linkpath)
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_default();
        let resolved = if is_abs(target) { target.into() } else { base.join(&wtarget) };
        if resolved.is_dir() {
            std::os::windows::fs::symlink_dir(&wtarget, linkpath)
        } else {
            std::os::windows::fs::symlink_file(&wtarget, linkpath)
        }
    }
}

fn remove_symlinks(xhp: &XbpsHandle, a: &[String], grname: &str) -> i32 {
    for s in a {
        let l = left(s).expect("assert(l)");
        let lnk = if !l.starts_with('/') {
            let tgt = right(s).expect("assert(tgt)");
            let tgt_dir = dirname(tgt);
            format!("{}{}/{}", xhp.rootdir, tgt_dir, l)
        } else {
            format!("{}{}", xhp.rootdir, l)
        };
        if !is_symlink(&lnk) {
            continue;
        }
        xbps_set_cb_state(xhp, XbpsState::AltgroupLinkRemoved, &format!(
            "Removing '{}' alternatives group symlink: {}", grname, l));
        let _ = unlink(&lnk);
    }
    0
}

fn create_symlinks(xhp: &XbpsHandle, a: &[String], grname: &str) -> i32 {
    for alternative in a {
        // strtok(alternative, ":") twice
        let mut toks = alternative.split(':').filter(|t| !t.is_empty());
        let (tok1, tok2) = match (toks.next(), toks.next()) {
            (Some(a), Some(b)) => (a, b),
            _ => return EINVAL,
        };

        let mut target = tok2.to_string();
        let dir = dirname(tok2);

        /* add target dir to relative links */
        let linkpath = if !tok1.starts_with('/') {
            format!("{}/{}/{}", xhp.rootdir, dir, tok1)
        } else {
            format!("{}/{}", xhp.rootdir, tok1)
        };

        /* create target directory, necessary for dangling symlinks */
        let tdir = format!("{}/{}", xhp.rootdir, dir);
        if tdir != "." {
            let e = xbps_mkpath(&tdir);
            if e != 0 && e != EEXIST {
                xbps_dbg_printf(&format!(
                    "failed to create target dir '{}' for group '{}': {}\n",
                    tdir, grname, strerror(e)));
                return e;
            }
        }

        /* create link directory, necessary for dangling symlinks */
        let ldir = dirname(&linkpath);
        if ldir != "." {
            let e = xbps_mkpath(&ldir);
            if e != 0 && e != EEXIST {
                xbps_dbg_printf(&format!(
                    "failed to create symlink dir '{}' for group '{}': {}\n",
                    ldir, grname, strerror(e)));
                return e;
            }
        }

        xbps_set_cb_state(xhp, XbpsState::AltgroupLinkAdded, &format!(
            "Creating '{}' alternatives group symlink: {} -> {}", grname, tok1, target));

        if target.starts_with('/') {
            target = relpath(&linkpath[xhp.rootdir.len()..], &target);
        }

        let _ = unlink(&linkpath);
        if let Err(e) = symlink(&target, &linkpath) {
            xbps_dbg_printf(&format!(
                "failed to create alt symlink '{}' for group '{}': {}\n",
                linkpath, grname, strerror(io_errno(&e))));
            if cfg!(windows) {
                xbps_dbg_printf(&format!("host error: {}\n", e));
            }
            /* C: rv = symlink(...) == -1 */
            return -1;
        }
    }
    0
}

/// xbps_alternatives_set()
pub fn xbps_alternatives_set(xhp: &mut XbpsHandle, pkgname: &str, group: Option<&str>) -> i32 {
    let mut rv = 0;

    if xbps_pkgdb_init(xhp) != 0 {
        return ENOENT;
    }
    match xhp.pkgdb.as_ref().and_then(|d| d.get("_XBPS_ALTERNATIVES_")) {
        Some(Value::Dictionary(_)) => {}
        _ => return ENOENT,
    }

    let pkgkey = match xbps_pkgdb_get_pkg(xhp, pkgname) {
        Some(k) => k,
        None => return ENOENT,
    };
    let pkgd = pkgdb_dict(xhp, &pkgkey).unwrap().clone();

    let pkg_alternatives = match pkgd.get("alternatives").and_then(Value::as_dictionary) {
        Some(d) if d.len() > 0 => d.clone(),
        _ => return ENOENT,
    };

    if let Some(g) = group {
        if pkg_alternatives.get(g).is_none() {
            return ENOENT;
        }
    }

    let pkgver = pkgd
        .get("pkgver")
        .and_then(Value::as_string)
        .unwrap_or("(null)")
        .to_string();

    let mut prevpkgname: Option<String> = None;
    for keyname in all_keys(&pkg_alternatives) {
        if let Some(g) = group {
            if keyname != g {
                continue;
            }
        }

        let array = match xhp
            .pkgdb
            .as_ref()
            .and_then(|d| d.get("_XBPS_ALTERNATIVES_"))
            .and_then(Value::as_dictionary)
            .and_then(|a| a.get(&keyname))
            .and_then(Value::as_array)
        {
            Some(a) => a.clone(),
            None => continue,
        };

        /* remove symlinks from previous alternative */
        if let Some(first) = array.first().and_then(Value::as_string) {
            prevpkgname = Some(first.to_string());
        }
        if let Some(prev) = prevpkgname.clone() {
            if pkgname != prev {
                if let Some(prevkey) = xbps_pkgdb_get_pkg(xhp, &prev) {
                    let prev_alts = pkgdb_dict(xhp, &prevkey)
                        .and_then(|d| d.get("alternatives"))
                        .and_then(Value::as_dictionary)
                        .cloned();
                    if let Some(pa) = prev_alts {
                        if pa.len() > 0 {
                            rv = remove_symlinks(xhp, &array_cstrings(pa.get(&keyname)), &keyname);
                            if rv != 0 {
                                break;
                            }
                        }
                    }
                }
            }
        }

        /* put this alternative group at the head */
        {
            let arr = xhp
                .pkgdb
                .as_mut()
                .unwrap()
                .get_mut("_XBPS_ALTERNATIVES_")
                .and_then(Value::as_dictionary_mut)
                .unwrap()
                .get_mut(&keyname)
                .and_then(Value::as_array_mut)
                .unwrap();
            if let Some(idx) = arr.iter().position(|v| v.as_string() == Some(pkgname)) {
                arr.remove(idx);
            }
            arr.insert(0, Value::String(pkgname.to_string()));
        }

        /* apply the alternatives group */
        xbps_set_cb_state(xhp, XbpsState::AltgroupAdded, &format!(
            "{}: applying '{}' alternatives group", pkgver, keyname));
        rv = create_symlinks(xhp, &array_cstrings(pkg_alternatives.get(&keyname)), &keyname);
        if rv != 0 || group.is_some() {
            break;
        }
    }
    rv
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn relpath_cases() {
        assert_eq!(relpath("/usr/bin/vi", "/usr/bin/vim"), "vim");
        assert_eq!(relpath("//usr/bin/vi", "/usr/bin/vim"), "vim");
        assert_eq!(relpath("/usr/local/bin/vi", "/usr/bin/vim"), "../../bin/vim");
        assert_eq!(relpath("/usr/share/man/man1/vi.1", "/usr/share/man/man1/vim.1"), "vim.1");
    }
    #[test]
    fn path_clean_cases() {
        assert_eq!(xbps_path_clean("/a//b/./c/../d/"), "/a/b/d");
        assert_eq!(xbps_path_clean("H:/x/../y"), "H:/y");
        assert_eq!(dirname("/usr/bin/vim"), "/usr/bin");
        assert_eq!(dirname("vim"), ".");
    }
    #[test]
    fn pkgname() {
        assert_eq!(xbps_pkg_name("vim-9.1.0000_1").as_deref(), Some("vim"));
        assert!(xbps_pkg_version("vim").is_none());
    }
}
