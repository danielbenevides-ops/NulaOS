//! sysctl compatível com o do procps-ng 4.0.6 (o do Void): mesma saída, mesmos avisos, mesmo
//! código de saída. Segue o sysctl.c linha a linha, inclusive as esquisitices (ex.: "-p" que lê
//! a entrada padrão, número de linha que continua contando entre arquivos do mesmo glob,
//! "(null)" quando se grava uma chave sem valor, códigos de saída somados).

use crate::cio::{self, cstr, err, errno, out, outc, warn, warnx};
use crate::getopt::{Ev, Getopt, Has, LongOpt};
use std::ffi::CString;

const PROC_PATH: &[u8] = b"/proc/sys/";
const DEFAULT_PRELOAD: &[u8] = b"/etc/sysctl.conf";
const GLOB_BRACE: i32 = 1 << 10;
const GLOB_TILDE: i32 = 1 << 12;

const DEPRECATED_OPTION: i32 = 256;
const SYSTEM_OPTION: i32 = 257;
const DRYRUN_OPTION: i32 = 258;

const LONGOPTS: [LongOpt; 14] = [
    LongOpt { name: "all", has: Has::No, val: b'a' as i32 },
    LongOpt { name: "deprecated", has: Has::No, val: DEPRECATED_OPTION },
    LongOpt { name: "dry-run", has: Has::No, val: DRYRUN_OPTION },
    LongOpt { name: "binary", has: Has::No, val: b'b' as i32 },
    LongOpt { name: "ignore", has: Has::No, val: b'e' as i32 },
    LongOpt { name: "names", has: Has::No, val: b'N' as i32 },
    LongOpt { name: "values", has: Has::No, val: b'n' as i32 },
    LongOpt { name: "load", has: Has::Opt, val: b'p' as i32 },
    LongOpt { name: "quiet", has: Has::No, val: b'q' as i32 },
    LongOpt { name: "write", has: Has::No, val: b'w' as i32 },
    LongOpt { name: "system", has: Has::No, val: SYSTEM_OPTION },
    LongOpt { name: "pattern", has: Has::Req, val: b'r' as i32 },
    LongOpt { name: "help", has: Has::No, val: b'h' as i32 },
    LongOpt { name: "version", has: Has::No, val: b'V' as i32 },
];

struct Ctx {
    ignore_deprecated: bool,
    name_only: bool,
    print_name: bool,
    print_newline: bool,
    ignore_error: bool,
    quiet: bool,
    dry_run: bool,
    pattern: Option<CString>,
    stdin_closed: bool,
}

struct Setting {
    key: Vec<u8>,
    path: Vec<u8>,
    value: Option<Vec<u8>>,
    ignore_failure: bool,
    glob_exclude: bool,
}

fn cut(b: &[u8]) -> &[u8] {
    &b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]
}

fn is_space(c: u8) -> bool {
    c == b' ' || (b'\t'..=b'\r').contains(&c)
}

fn usage(to_err: bool) -> ! {
    let p = cio::prog();
    let mut t = b"\nUsage:\n ".to_vec();
    t.extend_from_slice(p);
    t.extend_from_slice(include_bytes!("sysctl.help"));
    if to_err {
        err(&t);
        cio::exit(1);
    }
    out(&t);
    cio::exit(0);
}

fn stat(p: &[u8]) -> Result<libc::stat, i32> {
    let c = cstr(p);
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe { libc::stat(c.as_ptr(), &mut st) } < 0 {
        Err(errno())
    } else {
        Ok(st)
    }
}

fn is_dir(st: &libc::stat) -> bool {
    st.st_mode & libc::S_IFMT == libc::S_IFDIR
}

/// slashdot: troca '.' por '/' (ou o contrário) a partir de `start`, avisando separador repetido.
fn slashdot(p: &mut Vec<u8>, start: usize, old: u8, new: u8) {
    let end = p.len();
    let find = |p: &Vec<u8>, from: usize| (from..end).find(|&i| p[i] == b'/' || p[i] == b'.');
    let Some(mut i) = find(p, start) else { return };
    if p[i] == new {
        return;
    }
    let mut warned = true;
    loop {
        let c = p[i];
        let nx = p.get(i + 1).copied().unwrap_or(0);
        if (nx == b'/' || nx == b'.') && warned {
            let mut m = b"separators should not be repeated: ".to_vec();
            m.extend_from_slice(&p[i..]);
            warnx(&m);
            warned = false;
        }
        if c == old {
            p[i] = new;
        }
        if c == new {
            p[i] = old;
        }
        match find(p, i + 1) {
            Some(j) => i = j,
            None => break,
        }
    }
}

fn is_proc_path(path: &[u8]) -> bool {
    let c = cstr(path);
    let r = unsafe { libc::realpath(c.as_ptr(), std::ptr::null_mut()) };
    if r.is_null() {
        return false;
    }
    let res = unsafe { std::ffi::CStr::from_ptr(r).to_bytes().to_vec() };
    unsafe { libc::free(r as *mut _) };
    if res.len() >= PROC_PATH.len() && &res[..PROC_PATH.len()] == PROC_PATH {
        return true;
    }
    let mut m = b"Path is not under /proc/sys/: ".to_vec();
    m.extend_from_slice(path);
    warnx(&m);
    false
}

fn pattern_match(s: &[u8], pat: &CString) -> bool {
    let mut re: libc::regex_t = unsafe { std::mem::zeroed() };
    if unsafe { libc::regcomp(&mut re, pat.as_ptr(), libc::REG_EXTENDED | libc::REG_NOSUB) } != 0 {
        return false;
    }
    let cs = cstr(s);
    let st = unsafe { libc::regexec(&re, cs.as_ptr(), 0, std::ptr::null_mut(), 0) };
    unsafe { libc::regfree(&mut re) };
    st == 0
}

/// Lê o arquivo do jeito do fprocopen (procio.c): tudo de uma vez, crescendo o buffer de 8 KiB
/// em 8 KiB. Err(errno) se a leitura falhar.
fn proc_read_all(fd: i32) -> Result<&'static [u8], i32> {
    const BUFSIZ: usize = 8192;
    let mut count = BUFSIZ;
    // Um buffer só, reaproveitado entre as chaves e sem zerar (o read preenche): alocar e zerar
    // 8 KiB por chave era metade do tempo do `sysctl -a`.
    static mut RBUF: Vec<u8> = Vec::new();
    let buf = unsafe { &mut *std::ptr::addr_of_mut!(RBUF) };
    buf.clear();
    buf.reserve(count);
    let mut length = 0usize;
    loop {
        let len = unsafe { libc::read(fd, buf.as_mut_ptr() as *mut _, count) };
        if len <= 0 {
            if len == 0 {
                break;
            }
            return Err(errno());
        }
        length = len as usize;
        if length < count {
            continue;
        }
        unsafe { libc::lseek(fd, 0, libc::SEEK_SET) };
        count += BUFSIZ;
        buf.reserve(count);
    }
    unsafe { buf.set_len(length) };
    Ok(&buf[..])
}

/// Escrita do procio.c: um write só com tudo; se der EINVAL, quebra no delimitador ','.
fn proc_write_all(fd: i32, data: &mut Vec<u8>) -> Result<(), i32> {
    const LINELEN: usize = 4096;
    let w = |p: &[u8]| unsafe { libc::write(fd, p.as_ptr() as *const _, p.len()) };
    let mut len = w(&data[..]);
    if len < 0 && errno() == libc::EINVAL {
        let mut offset = 0usize;
        let mut remaining = data.len();
        loop {
            let slice_end = if remaining > LINELEN { offset + LINELEN } else { offset + remaining };
            let delim = if remaining > LINELEN { b',' } else { b'\n' };
            let token = data[offset..slice_end.min(data.len())].iter().rposition(|&c| c == delim).map(|k| offset + k);
            let Some(t) = token else {
                return Err(libc::EINVAL);
            };
            data[t] = b'\n';
            if offset > 0 {
                unsafe { libc::lseek(fd, 1, libc::SEEK_CUR) };
            }
            let amount = t - offset + 1;
            len = w(&data[offset..offset + amount]);
            if len < 1 || len as usize >= remaining {
                break;
            }
            offset += len as usize;
            remaining -= len as usize;
            if remaining == 0 {
                break;
            }
        }
    }
    if len < 0 {
        return Err(errno());
    }
    Ok(())
}

/// Linhas como o getline devolve (cada uma com o '\n', a última pode vir sem).
fn getlines(d: &[u8]) -> Vec<&[u8]> {
    let mut v = Vec::new();
    let mut s = 0;
    while s < d.len() {
        let e = d[s..].iter().position(|&c| c == b'\n').map(|k| s + k + 1).unwrap_or(d.len());
        v.push(&d[s..e]);
        s = e;
    }
    v
}

fn read_setting(cx: &mut Ctx, name: &[u8]) -> i32 {
    if name.is_empty() {
        warnx(b"\"\" is an unknown key");
        return -1;
    }
    let mut tmpname = PROC_PATH.to_vec();
    tmpname.extend_from_slice(name);
    slashdot(&mut tmpname, PROC_PATH.len(), b'.', b'/');
    let mut outname = name.to_vec();
    slashdot(&mut outname, 0, b'/', b'.');

    let st = match stat(&tmpname) {
        Ok(s) => s,
        Err(e) => {
            if !cx.ignore_error {
                let mut m = b"cannot stat ".to_vec();
                m.extend_from_slice(&tmpname);
                warn(&m, e);
                return 1;
            }
            return 0;
        }
    };
    if st.st_mode & libc::S_IRUSR == 0 {
        return 0;
    }
    if !is_proc_path(&tmpname) {
        return -1;
    }
    if is_dir(&st) {
        tmpname.push(b'/');
        return display_all(cx, &tmpname);
    }
    if let Some(p) = &cx.pattern {
        if !pattern_match(&outname, p) {
            return 0;
        }
    }
    if cx.name_only {
        cio::pf(b"%s\n\0", &[&outname]);
        return 0;
    }
    let c = cstr(&tmpname);
    let fd = unsafe { libc::openat(libc::AT_FDCWD, c.as_ptr(), libc::O_RDONLY) };
    let mut rc = 0;
    if fd < 0 {
        let e = errno();
        match e {
            libc::ENOENT => {
                if !cx.ignore_error {
                    let mut m = b"\"".to_vec();
                    m.extend_from_slice(&outname);
                    m.extend_from_slice(b"\" is an unknown key");
                    warnx(&m);
                    rc = 1;
                }
            }
            libc::EACCES => {
                let mut m = b"permission denied on key '".to_vec();
                m.extend_from_slice(&outname);
                m.push(b'\'');
                warnx(&m);
                rc = 1;
            }
            libc::EIO => rc = 1,
            _ => {
                let mut m = b"reading key \"".to_vec();
                m.extend_from_slice(&outname);
                m.push(b'"');
                warn(&m, e);
                rc = 1;
            }
        }
        return rc;
    }
    let data = proc_read_all(fd);
    unsafe { libc::close(fd) };
    match data {
        Ok(d) if !d.is_empty() => {
            let lines = getlines(&d);
            let mut k = 0usize;
            while k < lines.len() {
                if cx.print_name {
                    cio::pf(b"%s = \0", &[&outname]);
                    let mut last_nl;
                    loop {
                        let l = cut(lines[k]);
                        cio::fputs(l); // o gcc troca fprintf(stdout, "%s", x) por fputs
                        last_nl = l.last() == Some(&b'\n');
                        if last_nl {
                            break;
                        }
                        k += 1;
                        if k >= lines.len() {
                            break;
                        }
                    }
                    if !last_nl {
                        outc(b'\n');
                    }
                } else {
                    let mut l = cut(lines[k]);
                    if !cx.print_newline {
                        if let Some(p) = l.iter().position(|&c| c == b'\n') {
                            l = &l[..p];
                        }
                    }
                    cio::fputs(l); // o gcc troca fprintf(stdout, "%s", x) por fputs
                }
                k += 1;
            }
        }
        Ok(_) => {}
        Err(e) => match e {
            libc::EACCES => {
                let mut m = b"permission denied on key '".to_vec();
                m.extend_from_slice(&outname);
                m.push(b'\'');
                warnx(&m);
                rc = 1;
            }
            libc::EISDIR => {
                tmpname.push(b'/');
                return display_all(cx, &tmpname);
            }
            libc::EIO => rc = 1,
            0 => {}
            _ => {
                let mut m = b"reading key \"".to_vec();
                m.extend_from_slice(&outname);
                m.push(b'"');
                warnx(&m);
                rc = 1;
            }
        },
    }
    rc
}

fn display_all(cx: &mut Ctx, path: &[u8]) -> i32 {
    let mut rc = 0;
    let c = cstr(path);
    let dp = unsafe { libc::opendir(c.as_ptr()) };
    if dp.is_null() {
        let mut m = b"unable to open directory \"".to_vec();
        m.extend_from_slice(path);
        m.push(b'"');
        warnx(&m);
        return 1;
    }
    unsafe {
        libc::readdir(dp);
        libc::readdir(dp);
    }
    loop {
        let de = unsafe { libc::readdir(dp) };
        if de.is_null() {
            break;
        }
        let name = unsafe { std::ffi::CStr::from_ptr((*de).d_name.as_ptr()).to_bytes().to_vec() };
        if cx.ignore_deprecated && (name == b"base_reachable_time" || name == b"retrans_time") {
            continue;
        }
        if name == b"stat_refresh" {
            continue;
        }
        let mut tmpdir = path.to_vec();
        tmpdir.extend_from_slice(&name);
        match stat(&tmpdir) {
            Err(e) => {
                let mut m = b"cannot stat ".to_vec();
                m.extend_from_slice(&tmpdir);
                warn(&m, e);
            }
            Ok(st) => {
                if is_dir(&st) {
                    tmpdir.push(b'/');
                    display_all(cx, &tmpdir);
                } else {
                    rc |= read_setting(cx, &tmpdir[PROC_PATH.len()..]);
                }
            }
        }
    }
    unsafe { libc::closedir(dp) };
    rc
}

fn write_setting(cx: &mut Ctx, path: &[u8], value: Option<&[u8]>, ignore_failure: bool) -> i32 {
    let mut rc = 0;
    let st = match stat(path) {
        Ok(s) => s,
        Err(e) => {
            if !cx.ignore_error {
                let mut m = b"cannot stat ".to_vec();
                m.extend_from_slice(path);
                warn(&m, e);
                rc = 1;
            }
            return rc;
        }
    };
    if !is_proc_path(path) {
        return 1;
    }
    let mut dotted = path[PROC_PATH.len()..].to_vec();
    slashdot(&mut dotted, 0, b'/', b'.');
    let setting_key = |d: &[u8]| {
        let mut m = b"setting key \"".to_vec();
        m.extend_from_slice(d);
        m.push(b'"');
        m
    };
    if st.st_mode & libc::S_IWUSR == 0 {
        warn(&setting_key(&dotted), libc::EPERM);
        return 1;
    }
    if is_dir(&st) {
        warn(&setting_key(&dotted), libc::EISDIR);
        return 1;
    }
    let val: &[u8] = value.unwrap_or(b"(null)");
    if !cx.dry_run {
        let c = cstr(path);
        let fd = unsafe { libc::openat(libc::AT_FDCWD, c.as_ptr(), libc::O_WRONLY | libc::O_TRUNC) };
        if fd < 0 {
            let e = errno();
            let ign: &[u8] = if ignore_failure { b", ignoring" } else { b"" };
            match e {
                libc::ENOENT => {
                    if !cx.ignore_error {
                        let mut m = b"\"".to_vec();
                        m.extend_from_slice(&dotted);
                        m.extend_from_slice(b"\" is an unknown key");
                        m.extend_from_slice(ign);
                        warnx(&m);
                        if !ignore_failure {
                            rc = 1;
                        }
                    }
                }
                libc::EPERM | libc::EROFS | libc::EACCES => {
                    let mut m = b"permission denied on key \"".to_vec();
                    m.extend_from_slice(&dotted);
                    m.push(b'"');
                    m.extend_from_slice(ign);
                    warnx(&m);
                }
                _ => {
                    let mut m = setting_key(&dotted);
                    m.extend_from_slice(ign);
                    warn(&m, e);
                }
            }
            if !ignore_failure && e != libc::ENOENT {
                rc = 1;
            }
        } else {
            let mut d = cut(val).to_vec();
            d.push(b'\n');
            let r = proc_write_all(fd, &mut d);
            unsafe { libc::close(fd) };
            if let Err(e) = r {
                warn(&setting_key(&dotted), e);
                return 1;
            }
        }
    }
    if (rc == 0 && !cx.quiet) || cx.dry_run {
        if cx.name_only {
            cio::puts(&dotted); // printf("%s\n") vira puts no gcc
        } else if cx.print_name {
            cio::pf(b"%s = %s\n\0", &[&dotted, val]);
        } else if cx.print_newline {
            cio::puts(val);
        } else {
            cio::pf(b"%s\0", &[val]);
        }
    }
    rc
}

fn rstrip(s: &[u8]) -> &[u8] {
    if s.is_empty() {
        return s;
    }
    let mut end = s.len() - 1;
    while end > 0 && is_space(s[end]) {
        end -= 1;
    }
    &s[..end + 1]
}

fn lstrip(s: &[u8]) -> &[u8] {
    let k = s.iter().position(|&c| !is_space(c)).unwrap_or(s.len());
    &s[k..]
}

fn setting_new(key: &[u8], value: Option<&[u8]>, ignore_failure: bool, glob_exclude: bool) -> Setting {
    let mut path = PROC_PATH.to_vec();
    if key.first() == Some(&b'-') {
        path.extend_from_slice(&key[1..]);
    } else {
        path.extend_from_slice(key);
    }
    slashdot(&mut path, PROC_PATH.len(), b'.', b'/');
    Setting { key: key.to_vec(), path, value: value.map(|v| v.to_vec()), ignore_failure, glob_exclude }
}

fn parse_setting_line(cx: &Ctx, path: &[u8], linenum: i32, line: &[u8]) -> Option<Setting> {
    let line = cut(line);
    let key = lstrip(line);
    if key.len() < 2 {
        return None;
    }
    if key[0] == b'#' || key[0] == b';' {
        return None;
    }
    if let Some(p) = &cx.pattern {
        if !pattern_match(key, p) {
            return None;
        }
    }
    match key.iter().position(|&c| c == b'=') {
        None => {
            if key[0] == b'-' {
                let k = rstrip(&key[1..]);
                Some(setting_new(k, None, false, true))
            } else {
                let mut m = path.to_vec();
                m.extend_from_slice(format!("({}): invalid syntax, continuing...", linenum).as_bytes());
                warnx(&m);
                None
            }
        }
        Some(eq) => {
            let mut k = &key[..eq];
            let mut ign = false;
            if k.first() == Some(&b'-') {
                ign = true;
                k = &k[1..];
            }
            let v = rstrip(lstrip(&key[eq + 1..]));
            let k = rstrip(k);
            Some(setting_new(k, Some(v), ign, false))
        }
    }
}

fn has_glob(p: &[u8]) -> bool {
    p.iter().any(|&c| c == b'*' || c == b'?' || c == b'[')
}

fn glob(pat: &[u8], flags: i32) -> (i32, Vec<Vec<u8>>) {
    let c = cstr(pat);
    let mut g: libc::glob_t = unsafe { std::mem::zeroed() };
    let r = unsafe { libc::glob(c.as_ptr(), flags, None, &mut g) };
    let mut v = Vec::new();
    for i in 0..g.gl_pathc {
        let p = unsafe { *g.gl_pathv.add(i) };
        v.push(unsafe { std::ffi::CStr::from_ptr(p).to_bytes().to_vec() });
    }
    unsafe { libc::globfree(&mut g) };
    (r, v)
}

fn findpath(sl: &[Setting], path: &[u8]) -> bool {
    let cp = cstr(path);
    for n in sl {
        if n.path == path {
            return true;
        }
        if n.glob_exclude {
            let np = cstr(&n.path);
            if unsafe { libc::fnmatch(np.as_ptr(), cp.as_ptr(), 0) } == 0 {
                return true;
            }
        }
    }
    false
}

fn write_setting_list(cx: &mut Ctx, sl: &[Setting]) -> i32 {
    let mut rc = 0;
    for n in sl {
        if n.glob_exclude {
            continue;
        }
        if has_glob(&n.path) {
            let (r, list) = glob(&n.path, 0);
            if r != 0 {
                continue;
            }
            for p in list {
                if findpath(sl, &p) {
                    continue;
                }
                rc |= write_setting(cx, &p, n.value.as_deref(), n.ignore_failure);
            }
        } else {
            let p = n.path.clone();
            rc |= write_setting(cx, &p, n.value.as_deref(), n.ignore_failure);
        }
    }
    rc
}

/// Lê um arquivo de configuração (ou "-" = entrada padrão) pro jeito do getline.
fn read_conf(cx: &mut Ctx, p: &[u8]) -> Result<Vec<u8>, i32> {
    use std::io::Read;
    if p == b"-" {
        if cx.stdin_closed {
            return Ok(Vec::new());
        }
        cx.stdin_closed = true;
        let mut v = Vec::new();
        let _ = std::io::stdin().lock().read_to_end(&mut v);
        unsafe { libc::close(0) };
        return Ok(v);
    }
    let c = cstr(p);
    let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC) };
    if fd < 0 {
        return Err(errno());
    }
    let mut v = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let n = unsafe { libc::read(fd, buf.as_mut_ptr() as *mut _, buf.len()) };
        if n <= 0 {
            break;
        }
        v.extend_from_slice(&buf[..n as usize]);
    }
    unsafe { libc::close(fd) };
    Ok(v)
}

fn preload(cx: &mut Ctx, sl: &mut Vec<Setting>, filename: &[u8]) -> i32 {
    let (gerr, files) = glob(filename, libc::GLOB_NOCHECK | GLOB_BRACE | GLOB_TILDE);
    if gerr != 0 && gerr != libc::GLOB_NOMATCH {
        let e = errno();
        warn(b"glob failed", e);
        cio::exit(1);
    }
    let mut n = 0i32;
    for f in files {
        let data = match read_conf(cx, &f) {
            Ok(d) => d,
            Err(e) => {
                let mut m = b"cannot open \"".to_vec();
                m.extend_from_slice(&f);
                m.push(b'"');
                warn(&m, e);
                return 1;
            }
        };
        for l in getlines(&data) {
            n += 1;
            if l.len() < 2 {
                continue;
            }
            if let Some(s) = parse_setting_line(cx, &f, n, l) {
                sl.push(s);
            }
        }
    }
    0
}

fn preload_system(cx: &mut Ctx, sl: &mut Vec<Setting>) -> i32 {
    let dirs: [&[u8]; 5] = [b"/etc/sysctl.d", b"/run/sysctl.d", b"/usr/local/lib/sysctl.d", b"/usr/lib/sysctl.d", b"/lib/sysctl.d"];
    let mut cfgs: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
    for d in dirs {
        let c = cstr(d);
        let dp = unsafe { libc::opendir(c.as_ptr()) };
        if dp.is_null() {
            continue;
        }
        loop {
            let de = unsafe { libc::readdir(dp) };
            if de.is_null() {
                break;
            }
            let name = unsafe { std::ffi::CStr::from_ptr((*de).d_name.as_ptr()).to_bytes().to_vec() };
            if name == b"." || name == b".." {
                continue;
            }
            if name.len() < 5 || &name[name.len() - 5..] != b".conf" {
                continue;
            }
            if cfgs.iter().any(|(n, _)| *n == name) {
                continue;
            }
            let mut full = d.to_vec();
            full.push(b'/');
            full.extend_from_slice(&name);
            cfgs.push((name, full));
        }
        unsafe { libc::closedir(dp) };
    }
    cfgs.sort_by(|a, b| a.0.cmp(&b.0));
    let mut rc = 0;
    for (_, full) in &cfgs {
        if !cx.quiet {
            cio::pf(b"* Applying %s ...\n\0", &[full]);
        }
        rc |= preload(cx, sl, full);
    }
    if let Ok(st) = stat(DEFAULT_PRELOAD) {
        if st.st_mode & libc::S_IFMT == libc::S_IFREG {
            if !cx.quiet {
                cio::pf(b"* Applying %s ...\n\0", &[DEFAULT_PRELOAD]);
            }
            rc |= preload(cx, sl, DEFAULT_PRELOAD);
        }
    }
    rc
}

pub fn main(args: Vec<Vec<u8>>) -> i32 {
    cio::init(&args[0]);
    cio::short_name_everywhere();
    // o C não mexe no SIGPIPE: num pipe fechado ele morre pelo sinal
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) };
    let mut cx = Ctx {
        ignore_deprecated: true,
        name_only: false,
        print_name: true,
        print_newline: true,
        ignore_error: false,
        quiet: false,
        dry_run: false,
        pattern: None,
        stdin_closed: false,
    };
    if args.len() < 2 {
        usage(true);
    }
    let mut write_mode = false;
    let mut display_all_opt = false;
    let mut preload_opt = false;
    let mut system_opt = false;
    let mut preloadfile: Option<Vec<u8>> = None;
    let mut g = Getopt::new(&args, b"bneNwfp::qoxaAXr:Vdh", &LONGOPTS);
    while let Some(ev) = g.next() {
        match ev {
            Ev::Err => usage(false),
            Ev::Opt(c, arg) => match c {
                c if c == b'b' as i32 => {
                    cx.print_newline = false;
                    cx.print_name = false;
                }
                c if c == b'n' as i32 => cx.print_name = false,
                c if c == b'e' as i32 => cx.ignore_error = true,
                c if c == b'N' as i32 => cx.name_only = true,
                c if c == b'w' as i32 => write_mode = true,
                c if c == b'f' as i32 || c == b'p' as i32 => {
                    preload_opt = true;
                    if let Some(a) = arg {
                        preloadfile = Some(a);
                    }
                }
                c if c == b'q' as i32 => cx.quiet = true,
                c if c == b'o' as i32 || c == b'x' as i32 => {}
                c if c == b'a' as i32 || c == b'A' as i32 || c == b'X' as i32 => display_all_opt = true,
                DEPRECATED_OPTION => cx.ignore_deprecated = false,
                SYSTEM_OPTION => {
                    cx.ignore_error = true;
                    system_opt = true;
                }
                DRYRUN_OPTION => cx.dry_run = true,
                c if c == b'r' as i32 => cx.pattern = Some(cstr(&arg.unwrap_or_default())),
                c if c == b'V' as i32 => {
                    let mut v = cio::prog().to_vec();
                    v.extend_from_slice(format!(" from procps-ng 4.0.6 (nula-procps {})\n", env!("CARGO_PKG_VERSION")).as_bytes());
                    out(&v);
                    cio::exit(0);
                }
                _ => usage(false),
            },
        }
    }
    let argv = std::mem::take(&mut g.positional);

    if display_all_opt {
        let rc = display_all(&mut cx, PROC_PATH);
        cio::exit(rc);
    }

    let mut sl: Vec<Setting> = Vec::new();
    let mut rcode: i32 = 0;
    if preload_opt {
        let mut ret = 0;
        match &preloadfile {
            None => {
                if argv.is_empty() {
                    ret |= preload(&mut cx, &mut sl, DEFAULT_PRELOAD);
                }
            }
            Some(f) => {
                let f = f.clone();
                ret |= preload(&mut cx, &mut sl, &f);
            }
        }
        for a in &argv {
            ret |= preload(&mut cx, &mut sl, a);
        }
        ret |= write_setting_list(&mut cx, &sl);
        cio::exit(ret);
    } else if system_opt {
        rcode |= preload_system(&mut cx, &mut sl);
        rcode |= write_setting_list(&mut cx, &sl);
        if argv.is_empty() {
            cio::exit(rcode);
        }
    }

    if argv.is_empty() {
        let mut m = b"no variables specified\nTry `".to_vec();
        m.extend_from_slice(cio::prog());
        m.extend_from_slice(b" --help' for more information.");
        cio::errx(1, &m);
    }
    if cx.name_only && cx.quiet {
        let mut m = b"options -N and -q cannot coexist\nTry `".to_vec();
        m.extend_from_slice(cio::prog());
        m.extend_from_slice(b" --help' for more information.");
        cio::errx(1, &m);
    }
    for a in &argv {
        if write_mode || a.contains(&b'=') {
            match parse_setting_line(&cx, b"command line", 0, a) {
                Some(s) => {
                    let _ = &s.key;
                    rcode |= write_setting(&mut cx, &s.path, s.value.as_deref(), s.ignore_failure);
                }
                None => rcode |= 1,
            }
        } else {
            rcode = rcode.wrapping_add(read_setting(&mut cx, a));
        }
    }
    cio::exit(rcode);
}
