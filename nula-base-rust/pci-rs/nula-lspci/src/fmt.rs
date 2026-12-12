//! Formatação no estilo printf do C, pra copiar as strings de formato do pciutils sem traduzir.
//! Também guarda a saída num buffer (como o stdout do C) e escreve de uma vez.

use std::cell::RefCell;
use std::io::Write;

#[derive(Clone, Copy)]
pub enum Arg<'a> {
    /// inteiro: bits crus (estendidos pra 64), com sinal?, tamanho em bytes
    I(u64, bool, u8),
    S(Option<&'a str>),
    F(f64),
}

macro_rules! from_int {
    ($t:ty, $s:expr, $n:expr) => {
        impl<'a> From<$t> for Arg<'a> {
            #[inline]
            fn from(v: $t) -> Self {
                Arg::I(v as i64 as u64, $s, $n)
            }
        }
    };
}
from_int!(u8, false, 4);
from_int!(u16, false, 4);
from_int!(u32, false, 4);
from_int!(i32, true, 4);
from_int!(i8, true, 4);
from_int!(i16, true, 4);
from_int!(u64, false, 8);
from_int!(i64, true, 8);
from_int!(usize, false, 8);
impl<'a> From<char> for Arg<'a> {
    fn from(v: char) -> Self {
        Arg::I(v as u64, true, 4)
    }
}
impl<'a> From<bool> for Arg<'a> {
    fn from(v: bool) -> Self {
        Arg::I(v as u64, true, 4)
    }
}
impl<'a> From<f64> for Arg<'a> {
    fn from(v: f64) -> Self {
        Arg::F(v)
    }
}
impl<'a> From<&'a str> for Arg<'a> {
    fn from(v: &'a str) -> Self {
        Arg::S(Some(v))
    }
}
impl<'a> From<&'a String> for Arg<'a> {
    fn from(v: &'a String) -> Self {
        Arg::S(Some(v.as_str()))
    }
}
impl<'a> From<Option<&'a str>> for Arg<'a> {
    fn from(v: Option<&'a str>) -> Self {
        Arg::S(v)
    }
}

thread_local! {
    static OUT: RefCell<Vec<u8>> = RefCell::new(Vec::with_capacity(1 << 16));
    static TTY: bool = unsafe { libc_isatty(1) };
}

extern "C" {
    fn isatty(fd: i32) -> i32;
}
unsafe fn libc_isatty(fd: i32) -> bool {
    isatty(fd) == 1
}

pub fn out_bytes(b: &[u8]) {
    OUT.with(|o| {
        let mut o = o.borrow_mut();
        o.extend_from_slice(b);
        let tty = TTY.with(|t| *t);
        if o.len() > (1 << 16) || (tty && b.contains(&b'\n')) {
            let _ = std::io::stdout().write_all(&o);
            let _ = std::io::stdout().flush();
            o.clear();
        }
    });
}

pub fn flush() {
    OUT.with(|o| {
        let mut o = o.borrow_mut();
        let _ = std::io::stdout().write_all(&o);
        let _ = std::io::stdout().flush();
        o.clear();
    });
}

pub fn putchar(c: u8) {
    out_bytes(&[c]);
}

pub fn puts(s: &str) {
    out_bytes(s.as_bytes());
}

/// Formata como o snprintf do C.
pub fn cfmt(fmt: &str, args: &[Arg]) -> String {
    let mut out: Vec<u8> = Vec::with_capacity(fmt.len() + 16);
    let f = fmt.as_bytes();
    let mut i = 0;
    let mut next_arg = 0usize;
    while i < f.len() {
        let c = f[i];
        if c != b'%' {
            // copia até o próximo %
            let start = i;
            while i < f.len() && f[i] != b'%' {
                i += 1;
            }
            out.extend_from_slice(&f[start..i]);
            continue;
        }
        i += 1;
        if i >= f.len() {
            break;
        }
        if f[i] == b'%' {
            out.push(b'%');
            i += 1;
            continue;
        }
        // posicional N$
        let mut pos_arg: Option<usize> = None;
        {
            let mut j = i;
            let mut n = 0usize;
            while j < f.len() && f[j].is_ascii_digit() {
                n = n * 10 + (f[j] - b'0') as usize;
                j += 1;
            }
            if j > i && j < f.len() && f[j] == b'$' {
                pos_arg = Some(n - 1);
                i = j + 1;
            }
        }
        let (mut left, mut zero, mut plus, mut space, mut alt) = (false, false, false, false, false);
        while i < f.len() {
            match f[i] {
                b'-' => left = true,
                b'0' => zero = true,
                b'+' => plus = true,
                b' ' => space = true,
                b'#' => alt = true,
                _ => break,
            }
            i += 1;
        }
        let mut take = |pos_arg: &mut Option<usize>| -> Arg {
            let idx = match pos_arg.take() {
                Some(p) => p,
                None => {
                    let k = next_arg;
                    next_arg += 1;
                    k
                }
            };
            args.get(idx).copied().unwrap_or(Arg::I(0, true, 4))
        };
        let mut width: usize = 0;
        if i < f.len() && f[i] == b'*' {
            i += 1;
            let mut none = None;
            if let Arg::I(v, _, _) = take(&mut none) {
                let w = v as i64 as i32;
                if w < 0 {
                    left = true;
                    width = (-(w as i64)) as usize;
                } else {
                    width = w as usize;
                }
            }
        } else {
            while i < f.len() && f[i].is_ascii_digit() {
                width = width * 10 + (f[i] - b'0') as usize;
                i += 1;
            }
        }
        let mut prec: Option<usize> = None;
        if i < f.len() && f[i] == b'.' {
            i += 1;
            if i < f.len() && f[i] == b'*' {
                i += 1;
                let mut none = None;
                if let Arg::I(v, _, _) = take(&mut none) {
                    let p = v as i64 as i32;
                    prec = if p < 0 { None } else { Some(p as usize) };
                }
            } else {
                let mut p = 0usize;
                while i < f.len() && f[i].is_ascii_digit() {
                    p = p * 10 + (f[i] - b'0') as usize;
                    i += 1;
                }
                prec = Some(p);
            }
        }
        // modificadores de tamanho
        let mut lsize = 0i32; // 0=int, 1=long, -1=short, -2=char
        while i < f.len() {
            match f[i] {
                b'l' | b'j' | b'z' | b't' | b'L' | b'q' => lsize = 1,
                b'h' => lsize = if lsize == -1 { -2 } else { -1 },
                _ => break,
            }
            i += 1;
        }
        if i >= f.len() {
            break;
        }
        let conv = f[i];
        i += 1;
        let arg = take(&mut pos_arg);
        let body: Vec<u8>;
        let mut sign: &[u8] = b"";
        let mut prefix: &[u8] = b"";
        let mut numeric = false;
        match conv {
            b'd' | b'i' | b'u' | b'x' | b'X' | b'o' | b'c' => {
                let (raw, signed_src) = match arg {
                    Arg::I(v, s, _) => (v, s),
                    Arg::F(x) => (x as i64 as u64, true),
                    Arg::S(_) => (0, false),
                };
                let _ = signed_src;
                if conv == b'c' {
                    body = vec![raw as u8];
                } else if conv == b'd' || conv == b'i' {
                    let v: i64 = match lsize {
                        1 => raw as i64,
                        -1 => raw as u16 as i16 as i64,
                        -2 => raw as u8 as i8 as i64,
                        _ => raw as u32 as i32 as i64,
                    };
                    numeric = true;
                    if v < 0 {
                        sign = b"-";
                    } else if plus {
                        sign = b"+";
                    } else if space {
                        sign = b" ";
                    }
                    let mut s = v.unsigned_abs().to_string().into_bytes();
                    if prec == Some(0) && v == 0 {
                        s.clear();
                    }
                    body = s;
                } else {
                    let v: u64 = match lsize {
                        1 => raw,
                        -1 => raw as u16 as u64,
                        -2 => raw as u8 as u64,
                        _ => raw as u32 as u64,
                    };
                    numeric = true;
                    let mut s = match conv {
                        b'x' => format!("{:x}", v),
                        b'X' => format!("{:X}", v),
                        b'o' => format!("{:o}", v),
                        _ => v.to_string(),
                    }
                    .into_bytes();
                    if prec == Some(0) && v == 0 {
                        s.clear();
                    }
                    if alt && v != 0 {
                        prefix = match conv {
                            b'x' => b"0x",
                            b'X' => b"0X",
                            _ => b"",
                        };
                        if conv == b'o' && s.first() != Some(&b'0') {
                            s.insert(0, b'0');
                        }
                    }
                    body = s;
                }
            }
            b's' => {
                let s: &str = match arg {
                    Arg::S(Some(s)) => s,
                    Arg::S(None) => "(null)",
                    _ => "",
                };
                let b = s.as_bytes();
                let b = match prec {
                    Some(p) if p < b.len() => &b[..p],
                    _ => b,
                };
                body = b.to_vec();
                prec = None;
            }
            b'f' | b'F' | b'e' | b'E' | b'g' | b'G' => {
                let x = match arg {
                    Arg::F(x) => x,
                    Arg::I(v, s, _) => {
                        if s {
                            v as i64 as f64
                        } else {
                            v as f64
                        }
                    }
                    _ => 0.0,
                };
                if x.is_sign_negative() && !(x == 0.0 && !x.is_sign_negative()) && !x.is_nan() {
                    sign = b"-";
                } else if plus {
                    sign = b"+";
                } else if space {
                    sign = b" ";
                }
                let a = x.abs();
                body = fmt_float(a, conv, prec.unwrap_or(6), alt).into_bytes();
                numeric = true;
                prec = None;
            }
            _ => {
                body = Vec::new();
            }
        }
        // precisão mínima de dígitos pra inteiros
        let mut digits = body;
        if numeric && conv != b'f' && conv != b'e' && conv != b'g' && conv != b'E' && conv != b'G' && conv != b'F' {
            if let Some(p) = prec {
                if digits.len() < p {
                    let mut z = vec![b'0'; p - digits.len()];
                    z.extend_from_slice(&digits);
                    digits = z;
                }
            }
        }
        let total = sign.len() + prefix.len() + digits.len();
        if total >= width {
            out.extend_from_slice(sign);
            out.extend_from_slice(prefix);
            out.extend_from_slice(&digits);
        } else {
            let pad = width - total;
            if left {
                out.extend_from_slice(sign);
                out.extend_from_slice(prefix);
                out.extend_from_slice(&digits);
                out.extend(std::iter::repeat(b' ').take(pad));
            } else if zero && numeric && (prec.is_none() || !matches!(conv, b'd' | b'i' | b'u' | b'x' | b'X' | b'o')) {
                out.extend_from_slice(sign);
                out.extend_from_slice(prefix);
                out.extend(std::iter::repeat(b'0').take(pad));
                out.extend_from_slice(&digits);
            } else {
                out.extend(std::iter::repeat(b' ').take(pad));
                out.extend_from_slice(sign);
                out.extend_from_slice(prefix);
                out.extend_from_slice(&digits);
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

fn exp_str(e: i32) -> String {
    if e < 0 {
        format!("-{:02}", -e)
    } else {
        format!("+{:02}", e)
    }
}

fn fmt_e(a: f64, p: usize, upper: bool) -> String {
    let s = format!("{:.*e}", p, a);
    let (m, e) = s.split_once('e').unwrap();
    let e: i32 = e.parse().unwrap_or(0);
    format!("{}{}{}", m, if upper { 'E' } else { 'e' }, exp_str(e))
}

fn fmt_float(a: f64, conv: u8, prec: usize, alt: bool) -> String {
    if a.is_infinite() {
        return if conv.is_ascii_uppercase() { "INF".into() } else { "inf".into() };
    }
    if a.is_nan() {
        return if conv.is_ascii_uppercase() { "NAN".into() } else { "nan".into() };
    }
    match conv {
        b'f' | b'F' => format!("{:.*}", prec, a),
        b'e' | b'E' => fmt_e(a, prec, conv == b'E'),
        _ => {
            let p = if prec == 0 { 1 } else { prec };
            let es = format!("{:.*e}", p - 1, a);
            let x: i32 = es.split_once('e').unwrap().1.parse().unwrap_or(0);
            let mut s = if (p as i32) > x && x >= -4 {
                format!("{:.*}", (p as i32 - 1 - x) as usize, a)
            } else {
                fmt_e(a, p - 1, conv == b'G')
            };
            if !alt {
                // tira zeros à direita da parte fracionária
                let (mant, exp) = match s.find(|c| c == 'e' || c == 'E') {
                    Some(k) => (s[..k].to_string(), s[k..].to_string()),
                    None => (s.clone(), String::new()),
                };
                let mut m = mant;
                if m.contains('.') {
                    while m.ends_with('0') {
                        m.pop();
                    }
                    if m.ends_with('.') {
                        m.pop();
                    }
                }
                s = m + &exp;
            }
            s
        }
    }
}

/// printf do C pra saída padrão (bufferizada).
#[macro_export]
macro_rules! pf {
    ($fmt:expr) => { $crate::fmt::out_bytes($crate::fmt::cfmt($fmt, &[]).as_bytes()) };
    ($fmt:expr, $($a:expr),+ $(,)?) => {
        $crate::fmt::out_bytes($crate::fmt::cfmt($fmt, &[$($crate::fmt::Arg::from($a)),+]).as_bytes())
    };
}

/// snprintf do C, devolvendo String.
#[macro_export]
macro_rules! sf {
    ($fmt:expr) => { $crate::fmt::cfmt($fmt, &[]) };
    ($fmt:expr, $($a:expr),+ $(,)?) => {
        $crate::fmt::cfmt($fmt, &[$($crate::fmt::Arg::from($a)),+])
    };
}

/// fprintf(stderr, ...)
#[macro_export]
macro_rules! epf {
    ($fmt:expr) => {{ use std::io::Write; let _ = std::io::stderr().write_all($crate::fmt::cfmt($fmt, &[]).as_bytes()); }};
    ($fmt:expr, $($a:expr),+ $(,)?) => {{
        use std::io::Write;
        let _ = std::io::stderr().write_all($crate::fmt::cfmt($fmt, &[$($crate::fmt::Arg::from($a)),+]).as_bytes());
    }};
}

/// die(): "lspci: msg\n" no stderr, exit(1)
#[macro_export]
macro_rules! die {
    ($($t:tt)*) => {{
        let m = $crate::sf!($($t)*);
        $crate::fmt::die_str(&m)
    }};
}

pub fn die_str(m: &str) -> ! {
    let _ = std::io::stderr().write_all(format!("lspci: {}\n", m).as_bytes());
    flush();
    std::process::exit(1)
}

#[inline]
pub fn flag(x: u32, y: u32) -> char {
    if x & y != 0 {
        '+'
    } else {
        '-'
    }
}

#[cfg(test)]
mod t {
    use super::*;
    #[test]
    fn basic() {
        assert_eq!(cfmt("%04x:%02x.%d", &[Arg::from(0u32), Arg::from(3u8), Arg::from(1u8)]), "0000:03.1");
        assert_eq!(cfmt("%-20s|", &[Arg::from("ab")]), "ab                  |");
        assert_eq!(cfmt("%0*llx", &[Arg::from(8i32), Arg::from(0xabcu64)]), "00000abc");
        assert_eq!(cfmt("%g", &[Arg::from(25.0)]), "25");
        assert_eq!(cfmt("%g", &[Arg::from(0.1 * 3.0)]), "0.3");
        assert_eq!(cfmt("%g", &[Arg::from(1234567.0)]), "1.23457e+06");
        assert_eq!(cfmt("%2$s %1$s", &[Arg::from("a"), Arg::from("b")]), "b a");
        assert_eq!(cfmt("%d", &[Arg::from(0xffffffffu32)]), "-1");
        assert_eq!(cfmt("%u", &[Arg::from(-1i32)]), "4294967295");
        assert_eq!(cfmt("%#x", &[Arg::from(255u32)]), "0xff");
        assert_eq!(cfmt("%.2f", &[Arg::from(1.005)]), "1.00");
        assert_eq!(cfmt("%5.1f%%", &[Arg::from(12.34)]), " 12.3%");
    }
}

/// BITS(x, at, width) do bitops.h
#[allow(non_snake_case)]
#[inline]
pub fn BITS(x: u32, at: u32, width: u32) -> u32 {
    ((x as u64 >> at) & ((1u64 << width) - 1)) as u32
}

/// TABLE(tab, i, buf) do lspci: entrada da tabela ou "??%d"
#[allow(non_snake_case)]
pub fn TABLE(tab: &[&'static str], i: u32) -> String {
    if (i as usize) < tab.len() {
        tab[i as usize].to_string()
    } else {
        cfmt("??%d", &[Arg::from(i)])
    }
}

/// BIT(x) do bitops.h
#[allow(non_snake_case)]
#[inline]
pub const fn BIT(x: u32) -> u32 {
    1u32 << x
}
