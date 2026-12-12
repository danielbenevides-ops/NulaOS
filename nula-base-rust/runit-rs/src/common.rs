//! Peças comuns: erros no estilo djb, TAI64N, sinais por self-pipe, fork/exec.
use std::ffi::{CStr, CString};
use std::io::Write;
use std::os::raw::{c_char, c_int};
use std::sync::atomic::{AtomicI32, Ordering};

pub fn errno() -> c_int {
    unsafe { *libc::__errno_location() }
}

/// Texto de erro igual ao do runit em C (libowfat/djb), pra saída bater com o original.
pub fn errstr(e: c_int) -> String {
    let s = match e {
        libc::ENOENT => "file does not exist",
        libc::EACCES => "access denied",
        libc::ENXIO => "device not configured",
        libc::EINTR => "interrupted system call",
        libc::ENOTDIR => "not a directory",
        libc::EAGAIN => "temporary failure",
        libc::EPERM => "permission denied",
        libc::ENOMEM => "out of memory",
        libc::EEXIST => "file already exists",
        libc::EBUSY => "device busy",
        libc::EISDIR => "is a directory",
        libc::EINVAL => "invalid argument",
        libc::ESRCH => "no such process",
        libc::ECHILD => "no child processes",
        libc::ENOSPC => "out of disk space",
        libc::EROFS => "read-only file system",
        libc::ELOOP => "symbolic link loop",
        libc::ENAMETOOLONG => "file name too long",
        libc::EBADF => "file descriptor not open",
        libc::ENOEXEC => "exec format error",
        libc::ETXTBSY => "text busy",
        libc::EPIPE => "broken pipe",
        _ => return std::io::Error::from_raw_os_error(e).to_string(),
    };
    s.to_string()
}

pub fn lasterr() -> String {
    errstr(errno())
}

pub fn eprint(parts: &[&str]) {
    let mut s = String::new();
    for p in parts {
        s.push_str(p);
    }
    s.push('\n');
    let _ = std::io::stderr().write_all(s.as_bytes());
}

pub fn cs(s: &str) -> CString {
    CString::new(s).unwrap_or_else(|_| CString::new("?").unwrap())
}

pub fn cs_bytes(b: &[u8]) -> CString {
    CString::new(b.to_vec()).unwrap_or_else(|_| CString::new("?").unwrap())
}

/// Segundos TAI64 como o runit grava (2^62 + 10 + unix).
pub const TAI_OFFSET: u64 = 4611686018427387914;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Taia {
    pub sec: u64,
    pub nano: u32,
}

pub fn taia_now() -> Taia {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_REALTIME, &mut ts) };
    Taia { sec: TAI_OFFSET.wrapping_add(ts.tv_sec as u64), nano: ts.tv_nsec as u32 }
}

pub fn taia_pack(t: Taia, b: &mut [u8]) {
    b[0..8].copy_from_slice(&t.sec.to_be_bytes());
    b[8..12].copy_from_slice(&t.nano.to_be_bytes());
}

pub fn taia_unpack(b: &[u8]) -> Taia {
    let mut s = [0u8; 8];
    s.copy_from_slice(&b[0..8]);
    let mut n = [0u8; 4];
    n.copy_from_slice(&b[8..12]);
    Taia { sec: u64::from_be_bytes(s), nano: u32::from_be_bytes(n) }
}

// ---------- sinais por self-pipe ----------
static SP_W: AtomicI32 = AtomicI32::new(-1);
static SP_R: AtomicI32 = AtomicI32::new(-1);

extern "C" fn sp_handler(sig: c_int) {
    let fd = SP_W.load(Ordering::Relaxed);
    if fd >= 0 {
        unsafe {
            let e = *libc::__errno_location();
            let b = sig as u8;
            libc::write(fd, &b as *const u8 as *const libc::c_void, 1);
            *libc::__errno_location() = e;
        }
    }
}

/// Cria o self-pipe e instala o handler pros sinais dados. Devolve o fd de leitura.
pub fn selfpipe(sigs: &[c_int]) -> c_int {
    let mut p = [0 as c_int; 2];
    unsafe {
        if libc::pipe2(p.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) == -1 {
            return -1;
        }
    }
    SP_R.store(p[0], Ordering::Relaxed);
    SP_W.store(p[1], Ordering::Relaxed);
    for &s in sigs {
        catch(s, sp_handler);
    }
    p[0]
}

pub fn catch(sig: c_int, h: extern "C" fn(c_int)) {
    unsafe {
        let mut sa: libc::sigaction = std::mem::zeroed();
        sa.sa_sigaction = h as usize;
        sa.sa_flags = libc::SA_RESTART;
        libc::sigemptyset(&mut sa.sa_mask);
        libc::sigaction(sig, &sa, std::ptr::null_mut());
    }
}

pub fn sig_default(sig: c_int) {
    unsafe {
        libc::signal(sig, libc::SIG_DFL);
    }
}

pub fn sig_ignore(sig: c_int) {
    unsafe {
        libc::signal(sig, libc::SIG_IGN);
    }
}

/// Lê os sinais pendentes no self-pipe.
pub fn drain(fd: c_int) -> Vec<c_int> {
    let mut out = Vec::new();
    let mut buf = [0u8; 64];
    loop {
        let n = unsafe { libc::read(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
        if n <= 0 {
            break;
        }
        for &b in &buf[..n as usize] {
            out.push(b as c_int);
        }
    }
    out
}

/// No filho: volta os sinais ao padrão e desbloqueia tudo.
pub fn child_signals_reset() {
    for s in [libc::SIGCHLD, libc::SIGTERM, libc::SIGHUP, libc::SIGINT, libc::SIGCONT, libc::SIGALRM, libc::SIGPIPE, libc::SIGQUIT, libc::SIGUSR1, libc::SIGUSR2] {
        sig_default(s);
    }
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        libc::sigprocmask(libc::SIG_SETMASK, &set, std::ptr::null_mut());
    }
}

/// argv já pronto (montado antes do fork, pra o filho não alocar).
pub struct Argv {
    _keep: Vec<CString>,
    ptrs: Vec<*const c_char>,
}

impl Argv {
    pub fn new<S: AsRef<[u8]>>(args: &[S]) -> Argv {
        let keep: Vec<CString> = args.iter().map(|a| cs_bytes(a.as_ref())).collect();
        let mut ptrs: Vec<*const c_char> = keep.iter().map(|c| c.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        Argv { _keep: keep, ptrs }
    }
    pub fn prog(&self) -> *const c_char {
        self.ptrs[0]
    }
    pub fn as_ptr(&self) -> *const *const c_char {
        self.ptrs.as_ptr()
    }
    /// execvp (procura no PATH quando não tem '/').
    pub fn execvp(&self) {
        unsafe {
            libc::execvp(self.prog(), self.as_ptr());
        }
    }
    pub fn execv(&self) {
        unsafe {
            extern "C" {
                static environ: *const *const c_char;
            }
            libc::execve(self.prog(), self.as_ptr(), environ);
        }
    }
}

pub fn exists(path: &str) -> bool {
    let c = cs(path);
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    unsafe { libc::stat(c.as_ptr(), &mut st) == 0 }
}

pub fn stat(path: &str) -> Option<libc::stat> {
    let c = cs(path);
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe { libc::stat(c.as_ptr(), &mut st) } == 0 {
        Some(st)
    } else {
        None
    }
}

pub fn open(path: &str, flags: c_int, mode: libc::mode_t) -> c_int {
    let c = cs(path);
    unsafe { libc::open(c.as_ptr(), flags | libc::O_CLOEXEC, mode as libc::c_uint) }
}

pub fn close(fd: c_int) {
    if fd >= 0 {
        unsafe {
            libc::close(fd);
        }
    }
}

pub fn chdir(path: &str) -> bool {
    let c = cs(path);
    unsafe { libc::chdir(c.as_ptr()) == 0 }
}

/// Grava arquivo de forma atômica (tmp + rename), como o runsv faz.
pub fn write_atomic(path: &str, data: &[u8]) -> Result<(), c_int> {
    let tmp = format!("{}.new", path);
    let fd = open(&tmp, libc::O_WRONLY | libc::O_CREAT | libc::O_TRUNC | libc::O_NONBLOCK, 0o644);
    if fd == -1 {
        return Err(errno());
    }
    let mut off = 0;
    while off < data.len() {
        let n = unsafe { libc::write(fd, data[off..].as_ptr() as *const libc::c_void, data.len() - off) };
        if n < 0 {
            if errno() == libc::EINTR {
                continue;
            }
            let e = errno();
            close(fd);
            return Err(e);
        }
        off += n as usize;
    }
    close(fd);
    let a = cs(&tmp);
    let b = cs(path);
    if unsafe { libc::rename(a.as_ptr(), b.as_ptr()) } == -1 {
        return Err(errno());
    }
    Ok(())
}

pub fn basename(s: &str) -> &str {
    s.rsplit('/').next().unwrap_or(s)
}

pub fn cstr_to_string(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

pub fn sleep_ms(ms: u64) {
    std::thread::sleep(std::time::Duration::from_millis(ms));
}

pub fn exit(code: c_int) -> ! {
    let _ = std::io::stdout().flush();
    unsafe { libc::_exit(code) }
}
