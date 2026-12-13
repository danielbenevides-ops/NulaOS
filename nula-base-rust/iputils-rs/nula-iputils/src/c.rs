//! Saída sem panic e igual ao C.
//!
//! As ferramentas do iputils escrevem com o stdio da glibc (printf, fflush), dão erro com o
//! error() da glibc e, no fim, rodam close_stdout() (atexit), que avisa "write error" e sai com 1
//! quando o stdout ou o stderr falharam. Aqui a saída passa pelas MESMAS funções da glibc, pelo
//! FFI: o buffer, o momento de cada write(), a mensagem de erro e o código de saída ficam iguais
//! ao C, e nada disso pode entrar em pânico (a ideia do saida.rs do nula-ping, levada até o fim).
//!
//! O main é do C (#![no_main]), então a std do Rust não reabre os fds 0/1/2 fechados como
//! /dev/null nem ignora o SIGPIPE: com `>&-` o socket ganha o fd 1, como no C, e com o cano
//! fechado o programa morre por SIGPIPE, como no C.

#![allow(dead_code, non_upper_case_globals)]

use libc::{c_char, c_int, c_long, FILE};

extern "C" {
    pub static mut stdout: *mut FILE;
    pub static mut stderr: *mut FILE;
    pub static mut program_invocation_name: *mut c_char;
    pub static mut program_invocation_short_name: *mut c_char;
    pub static mut optarg: *mut c_char;
    pub static mut optind: c_int;
    pub static mut opterr: c_int;
    pub static mut optopt: c_int;
    pub fn error(status: c_int, errnum: c_int, fmt: *const c_char, ...);
    pub fn gettext(s: *const c_char) -> *mut c_char;
    pub fn dcgettext(d: *const c_char, s: *const c_char, cat: c_int) -> *mut c_char;
    // As versões _chk e __isoc23_strtol são as que o C chama (compilado com _FORTIFY_SOURCE=2 e
    // glibc >= 2.38). Usar as mesmas faz o processo tocar as mesmas páginas da libc que o C.
    pub fn __printf_chk(flag: c_int, fmt: *const c_char, ...) -> c_int;
    pub fn __fprintf_chk(f: *mut FILE, flag: c_int, fmt: *const c_char, ...) -> c_int;
    pub fn __sprintf_chk(s: *mut c_char, flag: c_int, len: libc::size_t, fmt: *const c_char, ...) -> c_int;
    pub fn __isoc23_strtol(s: *const c_char, end: *mut *mut c_char, base: c_int) -> c_long;
    pub fn __isoc23_strtoul(s: *const c_char, end: *mut *mut c_char, base: c_int) -> libc::c_ulong;
    pub fn bindtextdomain(d: *const c_char, dir: *const c_char) -> *mut c_char;
    pub fn textdomain(d: *const c_char) -> *mut c_char;
    pub fn __fpending(f: *mut FILE) -> libc::size_t;
}

/// String C de um literal: `cs!("abc")`.
#[macro_export]
macro_rules! cs {
    ($s:literal) => {
        concat!($s, "\0").as_ptr() as *const libc::c_char
    };
}

/// `_("...")` do C: o texto traduzido pelo gettext (no locale C volta o próprio texto).
#[macro_export]
macro_rules! tr {
    ($s:literal) => {
        {
            #[allow(unused_unsafe)]
            let r = unsafe { $crate::c::dcgettext(std::ptr::null(), $crate::cs!($s), libc::LC_MESSAGES) as *const libc::c_char };
            r
        }
    };
}

/// Como `cs!`, mas o texto fica na seção "nula_frio_ro", longe do que o tracepath usa
/// (ver frio.ld): assim as páginas do arping e do clockdiff não entram na RAM do tracepath.
#[macro_export]
macro_rules! csf {
    ($s:literal) => {{
        const T: &str = concat!($s, "\0");
        #[link_section = "nula_frio_ro"]
        static S: [u8; T.len()] = {
            let b = T.as_bytes();
            let mut a = [0u8; T.len()];
            let mut i = 0;
            while i < b.len() {
                a[i] = b[i];
                i += 1;
            }
            a
        };
        S.as_ptr() as *const libc::c_char
    }};
}

/// Como `tr!`, com o texto em "nula_frio_ro".
#[macro_export]
macro_rules! trf {
    ($s:literal) => {
        {
            #[allow(unused_unsafe)]
            let r = unsafe { $crate::c::dcgettext(std::ptr::null(), $crate::csf!($s), libc::LC_MESSAGES) as *const libc::c_char };
            r
        }
    };
}

/// printf da glibc (mesmo buffer do C).
#[macro_export]
macro_rules! printf {
    ($f:expr $(, $a:expr)* $(,)?) => {
        {
            #[allow(unused_unsafe)]
            let r = unsafe { $crate::c::__printf_chk(1, $f $(, $a)*) };
            r
        }
    };
}

/// fprintf(stderr, ...) da glibc.
#[macro_export]
macro_rules! eprintf {
    ($f:expr $(, $a:expr)* $(,)?) => {
        {
            #[allow(unused_unsafe)]
            let r = unsafe { $crate::c::__fprintf_chk($crate::c::stderr, 1, $f $(, $a)*) };
            r
        }
    };
}

/// error() da glibc: "prog: mensagem[: strerror]" no stderr; status != 0 sai.
#[macro_export]
macro_rules! cerror {
    ($st:expr, $en:expr, $f:expr $(, $a:expr)* $(,)?) => {
        {
            #[allow(unused_unsafe)]
            let r = unsafe { $crate::c::error($st as libc::c_int, $en as libc::c_int, $f $(, $a)*) };
            r
        }
    };
}

pub fn errno() -> c_int {
    unsafe { *libc::__errno_location() }
}

pub fn set_errno(e: c_int) {
    unsafe { *libc::__errno_location() = e }
}

pub fn fflush_stdout() {
    unsafe {
        libc::fflush(stdout);
    }
}

pub fn exit(st: c_int) -> ! {
    unsafe { libc::exit(st) }
}

/// setlocale + gettext do iputils, como o main de cada ferramenta (ENABLE_NLS).
pub fn locale() {
    unsafe {
        libc::setlocale(libc::LC_ALL, cs!(""));
        bindtextdomain(cs!("iputils"), cs!("/usr/share/locale"));
        textdomain(cs!("iputils"));
    }
}

unsafe fn close_stream(f: *mut FILE) -> c_int {
    let flush_status = libc::fflush(f);
    let some_pending = __fpending(f) != 0;
    let prev_fail = libc::ferror(f) != 0;
    let fclose_fail = libc::fclose(f) != 0;
    if flush_status != 0 || prev_fail || (fclose_fail && (some_pending || errno() != libc::EBADF)) {
        if !fclose_fail && errno() != libc::EPIPE {
            set_errno(0);
        }
        return libc::EOF;
    }
    0
}

/// close_stdout() do iputils_common.c (registrado com atexit).
pub extern "C" fn close_stdout() {
    unsafe {
        if close_stream(stdout) != 0 && errno() != libc::EPIPE {
            if errno() != 0 {
                error(0, errno(), cs!("write error"));
            } else {
                error(0, 0, cs!("write error"));
            }
            libc::_exit(libc::EXIT_FAILURE);
        }
        if close_stream(stderr) != 0 {
            libc::_exit(libc::EXIT_FAILURE);
        }
    }
}

pub fn atexit_close_stdout() {
    unsafe {
        libc::atexit(close_stdout);
    }
}

/// strtol_or_err() do iputils_common.c.
pub unsafe fn strtol_or_err(s: *const c_char, msg: *const c_char, min: c_long, max: c_long) -> c_long {
    let mut end: *mut c_char = std::ptr::null_mut();
    set_errno(0);
    if !(s.is_null() || *s == 0) {
        let num = __isoc23_strtol(s, &mut end, 10);
        if !(errno() != 0 || s as *mut c_char == end || (!end.is_null() && *end != 0)) {
            if num < min || max < num {
                error(1, 0, cs!("%s: '%s': out of range: %ld <= value <= %ld"), msg, s, min, max);
            }
            return num;
        }
    }
    error(1, errno(), cs!("%s: '%s'"), msg, s);
    libc::abort();
}

/// strtoul_or_err() do iputils_common.c.
pub unsafe fn strtoul_or_err(s: *const c_char, msg: *const c_char, min: libc::c_ulong, max: libc::c_ulong) -> libc::c_ulong {
    let mut end: *mut c_char = std::ptr::null_mut();
    set_errno(0);
    if !(s.is_null() || *s == 0) {
        let num = __isoc23_strtoul(s, &mut end, 10);
        if !(errno() != 0 || s as *mut c_char == end || (!end.is_null() && *end != 0)) {
            if num < min || max < num {
                error(1, 0, cs!("%s: '%s': out of range: %lu <= value <= %lu"), msg, s, min, max);
            }
            return num;
        }
    }
    error(1, errno(), cs!("%s: '%s'"), msg, s);
    libc::abort();
}

/// print_config() do iputils (como o pacote do Void: libcap sim, IDN não, NLS sim).
pub fn print_config() {
    printf!(cs!("libcap: yes, IDN: no, NLS: yes, error.h: yes, getrandom(): yes, __fpending(): yes\n"));
}

/// IPUTILS_VERSION("nome")
pub fn print_version(nome: *const c_char) {
    printf!(cs!("%s from %s %s\n"), nome, cs!("iputils"), cs!("20250605"));
}

/// timespecsub() do iputils_common.c.
pub fn timespecsub(a: &libc::timespec, b: &libc::timespec) -> libc::timespec {
    let mut r = libc::timespec { tv_sec: a.tv_sec - b.tv_sec, tv_nsec: a.tv_nsec - b.tv_nsec };
    if r.tv_nsec < 0 {
        r.tv_sec -= 1;
        r.tv_nsec += 1_000_000_000;
    }
    r
}

pub fn now(clk: libc::clockid_t) -> libc::timespec {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe {
        libc::clock_gettime(clk, &mut t);
    }
    t
}
