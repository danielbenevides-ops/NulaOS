//! nula-mountpoint: o mountpoint do util-linux reescrito em Rust (NulaOS).
//!
//! Mesma saída, mesmos códigos de saída (0, 1 e 32) e a mesma busca do libmount: o caminho é
//! comparado com os pontos de montagem do /proc/self/mountinfo de trás pra frente, primeiro como
//! veio, depois absoluto (se for relativo), depois canônico (realpath). Sem mountinfo legível,
//! cai no jeito antigo: compara o st_dev com o do "..". Não carrega libmount, libblkid nem
//! libselinux, que é de onde vem o ganho (os scripts de boot do Void chamam `mountpoint -q`
//! várias vezes).

// print!/println!/eprint!/eprintln! sem panic (ver saida.rs). Ficam antes dos módulos.
#[allow(unused_macros)]
macro_rules! eprint {
    ($($t:tt)*) => { $crate::saida::err(format!($($t)*).as_bytes()) };
}
#[allow(unused_macros)]
macro_rules! eprintln {
    () => { $crate::saida::err(b"\n") };
    ($($t:tt)*) => {{
        let mut s = format!($($t)*);
        s.push('\n');
        $crate::saida::err(s.as_bytes());
    }};
}
#[allow(unused_macros)]
macro_rules! print {
    ($($t:tt)*) => { $crate::saida::out(format_args!($($t)*)) };
}
#[allow(unused_macros)]
macro_rules! println {
    () => { $crate::saida::out(format_args!("\n")) };
    ($($t:tt)*) => { $crate::saida::out(format_args!("{}\n", format_args!($($t)*))) };
}
mod saida;
mod getopt;

use getopt::{Ev, Getopt, Has, LongOpt};
use std::ffi::{CStr, CString, OsStr};
use std::io::Write;
use std::os::unix::ffi::OsStrExt;

const NOFOLLOW: i32 = 256;
const LONGOPTS: [LongOpt; 6] = [
    LongOpt { name: "quiet", has: Has::No, val: b'q' as i32 },
    LongOpt { name: "nofollow", has: Has::No, val: NOFOLLOW },
    LongOpt { name: "fs-devno", has: Has::No, val: b'd' as i32 },
    LongOpt { name: "devno", has: Has::No, val: b'x' as i32 },
    LongOpt { name: "help", has: Has::No, val: b'h' as i32 },
    LongOpt { name: "version", has: Has::No, val: b'V' as i32 },
];

static mut PROG: String = String::new();
fn prog() -> &'static str {
    unsafe { &*std::ptr::addr_of!(PROG) }
}

static mut WERR: Option<i32> = None;

/// Escreve no stdout guardando o primeiro erro, pra o finish avisar como o close_stdout do C.
fn out(b: &[u8]) {
    if let Err(e) = std::io::stdout().write_all(b) {
        unsafe {
            if (*std::ptr::addr_of!(WERR)).is_none() {
                WERR = Some(e.raw_os_error().unwrap_or(0));
            }
        }
    }
}

/// close_stdout_atexit do util-linux.
fn finish(rc: i32) -> ! {
    let r = match unsafe { *std::ptr::addr_of!(WERR) } {
        Some(n) => Err(std::io::Error::from_raw_os_error(n)),
        None => std::io::stdout().flush(),
    };
    if let Err(e) = r {
        if e.raw_os_error() != Some(libc::EPIPE) {
            match e.raw_os_error() {
                Some(n) if n != 0 => eprintln!("{}: write error: {}", prog(), strerror(n)),
                _ => eprintln!("{}: write error", prog()),
            }
            std::process::exit(1);
        }
    }
    // segunda metade do close_stdout: escrita no stderr que falhou -> saída 1
    if saida::ERR_FALHOU.load(std::sync::atomic::Ordering::Relaxed) {
        std::process::exit(1);
    }
    std::process::exit(rc);
}

fn ewrite(parts: &[&[u8]]) {
    let mut v = Vec::new();
    for p in parts {
        v.extend_from_slice(p);
    }
    saida::err(&v);
}

fn strerror(e: i32) -> String {
    unsafe { CStr::from_ptr(libc::strerror(e)).to_string_lossy().into_owned() }
}

fn try_help() -> ! {
    eprintln!("Try '{} --help' for more information.", prog());
    finish(1);
}

fn usage() -> ! {
    let t = include_str!("help.txt").replace(" mountpoint ", &format!(" {} ", prog()));
    out(t.as_bytes());
    finish(0);
}

/// Desfaz o \ooo do mountinfo (unmangle do libmount).
fn unmangle(s: &[u8]) -> Vec<u8> {
    let mut o = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if s[i] == b'\\'
            && i + 3 < s.len()
            && (b'0'..=b'7').contains(&s[i + 1])
            && (b'0'..=b'7').contains(&s[i + 2])
            && (b'0'..=b'7').contains(&s[i + 3])
        {
            o.push(((s[i + 1] - b'0') << 6) | ((s[i + 2] - b'0') << 3) | (s[i + 3] - b'0'));
            i += 4;
        } else {
            o.push(s[i]);
            i += 1;
        }
    }
    o
}

struct Fs {
    target: Vec<u8>,
    maj: u32,
    min: u32,
}

fn read_mountinfo() -> Option<Vec<Fs>> {
    let data = std::fs::read("/proc/self/mountinfo").ok()?;
    let mut v = Vec::new();
    for line in data.split(|&b| b == b'\n') {
        let f: Vec<&[u8]> = line.split(|&b| b == b' ').filter(|x| !x.is_empty()).collect();
        if f.len() < 5 {
            continue;
        }
        let mm = f[2];
        let c = match mm.iter().position(|&b| b == b':') {
            Some(c) => c,
            None => continue,
        };
        let num = |x: &[u8]| std::str::from_utf8(x).ok().and_then(|s| s.parse::<u32>().ok());
        let (maj, min) = match (num(&mm[..c]), num(&mm[c + 1..])) {
            (Some(a), Some(b)) => (a, b),
            _ => continue,
        };
        let mut target = unmangle(f[4]);
        if target.len() > 10 && target.ends_with(b" (deleted)") {
            target.truncate(target.len() - 10);
        }
        v.push(Fs { target, maj, min });
    }
    Some(v)
}

/// next_path_segment do util-linux: pula barras repetidas e devolve o próximo "/nome".
fn next_seg(s: &[u8]) -> Option<&[u8]> {
    let mut st = 0;
    while st + 1 < s.len() && s[st] == b'/' && s[st + 1] == b'/' {
        st += 1;
    }
    if st >= s.len() {
        return None;
    }
    let mut e = st + 1;
    while e < s.len() && s[e] != b'/' {
        e += 1;
    }
    Some(&s[st..e])
}

/// ul_streq_paths: compara caminhos ignorando barras repetidas e a barra do fim.
fn streq_paths(mut a: &[u8], mut b: &[u8]) -> bool {
    loop {
        let sa = next_seg(a);
        let sb = next_seg(b);
        let la = sa.map_or(0, |x| x.len());
        let lb = sb.map_or(0, |x| x.len());
        if la + lb == 0 {
            return true;
        }
        if la + lb == 1 && (sa.map_or(false, |x| x[0] == b'/') || sb.map_or(false, |x| x[0] == b'/')) {
            return true;
        }
        let (Some(x), Some(y)) = (sa, sb) else { return false };
        if x != y {
            return false;
        }
        a = &a[(x.as_ptr() as usize - a.as_ptr() as usize) + x.len()..];
        b = &b[(y.as_ptr() as usize - b.as_ptr() as usize) + y.len()..];
    }
}

fn getcwd() -> Option<Vec<u8>> {
    let mut buf = vec![0u8; libc::PATH_MAX as usize];
    let r = unsafe { libc::getcwd(buf.as_mut_ptr() as *mut libc::c_char, buf.len()) };
    if r.is_null() {
        return None;
    }
    let n = buf.iter().position(|&b| b == 0).unwrap_or(0);
    buf.truncate(n);
    Some(buf)
}

/// absolute_path do util-linux (só pra caminho relativo).
fn absolute(p: &[u8]) -> Option<Vec<u8>> {
    let cwd = getcwd()?;
    let p: &[u8] = if p.starts_with(b"./") {
        &p[2..]
    } else if p == b"." {
        b""
    } else {
        p
    };
    if p.is_empty() {
        return Some(cwd);
    }
    let mut r = cwd;
    r.push(b'/');
    r.extend_from_slice(p);
    Some(r)
}

/// canonicalize_path do util-linux: realpath, ou o próprio caminho se falhar.
fn canonical(p: &[u8]) -> Vec<u8> {
    let c = match CString::new(p) {
        Ok(c) => c,
        Err(_) => return p.to_vec(),
    };
    let r = unsafe { libc::realpath(c.as_ptr(), std::ptr::null_mut()) };
    if r.is_null() {
        return p.to_vec();
    }
    let v = unsafe { CStr::from_ptr(r).to_bytes().to_vec() };
    unsafe { libc::free(r as *mut libc::c_void) };
    // /dev/dm-N vira /dev/mapper/<nome>, como no util-linux
    if let Some(n) = v.strip_prefix(b"/dev/dm-") {
        if !n.is_empty() && n.iter().all(|b| b.is_ascii_digit()) {
            let mut sp = b"/sys/block/dm-".to_vec();
            sp.extend_from_slice(n);
            sp.extend_from_slice(b"/dm/name");
            if let Ok(mut name) = std::fs::read(OsStr::from_bytes(&sp)) {
                while name.last() == Some(&b'\n') {
                    name.pop();
                }
                if !name.is_empty() {
                    let mut m = b"/dev/mapper/".to_vec();
                    m.extend_from_slice(&name);
                    return m;
                }
            }
        }
    }
    v
}

/// mnt_table_find_target com MNT_ITER_BACKWARD e cache de caminhos.
fn find_target(tb: &[Fs], path: &[u8]) -> Option<(u32, u32)> {
    if path.is_empty() {
        return None;
    }
    let look = |p: &[u8]| tb.iter().rev().find(|f| streq_paths(&f.target, p)).map(|f| (f.maj, f.min));
    if let Some(r) = look(path) {
        return Some(r);
    }
    if path[0] != b'/' {
        if let Some(a) = absolute(path) {
            if let Some(r) = look(&a) {
                return Some(r);
            }
        }
    }
    look(&canonical(path))
}

fn stat(p: &[u8], nofollow: bool) -> Result<libc::stat, i32> {
    let c = CString::new(p).map_err(|_| libc::ENOENT)?;
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    let r = unsafe {
        if nofollow {
            libc::lstat(c.as_ptr(), &mut st)
        } else {
            libc::stat(c.as_ptr(), &mut st)
        }
    };
    if r != 0 {
        return Err(std::io::Error::last_os_error().raw_os_error().unwrap_or(0));
    }
    Ok(st)
}

/// Jeito antigo, sem /proc: é ponto de montagem se o ".." está em outro sistema de arquivos
/// ou é o mesmo inode (a raiz).
fn fallback(path: &[u8], st: &libc::stat) -> Option<(u32, u32)> {
    let cn = canonical(path);
    let mut buf = cn;
    buf.extend_from_slice(b"/..");
    if buf.len() >= libc::PATH_MAX as usize {
        return None;
    }
    let pst = stat(&buf, false).ok()?;
    if st.st_dev != pst.st_dev || st.st_ino == pst.st_ino {
        return Some((libc::major(st.st_dev), libc::minor(st.st_dev)));
    }
    None
}

fn main() {
    let args: Vec<Vec<u8>> = std::env::args_os().map(|a| a.as_bytes().to_vec()).collect();
    let a0 = String::from_utf8_lossy(&args[0]).into_owned();
    unsafe {
        PROG = a0.rsplit('/').next().unwrap_or(&a0).to_string();
        libc::setlocale(libc::LC_ALL, b"\0".as_ptr() as *const libc::c_char);
        libc::signal(libc::SIGPIPE, libc::SIG_DFL); // como o C (a std do Rust ignora o SIGPIPE)
    }
    let (mut quiet, mut nofollow, mut fs_devno, mut dev_devno) = (false, false, false, false);
    let mut g = Getopt::new(&args, b"qdxhV", &LONGOPTS);
    while let Some(ev) = g.next() {
        match ev {
            Ev::Opt(c, _) if c == b'q' as i32 => quiet = true,
            Ev::Opt(c, _) if c == NOFOLLOW => nofollow = true,
            Ev::Opt(c, _) if c == b'd' as i32 => fs_devno = true,
            Ev::Opt(c, _) if c == b'x' as i32 => dev_devno = true,
            Ev::Opt(c, _) if c == b'h' as i32 => usage(),
            Ev::Opt(c, _) if c == b'V' as i32 => {
                out(format!("{} (nula-mountpoint) {}, compatível com o mountpoint do util-linux\n", prog(), env!("CARGO_PKG_VERSION")).as_bytes());
                finish(0);
            }
            _ => try_help(),
        }
    }
    if g.positional.len() != 1 {
        eprintln!("{}: bad usage", prog());
        try_help();
    }
    if nofollow && dev_devno {
        eprintln!("{}: --devno and --nofollow are mutually exclusive", prog());
        finish(1);
    }
    let path = g.positional[0].clone();
    let st = match stat(&path, nofollow) {
        Ok(s) => s,
        Err(e) => {
            if !quiet {
                ewrite(&[prog().as_bytes(), b": ", &path, b": ", strerror(e).as_bytes(), b"\n"]);
            }
            finish(1);
        }
    };
    if dev_devno {
        if st.st_mode & libc::S_IFMT != libc::S_IFBLK {
            if !quiet {
                ewrite(&[prog().as_bytes(), b": ", &path, b": not a block device\n"]);
            }
            finish(32);
        }
        out(format!("{}:{}\n", libc::major(st.st_rdev), libc::minor(st.st_rdev)).as_bytes());
        finish(0);
    }
    let is_lnk = st.st_mode & libc::S_IFMT == libc::S_IFLNK;
    let dev = if nofollow && is_lnk {
        None
    } else {
        match read_mountinfo() {
            Some(tb) => find_target(&tb, &path),
            None => fallback(&path, &st),
        }
    };
    match dev {
        None => {
            if !quiet {
                out(&[&path[..], b" is not a mountpoint\n"].concat());
            }
            finish(32);
        }
        Some((ma, mi)) => {
            if fs_devno {
                out(format!("{}:{}\n", ma, mi).as_bytes());
            } else if !quiet {
                out(&[&path[..], b" is a mountpoint\n"].concat());
            }
            finish(0);
        }
    }
}
