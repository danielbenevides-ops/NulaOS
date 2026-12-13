//! ps para os usos comuns, com a mesma saída do ps do procps-ng 4.0.4 quando a saída não é um
//! terminal (scripts, `$(ps ...)`, `ps ... | grep`).
//!
//! Faz: `ps`, `-e`/`-A`, `-f`, `-p`/`--pid`, `-o`/`--format` (campos da tabela abaixo),
//! `--no-headers`, e as letras BSD `a`, `u`, `x` (como em `ps aux`, `ps ax`).
//! Qualquer outra coisa (terminal na saída, COLUMNS, outras opções, campos desconhecidos,
//! threads, ordenação, árvore) é entregue ao ps do procps-ng com os mesmos argumentos, então o
//! comportamento nunca fica diferente: no pior caso é o próprio C que responde.

use crate::proc::{escape_str6 as escape_str, read_file, read_unvectored, TtyNames, MAX_BUFSZ};
use std::collections::HashMap;
use std::ffi::CStr;
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;

const OUTBUF_SIZE: i32 = 2 * 64 * 1024;
const SPACE_AMOUNT: i32 = 144;

#[derive(Clone, Copy, PartialEq)]
enum Just {
    Right,
    Left,
    User,
    Unlimited,
}

#[derive(Clone, Copy, PartialEq)]
enum K {
    Pcpu,
    Pmem,
    Args,
    Comm,
    Etime,
    Etimes,
    Flag,
    Egid,
    Egroup,
    Rgid,
    Rgroup,
    Lstart,
    Nice,
    Nlwp,
    Pgid,
    Pid,
    Ppid,
    Sid,
    Tpgid,
    Pri,
    Priority,
    Psr,
    Rss,
    Vsz,
    Stat,
    State,
    Stime,
    Start,
    Time,
    BsdTime,
    Times,
    Tty,
    Euid,
    Euser,
    Ruid,
    Ruser,
    C,
    Cls,
    Rtprio,
}

struct Spec {
    names: &'static [&'static str],
    head: &'static str,
    width: i32,
    just: Just,
    k: K,
}

macro_rules! s {
    ([$($n:expr),*], $h:expr, $w:expr, $j:ident, $k:ident) => {
        Spec { names: &[$($n),*], head: $h, width: $w, just: Just::$j, k: K::$k }
    };
}

/// Tabela de campos (nome, cabeçalho, largura e alinhamento do format_array do procps-ng 4.0.4).
const SPECS: &[Spec] = &[
    s!(["%cpu", "pcpu"], "%CPU", 4, Right, Pcpu),
    s!(["%mem", "pmem"], "%MEM", 4, Right, Pmem),
    s!(["args", "command"], "COMMAND", 27, Unlimited, Args),
    s!(["cmd"], "CMD", 27, Unlimited, Args),
    s!(["comm", "ucomm"], "COMMAND", 15, Unlimited, Comm),
    s!(["ucmd"], "CMD", 15, Unlimited, Comm),
    s!(["etime"], "ELAPSED", 11, Right, Etime),
    s!(["etimes"], "ELAPSED", 7, Right, Etimes),
    s!(["f", "flag", "flags"], "F", 1, Right, Flag),
    s!(["gid"], "GID", 5, Right, Egid),
    s!(["egid"], "EGID", 5, Right, Egid),
    s!(["group"], "GROUP", 8, User, Egroup),
    s!(["egroup"], "EGROUP", 8, User, Egroup),
    s!(["rgid"], "RGID", 5, Right, Rgid),
    s!(["rgroup"], "RGROUP", 8, User, Rgroup),
    s!(["lstart"], "STARTED", 24, Right, Lstart),
    s!(["ni", "nice"], "NI", 3, Right, Nice),
    s!(["nlwp"], "NLWP", 4, Right, Nlwp),
    s!(["thcount"], "THCNT", 5, Right, Nlwp),
    s!(["pgid"], "PGID", 5, Right, Pgid),
    s!(["pgrp"], "PGRP", 5, Right, Pgid),
    s!(["pid"], "PID", 5, Right, Pid),
    s!(["tgid"], "TGID", 5, Right, Pid),
    s!(["ppid"], "PPID", 5, Right, Ppid),
    s!(["sid"], "SID", 5, Right, Sid),
    s!(["sess", "session"], "SESS", 5, Right, Sid),
    s!(["tpgid"], "TPGID", 5, Right, Tpgid),
    s!(["pri"], "PRI", 3, Right, Pri),
    s!(["priority"], "PRI", 3, Right, Priority),
    s!(["psr"], "PSR", 3, Right, Psr),
    s!(["rss", "rssize"], "RSS", 5, Right, Rss),
    s!(["rsz"], "RSZ", 5, Right, Rss),
    s!(["vsz", "vsize"], "VSZ", 6, Right, Vsz),
    s!(["stat"], "STAT", 4, Left, Stat),
    s!(["s", "state"], "S", 1, Left, State),
    s!(["stime"], "STIME", 5, Right, Stime),
    s!(["start_time"], "START", 5, Right, Stime),
    s!(["start"], "STARTED", 8, Right, Start),
    s!(["time", "cputime"], "TIME", 8, Right, Time),
    s!(["bsdtime"], "TIME", 6, Right, BsdTime),
    s!(["times", "cputimes"], "TIME", 8, Right, Times),
    s!(["tt", "tty"], "TT", 8, Left, Tty),
    s!(["tname"], "TTY", 8, Left, Tty),
    s!(["uid"], "UID", 5, Right, Euid),
    s!(["euid"], "EUID", 5, Right, Euid),
    s!(["user", "uname"], "USER", 8, User, Euser),
    s!(["euser"], "EUSER", 8, User, Euser),
    s!(["ruid"], "RUID", 5, Right, Ruid),
    s!(["ruser"], "RUSER", 8, User, Ruser),
    s!(["c"], "C", 2, Right, C),
    s!(["cls"], "CLS", 3, Right, Cls),
    s!(["class"], "CLS", 3, Left, Cls),
    s!(["policy"], "POL", 3, Left, Cls),
    s!(["rtprio"], "RTPRIO", 6, Right, Rtprio),
];

struct Col {
    head: Vec<u8>,
    width: i32,
    just: Just,
    k: K,
}

fn spec(name: &str) -> Option<&'static Spec> {
    SPECS.iter().find(|s| s.names.contains(&name))
}

fn col(name: &str, head: Option<&[u8]>) -> Option<Col> {
    let s = spec(name)?;
    Some(Col { head: head.map(|h| h.to_vec()).unwrap_or_else(|| s.head.as_bytes().to_vec()), width: s.width, just: s.just, k: s.k })
}

fn cols(list: &[(&str, Option<&str>)]) -> Vec<Col> {
    list.iter().map(|(n, h)| col(n, h.map(|x| x.as_bytes())).unwrap()).collect()
}

/// Uma lista do -o: nomes separados por vírgula ou espaço; "nome=Cabeçalho" vai até a vírgula.
fn parse_format(arg: &[u8], out: &mut Vec<Col>) -> bool {
    if arg.is_empty() {
        return false;
    }
    for item in arg.split(|&c| c == b',') {
        let (name, head) = match item.iter().position(|&c| c == b'=') {
            Some(k) => (&item[..k], Some(&item[k + 1..])),
            None => (item, None),
        };
        // sem cabeçalho próprio, espaço também separa nomes
        let names: Vec<&[u8]> = if head.is_none() {
            name.split(|&c| c == b' ').filter(|x| !x.is_empty()).collect()
        } else {
            if name.contains(&b' ') || name.is_empty() || head.unwrap().contains(&b' ') {
                return false;
            }
            vec![name]
        };
        if names.is_empty() {
            return false;
        }
        for n in names {
            let Ok(n) = std::str::from_utf8(n) else { return false };
            if n.contains(':') {
                return false;
            }
            match col(n, head) {
                Some(c) => out.push(c),
                None => return false,
            }
        }
    }
    true
}

fn parse_pids(arg: &[u8], out: &mut Vec<i32>) -> bool {
    let mut any = false;
    for t in arg.split(|&c| c == b',' || c == b' ') {
        if t.is_empty() {
            return false;
        }
        if !t.iter().all(|c| c.is_ascii_digit()) || t.len() > 9 {
            return false;
        }
        let v: i32 = std::str::from_utf8(t).unwrap().parse().unwrap();
        if v < 1 {
            return false;
        }
        out.push(v);
        any = true;
    }
    any
}

struct Opts {
    all: bool,
    full: bool,
    bsd_a: bool,
    bsd_x: bool,
    bsd_u: bool,
    bsd: bool,
    pids: Vec<i32>,
    /// quantas vezes apareceu -p/--pid (cada uma é uma lista de seleção no C)
    pid_lists: u32,
    fmt: Vec<Col>,
    has_fmt: bool,
    no_head: bool,
}

/// Lê os argumentos. None = fora do que este ps faz (vai pro C).
fn parse_args(args: &[Vec<u8>]) -> Option<Opts> {
    let mut o = Opts { all: false, full: false, bsd_a: false, bsd_x: false, bsd_u: false, bsd: false, pids: Vec::new(), pid_lists: 0, fmt: Vec::new(), has_fmt: false, no_head: false };
    let mut i = 1;
    while i < args.len() {
        let a = &args[i];
        i += 1;
        if let Some(l) = a.strip_prefix(b"--") {
            let (name, val) = match l.iter().position(|&c| c == b'=') {
                Some(k) => (&l[..k], Some(&l[k + 1..])),
                None => (l, None),
            };
            match name {
                b"no-headers" | b"no-heading" if val.is_none() => o.no_head = true,
                b"pid" | b"format" => {
                    let v = match val {
                        Some(v) => v.to_vec(),
                        None => {
                            let v = args.get(i)?.clone();
                            i += 1;
                            v
                        }
                    };
                    if name == b"pid" {
                        o.pid_lists += 1;
                        if !parse_pids(&v, &mut o.pids) {
                            return None;
                        }
                    } else {
                        if !parse_format(&v, &mut o.fmt) {
                            return None;
                        }
                        o.has_fmt = true;
                    }
                }
                _ => return None,
            }
        } else if let Some(l) = a.strip_prefix(b"-") {
            if l.is_empty() {
                return None;
            }
            let mut j = 0;
            while j < l.len() {
                let c = l[j];
                j += 1;
                match c {
                    b'e' | b'A' => o.all = true,
                    b'f' => o.full = true,
                    b'o' | b'p' => {
                        let v = if j < l.len() {
                            let v = l[j..].to_vec();
                            j = l.len();
                            v
                        } else {
                            let v = args.get(i)?.clone();
                            i += 1;
                            v
                        };
                        if c == b'p' {
                            o.pid_lists += 1;
                            if !parse_pids(&v, &mut o.pids) {
                                return None;
                            }
                        } else {
                            if !parse_format(&v, &mut o.fmt) {
                                return None;
                            }
                            o.has_fmt = true;
                        }
                    }
                    _ => return None,
                }
            }
        } else {
            if a.is_empty() {
                return None;
            }
            for &c in a.iter() {
                match c {
                    b'a' => o.bsd_a = true,
                    b'x' => o.bsd_x = true,
                    b'u' => o.bsd_u = true,
                    _ => return None,
                }
            }
            o.bsd = true;
        }
    }
    // combinações que mudam regras de personalidade: deixa pro C
    if o.bsd && (o.full || !o.pids.is_empty()) {
        return None;
    }
    if o.bsd_u && o.has_fmt {
        return None;
    }
    if o.full && o.has_fmt {
        return None;
    }
    Some(o)
}

struct P {
    pid: i32,
    comm: Vec<u8>,
    state: u8,
    ppid: i32,
    pgrp: i32,
    sid: i32,
    tty: i32,
    tpgid: i32,
    flags: u64,
    utime: u64,
    stime: u64,
    priority: i64,
    nice: i64,
    nlwp: i64,
    start: u64,
    vsize: u64,
    psr: i64,
    rtprio: i64,
    policy: i64,
    euid: u32,
    ruid: u32,
    egid: u32,
    rgid: u32,
    rss: u64,
    lck: u64,
}

fn num(s: &[u8]) -> i64 {
    let (neg, d) = match s.first() {
        Some(b'-') => (true, &s[1..]),
        _ => (false, s),
    };
    let mut v: i64 = 0;
    for &c in d {
        if !c.is_ascii_digit() {
            break;
        }
        v = v.wrapping_mul(10).wrapping_add((c - b'0') as i64);
    }
    if neg {
        -v
    } else {
        v
    }
}

fn read_p(pid: i32) -> Option<P> {
    let st = read_file(format!("/proc/{}/stat", pid).as_bytes(), 4096)?;
    let open = st.iter().position(|&c| c == b'(')?;
    let close = st.iter().rposition(|&c| c == b')')?;
    if close < open {
        return None;
    }
    let mut raw = st[open + 1..close].to_vec();
    raw.truncate(63);
    let comm = escape_str(&raw, 64);
    let f: Vec<&[u8]> = st[close + 1..].split(|&c| c == b' ').filter(|x| !x.is_empty()).collect();
    if f.len() < 39 {
        return None;
    }
    let g = |k: usize| num(f[k]);
    let mut p = P {
        pid,
        comm,
        state: f[0][0],
        ppid: g(1) as i32,
        pgrp: g(2) as i32,
        sid: g(3) as i32,
        tty: g(4) as i32,
        tpgid: g(5) as i32,
        flags: g(6) as u64,
        utime: g(11) as u64,
        stime: g(12) as u64,
        priority: g(15),
        nice: g(16),
        nlwp: g(17),
        start: g(19) as u64,
        vsize: g(20) as u64,
        psr: g(36),
        rtprio: g(37),
        policy: g(38),
        euid: 0,
        ruid: 0,
        egid: 0,
        rgid: 0,
        rss: 0,
        lck: 0,
    };
    let stt = read_file(format!("/proc/{}/status", pid).as_bytes(), 64 * 1024)?;
    for line in stt.split(|&c| c == b'\n') {
        let two = |v: &[u8]| -> (u32, u32) {
            let n: Vec<&[u8]> = v.split(|&c| c == b'\t' || c == b' ').filter(|x| !x.is_empty()).collect();
            (n.first().map_or(0, |x| num(x) as u32), n.get(1).map_or(0, |x| num(x) as u32))
        };
        let kb = |v: &[u8]| -> u64 {
            let t: Vec<&[u8]> = v.split(|&c| c == b'\t' || c == b' ').filter(|x| !x.is_empty()).collect();
            t.first().map_or(0, |x| num(x) as u64)
        };
        if let Some(v) = line.strip_prefix(b"Uid:") {
            (p.ruid, p.euid) = two(v);
        } else if let Some(v) = line.strip_prefix(b"Gid:") {
            (p.rgid, p.egid) = two(v);
        } else if let Some(v) = line.strip_prefix(b"VmRSS:") {
            p.rss = kb(v);
        } else if let Some(v) = line.strip_prefix(b"VmLck:") {
            p.lck = kb(v);
        }
    }
    Some(p)
}

struct Ctx {
    hz: u64,
    now: libc::time_t,
    /// boot_tics da libproc2 4.0.6: CLOCK_BOOTTIME em tiques (truncado), lido uma vez
    boot_tics: u64,
    btime: i64,
    mem_total: u64,
    tty: TtyNames,
    users: HashMap<u32, Option<Vec<u8>>>,
    groups: HashMap<u32, Option<Vec<u8>>>,
    utf: bool,
}

impl Ctx {
    fn user(&mut self, u: u32) -> Option<Vec<u8>> {
        self.users
            .entry(u)
            .or_insert_with(|| unsafe {
                let pw = libc::getpwuid(u);
                if pw.is_null() {
                    None
                } else {
                    Some(CStr::from_ptr((*pw).pw_name).to_bytes().to_vec())
                }
            })
            .clone()
    }
    fn group(&mut self, g: u32) -> Option<Vec<u8>> {
        self.groups
            .entry(g)
            .or_insert_with(|| unsafe {
                let gr = libc::getgrgid(g);
                if gr.is_null() {
                    None
                } else {
                    Some(CStr::from_ptr((*gr).gr_name).to_bytes().to_vec())
                }
            })
            .clone()
    }
}

/// Copia `s` até caber em `cells` colunas da tela (bytes no locale C; largura de cada
/// caractere no UTF-8). Devolve (texto, colunas usadas).
fn fit(s: &[u8], cells: i32, utf: bool) -> (Vec<u8>, i32) {
    if cells <= 0 {
        return (Vec::new(), 0);
    }
    if !utf {
        let n = s.len().min(cells as usize);
        return (s[..n].to_vec(), n as i32);
    }
    let mut out = Vec::new();
    let mut used = 0;
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        let (n, w) = if c < 0x80 {
            (1, 1)
        } else {
            let n = match c {
                0xc2..=0xdf => 2,
                0xe0..=0xef => 3,
                0xf0..=0xf4 => 4,
                _ => 1,
            };
            let n = n.min(s.len() - i);
            let mut wc: libc::wchar_t = 0;
            let mut st: libc::mbstate_t = unsafe { std::mem::zeroed() };
            let r = unsafe { mbrtowc(&mut wc, s[i..].as_ptr() as *const libc::c_char, n, &mut st) };
            if r == usize::MAX || r == usize::MAX - 1 || r == 0 {
                (1, 1)
            } else {
                let w = unsafe { wcwidth(wc) };
                (r, if w < 0 { 1 } else { w })
            }
        };
        if used + w > cells {
            break;
        }
        out.extend_from_slice(&s[i..i + n]);
        used += w;
        i += n;
    }
    (out, used)
}

extern "C" {
    fn wcwidth(c: libc::wchar_t) -> libc::c_int;
    fn mbrtowc(pwc: *mut libc::wchar_t, s: *const libc::c_char, n: usize, ps: *mut libc::mbstate_t) -> usize;
}

fn tm_of(t: libc::time_t) -> libc::tm {
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&t, &mut tm) };
    tm
}

fn strftime(fmt: &str, tm: &libc::tm) -> Vec<u8> {
    let mut buf = [0u8; 64];
    let f = std::ffi::CString::new(fmt).unwrap();
    let n = unsafe { libc::strftime(buf.as_mut_ptr() as *mut libc::c_char, buf.len(), f.as_ptr(), tm) };
    buf[..n].to_vec()
}

fn ctime(t: libc::time_t) -> Vec<u8> {
    let mut buf = [0u8; 32];
    let r = unsafe { libc::ctime_r(&t, buf.as_mut_ptr() as *mut libc::c_char) };
    if r.is_null() {
        return Vec::new();
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
    buf[..n].to_vec()
}

/// Valor de um campo. `max_r` é o max_rightward do C (largura que o campo pode ocupar).
fn value(c: &Col, p: &P, x: &mut Ctx, max_r: i32) -> (Vec<u8>, i32) {
    let hz = x.hz;
    let total = p.utime + p.stime;
    // TIME_ELAPSED e UTILIZATION da libproc2 4.0.6 (o "100.0f" do C faz a conta em float)
    let tt = x.boot_tics as f64 - p.start as f64;
    let elapsed = if tt > 0.0 { tt / hz as f64 } else { 0.0 };
    let util = if tt > 0.0 { ((total as f32) * 100.0f32) as f64 / tt } else { 0.0 };
    let el_u = if elapsed > 0.0 { elapsed as u64 } else { 0 };
    let start_t = (x.btime as f64 + p.start as f64 / hz as f64) as libc::time_t;
    let s = |v: String| -> (Vec<u8>, i32) {
        let n = v.len() as i32;
        (v.into_bytes(), n)
    };
    match c.k {
        K::Pcpu => {
            let pc = (util * 10.0) as u32;
            if pc > 999 {
                s(format!("{}", pc / 10))
            } else {
                s(format!("{}.{}", pc / 10, pc % 10))
            }
        }
        K::Pmem => {
            let mut pm = if x.mem_total > 0 { p.rss * 1000 / x.mem_total } else { 0 };
            if pm > 999 {
                pm = 999;
            }
            s(format!("{:2}.{}", pm / 10, pm % 10))
        }
        K::Args | K::Comm => {
            let full: Vec<u8> = if c.k == K::Args {
                // fill_cmdline_cvt do 4.0.6: se o arquivo tem bytes, escapa (mesmo que dê vazio);
                // senão "[comm]" (+ " <defunct>"); vazio vira "-"
                let src = read_unvectored(format!("/proc/{}/cmdline", p.pid).as_bytes());
                let o = if !src.is_empty() {
                    escape_str(&src, MAX_BUFSZ)
                } else {
                    let mut o = b"[".to_vec();
                    o.extend_from_slice(&p.comm);
                    o.push(b']');
                    if p.state == b'Z' {
                        o.extend_from_slice(b" <defunct>");
                    }
                    o
                };
                if o.is_empty() {
                    b"-".to_vec()
                } else {
                    o
                }
            } else {
                // 4.0.6: a coluna do comando curto também ganha " <defunct>"
                let mut o = p.comm.clone();
                if p.state == b'Z' {
                    o.extend_from_slice(b" <defunct>");
                }
                o
            };
            fit(&full, max_r, x.utf)
        }
        K::Etime => {
            let mut t = el_u;
            let ss = t % 60;
            t /= 60;
            let mm = t % 60;
            t /= 60;
            let hh = t % 24;
            let dd = t / 24;
            if dd > 0 {
                s(format!("{}-{:02}:{:02}:{:02}", dd, hh, mm, ss))
            } else if hh > 0 {
                s(format!("{:02}:{:02}:{:02}", hh, mm, ss))
            } else {
                s(format!("{:02}:{:02}", mm, ss))
            }
        }
        K::Etimes => s(format!("{}", el_u)),
        K::Flag => s(format!("{}", (p.flags >> 6) & 7)),
        K::Egid => s(format!("{}", p.egid)),
        K::Rgid => s(format!("{}", p.rgid)),
        K::Euid => s(format!("{}", p.euid)),
        K::Ruid => s(format!("{}", p.ruid)),
        K::Euser | K::Ruser | K::Egroup | K::Rgroup => {
            let (id, name) = match c.k {
                K::Euser => (p.euid, x.user(p.euid)),
                K::Ruser => (p.ruid, x.user(p.ruid)),
                K::Egroup => (p.egid, x.group(p.egid)),
                _ => (p.rgid, x.group(p.rgid)),
            };
            if let Some(n) = name {
                let e = escape_str(&n, OUTBUF_SIZE as usize);
                let (_, w) = fit(&e, i32::MAX, x.utf);
                if w <= max_r {
                    return (e, w);
                }
                // como o do_pr_name do C: corta com '+' se o byte de corte for ASCII, senão mostra o número
                let m = max_r as usize;
                if max_r >= 1 && m <= e.len() && e[m - 1] < 127 {
                    let mut t = e[..m - 1].to_vec();
                    t.push(b'+');
                    return (t, max_r);
                }
            }
            s(format!("{}", id))
        }
        K::Lstart => {
            let v = ctime(start_t);
            let n = v.len().min(24);
            s(String::from_utf8_lossy(&v[..n]).into_owned())
        }
        K::Nice => {
            if p.policy != 0 && p.policy != 3 && p.policy != -1 {
                s("-".into())
            } else {
                s(format!("{}", p.nice))
            }
        }
        K::Nlwp => s(format!("{}", p.nlwp)),
        K::Pgid => s(format!("{}", p.pgrp)),
        K::Pid => s(format!("{}", p.pid)),
        K::Ppid => s(format!("{}", p.ppid)),
        K::Sid => s(format!("{}", p.sid)),
        K::Tpgid => s(format!("{}", p.tpgid)),
        K::Pri => s(format!("{}", 39 - p.priority)),
        K::Priority => s(format!("{}", p.priority)),
        K::Psr => s(format!("{}", p.psr)),
        K::Rss => s(format!("{}", p.rss)),
        K::Vsz => s(format!("{}", p.vsize >> 10)),
        K::Stat => {
            let mut v = vec![p.state];
            if p.nice < 0 {
                v.push(b'<');
            } else if p.nice > 0 {
                v.push(b'N');
            }
            if p.lck > 0 {
                v.push(b'L');
            }
            if p.sid == p.pid {
                v.push(b's');
            }
            if p.nlwp > 1 {
                v.push(b'l');
            }
            if p.pgrp == p.tpgid {
                v.push(b'+');
            }
            let n = v.len() as i32;
            (v, n)
        }
        K::State => (vec![p.state], 1),
        K::Stime => {
            let our = tm_of(x.now);
            let pt = tm_of(start_t);
            let mut f = "%H:%M";
            if our.tm_yday != pt.tm_yday {
                f = "%b%d";
            }
            if our.tm_year != pt.tm_year {
                f = "%Y";
            }
            let v = strftime(f, &pt);
            let n = v.len() as i32;
            (v, n)
        }
        K::Start => {
            let v = ctime(start_t);
            let r = if x.now - start_t > 3600 * 24 {
                if v.len() >= 10 {
                    format!(" {}", String::from_utf8_lossy(&v[4..10]))
                } else {
                    String::new()
                }
            } else if v.len() >= 19 {
                String::from_utf8_lossy(&v[11..19]).into_owned()
            } else {
                String::new()
            };
            s(r)
        }
        K::Time => {
            let t = total / hz;
            let dd = t / 86400;
            let hh = t / 3600 % 24;
            let mm = t / 60 % 60;
            let ss = t % 60;
            if dd > 0 {
                s(format!("{}-{:02}:{:02}:{:02}", dd, hh, mm, ss))
            } else {
                s(format!("{:02}:{:02}:{:02}", hh, mm, ss))
            }
        }
        K::BsdTime => {
            let t = total / hz;
            s(format!("{:3}:{:02}", t / 60, t % 60))
        }
        K::Times => s(format!("{}", total / hz)),
        K::Tty => {
            let v = x.tty.dev_to_tty(p.tty as u32, p.pid);
            let n = v.len() as i32;
            (v, n)
        }
        K::C => {
            let mut pc = util as u32;
            if pc > 99 {
                pc = 99;
            }
            s(format!("{:2}", pc))
        }
        K::Cls => {
            let v = match p.policy {
                -1 => "-",
                0 => "TS",
                1 => "FF",
                2 => "RR",
                3 => "B",
                4 => "ISO",
                5 => "IDL",
                6 => "DLN",
                7 => "#7",
                8 => "#8",
                9 => "#9",
                _ => "?",
            };
            s(v.into())
        }
        K::Rtprio => {
            if p.policy == 0 || p.policy == -1 {
                s("-".into())
            } else {
                s(format!("{}", p.rtprio))
            }
        }
    }
}

/// show_one_proc do ps (output.c): mesma conta de espaços e de colunas que transbordam.
fn show_row(o: &mut Vec<u8>, fmt: &[Col], p: Option<&P>, x: &mut Ctx, active_cols: i32) {
    let (mut correct, mut actual, mut dospace) = (0i32, 0i32, 0i32);
    for (idx, c) in fmt.iter().enumerate() {
        let last = idx + 1 == fmt.len();
        let tmpspace;
        let mut max_r;
        if !last {
            max_r = c.width;
            tmpspace = 0;
        } else {
            let t = correct - actual;
            if t < 1 {
                tmpspace = dospace;
                max_r = active_cols - actual - tmpspace;
            } else {
                tmpspace = t;
                max_r = active_cols - if correct > actual { correct } else { actual };
            }
        }
        if max_r <= 0 {
            max_r = 0;
        } else if max_r >= OUTBUF_SIZE {
            max_r = OUTBUF_SIZE - 1;
        }
        let (mut buf, amount) = match p {
            Some(p) => value(c, p, x, max_r),
            None => {
                let n = c.head.len() as i32;
                (c.head.clone(), n)
            }
        };
        let leftpad = match c.just {
            Just::Right => (c.width - amount).max(0),
            Just::Left => 0,
            Just::User => {
                // nome numérico (não coube) alinha à direita
                if p.is_some() && !buf.is_empty() && buf.iter().all(|b| b.is_ascii_digit()) && numeric_user(c, p.unwrap(), x, max_r) {
                    (c.width - amount).max(0)
                } else {
                    0
                }
            }
            Just::Unlimited => {
                if active_cols - actual - tmpspace < 1 {
                    buf.truncate(1);
                }
                0
            }
        };
        let mut space = correct - actual + leftpad;
        if space < 1 {
            space = dospace;
        }
        if space > SPACE_AMOUNT {
            space = SPACE_AMOUNT;
        }
        o.extend(std::iter::repeat(b' ').take(space.max(0) as usize));
        o.extend_from_slice(&buf);
        if last {
            o.push(b'\n');
            break;
        }
        actual += space + amount;
        correct += c.width + 1;
        dospace = 1;
    }
}

/// No C, user_is_number só vale pra opção 'n'; o nome que não cabe vira número mas o
/// alinhamento continua o de texto (à esquerda).
fn numeric_user(_c: &Col, _p: &P, _x: &mut Ctx, _max_r: i32) -> bool {
    false
}

fn fallback(args: &[Vec<u8>]) -> ! {
    let c = std::env::var_os("NULA_PS_C").map(|v| v.as_bytes().to_vec()).unwrap_or_else(|| b"/usr/bin/ps".to_vec());
    if std::env::var_os("NULA_PS_DEBUG").is_some() {
        eprintln!("nula-ps: passando pro C");
    }
    // não chama a si mesmo (se o /usr/bin/ps for este binário)
    let me = std::fs::metadata("/proc/self/exe").ok();
    let them = std::fs::metadata(std::ffi::OsStr::from_bytes(&c)).ok();
    if let (Some(a), Some(b)) = (&me, &them) {
        use std::os::unix::fs::MetadataExt;
        if a.dev() == b.dev() && a.ino() == b.ino() {
            eprintln!("ps: o ps do procps-ng não foi achado em {}", String::from_utf8_lossy(&c));
            std::process::exit(1);
        }
    }
    let mut cmd = std::process::Command::new(std::ffi::OsStr::from_bytes(&c));
    cmd.arg0(std::ffi::OsStr::from_bytes(&args[0]));
    for a in &args[1..] {
        cmd.arg(std::ffi::OsStr::from_bytes(a));
    }
    let e = cmd.exec();
    eprintln!("ps: não deu pra rodar {}: {}", String::from_utf8_lossy(&c), e);
    std::process::exit(1);
}

fn write_all_fd(mut b: &[u8]) -> Result<(), i32> {
    while !b.is_empty() {
        let r = unsafe { libc::write(1, b.as_ptr() as *const libc::c_void, b.len()) };
        if r < 0 {
            let e = std::io::Error::last_os_error().raw_os_error().unwrap_or(libc::EIO);
            if e == libc::EINTR {
                continue;
            }
            return Err(e);
        }
        b = &b[r as usize..];
    }
    Ok(())
}

fn screen_ok() -> bool {
    if unsafe { libc::isatty(1) } == 1 {
        return false;
    }
    match std::env::var_os("COLUMNS") {
        Some(v) if !v.is_empty() => false,
        _ => true,
    }
}

fn my_stat() -> (u32, i32) {
    let euid = unsafe { libc::geteuid() };
    let tty = read_file(b"/proc/self/stat", 4096)
        .and_then(|st| {
            let close = st.iter().rposition(|&c| c == b')')?;
            let f: Vec<&[u8]> = st[close + 1..].split(|&c| c == b' ').filter(|x| !x.is_empty()).collect();
            Some(num(f.get(4)?) as i32)
        })
        .unwrap_or(0);
    (euid, tty)
}

fn btime() -> i64 {
    read_file(b"/proc/stat", 1 << 20)
        .and_then(|d| {
            d.split(|&c| c == b'\n').find_map(|l| l.strip_prefix(b"btime ").map(num))
        })
        .unwrap_or(0)
}

fn mem_total() -> u64 {
    read_file(b"/proc/meminfo", 1 << 16)
        .and_then(|d| {
            d.split(|&c| c == b'\n').find_map(|l| {
                l.strip_prefix(b"MemTotal:").map(|v| {
                    let t: Vec<&[u8]> = v.split(|&c| c == b' ').filter(|x| !x.is_empty()).collect();
                    t.first().map_or(0, |x| num(x) as u64)
                })
            })
        })
        .unwrap_or(0)
}

/// Largura das colunas de pid segundo o pid_max (o ps do procps-ng alarga quando passa de 5 dígitos).
fn pid_width() -> i32 {
    let m = read_file(b"/proc/sys/kernel/pid_max", 64).map(|d| num(&d)).unwrap_or(32768);
    let d = format!("{}", (m - 1).max(1)).len() as i32;
    d.max(5)
}

pub fn main(args: Vec<Vec<u8>>) -> i32 {
    if !screen_ok() {
        fallback(&args);
    }
    let Some(o) = parse_args(&args) else { fallback(&args) };
    // o ps do C trata SIGPIPE saindo com 0; aqui o SIGPIPE fica ignorado e o EPIPE vira saída 0
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_IGN) };
    crate::proc::init_locale();
    let utf = unsafe {
        let enc = libc::nl_langinfo(libc::CODESET);
        !enc.is_null() && libc::strcasecmp(enc, b"UTF-8\0".as_ptr() as *const libc::c_char) == 0
    };
    let mut fmt: Vec<Col> = if o.has_fmt {
        o.fmt
    } else if o.bsd_u {
        cols(&[("user", None), ("pid", None), ("pcpu", None), ("pmem", None), ("vsz", None), ("rss", None), ("tname", None), ("stat", None), ("start_time", None), ("bsdtime", None), ("args", None)])
    } else if o.bsd {
        cols(&[("pid", None), ("tname", None), ("stat", None), ("bsdtime", None), ("args", None)])
    } else if o.full {
        cols(&[("user", Some("UID")), ("pid", None), ("ppid", None), ("c", None), ("stime", None), ("tname", None), ("time", None), ("cmd", None)])
    } else {
        cols(&[("pid", None), ("tname", None), ("time", None), ("ucmd", None)])
    };
    let pw = pid_width();
    for c in fmt.iter_mut() {
        if matches!(c.k, K::Pid | K::Ppid | K::Pgid | K::Sid | K::Tpgid) && c.width < pw {
            c.width = pw;
        }
    }
    let (my_euid, my_tty) = my_stat();
    let mut x = Ctx {
        hz: crate::proc::hertz(),
        now: unsafe { libc::time(std::ptr::null_mut()) },

        boot_tics: {
            let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
            if unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut ts) } == 0 {
                ((ts.tv_sec as f64 + ts.tv_nsec as f64 * 1.0e-9) * crate::proc::hertz() as f64) as u64
            } else {
                0
            }
        },
        btime: btime(),
        mem_total: mem_total(),
        tty: TtyNames::new(),
        users: HashMap::new(),
        groups: HashMap::new(),
        utf,
    };
    let active_cols = OUTBUF_SIZE;
    let mut out: Vec<Vec<u8>> = Vec::new();
    let mut rows = 0;
    let mut pids: Vec<i32> = Vec::new();
    // 4.0.6 (SEL_PID_TRY_QUICK): com uma lista só de -p/--pid e nenhuma outra seleção, lê só esses
    // PIDs, na ordem dada (repetidos saem repetidos), e o -e/-A não traz mais os outros
    let quick = o.pid_lists == 1;
    if quick {
        pids = o.pids.clone();
    } else if let Ok(rd) = std::fs::read_dir("/proc") {
        for e in rd.flatten() {
            let n = e.file_name();
            let b = n.as_bytes();
            if b.is_empty() || !b.iter().all(|c| c.is_ascii_digit()) {
                continue;
            }
            if let Ok(v) = std::str::from_utf8(b).unwrap().parse::<i32>() {
                pids.push(v);
            }
        }
    }
    let mut buf = Vec::with_capacity(64 * 1024);
    let show_head = !o.no_head && fmt.iter().any(|c| !c.head.is_empty());
    if show_head {
        show_row(&mut buf, &fmt, None, &mut x, active_cols);
    }
    for pid in pids {
        let Some(p) = read_p(pid) else { continue };
        let sel = if quick || o.all || (o.bsd_a && o.bsd_x) {
            true
        } else {
            let mut s = false;
            if !o.pids.is_empty() && o.pids.contains(&p.pid) {
                s = true;
            }
            if o.bsd {
                if o.bsd_a {
                    s |= p.tty != 0;
                } else if o.bsd_x {
                    s |= p.euid == my_euid;
                } else {
                    s |= p.euid == my_euid && p.tty != 0;
                }
            } else if o.pids.is_empty() {
                s |= p.euid == my_euid && p.tty == my_tty;
            }
            s
        };
        if !sel {
            continue;
        }
        show_row(&mut buf, &fmt, Some(&p), &mut x, active_cols);
        rows += 1;
        if buf.len() > 60 * 1024 {
            out.push(std::mem::take(&mut buf));
        }
    }
    out.push(buf);
    // escreve direto no fd 1 (o stdout do Rust engole EBADF; o C avisa "write error")
    for b in out {
        if let Err(n) = write_all_fd(&b) {
            if n == libc::EPIPE {
                std::process::exit(0);
            }
            let msg = unsafe { CStr::from_ptr(libc::strerror(n)) }.to_string_lossy().into_owned();
            let mut se = std::io::stderr().lock();
            let _ = se.write_all(&args[0]);
            let _ = writeln!(se, ": write error: {}", msg);
            std::process::exit(1);
        }
    }
    if rows == 0 {
        1
    } else {
        0
    }
}
