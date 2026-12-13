//! flock(1) do util-linux (sys-utils/flock.c, licença MIT), em Rust.
//! Passa pro C: -h, -V, números (-w, -E, descritor) fora do formato simples, e o caso raro de
//! reabrir o arquivo depois de EIO/EBADF (NFS).
//! --fcntl (trava OFD) só existe no 2.41; com NULA_UL_COMPAT=2.39 ele é opção desconhecida.

use crate::comum::{eprint_bytes, errno, fim, short_name, strerror, Out};
use crate::gnu_getopt::{Getopt, LongOpt, NO, REQ};
use crate::setsid::err_msg;

const EX_OK: i32 = 0;
const EX_USAGE: i32 = 64;
const EX_DATAERR: i32 = 65;
const EX_NOINPUT: i32 = 66;
const EX_UNAVAILABLE: i32 = 69;
const EX_OSERR: i32 = 71;
const EX_CANTCREAT: i32 = 73;

const OPT_VERBOSE: i32 = 128;
const OPT_FCNTL: i32 = 129;

static mut TIMEOUT_EXPIRED: bool = false;

extern "C" fn timeout_handler(_sig: libc::c_int, info: *mut libc::siginfo_t, _ctx: *mut libc::c_void) {
    unsafe {
        if (*info).si_code == libc::SI_TIMER {
            TIMEOUT_EXPIRED = true;
        }
    }
}

fn tryhelp(out: &mut Out, prog: &[u8]) -> ! {
    let mut m = b"Try '".to_vec();
    m.extend_from_slice(prog);
    m.extend_from_slice(b" --help' for more information.\n");
    eprint_bytes(&m);
    fim(out, prog, EX_USAGE, 1);
}

fn errx(out: &mut Out, prog: &[u8], code: i32, msg: &[u8]) -> ! {
    crate::comum::warnx(prog, msg);
    fim(out, prog, code, 1);
}

/// "123" ou "-123" que cabe em i32 (o resto o C decide)
fn s32_simples(s: &[u8]) -> Option<i32> {
    let (neg, d) = if !s.is_empty() && s[0] == b'-' { (true, &s[1..]) } else { (false, s) };
    if d.is_empty() || d.len() > 10 || !d.iter().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let v: i64 = std::str::from_utf8(d).ok()?.parse().ok()?;
    let v = if neg { -v } else { v };
    if v < i32::MIN as i64 || v > i32::MAX as i64 {
        return None;
    }
    Some(v as i32)
}

/// "N" ou "N.M" (só dígitos): (segundos, microssegundos)
fn tempo_simples(s: &[u8]) -> Option<(i64, i64)> {
    let mut it = s.splitn(2, |&c| c == b'.');
    let a = it.next()?;
    let b = it.next();
    if a.is_empty() || a.len() > 12 || !a.iter().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let sec: i64 = std::str::from_utf8(a).ok()?.parse().ok()?;
    let mut usec = 0i64;
    if let Some(b) = b {
        if b.is_empty() || b.len() > 30 || !b.iter().all(|c| c.is_ascii_digit()) {
            return None;
        }
        for k in 0..6 {
            usec = usec * 10 + if k < b.len() { (b[k] - b'0') as i64 } else { 0 };
        }
        // (x - seg) * 1e6 em long double: 0,000001 pode virar 0,99999...; casos tão pequenos
        // o C resolve
        if usec <= 1 && b.iter().any(|&c| c != b'0') {
            return None;
        }
    }
    Some((sec, usec))
}

fn open_file(out: &mut Out, prog: &[u8], name: &[u8], flags: &mut i32) -> i32 {
    let mut fl = if *flags == 0 { libc::O_RDONLY } else { *flags };
    fl |= libc::O_NOCTTY | libc::O_CREAT;
    let c = std::ffi::CString::new(name.to_vec()).unwrap();
    let mut fd = unsafe { libc::open(c.as_ptr(), fl, 0o666) };
    if fd < 0 && errno() == libc::EISDIR {
        fl = libc::O_RDONLY | libc::O_NOCTTY;
        fd = unsafe { libc::open(c.as_ptr(), fl) };
    }
    if fd < 0 {
        let e = errno();
        let mut m = b"cannot open lock file ".to_vec();
        m.extend_from_slice(name);
        err_msg(prog, &m, e);
        let code = if e == libc::ENOMEM || e == libc::EMFILE || e == libc::ENFILE {
            EX_OSERR
        } else if e == libc::EROFS || e == libc::ENOSPC {
            EX_CANTCREAT
        } else {
            EX_NOINPUT
        };
        fim(out, prog, code, 1);
    }
    *flags = fl;
    fd
}

fn run_program(prog: &[u8], cmd: &[Vec<u8>]) -> ! {
    let cs: Vec<std::ffi::CString> = cmd.iter().map(|a| std::ffi::CString::new(a.clone()).unwrap()).collect();
    let mut ptrs: Vec<*const libc::c_char> = cs.iter().map(|c| c.as_ptr()).collect();
    ptrs.push(std::ptr::null());
    unsafe { libc::execvp(ptrs[0], ptrs.as_ptr()) };
    let e = errno();
    let mut m = b"failed to execute ".to_vec();
    m.extend_from_slice(&cmd[0]);
    err_msg(prog, &m, e);
    unsafe { libc::_exit(if e == libc::ENOMEM { EX_OSERR } else { EX_UNAVAILABLE }) };
}

fn do_lock(fcntl: bool, fd: i32, op: i32, block: i32) -> i32 {
    if !fcntl {
        return unsafe { libc::flock(fd, op | block) };
    }
    let mut arg: libc::flock = unsafe { std::mem::zeroed() };
    arg.l_type = match op {
        libc::LOCK_EX => libc::F_WRLCK,
        libc::LOCK_SH => libc::F_RDLCK,
        _ => libc::F_UNLCK,
    } as _;
    arg.l_whence = libc::SEEK_SET as _;
    let cmd = if block & libc::LOCK_NB != 0 { libc::F_OFD_SETLK } else { libc::F_OFD_SETLKW };
    unsafe { libc::fcntl(fd, cmd, &mut arg) }
}

fn mono() -> (i64, i64) {
    let mut ts: libc::timespec = unsafe { std::mem::zeroed() };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    (ts.tv_sec as i64, ts.tv_nsec as i64 / 1000)
}

pub fn main(mut argv: Vec<Vec<u8>>) -> i32 {
    let prog = short_name(&argv[0]);
    let orig = argv.clone();
    let v241 = !crate::scols::compat239();
    let mut out = Out::new();
    if argv.len() < 2 {
        crate::comum::warnx(&prog, b"not enough arguments");
        tryhelp(&mut out, &prog);
    }
    let mut lo = vec![
        LongOpt::new("shared", NO, b's' as i32),
        LongOpt::new("exclusive", NO, b'x' as i32),
        LongOpt::new("unlock", NO, b'u' as i32),
        LongOpt::new("nonblocking", NO, b'n' as i32),
        LongOpt::new("nb", NO, b'n' as i32),
        LongOpt::new("timeout", REQ, b'w' as i32),
        LongOpt::new("wait", REQ, b'w' as i32),
        LongOpt::new("conflict-exit-code", REQ, b'E' as i32),
        LongOpt::new("close", NO, b'o' as i32),
        LongOpt::new("no-fork", NO, b'F' as i32),
        LongOpt::new("verbose", NO, OPT_VERBOSE),
    ];
    if v241 {
        lo.push(LongOpt::new("fcntl", NO, OPT_FCNTL));
    }
    lo.push(LongOpt::new("help", NO, b'h' as i32));
    lo.push(LongOpt::new("version", NO, b'V' as i32));
    let mut g = Getopt::new();
    let mut li = 0;
    let mut typ = libc::LOCK_EX;
    let mut block = 0;
    let mut do_close = false;
    let mut no_fork = false;
    let mut verbose = false;
    let mut fcntl = false;
    let mut timeout: Option<(i64, i64)> = None;
    let mut conflict = 1;
    loop {
        let c = g.next(&mut argv, b"+sexnoFuw:E:hV?", Some(&lo), &mut li, false);
        if c == -1 {
            break;
        }
        let arg = g.optarg.clone().unwrap_or_default();
        match c {
            0x73 /* s */ => typ = libc::LOCK_SH,
            0x65 | 0x78 /* e x */ => typ = libc::LOCK_EX,
            0x75 /* u */ => typ = libc::LOCK_UN,
            0x6f /* o */ => do_close = true,
            0x46 /* F */ => no_fork = true,
            0x6e /* n */ => block = libc::LOCK_NB,
            0x77 /* w */ => match tempo_simples(&arg) {
                Some(t) => timeout = Some(t),
                None => crate::comum::repassa_c("flock", &orig),
            },
            0x45 /* E */ => match s32_simples(&arg) {
                Some(v) => {
                    if !(0..=255).contains(&v) {
                        errx(&mut out, &prog, EX_USAGE, b"exit code out of range (expected 0 to 255)");
                    }
                    conflict = v;
                }
                None => crate::comum::repassa_c("flock", &orig),
            },
            OPT_FCNTL => fcntl = true,
            OPT_VERBOSE => verbose = true,
            0x56 | 0x68 /* V h */ => crate::comum::repassa_c("flock", &orig),
            _ => tryhelp(&mut out, &prog),
        }
    }
    if no_fork && do_close {
        errx(&mut out, &prog, EX_USAGE, b"the --no-fork and --close options are incompatible");
    }
    let mut open_flags = 0;
    if fcntl && typ == libc::LOCK_EX {
        open_flags = libc::O_WRONLY;
    }
    let optind = g.optind;
    let argc = argv.len();
    let mut cmd: Option<Vec<Vec<u8>>> = None;
    let mut filename: Option<Vec<u8>> = None;
    let mut fd: i32;
    if argc > optind + 1 {
        let a1 = &argv[optind + 1];
        if a1 == b"-c" || a1 == b"--command" {
            if argc != optind + 3 {
                let mut m = a1.clone();
                m.extend_from_slice(b" requires exactly one command argument");
                errx(&mut out, &prog, EX_USAGE, &m);
            }
            let sh = std::env::var_os("SHELL").map(|s| {
                use std::os::unix::ffi::OsStrExt;
                s.as_bytes().to_vec()
            });
            let sh = match sh {
                Some(s) if !s.is_empty() => s,
                _ => b"/bin/sh".to_vec(),
            };
            cmd = Some(vec![sh, b"-c".to_vec(), argv[optind + 2].clone()]);
        } else {
            cmd = Some(argv[optind + 1..].to_vec());
        }
        let f = argv[optind].clone();
        fd = open_file(&mut out, &prog, &f, &mut open_flags);
        filename = Some(f);
    } else if optind < argc {
        fd = match s32_simples(&argv[optind]) {
            Some(v) => v,
            None => crate::comum::repassa_c("flock", &orig),
        };
    } else {
        errx(&mut out, &prog, EX_USAGE, b"requires file descriptor, file or directory");
    }

    let mut timer: libc::timer_t = std::ptr::null_mut();
    let mut have_timer = false;
    if let Some((s, u)) = timeout {
        if s == 0 && u == 0 {
            block = libc::LOCK_NB;
        } else {
            unsafe {
                let mut sa: libc::sigaction = std::mem::zeroed();
                sa.sa_sigaction = timeout_handler as usize;
                sa.sa_flags = libc::SA_SIGINFO;
                libc::sigemptyset(&mut sa.sa_mask);
                libc::sigaction(libc::SIGALRM, &sa, std::ptr::null_mut());
                let mut sev: libc::sigevent = std::mem::zeroed();
                sev.sigev_notify = libc::SIGEV_SIGNAL;
                sev.sigev_signo = libc::SIGALRM;
                if libc::timer_create(libc::CLOCK_MONOTONIC, &mut sev, &mut timer) != 0 {
                    err_msg(&prog, b"cannot set up timer", errno());
                    fim(&mut out, &prog, EX_OSERR, 1);
                }
                let mut its: libc::itimerspec = std::mem::zeroed();
                its.it_value.tv_sec = s as _;
                its.it_value.tv_nsec = (u * 1000) as _;
                if libc::timer_settime(timer, 0, &its, std::ptr::null_mut()) != 0 {
                    err_msg(&prog, b"cannot set up timer", errno());
                    fim(&mut out, &prog, EX_OSERR, 1);
                }
            }
            have_timer = true;
        }
    }
    let t0 = if verbose { mono() } else { (0, 0) };
    while do_lock(fcntl, fd, typ, block) != 0 {
        let e = errno();
        if e == libc::EWOULDBLOCK || e == libc::EACCES {
            if verbose {
                crate::comum::warnx(&prog, b"failed to get lock");
            }
            fim(&mut out, &prog, conflict, 1);
        } else if e == libc::EINTR {
            if unsafe { TIMEOUT_EXPIRED } {
                if verbose {
                    crate::comum::warnx(&prog, b"timeout while waiting to get lock");
                }
                fim(&mut out, &prog, conflict, 1);
            }
            continue;
        } else {
            if (e == libc::EIO || e == libc::EBADF) && open_flags & libc::O_RDWR == 0 && typ != libc::LOCK_SH {
                if let Some(f) = &filename {
                    let c = std::ffi::CString::new(f.clone()).unwrap();
                    if unsafe { libc::access(c.as_ptr(), libc::R_OK | libc::W_OK) } == 0 {
                        // reabrir em leitura e escrita (NFS): raro; o C faz
                        unsafe { libc::close(fd) };
                        crate::comum::repassa_c("flock", &orig);
                    }
                }
            }
            let m = match &filename {
                Some(f) => f.clone(),
                None => fd.to_string().into_bytes(),
            };
            err_msg(&prog, &m, e);
            fim(&mut out, &prog, if e == libc::ENOLCK || e == libc::ENOMEM { EX_OSERR } else { EX_DATAERR }, 1);
        }
    }
    if have_timer {
        unsafe {
            let its: libc::itimerspec = std::mem::zeroed();
            libc::timer_settime(timer, 0, &its, std::ptr::null_mut());
            libc::timer_delete(timer);
        }
    }
    if verbose {
        let t1 = mono();
        let mut s = t1.0 - t0.0;
        let mut u = t1.1 - t0.1;
        if u < 0 {
            s -= 1;
            u += 1_000_000;
        }
        out.put(format!("{}: getting lock took {}.{:06} seconds\n", String::from_utf8_lossy(&prog), s, u).as_bytes());
    }
    let mut status = EX_OK;
    if let Some(cmd) = cmd {
        unsafe { libc::signal(libc::SIGCHLD, libc::SIG_DFL) };
        if verbose {
            let mut m = prog.clone();
            m.extend_from_slice(b": executing ");
            m.extend_from_slice(&cmd[0]);
            m.push(b'\n');
            out.put(&m);
        }
        if !no_fork {
            let f = unsafe { libc::fork() };
            if f < 0 {
                err_msg(&prog, b"fork failed", errno());
                fim(&mut out, &prog, EX_OSERR, 1);
            } else if f == 0 {
                if do_close {
                    unsafe { libc::close(fd) };
                }
                run_program(&prog, &cmd);
            } else {
                let mut st: libc::c_int = 0;
                let mut w;
                loop {
                    w = unsafe { libc::waitpid(f, &mut st, 0) };
                    if w == -1 && errno() != libc::EINTR {
                        break;
                    }
                    if w == f {
                        break;
                    }
                }
                if w == -1 {
                    status = 1;
                    err_msg(&prog, b"waitpid failed", errno());
                } else if libc::WIFEXITED(st) {
                    status = libc::WEXITSTATUS(st);
                } else if libc::WIFSIGNALED(st) {
                    status = libc::WTERMSIG(st) + 128;
                } else {
                    status = EX_OSERR;
                }
            }
        } else {
            run_program(&prog, &cmd);
        }
    }
    let _ = strerror;
    fim(&mut out, &prog, status, 1);
}
