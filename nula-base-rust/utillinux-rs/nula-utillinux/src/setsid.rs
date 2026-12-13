//! setsid(1) do util-linux (sys-utils/setsid.c, domínio público), em Rust.
//! -h e -V passam pro C (o texto da ajuda mudou do 2.39 pro 2.41).

use crate::comum::{eprint_bytes, fim, short_name, strerror, Out};
use crate::gnu_getopt::{Getopt, LongOpt, NO};

/// errno que o C tem depois do setlocale(LC_ALL, ""): 0 com locale C/POSIX; com outro locale a
/// glibc tenta abrir arquivos de locale e deixa ENOENT (visto no 2.39 com C.UTF-8).
pub fn errno_do_setlocale() -> i32 {
    let get = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let c = |v: &str| v == "C" || v == "POSIX";
    if let Some(v) = get("LC_ALL") {
        return if c(&v) { 0 } else { libc::ENOENT };
    }
    let lang = get("LANG");
    for k in [
        "LC_CTYPE", "LC_NUMERIC", "LC_TIME", "LC_COLLATE", "LC_MONETARY", "LC_MESSAGES", "LC_PAPER", "LC_NAME",
        "LC_ADDRESS", "LC_TELEPHONE", "LC_MEASUREMENT", "LC_IDENTIFICATION",
    ] {
        if let Some(v) = get(k).or_else(|| lang.clone()) {
            if !c(&v) {
                return libc::ENOENT;
            }
        }
    }
    0
}

fn tryhelp(out: &mut Out, prog: &[u8]) -> ! {
    let mut m = b"Try '".to_vec();
    m.extend_from_slice(prog);
    m.extend_from_slice(b" --help' for more information.\n");
    eprint_bytes(&m);
    fim(out, prog, 1, 1);
}

/// err(code, msg): "prog: msg: strerror(errno)"
pub fn err_msg(prog: &[u8], msg: &[u8], e: i32) {
    let mut m = prog.to_vec();
    m.extend_from_slice(b": ");
    m.extend_from_slice(msg);
    m.extend_from_slice(b": ");
    m.extend_from_slice(strerror(e).as_bytes());
    m.push(b'\n');
    eprint_bytes(&m);
}

/// execvp da glibc + errexec (126, ou 127 quando não acha)
pub fn exec_ou_morre(out: &mut Out, prog: &[u8], args: &[Vec<u8>]) -> ! {
    let cs: Vec<std::ffi::CString> = args
        .iter()
        .map(|a| std::ffi::CString::new(a.split(|&c| c == 0).next().unwrap_or(&[]).to_vec()).unwrap())
        .collect();
    let mut ptrs: Vec<*const libc::c_char> = cs.iter().map(|c| c.as_ptr()).collect();
    ptrs.push(std::ptr::null());
    unsafe { libc::execvp(ptrs[0], ptrs.as_ptr()) };
    let e = crate::comum::errno();
    let mut m = b"failed to execute ".to_vec();
    m.extend_from_slice(cs[0].as_bytes());
    err_msg(prog, &m, e);
    fim(out, prog, if e == libc::ENOENT { 127 } else { 126 }, 1);
}

pub fn main(mut argv: Vec<Vec<u8>>) -> i32 {
    let prog = short_name(&argv[0]);
    let orig = argv.clone();
    let mut out = Out::new();
    let lo = [
        LongOpt::new("ctty", NO, b'c' as i32),
        LongOpt::new("fork", NO, b'f' as i32),
        LongOpt::new("wait", NO, b'w' as i32),
        LongOpt::new("version", NO, b'V' as i32),
        LongOpt::new("help", NO, b'h' as i32),
    ];
    let mut g = Getopt::new();
    let mut li = 0;
    let (mut ctty, mut forcefork, mut wait) = (false, false, false);
    loop {
        let c = g.next(&mut argv, b"+Vhcfw", Some(&lo), &mut li, false);
        if c == -1 {
            break;
        }
        match c as u8 {
            b'c' => ctty = true,
            b'f' => forcefork = true,
            b'w' => wait = true,
            b'h' | b'V' => crate::comum::repassa_c("setsid", &orig),
            _ => tryhelp(&mut out, &prog),
        }
    }
    let args = &argv[g.optind..];
    if args.is_empty() {
        crate::comum::warnx(&prog, b"no command specified");
        tryhelp(&mut out, &prog);
    }
    if forcefork || unsafe { libc::getpgrp() == libc::getpid() } {
        let pid = unsafe { libc::fork() };
        if pid < 0 {
            err_msg(&prog, b"fork", crate::comum::errno());
            fim(&mut out, &prog, 1, 1);
        }
        if pid > 0 {
            if !wait {
                fim(&mut out, &prog, 0, 1);
            }
            let mut st: libc::c_int = 0;
            let w = unsafe { libc::wait(&mut st) };
            if w != pid {
                err_msg(&prog, b"wait", crate::comum::errno());
                fim(&mut out, &prog, 1, 1);
            }
            if libc::WIFEXITED(st) {
                fim(&mut out, &prog, libc::WEXITSTATUS(st), 1);
            }
            err_msg(&prog, format!("child {} did not exit normally", pid).as_bytes(), errno_do_setlocale());
            fim(&mut out, &prog, st & 0xff, 1);
        }
    }
    if unsafe { libc::setsid() } < 0 {
        err_msg(&prog, b"setsid failed", crate::comum::errno());
        fim(&mut out, &prog, 1, 1);
    }
    if ctty && unsafe { libc::ioctl(0, libc::TIOCSCTTY, 1) } != 0 {
        err_msg(&prog, b"failed to set the controlling terminal", crate::comum::errno());
        fim(&mut out, &prog, 1, 1);
    }
    exec_ou_morre(&mut out, &prog, args);
}
