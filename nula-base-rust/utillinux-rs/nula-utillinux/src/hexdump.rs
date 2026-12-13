//! hexdump(1) e hd(1) do util-linux (text-utils/hexdump*.c). Licença BSD-4-Clause-UC
//! (Universidade da Califórnia), igual ao original.
//!
//! Segue o 2.41.4 (o do Void): opção -X/--one-byte-hex e o laço de exibição que para no fim do
//! bloco (variável `rem`). Com NULA_UL_COMPAT=2.39 faz como o 2.39 (sem -X, sem o `rem`).
//!
//! O printf dos formatos (-e/-f) é refeito aqui (d i o u x X com ll, e f g E G, s, c, com as
//! flags "-+ #0", largura e precisão) igual ao da glibc. Vai pro C (mesmos argumentos, antes de
//! escrever qualquer coisa): -h, -V, -L/--color, formatos com "_L" (cores), TERMINAL_COLORS_DEBUG,
//! locale de números/caracteres que não seja C/POSIX/C.*, formatos que o C lê fora da string
//! (comportamento indefinido: "\" no fim, "%" ou "%_" no fim de unidade com contagem de bytes,
//! número grande demais em .precisão), %s sem precisão segura, especificação de printf que não
//! seja flags+largura+.precisão nessa ordem, largura ou precisão enormes, contagens negativas ou
//! blocos enormes, e -n que vire negativo (o C lê além do buffer).

use crate::comum::{eprint_bytes, errno, fim, short_name, Out};
use crate::gnu_getopt::{Getopt, LongOpt, NO, OPT, REQ};

const F_ADDRESS: u32 = 0x001;
const F_BPAD: u32 = 0x002;
const F_C: u32 = 0x004;
const F_CHAR: u32 = 0x008;
const F_DBL: u32 = 0x010;
const F_INT: u32 = 0x020;
const F_P: u32 = 0x040;
const F_STR: u32 = 0x080;
const F_U: u32 = 0x100;
const F_UINT: u32 = 0x200;
const F_TEXT: u32 = 0x400;

const F_IGNORE: u32 = 0x01;
const F_SETREP: u32 = 0x02;

const SPEC: &[u8] = b".#-+ 0123456789";
const LIMITE_LARGURA: usize = 1 << 16;
const LIMITE_BLOCO: i64 = 1 << 24;

#[derive(Clone, Copy, PartialEq)]
enum VFlag {
    All,
    Dup,
    First,
    Wait,
}

/// Especificação de printf já entendida: texto antes do '%', flags, largura, precisão e a
/// posição do caractere de conversão dentro do fmt.
#[derive(Clone, Default)]
struct Spec {
    pct: usize,
    menos: bool,
    mais: bool,
    espaco: bool,
    cerq: bool,
    zero: bool,
    largura: usize,
    prec: Option<usize>,
}

struct Pr {
    flags: u32,
    bcnt: i32,
    fmt: Vec<u8>,
    cchar: usize,
    nospace: Option<usize>,
    spec: Spec,
}

struct Fu {
    flags: u32,
    reps: i32,
    bcnt: i32,
    fmt: Vec<u8>,
    prs: Vec<Pr>,
}

struct Fs {
    fus: Vec<Fu>,
    bcnt: i32,
}

/// Saída antecipada: erro como o errx/err do C, ou repasse pro C.
enum Falha {
    Errx(Vec<u8>),
    Err(Vec<u8>, i32),
    C,
}

fn compat239() -> bool {
    std::env::var("NULA_UL_COMPAT").map(|v| v == "2.39").unwrap_or(false)
}

fn isspace(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

fn isprint(c: u8) -> bool {
    (0x20..0x7f).contains(&c)
}

/// Locale de números e de caracteres que o Rust sabe imitar (C, POSIX, C.*).
fn locale_simples() -> bool {
    let get = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
    for cat in ["LC_NUMERIC", "LC_CTYPE"] {
        if let Some(v) = get("LC_ALL").or_else(|| get(cat)).or_else(|| get("LANG")) {
            let v = v.as_encoded_bytes();
            if !(v == b"C" || v == b"POSIX" || v.starts_with(b"C.")) {
                return false;
            }
        }
    }
    true
}

/// Leitura de bytes de uma string C (com o NUL no fim); passar do fim é comportamento indefinido
/// no C, então marca pra repassar.
struct Cs<'a> {
    s: &'a [u8],
    ub: bool,
}

impl<'a> Cs<'a> {
    #[inline]
    fn at(&mut self, i: usize) -> u8 {
        if i < self.s.len() {
            self.s[i]
        } else {
            if i > self.s.len() {
                self.ub = true;
            }
            0
        }
    }
}

/// strtol(s+i, &end, 10) como int (truncado); None = errno (estouro). s[i] é dígito.
fn next_number(s: &[u8], i: usize) -> Option<(i32, usize)> {
    let mut v: u64 = 0;
    let mut k = i;
    let mut est = false;
    while k < s.len() && s[k].is_ascii_digit() {
        match v.checked_mul(10).and_then(|x| x.checked_add((s[k] - b'0') as u64)) {
            Some(x) if x <= i64::MAX as u64 => v = x,
            _ => est = true,
        }
        k += 1;
    }
    if est {
        return None;
    }
    Some((v as i64 as i32, k))
}

fn skip_space(s: &[u8], mut i: usize) -> usize {
    while i < s.len() && isspace(s[i]) {
        i += 1;
    }
    i
}

/// escape() do C, com o defeito dele: só a letra da sequência com barra é escrita (em p2); os
/// outros caracteres não andam pra trás, e o NUL final cai em p2. Assim "\\n" no fim vira "\n",
/// mas no meio sobra letra repetida e o último caractere some. None = barra no fim (o C lê além
/// da string).
fn escape(s: &[u8]) -> Option<Vec<u8>> {
    let mut b = s.to_vec();
    let n = b.len();
    let (mut p1, mut p2) = (0usize, 0usize);
    loop {
        if p1 >= n {
            if p2 < n {
                b[p2] = 0;
            }
            break;
        }
        if b[p1] == b'\\' {
            p1 += 1;
            if p1 >= n {
                return None;
            }
            b[p2] = match b[p1] {
                b'a' => 7,
                b'b' => 8,
                b'f' => 12,
                b'n' => b'\n',
                b'r' => b'\r',
                b't' => b'\t',
                b'v' => 11,
                c => c,
            };
        }
        p1 += 1;
        p2 += 1;
    }
    let fim = b.iter().position(|&c| c == 0).unwrap_or(n);
    b.truncate(fim);
    Some(b)
}

fn badfmt(fmt: &[u8]) -> Falha {
    let mut m = b"bad format {".to_vec();
    m.extend_from_slice(fmt);
    m.push(b'}');
    Falha::Errx(m)
}

fn badcnt(s: &[u8]) -> Falha {
    let mut m = b"bad byte count for conversion character ".to_vec();
    m.extend_from_slice(s);
    Falha::Errx(m)
}

fn badconv(s: &[u8]) -> Falha {
    let mut m = b"bad conversion character %".to_vec();
    m.extend_from_slice(s);
    Falha::Errx(m)
}

fn add_fmt(fmt0: &[u8], fss: &mut Vec<Fs>) -> Result<(), Falha> {
    // a string do C acaba no primeiro NUL
    let fmt = fmt0.split(|&c| c == 0).next().unwrap_or(&[]);
    let mut fs = Fs { fus: Vec::new(), bcnt: 0 };
    let mut p = 0usize;
    loop {
        p = skip_space(fmt, p);
        if p >= fmt.len() {
            break;
        }
        let mut fu = Fu { flags: 0, reps: 1, bcnt: 0, fmt: Vec::new(), prs: Vec::new() };
        if fmt[p].is_ascii_digit() {
            match next_number(fmt, p) {
                Some((n, e)) => {
                    fu.reps = n;
                    p = e;
                }
                None => {
                    fss.push(fs);
                    return Err(badfmt(fmt));
                }
            }
            let c = fmt.get(p).copied().unwrap_or(0);
            if !isspace(c) && c != b'/' {
                fss.push(fs);
                return Err(badfmt(fmt));
            }
            fu.flags = F_SETREP;
            p = skip_space(fmt, p + 1);
        }
        if fmt.get(p) == Some(&b'/') {
            p = skip_space(fmt, p + 1);
        }
        if fmt.get(p).map_or(false, |c| c.is_ascii_digit()) {
            match next_number(fmt, p) {
                Some((n, e)) => {
                    fu.bcnt = n;
                    p = e;
                }
                None => return Err(badfmt(fmt)),
            }
            if !fmt.get(p).map_or(false, |&c| isspace(c)) {
                return Err(badfmt(fmt));
            }
            p = skip_space(fmt, p + 1);
        }
        if fmt.get(p) != Some(&b'"') {
            return Err(badfmt(fmt));
        }
        p += 1;
        let savep = p;
        while fmt.get(p) != Some(&b'"') {
            if p >= fmt.len() {
                return Err(badfmt(fmt));
            }
            p += 1;
        }
        match escape(&fmt[savep..p]) {
            Some(e) => fu.fmt = e,
            None => return Err(Falha::C),
        }
        p += 1;
        fs.fus.push(fu);
    }
    fss.push(fs);
    Ok(())
}

fn first_letter(c: u8, f: &[u8]) -> bool {
    // strchr(f, c): o NUL também "acha"
    c == 0 || f.contains(&c)
}

fn block_size(fs: &Fs) -> Result<i64, Falha> {
    let mut cursize: i64 = 0;
    for fu in &fs.fus {
        if fu.bcnt != 0 {
            cursize += fu.bcnt as i64 * fu.reps as i64;
            continue;
        }
        let mut bcnt: i64 = 0;
        let mut prec: i32 = 0;
        let mut cs = Cs { s: &fu.fmt, ub: false };
        let mut f = 0usize;
        while cs.at(f) != 0 {
            if cs.at(f) != b'%' {
                f += 1;
                continue;
            }
            loop {
                f += 1;
                let c = cs.at(f);
                if !(SPEC[1..].contains(&c) && c != 0) {
                    break;
                }
            }
            if cs.at(f) == b'.' {
                f += 1;
                if cs.at(f).is_ascii_digit() {
                    match next_number(&fu.fmt, f) {
                        Some((n, e)) => {
                            prec = n;
                            f = e;
                        }
                        None => return Err(Falha::C),
                    }
                }
            }
            let c = cs.at(f);
            if c == 0 {
                return Err(badfmt(&fu.fmt));
            }
            if b"diouxX".contains(&c) {
                bcnt += 4;
            } else if b"efgEG".contains(&c) {
                bcnt += 8;
            } else if c == b's' {
                bcnt += prec as i64;
            } else if c == b'c' {
                bcnt += 1;
            } else if c == b'_' {
                f += 1;
                let d = cs.at(f);
                if d == 0 {
                    return Err(Falha::C);
                }
                if first_letter(d, b"cpu") {
                    bcnt += 1;
                }
            }
            f += 1;
            if cs.ub {
                return Err(Falha::C);
            }
        }
        cursize += bcnt * fu.reps as i64;
    }
    Ok(cursize)
}

/// Lê "flags largura .precisão" como o printf da glibc. None = forma que a gente não imita.
fn parse_spec(fmt: &[u8], pct: usize, conv: usize) -> Option<Spec> {
    let mut sp = Spec { pct, ..Default::default() };
    let m = &fmt[pct + 1..conv];
    let mut i = 0;
    while i < m.len() {
        match m[i] {
            b'-' => sp.menos = true,
            b'+' => sp.mais = true,
            b' ' => sp.espaco = true,
            b'#' => sp.cerq = true,
            b'0' => sp.zero = true,
            _ => break,
        }
        i += 1;
    }
    let ini = i;
    while i < m.len() && m[i].is_ascii_digit() {
        i += 1;
    }
    if i > ini {
        if i - ini > 7 {
            return None;
        }
        sp.largura = std::str::from_utf8(&m[ini..i]).ok()?.parse().ok()?;
    }
    if i < m.len() && m[i] == b'.' {
        i += 1;
        let ini = i;
        while i < m.len() && m[i].is_ascii_digit() {
            i += 1;
        }
        if i - ini > 7 {
            return None;
        }
        sp.prec = Some(if i > ini { std::str::from_utf8(&m[ini..i]).ok()?.parse().ok()? } else { 0 });
    }
    if i != m.len() || sp.largura > LIMITE_LARGURA || sp.prec.map_or(false, |p| p > LIMITE_LARGURA) {
        return None;
    }
    Some(sp)
}

fn rewrite_rules(fs: &mut Fs, blocksize: i64, endfu: &mut Option<(usize, usize)>, fsi: usize) -> Result<(), Falha> {
    let nfus = fs.fus.len();
    for (fui, fu) in fs.fus.iter_mut().enumerate() {
        let mut nconv = 0;
        let base = fu.fmt.clone();
        let mut fmtp = 0usize;
        let mut prec: i32 = 0;
        let mut cs = Cs { s: &base, ub: false };
        while cs.at(fmtp) != 0 {
            let mut p1 = fmtp;
            while cs.at(p1) != 0 && cs.at(p1) != b'%' {
                p1 += 1;
            }
            if cs.at(p1) == 0 {
                fu.prs.push(Pr { flags: F_TEXT, bcnt: 0, fmt: base[fmtp..].to_vec(), cchar: 0, nospace: None, spec: Spec::default() });
                break;
            }
            let pct = p1;
            #[derive(PartialEq)]
            enum Sok {
                Not,
                Bcnt,
                Prec,
            }
            let sokay;
            if fu.bcnt != 0 {
                sokay = Sok::Bcnt;
                p1 += 1;
                loop {
                    let c = cs.at(p1);
                    if c == 0 {
                        // strchr(spec, '\0') acha o fim: o C segue lendo além da string
                        return Err(Falha::C);
                    }
                    if !SPEC.contains(&c) {
                        break;
                    }
                    p1 += 1;
                }
            } else {
                loop {
                    p1 += 1;
                    let c = cs.at(p1);
                    if c == 0 {
                        return Err(Falha::C);
                    }
                    if !SPEC[1..].contains(&c) {
                        break;
                    }
                }
                if cs.at(p1) == b'.' && {
                    p1 += 1;
                    cs.at(p1).is_ascii_digit()
                } {
                    sokay = Sok::Prec;
                    match next_number(&base, p1) {
                        Some((n, e)) => {
                            prec = n;
                            p1 = e;
                        }
                        None => return Err(Falha::C),
                    }
                } else {
                    sokay = Sok::Not;
                }
            }
            let mut p2 = p1 + 1;
            let c0 = cs.at(p1);
            let mut csv: Vec<u8> = vec![c0];
            let mut pr = Pr { flags: 0, bcnt: 0, fmt: Vec::new(), cchar: 0, nospace: None, spec: Spec::default() };
            let ate = |a: usize, n: usize| -> Vec<u8> { base[a..(a + n).min(base.len())].to_vec() };
            if c0 == b'c' {
                pr.flags = F_CHAR;
                match fu.bcnt {
                    0 | 1 => pr.bcnt = 1,
                    _ => return Err(badcnt(&ate(p1, 1))),
                }
            } else if b"diouxX".contains(&c0) && c0 != 0 {
                pr.flags = if b"di".contains(&c0) { F_INT } else { F_UINT };
                csv = vec![b'l', b'l', c0];
                match fu.bcnt {
                    0 => pr.bcnt = 4,
                    1 | 2 | 4 | 8 => pr.bcnt = fu.bcnt,
                    _ => return Err(badcnt(&ate(p1, 1))),
                }
            } else if b"efgEG".contains(&c0) && c0 != 0 {
                pr.flags = F_DBL;
                match fu.bcnt {
                    0 => pr.bcnt = 8,
                    4 | 8 => pr.bcnt = fu.bcnt,
                    _ => return Err(badcnt(&ate(p1, 1))),
                }
            } else if c0 == b's' {
                pr.flags = F_STR;
                match sokay {
                    Sok::Not => return Err(Falha::Errx(b"%s requires a precision or a byte count".to_vec())),
                    Sok::Bcnt => pr.bcnt = fu.bcnt,
                    Sok::Prec => pr.bcnt = prec,
                }
            } else if c0 == b'_' {
                p2 += 1;
                let c1 = cs.at(p1 + 1);
                match c1 {
                    b'A' | b'a' => {
                        if c1 == b'A' {
                            *endfu = Some((fsi, fui));
                            fu.flags |= F_IGNORE;
                        }
                        pr.flags = F_ADDRESS;
                        p2 += 1;
                        let c2 = cs.at(p1 + 2);
                        if c2 == 0 {
                            return Err(Falha::C);
                        }
                        if b"dox".contains(&c2) {
                            csv = vec![b'l', b'l', c2];
                        } else {
                            return Err(badconv(&ate(p1, 3)));
                        }
                    }
                    b'c' | b'p' | b'u' => {
                        pr.flags = match c1 {
                            b'c' => F_C,
                            b'p' => F_P,
                            _ => F_U,
                        };
                        if c1 == b'p' {
                            csv = vec![b'c'];
                        }
                        match fu.bcnt {
                            0 | 1 => pr.bcnt = 1,
                            _ => return Err(badcnt(&ate(p1, 2))),
                        }
                    }
                    0 => return Err(Falha::C),
                    _ => return Err(badconv(&ate(p1, 2))),
                }
            } else {
                if c0 == 0 {
                    return Err(Falha::C);
                }
                return Err(badconv(&ate(p1, 1)));
            }
            // "_L" (cores) nunca chega aqui: o main já mandou pro C
            let mut f = base[fmtp..p1].to_vec();
            let cchar = f.len();
            f.extend_from_slice(&csv);
            pr.cchar = cchar;
            pr.fmt = f;
            if cs.ub || p2 > base.len() {
                return Err(Falha::C);
            }
            let fmtp_ant = fmtp;
            fmtp = p2;
            let flags = pr.flags;
            // spec: a conversão começa no cchar (com "ll" pros inteiros e endereços)
            match parse_spec(&pr.fmt, pct - fmtp_ant, cchar) {
                Some(s) => pr.spec = s,
                None => return Err(Falha::C),
            }
            fu.prs.push(pr);
            if flags & F_ADDRESS == 0 && fu.bcnt != 0 {
                let ja = nconv;
                nconv += 1;
                if ja != 0 {
                    return Err(Falha::Errx(b"byte count with multiple conversion characters".to_vec()));
                }
            }
        }
        if fu.bcnt == 0 {
            let soma: i64 = fu.prs.iter().map(|p| p.bcnt as i64).sum();
            if soma > i32::MAX as i64 {
                return Err(Falha::C);
            }
            fu.bcnt = soma as i32;
        }
    }
    for (k, fu) in fs.fus.iter_mut().enumerate() {
        if k + 1 == nfus && (fs.bcnt as i64) < blocksize && fu.flags & F_SETREP == 0 && fu.bcnt != 0 {
            let r = fu.reps as i64 + (blocksize - fs.bcnt as i64) / fu.bcnt as i64;
            if r > i32::MAX as i64 {
                return Err(Falha::C);
            }
            fu.reps = r as i32;
        }
        if fu.reps > 1 {
            if let Some(pr) = fu.prs.last_mut() {
                if pr.fmt.last().map_or(false, |&c| isspace(c)) {
                    pr.nospace = Some(pr.fmt.len() - 1);
                }
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- printf da glibc

fn pad(o: &mut Vec<u8>, n: usize, c: u8) {
    for _ in 0..n {
        o.push(c);
    }
}

fn justifica(o: &mut Vec<u8>, sp: &Spec, corpo: &[u8]) {
    if corpo.len() >= sp.largura {
        o.extend_from_slice(corpo);
    } else if sp.menos {
        o.extend_from_slice(corpo);
        pad(o, sp.largura - corpo.len(), b' ');
    } else {
        pad(o, sp.largura - corpo.len(), b' ');
        o.extend_from_slice(corpo);
    }
}

/// %d %i (com sinal) e %o %u %x %X (sem sinal), com ll
fn p_int(o: &mut Vec<u8>, sp: &Spec, conv: u8, v: u64, signed: bool) {
    let (neg, mag) = if signed && (v as i64) < 0 { (true, (v as i64).unsigned_abs()) } else { (false, v) };
    let mut dig = [0u8; 24];
    let mut n = 0;
    let (base, hexa): (u64, &[u8]) = match conv {
        b'o' => (8, b"0123456789abcdef"),
        b'x' => (16, b"0123456789abcdef"),
        b'X' => (16, b"0123456789ABCDEF"),
        _ => (10, b"0123456789"),
    };
    let mut m = mag;
    while m != 0 {
        dig[n] = hexa[(m % base) as usize];
        m /= base;
        n += 1;
    }
    let digs: Vec<u8> = dig[..n].iter().rev().copied().collect();
    let mut corpo: Vec<u8> = Vec::with_capacity(24);
    let prec = sp.prec.unwrap_or(1);
    let mut zeros = prec.saturating_sub(digs.len());
    if conv == b'o' && sp.cerq && zeros == 0 && digs.first() != Some(&b'0') {
        zeros = 1;
    }
    let mut prefixo: Vec<u8> = Vec::new();
    if neg {
        prefixo.push(b'-');
    } else if signed && sp.mais {
        prefixo.push(b'+');
    } else if signed && sp.espaco {
        prefixo.push(b' ');
    }
    if sp.cerq && (conv == b'x' || conv == b'X') && mag != 0 {
        prefixo.push(b'0');
        prefixo.push(conv);
    }
    let tam = prefixo.len() + zeros + digs.len();
    if !sp.menos && sp.zero && sp.prec.is_none() && tam < sp.largura {
        zeros += sp.largura - tam;
    }
    corpo.extend_from_slice(&prefixo);
    pad(&mut corpo, zeros, b'0');
    corpo.extend_from_slice(&digs);
    justifica(o, sp, &corpo);
}

fn p_str(o: &mut Vec<u8>, sp: &Spec, s: &[u8]) {
    let s = s.split(|&c| c == 0).next().unwrap_or(&[]);
    let s = match sp.prec {
        Some(p) if p < s.len() => &s[..p],
        _ => s,
    };
    justifica(o, sp, s);
}

fn p_chr(o: &mut Vec<u8>, sp: &Spec, c: u8) {
    justifica(o, sp, &[c]);
}

/// expoente decimal e mantissa de format!("{:.p$e}")
fn em_e(x: f64, p: usize) -> (Vec<u8>, i32) {
    let s = format!("{:.*e}", p, x);
    let k = s.find('e').unwrap_or(s.len());
    let ex: i32 = s[k + 1..].parse().unwrap_or(0);
    (s[..k].as_bytes().to_vec(), ex)
}

fn com_exp(o: &mut Vec<u8>, mant: &[u8], ex: i32, maiusc: bool) {
    o.extend_from_slice(mant);
    o.push(if maiusc { b'E' } else { b'e' });
    o.push(if ex < 0 { b'-' } else { b'+' });
    let a = ex.unsigned_abs();
    if a < 10 {
        o.push(b'0');
    }
    o.extend_from_slice(a.to_string().as_bytes());
}

fn p_dbl(o: &mut Vec<u8>, sp: &Spec, conv: u8, x: f64) {
    let neg = x.is_sign_negative();
    let mut sinal: Vec<u8> = Vec::new();
    if neg {
        sinal.push(b'-');
    } else if sp.mais {
        sinal.push(b'+');
    } else if sp.espaco {
        sinal.push(b' ');
    }
    let maiusc = conv.is_ascii_uppercase();
    if !x.is_finite() {
        let t: &[u8] = match (x.is_nan(), maiusc) {
            (true, false) => b"nan",
            (true, true) => b"NAN",
            (false, false) => b"inf",
            (false, true) => b"INF",
        };
        let mut c = sinal;
        c.extend_from_slice(t);
        justifica(o, sp, &c);
        return;
    }
    let a = x.abs();
    let p = sp.prec.unwrap_or(6);
    let mut num: Vec<u8> = Vec::new();
    match conv {
        b'f' => {
            num.extend_from_slice(format!("{:.*}", p, a).as_bytes());
            if sp.cerq && p == 0 {
                num.push(b'.');
            }
        }
        b'e' | b'E' => {
            let (mut m, ex) = em_e(a, p);
            if sp.cerq && p == 0 {
                m.push(b'.');
            }
            com_exp(&mut num, &m, ex, maiusc);
        }
        _ => {
            let pp = if p == 0 { 1 } else { p };
            let (_, ex) = em_e(a, pp - 1);
            if (pp as i64) > ex as i64 && ex >= -4 {
                let fp = (pp as i64 - 1 - ex as i64) as usize;
                num.extend_from_slice(format!("{:.*}", fp, a).as_bytes());
                if sp.cerq {
                    if !num.contains(&b'.') {
                        num.push(b'.');
                    }
                } else if num.contains(&b'.') {
                    while num.last() == Some(&b'0') {
                        num.pop();
                    }
                    if num.last() == Some(&b'.') {
                        num.pop();
                    }
                }
            } else {
                let (mut m, ex) = em_e(a, pp - 1);
                if sp.cerq {
                    if !m.contains(&b'.') {
                        m.push(b'.');
                    }
                } else if m.contains(&b'.') {
                    while m.last() == Some(&b'0') {
                        m.pop();
                    }
                    if m.last() == Some(&b'.') {
                        m.pop();
                    }
                }
                com_exp(&mut num, &m, ex, maiusc);
            }
        }
    }
    let tam = sinal.len() + num.len();
    let mut corpo = sinal;
    if !sp.menos && sp.zero && tam < sp.largura {
        pad(&mut corpo, sp.largura - tam, b'0');
    }
    corpo.extend_from_slice(&num);
    justifica(o, sp, &corpo);
}

// ---------------------------------------------------------------- entrada (o "stdin" do C)

struct Entrada {
    fd: i32,
    buf: Vec<u8>,
    ini: usize,
    fimb: usize,
    erro: bool,
    eof: bool,
}

impl Entrada {
    fn le(&mut self, dest: &mut [u8]) -> usize {
        // fread(dest, 1, n): até encher ou EOF/erro
        let mut n = 0;
        while n < dest.len() {
            if self.ini < self.fimb {
                let k = (self.fimb - self.ini).min(dest.len() - n);
                dest[n..n + k].copy_from_slice(&self.buf[self.ini..self.ini + k]);
                self.ini += k;
                n += k;
                continue;
            }
            if self.eof {
                break;
            }
            let falta = dest.len() - n;
            if falta >= self.buf.len() {
                let r = unsafe { libc::read(self.fd, dest[n..].as_mut_ptr() as *mut libc::c_void, falta) };
                if r < 0 {
                    if errno() == libc::EINTR {
                        continue;
                    }
                    self.erro = true;
                    break;
                }
                if r == 0 {
                    self.eof = true;
                    break;
                }
                n += r as usize;
                continue;
            }
            let r = unsafe { libc::read(self.fd, self.buf.as_mut_ptr() as *mut libc::c_void, self.buf.len()) };
            if r < 0 {
                if errno() == libc::EINTR {
                    continue;
                }
                self.erro = true;
                break;
            }
            if r == 0 {
                self.eof = true;
                break;
            }
            self.ini = 0;
            self.fimb = r as usize;
        }
        n
    }

    /// freopen(nome, "r", stdin). Err(errno) deixa o stdin fechado (fileno == -1).
    fn reabre(&mut self, nome: &[u8]) -> Result<(), i32> {
        if self.fd >= 0 {
            unsafe { libc::close(self.fd) };
        }
        self.ini = 0;
        self.fimb = 0;
        self.erro = false;
        self.eof = false;
        let mut z = nome.to_vec();
        z.push(0);
        let fd = unsafe { libc::open(z.as_ptr() as *const libc::c_char, libc::O_RDONLY) };
        if fd < 0 {
            let e = errno();
            self.fd = -1;
            return Err(e);
        }
        self.fd = fd;
        Ok(())
    }
}

struct Hex {
    prog: Vec<u8>,
    out: Out,
    fss: Vec<Fs>,
    endfu: Option<(usize, usize)>,
    blocksize: i64,
    exitval: i32,
    length: i64,
    skip: i64,
    vflag: VFlag,
    address: i64,
    eaddress: i64,
    // next()
    args: Vec<Vec<u8>>,
    argi: usize,
    done: i32,
    inp: Entrada,
    // get()
    ateof: bool,
    curp: Vec<u8>,
    savp: Vec<u8>,
    iniciado: bool,
    c239: bool,
    tmp: Vec<u8>,
    argv_todo: Vec<Vec<u8>>,
    base_args: usize,
}

impl Hex {
    fn sai(&mut self, code: i32) -> ! {
        let p = self.prog.clone();
        fim(&mut self.out, &p, code, 1)
    }

    fn warn_nome(&mut self, nome: &[u8], e: i32) {
        crate::comum::warn(&self.prog, nome, e);
    }

    fn doskip(&mut self, nome: &[u8], statok: bool) {
        if statok {
            let mut st: libc::stat = unsafe { std::mem::zeroed() };
            if unsafe { libc::fstat(self.inp.fd, &mut st) } != 0 {
                let e = errno();
                self.warn_nome(nome, e);
                self.sai(1);
            }
            if (st.st_mode & libc::S_IFMT) == libc::S_IFREG && self.skip > st.st_size {
                self.skip -= st.st_size;
                self.address += st.st_size;
                return;
            }
        }
        // fseek(stdin, skip, SEEK_SET)
        self.inp.ini = 0;
        self.inp.fimb = 0;
        self.inp.eof = false;
        if unsafe { libc::lseek(self.inp.fd, self.skip, libc::SEEK_SET) } < 0 {
            let e = errno();
            self.warn_nome(nome, e);
            self.sai(1);
        }
        self.address += self.skip;
        self.skip = 0;
    }

    fn next(&mut self) -> bool {
        loop {
            let statok;
            if self.argi < self.args.len() {
                let nome = self.args[self.argi].clone();
                if let Err(e) = self.inp.reabre(&nome) {
                    self.warn_nome(&nome, e);
                    self.exitval = 1;
                    self.argi += 1;
                    continue;
                }
                statok = true;
                self.done = 1;
            } else {
                let d = self.done;
                self.done += 1;
                if d != 0 {
                    return false;
                }
                statok = false;
            }
            if self.skip != 0 {
                let nome = if statok { self.args[self.argi].clone() } else { b"stdin".to_vec() };
                self.doskip(&nome, statok);
            }
            if self.argi < self.args.len() {
                self.argi += 1;
            }
            if self.skip == 0 {
                return true;
            }
        }
    }

    /// get(): Some(()) com o bloco em curp, None no fim
    fn get(&mut self) -> bool {
        let bs = self.blocksize as usize;
        if !self.iniciado {
            self.iniciado = true;
            self.curp = vec![0u8; bs];
            self.savp = vec![0u8; bs];
        } else {
            std::mem::swap(&mut self.curp, &mut self.savp);
            self.address += self.blocksize;
        }
        let mut need = bs;
        let mut nread = 0usize;
        loop {
            if self.length == 0 || (self.ateof && !self.next()) {
                if need == bs {
                    return false;
                }
                if need == 0 && self.vflag != VFlag::All && self.curp[..nread] == self.savp[..nread] {
                    if self.vflag != VFlag::Dup {
                        self.out.put(b"*\n");
                    }
                    return false;
                }
                if need > 0 {
                    for b in &mut self.curp[nread..nread + need] {
                        *b = 0;
                    }
                }
                self.eaddress = self.address + nread as i64;
                return true;
            }
            if self.inp.fd == -1 {
                crate::comum::warnx(&self.prog, b"all input file arguments failed");
                return false;
            }
            let quer = if self.length == -1 { need } else { (self.length as usize).min(need) };
            let mut dest = std::mem::take(&mut self.curp);
            let n = self.inp.le(&mut dest[nread..nread + quer]);
            self.curp = dest;
            if n == 0 {
                if self.inp.erro {
                    let e = errno();
                    // warn("%s", _argv[-1])
                    let nome = self.anterior();
                    self.warn_nome(&nome, e);
                }
                self.ateof = true;
                continue;
            }
            self.ateof = false;
            if self.length != -1 {
                self.length -= n as i64;
            }
            need -= n;
            if need == 0 {
                if self.vflag == VFlag::All || self.vflag == VFlag::First || self.curp[..bs] != self.savp[..bs] {
                    if self.vflag == VFlag::Dup || self.vflag == VFlag::First {
                        self.vflag = VFlag::Wait;
                    }
                    return true;
                }
                if self.vflag == VFlag::Wait {
                    self.out.put(b"*\n");
                }
                self.vflag = VFlag::Dup;
                self.address += self.blocksize;
                need = bs;
                nread = 0;
            } else {
                nread += n;
            }
        }
    }

    /// _argv[-1]: o elemento do argv (já permutado pelo getopt) antes do arquivo atual
    fn anterior(&self) -> Vec<u8> {
        let k = self.base_args + self.argi;
        self.argv_todo.get(k.wrapping_sub(1)).cloned().unwrap_or_default()
    }

    fn print(&mut self, fsi: usize, fui: usize, pri: usize, bp: usize, trunca: bool) {
        let pr = &self.fss[fsi].fus[fui].prs[pri];
        let o = &mut self.tmp;
        o.clear();
        let fmt: &[u8] = if trunca { &pr.fmt[..pr.nospace.unwrap_or(pr.fmt.len())] } else { &pr.fmt };
        if pr.flags == F_TEXT {
            o.extend_from_slice(fmt.split(|&c| c == 0).next().unwrap_or(&[]));
        } else {
            let sp = &pr.spec;
            o.extend_from_slice(&fmt[..sp.pct]);
            let b = &self.curp[bp.min(self.curp.len())..];
            let byte = |i: usize| b.get(i).copied().unwrap_or(0);
            let conv = *fmt.last().unwrap_or(&b'x');
            match pr.flags {
                F_ADDRESS => p_int(o, sp, conv, self.address as u64, conv == b'd'),
                F_BPAD => p_str(o, sp, b""),
                F_C => {
                    let c = byte(0);
                    let s: Option<&[u8]> = match c {
                        0 => Some(b"\\0"),
                        7 => Some(b"\\a"),
                        8 => Some(b"\\b"),
                        12 => Some(b"\\f"),
                        b'\n' => Some(b"\\n"),
                        b'\r' => Some(b"\\r"),
                        b'\t' => Some(b"\\t"),
                        11 => Some(b"\\v"),
                        _ => None,
                    };
                    match s {
                        Some(s) => p_str(o, sp, s),
                        None if isprint(c) => p_chr(o, sp, c),
                        None => p_str(o, sp, format!("{:03o}", c).as_bytes()),
                    }
                }
                F_CHAR => p_chr(o, sp, byte(0)),
                F_DBL => {
                    let x = if pr.bcnt == 4 {
                        f32::from_ne_bytes([byte(0), byte(1), byte(2), byte(3)]) as f64
                    } else {
                        f64::from_ne_bytes([byte(0), byte(1), byte(2), byte(3), byte(4), byte(5), byte(6), byte(7)])
                    };
                    p_dbl(o, sp, conv, x);
                }
                F_INT => {
                    let v: i64 = match pr.bcnt {
                        1 => byte(0) as libc::c_char as i64,
                        2 => i16::from_ne_bytes([byte(0), byte(1)]) as i64,
                        4 => i32::from_ne_bytes([byte(0), byte(1), byte(2), byte(3)]) as i64,
                        _ => i64::from_ne_bytes([byte(0), byte(1), byte(2), byte(3), byte(4), byte(5), byte(6), byte(7)]),
                    };
                    p_int(o, sp, conv, v as u64, true);
                }
                F_P => {
                    let c = byte(0);
                    p_chr(o, sp, if isprint(c) { c } else { b'.' });
                }
                F_STR => {
                    let n = sp.prec.unwrap_or(0).min(b.len());
                    p_str(o, sp, &b[..n]);
                }
                F_U => {
                    const LIST: [&[u8]; 32] = [
                        b"nul", b"soh", b"stx", b"etx", b"eot", b"enq", b"ack", b"bel", b"bs", b"ht", b"lf", b"vt", b"ff", b"cr", b"so", b"si", b"dle",
                        b"dc1", b"dc2", b"dc3", b"dc4", b"nak", b"syn", b"etb", b"can", b"em", b"sub", b"esc", b"fs", b"gs", b"rs", b"us",
                    ];
                    let c = byte(0);
                    if c <= 0x1f {
                        p_str(o, sp, LIST[c as usize]);
                    } else if c == 0x7f {
                        p_str(o, sp, b"del");
                    } else if isprint(c) {
                        p_chr(o, sp, c);
                    } else {
                        p_int(o, sp, b'x', c as u64, false);
                    }
                }
                _ => {
                    // F_UINT
                    let v: u64 = match pr.bcnt {
                        1 => byte(0) as u64,
                        2 => u16::from_ne_bytes([byte(0), byte(1)]) as u64,
                        4 => u32::from_ne_bytes([byte(0), byte(1), byte(2), byte(3)]) as u64,
                        _ => u64::from_ne_bytes([byte(0), byte(1), byte(2), byte(3), byte(4), byte(5), byte(6), byte(7)]),
                    };
                    p_int(o, sp, conv, v, false);
                }
            }
        }
        let t = std::mem::take(&mut self.tmp);
        self.out.put(&t);
        self.tmp = t;
    }

    fn bpad(&mut self, fsi: usize, fui: usize, pri: usize) {
        let pr = &mut self.fss[fsi].fus[fui].prs[pri];
        pr.flags = F_BPAD;
        let mut f = pr.fmt[..pr.cchar].to_vec();
        f.push(b's');
        // tira as flags " -0+#" logo depois do '%'
        let pct = f.iter().position(|&c| c == b'%').unwrap_or(0);
        let mut k = pct + 1;
        while k < f.len() && b" -0+#".contains(&f[k]) {
            k += 1;
        }
        let mut g = f[..pct + 1].to_vec();
        g.extend_from_slice(&f[k..]);
        pr.cchar = g.len() - 1;
        pr.fmt = g;
        let conv = pr.cchar;
        pr.spec = parse_spec(&pr.fmt, pct, conv).unwrap_or_default();
        pr.spec.pct = pct;
        if pr.nospace.map_or(false, |n| n >= pr.fmt.len()) {
            pr.nospace = None;
        }
    }

    fn display(&mut self) {
        while self.get() {
            let mut bp = 0usize;
            let mut rem: i64 = self.blocksize;
            let saveaddress = self.address;
            for fsi in 0..self.fss.len() {
                for fui in 0..self.fss[fsi].fus.len() {
                    if self.fss[fsi].fus[fui].flags & F_IGNORE != 0 {
                        break;
                    }
                    let mut cnt = self.fss[fsi].fus[fui].reps;
                    while cnt != 0 && (self.c239 || rem >= 0) {
                        for pri in 0..self.fss[fsi].fus[fui].prs.len() {
                            let fl = self.fss[fsi].fus[fui].prs[pri].flags;
                            if self.eaddress != 0 && self.address >= self.eaddress && fl & (F_TEXT | F_BPAD) == 0 {
                                self.bpad(fsi, fui, pri);
                            }
                            let tr = cnt == 1 && self.fss[fsi].fus[fui].prs[pri].nospace.is_some();
                            self.print(fsi, fui, pri, bp, tr);
                            let b = self.fss[fsi].fus[fui].prs[pri].bcnt as i64;
                            self.address += b;
                            rem -= b;
                            if !self.c239 && rem < 0 {
                                break;
                            }
                            bp = (bp as i64 + b) as usize;
                        }
                        cnt = cnt.wrapping_sub(1);
                    }
                }
                bp = 0;
                rem = self.blocksize;
                self.address = saveaddress;
            }
        }
        if let Some((fsi, fui)) = self.endfu {
            if self.eaddress == 0 {
                if self.address == 0 {
                    return;
                }
                self.eaddress = self.address;
            }
            for pri in 0..self.fss[fsi].fus[fui].prs.len() {
                let fl = self.fss[fsi].fus[fui].prs[pri].flags;
                if fl == F_ADDRESS {
                    let ea = self.eaddress;
                    let sv = self.address;
                    self.address = ea;
                    self.print(fsi, fui, pri, 0, false);
                    self.address = sv;
                } else if fl == F_TEXT {
                    self.print(fsi, fui, pri, 0, false);
                }
            }
        }
    }
}

// campos que o print() usa e que não cabem no construtor acima
impl Hex {
    #[allow(clippy::too_many_arguments)]
    fn novo(prog: Vec<u8>, out: Out, fss: Vec<Fs>, endfu: Option<(usize, usize)>, blocksize: i64, length: i64, skip: i64, vflag: VFlag, args: Vec<Vec<u8>>, argv_todo: Vec<Vec<u8>>, base_args: usize) -> Hex {
        Hex {
            prog,
            out,
            fss,
            endfu,
            blocksize,
            exitval: 0,
            length,
            skip,
            vflag,
            address: 0,
            eaddress: 0,
            args,
            argi: 0,
            done: 0,
            inp: Entrada { fd: 0, buf: vec![0u8; 65536], ini: 0, fimb: 0, erro: false, eof: false },
            ateof: true,
            curp: Vec::new(),
            savp: Vec::new(),
            iniciado: false,
            c239: compat239(),
            tmp: Vec::with_capacity(256),
            argv_todo,
            base_args,
        }
    }
}

/// strtosize(): ul_parse_size do lib/strutils.c (locale C: ponto decimal ".")
pub fn strtosize(s: &[u8]) -> Result<u64, i32> {
    let s = s.split(|&c| c == 0).next().unwrap_or(&[]);
    if s.is_empty() {
        return Err(libc::EINVAL);
    }
    let mut p = 0;
    while p < s.len() && isspace(s[p]) {
        p += 1;
    }
    if s.get(p) == Some(&b'-') {
        return Err(libc::EINVAL);
    }
    let (x0, erro, fimn) = crate::numeros::strtoumax(s, 0);
    if fimn == 0 || (erro && (x0 == u64::MAX || x0 == 0)) {
        return Err(if erro { libc::ERANGE } else { libc::EINVAL });
    }
    let mut x = x0;
    if fimn == s.len() {
        return Ok(x);
    }
    let at = |i: usize| s.get(i).copied().unwrap_or(0);
    let mut p = fimn;
    let mut frac: u64 = 0;
    let mut frac_zeros = 0;
    let base: u64;
    loop {
        if at(p + 1) == b'i' && (at(p + 2) == b'B' || at(p + 2) == b'b') && at(p + 3) == 0 {
            base = 1024;
            break;
        } else if (at(p + 1) == b'B' || at(p + 1) == b'b') && at(p + 2) == 0 {
            base = 1000;
            break;
        } else if at(p + 1) != 0 {
            if frac == 0 && at(p) == b'.' {
                let mut q = p + 1;
                while at(q) == b'0' {
                    frac_zeros += 1;
                    q += 1;
                }
                let fstr = q;
                let fim2;
                if at(fstr).is_ascii_digit() {
                    let (f, e2, n2) = crate::numeros::strtoumax(&s[fstr..], 0);
                    if n2 == 0 || (e2 && (f == u64::MAX || f == 0)) {
                        return Err(if e2 { libc::ERANGE } else { libc::EINVAL });
                    }
                    frac = f;
                    fim2 = fstr + n2;
                } else {
                    fim2 = q;
                }
                if frac != 0 && at(fim2) == 0 {
                    return Err(libc::EINVAL);
                }
                if fim2 >= s.len() {
                    // o C lê *(p + 1) depois do fim da string
                    return Err(0);
                }
                p = fim2;
                continue;
            }
            return Err(libc::EINVAL);
        } else {
            base = 1024;
            break;
        }
    }
    let suf = b"KMGTPEZY";
    let suf2 = b"kmgtpezy";
    let c = at(p);
    let pwr = match suf.iter().position(|&k| k == c && c != 0) {
        Some(k) => k + 1,
        None => match suf2.iter().position(|&k| k == c && c != 0) {
            Some(k) => k + 1,
            None => return Err(libc::EINVAL),
        },
    };
    let escala = |x: &mut u64| -> i32 {
        for _ in 0..pwr {
            if u64::MAX / base < *x {
                return -libc::ERANGE;
            }
            *x *= base;
        }
        0
    };
    let rc = escala(&mut x);
    if frac != 0 {
        let mut frac_div: u64 = 10;
        let mut frac_poz: u64 = 1;
        let mut frac_base: u64 = 1;
        escala(&mut frac_base);
        while frac_div < frac {
            if frac_div <= u64::MAX / 10 {
                frac_div *= 10;
            } else {
                frac /= 10;
            }
        }
        for _ in 0..frac_zeros {
            if frac_div <= u64::MAX / 10 {
                frac_div *= 10;
            } else {
                frac /= 10;
            }
        }
        loop {
            let seg = frac % 10;
            let seg_div = frac_div / frac_poz;
            frac /= 10;
            frac_poz = frac_poz.wrapping_mul(10);
            if seg != 0 && seg_div / seg != 0 {
                x = x.wrapping_add(frac_base / (seg_div / seg));
            }
            if frac == 0 {
                break;
            }
        }
    }
    if rc < 0 {
        return Err(-rc);
    }
    Ok(x)
}

pub fn main(argv0: Vec<Vec<u8>>) -> i32 {
    let orig = argv0.clone();
    let mut argv = argv0;
    let prog = short_name(&argv[0]);
    let mut out = Out::new();
    let c239 = compat239();
    if !locale_simples() || crate::comum::traduziria() || std::env::var_os("TERMINAL_COLORS_DEBUG").is_some() {
        crate::comum::repassa_c("hexdump", &orig);
    }
    let mut longopts = vec![
        LongOpt::new("one-byte-octal", NO, b'b' as i32),
        LongOpt::new("one-byte-hex", NO, b'X' as i32),
        LongOpt::new("one-byte-char", NO, b'c' as i32),
        LongOpt::new("canonical", NO, b'C' as i32),
        LongOpt::new("two-bytes-decimal", NO, b'd' as i32),
        LongOpt::new("two-bytes-octal", NO, b'o' as i32),
        LongOpt::new("two-bytes-hex", NO, b'x' as i32),
        LongOpt::new("format", REQ, b'e' as i32),
        LongOpt::new("format-file", REQ, b'f' as i32),
        LongOpt::new("color", OPT, b'L' as i32),
        LongOpt::new("length", REQ, b'n' as i32),
        LongOpt::new("skip", REQ, b's' as i32),
        LongOpt::new("no-squeezing", NO, b'v' as i32),
        LongOpt::new("help", NO, b'h' as i32),
        LongOpt::new("version", NO, b'V' as i32),
    ];
    let optstring: &[u8] = if c239 {
        longopts.remove(1);
        b"bcCde:f:L::n:os:vxhV"
    } else {
        b"bXcCde:f:L::n:os:vxhV"
    };
    let hex_offt: &[u8] = b"\"%07.7_Ax\n\"";
    let mut fss: Vec<Fs> = Vec::new();
    let mut length: i64 = -1;
    let mut skip: i64 = 0;
    let mut vflag = VFlag::First;
    let mut g = Getopt::new();
    let mut li = 0;
    let mut falha: Option<Falha> = None;
    // add_fmt e addfile podem falhar no meio do getopt (o C sai na hora)
    macro_rules! ok {
        ($e:expr) => {
            if let Err(f) = $e {
                falha = Some(f);
                break;
            }
        };
    }
    loop {
        let c = g.next(&mut argv, optstring, Some(&longopts), &mut li, false);
        if c == -1 {
            break;
        }
        match c as u8 {
            b'b' => {
                ok!(add_fmt(hex_offt, &mut fss));
                ok!(add_fmt(b"\"%07.7_ax \" 16/1 \"%03o \" \"\\n\"", &mut fss));
            }
            b'X' => {
                ok!(add_fmt(b"\"%07.7_Ax\n\"", &mut fss));
                ok!(add_fmt(b"\"%07.7_ax \" 16/1 \" %02x \" \"\\n\"", &mut fss));
            }
            b'c' => {
                ok!(add_fmt(hex_offt, &mut fss));
                ok!(add_fmt(b"\"%07.7_ax \" 16/1 \"%3_c \" \"\\n\"", &mut fss));
            }
            b'C' => {
                ok!(add_fmt(b"\"%08.8_Ax\n\"", &mut fss));
                ok!(add_fmt(b"\"%08.8_ax  \" 8/1 \"%02x \" \"  \" 8/1 \"%02x \" ", &mut fss));
                ok!(add_fmt(b"\"  |\" 16/1 \"%_p\" \"|\\n\"", &mut fss));
            }
            b'd' => {
                ok!(add_fmt(hex_offt, &mut fss));
                ok!(add_fmt(b"\"%07.7_ax \" 8/2 \"  %05u \" \"\\n\"", &mut fss));
            }
            b'e' => {
                let a = g.optarg.clone().unwrap_or_default();
                ok!(add_fmt(&a, &mut fss));
            }
            b'f' => {
                let a = g.optarg.clone().unwrap_or_default();
                let mut z = a.clone();
                z.push(0);
                let fd = unsafe { libc::open(z.as_ptr() as *const libc::c_char, libc::O_RDONLY) };
                if fd < 0 {
                    let e = errno();
                    let mut m = b"can't read ".to_vec();
                    m.extend_from_slice(&a);
                    falha = Some(Falha::Err(m, e));
                    break;
                }
                let mut dados = Vec::new();
                let mut b = [0u8; 8192];
                loop {
                    let r = unsafe { libc::read(fd, b.as_mut_ptr() as *mut libc::c_void, b.len()) };
                    if r < 0 && errno() == libc::EINTR {
                        continue;
                    }
                    if r <= 0 {
                        break;
                    }
                    dados.extend_from_slice(&b[..r as usize]);
                }
                unsafe { libc::close(fd) };
                let mut erro = None;
                for linha in dados.split_inclusive(|&c| c == b'\n') {
                    let l = linha.split(|&c| c == 0).next().unwrap_or(&[]);
                    let k = skip_space(l, 0);
                    if k >= l.len() || l[k] == b'#' {
                        continue;
                    }
                    if let Err(f) = add_fmt(&l[k..], &mut fss) {
                        erro = Some(f);
                        break;
                    }
                }
                if let Some(f) = erro {
                    falha = Some(f);
                    break;
                }
            }
            b'L' => crate::comum::repassa_c("hexdump", &orig),
            b'n' => {
                let a = g.optarg.clone().unwrap_or_default();
                match strtosize(&a) {
                    Ok(n) => length = n as i64,
                    Err(0) => crate::comum::repassa_c("hexdump", &orig),
                    Err(e) => {
                        falha = Some(Falha::Err([b"failed to parse length: '".as_slice(), &a, b"'"].concat(), e));
                        break;
                    }
                }
            }
            b'o' => {
                ok!(add_fmt(hex_offt, &mut fss));
                ok!(add_fmt(b"\"%07.7_ax \" 8/2 \" %06o \" \"\\n\"", &mut fss));
            }
            b's' => {
                let a = g.optarg.clone().unwrap_or_default();
                match strtosize(&a) {
                    Ok(n) => skip = n as i64,
                    Err(0) => crate::comum::repassa_c("hexdump", &orig),
                    Err(e) => {
                        falha = Some(Falha::Err([b"failed to parse offset: '".as_slice(), &a, b"'"].concat(), e));
                        break;
                    }
                }
            }
            b'v' => vflag = VFlag::All,
            b'x' => {
                ok!(add_fmt(hex_offt, &mut fss));
                ok!(add_fmt(b"\"%07.7_ax \" 8/2 \"   %04x \" \"\\n\"", &mut fss));
            }
            b'h' | b'V' => crate::comum::repassa_c("hexdump", &orig),
            _ => {
                let mut m = b"Try '".to_vec();
                m.extend_from_slice(&prog);
                m.extend_from_slice(b" --help' for more information.\n");
                eprint_bytes(&m);
                fim(&mut out, &prog, 1, 1);
            }
        }
    }
    let erro_saida = |out: &mut Out, f: Falha| -> ! {
        match f {
            Falha::C => crate::comum::repassa_c("hexdump", &orig),
            Falha::Errx(m) => {
                crate::comum::warnx(&prog, &m);
                fim(out, &prog, 1, 1)
            }
            Falha::Err(m, e) => {
                if e < 0 {
                    crate::comum::warnx(&prog, &m);
                } else {
                    crate::comum::warn(&prog, &m, e);
                }
                fim(out, &prog, 1, 1)
            }
        }
    };
    if let Some(f) = falha {
        erro_saida(&mut out, f);
    }
    if fss.is_empty() {
        if prog == b"hd" {
            let _ = add_fmt(b"\"%08.8_Ax\n\"", &mut fss);
            let _ = add_fmt(b"\"%08.8_ax  \" 8/1 \"%02x \" \"  \" 8/1 \"%02x \" ", &mut fss);
            let _ = add_fmt(b"\"  |\" 16/1 \"%_p\" \"|\\n\"", &mut fss);
        } else {
            let _ = add_fmt(hex_offt, &mut fss);
            let _ = add_fmt(b"\"%07.7_ax \" 8/2 \"%04x \" \"\\n\"", &mut fss);
        }
    }
    // cores ("_L") só o C faz
    if fss.iter().any(|fs| fs.fus.iter().any(|fu| fu.fmt.windows(2).any(|w| w == b"_L"))) {
        crate::comum::repassa_c("hexdump", &orig);
    }
    // -n que vira negativo (diferente de -1) faz o C ler além do buffer
    if length < -1 {
        crate::comum::repassa_c("hexdump", &orig);
    }
    let mut blocksize: i64 = 0;
    for fs in fss.iter_mut() {
        match block_size(fs) {
            Ok(b) => {
                if !(0..=LIMITE_BLOCO).contains(&b) || fs.fus.iter().any(|fu| fu.reps < 0 || fu.bcnt < 0) {
                    crate::comum::repassa_c("hexdump", &orig);
                }
                fs.bcnt = b as i32;
                if b > blocksize {
                    blocksize = b;
                }
            }
            Err(f) => erro_saida(&mut out, f),
        }
    }
    let mut endfu = None;
    for k in 0..fss.len() {
        let mut fs = std::mem::replace(&mut fss[k], Fs { fus: Vec::new(), bcnt: 0 });
        let r = rewrite_rules(&mut fs, blocksize, &mut endfu, k);
        fss[k] = fs;
        if let Err(f) = r {
            erro_saida(&mut out, f);
        }
    }
    // %s cuja leitura passaria do pedaço do bloco: o C lê memória de fora
    for fs in &fss {
        for fu in &fs.fus {
            if fu.reps as i64 > LIMITE_BLOCO {
                crate::comum::repassa_c("hexdump", &orig);
            }
            for pr in &fu.prs {
                if pr.flags == F_STR && pr.spec.prec.map_or(true, |p| p > pr.bcnt.max(0) as usize) {
                    crate::comum::repassa_c("hexdump", &orig);
                }
            }
        }
    }
    let base_args = g.optind;
    let args: Vec<Vec<u8>> = argv[g.optind..].to_vec();
    let mut h = Hex::novo(prog.clone(), out, fss, endfu, blocksize, length, skip, vflag, args, argv.clone(), base_args);
    h.display();
    let code = h.exitval;
    h.sai(code)
}

