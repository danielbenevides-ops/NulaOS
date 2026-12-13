//! rename(1) do util-linux (misc-utils/rename.c, domínio público: "aeb 2000-01-01"), em Rust.
//!
//! Segue o 2.41.4: o nome é achado com ul_basename(), que corta as barras do fim do próprio
//! caminho ("dir/" vira "dir" e é esse "dir" que é renomeado e mostrado). Com NULA_UL_COMPAT=2.39
//! usa o strrchr('/') do 2.39 (depois de "dir/" não sobra nome nenhum).
//! Vai pro C: -h, -V, e -i com o stdin num terminal (o C mexe no modo do terminal) ou com locale
//! de mensagens que não seja C/POSIX/C.* (a resposta "sim" depende do locale).

use crate::comum::{eprint_bytes, errno, fim, short_name, warn, warnx, Out};
use crate::gnu_getopt::{Getopt, LongOpt, NO};

struct Ctx {
    out: Out,
    prog: Vec<u8>,
    all: bool,
    last: bool,
    c239: bool,
    verbose: bool,
    noact: bool,
    // stdin do ask()
    inbuf: Vec<u8>,
    inpos: usize,
    ineof: bool,
}

fn cstr(b: &[u8]) -> Vec<u8> {
    let mut v = b.to_vec();
    v.push(0);
    v
}

/// strstr(hay[ini..], agulha) -> índice
fn strstr(hay: &[u8], ini: usize, agulha: &[u8]) -> Option<usize> {
    if ini > hay.len() {
        return None;
    }
    if agulha.is_empty() {
        return Some(ini);
    }
    hay[ini..].windows(agulha.len()).position(|w| w == agulha).map(|k| k + ini)
}

/// ul_basename(): devolve o início do nome e corta as barras do fim no próprio caminho.
fn ul_basename(path: &mut Vec<u8>) -> usize {
    // path vazio não chega aqui (o faccessat falha antes)
    let Some(mut p) = path.iter().rposition(|&c| c == b'/') else { return 0 };
    if p + 1 < path.len() {
        return p + 1;
    }
    while p > 0 && path[p - 1] == b'/' {
        p -= 1;
    }
    if p > 0 {
        path.truncate(p);
        p -= 1;
        while p > 0 && path[p - 1] != b'/' {
            p -= 1;
        }
    } else {
        while p + 1 < path.len() {
            p += 1;
        }
    }
    p
}

impl Ctx {
    /// string_replace(); None = nada a trocar. `orig` pode ser encurtado (ul_basename).
    fn string_replace(&self, from: &[u8], to: &[u8], orig: &mut Vec<u8>) -> Option<Vec<u8>> {
        let mut inicio = 0;
        if !from.contains(&b'/') && !to.contains(&b'/') {
            if self.c239 {
                inicio = orig.iter().rposition(|&c| c == b'/').map_or(0, |k| k + 1);
            } else {
                inicio = ul_basename(orig);
            }
        }
        let orig: &Vec<u8> = orig;
        let fromlen = from.len();
        let mut where_ = strstr(orig, inicio, from)?;
        let mut count: usize = 1;
        let mut p = Some(where_);
        while (self.all || self.last) && p.map_or(false, |k| k < orig.len()) {
            let k = p.unwrap();
            p = strstr(orig, k + if self.last { 1 } else { fromlen.max(1) }, from);
            if let Some(n) = p {
                if self.all {
                    count += 1;
                }
                if self.last {
                    where_ = n;
                }
            }
        }
        let mut novo = Vec::with_capacity(orig.len() + count * to.len());
        let mut p = 0usize;
        let mut w = Some(where_);
        while count > 0 {
            count -= 1;
            let wi = w.unwrap_or(orig.len());
            if p < wi {
                novo.extend_from_slice(&orig[p..wi]);
            }
            novo.extend_from_slice(to);
            if fromlen > 0 {
                p = wi + fromlen;
                w = strstr(orig, p, from);
            } else {
                p = wi;
                w = Some(wi + 1);
            }
        }
        if p < orig.len() {
            novo.extend_from_slice(&orig[p..]);
        }
        Some(novo)
    }

    fn getc(&mut self) -> Option<u8> {
        if self.inpos < self.inbuf.len() {
            self.inpos += 1;
            return Some(self.inbuf[self.inpos - 1]);
        }
        if self.ineof {
            return None;
        }
        let mut b = vec![0u8; 4096];
        loop {
            let r = unsafe { libc::read(0, b.as_mut_ptr() as *mut libc::c_void, b.len()) };
            if r < 0 && errno() == libc::EINTR {
                continue;
            }
            if r <= 0 {
                self.ineof = true;
                return None;
            }
            b.truncate(r as usize);
            self.inbuf = b;
            self.inpos = 1;
            return Some(self.inbuf[0]);
        }
    }

    /// ask(): 0 = pode sobrescrever
    fn ask(&mut self, name: &[u8]) -> i32 {
        let mut m = self.prog.clone();
        m.extend_from_slice(b": overwrite `");
        m.extend_from_slice(name);
        m.extend_from_slice(b"'? ");
        self.out.put(&m);
        self.out.flush();
        let resp;
        match self.getc() {
            None => {
                resp = b'n';
                self.out.put(b"n\n");
            }
            Some(c) => {
                resp = c;
                if c != b'\n' {
                    while let Some(d) = self.getc() {
                        if d == b'\n' {
                            break;
                        }
                    }
                }
            }
        }
        // rpmatch() no locale C: "^[yY]"
        if resp == b'y' || resp == b'Y' {
            0
        } else {
            1
        }
    }

    fn acessivel(&self, s: &[u8]) -> bool {
        let z = cstr(s);
        let r = unsafe { libc::faccessat(libc::AT_FDCWD, z.as_ptr() as *const libc::c_char, libc::F_OK, libc::AT_SYMLINK_NOFOLLOW) };
        if r != 0 && errno() != libc::EINVAL {
            let e = errno();
            warn(&self.prog, &[s, b": not accessible"].concat(), e);
            return false;
        }
        true
    }

    fn lstat(s: &[u8]) -> Result<libc::stat, i32> {
        let z = cstr(s);
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        if unsafe { libc::lstat(z.as_ptr() as *const libc::c_char, &mut st) } == -1 {
            return Err(errno());
        }
        Ok(st)
    }

    fn do_symlink(&mut self, from: &[u8], to: &[u8], s: &mut Vec<u8>, mut nooverwrite: bool, mut interactive: bool) -> i32 {
        if !self.acessivel(s) {
            return 2;
        }
        let st = match Self::lstat(s) {
            Ok(st) => st,
            Err(e) => {
                warn(&self.prog, &[b"stat of ".as_slice(), s, b" failed"].concat(), e);
                return 2;
            }
        };
        if (st.st_mode & libc::S_IFMT) != libc::S_IFLNK {
            warnx(&self.prog, &[s.as_slice(), b": not a symbolic link"].concat());
            return 2;
        }
        let tam = (st.st_size.max(0) as usize) + 1;
        let mut alvo = vec![0u8; tam];
        let z = cstr(s);
        let n = unsafe { libc::readlink(z.as_ptr() as *const libc::c_char, alvo.as_mut_ptr() as *mut libc::c_char, tam) };
        if n < 0 {
            let e = errno();
            warn(&self.prog, &[s.as_slice(), b": readlink failed"].concat(), e);
            return 2;
        }
        alvo.truncate(n as usize);
        // a string do C termina no primeiro NUL (não há NUL num link, mas por via das dúvidas)
        if let Some(k) = alvo.iter().position(|&c| c == 0) {
            alvo.truncate(k);
        }
        let mut ret = 1;
        let novo = self.string_replace(from, to, &mut alvo);
        if novo.is_none() {
            ret = 0;
        }
        // sem troca o C imprime o ponteiro nulo: "(null)" na glibc
        let novo = novo.unwrap_or_else(|| b"(null)".to_vec());
        if ret == 1 && (nooverwrite || interactive) && Self::lstat(&novo).is_err() {
            nooverwrite = false;
            interactive = false;
        }
        if ret == 1 && (nooverwrite || (interactive && (self.noact || self.ask(&novo) != 0))) {
            if self.verbose {
                let m = [b"Skipping existing link: `".as_slice(), s, b"' -> `", &alvo, b"'\n"].concat();
                self.out.put(&m);
            }
            ret = 0;
        }
        if ret == 1 && !self.noact {
            let zn = cstr(&novo);
            if unsafe { libc::unlink(z.as_ptr() as *const libc::c_char) } < 0 {
                let e = errno();
                warn(&self.prog, &[s.as_slice(), b": unlink failed"].concat(), e);
                ret = 2;
            } else if unsafe { libc::symlink(zn.as_ptr() as *const libc::c_char, z.as_ptr() as *const libc::c_char) } != 0 {
                let e = errno();
                warn(&self.prog, &[s.as_slice(), b": symlinking to ", &novo, b" failed"].concat(), e);
                ret = 2;
            }
        }
        if self.verbose && (self.noact || ret == 1) {
            let m = [s.as_slice(), b": `", &alvo, b"' -> `", &novo, b"'\n"].concat();
            self.out.put(&m);
        }
        ret
    }

    fn do_file(&mut self, from: &[u8], to: &[u8], s: &mut Vec<u8>, mut nooverwrite: bool, mut interactive: bool) -> i32 {
        if !self.acessivel(s) {
            return 2;
        }
        if let Err(e) = Self::lstat(s) {
            warn(&self.prog, &[b"stat of ".as_slice(), s, b" failed"].concat(), e);
            return 2;
        }
        let Some(novo) = self.string_replace(from, to, s) else { return 0 };
        let zn = cstr(&novo);
        if (nooverwrite || interactive) && unsafe { libc::access(zn.as_ptr() as *const libc::c_char, libc::F_OK) } != 0 {
            nooverwrite = false;
            interactive = false;
        }
        let mut ret = 1;
        if nooverwrite || (interactive && (self.noact || self.ask(&novo) != 0)) {
            if self.verbose {
                let m = [b"Skipping existing file: `".as_slice(), &novo, b"'\n"].concat();
                self.out.put(&m);
            }
            ret = 0;
        } else if !self.noact {
            let z = cstr(s);
            if unsafe { libc::rename(z.as_ptr() as *const libc::c_char, zn.as_ptr() as *const libc::c_char) } != 0 {
                let e = errno();
                warn(&self.prog, &[s.as_slice(), b": rename to ", &novo, b" failed"].concat(), e);
                ret = 2;
            }
        }
        if self.verbose && (self.noact || ret == 1) {
            let m = [b"`".as_slice(), s, b"' -> `", &novo, b"'\n"].concat();
            self.out.put(&m);
        }
        ret
    }
}

fn locale_msg_simples() -> bool {
    let get = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
    match get("LC_ALL").or_else(|| get("LC_MESSAGES")).or_else(|| get("LANG")) {
        None => true,
        Some(v) => {
            let v = v.as_encoded_bytes();
            v == b"C" || v == b"POSIX" || v.starts_with(b"C.")
        }
    }
}

pub fn main(mut argv: Vec<Vec<u8>>) -> i32 {
    let orig = argv.clone();
    let prog = short_name(&argv[0]);
    let lo = [
        LongOpt::new("verbose", NO, b'v' as i32),
        LongOpt::new("version", NO, b'V' as i32),
        LongOpt::new("help", NO, b'h' as i32),
        LongOpt::new("all", NO, b'a' as i32),
        LongOpt::new("last", NO, b'l' as i32),
        LongOpt::new("no-act", NO, b'n' as i32),
        LongOpt::new("no-overwrite", NO, b'o' as i32),
        LongOpt::new("interactive", NO, b'i' as i32),
        LongOpt::new("symlink", NO, b's' as i32),
    ];
    let mut cx = Ctx {
        out: Out::new(),
        prog: prog.clone(),
        all: false,
        last: false,
        c239: std::env::var("NULA_UL_COMPAT").map(|v| v == "2.39").unwrap_or(false),
        verbose: false,
        noact: false,
        inbuf: Vec::new(),
        inpos: 0,
        ineof: false,
    };
    let (mut nooverwrite, mut interactive, mut simb) = (false, false, false);
    // err_exclusive_options: grupos { 'a','l' } e { 'i','o' }
    let mut excl = [0u8; 2];
    let mut g = Getopt::new();
    let mut li = 0;
    loop {
        let c = g.next(&mut argv, b"vsVhnaloi", Some(&lo), &mut li, false);
        if c == -1 {
            break;
        }
        let c = c as u8;
        for (k, grupo) in [(0usize, [b'a', b'l']), (1, [b'i', b'o'])] {
            if grupo.contains(&c) {
                if excl[k] == 0 {
                    excl[k] = c;
                } else if excl[k] != c {
                    let nomes: &[u8] = if k == 0 { b" --all --last" } else { b" --interactive --no-overwrite" };
                    eprint_bytes(&[prog.as_slice(), b": mutually exclusive arguments:", nomes, b"\n"].concat());
                    fim(&mut cx.out, &prog, 1, 1);
                }
            }
        }
        match c {
            b'n' => cx.noact = true,
            b'a' => cx.all = true,
            b'l' => cx.last = true,
            b'v' => cx.verbose = true,
            b'o' => nooverwrite = true,
            b'i' => interactive = true,
            b's' => simb = true,
            b'V' | b'h' => crate::comum::repassa_c("rename", &orig),
            _ => {
                eprint_bytes(&[b"Try '".as_slice(), &prog, b" --help' for more information.\n"].concat());
                fim(&mut cx.out, &prog, 1, 1);
            }
        }
    }
    let args = &argv[g.optind..];
    if args.len() < 3 {
        warnx(&prog, b"not enough arguments");
        eprint_bytes(&[b"Try '".as_slice(), &prog, b" --help' for more information.\n"].concat());
        fim(&mut cx.out, &prog, 1, 1);
    }
    let from = args[0].clone();
    let to = args[1].clone();
    if from == to {
        fim(&mut cx.out, &prog, 4, 1);
    }
    if interactive && (unsafe { libc::isatty(0) } != 0 || !locale_msg_simples()) {
        crate::comum::repassa_c("rename", &orig);
    }
    let mut ret = 0;
    for a in &args[2..] {
        let mut s = a.clone();
        ret |= if simb {
            cx.do_symlink(&from, &to, &mut s, nooverwrite, interactive)
        } else {
            cx.do_file(&from, &to, &mut s, nooverwrite, interactive)
        };
    }
    let code = match ret {
        0 => 4,
        1 => 0,
        2 => 1,
        3 => 2,
        _ => 64,
    };
    fim(&mut cx.out, &prog, code, 1)
}
