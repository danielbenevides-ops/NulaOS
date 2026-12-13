//! Saída pelo stdio da própria libc (o mesmo FILE* que o C usa), pra que o buffer do stdout, a
//! ordem entre stdout e stderr e os erros de escrita fiquem iguais aos do procps-ng.
//! Usado por sysctl, pidof, pmap e w.

use std::ffi::CStr;

extern "C" {
    static mut stdout: *mut libc::FILE;
    static mut stderr: *mut libc::FILE;
    fn __fpending(f: *mut libc::FILE) -> libc::size_t;
}

static mut PROG: Vec<u8> = Vec::new();
static mut PROG_FULL: Vec<u8> = Vec::new();
static mut ERR_FAIL: bool = false;

/// Guarda o nome curto (program_invocation_short_name) e o nome completo (argv[0]).
pub fn init(argv0: &[u8]) {
    let short = argv0.rsplit(|&c| c == b'/').next().unwrap_or(argv0).to_vec();
    unsafe {
        PROG = short;
        PROG_FULL = argv0.to_vec();
        libc::setlocale(libc::LC_ALL, b"\0".as_ptr() as *const libc::c_char);
    }
}

/// Faz o program_invocation_name virar o nome curto (o que sysctl, pmap etc. fazem no main).
pub fn short_name_everywhere() {
    unsafe {
        PROG_FULL = (*std::ptr::addr_of!(PROG)).clone();
    }
}

pub fn prog() -> &'static [u8] {
    unsafe { &*std::ptr::addr_of!(PROG) }
}

pub fn out(b: &[u8]) {
    if !b.is_empty() {
        unsafe { libc::fwrite(b.as_ptr() as *const _, 1, b.len(), stdout) };
    }
}

/// printf(fmt, s1, s2...) da libc com strings (cortadas no NUL, como o %s do C). Usar a mesma
/// chamada do C garante que o buffer do stdout se divide igual (importa com /dev/full).
pub fn pf(fmt: &'static [u8], a: &[&[u8]]) {
    let c: Vec<std::ffi::CString> = a.iter().map(|x| cstr(x)).collect();
    let f = fmt.as_ptr() as *const libc::c_char;
    unsafe {
        match c.len() {
            0 => libc::fprintf(stdout, f),
            1 => libc::fprintf(stdout, f, c[0].as_ptr()),
            2 => libc::fprintf(stdout, f, c[0].as_ptr(), c[1].as_ptr()),
            _ => libc::fprintf(stdout, f, c[0].as_ptr(), c[1].as_ptr(), c[2].as_ptr()),
        }
    };
}

/// fputs(s, stdout)
pub fn fputs(s: &[u8]) {
    let c = cstr(s);
    unsafe { libc::fputs(c.as_ptr(), stdout) };
}

/// puts(s): o gcc troca printf("%s\n", s) por puts, que escreve diferente quando s passa do buffer.
pub fn puts(s: &[u8]) {
    let c = cstr(s);
    unsafe { libc::puts(c.as_ptr()) };
}

pub fn outc(c: u8) {
    unsafe { libc::fputc(c as i32, stdout) };
}

pub fn err(b: &[u8]) {
    if !b.is_empty() {
        let n = unsafe { libc::fwrite(b.as_ptr() as *const _, 1, b.len(), stderr) };
        if n < b.len() {
            unsafe { ERR_FAIL = true };
        }
    }
}

pub fn errno() -> i32 {
    unsafe { *libc::__errno_location() }
}

pub fn set_errno(e: i32) {
    unsafe { *libc::__errno_location() = e };
}

pub fn strerror(e: i32) -> Vec<u8> {
    unsafe { CStr::from_ptr(libc::strerror(e)).to_bytes().to_vec() }
}

/// warnx(3): "prog: msg\n"
pub fn warnx(msg: &[u8]) {
    let mut v = prog().to_vec();
    v.extend_from_slice(b": ");
    err(&v);
    err(msg);
    err(b"\n");
}

/// warn(3): "prog: msg: strerror(e)\n"
pub fn warn(msg: &[u8], e: i32) {
    let mut v = prog().to_vec();
    v.extend_from_slice(b": ");
    err(&v);
    err(msg);
    let mut t = b": ".to_vec();
    t.extend_from_slice(&strerror(e));
    t.push(b'\n');
    err(&t);
}

/// fflush(stdout), pra quem precisa (ex.: antes de error(3)).
pub fn flush() {
    unsafe { libc::fflush(stdout) };
}

/// close_stdout do procps (roda no atexit) e depois a saída com `rc`.
pub fn exit(rc: i32) -> ! {
    unsafe {
        let pending = __fpending(stdout) != 0;
        let prev_fail = libc::ferror(stdout) != 0;
        let fclose_fail = libc::fclose(stdout) != 0;
        let mut e = errno();
        if prev_fail || (fclose_fail && (pending || e != libc::EBADF)) {
            if !fclose_fail && e != libc::EPIPE {
                e = 0;
            }
            if e != libc::EPIPE {
                // error(0, errno, "write error"): usa o program_invocation_name
                let mut m = (*std::ptr::addr_of!(PROG_FULL)).clone();
                m.extend_from_slice(b": write error");
                if e != 0 {
                    m.extend_from_slice(b": ");
                    m.extend_from_slice(&strerror(e));
                }
                m.push(b'\n');
                err(&m);
                libc::_exit(1);
            }
        }
        let ep = __fpending(stderr) != 0;
        let ef = libc::ferror(stderr) != 0 || ERR_FAIL;
        let ec = libc::fclose(stderr) != 0;
        let e2 = errno();
        if ef || (ec && (ep || e2 != libc::EBADF)) {
            libc::_exit(1);
        }
        libc::_exit(rc);
    }
}

/// errx(3): avisa e sai (passando pelo close_stdout).
pub fn errx(rc: i32, msg: &[u8]) -> ! {
    warnx(msg);
    exit(rc)
}

pub fn cstr(b: &[u8]) -> std::ffi::CString {
    // memchr da libc (vetorizado) e sem a segunda varredura do CString::new: é chamado pra cada
    // linha impressa, e no `sysctl -a` isso pesava.
    let end = unsafe {
        let p = libc::memchr(b.as_ptr() as *const _, 0, b.len());
        if p.is_null() { b.len() } else { p as usize - b.as_ptr() as usize }
    };
    let mut v = Vec::with_capacity(end + 1);
    v.extend_from_slice(&b[..end]);
    unsafe { std::ffi::CString::from_vec_unchecked(v) }
}
