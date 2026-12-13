//! uuidparse(1) do util-linux (misc-utils/uuidparse.c, BSD-3-Clause), com o pedaço da
//! libuuid que ele usa (uuid_parse, uuid_variant, uuid_type, uuid_time; BSD-3-Clause na
//! libuuid) e a saída pela mini libsmartcols (scols.rs).
//!
//! Segue o 2.41 (o do Void): tipos time-v6, time-v7 e vendor; TYPE e TIME vazios quando a
//! variante não é DCE; TIME também pros v6 e v7. Com NULA_UL_COMPAT=2.39 faz como o 2.39 (só
//! o v1 tem TIME; v6/v7/v8 são "unknown"; TYPE sai pra qualquer variante).
//! -h e -V, e os erros de -o (coluna desconhecida etc.) e de -J com -r, passam pro C.

use crate::comum::{fim, short_name, Out};
use crate::gnu_getopt::{Getopt, LongOpt, NO, REQ};
use crate::scols::{self, Col, PrecisaC, Table};

const NOMES: [&str; 4] = ["UUID", "VARIANT", "TYPE", "TIME"];
const DICAS: [f64; 4] = [37.0, 9.0, 10.0, 31.0];

struct Uuid {
    time_low: u32,
    time_mid: u16,
    time_hi: u16,
    clock_seq: u16,
    nulo: bool,
}

fn hex(c: u8) -> u32 {
    match c {
        b'0'..=b'9' => (c - b'0') as u32,
        b'a'..=b'f' => (c - b'a' + 10) as u32,
        _ => (c - b'A' + 10) as u32,
    }
}

/// uuid_parse da libuuid: exatamente 36 caracteres, hífens nas posições 8, 13, 18 e 23
fn uuid_parse(s: &[u8]) -> Option<Uuid> {
    if s.len() != 36 {
        return None;
    }
    for (i, &c) in s.iter().enumerate() {
        if i == 8 || i == 13 || i == 18 || i == 23 {
            if c != b'-' {
                return None;
            }
        } else if !c.is_ascii_hexdigit() {
            return None;
        }
    }
    let num = |a: usize, b: usize| s[a..b].iter().fold(0u64, |v, &c| v * 16 + hex(c) as u64);
    let node = num(24, 36);
    let u = Uuid {
        time_low: num(0, 8) as u32,
        time_mid: num(9, 13) as u16,
        time_hi: num(14, 18) as u16,
        clock_seq: num(19, 23) as u16,
        nulo: false,
    };
    let nulo = u.time_low == 0 && u.time_mid == 0 && u.time_hi == 0 && u.clock_seq == 0 && node == 0;
    Some(Uuid { nulo, ..u })
}

fn variante(u: &Uuid) -> u32 {
    let v = u.clock_seq;
    if v & 0x8000 == 0 {
        0 // NCS
    } else if v & 0x4000 == 0 {
        1 // DCE
    } else if v & 0x2000 == 0 {
        2 // Microsoft
    } else {
        3 // outra
    }
}

fn tipo(u: &Uuid) -> u32 {
    ((u.time_hi >> 12) & 0xf) as u32
}

const GREG: u64 = (0x01B21DD2u64 << 32) + 0x13814000;

/// uuid_time: (segundos, microssegundos)
fn uuid_time(u: &Uuid, t: u32) -> (i64, i64) {
    match t {
        1 => {
            let high = u.time_mid as u64 | (((u.time_hi & 0xfff) as u64) << 16);
            let c = (u.time_low as u64 | (high << 32)).wrapping_sub(GREG);
            ((c / 10000000) as i64, ((c % 10000000) / 10) as i64)
        }
        6 => {
            let mut c = u.time_low as u64;
            c <<= 16;
            c |= u.time_mid as u64;
            c <<= 12;
            c |= (u.time_hi & 0xfff) as u64;
            let c = c.wrapping_sub(GREG);
            ((c / 10000000) as i64, ((c % 10000000) / 10) as i64)
        }
        7 => {
            let c = ((u.time_low as u64) << 16) | u.time_mid as u64;
            ((c / 1000) as i64, ((c % 1000) * 1000) as i64)
        }
        _ => (-1, -1),
    }
}

/// strtimeval_iso(ISO_TIMESTAMP_COMMA): "AAAA-MM-DD hh:mm:ss,uuuuuu+hh:mm" no fuso local
fn data_iso(seg: i64, us: i64) -> Option<Vec<u8>> {
    let t: libc::time_t = seg;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
        return None;
    }
    let tmin = (tm.tm_gmtoff / 60) as i32;
    let zh = tmin / 60;
    let zm = (tmin % 60).abs();
    let zona = if zh < 0 { format!("-{:02}", -zh) } else { format!("+{:02}", zh) };
    Some(
        format!(
            "{:4}-{:02}-{:02} {:02}:{:02}:{:02},{:06}{}:{:02}",
            tm.tm_year as i64 + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min,
            tm.tm_sec,
            us,
            zona,
            zm
        )
        .into_bytes(),
    )
}

fn linha(tb: &mut Table, cols: &[usize], s: &[u8], c239: bool) {
    let ln = tb.add_line(None);
    let u = uuid_parse(s);
    for (i, &c) in cols.iter().enumerate() {
        let v: Option<Vec<u8>> = match (c, &u) {
            (0, _) => Some(s.to_vec()),
            (_, None) => Some(b"invalid".to_vec()),
            (1, Some(u)) => Some(match variante(u) {
                0 => b"NCS".to_vec(),
                1 => b"DCE".to_vec(),
                2 => b"Microsoft".to_vec(),
                _ => b"other".to_vec(),
            }),
            (2, Some(u)) => {
                if !c239 && variante(u) != 1 {
                    None
                } else {
                    let n: &[u8] = match tipo(u) {
                        0 => {
                            if u.nulo {
                                b"nil"
                            } else {
                                b"unknown"
                            }
                        }
                        1 => b"time-based",
                        6 if !c239 => b"time-v6",
                        7 if !c239 => b"time-v7",
                        2 => b"DCE",
                        3 => b"name-based",
                        4 => b"random",
                        5 => b"sha1-based",
                        8 if !c239 => b"vendor",
                        _ => b"unknown",
                    };
                    Some(n.to_vec())
                }
            }
            (_, Some(u)) => {
                let t = tipo(u);
                let ok = variante(u) == 1 && (t == 1 || (!c239 && (t == 6 || t == 7)));
                if ok {
                    let (s, us) = uuid_time(u, t);
                    // localtime falhando: o C imprime lixo da pilha; não acontece com estes valores
                    data_iso(s, us)
                } else {
                    None
                }
            }
        };
        tb.set(ln, i, v);
    }
}

/// leitura do stdin como scanf(" %36[^ \t\n]%*c") enquanto não for fim de arquivo
fn le_entrada(d: &[u8], mut cada: impl FnMut(&[u8])) {
    let mut p = 0;
    loop {
        // " ": pula espaço (isspace no C/C.UTF-8)
        while p < d.len() && matches!(d[p], b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r') {
            p += 1;
        }
        if p >= d.len() {
            return; // EOF antes de ler: feof
        }
        let ini = p;
        while p < d.len() && p - ini < 36 && !matches!(d[p], b' ' | b'\t' | b'\n') {
            p += 1;
        }
        let tok = &d[ini..p];
        // %*c
        if p >= d.len() {
            return; // feof: o último token não entra
        }
        p += 1;
        let tok = &tok[..tok.iter().position(|&c| c == 0).unwrap_or(tok.len())];
        cada(tok);
    }
}

fn le_stdin() -> Vec<u8> {
    let mut v = Vec::new();
    let mut buf = vec![0u8; 65536];
    loop {
        let r = unsafe { libc::read(0, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
        if r < 0 {
            if crate::comum::errno() == libc::EINTR {
                continue;
            }
            break;
        }
        if r == 0 {
            break;
        }
        v.extend_from_slice(&buf[..r as usize]);
    }
    v
}

fn term_width() -> usize {
    let mut ws: libc::winsize = unsafe { std::mem::zeroed() };
    let mut c: i64 = 0;
    if unsafe { libc::ioctl(1, libc::TIOCGWINSZ, &mut ws) } == 0 {
        c = ws.ws_col as i64;
    }
    if c <= 0 {
        if let Some(v) = std::env::var_os("COLUMNS") {
            use std::os::unix::ffi::OsStrExt;
            if let Ok(s) = std::str::from_utf8(v.as_bytes()) {
                if let Ok(x) = s.parse::<i64>() {
                    if x > 0 && x <= i32::MAX as i64 {
                        c = x;
                    }
                }
            }
        }
    }
    if c > 0 {
        c as usize
    } else {
        80
    }
}

fn add_columns(list: &[u8], cols: &mut Vec<usize>) -> Option<()> {
    if list.is_empty() {
        return None;
    }
    let l = if list[0] == b'+' {
        &list[1..]
    } else {
        cols.clear();
        list
    };
    if l.is_empty() {
        return None;
    }
    for nome in l.split(|&c| c == b',') {
        if nome.is_empty() || cols.len() >= 8 {
            return None;
        }
        cols.push(NOMES.iter().position(|n| n.as_bytes().eq_ignore_ascii_case(nome))?);
    }
    Some(())
}

fn run(mut argv: Vec<Vec<u8>>, entrada: &mut Option<Vec<u8>>) -> Result<i32, PrecisaC> {
    let prog = short_name(&argv[0]);
    let longopts = [
        LongOpt::new("json", NO, b'J' as i32),
        LongOpt::new("noheadings", NO, b'n' as i32),
        LongOpt::new("output", REQ, b'o' as i32),
        LongOpt::new("raw", NO, b'r' as i32),
        LongOpt::new("version", NO, b'V' as i32),
        LongOpt::new("help", NO, b'h' as i32),
    ];
    let mut g = Getopt::new();
    g.opterr = false;
    let mut li = 0;
    let (mut json, mut nohead, mut raw) = (false, false, false);
    let mut outarg: Option<Vec<u8>> = None;
    loop {
        let c = g.next(&mut argv, b"Jno:rVh", Some(&longopts), &mut li, false);
        if c == -1 {
            break;
        }
        match c as u8 {
            b'J' => json = true,
            b'n' => nohead = true,
            b'o' => outarg = g.optarg.clone(),
            b'r' => raw = true,
            _ => return Err(PrecisaC), // -h -V, erro de opção
        }
    }
    if json && raw {
        return Err(PrecisaC);
    }
    if std::env::vars_os().any(|(k, _)| k.to_string_lossy().starts_with("LIBSMARTCOLS_")) {
        return Err(PrecisaC);
    }
    let mut cols = vec![0usize, 1, 2, 3];
    if let Some(o) = &outarg {
        add_columns(o, &mut cols).ok_or(PrecisaC)?;
    }
    let c239 = scols::compat239();
    let mut tb = Table::new();
    if json {
        tb.fmt = scols::Fmt::Json;
        tb.name = Some(b"uuids".to_vec());
    } else if raw {
        tb.fmt = scols::Fmt::Raw;
    }
    tb.noheadings = nohead;
    if unsafe { libc::isatty(1) } == 1 {
        tb.termwidth = Some(term_width());
    }
    for &c in &cols {
        tb.add_col(Col::new(Some(NOMES[c].as_bytes()), DICAS[c], 0));
    }
    let args = &argv[g.optind..];
    for a in args {
        let a = &a[..a.iter().position(|&c| c == 0).unwrap_or(a.len())];
        linha(&mut tb, &cols, a, c239);
    }
    if args.is_empty() {
        let d = le_stdin();
        le_entrada(&d, |t| linha(&mut tb, &cols, t, c239));
        *entrada = Some(d);
    }
    let mut buf = Vec::new();
    tb.print(&mut buf)?;
    let mut o = Out::new();
    o.put(&buf);
    fim(&mut o, &prog, 0, 1)
}

pub fn main(argv: Vec<Vec<u8>>) -> i32 {
    let orig = argv.clone();
    let mut entrada = None;
    match run(argv, &mut entrada) {
        Ok(rc) => rc,
        // se já leu o stdin, o C recebe a mesma entrada por um cano
        Err(PrecisaC) => crate::comum::repassa_c_entrada("uuidparse", &orig, entrada.as_deref()),
    }
}
