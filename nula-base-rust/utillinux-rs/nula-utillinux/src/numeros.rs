//! Conversão de números como no lib/strutils.c do util-linux (ul_strtos64, ul_strtou64,
//! str2num_or_err, str2unum_or_err), com o strtoimax/strtoumax da glibc. LGPL-2.1-or-later,
//! como o lib/strutils.c.

use crate::comum::{eprint_bytes, fim, strerror, Out};

fn espaco(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

fn digito(c: u8, base: u32) -> Option<u32> {
    let v = match c {
        b'0'..=b'9' => (c - b'0') as u32,
        b'a'..=b'z' => (c - b'a') as u32 + 10,
        b'A'..=b'Z' => (c - b'A') as u32 + 10,
        _ => return None,
    };
    if v < base {
        Some(v)
    } else {
        None
    }
}

/// strtoumax/strtoimax da glibc. Devolve (negativo?, módulo com saturação em u64, estourou u64?,
/// fim). fim == 0 quando não converteu nada.
fn parse(s: &[u8], base0: u32) -> (bool, u64, bool, usize) {
    let mut i = 0;
    while i < s.len() && espaco(s[i]) {
        i += 1;
    }
    let mut neg = false;
    if i < s.len() && (s[i] == b'+' || s[i] == b'-') {
        neg = s[i] == b'-';
        i += 1;
    }
    let mut base = base0;
    if (base == 0 || base == 16) && i + 1 < s.len() && s[i] == b'0' && (s[i + 1] | 0x20) == b'x' {
        // "0x" só conta se vier um dígito hexa depois; senão o número é o "0"
        if i + 2 < s.len() && digito(s[i + 2], 16).is_some() {
            i += 2;
            base = 16;
        } else if base == 0 {
            base = 10; // vai ler o "0" e parar no x
        }
    } else if base == 0 {
        base = if i < s.len() && s[i] == b'0' { 8 } else { 10 };
    }
    let ini = i;
    let mut v: u64 = 0;
    let mut estouro = false;
    while i < s.len() {
        let Some(d) = digito(s[i], base) else { break };
        match v.checked_mul(base as u64).and_then(|x| x.checked_add(d as u64)) {
            Some(x) => v = x,
            None => estouro = true,
        }
        i += 1;
    }
    if i == ini {
        return (false, 0, false, 0);
    }
    (neg, if estouro { u64::MAX } else { v }, estouro, i)
}

/// strtoumax(s, &end, base) da glibc: (valor, ERANGE?, fim). Negativo dá a volta; fim 0 = nada lido.
pub fn strtoumax(s: &[u8], base: u32) -> (u64, bool, usize) {
    let (neg, v, est, fim) = parse(s, base);
    if fim == 0 {
        return (0, false, 0);
    }
    if est {
        return (u64::MAX, true, fim);
    }
    (if neg { v.wrapping_neg() } else { v }, false, fim)
}

/// ul_strtos64: Ok(n) ou Err(errno)
pub fn ul_strtos64(s: &[u8], base: u32) -> Result<i64, i32> {
    if s.is_empty() {
        return Err(libc::EINVAL);
    }
    let (neg, v, est, fim) = parse(s, base);
    if fim == 0 {
        return Err(libc::EINVAL);
    }
    let r = if neg {
        if est || v > (i64::MAX as u64) + 1 {
            return Err(libc::ERANGE);
        }
        (v as i64).wrapping_neg()
    } else {
        if est || v > i64::MAX as u64 {
            return Err(libc::ERANGE);
        }
        v as i64
    };
    if fim != s.len() {
        return Err(libc::EINVAL);
    }
    Ok(r)
}

/// ul_strtou64: negativo dá ERANGE (o strtoimax vê o sinal antes)
pub fn ul_strtou64(s: &[u8], base: u32) -> Result<u64, i32> {
    if s.is_empty() {
        return Err(libc::EINVAL);
    }
    let (neg, v, est, fim) = parse(s, base);
    // strtoimax < 0: número negativo diferente de zero (ou estouro pra baixo)
    if neg && (v != 0 || est) {
        return Err(libc::ERANGE);
    }
    if est {
        return Err(libc::ERANGE);
    }
    if fim == 0 || fim != s.len() {
        return Err(libc::EINVAL);
    }
    Ok(v)
}

fn morre(out: &mut Out, prog: &[u8], msg: &[u8], s: &[u8], e: i32) -> ! {
    let mut m = prog.to_vec();
    m.extend_from_slice(b": ");
    m.extend_from_slice(msg);
    m.extend_from_slice(b": '");
    m.extend_from_slice(s);
    m.push(b'\'');
    if e == libc::ERANGE {
        m.extend_from_slice(b": ");
        m.extend_from_slice(strerror(e).as_bytes());
    }
    m.push(b'\n');
    eprint_bytes(&m);
    // exit(1) do C: o atexit esvazia o stdout antes
    fim(out, prog, 1, 1)
}

/// str2num_or_err (low/up 0 = sem limite, igual ao C)
pub fn str2num_or_err(out: &mut Out, prog: &[u8], s: &[u8], base: u32, msg: &[u8], low: i64, up: i64) -> i64 {
    let s0 = s.split(|&c| c == 0).next().unwrap_or(&[]);
    match ul_strtos64(s0, base) {
        Ok(n) if (low != 0 && n < low) || (up != 0 && n > up) => morre(out, prog, msg, s0, libc::ERANGE),
        Ok(n) => n,
        Err(e) => morre(out, prog, msg, s0, e),
    }
}

/// str2unum_or_err
pub fn str2unum_or_err(out: &mut Out, prog: &[u8], s: &[u8], base: u32, msg: &[u8], up: u64) -> u64 {
    let s0 = s.split(|&c| c == 0).next().unwrap_or(&[]);
    match ul_strtou64(s0, base) {
        Ok(n) if up != 0 && n > up => morre(out, prog, msg, s0, libc::ERANGE),
        Ok(n) => n,
        Err(e) => morre(out, prog, msg, s0, e),
    }
}
