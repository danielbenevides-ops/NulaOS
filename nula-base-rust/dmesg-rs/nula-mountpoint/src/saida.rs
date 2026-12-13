//! Saída sem panic. O print!/eprint! da std dá panic quando a escrita falha (stdout ou stderr
//! cheio ou fechado, cano fechado); com o perfil enxuto (panic=immediate-abort) esse panic vira
//! SIGILL. Os macros print!/println!/eprint!/eprintln! do crate (no topo do main.rs) vêm pra cá:
//! o stderr é escrito direto no fd 2, sem buffer, como o stderr do C; o stdout passa pela std e
//! o primeiro erro fica guardado pro fim (sai), como o close_stdout do C.

#![allow(dead_code)]

use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::Relaxed};

/// Alguma escrita no stderr falhou (o ferror(stderr) do C).
pub static ERR_FALHOU: AtomicBool = AtomicBool::new(false);
/// errno do primeiro erro de escrita no stdout (0 = nenhum; -1 = erro sem errno).
pub static OUT_ERRNO: AtomicI32 = AtomicI32::new(0);
/// fd 1 / fd 2 vieram fechados (`>&-`, `2>&-`). A std do Rust abre /dev/null no lugar antes do
/// main, então isso é olhado antes, num construtor (.init_array), e as escritas viram EBADF como no C.
pub static FD1_FECHADO: AtomicBool = AtomicBool::new(false);
pub static FD2_FECHADO: AtomicBool = AtomicBool::new(false);

extern "C" fn olha_fds() {
    unsafe {
        if libc::fcntl(1, libc::F_GETFD) < 0 {
            FD1_FECHADO.store(true, Relaxed);
        }
        if libc::fcntl(2, libc::F_GETFD) < 0 {
            FD2_FECHADO.store(true, Relaxed);
        }
    }
}

#[used]
#[link_section = ".init_array"]
static OLHA_FDS: extern "C" fn() = olha_fds;

pub fn err(b: &[u8]) {
    if FD2_FECHADO.load(Relaxed) {
        ERR_FALHOU.store(true, Relaxed);
        return;
    }
    let mut s = b;
    while !s.is_empty() {
        let r = unsafe { libc::write(2, s.as_ptr() as *const libc::c_void, s.len()) };
        if r < 0 {
            if std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR) {
                continue;
            }
            ERR_FALHOU.store(true, Relaxed);
            return;
        }
        s = &s[r as usize..];
    }
}

pub fn out(a: std::fmt::Arguments) {
    if FD1_FECHADO.load(Relaxed) {
        let _ = OUT_ERRNO.compare_exchange(0, libc::EBADF, Relaxed, Relaxed);
        return;
    }
    if let Err(e) = std::io::stdout().write_fmt(a) {
        let _ = OUT_ERRNO.compare_exchange(0, e.raw_os_error().unwrap_or(-1), Relaxed, Relaxed);
    }
}

/// Erro de escrita no stdout até agora (contando o flush final), ou 0.
pub fn erro_stdout() -> i32 {
    let e = OUT_ERRNO.load(Relaxed);
    if e != 0 {
        return e;
    }
    match std::io::stdout().flush() {
        Ok(()) => 0,
        Err(x) => x.raw_os_error().unwrap_or(-1),
    }
}

pub fn strerror(e: i32) -> String {
    unsafe { std::ffi::CStr::from_ptr(libc::strerror(e)).to_string_lossy().into_owned() }
}
