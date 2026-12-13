//! whereis(1) do util-linux 2.39 (misc-utils/whereis.c), licença BSD-4-Clause-UC/BSD-3-Clause.
//! Se WHEREIS_DEBUG estiver definido, passa pro C (as mensagens de depuração ficam com ele).

use crate::comum::{eprint_bytes, errno, fim, short_name, warnx, Out};
use std::ffi::CStr;

const BIN: u32 = 1 << 1;
const MAN: u32 = 1 << 2;
const SRC: u32 = 1 << 3;
const ALL: u32 = BIN | MAN | SRC;

const BINDIRS: &[&str] = &[
    "/usr/bin", "/usr/sbin", "/bin", "/sbin",
    // MULTIARCHTRIPLET do Ubuntu/Debian; num Void essas pastas não existem e somem da lista
    "/lib/x86_64-linux-gnu", "/usr/lib/x86_64-linux-gnu", "/usr/local/lib/x86_64-linux-gnu",
    "/usr/lib", "/usr/lib32", "/usr/lib64", "/etc", "/usr/etc", "/lib", "/lib32", "/lib64", "/usr/games", "/usr/games/bin",
    "/usr/games/lib", "/usr/emacs/etc", "/usr/lib/emacs/*/etc", "/usr/TeX/bin", "/usr/tex/bin", "/usr/interviews/bin/LINUX",
    "/usr/X11R6/bin", "/usr/X386/bin", "/usr/bin/X11", "/usr/X11/bin", "/usr/X11R5/bin", "/usr/local/bin", "/usr/local/sbin",
    "/usr/local/etc", "/usr/local/lib", "/usr/local/games", "/usr/local/games/bin", "/usr/local/emacs/etc", "/usr/local/TeX/bin",
    "/usr/local/tex/bin", "/usr/local/bin/X11", "/usr/contrib", "/usr/hosts", "/usr/include", "/usr/g++-include", "/usr/ucb",
    "/usr/old", "/usr/new", "/usr/local", "/usr/libexec", "/usr/share", "/opt/*/bin",
];
const MANDIRS: &[&str] = &["/usr/man/*", "/usr/share/man/*", "/usr/X386/man/*", "/usr/X11/man/*", "/usr/TeX/man/*", "/usr/interviews/man/mann", "/usr/share/info"];
const SRCDIRS: &[&str] = &["/usr/src/*", "/usr/src/lib/libc/*", "/usr/src/lib/libc/net/*", "/usr/src/ucb/pascal", "/usr/src/ucb/pascal/utilities", "/usr/src/undoc"];

struct Dir {
    typ: u32,
    dev: u64,
    ino: u64,
    path: Option<Vec<u8>>,
}

fn cstr(p: &[u8]) -> Vec<u8> {
    let mut v = p.to_vec();
    v.push(0);
    v
}

fn add_dir(ls: &mut Vec<Dir>, typ: u32, dir: &[u8]) {
    let c = cstr(dir);
    if unsafe { libc::access(c.as_ptr() as *const libc::c_char, libc::R_OK) } != 0 {
        return;
    }
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe { libc::stat(c.as_ptr() as *const libc::c_char, &mut st) } != 0 || st.st_mode & libc::S_IFMT != libc::S_IFDIR {
        return;
    }
    if ls.iter().any(|d| d.ino == st.st_ino && d.dev == st.st_dev && d.typ == typ) {
        return;
    }
    ls.push(Dir { typ, dev: st.st_dev, ino: st.st_ino, path: canonicalize(dir) });
}

fn canonicalize(p: &[u8]) -> Option<Vec<u8>> {
    if p.is_empty() {
        return None;
    }
    let c = cstr(p);
    let r = unsafe { libc::realpath(c.as_ptr() as *const libc::c_char, std::ptr::null_mut()) };
    if r.is_null() {
        return Some(p.to_vec());
    }
    let v = unsafe { CStr::from_ptr(r) }.to_bytes().to_vec();
    unsafe { libc::free(r as *mut libc::c_void) };
    Some(v)
}

/// lê os nomes de uma pasta na ordem do readdir (a mesma do C)
fn read_names(dir: &[u8]) -> Option<Vec<Vec<u8>>> {
    let c = cstr(dir);
    let d = unsafe { libc::opendir(c.as_ptr() as *const libc::c_char) };
    if d.is_null() {
        return None;
    }
    let mut v = Vec::new();
    loop {
        let e = unsafe { libc::readdir64(d) };
        if e.is_null() {
            break;
        }
        v.push(unsafe { CStr::from_ptr((*e).d_name.as_ptr()) }.to_bytes().to_vec());
    }
    unsafe { libc::closedir(d) };
    Some(v)
}

fn add_subdir(ls: &mut Vec<Dir>, typ: u32, dir: &str) {
    let Some(k) = dir.find('*') else { return };
    let base = &dir.as_bytes()[..k];
    let post = &dir.as_bytes()[k + 1..];
    let Some(names) = read_names(base) else { return };
    for n in names {
        if n == b"." || n == b".." {
            continue;
        }
        let mut p = base.to_vec();
        p.extend_from_slice(&n);
        p.extend_from_slice(post);
        if p.len() >= 4096 {
            p.truncate(4095);
        }
        add_dir(ls, typ, &p);
    }
}

fn construct(ls: &mut Vec<Dir>, typ: u32, paths: &[&str]) {
    for p in paths {
        if !p.contains('*') {
            add_dir(ls, typ, p.as_bytes());
        } else {
            add_subdir(ls, typ, p);
        }
    }
}

fn from_env(ls: &mut Vec<Dir>, typ: u32, var: &str) {
    use std::os::unix::ffi::OsStrExt;
    let Some(v) = std::env::var_os(var) else { return };
    for t in v.as_bytes().split(|&c| c == b':') {
        if !t.is_empty() {
            add_dir(ls, typ, t);
        }
    }
}

/// filename_equal() do C, com a mesma aritmética de size_t (pode dar a volta).
fn filename_equal(cp: &[u8], dp: &[u8], typ: u32, glob: bool) -> bool {
    if glob {
        let a = cstr(cp);
        let b = cstr(dp);
        return unsafe { libc::fnmatch(a.as_ptr() as *const libc::c_char, b.as_ptr() as *const libc::c_char, 0) } == 0;
    }
    if typ & SRC != 0 && dp.len() >= 2 && dp[0] == b's' && dp[1] == b'.' && filename_equal(cp, &dp[2..], typ, glob) {
        return true;
    }
    let at = |s: &[u8], k: usize| -> u8 { s.get(k).copied().unwrap_or(0) };
    let mut i: usize = dp.len();
    if typ & MAN != 0 {
        if i > 1 && dp.ends_with(b".Z") {
            i -= 2;
        } else if i > 2 && dp.ends_with(b".gz") {
            i -= 3;
        } else if i > 2 && dp.ends_with(b".xz") {
            i -= 3;
        } else if i > 3 && dp.ends_with(b".bz2") {
            i -= 4;
        } else if i > 3 && dp.ends_with(b".zst") {
            i -= 4;
        }
    }
    let (mut c, mut d) = (0usize, 0usize);
    while at(cp, c) != 0 && at(dp, d) != 0 && at(cp, c) == at(dp, d) {
        c += 1;
        d += 1;
        i = i.wrapping_sub(1);
    }
    if at(cp, c) == 0 && at(dp, d) == 0 {
        return true;
    }
    if typ & BIN == 0 && at(cp, c) == 0 {
        let x = at(dp, d);
        d += 1;
        if x == b'.' {
            i = i.wrapping_sub(1);
            while i > 0 && at(dp, d) != 0 {
                i = i.wrapping_sub(1);
                let y = at(dp, d);
                d += 1;
                if y == b'.' {
                    let a = at(dp, d);
                    d += 1;
                    if a != b'C' {
                        return false;
                    }
                    return at(dp, d) == 0;
                }
            }
            return true;
        }
    }
    false
}

struct St {
    out: Out,
    prog: Vec<u8>,
    uflag: bool,
    glob: bool,
}

fn lookup(s: &mut St, pattern: &[u8], ls: &[Dir], want: u32) {
    let p = match pattern.iter().rposition(|&c| c == b'/') {
        Some(k) => &pattern[k + 1..],
        None => pattern,
    };
    let mut pat = p.to_vec();
    if pat.len() > 4095 {
        pat.truncate(4095);
    }
    if !s.uflag {
        s.out.put(&pat);
        s.out.byte(b':');
    }
    let mut count = 0;
    let mut wait: Option<Vec<u8>> = None;
    for d in ls {
        let Some(path) = &d.path else { continue };
        if d.typ & want == 0 {
            continue;
        }
        let Some(names) = read_names(path) else { continue };
        for n in names {
            if !filename_equal(&pat, &n, d.typ, s.glob) {
                continue;
            }
            if s.uflag && count == 0 {
                let mut w = path.clone();
                w.push(b'/');
                w.extend_from_slice(&n);
                wait = Some(w);
            } else if s.uflag && count == 1 && wait.is_some() {
                s.out.put(&pat);
                s.out.put(b": ");
                s.out.put(wait.as_ref().unwrap());
                s.out.byte(b' ');
                s.out.put(path);
                s.out.byte(b'/');
                s.out.put(&n);
                wait = None;
            } else {
                s.out.byte(b' ');
                s.out.put(path);
                s.out.byte(b'/');
                s.out.put(&n);
            }
            count += 1;
        }
    }
    if !s.uflag || count > 1 {
        s.out.byte(b'\n');
    }
}

fn list(s: &mut St, ls: &[Dir]) {
    for d in ls {
        if let Some(p) = &d.path {
            s.out.put(match d.typ {
                BIN => b"bin: ",
                MAN => b"man: ",
                _ => b"src: ",
            });
            s.out.put(p);
            s.out.byte(b'\n');
        }
    }
}

fn bad(s: &mut St, msg: &[u8]) -> ! {
    warnx(&s.prog, msg);
    let mut m = b"Try '".to_vec();
    m.extend_from_slice(&s.prog);
    m.extend_from_slice(b" --help' for more information.\n");
    eprint_bytes(&m);
    let p = s.prog.clone();
    fim(&mut s.out, &p, 1, 1)
}

fn usage(s: &mut St) -> ! {
    let p = String::from_utf8_lossy(&s.prog).into_owned();
    let u = format!("\nUsage:\n {} [options] [-BMS <dir>... -f] <name>\n\nLocate the binary, source, and manual-page files for a command.\n\nOptions:\n -b         search only for binaries\n -B <dirs>  define binaries lookup path\n -m         search only for manuals and infos\n -M <dirs>  define man and info lookup path\n -s         search only for sources\n -S <dirs>  define sources lookup path\n -f         terminate <dirs> argument list\n -u         search for unusual entries\n -g         interpret name as glob (pathnames pattern)\n -l         output effective lookup paths\n\n -h, --help     display this help\n -V, --version  display version\n\nFor more details see whereis(1).\n", p);
    s.out.put(u.as_bytes());
    let pr = s.prog.clone();
    fim(&mut s.out, &pr, 0, 1)
}

fn version(s: &mut St) -> ! {
    let pr = s.prog.clone();
    s.out.put(&pr);
    s.out.put(b" from util-linux 2.39.3 (nula-utillinux 0.1.0)\n");
    fim(&mut s.out, &pr, 0, 1)
}

/// construct_dirlist_from_argv: pega pastas até um argumento que começa com '-'.
fn from_argv(ls: &mut Vec<Dir>, idx: &mut usize, argv: &[Vec<u8>], typ: u32) {
    let mut i = *idx;
    while i < argv.len() {
        if argv[i].first() == Some(&b'-') {
            break;
        }
        add_dir(ls, typ, &argv[i]);
        *idx = i;
        i += 1;
    }
}

pub fn main(argv: Vec<Vec<u8>>) -> i32 {
    if std::env::var_os("WHEREIS_DEBUG").is_some() {
        crate::comum::repassa_c("whereis", &argv);
    }
    let prog = short_name(&argv[0]);
    let mut s = St { out: Out::new(), prog, uflag: false, glob: false };
    let argc = argv.len();
    if argc <= 1 {
        bad(&mut s, b"not enough arguments");
    }
    if argv[1] == b"--help" {
        usage(&mut s);
    }
    if argv[1] == b"--version" {
        version(&mut s);
    }
    let mut ls: Vec<Dir> = Vec::new();
    construct(&mut ls, BIN, BINDIRS);
    from_env(&mut ls, BIN, "PATH");
    construct(&mut ls, MAN, MANDIRS);
    from_env(&mut ls, MAN, "MANPATH");
    construct(&mut ls, SRC, SRCDIRS);
    let mut want = ALL;
    let mut resetable = false;
    let mut f_missing = false;
    let mut i = 1;
    while i < argc {
        let arg = &argv[i];
        let arg_i = i;
        if arg.first() != Some(&b'-') {
            lookup(&mut s, arg, &ls, want);
            resetable = true;
            i += 1;
            continue;
        }
        let mut k = 1;
        while k < arg.len() {
            let c = arg[k];
            let next_nonempty = k + 1 < arg.len();
            match c {
                b'f' => f_missing = false,
                b'u' => {
                    s.uflag = true;
                    f_missing = false;
                }
                b'B' | b'M' | b'S' => {
                    if next_nonempty {
                        bad(&mut s, b"bad usage");
                    }
                    let typ = match c {
                        b'B' => BIN,
                        b'M' => MAN,
                        _ => SRC,
                    };
                    i += 1;
                    ls.retain(|d| d.typ & typ == 0);
                    from_argv(&mut ls, &mut i, &argv, typ);
                    f_missing = true;
                }
                b'b' | b'm' | b's' => {
                    if resetable {
                        want = ALL;
                        resetable = false;
                    }
                    let t = match c {
                        b'b' => BIN,
                        b'm' => MAN,
                        _ => SRC,
                    };
                    want = if want == ALL { t } else { want | t };
                    f_missing = false;
                }
                b'l' => {
                    let l = std::mem::take(&mut ls);
                    list(&mut s, &l);
                    ls = l;
                }
                b'g' => s.glob = true,
                b'V' => version(&mut s),
                b'h' => usage(&mut s),
                _ => bad(&mut s, b"bad usage"),
            }
            if arg_i < i {
                break;
            }
            k += 1;
        }
        i += 1;
    }
    let _ = errno;
    if f_missing {
        warnx(&s.prog, b"option -f is missing");
        let p = s.prog.clone();
        fim(&mut s.out, &p, 1, 1);
    }
    let p = s.prog.clone();
    fim(&mut s.out, &p, 0, 1)
}
