//! w compatível com o do procps-ng 4.0.6 compilado sem systemd/elogind (como no Void): as
//! sessões vêm do utmp e os processos do /proc. Segue o src/w.c do 4.0.6 linha por linha,
//! inclusive as esquisitices (ver README): o terminal da sessão nunca sai do ut_line (o laço
//! do 4.0.6 para no primeiro byte do buffer vazio) e é achado nos filhos do processo de login.

use crate::cio;
use crate::getopt::{Ev, Getopt, Has, LongOpt};
use crate::proc::{self, Task, TtyNames};

const LONGOPTS: [LongOpt; 11] = [
    LongOpt { name: "container", has: Has::No, val: b'c' as i32 },
    LongOpt { name: "no-header", has: Has::No, val: b'h' as i32 },
    LongOpt { name: "no-current", has: Has::No, val: b'u' as i32 },
    LongOpt { name: "short", has: Has::No, val: b's' as i32 },
    LongOpt { name: "terminal", has: Has::No, val: b't' as i32 },
    LongOpt { name: "from", has: Has::No, val: b'f' as i32 },
    LongOpt { name: "old-style", has: Has::No, val: b'o' as i32 },
    LongOpt { name: "ip-addr", has: Has::No, val: b'i' as i32 },
    LongOpt { name: "pids", has: Has::No, val: b'p' as i32 },
    LongOpt { name: "help", has: Has::No, val: 256 },
    LongOpt { name: "version", has: Has::No, val: b'V' as i32 },
];

const MAX_CMD_WIDTH: i32 = 512;
const MIN_CMD_WIDTH: i32 = 7;
const UT_NAMESIZE: usize = 32;
const UT_LINESIZE: usize = 32;
const UT_HOSTSIZE: usize = 256;

/// O que o w do C pede à libproc2 de cada processo.
struct P {
    t: Task,
    tics: u64,
    tty_name: Option<Vec<u8>>,
    cmdline: Option<Vec<u8>>,
}

struct W {
    procs: Vec<P>,
    ttys: TtyNames,
    hertz: u64,
    ignoreuser: bool,
    oldstyle: bool,
    longform: bool,
    from: bool,
    ip: bool,
    pids: bool,
    userlen: i32,
    fromlen: i32,
}

fn usage(to_err: bool) -> ! {
    let mut t = b"\nUsage:\n ".to_vec();
    t.extend_from_slice(cio::prog());
    t.extend_from_slice(include_bytes!("w.help"));
    if to_err {
        cio::err(&t);
        cio::exit(1);
    }
    cio::out(&t);
    cio::exit(0);
}

fn cut(b: &[u8], n: usize) -> &[u8] {
    let e = b.iter().position(|&c| c == 0).unwrap_or(b.len()).min(n);
    &b[..e]
}

/// printf("%-*.*s", larg, prec, s)
fn left(o: &mut Vec<u8>, s: &[u8], larg: usize, prec: usize) {
    let s = cut(s, prec);
    o.extend_from_slice(s);
    for _ in s.len()..larg {
        o.push(b' ');
    }
}

fn isprint(c: u8) -> bool {
    // o C passa um char com sinal: bytes >= 0x80 viram negativos (nunca imprimíveis em C/C.UTF-8)
    unsafe { libc::isprint(c as i8 as i32) != 0 }
}

fn print_host(o: &mut Vec<u8>, host: &[u8], len: usize, fromlen: usize) {
    let len = len.min(fromlen);
    let mut width = 0;
    for &c in host.iter().take(len) {
        if c == 0 {
            break;
        }
        if isprint(c) && c != b' ' {
            o.push(c);
            width += 1;
        } else {
            o.push(b'-');
            width += 1;
            break;
        }
    }
    if width == 0 {
        o.push(b'-');
        width += 1;
    }
    while width < fromlen {
        o.push(b' ');
        width += 1;
    }
}

fn print_display_or_interface(o: &mut Vec<u8>, host: &[u8], mut len: i32, mut restlen: i32) {
    if restlen <= 0 {
        return;
    }
    let end = if len > 0 { len as usize } else { 0 };
    let at = |i: usize| -> u8 { host.get(i).copied().unwrap_or(0) };
    let mut disp = 0usize;
    while disp < end && at(disp) != b':' && isprint(at(disp)) {
        disp += 1;
    }
    if disp < end && at(disp) == b':' {
        let mut tmp = disp + 1;
        while tmp < end && at(tmp) != b':' && isprint(at(tmp)) {
            tmp += 1;
        }
        if tmp >= end || at(tmp) != b':' {
            len -= disp as i32;
            if len > restlen {
                len = restlen;
            }
            while len > 0 && isprint(at(disp)) && at(disp) != b' ' {
                len -= 1;
                restlen -= 1;
                o.push(at(disp));
                disp += 1;
            }
            if len > 0 && at(disp) != 0 {
                restlen -= 1;
                o.push(b'-');
            }
        } else {
            while tmp < end && at(tmp) != b'%' && isprint(at(tmp)) {
                tmp += 1;
            }
            if tmp < end && at(tmp) == b'%' {
                len -= tmp as i32;
                if len > restlen {
                    len = restlen;
                }
                while len > 0 && isprint(at(tmp)) && at(tmp) != b' ' {
                    len -= 1;
                    restlen -= 1;
                    o.push(at(tmp));
                    tmp += 1;
                }
                if len > 0 && at(tmp) != 0 {
                    restlen -= 1;
                    o.push(b'-');
                }
            }
        }
    }
    while restlen > 0 {
        o.push(b' ');
        restlen -= 1;
    }
}

extern "C" {
    fn inet_ntop(af: libc::c_int, src: *const libc::c_void, dst: *mut libc::c_char, size: libc::socklen_t) -> *const libc::c_char;
}

fn ntop(af: i32, src: *const libc::c_void, size: usize) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; size.max(1)];
    let r = unsafe { inet_ntop(af, src, buf.as_mut_ptr() as *mut libc::c_char, size as libc::socklen_t) };
    if r.is_null() {
        return None;
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    buf.truncate(n);
    Some(buf)
}

fn host_bytes(u: &libc::utmpx) -> Vec<u8> {
    u.ut_host.iter().map(|&c| c as u8).collect()
}

fn print_from(o: &mut Vec<u8>, u: Option<&libc::utmpx>, ip: bool, fromlen: usize) {
    let Some(u) = u else {
        print_host(o, b"", 0, fromlen);
        return;
    };
    let host = host_bytes(u);
    if !ip {
        print_host(o, &host, UT_HOSTSIZE, fromlen);
        return;
    }
    let mut a: [i32; 4] = u.ut_addr_v6;
    // IN6_IS_ADDR_V4MAPPED
    if a[0] == 0 && a[1] == 0 && a[2] == (0xffffu32.to_be() as i32) {
        a[0] = a[3];
        a[1] = 0;
        a[2] = 0;
        a[3] = 0;
    }
    let mut buf: Vec<u8> = if a[1] != 0 || a[2] != 0 || a[3] != 0 {
        match ntop(libc::AF_INET6, a.as_ptr() as *const _, 46) {
            None => Vec::new(),
            Some(b) => cut(&b, fromlen).to_vec(),
        }
    } else if a[0] != 0 {
        ntop(libc::AF_INET, a.as_ptr() as *const _, fromlen + 1).unwrap_or_default()
    } else {
        Vec::new()
    };
    buf.truncate(fromlen);
    if !buf.is_empty() {
        o.extend_from_slice(&buf);
        print_display_or_interface(o, &host, UT_HOSTSIZE as i32, fromlen as i32 - buf.len() as i32);
    } else {
        print_host(o, &host, UT_HOSTSIZE, fromlen);
    }
}

fn print_time_ival7(o: &mut Vec<u8>, t: i64, centi: i32, oldstyle: bool) {
    if t < 0 {
        o.extend_from_slice(b"   ?   ");
        return;
    }
    let t = t as u64;
    let s = if oldstyle {
        if t >= 48 * 60 * 60 {
            format!(" {:2}days", t / (24 * 60 * 60))
        } else if t >= 60 * 60 {
            format!(" {:2}:{:02} ", t / 3600, (t / 60) % 60)
        } else if t > 60 {
            format!(" {:2}:{:02}m", t / 60, t % 60)
        } else {
            "       ".to_string()
        }
    } else if t >= 48 * 60 * 60 {
        format!(" {:2}days", t / (24 * 60 * 60))
    } else if t >= 60 * 60 {
        format!(" {:2}:{:02}m", t / 3600, (t / 60) % 60)
    } else if t > 60 {
        format!(" {:2}:{:02} ", t / 60, t % 60)
    } else {
        format!(" {:2}.{:02}s", t, centi as u32)
    };
    o.extend_from_slice(s.as_bytes());
}

fn now() -> i64 {
    unsafe { libc::time(std::ptr::null_mut()) as i64 }
}

fn stat_path(p: &[u8]) -> Option<libc::stat> {
    let c = cio::cstr(p);
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe { libc::stat(c.as_ptr(), &mut st) } != 0 {
        return None;
    }
    Some(st)
}

fn idletime(tty: &[u8]) -> i64 {
    let mut p = b"/dev/".to_vec();
    p.extend_from_slice(tty);
    match stat_path(&p) {
        None => 0,
        Some(st) => now() - st.st_atime,
    }
}

fn strftime(fmt: &[u8], tm: &libc::tm) -> Vec<u8> {
    let mut buf = [0u8; 16];
    let f = cio::cstr(fmt);
    let n = unsafe { libc::strftime(buf.as_mut_ptr() as *mut libc::c_char, 16, f.as_ptr(), tm) };
    buf[..n].to_vec()
}

fn print_logintime(o: &mut Vec<u8>, logt: i64) {
    let curt = now();
    let today = crate::uptime::localtime(curt).tm_yday;
    let lt = crate::uptime::localtime(logt);
    if curt - logt > 12 * 60 * 60 && lt.tm_yday != today {
        if curt - logt > 6 * 24 * 60 * 60 {
            let m = strftime(b"%b", &lt);
            o.extend_from_slice(format!(" {:02}{:>3}{:02}", lt.tm_mday, String::from_utf8_lossy(&m), lt.tm_year % 100).as_bytes());
        } else {
            let d = strftime(b"%a", &lt);
            o.extend_from_slice(format!(" {:>3}{:02}  ", String::from_utf8_lossy(&d), lt.tm_hour).as_bytes());
        }
    } else {
        o.extend_from_slice(format!(" {:02}:{:02}  ", lt.tm_hour, lt.tm_min).as_bytes());
    }
}

/// get_tty_device: rdev do terminal (cortado pra int), ou -1.
fn get_tty_device(name: &[u8]) -> i32 {
    if name.first() == Some(&b'/') {
        if let Some(st) = stat_path(name) {
            return st.st_rdev as i32;
        }
    }
    for pre in [&b"/dev/"[..], b"/dev/tty", b"/dev/pts/"] {
        let mut b = pre.to_vec();
        b.extend_from_slice(name);
        b.truncate(31); // snprintf(buf, 32, ...)
        if let Some(st) = stat_path(&b) {
            if st.st_mode & libc::S_IFMT == libc::S_IFCHR {
                return st.st_rdev as i32;
            }
        }
    }
    -1
}

impl W {
    fn tty_name(&mut self, i: usize) -> Vec<u8> {
        if self.procs[i].tty_name.is_none() {
            let (tty, pid) = (self.procs[i].t.tty, self.procs[i].t.pid);
            self.procs[i].tty_name = Some(self.ttys.dev_to_tty(tty as u32, pid));
        }
        self.procs[i].tty_name.clone().unwrap()
    }

    fn cmdline(&mut self, i: usize) -> Vec<u8> {
        if self.procs[i].cmdline.is_none() {
            let c = self.procs[i].t.cmdline();
            self.procs[i].cmdline = Some(c);
        }
        let c = self.procs[i].cmdline.as_ref().unwrap();
        cut(c, MAX_CMD_WIDTH as usize).to_vec()
    }

    /// get_session_tty sem systemd: o utmp não serve (ver o topo do arquivo), então procura um
    /// filho do processo de login com terminal, ou um neto (só entre os que vêm depois na lista).
    fn session_tty(&mut self, u: &libc::utmpx) -> Vec<u8> {
        let leader = u.ut_pid;
        if leader == -1 {
            return Vec::new();
        }
        let n = self.procs.len();
        for i in 0..n {
            if self.procs[i].t.ppid != leader {
                continue;
            }
            if self.procs[i].t.tty != 0 {
                let t = self.tty_name(i);
                return cut(&t, UT_NAMESIZE).to_vec();
            }
            let pid_i = self.procs[i].t.pid;
            for j in i..n {
                if self.procs[j].t.ppid != pid_i {
                    continue;
                }
                if self.procs[j].t.tty != 0 {
                    let t = self.tty_name(j);
                    return cut(&t, UT_NAMESIZE).to_vec();
                }
            }
        }
        Vec::new()
    }

    /// find_best_proc: (achou o processo de login?, jcpu, pcpu, linha de comando, pid)
    fn best_proc(&mut self, u: &libc::utmpx, tty: &[u8]) -> Option<(u64, u64, Vec<u8>, i32)> {
        let mut uid = !0u32;
        let (mut jcpu, mut pcpu) = (0u64, 0u64);
        let mut cmdline = b"-".to_vec();
        let mut best_pid: i32 = -1;
        if !self.ignoreuser {
            let name: Vec<u8> = u.ut_user.iter().map(|&c| c as u8).collect();
            let c = cio::cstr(cut(&name, UT_NAMESIZE));
            let pw = unsafe { libc::getpwnam(c.as_ptr()) };
            if pw.is_null() {
                return None;
            }
            uid = unsafe { (*pw).pw_uid };
        }
        let line = get_tty_device(tty);
        let ut_pid = u.ut_pid;
        let mut found = false;
        let (mut best_time, mut second) = (0u64, 0u64);
        for i in 0..self.procs.len() {
            let (tgid, start, tics, ptty) = {
                let p = &self.procs[i];
                (p.t.tgid, p.t.start, p.tics, p.t.tty)
            };
            if tgid == ut_pid {
                found = true;
                if best_time == 0 {
                    best_time = start;
                    cmdline = self.cmdline(i);
                    best_pid = self.procs[i].t.pid;
                    pcpu = tics;
                }
            }
            if ptty != line {
                continue;
            }
            jcpu = jcpu.wrapping_add(tics);
            if !(second != 0 && start <= second) {
                second = start;
                if cmdline == b"-" {
                    cmdline = self.cmdline(i);
                    best_pid = self.procs[i].t.pid;
                    pcpu = tics;
                }
            }
            let p = &self.procs[i];
            if (!self.ignoreuser && uid != p.t.euid && uid != p.t.ruid) || p.t.pgrp != p.t.tpgid || start <= best_time {
                continue;
            }
            best_time = start;
            cmdline = self.cmdline(i);
            best_pid = self.procs[i].t.pid;
            pcpu = tics;
        }
        if found {
            Some((jcpu, pcpu, cmdline, best_pid))
        } else {
            None
        }
    }

    fn cpu_cols(&self, o: &mut Vec<u8>, jcpu: u64, pcpu: u64) {
        let h = self.hertz;
        print_time_ival7(o, (jcpu / h) as i64, ((jcpu % h) as f64 * (100.0 / h as f64)) as i32, self.oldstyle);
        if pcpu > 0 {
            print_time_ival7(o, (pcpu / h) as i64, ((pcpu % h) as f64 * (100.0 / h as f64)) as i32, self.oldstyle);
        } else {
            o.extend_from_slice(b"   ?   ");
        }
    }

    fn showinfo(&mut self, u: &libc::utmpx, mut maxcmd: i32) {
        let tty = self.session_tty(u);
        let Some((jcpu, pcpu, cmdline, best_pid)) = self.best_proc(u, &tty) else { return };
        let mut o = Vec::with_capacity(256);
        let name: Vec<u8> = u.ut_user.iter().map(|&c| c as u8).collect();
        let uname = cut(&name, UT_NAMESIZE);
        left(&mut o, uname, self.userlen as usize + 1, self.userlen as usize);
        left(&mut o, &tty, 9, 8);
        if self.from {
            print_from(&mut o, Some(u), self.ip, self.fromlen as usize);
        }
        if self.longform {
            print_logintime(&mut o, u.ut_tv.tv_sec as i64);
        }
        if u.ut_line[0] as u8 == b':' {
            o.extend_from_slice(b" ?xdm? ");
        } else if !tty.is_empty() {
            print_time_ival7(&mut o, idletime(&tty), 0, self.oldstyle);
        } else {
            o.extend_from_slice(b"       ");
        }
        if self.longform {
            self.cpu_cols(&mut o, jcpu, pcpu);
        }
        if self.pids {
            let s = format!(" {}/{}", u.ut_pid, best_pid);
            o.extend_from_slice(s.as_bytes());
            let n = s.len() as i32;
            if n > maxcmd {
                maxcmd = 0;
            } else if n > 0 {
                maxcmd -= n;
            }
        }
        o.push(b' ');
        o.extend_from_slice(cut(&cmdline, maxcmd.max(0) as usize));
        o.push(b'\n');
        cio::out(&o);
    }

    #[allow(clippy::too_many_arguments)]
    fn print_terminal_user(&mut self, mut maxcmd: i32, first_start: u64, last_pid: i32, ttyname: &[u8], jcpu: u64, pcpu: u64, cmdline: &[u8], boot: u64) {
        let ttyname = cut(ttyname, UT_LINESIZE);
        let mut uname = b"?".to_vec();
        let mut path = b"/dev/".to_vec();
        path.extend_from_slice(ttyname);
        if let Some(st) = stat_path(&path) {
            let pw = unsafe { libc::getpwuid(st.st_uid) };
            uname = if !pw.is_null() {
                let n = unsafe { std::ffi::CStr::from_ptr((*pw).pw_name) }.to_bytes();
                cut(n, UT_NAMESIZE).to_vec()
            } else {
                let mut s = format!("{}", st.st_uid as i32).into_bytes();
                s.truncate(UT_NAMESIZE - 1);
                s
            };
        }
        let mut o = Vec::with_capacity(256);
        left(&mut o, &uname, self.userlen as usize + 1, self.userlen as usize);
        left(&mut o, ttyname, 9, 8);
        if self.from {
            print_from(&mut o, None, self.ip, self.fromlen as usize);
        }
        if self.longform {
            print_logintime(&mut o, (first_start / self.hertz + boot) as i64);
        }
        print_time_ival7(&mut o, idletime(ttyname), 0, self.oldstyle);
        if self.longform {
            self.cpu_cols(&mut o, jcpu, pcpu);
        }
        if self.pids {
            let s = format!(" {:6}/{:6}", -1, last_pid);
            o.extend_from_slice(s.as_bytes());
            let n = s.len() as i32;
            if n > maxcmd {
                maxcmd = 0;
            } else if n > 0 {
                maxcmd -= n;
            }
        }
        o.push(b' ');
        o.extend_from_slice(cut(cmdline, maxcmd.max(0) as usize));
        o.push(b'\n');
        cio::out(&o);
    }

    fn print_user_terminals(&mut self, maxcmd: i32) {
        // a libproc2 ordena com um merge sort estável, como o sort do Rust
        self.procs.sort_by_key(|p| p.t.tty);
        let boot = boot_time();
        let mut current: i32 = -1;
        let (mut first_start, mut last_start) = (0u64, 0u64);
        let mut last_pid = 0;
        let mut cmdline = Vec::new();
        let mut ttyname = Vec::new();
        let (mut jcpu, mut pcpu) = (0u64, 0u64);
        for i in 0..self.procs.len() {
            let (tty, ppid, tgid, start, tics) = {
                let p = &self.procs[i];
                (p.t.tty, p.t.ppid, p.t.tgid, p.t.start, p.tics)
            };
            if tty == 0 || ppid == 1 || ppid == 0 {
                continue;
            }
            if current == tty {
                if last_start == 0 || last_start < start {
                    last_pid = tgid;
                    last_start = start;
                    cmdline = self.cmdline(i);
                }
                jcpu = jcpu.wrapping_add(tics);
            } else {
                if current != -1 {
                    self.print_terminal_user(maxcmd, first_start, last_pid, &ttyname.clone(), jcpu, pcpu, &cmdline.clone(), boot);
                }
                current = tty;
                first_start = start;
                ttyname = cut(&self.tty_name(i), UT_NAMESIZE).to_vec();
                pcpu = tics;
                jcpu = tics;
                last_pid = tgid;
                last_start = start;
                cmdline = self.cmdline(i);
            }
        }
        if current != -1 {
            self.print_terminal_user(maxcmd, first_start, last_pid, &ttyname.clone(), jcpu, pcpu, &cmdline.clone(), boot);
        }
    }
}

/// STAT_SYS_TIME_OF_BOOT: linha "btime" do /proc/stat.
fn boot_time() -> u64 {
    let d = proc::read_file(b"/proc/stat", 1 << 20).unwrap_or_default();
    for l in d.split(|&c| c == b'\n') {
        if let Some(v) = l.strip_prefix(b"btime ") {
            return String::from_utf8_lossy(v).trim().parse().unwrap_or(0);
        }
    }
    0
}

/// Todos os processos (só os TGID), na ordem do /proc, como o procps_pids_reap.
fn read_procs() -> Vec<P> {
    let mut v = Vec::new();
    let Ok(rd) = std::fs::read_dir("/proc") else {
        cio::errx(1, b"Unable to load process information");
    };
    for e in rd.flatten() {
        let name = e.file_name();
        let b = std::os::unix::ffi::OsStrExt::as_bytes(name.as_os_str()).to_vec();
        if b.is_empty() || !b.iter().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let pid: i32 = String::from_utf8_lossy(&b).parse().unwrap_or(0);
        let mut dir = b"/proc/".to_vec();
        dir.extend_from_slice(&b);
        if let Some(t) = Task::read(dir, pid, pid) {
            let tics = t.utime.wrapping_add(t.stime);
            v.push(P { t, tics, tty_name: None, cmdline: None });
        }
    }
    v
}

/// show_uptime: a mesma linha do uptime, num buffer de 100 bytes (o que não cabe é cortado).
fn show_uptime(container: bool) {
    let up = if container {
        match crate::uptime::container_secs() {
            Ok(v) => v,
            Err(e) => {
                cio::warn(b"Cannot get container uptime", e);
                cio::exit(1);
            }
        }
    } else {
        match crate::uptime::uptime_secs() {
            Ok(v) => v,
            Err(e) => {
                cio::warn(b"Cannot get system uptime", e);
                cio::exit(1);
            }
        }
    };
    let tm = crate::uptime::localtime(now());
    let mut s = format!(" {:02}:{:02}:{:02} up ", tm.tm_hour, tm.tm_min, tm.tm_sec);
    s.push_str(&crate::uptime::uptime_only(up, false));
    let users = crate::uptime::count_users();
    s.push_str(&format!(", {:2} {},  ", users, if users != 1 { "users" } else { "user" }));
    let la = match crate::uptime::scan("/proc/loadavg", 3) {
        Ok((v, _, _)) => v,
        Err(_) => [0.0; 3],
    };
    s.push_str("load average: ");
    s.push_str(&crate::uptime::cfmt("%.2f", la[0]));
    s.push_str(", ");
    s.push_str(&crate::uptime::cfmt("%.2f", la[1]));
    s.push_str(", ");
    s.push_str(&crate::uptime::cfmt("%.2f", la[2]));
    let mut b = s.into_bytes();
    b.truncate(99);
    b.push(b'\n');
    cio::out(&b);
}

fn atoi(s: &std::ffi::OsStr) -> i32 {
    let c = cio::cstr(std::os::unix::ffi::OsStrExt::as_bytes(s));
    unsafe { libc::atoi(c.as_ptr()) }
}

pub fn main(args: Vec<Vec<u8>>) -> i32 {
    cio::init(&args[0]);
    cio::short_name_everywhere();
    proc::init_locale();
    unsafe { proc::V6 = true };
    let mut w = W {
        procs: Vec::new(),
        ttys: TtyNames::new(),
        hertz: proc::hertz(),
        ignoreuser: false,
        oldstyle: false,
        longform: true,
        from: false, // sem --enable-w-from (como no Void): o padrão é não mostrar FROM
        ip: false,
        pids: false,
        userlen: 8,
        fromlen: 16,
    };
    let (mut container, mut header, mut term) = (false, true, false);
    let mut g = Getopt::new(&args, b"chustfoVip", &LONGOPTS);
    while let Some(ev) = g.next() {
        match ev {
            Ev::Err => usage(true),
            Ev::Opt(c, _) => match c {
                0x63 => container = true,
                0x68 => header = false,
                0x73 => w.longform = false,
                0x74 => term = true,
                0x66 => w.from = !w.from,
                0x56 => {
                    cio::out(format!("w from procps-ng 4.0.6 (nula-procps {})\n", env!("CARGO_PKG_VERSION")).as_bytes());
                    cio::exit(0);
                }
                0x75 => w.ignoreuser = true,
                0x6f => w.oldstyle = true,
                0x69 => {
                    w.ip = true;
                    w.from = true;
                }
                0x70 => w.pids = true,
                256 => usage(false),
                _ => usage(true),
            },
        }
    }
    let match_user: Option<Vec<u8>> = g.positional.first().cloned();
    if let Some(v) = std::env::var_os("PROCPS_USERLEN") {
        w.userlen = atoi(&v);
        if w.userlen < 8 || (UT_NAMESIZE as i32) < w.userlen {
            cio::warnx(b"User length environment PROCPS_USERLEN must be between 8 and 32, ignoring.\n");
            w.userlen = 8;
        }
    }
    if let Some(v) = std::env::var_os("PROCPS_FROMLEN") {
        w.fromlen = atoi(&v);
        if w.fromlen < 8 || (UT_HOSTSIZE as i32) < w.fromlen {
            cio::warnx(b"from length environment PROCPS_FROMLEN must be between 8 and 256, ignoring\n");
            w.fromlen = 16;
        }
    }
    let mut win: libc::winsize = unsafe { std::mem::zeroed() };
    let mut maxcmd = if unsafe { libc::ioctl(1, libc::TIOCGWINSZ, &mut win) } != -1 && win.ws_col > 0 {
        win.ws_col as i32
    } else if let Some(p) = std::env::var_os("COLUMNS") {
        atoi(&p)
    } else {
        MAX_CMD_WIDTH
    };
    maxcmd = maxcmd.clamp(MIN_CMD_WIDTH, MAX_CMD_WIDTH);
    maxcmd -= 21 + w.userlen + if w.from { w.fromlen } else { 0 } + if w.longform { 20 } else { 0 };
    maxcmd = maxcmd.clamp(MIN_CMD_WIDTH, MAX_CMD_WIDTH);

    w.procs = read_procs();
    w.procs.sort_by_key(|p| p.t.start);

    if header {
        show_uptime(container || std::env::var_os("PROCPS_CONTAINER").is_some());
        let mut o = Vec::new();
        left(&mut o, b"USER", w.userlen as usize, usize::MAX);
        o.extend_from_slice(b" TTY      ");
        if w.from {
            left(&mut o, b"FROM", w.fromlen as usize, usize::MAX);
        }
        if w.longform {
            o.extend_from_slice(b" LOGIN@   IDLE   JCPU   PCPU  WHAT\n");
        } else {
            o.extend_from_slice(b"   IDLE WHAT\n");
        }
        cio::out(&o);
    }
    if term {
        w.print_user_terminals(maxcmd);
    } else {
        unsafe {
            libc::setutxent();
            loop {
                let u = libc::getutxent();
                if u.is_null() {
                    break;
                }
                // cópia: o showinfo não chama getutxent, mas assim não depende do buffer estático
                let u: libc::utmpx = *u;
                if u.ut_type != libc::USER_PROCESS || u.ut_user[0] == 0 {
                    continue;
                }
                let ok = match &match_user {
                    None => true,
                    Some(m) => {
                        let c = cio::cstr(m);
                        libc::strncmp(u.ut_user.as_ptr(), c.as_ptr(), UT_NAMESIZE) == 0
                    }
                };
                if ok {
                    w.showinfo(&u, maxcmd);
                }
            }
            libc::endutxent();
        }
    }
    cio::exit(0)
}
