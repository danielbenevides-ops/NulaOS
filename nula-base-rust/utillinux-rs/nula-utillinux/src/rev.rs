//! rev(1) do util-linux (text-utils/rev.c, licença BSD-3-Clause/BSD-4-Clause-UC original da
//! Universidade da Califórnia, com as mudanças do util-linux).
//!
//! Igual ao 2.39 em tudo, menos onde o 2.39 trava: numa sequência multibyte inválida (ou ao
//! ler um diretório) o 2.39 fica em laço pra sempre; aqui fazemos como o 2.41 (o do Void):
//! "rev: fgetwc() failed: ..." e saída 1, depois de escrever as linhas já completas.

use crate::comum::{eprint_bytes, fim, short_name, strerror, warn, Out};
use crate::gnu_getopt::{Getopt, LongOpt, NO};
use crate::wide::{encode, locale_utf8, WReader, W};

extern "C" fn sig_handler(_s: libc::c_int) {
    unsafe { libc::_exit(0) };
}

pub fn main(mut argv: Vec<Vec<u8>>) -> i32 {
    let prog = short_name(&argv[0]);
    let orig = argv.clone();
    let mut out = Out::new();
    unsafe {
        libc::signal(libc::SIGINT, sig_handler as *const () as libc::sighandler_t);
        libc::signal(libc::SIGTERM, sig_handler as *const () as libc::sighandler_t);
    }
    let longopts = [LongOpt::new("zero", NO, b'0' as i32), LongOpt::new("version", NO, b'V' as i32), LongOpt::new("help", NO, b'h' as i32)];
    let mut g = Getopt::new();
    let mut li = 0;
    let mut sep: u32 = b'\n' as u32;
    loop {
        let c = g.next(&mut argv, b"Vh0", Some(&longopts), &mut li, false);
        if c == -1 {
            break;
        }
        match c as u8 {
            b'0' => sep = 0,
            // ajuda e versão: o texto muda entre o 2.39 e o 2.41, então quem responde é o C
            // instalado (assim fica sempre igual ao da versão do sistema)
            b'V' | b'h' => crate::comum::repassa_c("rev", &orig),
            _ => {
                let mut m = b"Try '".to_vec();
                m.extend_from_slice(&prog);
                m.extend_from_slice(b" --help' for more information.\n");
                eprint_bytes(&m);
                fim(&mut out, &prog, 1, 1);
            }
        }
    }
    let utf8 = locale_utf8();
    let files = &argv[g.optind..];
    let mut rval = 0;
    let mut k = 0;
    let mut line: Vec<u32> = Vec::with_capacity(8192);
    let mut enc: Vec<u8> = Vec::with_capacity(8192);
    loop {
        let fd;
        if k < files.len() {
            let f = &files[k];
            k += 1;
            let mut p = f.clone();
            p.push(0);
            let r = unsafe { libc::open(p.as_ptr() as *const libc::c_char, libc::O_RDONLY | libc::O_CLOEXEC) };
            if r < 0 {
                let e = crate::comum::errno();
                let mut m = b"cannot open ".to_vec();
                m.extend_from_slice(f);
                warn(&prog, &m, e);
                rval = 1;
                if k < files.len() {
                    continue;
                }
                break;
            }
            fd = r;
        } else {
            fd = 0;
        }
        let mut rd = WReader::new(fd, utf8);
        let mut fail = 0;
        loop {
            line.clear();
            let mut ended = false;
            loop {
                match rd.getc() {
                    W::C(c) => {
                        line.push(c);
                        if c == sep {
                            break;
                        }
                    }
                    W::Eof(e) => {
                        fail = e;
                        ended = true;
                        break;
                    }
                }
            }
            if fail != 0 {
                break;
            }
            if !line.is_empty() {
                let n = if *line.last().unwrap() == sep { line.len() - 1 } else { line.len() };
                line[..n].reverse();
                enc.clear();
                for &c in &line {
                    encode(c, utf8, &mut enc);
                }
                out.put(&enc);
            }
            if ended {
                break;
            }
        }
        if fail != 0 {
            let mut m = prog.clone();
            m.extend_from_slice(b": fgetwc() failed: ");
            m.extend_from_slice(strerror(fail).as_bytes());
            m.push(b'\n');
            eprint_bytes(&m);
            fim(&mut out, &prog, 1, 1);
        }
        if fd != 0 {
            unsafe { libc::close(fd) };
        }
        if k >= files.len() {
            break;
        }
    }
    fim(&mut out, &prog, rval, 1)
}
