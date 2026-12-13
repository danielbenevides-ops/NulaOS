//! look(1) do util-linux (misc-utils/look.c). Licença BSD-4-Clause-UC (Universidade da
//! Califórnia), igual ao original.
//!
//! Procura, numa lista ordenada, as linhas que começam com uma palavra. Mesma busca binária e
//! mesmas comparações do C (strncmp/strncasecmp em bytes, isalnum/isblank só no ASCII, que é o
//! que a glibc faz nos locales C e C.UTF-8). Entre o 2.39 e o 2.41 só mudou o texto da ajuda,
//! e a ajuda (-h) e a versão (-V) passam pro C.

use crate::comum::{eprint_bytes, errno, fim, short_name, warn, warnx, Out};
use crate::gnu_getopt::{Getopt, LongOpt, NO, REQ};

const PATH_WORDS: &[u8] = b"/usr/share/dict/words";
const PATH_WORDS_ALT: &[u8] = b"/usr/share/dict/web2";

#[derive(PartialEq, Clone, Copy)]
enum Cmp {
    Igual,
    Maior,
    Menor,
}

struct Busca<'a> {
    texto: &'a [u8],
    palavra: Vec<u8>,
    dflag: bool,
    fflag: bool,
    buf: Vec<u8>,
}

#[inline]
fn alnum_ou_branco(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b' ' || c == b'\t'
}

impl Busca<'_> {
    /// compare() do C: copia o começo da linha (pulando o que -d manda pular) e compara com
    /// strncmp/strncasecmp, que param no primeiro byte zero.
    fn compara(&mut self, mut s2: usize, fim: usize) -> Cmp {
        let n = self.palavra.len();
        self.buf.clear();
        while s2 < fim && self.texto[s2] != b'\n' && self.buf.len() < n {
            let c = self.texto[s2];
            if !self.dflag || alnum_ou_branco(c) {
                self.buf.push(c);
            }
            s2 += 1;
        }
        let mut r = 0i32;
        for i in 0..n {
            let mut a = if i < self.buf.len() { self.buf[i] } else { 0 };
            let mut b = self.palavra[i];
            if self.fflag {
                a = a.to_ascii_lowercase();
                b = b.to_ascii_lowercase();
            }
            if a != b {
                r = a as i32 - b as i32;
                break;
            }
            if a == 0 {
                break;
            }
        }
        if r > 0 {
            Cmp::Menor
        } else if r < 0 {
            Cmp::Maior
        } else {
            Cmp::Igual
        }
    }
}

#[inline]
fn pula_linha(t: &[u8], mut p: usize, fim: usize) -> usize {
    while p < fim {
        let c = t[p];
        p += 1;
        if c == b'\n' {
            break;
        }
    }
    p
}

pub fn main(mut argv: Vec<Vec<u8>>) -> i32 {
    let prog = short_name(&argv[0]);
    let orig = argv.clone();
    let mut out = Out::new();

    let mut file: Vec<u8> = match std::env::var_os("WORDLIST") {
        Some(w) => {
            use std::os::unix::ffi::OsStrExt;
            let w = w.as_bytes().to_vec();
            let mut z = w.clone();
            z.push(0);
            if !w.contains(&0) && unsafe { libc::access(z.as_ptr() as *const libc::c_char, libc::R_OK) } == 0 {
                w
            } else {
                PATH_WORDS.to_vec()
            }
        }
        None => PATH_WORDS.to_vec(),
    };
    let longopts = [
        LongOpt::new("alternative", NO, b'a' as i32),
        LongOpt::new("alphanum", NO, b'd' as i32),
        LongOpt::new("ignore-case", NO, b'f' as i32),
        LongOpt::new("terminate", REQ, b't' as i32),
        LongOpt::new("version", NO, b'V' as i32),
        LongOpt::new("help", NO, b'h' as i32),
    ];
    let mut g = Getopt::new();
    let mut li = 0;
    let (mut dflag, mut fflag) = (false, false);
    let mut termchar = 0u8;
    let tryhelp = |out: &mut Out| -> ! {
        let mut m = b"Try '".to_vec();
        m.extend_from_slice(&prog);
        m.extend_from_slice(b" --help' for more information.\n");
        eprint_bytes(&m);
        fim(out, &prog, 1, 1);
    };
    loop {
        let c = g.next(&mut argv, b"adft:Vh", Some(&longopts), &mut li, false);
        if c == -1 {
            break;
        }
        match c as u8 {
            b'a' => file = PATH_WORDS_ALT.to_vec(),
            b'd' => dflag = true,
            b'f' => fflag = true,
            b't' => termchar = g.optarg.as_ref().and_then(|a| a.first().copied()).unwrap_or(0),
            b'V' | b'h' => crate::comum::repassa_c("look", &orig),
            _ => tryhelp(&mut out),
        }
    }
    let resto = &argv[g.optind..];
    let mut palavra: Vec<u8>;
    match resto.len() {
        2 => {
            palavra = resto[0].clone();
            file = resto[1].clone();
        }
        1 => {
            dflag = true;
            fflag = true;
            palavra = resto[0].clone();
        }
        _ => {
            warnx(&prog, b"bad usage");
            tryhelp(&mut out);
        }
    }
    if termchar != 0 {
        if let Some(p) = palavra.iter().position(|&c| c == termchar) {
            palavra.truncate(p + 1);
        }
    }

    // open + fstat + mmap, com as mesmas mensagens de erro do C
    let mut z = file.clone();
    z.push(0);
    let fd = unsafe { libc::open(z.as_ptr() as *const libc::c_char, libc::O_RDONLY, 0) };
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    if fd < 0 || unsafe { libc::fstat(fd, &mut st) } != 0 {
        let e = errno();
        warn(&prog, &file, e);
        fim(&mut out, &prog, 1, 1);
    }
    let tam = st.st_size as usize;
    let base = unsafe { libc::mmap(std::ptr::null_mut(), tam, libc::PROT_READ, libc::MAP_SHARED, fd, 0) };
    if base == libc::MAP_FAILED {
        let e = errno();
        warn(&prog, &file, e);
        fim(&mut out, &prog, 1, 1);
    }
    let texto: &[u8] = unsafe { std::slice::from_raw_parts(base as *const u8, tam) };

    if dflag {
        palavra.retain(|&c| alnum_ou_branco(c));
    }
    let mut b = Busca { texto, palavra, dflag, fflag, buf: Vec::with_capacity(64) };
    let back0 = tam;

    // busca binária
    let mut front = 0usize;
    let mut back = back0;
    let mut p = pula_linha(texto, front + (back - front) / 2, back);
    while p < back && back > front {
        if b.compara(p, back) == Cmp::Maior {
            front = p;
        } else {
            back = p;
        }
        p = pula_linha(texto, front + (back - front) / 2, back);
    }
    // busca linear
    let back = back0;
    let mut achou = None;
    while front < back {
        match b.compara(front, back) {
            Cmp::Igual => {
                achou = Some(front);
                break;
            }
            Cmp::Menor => break,
            Cmp::Maior => {}
        }
        front = pula_linha(texto, front, back);
    }
    let rc = if let Some(mut f) = achou {
        while f < back && b.compara(f, back) == Cmp::Igual {
            let fimlinha = match texto[f..back].iter().position(|&c| c == b'\n') {
                Some(i) => f + i + 1,
                None => back,
            };
            let antes = out.ferror;
            out.put(&texto[f..fimlinha]);
            if out.ferror && !antes {
                // putchar() devolveu EOF: err(EXIT_FAILURE, "stdout")
                let e = errno();
                warn(&prog, b"stdout", e);
                fim(&mut out, &prog, 1, 1);
            }
            f = fimlinha;
        }
        0
    } else {
        1
    };
    fim(&mut out, &prog, rc, 1)
}
