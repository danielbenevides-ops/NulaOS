//! pgrep, pkill e pidwait compatíveis com os do procps-ng 4.0.6 (a versão do Void).
//! Tradução do src/pgrep.c: as mesmas opções, mensagens, ordem dos testes e códigos de saída.
//! A saída vai pelo stdio da libc (cio), como no C.

use crate::cio;
use crate::getopt::{Ev, Getopt, Has, LongOpt};
use crate::proc::{self, Task, TtyNames};

const EXIT_USAGE: i32 = 2;
const EXIT_FAILURE: i32 = 1;
const EXIT_FATAL: i32 = 3;

const SIGNAL_OPTION: i32 = 256;
const NS_OPTION: i32 = 257;
const NSLIST_OPTION: i32 = 258;
const CGROUP_OPTION: i32 = 259;
const ENV_OPTION: i32 = 260;
const QUIET_OPTION: i32 = 261;

const LONGOPTS: [LongOpt; 37] = [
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
    LongOpt { name: "pid", has: Has::Req, val: b'p' as i32 },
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
    LongOpt { name: "quiet", has: Has::No, val: QUIET_OPTION },
    LongOpt { name: "runstates", has: Has::Req, val: b'r' as i32 },
    LongOpt { name: "env", has: Has::Req, val: ENV_OPTION },
    LongOpt { name: "shell-quote", has: Has::No, val: b'Q' as i32 },
    LongOpt { name: "mrelease", has: Has::No, val: b'm' as i32 },
    LongOpt { name: "help", has: Has::No, val: b'h' as i32 },
    LongOpt { name: "version", has: Has::No, val: b'V' as i32 },
];

#[derive(Clone, Copy, PartialEq)]
enum Modo {
    Pgrep,
    Pkill,
    Pidwait,
}

static mut MODO: Modo = Modo::Pgrep;

fn modo() -> Modo {
    unsafe { MODO }
}

/// usage(opt): com '?' vai pro stderr e sai com 2; com 'h' (ou o -i repetido) vai pro stdout e sai com 0.
fn usage(opt: i32) -> ! {
    let err = opt == b'?' as i32;
    let parte: &str = match modo() {
        Modo::Pgrep => concat!(
            " -d, --delimiter <string>  specify output delimiter\n",
            " -l, --list-name           list PID and process name\n",
            " -a, --list-full           list PID and full command line\n",
            "     --quiet               suppress all normal output\n",
            " -v, --inverse             negates the matching\n",
            " -w, --lightweight         list all TID\n"
        ),
        Modo::Pkill => concat!(
            " -<sig>                    signal to send (either number or name)\n",
            " -H, --require-handler     match only if signal handler is present\n",
            " -q, --queue <value>       integer value to be sent with the signal\n",
            " -e, --echo                display what is killed\n",
            " -m, --mrelease            release process memory immediately after kill\n"
        ),
        Modo::Pidwait => " -e, --echo                display PIDs before waiting\n",
    };
    let prog = String::from_utf8_lossy(cio::prog()).into_owned();
    let t = include_str!("pgrep.help").replace("%PROG%", &prog).replace("%MODE%", parte);
    if err {
        cio::err(t.as_bytes());
        cio::exit(EXIT_USAGE);
    }
    cio::fputs(t.as_bytes());
    cio::exit(0);
}

/// errx com o "Try `prog --help'..." no fim, como várias mensagens do pgrep.c.
fn errx_try(rc: i32, msg: &str) -> ! {
    let prog = String::from_utf8_lossy(cio::prog()).into_owned();
    cio::errx(rc, format!("{}\nTry `{} --help' for more information.", msg, prog).as_bytes());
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

enum El {
    Num(i64),
    Str(Vec<u8>),
}

fn aviso(fmt: &str, name: &[u8]) {
    let mut m = fmt.as_bytes().to_vec();
    m.extend_from_slice(name);
    cio::warnx(&m);
}

fn convert(c: Conv, name: &[u8], ns_flags: &mut u32) -> Option<El> {
    match c {
        Conv::Uid | Conv::Gid => {
            if let Some(v) = strict_atol(name) {
                return Some(El::Num(v));
            }
            let cs = cio::cstr(name);
            unsafe {
                if matches!(c, Conv::Uid) {
                    let p = libc::getpwnam(cs.as_ptr());
                    if p.is_null() {
                        aviso("invalid user name: ", name);
                        return None;
                    }
                    Some(El::Num((*p).pw_uid as i64))
                } else {
                    let g = libc::getgrnam(cs.as_ptr());
                    if g.is_null() {
                        aviso("invalid group name: ", name);
                        return None;
                    }
                    Some(El::Num((*g).gr_gid as i64))
                }
            }
        }
        Conv::Pgrp => {
            let Some(v) = strict_atol(name) else {
                aviso("invalid process group: ", name);
                return None;
            };
            Some(El::Num(if v == 0 { (unsafe { libc::getpgrp() }) as i64 } else { v }))
        }
        Conv::Sid => {
            let Some(v) = strict_atol(name) else {
                aviso("invalid session id: ", name);
                return None;
            };
            Some(El::Num(if v == 0 { (unsafe { libc::getsid(0) }) as i64 } else { v }))
        }
        Conv::Num => {
            let Some(v) = strict_atol(name) else {
                aviso("not a number: ", name);
                return None;
            };
            Some(El::Num(v))
        }
        Conv::Str => Some(El::Str(name.to_vec())),
        Conv::Ns => {
            // como no C: cada nome zera as marcas, então só o último da lista vale
            *ns_flags = 0;
            let id = proc::NS_NAMES.iter().position(|n| n.as_bytes() == name)?;
            *ns_flags |= 1 << id;
            Some(El::Str(name.to_vec()))
        }
    }
}

/// split_list do pgrep.c: string vazia -> usage('?'); erro de conversão -> sai com 2.
fn split_list(s: &[u8], c: Conv, ns_flags: &mut u32) -> Vec<El> {
    if s.is_empty() {
        usage(b'?' as i32);
    }
    let mut v = Vec::new();
    for part in s.split(|&b| b == b',') {
        match convert(c, part, ns_flags) {
            Some(e) => v.push(e),
            None => cio::exit(EXIT_USAGE),
        }
    }
    v
}

fn nums(v: Vec<El>) -> Vec<i64> {
    v.into_iter().filter_map(|e| if let El::Num(n) = e { Some(n) } else { None }).collect()
}
fn strs(v: Vec<El>) -> Vec<Vec<u8>> {
    v.into_iter().filter_map(|e| if let El::Str(s) = e { Some(s) } else { None }).collect()
}

/// strtol(s, &end, 10) da libc: (valor, bytes consumidos, estourou?).
fn strtol(s: &[u8]) -> (i64, usize, bool) {
    let c = cio::cstr(s);
    let mut end: *mut libc::c_char = std::ptr::null_mut();
    cio::set_errno(0);
    let v = unsafe { libc::strtol(c.as_ptr(), &mut end, 10) };
    let over = cio::errno() != 0;
    (v as i64, end as usize - c.as_ptr() as usize, over)
}

/// signal_name_to_number do procps-ng 4.0.6 (local/signals.c, reescrito no 4.0.5): número de
/// 0 a INT_MAX, nome com ou sem "SIG", RTMIN, RTMIN+n, RTMAX, RTMAX-n.
pub fn signal_name_to_number(name0: &[u8]) -> i64 {
    const SIGTAB: [(&str, i64); 34] = [
        ("HUP", 1), ("INT", 2), ("QUIT", 3), ("ILL", 4), ("TRAP", 5), ("ABRT", 6), ("IOT", 6),
        ("BUS", 7), ("FPE", 8), ("KILL", 9), ("USR1", 10), ("SEGV", 11), ("USR2", 12),
        ("PIPE", 13), ("ALRM", 14), ("TERM", 15), ("STKFLT", 16), ("CHLD", 17), ("CLD", 17),
        ("CONT", 18), ("STOP", 19), ("TSTP", 20), ("TTIN", 21), ("TTOU", 22), ("URG", 23),
        ("XCPU", 24), ("XFSZ", 25), ("VTALRM", 26), ("PROF", 27), ("WINCH", 28), ("POLL", 29),
        ("IO", 29), ("PWR", 30), ("SYS", 31),
    ];
    let rtmin = libc::SIGRTMIN() as i64;
    let rtmax = libc::SIGRTMAX() as i64;
    let (n, used, over) = strtol(name0);
    if used != 0 {
        let fim = name0.get(used).map_or(false, |&c| c != 0);
        if fim || over || n < 0 || n > i32::MAX as i64 {
            return -1;
        }
        return n;
    }
    let mut name = name0;
    if name.len() >= 3 && name[..3].eq_ignore_ascii_case(b"SIG") {
        name = &name[3..];
    }
    let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    let name = &name[..end];
    for (n, v) in SIGTAB.iter() {
        if name.eq_ignore_ascii_case(n.as_bytes()) {
            return *v;
        }
    }
    let add;
    if name.len() >= 5 && name[..5].eq_ignore_ascii_case(b"RTMIN") {
        match name.get(5) {
            None => return rtmin,
            Some(b'+') => add = true,
            _ => return -1,
        }
    } else if name.len() >= 5 && name[..5].eq_ignore_ascii_case(b"RTMAX") {
        match name.get(5) {
            None => return rtmax,
            Some(b'-') => add = false,
            _ => return -1,
        }
    } else {
        return -1;
    }
    let r = &name[6..];
    if !r.first().map_or(false, |c| c.is_ascii_digit()) {
        return -1;
    }
    let (n, used, over) = strtol(r);
    if used < r.len() || over || n > rtmax - rtmin {
        return -1;
    }
    if add {
        rtmin + n
    } else {
        rtmax - n
    }
}

/// atoi da glibc: (int) strtol.
fn atoi(s: &[u8]) -> i32 {
    strtol(s).0 as i32
}

/// read_pidfile do 4.0.6: "-" é o stdin; fopen, checagem de trava, fgets de 256 bytes e strtol.
fn read_pidfile(path: &[u8], lock: bool) -> Option<i64> {
    unsafe {
        let fp = if path == b"-" {
            libc::fdopen(0, b"r\0".as_ptr() as *const libc::c_char)
        } else {
            let c = cio::cstr(path);
            let f = libc::fopen(c.as_ptr(), b"r\0".as_ptr() as *const libc::c_char);
            if f.is_null() {
                let e = cio::errno();
                cio::warn(b"Unable to open pidfile", e);
                cio::exit(EXIT_FAILURE);
            }
            f
        };
        if fp.is_null() {
            return None;
        }
        if lock {
            let fd = libc::fileno(fp);
            let has_flock = || libc::flock(fd, libc::LOCK_SH | libc::LOCK_NB) == -1 && cio::errno() == libc::EWOULDBLOCK;
            let has_fcntl = || {
                let mut f: libc::flock = std::mem::zeroed();
                f.l_type = libc::F_RDLCK as i16;
                f.l_whence = libc::SEEK_SET as i16;
                libc::fcntl(fd, libc::F_SETLK, &f) == -1 && {
                    let e = cio::errno();
                    e == libc::EACCES || e == libc::EAGAIN
                }
            };
            if fd < 0 || (!has_flock() && !has_fcntl()) {
                let e = cio::errno();
                libc::fclose(fp);
                cio::warn(b"Locking check for pidfile failed", e);
                cio::exit(EXIT_FAILURE);
            }
        }
        let mut buf = [0u8; 256];
        if !libc::fgets(buf.as_mut_ptr() as *mut libc::c_char, 256, fp).is_null() {
            let mut end: *mut libc::c_char = std::ptr::null_mut();
            cio::set_errno(0);
            let pid = libc::strtol(buf.as_ptr() as *const libc::c_char, &mut end, 10);
            let e = cio::errno();
            let off = end as usize - buf.as_ptr() as usize;
            if e == 0 && off != 0 {
                let c = buf[off];
                if c == 0 || libc::isspace(c as i32) != 0 {
                    return Some(pid as i64);
                }
            }
        }
        None
    }
}

fn is_token_safe(t: &[u8]) -> bool {
    !t.is_empty()
        && t.iter().all(|&c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'@' | b'%' | b'+' | b':' | b',' | b'.' | b'/' | b'-'))
}

/// shell_quote_vector: palavra segura fica como está; as outras vão entre aspas simples.
fn shell_quote(v: &[&[u8]]) -> Vec<u8> {
    let mut r = Vec::new();
    for (i, t) in v.iter().enumerate() {
        let t = &t[..t.iter().position(|&c| c == 0).unwrap_or(t.len())];
        if i > 0 {
            r.push(b' ');
        }
        if is_token_safe(t) {
            r.extend_from_slice(t);
        } else {
            r.push(b'\'');
            for &c in t {
                if c == b'\'' {
                    r.extend_from_slice(b"'\\''");
                } else {
                    r.push(c);
                }
            }
            r.push(b'\'');
        }
    }
    r
}

fn is_long_match(p: &Option<Vec<u8>>) -> bool {
    match p {
        Some(s) => s.len() > 15 && !s.iter().any(|&c| c == b'|' || c == b'['),
        None => false,
    }
}

/// Ancestrais: pai, avô, ... (o C também guarda o 0, pai do init).
fn our_ancestors() -> Vec<i64> {
    let mut v = Vec::new();
    let mut p = unsafe { libc::getpid() };
    while let Some(pp) = proc::ppid_of(p) {
        v.push(pp as i64);
        if v.len() > 100000 {
            break;
        }
        p = pp;
    }
    v
}

/// boot_tics da libproc2 (CLOCK_BOOTTIME em tiques), base do -O/--older.
fn boot_tics(hz: f64) -> u64 {
    let mut ts: libc::timespec = unsafe { std::mem::zeroed() };
    if unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut ts) } <= 0 {
        ((ts.tv_sec as f64 + ts.tv_nsec as f64 * 1.0e-9) * hz) as u64
    } else {
        0
    }
}

struct Sel {
    pid: i64,
    s: Vec<u8>,
}

/// Tamanho dos buffers de linha de comando do C (sysconf(_SC_ARG_MAX) entre 4 KiB e 128 KiB).
fn cmdlen() -> usize {
    let v = unsafe { libc::sysconf(libc::_SC_ARG_MAX) } as usize;
    v.clamp(4096, 128 * 1024)
}

/// strncpy(dst, src, n) + dst[n] = 0: corta no NUL e em n bytes.
fn trunc(mut v: Vec<u8>, n: usize) -> Vec<u8> {
    let end = v.iter().position(|&c| c == 0).unwrap_or(v.len()).min(n);
    v.truncate(end);
    v
}

pub fn main(mut args: Vec<Vec<u8>>) -> i32 {
    cio::init(&args[0]);
    cio::short_name_everywhere();
    proc::init_locale();
    unsafe { proc::V6 = true };
    let short = cio::prog().to_vec();
    // o C faz program_invocation_name = program_invocation_short_name (vale pras mensagens do getopt)
    args[0] = short.clone();
    let m = if short == b"pidwait" || short == b"lt-pidwait" {
        Modo::Pidwait
    } else if short == b"pkill" || short == b"lt-pkill" {
        Modo::Pkill
    } else {
        Modo::Pgrep
    };
    unsafe { MODO = m };
    // o C abre o epoll antes de tudo nos três modos (só o pidwait usa). Fazemos igual: com o
    // stdout fechado (`pgrep x >&-`) o epoll fica com o fd 1 e a escrita dá EINVAL, como no C.
    let epollfd = unsafe { libc::epoll_create(1) };

    let mut opt_signal: i64 = libc::SIGTERM as i64;
    let mut shortopts: Vec<u8> = Vec::new();
    match m {
        Modo::Pidwait => shortopts.extend_from_slice(b"e"),
        Modo::Pkill => {
            // signal_option: o primeiro "-SINAL" sai do argv antes do getopt
            for i in 1..args.len() {
                if args[i].first() == Some(&b'-') {
                    let s = signal_name_to_number(&args[i][1..]);
                    if s > -1 {
                        args.remove(i);
                        opt_signal = s;
                        break;
                    }
                }
            }
            shortopts.extend_from_slice(b"eq:mQ");
        }
        Modo::Pgrep => shortopts.extend_from_slice(b"lad:vwQ"),
    }
    shortopts.extend_from_slice(b"LF:cfinoxp:P:O:AHg:s:u:U:G:t:r:?Vh");

    let mut ns_flags: u32 = 0x3f;
    let mut criteria = 0;
    let (mut opt_long, mut opt_longlong, mut opt_negate, mut opt_threads) = (false, false, false, false);
    let (mut opt_count, mut opt_full, mut opt_case, mut opt_newest, mut opt_oldest) = (false, false, false, false, false);
    let (mut opt_exact, mut opt_lock, mut require_handler, mut opt_echo) = (false, false, false, false);
    let (mut opt_quiet, mut opt_shell_quote, mut opt_mrelease, mut use_sigqueue) = (false, false, false, false);
    let mut sigval: i32 = 0;
    let mut opt_delim: Vec<u8> = b"\n".to_vec();
    let mut opt_older: i32 = 0;
    let mut opt_pidfile: Option<Vec<u8>> = None;
    let (mut ppid, mut pgrp, mut rgid, mut ruid, mut euid, mut sid, mut opt_pid) = (None, None, None, None, None, None, None);
    let mut term: Option<Vec<Vec<u8>>> = None;
    let mut cgroup: Option<Vec<Vec<u8>>> = None;
    let mut env: Option<Vec<Vec<u8>>> = None;
    let mut runstates: Option<Vec<u8>> = None;
    let mut ancestors: Option<Vec<i64>> = None;
    let mut ns_pid: i32 = 0;

    let mut g = Getopt::new(&args, &shortopts, &LONGOPTS);
    while let Some(ev) = g.next() {
        let (c, arg) = match ev {
            Ev::Err => usage(b'?' as i32),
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
                        let mut t = b"Unknown signal \"".to_vec();
                        t.extend_from_slice(&arg);
                        t.extend_from_slice(b"\".");
                        cio::err(&t);
                        usage(b'?' as i32);
                    }
                }
                opt_signal = sig as i32 as i64;
            }
            0x65 /* e */ => opt_echo = true,
            0x46 /* F */ => {
                opt_pidfile = Some(arg);
                criteria += 1;
            }
            0x47 /* G */ => {
                rgid = Some(nums(split_list(&arg, Conv::Gid, &mut ns_flags)));
                criteria += 1;
            }
            0x4c /* L */ => opt_lock = true,
            0x56 /* V */ => {
                cio::pf(b"%s from procps-ng 4.0.6 (nula-procps %s)\n\0", &[&short, env!("CARGO_PKG_VERSION").as_bytes()]);
                cio::exit(0);
            }
            0x63 /* c */ => opt_count = true,
            0x64 /* d */ => opt_delim = arg,
            0x66 /* f */ => opt_full = true,
            0x67 /* g */ => {
                pgrp = Some(nums(split_list(&arg, Conv::Pgrp, &mut ns_flags)));
                criteria += 1;
            }
            0x69 /* i */ => {
                if opt_case {
                    usage(c);
                }
                opt_case = true;
            }
            0x6c /* l */ => opt_long = true,
            0x61 /* a */ => opt_longlong = true,
            0x41 /* A */ => ancestors = Some(our_ancestors()),
            0x6e /* n */ => {
                if opt_oldest || opt_negate || opt_newest {
                    usage(b'?' as i32);
                }
                opt_newest = true;
                criteria += 1;
            }
            0x6f /* o */ => {
                if opt_oldest || opt_negate || opt_newest {
                    usage(b'?' as i32);
                }
                opt_oldest = true;
                criteria += 1;
            }
            0x4f /* O */ => {
                opt_older = atoi(&arg);
                criteria += 1;
            }
            0x73 /* s */ => {
                sid = Some(nums(split_list(&arg, Conv::Sid, &mut ns_flags)));
                criteria += 1;
            }
            0x74 /* t */ => {
                term = Some(strs(split_list(&arg, Conv::Str, &mut ns_flags)));
                criteria += 1;
            }
            0x75 /* u */ => {
                euid = Some(nums(split_list(&arg, Conv::Uid, &mut ns_flags)));
                criteria += 1;
            }
            0x76 /* v */ => {
                if opt_oldest || opt_negate || opt_newest {
                    usage(b'?' as i32);
                }
                opt_negate = true;
            }
            0x77 /* w */ => opt_threads = true,
            0x78 /* x */ => opt_exact = true,
            NS_OPTION => {
                // no C o "case 'r':" fica dentro do if: --ns 0 vira -r 0
                ns_pid = atoi(&arg);
                if ns_pid == 0 {
                    runstates = Some(arg);
                }
                criteria += 1;
            }
            0x72 /* r */ => {
                runstates = Some(arg);
                criteria += 1;
            }
            NSLIST_OPTION => {
                split_list(&arg, Conv::Ns, &mut ns_flags);
            }
            0x71 /* q */ => {
                sigval = atoi(&arg);
                use_sigqueue = true;
            }
            CGROUP_OPTION => {
                cgroup = Some(strs(split_list(&arg, Conv::Str, &mut ns_flags)));
                criteria += 1;
            }
            ENV_OPTION => {
                env = Some(strs(split_list(&arg, Conv::Str, &mut ns_flags)));
                criteria += 1;
            }
            QUIET_OPTION => opt_quiet = true,
            0x48 /* H */ => {
                require_handler = true;
                criteria += 1;
            }
            0x70 /* p */ => {
                opt_pid = Some(nums(split_list(&arg, Conv::Num, &mut ns_flags)));
                criteria += 1;
            }
            0x50 /* P */ => {
                ppid = Some(nums(split_list(&arg, Conv::Num, &mut ns_flags)));
                criteria += 1;
            }
            0x55 /* U */ => {
                ruid = Some(nums(split_list(&arg, Conv::Uid, &mut ns_flags)));
                criteria += 1;
            }
            0x6d /* m */ => opt_mrelease = true,
            0x51 /* Q */ => opt_shell_quote = true,
            0x68 /* h */ => usage(c),
            _ => usage(b'?' as i32),
        }
    }

    if opt_lock && opt_pidfile.is_none() {
        errx_try(EXIT_USAGE, "-L without -F makes no sense");
    }
    if let Some(pf) = &opt_pidfile {
        if opt_pid.is_some() {
            errx_try(EXIT_FAILURE, "Cannot use pidfile and pid option together");
        }
        match read_pidfile(pf, opt_lock) {
            Some(p) => opt_pid = Some(vec![p]),
            None => errx_try(EXIT_FAILURE, "pidfile not valid"),
        }
    }
    if opt_quiet {
        if opt_longlong {
            errx_try(EXIT_USAGE, "Cannot use --quiet and -a,--list-full options together");
        }
        if opt_long {
            errx_try(EXIT_USAGE, "Cannot use --quiet and -l,--list-name options together");
        }
    }
    let pattern: Option<Vec<u8>> = match g.positional.len() {
        1 => Some(g.positional[0].clone()),
        0 => {
            if criteria == 0 {
                errx_try(EXIT_USAGE, "no matching criteria specified");
            }
            None
        }
        _ => errx_try(EXIT_USAGE, "only one pattern can be provided"),
    };

    // ---- select_procs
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
        let cre = cio::cstr(&re);
        let flags = libc::REG_EXTENDED | libc::REG_NOSUB | if opt_case { libc::REG_ICASE } else { 0 };
        let e = unsafe { libc::regcomp(&mut preg, cre.as_ptr(), flags) };
        if e != 0 {
            let mut buf = [0u8; 256];
            unsafe { libc::regerror(e, &preg, buf.as_mut_ptr() as *mut libc::c_char, buf.len()) };
            let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
            let mut msg = b"regex error: ".to_vec();
            msg.extend_from_slice(&buf[..n]);
            cio::errx(EXIT_USAGE, &msg);
        }
    }

    let myself = unsafe { libc::getpid() } as i64;
    let ns_ref = if ns_pid != 0 {
        if ns_pid < 1 {
            cio::errx(EXIT_FATAL, b"Error reading reference namespace information\n");
        }
        proc::ns_read(ns_pid)
    } else {
        [0u64; 8]
    };
    let hz = proc::hertz() as f64;
    let boot = if opt_older != 0 { boot_tics(hz) } else { 0 };
    let hide_kernel = std::env::var_os("LIBPROC_HIDE_KERNEL").is_some();
    let mut ttys = TtyNames::new();
    let clen = cmdlen();

    let mut saved_start: u64 = if opt_newest { 0 } else { u64::MAX };
    let mut saved_pid: i64 = if opt_oldest { i32::MAX as i64 } else { 0 };
    let mut list: Vec<Sel> = Vec::new();
    let keep_str = opt_long || opt_longlong || opt_echo || opt_shell_quote;
    // cmdoutput do C: só é reescrito em certas condições; o pkill --echo mostra o que sobrou nele
    let mut cmdoutput: Vec<u8> = Vec::new();

    let mut pids: Vec<i32> = Vec::new();
    if let Ok(rd) = std::fs::read_dir("/proc") {
        for e in rd.flatten() {
            let n = e.file_name();
            let b = std::os::unix::ffi::OsStrExt::as_bytes(n.as_os_str());
            if !b.is_empty() && b[0].is_ascii_digit() {
                if let Ok(p) = std::str::from_utf8(b).unwrap_or("x").parse::<i32>() {
                    pids.push(p);
                }
            }
        }
    }

    let mut visit = |t: Task, list: &mut Vec<Sel>| {
        if hide_kernel && (t.ppid == 2 || t.pid == 2) {
            return;
        }
        let tp = t.pid as i64;
        if tp == myself {
            return;
        }
        if ancestors.as_ref().map_or(false, |a| a.contains(&tp)) {
            return;
        }
        let fora = |l: &Option<Vec<i64>>, v: i64| l.as_ref().map_or(false, |l| !l.contains(&v));
        let mut matched = true;
        if opt_newest && t.start < saved_start {
            matched = false;
        } else if opt_oldest && t.start > saved_start {
            matched = false;
        } else if fora(&ppid, t.ppid as i64) {
            matched = false;
        } else if fora(&opt_pid, t.tgid as i64) {
            matched = false;
        } else if fora(&pgrp, t.pgrp as i64) {
            matched = false;
        } else if fora(&euid, t.euid as i64) {
            matched = false;
        } else if fora(&ruid, t.ruid as i64) {
            matched = false;
        } else if fora(&rgid, t.rgid as i64) {
            matched = false;
        } else if fora(&sid, t.session as i64) {
            matched = false;
        } else if ns_pid != 0 && {
            let n = proc::ns_read(t.pid);
            (0..8).any(|i| ns_flags & (1 << i) != 0 && n[i] != ns_ref[i])
        } {
            matched = false;
        } else if opt_older != 0 && {
            let d = boot as f64 - t.start as f64;
            let el = if d > 0.0 { d / hz } else { 0.0 };
            (el as i32) < opt_older
        } {
            matched = false;
        } else if term.as_ref().map_or(false, |tl| {
            let name = ttys.dev_to_tty(t.tty as u32, t.pid);
            !tl.iter().any(|x| *x == name)
        }) {
            matched = false;
        } else if runstates.as_ref().map_or(false, |r| !r.contains(&t.state)) {
            matched = false;
        } else if cgroup.as_ref().map_or(false, |l| {
            let cg = t.strvec(b"cgroup");
            !l.iter().any(|want| cg.iter().take_while(|v| !v.is_empty()).any(|v| v.starts_with(b"0::") && &v[3..] == want.as_slice()))
        }) {
            matched = false;
        } else if env.as_ref().map_or(false, |l| {
            let ev = t.strvec(b"environ");
            !l.iter().any(|want| {
                ev.iter().take_while(|v| !v.is_empty()).any(|v| if want.contains(&b'=') { v == want } else { v.starts_with(want) })
            })
        }) {
            matched = false;
        } else if require_handler && {
            let mask = u64::from_str_radix(std::str::from_utf8(&t.sigcatch).unwrap_or("0"), 16).unwrap_or(0);
            // 1UL << (sinal - 1): no x86 o deslocamento usa só os 6 bits de baixo
            let bit = ((opt_signal - 1) & 63) as u32;
            mask & (1u64 << bit) == 0
        } {
            matched = false;
        }

        let mut cmdline: Option<Vec<u8>> = None;
        if opt_long || opt_longlong || opt_shell_quote || (matched && pattern.is_some()) {
            let s = if opt_shell_quote {
                if opt_longlong {
                    let v = t.strvec(b"cmdline");
                    let r: Vec<&[u8]> = v.iter().map(|x| x.as_slice()).collect();
                    shell_quote(&r)
                } else {
                    shell_quote(&[&t.cmd])
                }
            } else if opt_longlong {
                cmdline.get_or_insert_with(|| t.cmdline()).clone()
            } else {
                t.cmd.clone()
            };
            cmdoutput = trunc(s, clen - 1);
        }
        if matched && pattern.is_some() {
            let s = if opt_full { cmdline.get_or_insert_with(|| t.cmdline()).clone() } else { t.cmd.clone() };
            let cs = cio::cstr(&s[..s.len().min(clen - 1)]);
            if unsafe { libc::regexec(&preg, cs.as_ptr(), 0, std::ptr::null_mut(), 0) } != 0 {
                matched = false;
            }
        }
        if matched != opt_negate {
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
            list.push(Sel { pid: tp, s: if keep_str { cmdoutput.clone() } else { Vec::new() } });
        }
    };

    for p in pids {
        if opt_threads {
            let tdir = format!("/proc/{}/task", p);
            let Ok(rd) = std::fs::read_dir(&tdir) else { continue };
            let tids: Vec<i32> = rd.flatten().filter_map(|e| e.file_name().to_str().and_then(|s| s.parse::<i32>().ok())).collect();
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
    if num == 0 && !opt_full && is_long_match(&pattern) {
        let prog = String::from_utf8_lossy(cio::prog()).into_owned();
        cio::warnx(
            format!(
                "pattern that searches for process name longer than 15 characters will result in zero matches\nTry `{} -f' option to match against the complete command line.",
                prog
            )
            .as_bytes(),
        );
    }

    let rc = match m {
        Modo::Pgrep => {
            if opt_count {
                cio::pf(b"%s\n\0", &[num.to_string().as_bytes()]);
            } else if !opt_quiet {
                for (i, e) in list.iter().enumerate() {
                    let d: &[u8] = if i + 1 == num { b"\n" } else { &opt_delim };
                    if opt_long || opt_longlong {
                        cio::pf(b"%s %s%s\0", &[e.pid.to_string().as_bytes(), &e.s, d]);
                    } else {
                        cio::pf(b"%s%s\0", &[e.pid.to_string().as_bytes(), d]);
                    }
                }
            }
            (num == 0) as i32
        }
        Modo::Pkill => {
            let mut kill_count = 0;
            let mut mrelease_failed = false;
            for e in &list {
                let pidfd = unsafe { libc::syscall(libc::SYS_pidfd_open, e.pid as libc::c_long, 0) } as i32;
                if opt_mrelease && pidfd < 0 {
                    let er = cio::errno();
                    cio::warn(format!("pidfd_open for process {} failed", e.pid).as_bytes(), er);
                    cio::exit(EXIT_FAILURE);
                }
                if execute_kill(pidfd, e.pid as i32, opt_signal as i32, use_sigqueue, sigval) != -1 {
                    if opt_echo {
                        cio::pf(b"%s killed (pid %s)\n\0", &[&e.s, e.pid.to_string().as_bytes()]);
                    }
                    kill_count += 1;
                    if opt_mrelease {
                        // process_mrelease (syscall 448)
                        let r = unsafe { libc::syscall(448, pidfd as libc::c_long, 0) };
                        if r != 0 && cio::errno() != libc::ESRCH {
                            let er = cio::errno();
                            cio::warn(format!("pid {} killed, but process_mrelease failed", e.pid).as_bytes(), er);
                            mrelease_failed = true;
                        }
                        unsafe { libc::close(pidfd) };
                    }
                    continue;
                }
                let er = cio::errno();
                if er == libc::ESRCH {
                    continue;
                }
                cio::warn(format!("killing pid {} failed", e.pid).as_bytes(), er);
            }
            if opt_count {
                cio::pf(b"%s\n\0", &[num.to_string().as_bytes()]);
            }
            if mrelease_failed {
                1
            } else {
                (kill_count == 0) as i32
            }
        }
        Modo::Pidwait => {
            if opt_count {
                cio::pf(b"%s\n\0", &[num.to_string().as_bytes()]);
            }
            let mut poll_count = 0i32;
            let mut wait_count = 0i32;
            for e in &list {
                if opt_echo {
                    cio::pf(b"waiting for %s (pid %s)\n\0", &[&e.s, e.pid.to_string().as_bytes()]);
                }
                let pidfd = unsafe { libc::syscall(libc::SYS_pidfd_open, e.pid as libc::c_long, 0) } as i32;
                if pidfd == -1 {
                    let er = cio::errno();
                    if er == libc::ENOSYS {
                        cio::errx(EXIT_FAILURE, b"pidfd_open() not implemented in Linux < 5.3");
                    }
                    if er != libc::ESRCH {
                        cio::warn(format!("opening pid {} failed", e.pid).as_bytes(), er);
                    }
                    continue;
                }
                let mut ev = libc::epoll_event { events: (libc::EPOLLIN | libc::EPOLLET | libc::EPOLLONESHOT) as u32, u64: pidfd as u64 };
                if unsafe { libc::epoll_ctl(epollfd, libc::EPOLL_CTL_ADD, pidfd, &mut ev) } != -1 {
                    poll_count += 1;
                }
            }
            let mut evs: [libc::epoll_event; 32] = unsafe { std::mem::zeroed() };
            while wait_count < poll_count {
                let ew = unsafe { libc::epoll_wait(epollfd, evs.as_mut_ptr(), 32, -1) };
                if ew == -1 {
                    let er = cio::errno();
                    if er == libc::EINTR {
                        continue;
                    }
                    cio::warn(b"epoll_wait failed", er);
                }
                wait_count += ew;
            }
            (wait_count == 0) as i32
        }
    };
    cio::exit(rc)
}

/// execute_kill do 4.0.6: pidfd_send_signal (com siginfo SI_QUEUE no -q); se o kernel não tem
/// a chamada (ENOSYS), cai pro kill/sigqueue.
fn execute_kill(pidfd: i32, pid: i32, sig: i32, use_sigqueue: bool, sigval: i32) -> i32 {
    unsafe {
        if pidfd >= 0 {
            let mut si: libc::siginfo_t = std::mem::zeroed();
            let infop: *mut libc::siginfo_t = if use_sigqueue {
                // siginfo_t (x86_64): signo, errno, code, [pad], pid, uid, valor
                let p = &mut si as *mut libc::siginfo_t as *mut i32;
                *p = sig;
                *p.add(1) = 0;
                *p.add(2) = libc::SI_QUEUE;
                *p.add(4) = libc::getpid();
                *p.add(5) = libc::getuid() as i32;
                *p.add(6) = sigval;
                &mut si
            } else {
                std::ptr::null_mut()
            };
            let rc = libc::syscall(libc::SYS_pidfd_send_signal, pidfd as libc::c_long, sig as libc::c_long, infop, 0) as i32;
            if rc == 0 || cio::errno() != libc::ENOSYS {
                return rc;
            }
        }
        if use_sigqueue {
            libc::sigqueue(pid, sig, libc::sigval { sival_ptr: sigval as isize as *mut libc::c_void })
        } else {
            libc::kill(pid, sig)
        }
    }
}
