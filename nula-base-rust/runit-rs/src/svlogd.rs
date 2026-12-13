//! svlogd: grava stdin em diretórios de log com rotação automática (subconjunto compatível do svlogd do runit)
//! e utmpset.
use crate::common::*;
use std::io::Write;
use std::os::raw::c_int;

struct Pat {
    kind: u8, // + - e E
    pat: Vec<u8>,
}

struct LogDir {
    name: String,
    fddir: c_int,
    fdlock: c_int,
    fdcur: c_int,
    size: u64,
    sizemax: u64,
    nmax: usize,
    nmin: usize,
    tmax: u64,
    opened: std::time::Instant,
    proc: Option<String>,
    pats: Vec<Pat>,
    ok: bool,
}

/// '*' = qualquer sequência; '+' = um ou mais do próximo caractere (como o pmatch do runit).
fn pmatch(p: &[u8], s: &[u8]) -> bool {
    if p.is_empty() {
        return s.is_empty();
    }
    match p[0] {
        b'*' => {
            if p.len() == 1 {
                return true;
            }
            (0..=s.len()).any(|i| pmatch(&p[1..], &s[i..]))
        }
        b'+' => {
            if p.len() < 2 {
                return false;
            }
            let c = p[1];
            let mut i = 0;
            while i < s.len() && s[i] == c {
                i += 1;
                if pmatch(&p[2..], &s[i..]) {
                    return true;
                }
            }
            false
        }
        c => !s.is_empty() && s[0] == c && pmatch(&p[1..], &s[1..]),
    }
}

fn warn(m: &str) {
    eprint(&["svlogd: warning: ", m]);
}

/// -v: mensagens "info" no stderr, iguais às do C
static VERBOSE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn info(parts: &[&str]) {
    if VERBOSE.load(std::sync::atomic::Ordering::Relaxed) {
        let mut v: Vec<&str> = vec!["svlogd: info: "];
        v.extend_from_slice(parts);
        eprint(&v);
    }
}

fn tai64n_hex() -> String {
    let t = taia_now();
    format!("@{:016x}{:08x}", t.sec, t.nano)
}

/// Escreve `v` em base `radix` com zeros à esquerda até `width` dígitos (igual a {:0w} / {:0wx}),
/// sem passar pelo format!: o svlogd faz isto uma vez por linha.
fn push_num(out: &mut String, mut v: u64, width: usize, radix: u64) {
    let mut tmp = [0u8; 20];
    let mut i = tmp.len();
    loop {
        i -= 1;
        let d = (v % radix) as u8;
        tmp[i] = if d < 10 { b'0' + d } else { b'a' + d - 10 };
        v /= radix;
        if v == 0 {
            break;
        }
    }
    for _ in (tmp.len() - i)..width {
        out.push('0');
    }
    for &c in &tmp[i..] {
        out.push(c as char);
    }
}

/// Carimbo da linha (-t, -tt, -ttt) escrito em `out`, que é limpo antes.
fn stamp_into(out: &mut String, mode: u8) {
    out.clear();
    match mode {
        0 => {}
        1 => {
            let t = taia_now();
            out.push('@');
            push_num(out, t.sec, 16, 16);
            push_num(out, t.nano as u64, 8, 16);
            out.push(' ');
        }
        _ => {
            let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
            unsafe { libc::clock_gettime(libc::CLOCK_REALTIME, &mut ts) };
            let mut tm: libc::tm = unsafe { std::mem::zeroed() };
            unsafe { libc::gmtime_r(&ts.tv_sec, &mut tm) };
            push_num(out, (tm.tm_year + 1900) as u64, 4, 10);
            out.push('-');
            push_num(out, (tm.tm_mon + 1) as u64, 2, 10);
            out.push('-');
            push_num(out, tm.tm_mday as u64, 2, 10);
            out.push(if mode == 2 { '_' } else { 'T' });
            push_num(out, tm.tm_hour as u64, 2, 10);
            out.push(':');
            push_num(out, tm.tm_min as u64, 2, 10);
            out.push(':');
            push_num(out, tm.tm_sec as u64, 2, 10);
            out.push('.');
            push_num(out, (ts.tv_nsec / 10000) as u64, 5, 10);
            out.push(' ');
        }
    }
}

impl LogDir {
    fn at(&self, f: &str) -> std::ffi::CString {
        cs(f)
    }
    fn fchdir(&self) -> bool {
        unsafe { libc::fchdir(self.fddir) == 0 }
    }

    fn read_config(&mut self) {
        self.sizemax = 1_000_000;
        self.nmax = 10;
        self.nmin = 0;
        self.tmax = 0;
        self.proc = None;
        self.pats.clear();
        if let Ok(c) = std::fs::read(format!("{}/config", self.name)) {
            if !c.is_empty() {
                info(&["read: ", &self.name, "/config"]);
            }
            for line in c.split(|&b| b == b'\n') {
                if line.is_empty() {
                    continue;
                }
                let rest = String::from_utf8_lossy(&line[1..]).to_string();
                match line[0] {
                    b'+' | b'-' | b'e' | b'E' => self.pats.push(Pat { kind: line[0], pat: line[1..].to_vec() }),
                    b's' => {
                        self.sizemax = rest.trim().parse().unwrap_or(1_000_000);
                        if self.sizemax != 0 && self.sizemax < 2048 {
                            self.sizemax = 2048;
                        }
                    }
                    b'n' => self.nmax = rest.trim().parse().unwrap_or(10),
                    b'N' => self.nmin = rest.trim().parse().unwrap_or(0),
                    b't' => self.tmax = rest.trim().parse().unwrap_or(0),
                    b'!' => self.proc = Some(rest),
                    b'u' | b'U' | b'p' => warn(&format!("{}: udp logging not supported, ignored: {}", self.name, String::from_utf8_lossy(line))),
                    _ => {}
                }
            }
        }
    }

    fn rmoldest(&mut self) {
        if !self.fchdir() {
            return;
        }
        let mut olds: Vec<String> = Vec::new();
        if let Ok(rd) = std::fs::read_dir(".") {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if n.starts_with('@') && n.len() == 27 && (n.ends_with(".s") || n.ends_with(".u")) {
                    olds.push(n);
                }
            }
        }
        olds.sort();
        if self.nmax > 0 {
            while olds.len() > self.nmax {
                let o = olds.remove(0);
                // .u (não processado) só sai se passar do mínimo N
                if o.ends_with(".u") && olds.len() < self.nmin {
                    break;
                }
                info(&["delete: ", &self.name, "/", &o]);
                let c = cs(&o);
                if unsafe { libc::unlink(c.as_ptr()) } == -1 {
                    warn(&format!("{}: unable to unlink {}: {}", self.name, o, lasterr()));
                }
            }
        }
    }

    fn rotate(&mut self, unfinished: bool) {
        if !self.ok || !self.fchdir() {
            return;
        }
        if self.size == 0 && !unfinished {
            self.opened = std::time::Instant::now();
            return;
        }
        let mut fnsave = format!("{}.{}", tai64n_hex(), if unfinished { 'u' } else { 's' });
        while exists(&fnsave) {
            sleep_ms(1);
            fnsave = format!("{}.{}", tai64n_hex(), if unfinished { 'u' } else { 's' });
        }
        if self.fdcur >= 0 {
            unsafe {
                libc::fsync(self.fdcur);
                libc::fchmod(self.fdcur, 0o744);
            }
            close(self.fdcur);
            self.fdcur = -1;
        }
        let cur = self.at("current");
        if self.size > 0 {
            info(&["rename: ", &self.name, "/current ", &fnsave, " ", &self.size.to_string()]);
        }
        if let Some(p) = self.proc.clone() {
            // processador: current vira a entrada, a saída vai pra "processed" e depois pro arquivo final
            let prev = cs("previous");
            unsafe { libc::rename(cur.as_ptr(), prev.as_ptr()) };
            info(&["processing: ", &self.name, "/", &fnsave]);
            let pid = unsafe { libc::fork() };
            if pid == 0 {
                unsafe {
                    let i = libc::open(prev.as_ptr(), libc::O_RDONLY);
                    let pr = cs("processed");
                    let o = libc::open(pr.as_ptr(), libc::O_WRONLY | libc::O_CREAT | libc::O_TRUNC, 0o644);
                    let st = cs("state");
                    let s = libc::open(st.as_ptr(), libc::O_RDONLY | libc::O_CREAT, 0o644);
                    let ns = cs("newstate");
                    let n = libc::open(ns.as_ptr(), libc::O_WRONLY | libc::O_CREAT | libc::O_TRUNC, 0o644);
                    libc::dup2(i, 0);
                    libc::dup2(o, 1);
                    libc::dup2(s, 4);
                    libc::dup2(n, 5);
                }
                child_signals_reset();
                let a = Argv::new(&["/bin/sh", "-c", p.as_str()]);
                a.execv();
                exit(111);
            }
            let mut w = 0;
            unsafe { libc::waitpid(pid, &mut w, 0) };
            if libc::WIFEXITED(w) && libc::WEXITSTATUS(w) == 0 {
                let pr = cs("processed");
                let f = cs(&fnsave);
                unsafe {
                    libc::chmod(pr.as_ptr(), 0o744);
                    libc::rename(pr.as_ptr(), f.as_ptr());
                    let ns = cs("newstate");
                    let st = cs("state");
                    libc::rename(ns.as_ptr(), st.as_ptr());
                    libc::unlink(prev.as_ptr());
                }
                info(&["processed: ", &self.name, "/", &fnsave]);
            } else {
                warn(&format!("{}: processor failed, keeping previous", self.name));
            }
        } else {
            let f = cs(&fnsave);
            if unsafe { libc::rename(cur.as_ptr(), f.as_ptr()) } == -1 {
                warn(&format!("{}: unable to move current to {}: {}", self.name, fnsave, lasterr()));
            }
        }
        self.open_current();
        self.rmoldest();
    }

    fn open_current(&mut self) {
        if !self.fchdir() {
            return;
        }
        let fd = open("current", libc::O_WRONLY | libc::O_APPEND | libc::O_CREAT | libc::O_NONBLOCK, 0o600);
        if fd == -1 {
            warn(&format!("{}: unable to open current: {}", self.name, lasterr()));
            self.ok = false;
            return;
        }
        unsafe { libc::fchmod(fd, 0o644) };
        self.fdcur = fd;
        self.size = stat("current").map(|s| s.st_size as u64).unwrap_or(0);
        self.opened = std::time::Instant::now();
    }

    fn open(name: &str) -> LogDir {
        let mut ld = LogDir {
            name: name.to_string(),
            fddir: -1,
            fdlock: -1,
            fdcur: -1,
            size: 0,
            sizemax: 1_000_000,
            nmax: 10,
            nmin: 0,
            tmax: 0,
            opened: std::time::Instant::now(),
            proc: None,
            pats: vec![],
            ok: false,
        };
        ld.fddir = open(name, libc::O_RDONLY | libc::O_DIRECTORY, 0);
        if ld.fddir == -1 {
            warn(&format!("unable to open log directory: {}: {}", name, lasterr()));
            return ld;
        }
        ld.fchdir();
        ld.fdlock = open("lock", libc::O_WRONLY | libc::O_APPEND | libc::O_CREAT | libc::O_NONBLOCK, 0o600);
        if ld.fdlock == -1 || unsafe { libc::flock(ld.fdlock, libc::LOCK_EX | libc::LOCK_NB) } == -1 {
            warn(&format!("unable to lock directory: {}: {}", name, lasterr()));
            return ld;
        }
        ld.ok = true;
        ld.read_config();
        let existia = stat("current").is_some();
        // current que não foi fechado direito (sem +x) vira um .u
        if let Some(st) = stat("current") {
            if st.st_size > 0 && st.st_mode & libc::S_IXUSR == 0 {
                ld.size = st.st_size as u64;
                ld.rotate(true);
                return ld;
            }
        }
        ld.open_current();
        if ld.fdcur >= 0 {
            info(&[if existia { "append: " } else { "new: " }, name, "/current"]);
        }
        ld
    }

    /// Igual ao buffer_pwrite do runit: corta no limite de tamanho e gira quando passa de sizemax - linemax.
    fn write_line(&mut self, line: &[u8], linemax: usize) {
        if !self.ok || self.fdcur < 0 {
            return;
        }
        let mut off = 0;
        while off < line.len() {
            if self.sizemax > 0 && self.size >= self.sizemax {
                self.rotate(false);
                if self.fdcur < 0 {
                    return;
                }
            }
            let mut len = line.len() - off;
            if self.sizemax > 0 && len as u64 > self.sizemax - self.size {
                len = (self.sizemax - self.size) as usize;
            }
            let n = unsafe { libc::write(self.fdcur, line[off..].as_ptr() as *const libc::c_void, len) };
            if n < 0 {
                if errno() == libc::EINTR || errno() == libc::EAGAIN {
                    continue;
                }
                warn(&format!("{}: unable to write to current: {}", self.name, lasterr()));
                sleep_ms(1000);
                return;
            }
            off += n as usize;
            self.size += n as u64;
        }
        if self.sizemax > 0 && line.last() == Some(&b'\n') && self.size >= self.sizemax.saturating_sub(linemax as u64) {
            self.rotate(false);
        }
    }

    fn close(&mut self) {
        if self.fddir >= 0 {
            info(&["close: ", &self.name]);
        }
        if self.fdcur >= 0 {
            unsafe {
                libc::fsync(self.fdcur);
                libc::fchmod(self.fdcur, 0o744);
            }
            close(self.fdcur);
            self.fdcur = -1;
        }
        close(self.fdlock);
        close(self.fddir);
        self.fdlock = -1;
        self.fddir = -1;
        self.ok = false;
    }
}

fn usage() -> ! {
    let a0 = std::env::args().next().unwrap_or_else(|| "svlogd".into());
    eprint(&["usage: ", &a0, " [-ttv] [-r c] [-R abc] [-l len] [-b buflen] dir ...\n"]);
    exit(111)
}

pub fn svlogd(args: Vec<String>) -> ! {
    let mut ts: u8 = 0;
    let mut repl: Option<u8> = None;
    let mut replace: Vec<u8> = Vec::new();
    let mut linemax: usize = 1000;
    let mut i = 1;
    while i < args.len() && args[i].starts_with('-') && args[i].len() > 1 {
        let a = args[i].as_bytes().to_vec();
        let mut k = 1;
        while k < a.len() {
            let c = a[k];
            let val = |i: &mut usize| -> String {
                if k + 1 < a.len() {
                    String::from_utf8_lossy(&a[k + 1..]).to_string()
                } else {
                    *i += 1;
                    args.get(*i).cloned().unwrap_or_else(|| usage())
                }
            };
            match c {
                b't' => ts += 1,
                b'v' => VERBOSE.store(true, std::sync::atomic::Ordering::Relaxed),
                b'V' => eprint(&["$Id: nula-runit svlogd 0.1 $"]),
                b'r' => {
                    let v = val(&mut i);
                    repl = Some(*v.as_bytes().first().unwrap_or(&b'_'));
                    break;
                }
                b'R' => {
                    replace = val(&mut i).into_bytes();
                    if repl.is_none() {
                        repl = Some(b'_');
                    }
                    break;
                }
                b'l' => {
                    linemax = val(&mut i).parse().unwrap_or_else(|_| usage());
                    if linemax == 0 {
                        linemax = 1000;
                    }
                    if linemax < 26 {
                        linemax = 26;
                    }
                    break;
                }
                b'b' => {
                    let _ = val(&mut i);
                    break;
                }
                _ => usage(),
            }
            k += 1;
        }
        i += 1;
    }
    let ts = ts.min(3);
    let dirs: Vec<String> = args[i..].to_vec();
    if dirs.is_empty() {
        usage();
    }
    let sp = selfpipe(&[libc::SIGTERM, libc::SIGHUP, libc::SIGALRM, libc::SIGCHLD]);
    let mut lds: Vec<LogDir> = dirs.iter().map(|d| LogDir::open(d)).collect();
    if lds.iter().all(|l| !l.ok) {
        eprint(&["svlogd: fatal: no functional log directories."]);
        exit(111);
    }
    let mut pending: Vec<u8> = Vec::new();
    let mut buf = vec![0u8; 8192];
    let mut eof = false;
    let mut term = false;
    let mut scratch: Vec<u8> = Vec::new();
    let mut line_start = true;
    let mut curstamp = String::new();
    loop {
        let mut fds = [libc::pollfd { fd: sp, events: libc::POLLIN, revents: 0 }, libc::pollfd { fd: 0, events: libc::POLLIN, revents: 0 }];
        // timeout pra rotação por tempo ("t" no config)
        let tmo = lds.iter().filter(|l| l.ok && l.tmax > 0).map(|l| l.tmax.saturating_sub(l.opened.elapsed().as_secs()) * 1000 + 50).min().unwrap_or(60_000) as c_int;
        if !eof && !term {
            unsafe { libc::poll(fds.as_mut_ptr(), 2, tmo.max(50)) };
        }
        for s in drain(sp) {
            match s {
                libc::SIGTERM => {
                    info(&["sigterm received."]);
                    term = true
                }
                libc::SIGCHLD => info(&["sigchild received."]),
                libc::SIGALRM => {
                    info(&["sigalarm received."]);
                    for l in lds.iter_mut() {
                        l.rotate(false);
                    }
                }
                libc::SIGHUP => {
                    info(&["sighangup received."]);
                    for l in lds.iter_mut() {
                        l.close();
                    }
                    lds = dirs.iter().map(|d| LogDir::open(d)).collect();
                }
                _ => {}
            }
        }
        for l in lds.iter_mut() {
            if l.ok && l.tmax > 0 && l.size > 0 && l.opened.elapsed().as_secs() >= l.tmax {
                l.rotate(false);
            }
        }
        let mut got: &[u8] = &[];
        if !eof && (fds[1].revents & (libc::POLLIN | libc::POLLHUP)) != 0 {
            let n = unsafe { libc::read(0, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
            if n == 0 {
                eof = true;
            } else if n > 0 {
                got = &buf[..n as usize];
            }
        }
        // vai de '\n' em '\n' (antes era byte a byte)
        let mut rest = got;
        while !rest.is_empty() {
            if line_start {
                stamp_into(&mut curstamp, ts);
                line_start = false;
            }
            let (seg, fim) = match rest.iter().position(|&b| b == b'\n') {
                Some(p) => (&rest[..p], Some(p + 1)),
                None => (rest, None),
            };
            match repl {
                Some(r) => {
                    for &b in seg {
                        pending.push(if !(0x20..0x7f).contains(&b) || replace.contains(&b) { r } else { b });
                    }
                }
                None => pending.extend_from_slice(seg),
            }
            match fim {
                Some(f) => {
                    emit(&mut lds, &curstamp, &pending, linemax, &mut scratch);
                    pending.clear();
                    line_start = true;
                    rest = &rest[f..];
                }
                None => rest = &[],
            }
        }
        if eof || term {
            if !pending.is_empty() {
                emit(&mut lds, &curstamp, &pending, linemax, &mut scratch);
            }
            for l in lds.iter_mut() {
                l.close();
            }
            let _ = std::io::stderr().flush();
            exit(0);
        }
    }
}

fn emit(lds: &mut [LogDir], stamp: &str, line: &[u8], linemax: usize, full: &mut Vec<u8>) {
    full.clear();
    full.extend_from_slice(stamp.as_bytes());
    full.extend_from_slice(line);
    full.push(b'\n');
    for l in lds.iter_mut() {
        let mut sel = true;
        let mut err = false;
        for p in &l.pats {
            match p.kind {
                b'+' => {
                    if pmatch(&p.pat, line) {
                        sel = true
                    }
                }
                b'-' => {
                    if pmatch(&p.pat, line) {
                        sel = false
                    }
                }
                b'e' => {
                    if pmatch(&p.pat, line) {
                        err = true
                    }
                }
                b'E' => {
                    if pmatch(&p.pat, line) {
                        err = false
                    }
                }
                _ => {}
            }
        }
        if sel {
            l.write_line(full, linemax);
        }
        if err {
            let _ = std::io::stderr().write_all(full);
        }
    }
}

// ---------------- utmpset ----------------
const UT_SIZE: usize = 384;
const DEAD_PROCESS: i16 = 8;

pub fn utmpset(args: Vec<String>) -> ! {
    let a0 = args.first().cloned().unwrap_or_else(|| "utmpset".into());
    let usage = || -> ! {
        eprint(&["usage: ", &a0, " [-w] line\n"]);
        exit(1)
    };
    let mut wtmp = false;
    let mut i = 1;
    while i < args.len() && args[i].starts_with('-') && args[i].len() > 1 {
        if args[i] == "--" {
            i += 1;
            break;
        }
        for c in args[i][1..].chars() {
            if c == 'w' {
                wtmp = true;
            } else {
                eprint(&["utmpset: illegal option -- ", &c.to_string()]);
                usage();
            }
        }
        i += 1;
    }
    if i >= args.len() {
        usage();
    }
    let line = args[i].clone();
    let lb = line.as_bytes();
    let now = unsafe { libc::time(std::ptr::null_mut()) } as i32;
    // utmp: acha a entrada da linha, apaga usuário e host, vira DEAD_PROCESS
    let fd = open("/run/utmp", libc::O_RDWR, 0);
    let mut ok = false;
    if fd >= 0 && unsafe { libc::flock(fd, libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        let mut r = [0u8; UT_SIZE];
        loop {
            let n = unsafe { libc::read(fd, r.as_mut_ptr() as *mut libc::c_void, UT_SIZE) };
            if n != UT_SIZE as isize {
                break;
            }
            let ul = &r[8..40];
            let ulen = ul.iter().position(|&b| b == 0).unwrap_or(32);
            if r[44] == 0 || &ul[..ulen] != lb {
                continue;
            }
            r[44..76].fill(0);
            r[76..332].fill(0);
            r[340..344].copy_from_slice(&now.to_ne_bytes());
            r[0..2].copy_from_slice(&DEAD_PROCESS.to_ne_bytes());
            unsafe {
                if libc::lseek(fd, -(UT_SIZE as libc::off_t), libc::SEEK_CUR) == -1 {
                    break;
                }
                if libc::write(fd, r.as_ptr() as *const libc::c_void, UT_SIZE) != UT_SIZE as isize {
                    break;
                }
            }
            ok = true;
            break;
        }
    }
    close(fd);
    if !ok {
        eprint(&["utmpset: warning: unable to logout line ", &line, " in utmp: no such entry"]);
        exit(111);
    }
    if wtmp {
        let fd = open("/var/log/wtmp", libc::O_WRONLY | libc::O_APPEND, 0);
        if fd == -1 || unsafe { libc::flock(fd, libc::LOCK_EX) } == -1 {
            eprint(&["utmpset: warning: unable to logout line ", &line, " in wtmp: ", &lasterr()]);
            exit(111);
        }
        let mut r = [0u8; UT_SIZE];
        r[0..2].copy_from_slice(&DEAD_PROCESS.to_ne_bytes());
        let n = lb.len().min(32);
        r[8..8 + n].copy_from_slice(&lb[..n]);
        r[340..344].copy_from_slice(&now.to_ne_bytes());
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        unsafe { libc::fstat(fd, &mut st) };
        if unsafe { libc::write(fd, r.as_ptr() as *const libc::c_void, UT_SIZE) } != UT_SIZE as isize {
            unsafe { libc::ftruncate(fd, st.st_size) };
            eprint(&["utmpset: warning: unable to logout line ", &line, " in wtmp: ", &lasterr()]);
            exit(111);
        }
        close(fd);
    }
    exit(0)
}
