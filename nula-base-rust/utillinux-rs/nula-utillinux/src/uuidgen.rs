//! uuidgen(1) do util-linux (misc-utils/uuidgen.c, GPL; com pedaços da libuuid, BSD-3-Clause:
//! gen_uuid.c, parse.c, unparse.c, predefined.c), em Rust.
//!
//! Segue o 2.41.4: -C/--count, -6/--time-v6, -7/--time-v7 e as opções que se excluem
//! (err_exclusive_options). Com NULA_UL_COMPAT=2.39: sem -C/-6/-7 e sem exclusão (vale a última).
//!
//! Feito aqui: aleatório (padrão e -r, versão 4, getrandom), -m/-s com -n/-N/-x (versões 3 e 5,
//! determinísticos), -7 (milissegundos + aleatório). Vai pro C, com os mesmos argumentos: -t e -6
//! (precisam do uuidd ou do arquivo de relógio /var/lib/libuuid/clock.txt e do endereço MAC), -h,
//! -V, e o caso raríssimo de o getrandom falhar antes de imprimir (o C cairia no -t).

use crate::comum::{eprint_bytes, errno, fim, short_name, warnx, Out};
use crate::gnu_getopt::{Getopt, LongOpt, NO, REQ};
use crate::md5::Md5;

// ------------------------------------------------------------------ SHA-1 (lib/sha1.c)

struct Sha1 {
    h: [u32; 5],
    buf: [u8; 64],
    nbuf: usize,
    total: u64,
}

impl Sha1 {
    fn new() -> Sha1 {
        Sha1 { h: [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0], buf: [0; 64], nbuf: 0, total: 0 }
    }

    fn bloco(&mut self, b: &[u8]) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([b[4 * i], b[4 * i + 1], b[4 * i + 2], b[4 * i + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut bb, mut c, mut d, mut e] = self.h;
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((bb & c) | (!bb & d), 0x5A827999),
                20..=39 => (bb ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((bb & c) | (bb & d) | (c & d), 0x8F1BBCDC),
                _ => (bb ^ c ^ d, 0xCA62C1D6),
            };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*wi);
            e = d;
            d = c;
            c = bb.rotate_left(30);
            bb = a;
            a = t;
        }
        for (h, v) in self.h.iter_mut().zip([a, bb, c, d, e]) {
            *h = h.wrapping_add(v);
        }
    }

    fn update(&mut self, mut d: &[u8]) {
        self.total += d.len() as u64;
        while !d.is_empty() {
            let n = (64 - self.nbuf).min(d.len());
            self.buf[self.nbuf..self.nbuf + n].copy_from_slice(&d[..n]);
            self.nbuf += n;
            d = &d[n..];
            if self.nbuf == 64 {
                let b = self.buf;
                self.bloco(&b);
                self.nbuf = 0;
            }
        }
    }

    fn finish(mut self) -> [u8; 20] {
        let bits = self.total.wrapping_mul(8);
        self.update(&[0x80]);
        while self.nbuf != 56 {
            self.update(&[0]);
        }
        let mut b = self.buf;
        b[56..].copy_from_slice(&bits.to_be_bytes());
        self.bloco(&b);
        let mut r = [0u8; 20];
        for (i, h) in self.h.iter().enumerate() {
            r[4 * i..4 * i + 4].copy_from_slice(&h.to_be_bytes());
        }
        r
    }
}

// ------------------------------------------------------------------ libuuid

const NS_DNS: [u8; 16] = [0x6b, 0xa7, 0xb8, 0x10, 0x9d, 0xad, 0x11, 0xd1, 0x80, 0xb4, 0x00, 0xc0, 0x4f, 0xd4, 0x30, 0xc8];

fn template(alias: &[u8]) -> Option<[u8; 16]> {
    let mut u = NS_DNS;
    match alias {
        b"dns" => {}
        b"url" => u[3] = 0x11,
        b"oid" => u[3] = 0x12,
        b"x500" | b"x.500" => u[3] = 0x14,
        _ => return None,
    }
    Some(u)
}

/// uuid_parse(): 36 caracteres, hífens nas posições 8 13 18 23, o resto hexa
fn parse(s: &[u8]) -> Option<[u8; 16]> {
    if s.len() != 36 {
        return None;
    }
    let mut hex = Vec::with_capacity(32);
    for (i, &c) in s.iter().enumerate() {
        if i == 8 || i == 13 || i == 18 || i == 23 {
            if c != b'-' {
                return None;
            }
            continue;
        }
        let v = match c {
            b'0'..=b'9' => c - b'0',
            b'a'..=b'f' => c - b'a' + 10,
            b'A'..=b'F' => c - b'A' + 10,
            _ => return None,
        };
        hex.push(v);
    }
    let mut u = [0u8; 16];
    for i in 0..16 {
        u[i] = hex[2 * i] << 4 | hex[2 * i + 1];
    }
    Some(u)
}

/// time_hi_and_version e clock_seq como o uuid_unpack/uuid_pack
fn versao(u: &mut [u8; 16], v: u8) {
    u[6] = (u[6] & 0x0f) | (v << 4);
    u[8] = (u[8] & 0x3f) | 0x80;
}

fn unparse(u: &[u8; 16], o: &mut [u8; 37]) {
    const H: &[u8; 16] = b"0123456789abcdef";
    let mut k = 0;
    for (i, &b) in u.iter().enumerate() {
        if i == 4 || i == 6 || i == 8 || i == 10 {
            o[k] = b'-';
            k += 1;
        }
        o[k] = H[(b >> 4) as usize];
        o[k + 1] = H[(b & 15) as usize];
        k += 2;
    }
    o[36] = b'\n';
}

/// ul_random_get_bytes() com o getrandom (GRND_NONBLOCK; EAGAIN espera 1 ms, até 8 vezes)
fn aleatorio(buf: &mut [u8]) -> bool {
    let mut n = 0;
    let mut perdas = 0;
    while n < buf.len() {
        let r = unsafe { libc::getrandom(buf[n..].as_mut_ptr() as *mut libc::c_void, buf.len() - n, libc::GRND_NONBLOCK) };
        if r > 0 {
            n += r as usize;
            perdas = 0;
        } else if errno() == libc::EAGAIN && perdas < 8 {
            unsafe { libc::usleep(1000) };
            perdas += 1;
        } else if r < 0 && errno() == libc::EINTR {
            continue;
        } else {
            break;
        }
    }
    if n == buf.len() {
        return true;
    }
    // sem getrandom: /dev/urandom
    let fd = unsafe { libc::open(b"/dev/urandom\0".as_ptr() as *const libc::c_char, libc::O_RDONLY | libc::O_CLOEXEC) };
    if fd < 0 {
        return false;
    }
    while n < buf.len() {
        let r = unsafe { libc::read(fd, buf[n..].as_mut_ptr() as *mut libc::c_void, buf.len() - n) };
        if r <= 0 {
            break;
        }
        n += r as usize;
    }
    unsafe { libc::close(fd) };
    n == buf.len()
}

#[derive(Clone, Copy, PartialEq)]
enum Tipo {
    Padrao,
    Tempo,
    Aleat,
    Md5,
    Sha1,
    V6,
    V7,
}

fn tryhelp(out: &mut Out, prog: &[u8]) -> ! {
    eprint_bytes(&[b"Try '".as_slice(), prog, b" --help' for more information.\n"].concat());
    fim(out, prog, 1, 1)
}

/// unhex(): None = "not a valid hex string"
fn unhex(v: &[u8]) -> Option<Vec<u8>> {
    if v.len() % 2 != 0 {
        return None;
    }
    let mut r = Vec::with_capacity(v.len() / 2);
    let mut x: u32 = 0;
    for (n, &c) in v.iter().enumerate() {
        if c.is_ascii_digit() {
            x += (c - b'0') as u32;
        } else if (b'a'..=b'f').contains(&c) || (b'A'..=b'F').contains(&c) {
            x += ((c as i32 - b'A' as i32 + 10) & 0xf) as u32;
        } else {
            return None;
        }
        if n % 2 == 0 {
            x *= 16;
        } else {
            r.push(x as u8);
            x = 0;
        }
    }
    Some(r)
}

pub fn main(mut argv: Vec<Vec<u8>>) -> i32 {
    let orig = argv.clone();
    let prog = short_name(&argv[0]);
    let mut out = Out::new();
    let c239 = std::env::var("NULA_UL_COMPAT").map(|v| v == "2.39").unwrap_or(false);
    let mut lo = vec![
        LongOpt::new("random", NO, b'r' as i32),
        LongOpt::new("time", NO, b't' as i32),
        LongOpt::new("version", NO, b'V' as i32),
        LongOpt::new("help", NO, b'h' as i32),
        LongOpt::new("namespace", REQ, b'n' as i32),
        LongOpt::new("name", REQ, b'N' as i32),
        LongOpt::new("md5", NO, b'm' as i32),
        LongOpt::new("count", REQ, b'C' as i32),
        LongOpt::new("sha1", NO, b's' as i32),
        LongOpt::new("time-v6", NO, b'6' as i32),
        LongOpt::new("time-v7", NO, b'7' as i32),
        LongOpt::new("hex", NO, b'x' as i32),
    ];
    let optstring: &[u8] = if c239 {
        lo.retain(|l| !matches!(l.val as u8, b'C' | b'6' | b'7'));
        b"rtVhn:N:msx"
    } else {
        b"C:rtVhn:N:msx67"
    };
    // grupos do err_exclusive_options (em ordem ASCII) e o nome longo de cada letra
    const EXCL: [&[u8]; 4] = [b"67mrst", b"Cms", b"Nrt", b"nrt"];
    let longo = |c: u8| -> &'static [u8] {
        match c {
            b'6' => b"time-v6",
            b'7' => b"time-v7",
            b'm' => b"md5",
            b'r' => b"random",
            b's' => b"sha1",
            b't' => b"time",
            b'C' => b"count",
            b'N' => b"name",
            _ => b"namespace",
        }
    };
    let mut st = [0u8; 4];
    let mut tipo = Tipo::Padrao;
    let mut hex = false;
    let mut namespace: Option<Vec<u8>> = None;
    let mut name: Option<Vec<u8>> = None;
    let mut count: u64 = 1;
    let mut g = Getopt::new();
    let mut li = 0;
    loop {
        let c = g.next(&mut argv, optstring, Some(&lo), &mut li, false);
        if c == -1 {
            break;
        }
        let c = c as u8;
        if !c239 {
            for (e, grupo) in EXCL.iter().enumerate() {
                if grupo[0] > c {
                    break;
                }
                for &op in grupo.iter() {
                    if op > c {
                        break;
                    }
                    if op != c {
                        continue;
                    }
                    if st[e] == 0 {
                        st[e] = c;
                    } else if st[e] != c {
                        let mut m = prog.clone();
                        m.extend_from_slice(b": mutually exclusive arguments:");
                        for &o in grupo.iter() {
                            m.extend_from_slice(b" --");
                            m.extend_from_slice(longo(o));
                        }
                        m.push(b'\n');
                        eprint_bytes(&m);
                        fim(&mut out, &prog, 1, 1);
                    }
                }
            }
        }
        match c {
            b't' => tipo = Tipo::Tempo,
            b'r' => tipo = Tipo::Aleat,
            b'n' => namespace = g.optarg.clone(),
            b'N' => name = g.optarg.clone(),
            b'm' => tipo = Tipo::Md5,
            b'C' => {
                let a = g.optarg.clone().unwrap_or_default();
                count = crate::numeros::str2unum_or_err(&mut out, &prog, &a, 10, b"invalid count argument", u32::MAX as u64);
            }
            b's' => tipo = Tipo::Sha1,
            b'x' => hex = true,
            b'6' => tipo = Tipo::V6,
            b'7' => tipo = Tipo::V7,
            b'h' | b'V' => crate::comum::repassa_c("uuidgen", &orig),
            _ => tryhelp(&mut out, &prog),
        }
    }
    let hash = tipo == Tipo::Md5 || tipo == Tipo::Sha1;
    if namespace.is_some() {
        if name.is_none() {
            warnx(&prog, b"--namespace requires --name argument");
            tryhelp(&mut out, &prog);
        }
        if !hash {
            warnx(&prog, b"--namespace requires --md5 or --sha1");
            tryhelp(&mut out, &prog);
        }
    } else {
        if name.is_some() {
            warnx(&prog, b"--name requires --namespace argument");
            tryhelp(&mut out, &prog);
        }
        if hash {
            warnx(&prog, b"--md5 or --sha1 requires --namespace argument");
            tryhelp(&mut out, &prog);
        }
    }
    if tipo == Tipo::Tempo || tipo == Tipo::V6 {
        crate::comum::repassa_c("uuidgen", &orig);
    }
    // o nome do C acaba no primeiro NUL (não há NUL em argv, mas o unhex pode criar)
    let nome: Vec<u8> = match &name {
        Some(n) if hex => match unhex(n) {
            Some(v) => v,
            None => {
                warnx(&prog, b"not a valid hex string");
                tryhelp(&mut out, &prog);
            }
        },
        Some(n) => n.clone(),
        None => Vec::new(),
    };
    let mut ns = [0u8; 16];
    if hash && count > 0 {
        let n = namespace.clone().unwrap_or_default();
        if n.len() > 1 && n[0] == b'@' {
            match template(&n[1..]) {
                Some(u) => ns = u,
                None => {
                    warnx(&prog, &[b"unknown namespace alias: '".as_slice(), &n, b"'"].concat());
                    tryhelp(&mut out, &prog);
                }
            }
        } else {
            match parse(&n) {
                Some(u) => ns = u,
                None => {
                    warnx(&prog, &[b"invalid uuid for namespace: '".as_slice(), &n, b"'"].concat());
                    tryhelp(&mut out, &prog);
                }
            }
        }
    }
    let mut linha = [0u8; 37];
    let mut i: u64 = 0;
    while i < count {
        let mut u = [0u8; 16];
        match tipo {
            Tipo::Md5 => {
                let mut h = Md5::new();
                h.update(&ns);
                h.update(&nome);
                u.copy_from_slice(&h.finish()[..16]);
                versao(&mut u, 3);
            }
            Tipo::Sha1 => {
                let mut h = Sha1::new();
                h.update(&ns);
                h.update(&nome);
                u.copy_from_slice(&h.finish()[..16]);
                versao(&mut u, 5);
            }
            Tipo::V7 => {
                let mut tv: libc::timeval = unsafe { std::mem::zeroed() };
                unsafe { libc::gettimeofday(&mut tv, std::ptr::null_mut()) };
                let ms = (tv.tv_sec as u64).wrapping_mul(1000).wrapping_add(tv.tv_usec as u64 / 1000);
                u[..6].copy_from_slice(&ms.to_be_bytes()[2..]);
                if !aleatorio(&mut u[6..]) && i == 0 {
                    crate::comum::repassa_c("uuidgen", &orig);
                }
                versao(&mut u, 7);
            }
            _ => {
                // padrão e -r: versão 4
                if !aleatorio(&mut u) && i == 0 {
                    crate::comum::repassa_c("uuidgen", &orig);
                }
                versao(&mut u, 4);
            }
        }
        unparse(&u, &mut linha);
        out.put(&linha);
        i += 1;
    }
    fim(&mut out, &prog, 0, 1)
}
