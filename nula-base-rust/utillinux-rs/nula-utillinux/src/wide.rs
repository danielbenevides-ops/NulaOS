//! Leitura de caracteres "largos" como o fgetwc da glibc 2.39 faz (libio/wfileops.c,
//! _IO_wfile_underflow + o conversor UTF-8 do iconv/gconv_simple.c).
//!
//! Por que copiar tão de perto: o fgetwc trata uma sequência UTF-8 cortada no fim do arquivo de
//! dois jeitos, conforme o pedaço lido pelo read(): se ela sobrou de um pedaço que já deu
//! caracteres, é fim de arquivo normal; se veio sozinha num read(), é erro EILSEQ.

/// Locale de caracteres: true = UTF-8; false = ASCII (locale C/POSIX: byte >= 0x80 é inválido).
pub fn locale_utf8() -> bool {
    let get = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let l = get("LC_ALL").or_else(|| get("LC_CTYPE")).or_else(|| get("LANG")).unwrap_or_default();
    let u = l.to_ascii_lowercase();
    u.contains("utf-8") || u.contains("utf8")
}

pub enum Dec {
    /// caractere e quantos bytes usou
    Ok(u32, usize),
    /// faltam bytes (todos os que existem são de continuação)
    Partial,
    Err,
}

/// Um caractere do começo de `b` (b não vazio), com as regras do gconv da glibc.
#[inline]
pub fn decode(b: &[u8], utf8: bool) -> Dec {
    let c0 = b[0] as u32;
    if c0 < 0x80 {
        return Dec::Ok(c0, 1);
    }
    if !utf8 {
        return Dec::Err;
    }
    let (cnt, mut ch) = if (0xc2..0xe0).contains(&c0) {
        (2, c0 & 0x1f)
    } else if c0 & 0xf0 == 0xe0 {
        (3, c0 & 0x0f)
    } else if c0 & 0xf8 == 0xf0 {
        (4, c0 & 0x07)
    } else if c0 & 0xfc == 0xf8 {
        (5, c0 & 0x03)
    } else if c0 & 0xfe == 0xfc {
        (6, c0 & 0x01)
    } else {
        return Dec::Err;
    };
    if b.len() < cnt {
        if b[1..].iter().all(|&x| x & 0xc0 == 0x80) {
            return Dec::Partial;
        }
        return Dec::Err;
    }
    for &x in &b[1..cnt] {
        if x & 0xc0 != 0x80 {
            return Dec::Err;
        }
        ch = (ch << 6) | (x as u32 & 0x3f);
    }
    if (cnt > 2 && (ch >> (5 * cnt - 4)) == 0) || (0xd800..=0xdfff).contains(&ch) {
        return Dec::Err;
    }
    Dec::Ok(ch, cnt)
}

/// Codifica como o fputwc (UTF-8 até 0x7fffffff, ou o byte no locale C).
#[inline]
pub fn encode(c: u32, utf8: bool, out: &mut Vec<u8>) {
    if c < 0x80 || !utf8 {
        out.push(c as u8);
    } else if c < 0x800 {
        out.extend_from_slice(&[0xc0 | (c >> 6) as u8, 0x80 | (c & 0x3f) as u8]);
    } else if c < 0x10000 {
        out.extend_from_slice(&[0xe0 | (c >> 12) as u8, 0x80 | ((c >> 6) & 0x3f) as u8, 0x80 | (c & 0x3f) as u8]);
    } else if c < 0x200000 {
        out.extend_from_slice(&[0xf0 | (c >> 18) as u8, 0x80 | ((c >> 12) & 0x3f) as u8, 0x80 | ((c >> 6) & 0x3f) as u8, 0x80 | (c & 0x3f) as u8]);
    } else if c < 0x4000000 {
        out.extend_from_slice(&[0xf8 | (c >> 24) as u8, 0x80 | ((c >> 18) & 0x3f) as u8, 0x80 | ((c >> 12) & 0x3f) as u8, 0x80 | ((c >> 6) & 0x3f) as u8, 0x80 | (c & 0x3f) as u8]);
    } else {
        out.extend_from_slice(&[0xfc | (c >> 30) as u8, 0x80 | ((c >> 24) & 0x3f) as u8, 0x80 | ((c >> 18) & 0x3f) as u8, 0x80 | ((c >> 12) & 0x3f) as u8, 0x80 | ((c >> 6) & 0x3f) as u8, 0x80 | (c & 0x3f) as u8]);
    }
}

pub struct WReader {
    fd: i32,
    utf8: bool,
    buf: Vec<u8>,
    rpos: usize,
    rend: usize,
    /// caracteres já convertidos do pedaço atual
    wide: Vec<u32>,
    wpos: usize,
    pub eof: bool,
    pub err: bool,
}

pub enum W {
    C(u32),
    /// WEOF; o número é o errno (0 = fim de arquivo normal)
    Eof(i32),
}

fn bufsize(fd: i32) -> usize {
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe { libc::fstat(fd, &mut st) } == 0 && st.st_blksize > 0 && (st.st_blksize as usize) < 8192 {
        st.st_blksize as usize
    } else {
        8192
    }
}

impl WReader {
    pub fn new(fd: i32, utf8: bool) -> WReader {
        let n = bufsize(fd);
        WReader { fd, utf8, buf: vec![0; n], rpos: 0, rend: 0, wide: Vec::with_capacity(n), wpos: 0, eof: false, err: false }
    }

    /// Converte buf[from..to] até o fim, um erro ou um pedaço incompleto.
    /// Devolve (bytes usados, deu erro).
    fn convert(&mut self, from: usize, to: usize) -> (usize, bool) {
        let mut i = from;
        while i < to {
            match decode(&self.buf[i..to], self.utf8) {
                Dec::Ok(c, n) => {
                    self.wide.push(c);
                    i += n;
                }
                Dec::Partial => return (i - from, false),
                Dec::Err => return (i - from, true),
            }
        }
        (i - from, false)
    }

    fn sysread(&mut self, at: usize) -> isize {
        loop {
            let r = unsafe { libc::read(self.fd, self.buf[at..].as_mut_ptr() as *mut libc::c_void, self.buf.len() - at) };
            if r < 0 && crate::comum::errno() == libc::EINTR {
                continue;
            }
            return r;
        }
    }

    #[inline]
    pub fn getc(&mut self) -> W {
        if self.wpos < self.wide.len() {
            let c = self.wide[self.wpos];
            self.wpos += 1;
            return W::C(c);
        }
        self.underflow()
    }

    fn underflow(&mut self) -> W {
        if self.eof {
            return W::Eof(0);
        }
        self.wide.clear();
        self.wpos = 0;
        if self.rpos < self.rend {
            let (used, err) = self.convert(self.rpos, self.rend);
            self.rpos += used;
            if !self.wide.is_empty() {
                return self.getc();
            }
            if err {
                self.err = true;
                return W::Eof(libc::EILSEQ);
            }
            self.buf.copy_within(self.rpos..self.rend, 0);
            self.rend -= self.rpos;
            self.rpos = 0;
        } else {
            self.rpos = 0;
            self.rend = 0;
        }
        // naccbuf: bytes guardados que ainda não formam caractere
        let mut acc: Vec<u8> = Vec::new();
        loop {
            let count = self.sysread(self.rend);
            let rerr = if count < 0 { crate::comum::errno() } else { 0 };
            let count = if count <= 0 {
                if count == 0 && acc.is_empty() {
                    self.eof = true;
                } else {
                    self.err = true;
                }
                0
            } else {
                count as usize
            };
            if count == 0 {
                if !acc.is_empty() {
                    return W::Eof(libc::EILSEQ);
                }
                return W::Eof(rerr);
            }
            let old_end = self.rend;
            self.rend += count;
            if acc.is_empty() {
                let (used, err) = self.convert(self.rpos, self.rend);
                self.rpos += used;
                if !self.wide.is_empty() {
                    return self.getc();
                }
                if err {
                    self.err = true;
                    return W::Eof(libc::EILSEQ);
                }
                if self.rpos > 0 {
                    // usou parte do buffer sem gerar nada (não acontece com UTF-8/ASCII)
                    self.buf.copy_within(self.rpos..self.rend, 0);
                    self.rend -= self.rpos;
                    self.rpos = 0;
                    continue;
                }
                acc.extend_from_slice(&self.buf[self.rpos..self.rend]);
                if acc.len() >= 16 {
                    self.err = true;
                    return W::Eof(libc::EILSEQ);
                }
            } else {
                // junta no accbuf (até 16 bytes) e converte de lá
                let to_copy = (16 - acc.len()).min(count);
                let naccold = acc.len();
                acc.extend_from_slice(&self.buf[old_end..old_end + to_copy]);
                let mut i = 0;
                let mut err = false;
                while i < acc.len() {
                    match decode(&acc[i..], self.utf8) {
                        Dec::Ok(c, n) => {
                            self.wide.push(c);
                            i += n;
                        }
                        Dec::Partial => break,
                        Dec::Err => {
                            err = true;
                            break;
                        }
                    }
                }
                // read_ptr anda o que foi usado além do que já estava no accbuf (aqui o
                // pedaço novo sempre começa no início do buffer)
                let _ = old_end;
                self.rpos = i.saturating_sub(naccold);
                if !self.wide.is_empty() {
                    return self.getc();
                }
                if err {
                    self.err = true;
                    return W::Eof(libc::EILSEQ);
                }
                if i > 0 {
                    acc.drain(..i);
                }
                if acc.len() == 16 {
                    self.err = true;
                    return W::Eof(libc::EILSEQ);
                }
            }
            self.rpos = 0;
            self.rend = 0;
        }
    }
}
