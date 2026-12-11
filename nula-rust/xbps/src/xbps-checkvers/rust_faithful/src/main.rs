//! Faithful pure-Rust port of xbps-checkvers (bin/xbps-checkvers/main.c,
//! void-linux/xbps b834536).


// NulaOS: alocador mimalloc (feature "mimalloc", desligada por padrão)
#[cfg(feature = "mimalloc")]
#[global_allocator]
static NULA_ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

mod xbps;

use std::collections::HashMap;
use std::fs;
use std::io::{self, Write};
use std::process::{exit, Command, Stdio};

use xbps::{dbg_printf, error_printf, strerror, Dict, Handle};

const GOT_PKGNAME_VAR: u8 = 0x1;
const GOT_VERSION_VAR: u8 = 0x2;
const GOT_REVISION_VAR: u8 = 0x4;

const BUFSIZ: usize = 8192;

type Env = HashMap<String, String>;

struct Rcv {
    prog: String,
    fname: String,
    format: Vec<u8>,
    xbps_conf: Option<String>,
    rootdir: Option<String>,
    distdir: Option<String>,
    /// file buffer, always NUL terminated (buf[len] == 0)
    buf: Vec<u8>,
    cachefile: String,
    have_vars: u8,
    show_all: bool,
    manual: bool,
    installed: bool,
    removed: bool,
    show_removed: bool,
    env: Option<Env>,
    cache: Dict,
    templates: HashMap<String, bool>,
    xhp: Handle,
}

fn show_usage(prog: &str, fail: bool) -> i32 {
    eprint!(
        "Usage: {} [OPTIONS] [FILES...]\n\n\
OPTIONS:\n \
-h, --help              Show usage\n \
-C, --config <dir>      Set path to xbps.d\n \
-D, --distdir <dir>     Set (or override) the path to void-packages\n                         \
(defaults to ~/void-packages)\n \
-d, --debug             Enable debug output to stderr\n \
-e, --removed           List packages present in repos, but not in distdir\n \
-f, --format <fmt>      Output format\n \
-I, --installed         Check for outdated packages in rootdir, rather\n                         \
than in the XBPS repositories\n \
-i, --ignore-conf-repos Ignore repositories defined in xbps.d\n \
-m, --manual            Only process listed files\n \
-R, --repository=<url>  Append repository to the head of repository list\n \
-r, --rootdir <dir>     Set root directory (defaults to /)\n \
-s, --show-all          List all packages, in the format 'pkgname repover srcver'\n     \
--staging           Enable use of staged packages\n\
\n  [FILES...]           Extra packages to process with the outdated\n                         \
ones (only processed if missing).\n",
        prog
    );
    if fail { 1 } else { 0 }
}

/* C string helpers over a NUL-terminated byte buffer. */

fn strchr(b: &[u8], from: usize, c: u8) -> Option<usize> {
    let mut i = from;
    while i < b.len() && b[i] != 0 {
        if b[i] == c {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn at(b: &[u8], i: isize) -> u8 {
    if i < 0 || i as usize >= b.len() { 0 } else { b[i as usize] }
}

/// strncmp(a, b, n) == 0 where `a` is a C literal and `b` starts at b[off].
fn strncmp_eq(a: &[u8], b: &[u8], off: usize, n: usize) -> bool {
    for i in 0..n {
        let ca = a.get(i).copied().unwrap_or(0);
        let cb = at(b, (off + i) as isize);
        if ca != cb {
            return false;
        }
        if ca == 0 {
            return true;
        }
    }
    true
}

fn is_c_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | b'\x0b' | b'\x0c' | b'\r')
}

impl Rcv {
    fn init(&mut self, prog: &str) {
        self.prog = prog.to_string();
        self.have_vars = 0;
        self.buf.clear();
        self.cache = xbps::internalize_from_file(&self.cachefile).unwrap_or_default();
        if let Some(c) = &self.xbps_conf {
            self.xhp.confdir = c.clone();
        }
        if let Some(r) = &self.rootdir {
            self.xhp.rootdir = r.clone();
        }
        if self.xhp.init() != 0 {
            std::process::abort();
        }
        self.templates.clear();
    }

    fn end(&mut self) {
        xbps::externalize_to_file(&self.cache, &self.cachefile);
        let _ = io::stdout().flush();
    }

    fn load_file(&mut self, fname: &str) -> bool {
        self.fname = fname.to_string();
        match fs::read(fname) {
            Ok(mut b) => {
                b.push(0);
                self.buf = b;
                true
            }
            Err(e) => {
                if !self.manual {
                    error_printf(&format!(
                        "FileError: can't open '{}': {}\n",
                        self.fname,
                        strerror(&e)
                    ));
                }
                false
            }
        }
    }

    fn env_get(&self, k: &str) -> Option<&String> {
        self.env.as_ref().and_then(|e| e.get(k))
    }

    /// rcv_sh_substitute(): `str` is buf[start..start+len] (buf is NUL-terminated
    /// and reads may run past `len`, exactly like the C pointer walk).
    fn sh_substitute(&self, start: usize, len: usize) -> Vec<u8> {
        let b = &self.buf;
        let end = (start + len) as isize;
        let mut out: Vec<u8> = Vec::new();
        let mut p = start as isize;
        while at(b, p) != 0 && p < end {
            let ch = at(b, p);
            let mut handled = false;
            if ch == b'$' && p + 1 < end {
                p += 1;
                let reflen: isize;
                let r#ref: isize;
                if at(b, p) == b'(' {
                    p += 1;
                    let rf = p;
                    while at(b, p) != 0 && p < end && at(b, p) != b')' {
                        p += 1;
                    }
                    if at(b, p) != b')' {
                        self.err1();
                    }
                    let cmd = String::from_utf8_lossy(&b[rf as usize..p as usize]).into_owned();
                    match Command::new("sh")
                        .arg("-c")
                        .arg(&cmd)
                        .stdin(Stdio::inherit())
                        .stdout(Stdio::piped())
                        .output()
                    {
                        Ok(o) => {
                            for &c in o.stdout.iter() {
                                if c == b'\n' {
                                    break;
                                }
                                out.push(c);
                            }
                            if !o.status.success() {
                                self.err2(&cmd, None);
                            }
                        }
                        Err(e) => self.err2(&cmd, Some(&e)),
                    }
                    p += 1; // for-loop p++ after `continue`
                    continue;
                } else if at(b, p) == b'{' {
                    p += 1;
                    r#ref = p;
                    while at(b, p) != 0 && p < end && (at(b, p).is_ascii_alphanumeric() || at(b, p) == b'_') {
                        p += 1;
                    }
                    reflen = p - r#ref;
                    match at(b, p) {
                        b'/' | b'%' | b'#' | b':' => {
                            while at(b, p) != 0 && p < end && at(b, p) != b'}' {
                                p += 1;
                            }
                            if at(b, p) != b'}' {
                                self.err1();
                            }
                        }
                        b'}' => {}
                        _ => self.err1(),
                    }
                } else {
                    r#ref = p;
                    while at(b, p) != 0 && p < end && (at(b, p).is_ascii_alphanumeric() || at(b, p) == b'_') {
                        p += 1;
                    }
                    reflen = p - r#ref;
                    p -= 1;
                }
                if reflen > 0 {
                    if reflen >= 1024 {
                        error_printf("out of memory\n");
                        exit(1);
                    }
                    let name = String::from_utf8_lossy(&b[r#ref as usize..(r#ref + reflen) as usize]).into_owned();
                    match self.env_get(&name) {
                        Some(v) => out.extend_from_slice(v.as_bytes()),
                        None => out.extend_from_slice(b"NULL"),
                    }
                    handled = true;
                }
            }
            if !handled {
                // default: (also the fallthrough from '$')
                out.push(at(b, p));
            }
            p += 1;
        }
        out
    }

    fn err1(&self) -> ! {
        error_printf(&format!("syntax error: in file '{}'\n", self.fname));
        exit(1);
    }

    fn err2(&self, cmd: &str, e: Option<&io::Error>) -> ! {
        error_printf(&format!("Shell cmd failed: '{}' for template '{}'", cmd, self.fname));
        match e {
            Some(e) => eprintln!(": {}", strerror(e)),
            None => eprintln!(),
        }
        exit(1);
    }

    /// rcv_get_pkgver(): port of the ad-hoc shell variable scanner.
    fn get_pkgver(&mut self) {
        let mut ptr: usize = 0;
        let mut vars: u8 = 0;
        loop {
            let c = at(&self.buf, ptr as isize);
            if c == 0 {
                break;
            }
            let mut goto_next = false;
            if c == b'#' || c == b'.' {
                goto_next = true;
            } else if c == b'\n' {
                ptr += 1;
                continue;
            } else if c == b'u' && strncmp_eq(b"unset", &self.buf, ptr, 5) {
                goto_next = true;
            }
            if !goto_next {
                let e = match strchr(&self.buf, ptr, b'=') {
                    Some(e) => Some(e),
                    None => None,
                };
                match e {
                    None => goto_next = true,
                    Some(e) => {
                        // C: assert(p) — a final line without '\n' is treated as ending at NUL.
                        let p = strchr(&self.buf, ptr, b'\n').unwrap_or(self.buf.len() - 1);
                        if e > p {
                            // C computes a wrapped size_t here (UB); skip the line.
                            goto_next = true;
                        } else {
                            match self.parse_assignment(&mut ptr, e, p, &mut vars) {
                                Step::Return => return,
                                Step::Next => goto_next = true,
                            }
                        }
                    }
                }
            }
            if goto_next {
                match strchr(&self.buf, ptr, b'\n') {
                    Some(n) => ptr = n + 1,
                    None => break, // C: strchr()==NULL -> NULL+1 (UB)
                }
            }
        }
    }

    fn parse_assignment(&mut self, ptr: &mut usize, e: usize, p: usize, vars: &mut u8) -> Step {
        let k = *ptr;
        let mut v = (e + 1) as isize;
        let klen = e - k;
        let mut vlen: isize = p as isize - v;
        let b = &self.buf;

        if at(b, v) == b'"' && vlen == 1 {
            loop {
                let ch = at(b, *ptr as isize);
                *ptr += 1;
                if ch == b'"' || ch == 0 {
                    break;
                }
            }
            return Step::Next;
        }
        if at(b, v) == b'"' {
            v += 1;
            vlen -= 1;
        }
        if at(b, v + vlen - 1) == b'"' {
            vlen -= 1;
        }
        if let Some(comment) = strchr(b, v.max(0) as usize, b'#') {
            let comment = comment as isize;
            if comment < p as isize && comment > v && at(b, comment - 1) == b' ' {
                while vlen > 0 && at(b, v + vlen - 1) != b'#' {
                    vlen -= 1;
                }
                vlen -= 1;
                while vlen > 0 && is_c_space(at(b, v + vlen - 1)) {
                    vlen -= 1;
                }
            }
        }
        if vlen <= 0 {
            return Step::Next;
        }
        let key = String::from_utf8_lossy(&b[k..k + klen]).into_owned();
        let vs = v as usize;
        let vl = vlen as usize;
        let has_dollar = matches!(strchr(b, vs, b'$'), Some(d) if d < vs + vl);
        let val_bytes = if has_dollar {
            self.sh_substitute(vs, vl)
        } else {
            b[vs..vs + vl].to_vec()
        };
        let val = String::from_utf8_lossy(&val_bytes).into_owned();
        dbg_printf(&format!("{}: {} {}\n", self.fname, key, val));
        self.env.get_or_insert_with(Env::new).insert(key, val);

        let b = &self.buf;
        if strncmp_eq(b"pkgname", b, k, klen) {
            self.have_vars |= GOT_PKGNAME_VAR;
            *vars += 1;
        } else if strncmp_eq(b"version", b, k, klen) {
            self.have_vars |= GOT_VERSION_VAR;
            *vars += 1;
        } else if strncmp_eq(b"revision", b, k, klen) {
            self.have_vars |= GOT_REVISION_VAR;
            *vars += 1;
        }
        if *vars > 2 {
            return Step::Return;
        }
        Step::Next
    }

    fn process_file(&mut self, fname: &str) -> i32 {
        let st = match fs::metadata(fname) {
            Ok(m) => m,
            Err(_) => {
                self.env = None;
                return 1;
            }
        };
        let mtime = mtime_bytes(&st);
        let cached = self.cache.get(fname).and_then(|v| v.as_dictionary()).cloned();
        let mut hit = false;
        if let Some(d) = &cached {
            let m = d.get("mtime").and_then(|v| v.as_data());
            if m == Some(&mtime[..]) {
                let mut env = Env::new();
                for (k, v) in d.iter() {
                    if let Some(s) = v.as_string() {
                        env.insert(k.clone(), s.to_string());
                    }
                }
                self.env = Some(env);
                self.have_vars = GOT_PKGNAME_VAR | GOT_VERSION_VAR | GOT_REVISION_VAR;
                self.fname = fname.to_string();
                hit = true;
            }
        }
        if !hit {
            if !self.load_file(fname) {
                self.env = None;
                return 1;
            }
            self.env = Some(Env::new());
            self.get_pkgver();
            let (pn, ver, rev) = match (
                self.env_get("pkgname").cloned(),
                self.env_get("version").cloned(),
                self.env_get("revision").cloned(),
            ) {
                (Some(a), Some(b), Some(c)) => (a, b, c),
                _ => {
                    error_printf(&format!(
                        "'{}': missing required variable (pkgname, version or revision)!",
                        fname
                    ));
                    exit(1);
                }
            };
            let mut d = cached.unwrap_or_default();
            d.insert("pkgname".into(), plist::Value::String(pn));
            d.insert("version".into(), plist::Value::String(ver));
            d.insert("revision".into(), plist::Value::String(rev));
            if let Some(r) = self.env_get("reverts").cloned() {
                d.insert("reverts".into(), plist::Value::String(r));
            }
            d.insert("mtime".into(), plist::Value::Data(mtime.to_vec()));
            self.cache.insert(fname.to_string(), plist::Value::Dictionary(d));
        }
        self.check_version();
        self.env = None;
        0
    }

    fn printf(&self, out: &mut Vec<u8>, pkgname: &str, repover: &str, srcver: &str, repourl: &str) {
        let f = &self.format;
        let g = |i: usize| f.get(i).copied().unwrap_or(0);
        let mut i = 0usize;
        while g(i) != 0 {
            if g(i) == b'\\' {
                i += 1;
                match g(i) {
                    b'\n' => out.push(b'\n'),
                    b'\t' => out.push(b'\t'),
                    0 => {
                        // C: fputc('\0') twice then reads past NUL (UB); stop.
                        out.push(0);
                        out.push(0);
                        break;
                    }
                    c => {
                        out.push(b'\\');
                        out.push(c);
                    }
                }
            }
            if g(i) != b'%' {
                out.push(g(i));
                i += 1;
                continue;
            }
            i += 1;
            match g(i) {
                b'%' => out.push(b'%'),
                b'n' => out.extend_from_slice(pkgname.as_bytes()),
                b'r' => out.extend_from_slice(repover.as_bytes()),
                b'R' => out.extend_from_slice(repourl.as_bytes()),
                b's' => out.extend_from_slice(srcver.as_bytes()),
                b't' => {
                    let t = match self.fname.find('/') {
                        Some(p) => &self.fname[..p],
                        None => &self.fname[..],
                    };
                    out.extend_from_slice(t.as_bytes());
                }
                0 => break, // C: '%' at end reads past NUL (UB); stop.
                _ => {}
            }
            i += 1;
        }
        out.push(b'\n');
    }

    fn check_version(&mut self) -> i32 {
        if self.have_vars & GOT_PKGNAME_VAR == 0 {
            error_printf(&format!("'{}': missing pkgname variable!\n", self.fname));
            exit(1);
        }
        if self.have_vars & GOT_VERSION_VAR == 0 {
            error_printf(&format!("'{}': missing version variable!\n", self.fname));
            exit(1);
        }
        if self.have_vars & GOT_REVISION_VAR == 0 {
            error_printf(&format!("'{}': missing revision variable!\n", self.fname));
            exit(1);
        }
        let (pkgname, version, revision) = match (
            self.env_get("pkgname").cloned(),
            self.env_get("version").cloned(),
            self.env_get("revision").cloned(),
        ) {
            (Some(a), Some(b), Some(c)) => (a, b, c),
            _ => {
                error_printf("couldn't get pkgname, version, and/or revision\n");
                exit(1);
            }
        };
        let reverts = self.env_get("reverts").cloned();
        let srcver = if self.removed {
            "?".to_string()
        } else {
            format!("{}_{}", version, revision)
        };
        if srcver.len() >= BUFSIZ {
            error_printf("failed to write version");
            exit(1);
        }

        let binpkgname = match self.fname.find('/') {
            Some(p) => self.fname[..p].to_string(),
            None => self.fname.clone(),
        };
        let mut repourl: Option<String> = None;
        let pkgd = if self.installed {
            self.xhp.pkgdb_get_pkg(&binpkgname)
        } else {
            let d = self.xhp.rpool_get_pkg(&binpkgname);
            if let Some(d) = &d {
                repourl = xbps::dict_get_str(d, "repository").map(|s| s.to_string());
            }
            d
        };
        let repover: Option<String> = pkgd
            .as_ref()
            .and_then(|d| xbps::dict_get_str(d, "pkgver"))
            .map(|pv| pv.get(binpkgname.len() + 1..).unwrap_or("").to_string());

        if repover.is_none() && self.manual {
        } else if self.show_all {
        } else if self.show_removed && self.removed {
        } else if self.show_removed && !self.removed {
            return 0;
        } else if let Some(rv) = repover.as_deref().filter(|rv| {
            xbps::cmpver(rv, &srcver) < 0 || reverts.as_deref().map_or(false, |r| check_reverts(rv, r))
        }) {
            let _ = rv;
        } else {
            return 0;
        }
        let repover = repover.unwrap_or_else(|| "?".into());
        let repourl = repourl.unwrap_or_else(|| "?".into());
        let mut out = Vec::new();
        self.printf(&mut out, &pkgname, &repover, &srcver, &repourl);
        let so = io::stdout();
        let mut l = so.lock();
        let _ = l.write_all(&out);
        let _ = l.flush();
        0
    }

    fn process_dir(&mut self) -> i32 {
        let distdir = self.distdir.clone().unwrap_or_default();
        let fail = |e: &io::Error| -> ! {
            error_printf(&format!(
                "while processing dir '{}/srcpkgs': {}\n",
                distdir,
                strerror(e)
            ));
            exit(1);
        };
        let rd = match fs::read_dir(".") {
            Ok(r) => r,
            Err(e) => fail(&e),
        };
        let mut ret = 0;
        for ent in rd {
            let ent = match ent {
                Ok(e) => e,
                Err(e) => fail(&e),
            };
            let name = ent.file_name().to_string_lossy().into_owned();
            if name == "." || name == ".." {
                continue;
            }
            let st = match fs::symlink_metadata(&name) {
                Ok(s) => s,
                Err(e) => fail(&e),
            };
            if self.show_removed {
                self.templates.insert(name.clone(), true);
            }
            if st.file_type().is_symlink() && !self.installed {
                continue;
            }
            let filename = format!("{}/template", name);
            ret = self.process_file(&filename);
        }
        ret
    }

    fn template_removed_cb(&mut self, key: &str) {
        let pkgname = match key.rfind('-') {
            Some(i) if &key[i..] == "-32bit" || &key[i..] == "-dbg" => &key[..i],
            _ => key,
        };
        if !self.templates.contains_key(pkgname) {
            self.removed = true;
            let mut env = Env::new();
            env.insert("pkgname".into(), key.to_string());
            env.insert("version".into(), "-".into());
            env.insert("revision".into(), "-".into());
            self.env = Some(env);
            self.have_vars = GOT_PKGNAME_VAR | GOT_VERSION_VAR | GOT_REVISION_VAR;
            self.fname = key.to_string();
            self.check_version();
            self.removed = false;
            self.env = None;
        }
    }
}

enum Step {
    Return,
    Next,
}

/// struct timespec st_mtim as raw bytes (tv_sec i64 LE, tv_nsec i64 LE).
fn mtime_bytes(m: &fs::Metadata) -> [u8; 16] {
    let mut out = [0u8; 16];
    if let Ok(t) = m.modified() {
        let (s, ns) = match t.duration_since(std::time::UNIX_EPOCH) {
            Ok(d) => (d.as_secs() as i64, d.subsec_nanos() as i64),
            Err(e) => (-(e.duration().as_secs() as i64), 0),
        };
        out[..8].copy_from_slice(&s.to_le_bytes());
        out[8..].copy_from_slice(&ns.to_le_bytes());
    }
    out
}

fn check_reverts(repover: &str, reverts: &str) -> bool {
    let r = reverts.as_bytes();
    let len = r.len();
    if len == 0 {
        return false;
    }
    let rv = repover.as_bytes();
    let mut s = 0usize;
    while s < len {
        let e = r[s..].iter().position(|&c| c == b' ').map(|i| s + i).unwrap_or(len);
        if strncmp_eq(&r[s..e], rv, 0, e - s) {
            return true;
        }
        s = e + 1;
    }
    false
}

/* ---------------------------------------------- getopt_long (GNU-like) - */

struct LongOpt {
    name: &'static str,
    has_arg: bool,
    val: i32,
}

const LOPTS: &[LongOpt] = &[
    LongOpt { name: "help", has_arg: false, val: b'h' as i32 },
    LongOpt { name: "config", has_arg: true, val: b'C' as i32 },
    LongOpt { name: "distdir", has_arg: true, val: b'D' as i32 },
    LongOpt { name: "removed", has_arg: false, val: b'e' as i32 },
    LongOpt { name: "debug", has_arg: false, val: b'd' as i32 },
    LongOpt { name: "format", has_arg: true, val: b'f' as i32 },
    LongOpt { name: "installed", has_arg: false, val: b'I' as i32 },
    LongOpt { name: "ignore-conf-repos", has_arg: false, val: b'i' as i32 },
    LongOpt { name: "manual", has_arg: false, val: b'm' as i32 },
    LongOpt { name: "repository", has_arg: true, val: b'R' as i32 },
    LongOpt { name: "rootdir", has_arg: true, val: b'r' as i32 },
    LongOpt { name: "show-all", has_arg: false, val: b's' as i32 },
    LongOpt { name: "version", has_arg: false, val: b'V' as i32 },
    LongOpt { name: "staging", has_arg: false, val: 1 },
];

const SOPTS: &str = "hC:D:def:iImR:r:sV";

/// Returns (options in order, remaining operands). '?' on error.
fn getopt_long(prog: &str, args: &[String]) -> (Vec<(i32, Option<String>)>, Vec<String>) {
    let mut opts = Vec::new();
    let mut operands = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        i += 1;
        if a == "--" {
            operands.extend(args[i..].iter().cloned());
            break;
        }
        if let Some(body) = a.strip_prefix("--") {
            let (name, inline) = match body.split_once('=') {
                Some((n, v)) => (n, Some(v.to_string())),
                None => (body, None),
            };
            let exact = LOPTS.iter().find(|o| o.name == name);
            let cands: Vec<&LongOpt> = LOPTS.iter().filter(|o| o.name.starts_with(name)).collect();
            let opt = match exact {
                Some(o) => o,
                None if cands.len() == 1 => cands[0],
                None if cands.len() > 1 => {
                    eprintln!("{}: option '--{}' is ambiguous", prog, name);
                    opts.push(('?' as i32, None));
                    continue;
                }
                None => {
                    eprintln!("{}: unrecognized option '--{}'", prog, name);
                    opts.push(('?' as i32, None));
                    continue;
                }
            };
            if opt.has_arg {
                let v = match inline {
                    Some(v) => Some(v),
                    None if i < args.len() => {
                        i += 1;
                        Some(args[i - 1].clone())
                    }
                    None => {
                        eprintln!("{}: option '--{}' requires an argument", prog, opt.name);
                        opts.push(('?' as i32, None));
                        continue;
                    }
                };
                opts.push((opt.val, v));
            } else {
                if inline.is_some() {
                    eprintln!("{}: option '--{}' doesn't allow an argument", prog, opt.name);
                    opts.push(('?' as i32, None));
                    continue;
                }
                opts.push((opt.val, None));
            }
            continue;
        }
        if a.len() > 1 && a.starts_with('-') {
            let cs: Vec<char> = a[1..].chars().collect();
            let mut j = 0;
            while j < cs.len() {
                let c = cs[j];
                j += 1;
                let pos = SOPTS.find(c).filter(|_| c != ':');
                match pos {
                    None => {
                        eprintln!("{}: invalid option -- '{}'", prog, c);
                        opts.push(('?' as i32, None));
                    }
                    Some(p) => {
                        let needs = SOPTS[p + 1..].starts_with(':');
                        if needs {
                            let rest: String = cs[j..].iter().collect();
                            if !rest.is_empty() {
                                opts.push((c as i32, Some(rest)));
                            } else if i < args.len() {
                                opts.push((c as i32, Some(args[i].clone())));
                                i += 1;
                            } else {
                                eprintln!("{}: option requires an argument -- '{}'", prog, c);
                                opts.push(('?' as i32, None));
                            }
                            break;
                        }
                        opts.push((c as i32, None));
                    }
                }
            }
            continue;
        }
        operands.push(a.clone()); // GNU permutation
    }
    (opts, operands)
}

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    let prog = argv.first().cloned().unwrap_or_else(|| "xbps-checkvers".into());
    let mut rcv = Rcv {
        prog: prog.clone(),
        fname: String::new(),
        format: b"%n %r %s %t %R".to_vec(),
        xbps_conf: None,
        rootdir: None,
        distdir: None,
        buf: Vec::new(),
        cachefile: String::new(),
        have_vars: 0,
        show_all: false,
        manual: false,
        installed: false,
        removed: false,
        show_removed: false,
        env: None,
        cache: Dict::new(),
        templates: HashMap::new(),
        xhp: Handle::new(),
    };

    let (opts, operands) = getopt_long(&prog, &argv[1..]);
    for (c, arg) in opts {
        let optarg = arg.unwrap_or_default();
        match c {
            c if c == b'h' as i32 => exit(show_usage(&prog, false)),
            c if c == b'C' as i32 => rcv.xbps_conf = Some(optarg),
            c if c == b'D' as i32 => rcv.distdir = Some(optarg),
            c if c == b'd' as i32 => rcv.xhp.flags |= xbps::XBPS_FLAG_DEBUG,
            c if c == b'e' as i32 => rcv.show_removed = true,
            c if c == b'f' as i32 => rcv.format = optarg.into_bytes(),
            c if c == b'i' as i32 => rcv.xhp.flags |= xbps::XBPS_FLAG_IGNORE_CONF_REPOS,
            c if c == b'I' as i32 => rcv.installed = true,
            c if c == b'm' as i32 => rcv.manual = true,
            c if c == b'R' as i32 => {
                rcv.xhp.repo_store(&optarg);
            }
            c if c == b'r' as i32 => rcv.rootdir = Some(optarg),
            c if c == b's' as i32 => rcv.show_all = true,
            c if c == b'V' as i32 => {
                println!("{}", xbps::XBPS_RELVER);
                exit(0);
            }
            1 => rcv.xhp.flags |= xbps::XBPS_FLAG_USE_STAGE,
            _ => exit(show_usage(&prog, true)),
        }
    }

    // If --distdir not set default to ~/void-packages.
    let tmp = rcv.distdir.take().unwrap_or_else(|| {
        format!(
            "{}/void-packages",
            std::env::var("HOME").unwrap_or_else(|_| "(null)".into())
        )
    });
    match xbps::realpath(&tmp) {
        Ok(p) => rcv.distdir = Some(p),
        Err(e) => {
            error_printf(&format!("realpath({}): {}\n", tmp, strerror(&e)));
            exit(1);
        }
    }
    rcv.cachefile = format!("{}/.xbps-checkvers-0.58.plist", rcv.distdir.as_ref().unwrap());

    rcv.init(&prog);

    let distdir = rcv.distdir.clone().unwrap();
    if let Err(e) = std::env::set_current_dir(&distdir).and_then(|_| std::env::set_current_dir("srcpkgs")) {
        error_printf(&format!(
            "while changing directory to '{}/srcpkgs': {}\n",
            distdir,
            strerror(&e)
        ));
        exit(1);
    }

    if !rcv.manual {
        rcv.process_dir();
    }

    if rcv.show_removed {
        let keys: Vec<String> = if rcv.installed {
            rcv.xhp.pkgdb_keys()
        } else {
            // xbps_rpool_foreach + repo_templates_removed_cb: every repo's
            // index keys (sorted), skipping internal "_XBPS_" objects.
            rcv.xhp
                .rpool_repos()
                .iter()
                .flat_map(|r| xbps::all_keys(&r.idx))
                .filter(|k| !k.starts_with("_XBPS_"))
                .collect()
        };
        for k in keys {
            rcv.template_removed_cb(&k);
        }
    }

    rcv.manual = true;
    for a in operands {
        let mut a = a.as_str();
        if let Some(s) = a.strip_prefix("srcpkgs/") {
            a = s;
        }
        let tmpl = match a.rfind('/') {
            Some(p) if &a[p..] == "/template" => a.to_string(),
            _ => format!("{}/template", a),
        };
        rcv.process_file(&tmpl);
    }
    rcv.end();
    exit(0);
}
