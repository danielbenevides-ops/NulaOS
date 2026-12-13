//! mcookie(1) do util-linux (misc-utils/mcookie.c). Domínio público, como o original.
//!
//! Gera um "cookie" de 128 bits em hexa: MD5 do começo dos arquivos dados com -f (4096 bytes de
//! cada, ou -m bytes), cada um seguido de um byte zero, e de 128 bytes aleatórios do getrandom().
//! Entre 2.39 e 2.41 só mudou o texto da ajuda. -h, -V e -m com sufixo (K, MiB...) passam pro C.

use crate::comum::{eprint_bytes, errno, fim, short_name, warn, warnx, Out};
use crate::gnu_getopt::{Getopt, LongOpt, NO, REQ};
use crate::md5::Md5;
use crate::setsid::err_msg;

const BUFFERSIZE: usize = 4096;
const RAND_BYTES: usize = 128;

/// read_all() do util-linux: lê até encher, tenta de novo em EINTR/EAGAIN (5 vezes)
fn read_all(fd: i32, buf: &mut [u8]) -> isize {
    let mut c = 0usize;
    let mut tries = 0;
    while c < buf.len() {
        let r = unsafe { libc::read(fd, buf[c..].as_mut_ptr() as *mut libc::c_void, buf.len() - c) };
        if r < 0 {
            let e = errno();
            if (e == libc::EAGAIN || e == libc::EINTR) && tries < 5 {
                tries += 1;
                unsafe { libc::usleep(250000) };
                continue;
            }
            return if c > 0 { c as isize } else { -1 };
        }
        if r == 0 {
            return c as isize;
        }
        tries = 0;
        c += r as usize;
    }
    c as isize
}

fn hash_file(md: &mut Md5, fd: i32, maxsz: u64) -> u64 {
    let mut buf = [0u8; BUFFERSIZE];
    let quer = if maxsz != 0 { maxsz } else { BUFFERSIZE as u64 };
    let mut n = 0u64;
    while n < quer {
        let tam = (quer - n).min(BUFFERSIZE as u64) as usize;
        let r = read_all(fd, &mut buf[..tam]);
        if r <= 0 {
            break;
        }
        md.update(&buf[..r as usize]);
        n += r as u64;
    }
    md.update(&[0]);
    n
}

fn aleatorio(buf: &mut [u8]) {
    let mut p = 0;
    let mut perdas = 0;
    while p < buf.len() {
        let r = unsafe { libc::getrandom(buf[p..].as_mut_ptr() as *mut libc::c_void, buf.len() - p, libc::GRND_NONBLOCK) };
        if r > 0 {
            p += r as usize;
            perdas = 0;
        } else if errno() == libc::EAGAIN && perdas < 8 {
            unsafe { libc::usleep(100000) };
            perdas += 1;
        } else {
            break;
        }
    }
    if p < buf.len() {
        // sem getrandom: /dev/urandom, como o C
        if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
            use std::io::Read;
            let _ = f.read_exact(&mut buf[p..]);
        }
    }
}

pub fn main(mut argv: Vec<Vec<u8>>) -> i32 {
    let prog = short_name(&argv[0]);
    let orig = argv.clone();
    let mut out = Out::new();
    let longopts = [
        LongOpt::new("file", REQ, b'f' as i32),
        LongOpt::new("max-size", REQ, b'm' as i32),
        LongOpt::new("verbose", NO, b'v' as i32),
        LongOpt::new("version", NO, b'V' as i32),
        LongOpt::new("help", NO, b'h' as i32),
    ];
    let mut g = Getopt::new();
    let mut li = 0;
    let mut verboso = false;
    let mut arquivos: Vec<Vec<u8>> = Vec::new();
    let mut maxsz: u64 = 0;
    loop {
        let c = g.next(&mut argv, b"f:m:vVh", Some(&longopts), &mut li, false);
        if c == -1 {
            break;
        }
        match c as u8 {
            b'v' => verboso = true,
            b'f' => arquivos.push(g.optarg.clone().unwrap_or_default()),
            b'm' => {
                let a = g.optarg.clone().unwrap_or_default();
                // só número decimal puro (o C lê com base 0: "010" é octal); com sufixo (K, MiB...) ou erro, quem resolve é o C
                if a.is_empty() || a.len() > 19 || (a.len() > 1 && a[0] == b'0') || !a.iter().all(|c| c.is_ascii_digit()) {
                    crate::comum::repassa_c("mcookie", &orig);
                }
                maxsz = std::str::from_utf8(&a).unwrap().parse().unwrap();
            }
            b'V' | b'h' => crate::comum::repassa_c("mcookie", &orig),
            _ => {
                let mut m = b"Try '".to_vec();
                m.extend_from_slice(&prog);
                m.extend_from_slice(b" --help' for more information.\n");
                eprint_bytes(&m);
                fim(&mut out, &prog, 1, 1);
            }
        }
    }
    if maxsz != 0 && arquivos.is_empty() {
        warnx(&prog, b"--max-size ignored when used without --file");
    }
    let mut md = Md5::new();
    for f in &arquivos {
        let fd = if f.as_slice() == b"-" {
            0
        } else {
            let mut z = f.clone();
            z.push(0);
            unsafe { libc::open(z.as_ptr() as *const libc::c_char, libc::O_RDONLY) }
        };
        if fd < 0 {
            let mut m = b"cannot open ".to_vec();
            m.extend_from_slice(f);
            warn(&prog, &m, errno());
            continue;
        }
        let n = hash_file(&mut md, fd, maxsz);
        if verboso {
            let mut m = format!("Got {} {} from ", n, if n == 1 { "byte" } else { "bytes" }).into_bytes();
            m.extend_from_slice(f);
            m.push(b'\n');
            eprint_bytes(&m);
        }
        if fd != 0 && unsafe { libc::close(fd) } != 0 {
            let mut m = b"closing ".to_vec();
            m.extend_from_slice(f);
            m.extend_from_slice(b" failed");
            err_msg(&prog, &m, errno());
            fim(&mut out, &prog, 1, 1);
        }
    }
    let mut buf = [0u8; RAND_BYTES];
    aleatorio(&mut buf);
    md.update(&buf);
    if verboso {
        eprint_bytes(format!("Got {} bytes from getrandom() function\n", RAND_BYTES).as_bytes());
    }
    let d = md.finish();
    let mut s = String::with_capacity(33);
    for b in d {
        s.push_str(&format!("{:02x}", b));
    }
    s.push('\n');
    out.put(s.as_bytes());
    fim(&mut out, &prog, 0, 1)
}
