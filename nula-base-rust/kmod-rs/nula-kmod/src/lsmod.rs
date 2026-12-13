//! lsmod (tools/lsmod.c): lista os módulos de /proc/modules com tamanho, uso e quem usa.

use crate::base::*;
use crate::ctx::Ctx;

const F: &str = "libkmod/libkmod-module.c";

/// fgets() com buffer de 4096: pedaços de até 4095 bytes, terminando no '\n'.
fn fgets_chunks(data: &[u8]) -> Vec<&[u8]> {
    let mut v = Vec::new();
    let mut p = 0;
    while p < data.len() {
        let lim = (p + 4095).min(data.len());
        let end = match data[p..lim].iter().position(|&c| c == b'\n') {
            Some(k) => p + k + 1,
            None => lim,
        };
        v.push(&data[p..end]);
        p = end;
    }
    v
}

fn read_proc_modules() -> Result<Vec<u8>, i32> {
    let c = b"/proc/modules\0";
    let fd = unsafe { libc::open(c.as_ptr() as *const libc::c_char, libc::O_RDONLY | libc::O_CLOEXEC) };
    if fd < 0 {
        return Err(errno());
    }
    let mut v = Vec::new();
    let mut buf = vec![0u8; 65536];
    loop {
        let r = unsafe { libc::read(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
        if r < 0 {
            if errno() == libc::EINTR {
                continue;
            }
            break;
        }
        if r == 0 {
            break;
        }
        v.extend_from_slice(&buf[..r as usize]);
    }
    unsafe { libc::close(fd) };
    Ok(v)
}

/// kmod_module_new_from_loaded(). Devolve só os nomes normalizados: o lsmod não usa mais nada do
/// kmod_module, e guardar o módulo inteiro custava uns 300 bytes por módulo de pico de memória.
/// (Nome repetido no /proc/modules sai repetido, como no C, que devolve o mesmo módulo duas vezes.)
fn new_from_loaded(ctx: &mut Ctx) -> Result<Vec<Vec<u8>>, i32> {
    let data = match read_proc_modules() {
        Ok(d) => d,
        Err(e) => {
            ctx.kerr(F, 1762, "kmod_module_new_from_loaded", &fmtb!("could not open /proc/modules: ", strerror(e), "\n"));
            return Err(-e);
        }
    };
    let chunks = fgets_chunks(&data);
    let mut list = Vec::new();
    let mut i = 0;
    while i < chunks.len() {
        let line = cstr(chunks[i]);
        let mut sp = 0;
        match strtok(line, &mut sp, b" \t") {
            None => {
                ctx.kerr(F, 1775, "kmod_module_new_from_loaded", &fmtb!("could not get module from name '(null)': ", strerror(ENOENT), "\n"));
            }
            Some(name) => list.push(modname_normalize(name)),
        }
        // eat_line: o resto de uma linha longa
        let mut cur = chunks[i];
        i += 1;
        loop {
            let l = cstr(cur);
            if l.last() == Some(&b'\n') || l.is_empty() {
                break;
            }
            if i >= chunks.len() {
                break;
            }
            cur = chunks[i];
            i += 1;
        }
    }
    Ok(list)
}

fn sys_size(ctx: &Ctx, name: &[u8]) -> i64 {
    let d = fmtb!("/sys/module/", name);
    let cd = cs(&d);
    let dfd = unsafe { libc::open(cd.as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC) };
    if dfd < 0 {
        return -(errno() as i64);
    }
    let cfd = unsafe { libc::openat(dfd, b"coresize\0".as_ptr() as *const libc::c_char, libc::O_RDONLY | libc::O_CLOEXEC) };
    let mut size: i64 = -(ENOENT as i64);
    if cfd >= 0 {
        let r = read_fd_str(cfd, 32);
        unsafe { libc::close(cfd) };
        match r.ok().and_then(|b| parse_str_long(&b, 10)) {
            Some(v) => size = v,
            None => {
                // read_str_long() zera o valor antes de falhar
                size = 0;
                ctx.kerr(F, 1927, "kmod_module_get_size", &fmtb!("failed to read coresize from ", &d, "\n"))
            }
        }
        unsafe { libc::close(dfd) };
        return size;
    }
    // sem coresize: procura em /proc/modules
    let data = match read_proc_modules() {
        Ok(d) => d,
        Err(e) => {
            ctx.kerr(F, 1936, "kmod_module_get_size", &fmtb!("could not open /proc/modules: ", strerror(e), "\n"));
            unsafe { libc::close(dfd) };
            return -(e as i64);
        }
    };
    let chunks = fgets_chunks(&data);
    let mut lineno = 0;
    let mut i = 0;
    while i < chunks.len() {
        let line = cstr(chunks[i]);
        lineno += 1;
        let mut sp = 0;
        let tok = strtok(line, &mut sp, b" \t");
        if tok == Some(name) {
            match strtok(line, &mut sp, b" \t") {
                None => {
                    ctx.kerr(F, 1953, "kmod_module_get_size", &fmtb!("invalid line format at /proc/modules:", lineno as i32, "\n"));
                }
                Some(t) => {
                    // strtol + "*endptr != '\0'"
                    let mut ok = !t.is_empty();
                    let mut k = 0;
                    let tt = t;
                    while k < tt.len() && is_space(tt[k]) {
                        k += 1;
                    }
                    if k < tt.len() && (tt[k] == b'+' || tt[k] == b'-') {
                        k += 1;
                    }
                    let ds = k;
                    while k < tt.len() && tt[k].is_ascii_digit() {
                        k += 1;
                    }
                    if k == ds || k != tt.len() {
                        ok = false;
                    }
                    if !ok {
                        ctx.kerr(F, 1960, "kmod_module_get_size", &fmtb!("invalid line format at /proc/modules:", lineno as i32, "\n"));
                    } else {
                        let s = std::str::from_utf8(tt).unwrap_or("0");
                        size = s.parse::<i64>().unwrap_or(if s.starts_with('-') { i64::MIN } else { i64::MAX });
                    }
                }
            }
            break;
        }
        let mut cur = chunks[i];
        i += 1;
        loop {
            let l = cstr(cur);
            if l.last() == Some(&b'\n') || l.is_empty() || i >= chunks.len() {
                break;
            }
            cur = chunks[i];
            i += 1;
        }
    }
    unsafe { libc::close(dfd) };
    size
}

pub(crate) fn sys_refcnt(ctx: &Ctx, name: &[u8]) -> i32 {
    let p = fmtb!("/sys/module/", name, "/refcnt");
    let c = cs(&p);
    let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC) };
    if fd < 0 {
        return -errno();
    }
    let r = read_fd_str(fd, 32);
    unsafe { libc::close(fd) };
    let r = match r {
        Err(e) => Err(e),
        Ok(b) => parse_str_long(&b, 10).ok_or(EINVAL),
    };
    match r {
        Ok(v) => v as i32,
        Err(e) => {
            ctx.kerr(F, 2008, "kmod_module_get_refcnt", &fmtb!("could not read integer from '", &p, "': '", strerror(e), "'\n"));
            -e
        }
    }
}

/// kmod_module_get_holders(): None = erro (o C devolve NULL)
pub(crate) fn sys_holders(ctx: &mut Ctx, name: &[u8]) -> Vec<Vec<u8>> {
    let d = fmtb!("/sys/module/", name, "/holders");
    let c = cs(&d);
    let dir = unsafe { libc::opendir(c.as_ptr()) };
    if dir.is_null() {
        let e = errno();
        ctx.kerr(F, 2039, "kmod_module_get_holders", &fmtb!("could not open '", &d, "': ", strerror(e), "\n"));
        return Vec::new();
    }
    let mut v = Vec::new();
    loop {
        let ent = unsafe { libc::readdir(dir) };
        if ent.is_null() {
            break;
        }
        let n = unsafe { std::ffi::CStr::from_ptr((*ent).d_name.as_ptr()) }.to_bytes();
        if n == b"." || n == b".." {
            continue;
        }
        v.push(modname_normalize(n));
    }
    unsafe { libc::closedir(dir) };
    v
}

#[cfg(not(feature = "kmod34"))]
pub fn main(args: &[&[u8]]) -> i32 {
    if args.len() != 1 {
        err(&fmtb!("Usage: ", args[0], "\n"));
        return 1;
    }
    let mut ctx = match Ctx::new(None, Some(&[])) {
        Some(c) => c,
        None => {
            err(b"Error: kmod_new() failed!\n");
            return 1;
        }
    };
    let list = match new_from_loaded(&mut ctx) {
        Ok(l) => l,
        Err(e) => {
            err(&fmtb!("Error: could not get list of modules: ", strerror(-e), "\n"));
            return 1;
        }
    };
    lista(&mut ctx, &list)
}

/// kmod 34: lsmod ganhou getopt (-s, -v, -V, -h) e manda as mensagens da libkmod pelo log da ferramenta.
#[cfg(feature = "kmod34")]
pub fn main(args: &[&[u8]]) -> i32 {
    use crate::getopt::{Ev, Getopt, Has, LongOpt};
    const LONG: &[LongOpt] = &[
        LongOpt { name: "syslog", has: Has::No, val: b's' as i32 },
        LongOpt { name: "verbose", has: Has::No, val: b'v' as i32 },
        LongOpt { name: "version", has: Has::No, val: b'V' as i32 },
        LongOpt { name: "help", has: Has::No, val: b'h' as i32 },
    ];
    let mut verbose = LOG_ERR;
    let mut g = Getopt::new(args, b"svVh", LONG);
    while let Some(ev) = g.next() {
        match ev {
            Ev::Err => return 1,
            Ev::Opt(c, _) => match c as u8 {
                // syslog: fica com o C
                b's' => crate::passthrough(args),
                b'v' => verbose += 1,
                b'h' => {
                    out(&fmtb!(
                        "Usage:\n\t", prog(), " [options]\nOptions:\n",
                        "\t-s, --syslog      print to syslog, not stderr\n",
                        "\t-v, --verbose     enables more messages\n",
                        "\t-V, --version     show version\n",
                        "\t-h, --help        show this help\n"
                    ));
                    return 0;
                }
                b'V' => {
                    crate::modinfo::print_version();
                    return 0;
                }
                _ => return 1,
            },
        }
    }
    // com -vvv o C imprime o endereço da função de log: fica com o C
    if verbose >= LOG_INFO {
        crate::passthrough(args);
    }
    if !g.rest().is_empty() {
        terr!("too many arguments provided.\n");
        return 1;
    }
    let mut ctx = match Ctx::new(None, Some(&[])) {
        Some(c) => c,
        None => {
            terr!("kmod_new() failed!\n");
            return 1;
        }
    };
    ctx.setup_tool_log(verbose);
    let list = match new_from_loaded(&mut ctx) {
        Ok(l) => l,
        Err(e) => {
            terr!("could not get list of modules: ", strerror(-e), "\n");
            return 1;
        }
    };
    lista(&mut ctx, &list)
}

fn lista(ctx: &mut Ctx, list: &[Vec<u8>]) -> i32 {
    out(b"Module                  Size  Used by\n");
    for name in list {
        let refc = sys_refcnt(ctx, name);
        let size = sys_size(ctx, name);
        let mut line = Vec::with_capacity(64);
        let pad = 19usize.saturating_sub(name.len());
        line.extend_from_slice(name);
        line.resize(line.len() + pad, b' ');
        let s = size.to_string();
        line.push(b' ');
        line.resize(line.len() + 8usize.saturating_sub(s.len()), b' ');
        line.extend_from_slice(s.as_bytes());
        line.extend_from_slice(b"  ");
        line.extend_from_slice(refc.to_string().as_bytes());
        let holders = sys_holders(ctx, name);
        let mut first = true;
        for h in holders {
            line.push(if first { b' ' } else { b',' });
            first = false;
            line.extend_from_slice(&h);
        }
        line.push(b'\n');
        out(&line);
    }
    0
}
