//! pgrep compatível com o do procps-ng 4.0.4 (só o pgrep: pkill e pidwait ficam no C).

use crate::getopt::{Ev, Getopt, Has, LongOpt};
use crate::proc::{self, Task, TtyNames};
use std::ffi::CString;
use std::io::Write;

const EXIT_USAGE: i32 = 2;
const EXIT_FAILURE: i32 = 1;

const SIGNAL_OPTION: i32 = 256;
const NS_OPTION: i32 = 257;
const NSLIST_OPTION: i32 = 258;
const CGROUP_OPTION: i32 = 259;

const LONGOPTS: [LongOpt; 32] = [
    LongOpt { name: "signal", has: Has::Req, val: SIGNAL_OPTION },
    LongOpt { name: "ignore-ancestors", has: Has::No, val: b'A' as i32 },
    LongOpt { name: "require-handler", has: Has::No, val: b'H' as i32 },
    LongOpt { name: "count", has: Has::No, val: b'c' as i32 },
    LongOpt { name: "cgroup", has: Has::Req, val: CGROUP_OPTION },
    LongOpt { name: "delimiter", has: Has::Req, val: b'd' as i32 },
    LongOpt { name: "list-name", has: Has::No, val: b'l' as i32 },
    LongOpt { name: "list-full", has: Has::No, val: b'a' as i32 },
    LongOpt { name: "full", has: Has::No, val: b'f' as i32 },
    LongOpt { name: "pgroup", has: Has::Req, val: b'g' as i32 },
    LongOpt { name: "group", has: Has::Req, val: b'G' as i32 },
    LongOpt { name: "ignore-case", has: Has::No, val: b'i' as i32 },
    LongOpt { name: "newest", has: Has::No, val: b'n' as i32 },
    LongOpt { name: "oldest", has: Has::No, val: b'o' as i32 },
    LongOpt { name: "older", has: Has::Req, val: b'O' as i32 },
    LongOpt { name: "parent", has: Has::Req, val: b'P' as i32 },
    LongOpt { name: "session", has: Has::Req, val: b's' as i32 },
    LongOpt { name: "terminal", has: Has::Req, val: b't' as i32 },
    LongOpt { name: "euid", has: Has::Req, val: b'u' as i32 },
    LongOpt { name: "uid", has: Has::Req, val: b'U' as i32 },
    LongOpt { name: "inverse", has: Has::No, val: b'v' as i32 },
    LongOpt { name: "lightweight", has: Has::No, val: b'w' as i32 },
    LongOpt { name: "exact", has: Has::No, val: b'x' as i32 },
    LongOpt { name: "pidfile", has: Has::Req, val: b'F' as i32 },
    LongOpt { name: "logpidfile", has: Has::No, val: b'L' as i32 },
    LongOpt { name: "echo", has: Has::No, val: b'e' as i32 },
    LongOpt { name: "ns", has: Has::Req, val: NS_OPTION },
    LongOpt { name: "nslist", has: Has::Req, val: NSLIST_OPTION },
    LongOpt { name: "queue", has: Has::Req, val: b'q' as i32 },
    LongOpt { name: "runstates", has: Has::Req, val: b'r' as i32 },
    LongOpt { name: "help", has: Has::No, val: b'h' as i32 },
    LongOpt { name: "version", has: Has::No, val: b'V' as i32 },
];

const SHORTOPTS: &[u8] = b"lad:vwLF:cfinoxP:O:g:s:u:U:G:t:r:?VhHA";

static mut PROG: String = String::new();

fn prog() -> &'static str {
    unsafe { &*std::ptr::addr_of!(PROG) }
}

fn xwarnx(msg: &str) {
    let _ = std::io::stdout().flush();
    eprintln!("{}: {}", prog(), msg);
}

fn xerrx(code: i32, msg: &str) -> ! {
    xwarnx(msg);
    std::process::exit(code);
}

fn usage(err: bool) -> ! {
    let t = include_str!("pgrep.help").replace("%PROG%", prog());
    if err {
        eprint!("{}", t);
        std::process::exit(EXIT_USAGE);
    }
    print!("{}", t);
    crate::close_stdout();
    std::process::exit(0);
}

enum El {
    Num(i64),
    Str(Vec<u8>),
}

fn strict_atol(s: &[u8]) -> Option<i64> {
    let mut i = 0;
    let mut sign = 1i64;
    if s.first() == Some(&b'+') {
        i = 1;
    } else if s.first() == Some(&b'-') {
        i = 1;
        sign = -1;
    }
    let mut res: i64 = 0;
    while i < s.len() {
        let c = s[i];
        if !c.is_ascii_digit() {
            return None;
        }
        if res >= i64::MAX / 10 {
            return None;
        }
        res *= 10;
        if res >= i64::MAX - (c - b'0') as i64 {
            return None;
        }
        res += (c - b'0') as i64;
        i += 1;
    }
    Some(sign * res)
}

fn lossy(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

#[derive(Clone, Copy)]
enum Conv {
    Uid,
    Gid,
    Pgrp,
    Sid,
    Num,
    Str,
    Ns,
}

struct Opts {
    ns_flags: u32,
}

fn convert(c: Conv, name: &[u8], o: &mut Opts) -> Option<El> {
    match c {
        Conv::Uid | Conv::Gid => {
            if let Some(v) = strict_atol(name) {
                return Some(El::Num(v));
            }
            let cs = CString::new(name).unwrap_or_default();
            unsafe {
                if matches!(c, Conv::Uid) {
                    let p = libc::getpwnam(cs.as_ptr());
                    if p.is_null() {
                        xwarnx(&format!("invalid user name: {}", lossy(name)));
                        return None;
                    }
                    Some(El::Num((*p).pw_uid as i64))
                } else {
                    let g = libc::getgrnam(cs.as_ptr());
                    if g.is_null() {
                        xwarnx(&format!("invalid group name: {}", lossy(name)));
                        return None;
                    }
                    Some(El::Num((*g).gr_gid as i64))
                }
            }
        }
        Conv::Pgrp => {
            let Some(v) = strict_atol(name) else {
                xwarnx(&format!("invalid process group: {}", lossy(name)));
                return None;
            };
            Some(El::Num(if v == 0 { (unsafe { libc::getpgrp() }) as i64 } else { v }))
        }
        Conv::Sid => {
            let Some(v) = strict_atol(name) else {
                xwarnx(&format!("invalid session id: {}", lossy(name)));
                return None;
            };
            Some(El::Num(if v == 0 { (unsafe { libc::getsid(0) }) as i64 } else { v }))
        }
        Conv::Num => {
            let Some(v) = strict_atol(name) else {
                xwarnx(&format!("not a number: {}", lossy(name)));
                return None;
            };
            Some(El::Num(v))
        }
        Conv::Str => Some(El::Str(name.to_vec())),
        Conv::Ns => {
            o.ns_flags = 0;
            let id = proc::NS_NAMES.iter().position(|n| n.as_bytes() == name)?;
            o.ns_flags |= 1 << id;
            Some(El::Str(name.to_vec()))
        }
    }
}

/// split_list: lista vazia -> usage; erro de conversão -> sai com 2.
fn split_list(s: &[u8], c: Conv, o: &mut Opts) -> Vec<El> {
    if s.is_empty() {
        usage(true);
    }
    let mut v = Vec::new();
    for part in s.split(|&b| b == b',') {
        match convert(c, part, o) {
            Some(e) => v.push(e),
            None => std::process::exit(EXIT_USAGE),
        }
    }
    v
}

fn nums(v: &[El]) -> Vec<i64> {
    v.iter().filter_map(|e| if let El::Num(n) = e { Some(*n) } else { None }).collect()
}
fn strs(v: &[El]) -> Vec<Vec<u8>> {
    v.iter().filter_map(|e| if let El::Str(s) = e { Some(s.clone()) } else { None }).collect()
}

/// signal_name_to_number do procps (sig.c).
fn signal_name_to_number(name0: &[u8]) -> i64 {
    const SIGTAB: [(&str, i64); 31] = [
        ("ABRT", 6), ("ALRM", 14), ("BUS", 7), ("CHLD", 17), ("CONT", 18), ("FPE", 8), ("HUP", 1),
        ("ILL", 4), ("INT", 2), ("KILL", 9), ("PIPE", 13), ("POLL", 29), ("PROF", 27), ("PWR", 30),
        ("QUIT", 3), ("SEGV", 11), ("STKFLT", 16), ("STOP", 19), ("SYS", 31), ("TERM", 15),
        ("TRAP", 5), ("TSTP", 20), ("TTIN", 21), ("TTOU", 22), ("URG", 23), ("USR1", 10),
        ("USR2", 12), ("VTALRM", 26), ("WINCH", 28), ("XCPU", 24), ("XFSZ", 25),
    ];
    let rtmin = unsafe { libc::SIGRTMIN() } as i64;
    let mut name = name0;
    if name.len() >= 3 && name[..3].eq_ignore_ascii_case(b"SIG") {
        name = &name[3..];
    }
    let eq = |s: &str| name.eq_ignore_ascii_case(s.as_bytes());
    if eq("CLD") {
        return 17;
    }
    if eq("IO") {
        return 29;
    }
    if eq("IOT") {
        return 6;
    }
    for (n, v) in SIGTAB.iter() {
        if eq(n) {
            return *v;
        }
    }
    if eq("RTMIN") {
        return rtmin;
    }
    if eq("EXIT") || eq("NULL") {
        return 0;
    }
    let mut offset = 0;
    if name.len() >= 6 && name[..6].eq_ignore_ascii_case(b"RTMIN+") {
        name = &name[6..];
        offset = rtmin;
    }
    // strtol(name, &endp, 10): espaços, sinal, dígitos; tudo tem de ser consumido
    let mut i = 0;
    while i < name.len() && (name[i] == b' ' || (9..=13).contains(&name[i])) {
        i += 1;
    }
    let mut neg = false;
    if i < name.len() && (name[i] == b'+' || name[i] == b'-') {
        neg = name[i] == b'-';
        i += 1;
    }
    let st = i;
    let mut val: i64 = 0;
    let mut over = false;
    while i < name.len() && name[i].is_ascii_digit() {
        match val.checked_mul(10).and_then(|x| x.checked_add((name[i] - b'0') as i64)) {
            Some(x) => val = x,
            None => over = true,
        }
        i += 1;
    }
    if i == st || i != name.len() {
        return -1;
    }
    if over {
        val = i64::MAX;
    }
    if neg {
        val = if over { i64::MIN } else { -val };
    }
    if val < 0 || val.saturating_add(rtmin) > 127 {
        return -1;
    }
    val + offset
}

/// atoi do glibc: (int) strtol.
fn atoi(s: &[u8]) -> i32 {
    let mut i = 0;
    while i < s.len() && (s[i] == b' ' || (9..=13).contains(&s[i])) {
        i += 1;
    }
    let mut neg = false;
    if i < s.len() && (s[i] == b'+' || s[i] == b'-') {
        neg = s[i] == b'-';
        i += 1;
    }
    let mut v: i64 = 0;
    let mut over = false;
    while i < s.len() && s[i].is_ascii_digit() {
        match v.checked_mul(10).and_then(|x| x.checked_add((s[i] - b'0') as i64)) {
            Some(x) => v = x,
            None => over = true,
        }
        i += 1;
    }
    let l = if over {
        if neg {
            i64::MIN
        } else {
            i64::MAX
        }
    } else if neg {
        -v
    } else {
        v
    };
    l as i32
}

fn read_pidfile(path: &[u8], lock: bool) -> Option<i64> {
    let cs = CString::new(path).ok()?;
    unsafe {
        let fd = libc::open(cs.as_ptr(), libc::O_RDONLY | libc::O_NOCTTY | libc::O_NONBLOCK);
        if fd < 0 {
            return None;
        }
        let r = (|| {
            let mut sb: libc::stat = std::mem::zeroed();
            if libc::fstat(fd, &mut sb) != 0 || (sb.st_mode & libc::S_IFMT) != libc::S_IFREG || sb.st_size < 1 {
                return None;
            }
            if lock {
                let has_flock = libc::flock(fd, libc::LOCK_SH | libc::LOCK_NB) == -1
                    && *libc::__errno_location() == libc::EWOULDBLOCK;
                let has_fcntl = if has_flock {
                    true
                } else {
                    let mut f: libc::flock = std::mem::zeroed();
                    f.l_type = libc::F_RDLCK as i16;
                    f.l_whence = libc::SEEK_SET as i16;
                    let r = libc::fcntl(fd, libc::F_SETLK, &f) == -1;
                    let e = *libc::__errno_location();
                    r && (e == libc::EACCES || e == libc::EAGAIN)
                };
                if !has_flock && !has_fcntl {
                    return None;
                }
            }
            let mut buf = [0u8; 12];
            let n = libc::read(fd, buf.as_mut_ptr() as *mut libc::c_void, 11);
            if n < 1 {
                return None;
            }
            let mut endp: *mut libc::c_char = std::ptr::null_mut();
            let v = libc::strtoul(buf.as_ptr() as *const libc::c_char, &mut endp, 10);
            let pid = v as i32;
            let off = endp as usize - buf.as_ptr() as usize;
            if off == 0 || pid < 1 {
                return None;
            }
            let c = buf[off];
            if c != 0 && libc::isspace(c as i32) == 0 {
                return None;
            }
            Some(pid as i64)
        })();
        libc::close(fd);
        r
    }
}

struct Sel {
    pid: i64,
    s: Vec<u8>,
}

pub fn main(args: Vec<Vec<u8>>) -> i32 {
    let a0 = lossy(&args[0]);
    unsafe {
        PROG = a0.rsplit('/').next().unwrap_or(&a0).to_string();
    }
    proc::init_locale();

    let mut o = Opts { ns_flags: 0 };
    let mut criteria = 0;
    let (mut opt_long, mut opt_longlong, mut opt_negate, mut opt_threads) = (false, false, false, false);
    let (mut opt_count, mut opt_full, mut opt_case, mut opt_newest, mut opt_oldest) = (false, false, false, false, false);
    let (mut opt_exact, mut opt_lock, mut opt_handler, mut opt_anc) = (false, false, false, false);
    let mut opt_signal: i64 = libc::SIGTERM as i64;
    let mut opt_delim: Vec<u8> = b"\n".to_vec();
    let mut opt_older: i32 = 0;
    let mut opt_pidfile: Option<Vec<u8>> = None;
    let (mut ppid, mut pgrp, mut rgid, mut ruid, mut euid, mut sid) = (None, None, None, None, None, None);
    let mut term: Option<Vec<Vec<u8>>> = None;
    let mut cgroup: Option<Vec<Vec<u8>>> = None;
    let mut runstates: Option<Vec<u8>> = None;
    let mut ns_pid: i32 = 0;
    let mut ns_on = false;
    let mut nslist = false;

    let mut g = Getopt::new(&args, SHORTOPTS, &LONGOPTS);
    while let Some(ev) = g.next() {
        let (c, arg) = match ev {
            Ev::Err => usage(true),
            Ev::Opt(c, a) => (c, a),
        };
        let arg = arg.unwrap_or_default();
        match c {
            SIGNAL_OPTION => {
                let mut sig = signal_name_to_number(&arg);
                if sig == -1 {
                    if arg.first().map_or(false, |c| c.is_ascii_digit()) {
                        sig = atoi(&arg) as i64;
                    } else {
                        let _ = std::io::stdout().flush();
                        eprint!("Unknown signal \"{}\".", lossy(&arg));
                        usage(true);
                    }
                }
                opt_signal = sig;
            }
            0x46 /* F */ => {
                opt_pidfile = Some(arg);
                criteria += 1;
            }
            0x47 /* G */ => {
                rgid = Some(nums(&split_list(&arg, Conv::Gid, &mut o)));
                criteria += 1;
            }
            0x50 /* P */ => {
                ppid = Some(nums(&split_list(&arg, Conv::Num, &mut o)));
                criteria += 1;
            }
            0x55 /* U */ => {
                ruid = Some(nums(&split_list(&arg, Conv::Uid, &mut o)));
                criteria += 1;
            }
            0x63 /* c */ => opt_count = true,
            0x64 /* d */ => opt_delim = arg,
            0x66 /* f */ => opt_full = true,
            0x67 /* g */ => {
                pgrp = Some(nums(&split_list(&arg, Conv::Pgrp, &mut o)));
                criteria += 1;
            }
            0x69 /* i */ => opt_case = true,
            0x6c /* l */ => opt_long = true,
            0x61 /* a */ => opt_longlong = true,
            0x4c /* L */ => opt_lock = true,
            0x6e /* n */ => {
                if opt_oldest || opt_negate || opt_newest {
                    usage(true);
                }
                opt_newest = true;
                criteria += 1;
            }
            0x6f /* o */ => {
                if opt_oldest || opt_negate || opt_newest {
                    usage(true);
                }
                opt_oldest = true;
                criteria += 1;
            }
            0x4f /* O */ => {
                opt_older = atoi(&arg);
                criteria += 1;
            }
            0x73 /* s */ => {
                sid = Some(nums(&split_list(&arg, Conv::Sid, &mut o)));
                criteria += 1;
            }
            0x74 /* t */ => {
                term = Some(strs(&split_list(&arg, Conv::Str, &mut o)));
                criteria += 1;
            }
            0x75 /* u */ => {
                euid = Some(nums(&split_list(&arg, Conv::Uid, &mut o)));
                criteria += 1;
            }
            0x76 /* v */ => {
                if opt_oldest || opt_negate || opt_newest {
                    usage(true);
                }
                opt_negate = true;
            }
            0x77 /* w */ => opt_threads = true,
            0x78 /* x */ => opt_exact = true,
            0x72 /* r */ => {
                runstates = Some(arg);
                criteria += 1;
            }
            CGROUP_OPTION => {
                cgroup = Some(strs(&split_list(&arg, Conv::Str, &mut o)));
                criteria += 1;
            }
            NS_OPTION => {
                ns_pid = atoi(&arg);
                ns_on = true;
                criteria += 1;
            }
            NSLIST_OPTION => {
                split_list(&arg, Conv::Ns, &mut o);
                nslist = true;
            }
            0x41 /* A */ => opt_anc = true,
            0x48 /* H */ => opt_handler = true,
            0x68 /* h */ => usage(false),
            0x56 /* V */ => {
                println!("{} from procps-ng 4.0.4 (nula-procps {})", prog(), env!("CARGO_PKG_VERSION"));
                crate::close_stdout();
                std::process::exit(0);
            }
            0x65 | 0x71 => {} // --echo/--queue: aceitos e ignorados pelo pgrep, como no C
            _ => usage(true),
        }
    }
    let _ = nslist;

    if opt_lock && opt_pidfile.is_none() {
        xerrx(EXIT_USAGE, &format!("-L without -F makes no sense\nTry `{} --help' for more information.", prog()));
    }
    let mut pidlist: Option<Vec<i64>> = None;
    if let Some(pf) = &opt_pidfile {
        match read_pidfile(pf, opt_lock) {
            Some(p) => pidlist = Some(vec![p]),
            None => xerrx(EXIT_FAILURE, &format!("pidfile not valid\nTry `{} --help' for more information.", prog())),
        }
    }
    let pattern: Option<Vec<u8>> = match g.positional.len() {
        1 => Some(g.positional[0].clone()),
        0 => {
            if criteria == 0 {
                xerrx(EXIT_USAGE, &format!("no matching criteria specified\nTry `{} --help' for more information.", prog()));
            }
            None
        }
        _ => xerrx(EXIT_USAGE, &format!("only one pattern can be provided\nTry `{} --help' for more information.", prog())),
    };
    if ns_on && !nslist {
        o.ns_flags = !0;
    }

    // regex POSIX estendida do libc
    let mut preg: libc::regex_t = unsafe { std::mem::zeroed() };
    if let Some(p) = &pattern {
        let mut re = Vec::new();
        if opt_exact {
            re.extend_from_slice(b"^(");
            re.extend_from_slice(p);
            re.extend_from_slice(b")$");
        } else {
            re.extend_from_slice(p);
        }
        let end = re.iter().position(|&c| c == 0).unwrap_or(re.len());
        re.truncate(end);
        let cre = CString::new(re).unwrap();
        let flags = libc::REG_EXTENDED | libc::REG_NOSUB | if opt_case { libc::REG_ICASE } else { 0 };
        let e = unsafe { libc::regcomp(&mut preg, cre.as_ptr(), flags) };
        if e != 0 {
            let mut buf = [0u8; 256];
            unsafe { libc::regerror(e, &preg, buf.as_mut_ptr() as *mut libc::c_char, buf.len()) };
            let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
            xerrx(EXIT_USAGE, &format!("regex error: {}", lossy(&buf[..n])));
        }
    }

    let myself = unsafe { libc::getpid() } as i32;
    // -A: ancestrais (pai, avô, ... até o init)
    let mut ancestors: Vec<i32> = Vec::new();
    if opt_anc {
        let mut p = unsafe { libc::getppid() } as i32;
        while p > 0 && !ancestors.contains(&p) {
            ancestors.push(p);
            match proc::ppid_of(p) {
                Some(pp) => p = pp,
                None => break,
            }
        }
    }
    if ns_on && ns_pid < 0 {
        let _ = std::io::stdout().flush();
        eprintln!("{}: Error reading reference namespace information\n", prog());
        std::process::exit(3);
    }
    let ns_ref = if ns_on && ns_pid > 0 { proc::ns_read(ns_pid) } else { [0u64; 8] };
    let hz = proc::hertz() as f64;
    let boot = if opt_older != 0 { proc::uptime_secs() } else { 0.0 };
    let mut ttys = TtyNames::new();

    let mut saved_start: u64 = if opt_newest { 0 } else { u64::MAX };
    let mut saved_pid: i64 = if opt_oldest { i32::MAX as i64 } else { 0 };
    let mut list: Vec<Sel> = Vec::new();
    let want_str = opt_long || opt_longlong;

    let mut pids: Vec<i32> = Vec::new();
    if let Ok(rd) = std::fs::read_dir("/proc") {
        for e in rd.flatten() {
            let n = e.file_name();
            let b = std::os::unix::ffi::OsStrExt::as_bytes(n.as_os_str());
            if !b.is_empty() && b.iter().all(|c| c.is_ascii_digit()) {
                if let Ok(p) = std::str::from_utf8(b).unwrap().parse::<i32>() {
                    pids.push(p);
                }
            }
        }
    }

    let mut visit = |t: Task, list: &mut Vec<Sel>| {
        let tpid = t.pid;
        if tpid == myself || ancestors.contains(&tpid) {
            return;
        }
        let tp = tpid as i64;
        let mut m = true;
        if opt_newest && t.start < saved_start {
            m = false;
        } else if opt_oldest && t.start > saved_start {
            m = false;
        } else if ppid.as_ref().map_or(false, |l: &Vec<i64>| !l.contains(&(t.ppid as i64))) {
            m = false;
        } else if pidlist.as_ref().map_or(false, |l| !l.contains(&(t.tgid as i64))) {
            m = false;
        } else if pgrp.as_ref().map_or(false, |l: &Vec<i64>| !l.contains(&(t.pgrp as i64))) {
            m = false;
        } else if euid.as_ref().map_or(false, |l: &Vec<i64>| !l.contains(&(t.euid as i64))) {
            m = false;
        } else if ruid.as_ref().map_or(false, |l: &Vec<i64>| !l.contains(&(t.ruid as i64))) {
            m = false;
        } else if rgid.as_ref().map_or(false, |l: &Vec<i64>| !l.contains(&(t.rgid as i64))) {
            m = false;
        } else if sid.as_ref().map_or(false, |l: &Vec<i64>| !l.contains(&(t.session as i64))) {
            m = false;
        } else if ns_on && {
            // --ns 0 não casa com nada (como no C)
            ns_pid == 0 || {
                let n = proc::ns_read(tpid);
                (0..8).any(|i| o.ns_flags & (1 << i) != 0 && n[i] != ns_ref[i])
            }
        } {
            m = false;
        } else if opt_older != 0 && {
            let st = t.start as f64 / hz;
            let el = if boot >= st { boot - st } else { 0.0 };
            (el as i32) < opt_older
        } {
            m = false;
        } else if let Some(tl) = &term {
            let name = ttys.dev_to_tty(t.tty as u32, tpid);
            m = tl.iter().any(|x| *x == name);
        } else if runstates.as_ref().map_or(false, |r| !r.contains(&t.state)) {
            m = false;
        } else if cgroup.as_ref().map_or(false, |l| {
            let cg = t.cgroups();
            !l.iter().any(|want| {
                cg.iter().take_while(|v| !v.is_empty()).any(|v| v.starts_with(b"0::") && &v[3..] == want.as_slice())
            })
        }) {
            m = false;
        }

        let mut cmdline: Option<Vec<u8>> = None;
        if m {
            if let Some(_p) = &pattern {
                let s = if opt_full {
                    cmdline.get_or_insert_with(|| t.cmdline()).clone()
                } else {
                    t.cmd.clone()
                };
                let end = s.iter().position(|&c| c == 0).unwrap_or(s.len());
                let cs = CString::new(&s[..end]).unwrap();
                if unsafe { libc::regexec(&preg, cs.as_ptr(), 0, std::ptr::null_mut(), 0) } != 0 {
                    m = false;
                }
            }
        }
        if m != opt_negate {
            if opt_handler {
                let mask = u64::from_str_radix(std::str::from_utf8(&t.sigcatch).unwrap_or("0"), 16).unwrap_or(0);
                let bit = opt_signal - 1;
                if !(0..64).contains(&bit) || mask & (1u64 << bit) == 0 {
                    return;
                }
            }
            if opt_newest {
                if saved_start == t.start && saved_pid > tp {
                    return;
                }
                saved_start = t.start;
                saved_pid = tp;
                list.clear();
            }
            if opt_oldest {
                if saved_start == t.start && saved_pid < tp {
                    return;
                }
                saved_start = t.start;
                saved_pid = tp;
                list.clear();
            }
            let s = if want_str {
                if opt_longlong {
                    cmdline.unwrap_or_else(|| t.cmdline())
                } else {
                    t.cmd.clone()
                }
            } else {
                Vec::new()
            };
            list.push(Sel { pid: tp, s });
        }
    };

    for p in pids {
        if opt_threads {
            let tdir = format!("/proc/{}/task", p);
            let Ok(rd) = std::fs::read_dir(&tdir) else { continue };
            let mut tids: Vec<i32> = rd
                .flatten()
                .filter_map(|e| e.file_name().to_str().and_then(|s| s.parse::<i32>().ok()))
                .collect();
            let _ = &mut tids;
            for tid in tids {
                if let Some(t) = Task::read(format!("/proc/{}/task/{}", p, tid).into_bytes(), tid, p) {
                    visit(t, &mut list);
                }
            }
        } else if let Some(t) = Task::read(format!("/proc/{}", p).into_bytes(), p, p) {
            visit(t, &mut list);
        }
    }

    let num = list.len();
    let out = std::io::stdout();
    let mut w = std::io::BufWriter::with_capacity(64 * 1024, out.lock());
    if opt_count {
        let _ = writeln!(w, "{}", num);
    } else {
        for (i, e) in list.iter().enumerate() {
            let d: &[u8] = if i + 1 == num { b"\n" } else { &opt_delim };
            let _ = write!(w, "{}", e.pid);
            if want_str {
                let _ = w.write_all(b" ");
                let _ = w.write_all(&e.s);
            }
            let _ = w.write_all(d);
        }
    }
    let _ = w.flush();
    drop(w);
    if num == 0 {
        if let Some(p) = &pattern {
            if !opt_full && p.len() > 15 && !p.iter().any(|&c| c == b'|' || c == b'[') {
                xwarnx(&format!(
                    "pattern that searches for process name longer than 15 characters will result in zero matches\nTry `{} -f' option to match against the complete command line.",
                    prog()
                ));
            }
        }
    }
    crate::close_stdout();
    if num == 0 {
        1
    } else {
        0
    }
}
