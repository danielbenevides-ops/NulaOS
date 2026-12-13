//! pwdx compatível com o do procps-ng 4.0.4: mesma saída, mesmos erros e a mesma ordem entre
//! stdout e stderr (usa o stdio da libc, então o buffer se comporta igual ao do C).

use crate::getopt::{Ev, Getopt, Has, LongOpt};

const LONGOPTS: [LongOpt; 2] = [
    LongOpt { name: "version", has: Has::No, val: b'V' as i32 },
    LongOpt { name: "help", has: Has::No, val: b'h' as i32 },
];

extern "C" {
    static mut stdout: *mut libc::FILE;
    static mut stderr: *mut libc::FILE;
}

fn out(b: &[u8]) {
    unsafe { libc::fwrite(b.as_ptr() as *const _, 1, b.len(), stdout) };
}

fn err(b: &[u8]) {
    unsafe { libc::fwrite(b.as_ptr() as *const _, 1, b.len(), stderr) };
}

fn strerror(e: i32) -> Vec<u8> {
    unsafe { std::ffi::CStr::from_ptr(libc::strerror(e)).to_bytes().to_vec() }
}

/// close_stdout do procps (roda no atexit): erro de escrita vira "write error" e saída 1.
/// Quando o errno já foi zerado (saída por erro), a mensagem sai sem o motivo, igual ao C.
fn finish(rc: i32, keep_errno: bool) -> ! {
    unsafe {
        *libc::__errno_location() = 0;
        let bad = libc::ferror(stdout) != 0;
        let fl = libc::fflush(stdout) != 0;
        let e = *libc::__errno_location();
        if (bad || fl) && e != libc::EPIPE {
            err(b"pwdx: write error");
            if keep_errno && e != 0 {
                err(b": ");
                err(&strerror(e));
            }
            err(b"\n");
            libc::_exit(1);
        }
        libc::_exit(rc);
    }
}

fn usage(to_err: bool) -> ! {
    let t = b"\nUsage:\n pwdx [options] pid...\n\nOptions:\n -h, --help     display this help and exit\n -V, --version  output version information and exit\n\nFor more details see pwdx(1).\n";
    if to_err {
        err(t);
        finish(1, true);
    }
    out(t);
    finish(0, true);
}

/// check_pid_argument: aceita NNNN ou /proc/NNNN, com strtol (espaços e sinal no começo valem).
fn pid_ok(a: &[u8]) -> bool {
    let s = if a.starts_with(b"/proc/") { &a[6..] } else { a };
    let mut i = 0;
    while i < s.len() && matches!(s[i], b' ' | b'\t' | b'\n' | b'\x0b' | b'\x0c' | b'\r') {
        i += 1;
    }
    let neg = match s.get(i) {
        Some(b'-') => {
            i += 1;
            true
        }
        Some(b'+') => {
            i += 1;
            false
        }
        _ => false,
    };
    let st = i;
    let mut v: i64 = 0;
    let mut over = false;
    while i < s.len() && s[i].is_ascii_digit() {
        let d = (s[i] - b'0') as i64;
        match v.checked_mul(10).and_then(|x| if neg { x.checked_sub(d) } else { x.checked_add(d) }) {
            Some(x) => v = x,
            None => over = true,
        }
        i += 1;
    }
    if over || i == st || i != s.len() {
        return false;
    }
    v >= 1
}

pub fn main(args: Vec<Vec<u8>>) -> i32 {
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) };
    crate::proc::init_locale();
    let mut g = Getopt::new(&args, b"Vh", &LONGOPTS);
    while let Some(ev) = g.next() {
        match ev {
            Ev::Opt(c, _) if c == b'V' as i32 => {
                out(format!("pwdx from procps-ng 4.0.6 (nula-procps {})\n", env!("CARGO_PKG_VERSION")).as_bytes());
                finish(0, true);
            }
            Ev::Opt(c, _) if c == b'h' as i32 => usage(false),
            _ => usage(true),
        }
    }
    if g.positional.is_empty() {
        usage(true);
    }
    let mut rc = 0;
    for a in &g.positional {
        if !pid_ok(a) {
            // 4.0.6: errx da glibc (o xerrx do 4.0.4 esvaziava o stdout antes e perdia o errno
            // do "write error"); o stdout só sai no fim, depois do aviso
            err(b"pwdx: invalid process id: ");
            err(a);
            err(b"\n");
            finish(1, true);
        }
        let mut link = Vec::with_capacity(a.len() + 11);
        if a[0] != b'/' {
            link.extend_from_slice(b"/proc/");
        }
        link.extend_from_slice(a);
        link.extend_from_slice(b"/cwd");
        let path = {
            use std::os::unix::ffi::OsStrExt;
            std::path::Path::new(std::ffi::OsStr::from_bytes(&link)).to_owned()
        };
        match std::fs::read_link(&path) {
            Ok(p) => {
                use std::os::unix::ffi::OsStrExt;
                out(a);
                out(b": ");
                out(p.as_os_str().as_bytes());
                out(b"\n");
            }
            Err(e) => {
                let mut n = e.raw_os_error().unwrap_or(0);
                if n == libc::ENOENT {
                    n = libc::ESRCH;
                }
                rc = 1;
                err(a);
                err(b": ");
                err(&strerror(n));
                err(b"\n");
            }
        }
    }
    finish(rc, true);
}
