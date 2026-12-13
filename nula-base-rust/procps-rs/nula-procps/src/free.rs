//! free compatível com o do procps-ng 4.0.6.

use crate::getopt::{Ev, Getopt, Has, LongOpt};
use crate::proc;
use std::io::Write;

const KILO: i32 = 256;
const MEGA: i32 = 257;
const GIGA: i32 = 258;
const TERA: i32 = 259;
const PETA: i32 = 260;
const TEBI: i32 = 261;
const PEBI: i32 = 262;
const SI: i32 = 263;
const HELP: i32 = 264;

const LONGOPTS: [LongOpt; 22] = [
    LongOpt { name: "bytes", has: Has::No, val: b'b' as i32 },
    LongOpt { name: "kilo", has: Has::No, val: KILO },
    LongOpt { name: "mega", has: Has::No, val: MEGA },
    LongOpt { name: "giga", has: Has::No, val: GIGA },
    LongOpt { name: "tera", has: Has::No, val: TERA },
    LongOpt { name: "peta", has: Has::No, val: PETA },
    LongOpt { name: "kibi", has: Has::No, val: b'k' as i32 },
    LongOpt { name: "mebi", has: Has::No, val: b'm' as i32 },
    LongOpt { name: "gibi", has: Has::No, val: b'g' as i32 },
    LongOpt { name: "tebi", has: Has::No, val: TEBI },
    LongOpt { name: "pebi", has: Has::No, val: PEBI },
    LongOpt { name: "human", has: Has::No, val: b'h' as i32 },
    LongOpt { name: "si", has: Has::No, val: SI },
    LongOpt { name: "lohi", has: Has::No, val: b'l' as i32 },
    LongOpt { name: "line", has: Has::No, val: b'L' as i32 },
    LongOpt { name: "total", has: Has::No, val: b't' as i32 },
    LongOpt { name: "committed", has: Has::No, val: b'v' as i32 },
    LongOpt { name: "seconds", has: Has::Req, val: b's' as i32 },
    LongOpt { name: "count", has: Has::Req, val: b'c' as i32 },
    LongOpt { name: "wide", has: Has::No, val: b'w' as i32 },
    LongOpt { name: "help", has: Has::No, val: HELP },
    LongOpt { name: "version", has: Has::No, val: b'V' as i32 },
];

static mut PROG: String = String::new();
fn prog() -> &'static str {
    unsafe { &*std::ptr::addr_of!(PROG) }
}

fn usage(err: bool) -> ! {
    let t = include_str!("free.help").replacen(" free [options]", &format!(" {} [options]", prog()), 1);
    if err {
        eprint!("{}", t);
        crate::cio::exit(1);
    }
    print!("{}", t);
    crate::cio::exit(0);
}

fn die(msg: String) -> ! {
    crate::cio::flush();
    eprintln!("{}: {}", prog(), msg);
    crate::cio::exit(1);
}

fn strerror(e: i32) -> String {
    unsafe { std::ffi::CStr::from_ptr(libc::strerror(e)).to_string_lossy().into_owned() }
}

/// strtod_nol_or_err do procps: aceita '.' ou ',' como separador, sem expoente.
fn strtod_nol_or_err(s: &[u8], what: &str) -> f64 {
    let shown = String::from_utf8_lossy(s);
    if !s.is_empty() {
        let mut num = 0.0f64;
        let mut i = 0;
        while i < s.len() && unsafe { libc::isspace(s[i] as i32) } != 0 {
            i += 1;
        }
        let mut neg = false;
        if i < s.len() && s[i] == b'-' {
            neg = true;
            i += 1;
        } else if i < s.len() && s[i] == b'+' {
            i += 1;
        }
        let mut r = i;
        let mut mult = 0.1f64;
        while r < s.len() && s[r].is_ascii_digit() {
            r += 1;
            mult *= 10.0;
        }
        while i < s.len() && s[i].is_ascii_digit() {
            num += (s[i] - b'0') as f64 * mult;
            mult /= 10.0;
            i += 1;
        }
        if i == s.len() {
            return if neg { -num } else { num };
        }
        if s[i] != b'.' && s[i] != b',' {
            die(format!("{}: '{}': {}", what, shown, strerror(libc::EINVAL)));
        }
        i += 1;
        mult = 0.1;
        while i < s.len() && s[i].is_ascii_digit() {
            num += (s[i] - b'0') as f64 * mult;
            mult /= 10.0;
            i += 1;
        }
        if i == s.len() {
            return if neg { -num } else { num };
        }
    }
    die(format!("{}: '{}'", what, shown));
}

/// errno que sobra do setlocale (ENOENT no C.UTF-8). Com a string vazia o strtol_or_err do C
/// nem chama o strtol e o error() mostra esse resto.
static mut ERRNO_LOCALE: i32 = 0;

fn strtol_or_err(s: &[u8], what: &str) -> i64 {
    let shown = String::from_utf8_lossy(s);
    if s.is_empty() {
        let e = unsafe { ERRNO_LOCALE };
        if e != 0 {
            die(format!("{}: '{}': {}", what, shown, strerror(e)));
        }
    }
    if !s.is_empty() {
        let c = std::ffi::CString::new(s).unwrap_or_default();
        let mut end: *mut libc::c_char = std::ptr::null_mut();
        unsafe {
            *libc::__errno_location() = 0;
            let v = libc::strtol(c.as_ptr(), &mut end, 10);
            let e = *libc::__errno_location();
            if e == 0 && end != c.as_ptr() as *mut _ && *end == 0 {
                return v as i64;
            }
            if e != 0 {
                die(format!("{}: '{}': {}", what, shown, strerror(e)));
            }
        }
    }
    die(format!("{}: '{}'", what, shown));
}

#[derive(Default)]
pub(crate) struct Mem {
    pub(crate) total: u64,
    pub(crate) free: u64,
    pub(crate) avail: u64,
    pub(crate) buffers: u64,
    pub(crate) cached: u64,
    pub(crate) srecl: u64,
    pub(crate) shmem: u64,
    pub(crate) swap_total: u64,
    pub(crate) swap_free: u64,
    pub(crate) low_total: u64,
    pub(crate) low_free: u64,
    pub(crate) high_total: u64,
    pub(crate) high_free: u64,
    pub(crate) commit_limit: u64,
    pub(crate) committed: u64,
    pub(crate) used: u64,
    pub(crate) high_used: u64,
    pub(crate) low_used: u64,
    pub(crate) swap_used: u64,
    pub(crate) active: u64,
    pub(crate) inactive: u64,
}

pub(crate) fn read_meminfo() -> Mem {
    parse_meminfo(&proc::read_file(b"/proc/meminfo", 64 * 1024).unwrap_or_default())
}

/// O meminfo da libproc2 abre o /proc/meminfo uma vez e deixa aberto (relê com lseek). Com o
/// stdout fechado (`free >&-`) esse arquivo fica com o fd 1, a escrita falha com EBADF e o
/// fclose do fim dá certo, por isso o C diz só "write error". Fazemos igual.
static mut MEMINFO_FD: i32 = -1;
fn read_meminfo_aberto() -> Vec<u8> {
    let mut v = Vec::new();
    unsafe {
        if MEMINFO_FD < 0 {
            MEMINFO_FD = libc::open(b"/proc/meminfo\0".as_ptr() as *const libc::c_char, libc::O_RDONLY);
            if MEMINFO_FD < 0 {
                return v;
            }
        } else if libc::lseek(MEMINFO_FD, 0, libc::SEEK_SET) < 0 {
            return v;
        }
        let mut buf = [0u8; 4096];
        while v.len() < 64 * 1024 {
            let n = libc::read(MEMINFO_FD, buf.as_mut_ptr() as *mut _, buf.len());
            if n < 0 && *libc::__errno_location() == libc::EINTR {
                continue;
            }
            if n <= 0 {
                break;
            }
            v.extend_from_slice(&buf[..n as usize]);
        }
    }
    v
}

fn parse_meminfo(d: &[u8]) -> Mem {
    let mut m = Mem::default();
    for line in d.split(|&c| c == b'\n') {
        let Some(k) = line.iter().position(|&c| c == b':') else { continue };
        let key = &line[..k];
        let v: u64 = line[k + 1..]
            .iter()
            .skip_while(|c| c.is_ascii_whitespace())
            .take_while(|c| c.is_ascii_digit())
            .fold(0u64, |a, &c| a.wrapping_mul(10).wrapping_add((c - b'0') as u64));
        match key {
            b"MemTotal" => m.total = v,
            b"MemFree" => m.free = v,
            b"MemAvailable" => m.avail = v,
            b"Buffers" => m.buffers = v,
            b"Cached" => m.cached = v,
            b"SReclaimable" => m.srecl = v,
            b"Shmem" => m.shmem = v,
            b"SwapTotal" => m.swap_total = v,
            b"SwapFree" => m.swap_free = v,
            b"LowTotal" => m.low_total = v,
            b"LowFree" => m.low_free = v,
            b"HighTotal" => m.high_total = v,
            b"HighFree" => m.high_free = v,
            b"CommitLimit" => m.commit_limit = v,
            b"Committed_AS" => m.committed = v,
            b"Active" => m.active = v,
            b"Inactive" => m.inactive = v,
            _ => {}
        }
    }
    // derivações como no meminfo.c do procps 4.0.4
    if m.avail == 0 {
        m.avail = m.free;
    }
    if m.avail > m.total {
        m.avail = m.free;
    }
    let mut used = m.total as i64 - m.avail as i64;
    if used < 0 {
        used = m.total as i64 - m.free as i64;
    }
    m.used = used as u64;
    m.high_used = if m.high_free < m.high_total { m.high_total - m.high_free } else { 0 };
    if m.low_total == 0 {
        m.low_total = m.total;
        m.low_free = m.free;
    }
    m.low_used = if m.low_free < m.low_total { m.low_total - m.low_free } else { 0 };
    m.swap_used = if m.swap_free < m.swap_total { m.swap_total - m.swap_free } else { 0 };
    m
}

fn power(base: u32, e: u32) -> f64 {
    if e == 0 {
        1.0
    } else {
        base as f64 * power(base, e - 1)
    }
}

/// scale_size do procps-ng 4.0.6 (local/units.c): tudo sem sinal (no 4.0.4 era com sinal, e um
/// "used" negativo saía negativo; no 4.0.6 sai como um número enorme). Formatação igual à do snprintf.
fn scale(size: u64, exponent: u32, si: bool, human: bool) -> String {
    let up = [b'B', b'K', b'M', b'G', b'T', b'P'];
    let base: f32 = if si { 1000.0 } else { 1024.0 };
    let bytes: u64 = size.wrapping_mul(1024);
    // (long) de um double no x86: fora da faixa vira LONG_MIN; depois sai com %lu
    let as_long = |d: f64| -> u64 {
        if d.is_nan() || d >= 9.223372036854775808e18 || d < -9.223372036854775808e18 {
            i64::MIN as u64
        } else {
            d as i64 as u64
        }
    };
    if !human {
        return match exponent {
            0 => format!("{}", bytes / (base as u64)),
            1 => format!("{}", bytes),
            _ => format!("{}", as_long(bytes as f64 / power(base as u32, exponent - 1))),
        };
    }
    let s = format!("{}{}", bytes, up[0] as char);
    if s.len() <= 4 {
        return s;
    }
    let mut last = s;
    for (i, &u) in up.iter().enumerate().skip(1) {
        let v = bytes as f64 / power(base as u32, i as u32);
        if si {
            let a = format!("{}{}", crate::uptime::cfmt("%.1f", v as f32 as f64), u as char);
            if a.len() <= 4 {
                return a;
            }
            let b = format!("{}{}", v as u64, u as char);
            if b.len() <= 4 {
                return b;
            }
            last = b;
        } else {
            let a = format!("{}{}i", crate::uptime::cfmt("%.1f", v as f32 as f64), u as char);
            if a.len() <= 5 {
                return a;
            }
            let b = format!("{}{}i", v as u64, u as char);
            if b.len() <= 5 {
                return b;
            }
            last = b;
        }
    }
    last
}

pub fn main(args: Vec<Vec<u8>>) -> i32 {
    let a0 = String::from_utf8_lossy(&args[0]).into_owned();
    unsafe {
        PROG = a0.rsplit('/').next().unwrap_or(&a0).to_string();
    }
    crate::cio::set_prog(&args[0]);
    unsafe { *libc::__errno_location() = 0 };
    proc::init_locale();
    unsafe { ERRNO_LOCALE = *libc::__errno_location() };
    let (mut exponent, mut unit_set) = (0u32, false);
    let (mut si, mut human, mut lohi, mut line, mut total, mut comm, mut wide) = (false, false, false, false, false, false, false);
    let (mut repeat, mut repeat_count) = (false, false);
    let mut interval: i64 = 1000000;
    let mut counter: i64 = 0;
    let mut g = Getopt::new(&args, b"bkmghlLtvc:ws:V", &LONGOPTS);
    let mut unit = |e: u32, s: bool, exponent: &mut u32, si: &mut bool| {
        if unit_set {
            die("Multiple unit options don't make sense.".into());
        }
        unit_set = true;
        *exponent = e;
        if s {
            *si = true;
        }
    };
    while let Some(ev) = g.next() {
        let (c, arg) = match ev {
            Ev::Err => usage(true),
            Ev::Opt(c, a) => (c, a.unwrap_or_default()),
        };
        match c {
            0x62 => unit(1, false, &mut exponent, &mut si),
            0x6b => unit(2, false, &mut exponent, &mut si),
            0x6d => unit(3, false, &mut exponent, &mut si),
            0x67 => unit(4, false, &mut exponent, &mut si),
            TEBI => unit(5, false, &mut exponent, &mut si),
            PEBI => unit(6, false, &mut exponent, &mut si),
            KILO => unit(2, true, &mut exponent, &mut si),
            MEGA => unit(3, true, &mut exponent, &mut si),
            GIGA => unit(4, true, &mut exponent, &mut si),
            TERA => unit(5, true, &mut exponent, &mut si),
            PETA => unit(6, true, &mut exponent, &mut si),
            0x68 => human = true,
            SI => si = true,
            0x6c => lohi = true,
            0x4c => line = true,
            0x74 => total = true,
            0x76 => comm = true,
            0x77 => wide = true,
            0x73 => {
                repeat = true;
                let v = strtod_nol_or_err(&arg, "seconds argument failed");
                interval = (1000000.0 * v) as i64;
                if interval < 1 {
                    die(format!("seconds argument `{}' is not positive number", String::from_utf8_lossy(&arg)));
                }
            }
            0x63 => {
                repeat = true;
                repeat_count = true;
                counter = strtol_or_err(&arg, "failed to parse count argument");
                if counter < 1 {
                    die(format!("failed to parse count argument: '{}': {}", String::from_utf8_lossy(&arg), strerror(libc::ERANGE)));
                }
            }
            HELP => usage(false),
            0x56 => {
                println!("{} from procps-ng 4.0.6 (nula-procps {})", prog(), env!("CARGO_PKG_VERSION"));
                crate::cio::exit(0);
            }
            _ => usage(true),
        }
    }
    if !g.positional.is_empty() {
        usage(true);
    }
    let sc = |v: u64| scale(v, exponent, si, human);
    loop {
        let m = parse_meminfo(&read_meminfo_aberto());
        let used = m.used;
        let cache = m.cached.wrapping_add(m.srecl);
        let swap_used = m.swap_used;
        let mut o = String::with_capacity(512);
        if line {
            o.push_str(&format!("SwapUse {:>11} ", sc(swap_used)));
            o.push_str(&format!("CachUse {:>11} ", sc(m.buffers.wrapping_add(cache))));
            o.push_str(&format!(" MemUse {:>11} ", sc(used)));
            o.push_str(&format!("MemFree {:>11} ", sc(m.free)));
            if !repeat || counter == 1 {
                o.push('\n');
            }
        } else {
            if wide {
                o.push_str("               total        used        free      shared     buffers       cache   available\n");
            } else {
                o.push_str("               total        used        free      shared  buff/cache   available\n");
            }
            o.push_str(&format!("{:<9}{:>11} {:>11} {:>11} {:>11}", "Mem:", sc(m.total), sc(used), sc(m.free), sc(m.shmem)));
            if wide {
                o.push_str(&format!(" {:>11} {:>11}", sc(m.buffers), sc(cache)));
            } else {
                o.push_str(&format!(" {:>11}", sc(m.buffers.wrapping_add(cache))));
            }
            o.push_str(&format!(" {:>11}\n", sc(m.avail)));
            if lohi {
                o.push_str(&format!("{:<9}{:>11} {:>11} {:>11}\n", "Low:", sc(m.low_total), sc(m.low_used), sc(m.low_free)));
                o.push_str(&format!("{:<9}{:>11} {:>11} {:>11}\n", "High:", sc(m.high_total), sc(m.high_used), sc(m.high_free)));
            }
            o.push_str(&format!("{:<9}{:>11} {:>11} {:>11}\n", "Swap:", sc(m.swap_total), sc(swap_used), sc(m.swap_free)));
            if total {
                o.push_str(&format!(
                    "{:<9}{:>11} {:>11} {:>11}\n",
                    "Total:",
                    sc(m.total.wrapping_add(m.swap_total)),
                    sc(used.wrapping_add(swap_used)),
                    sc(m.free.wrapping_add(m.swap_free))
                ));
            }
            if comm {
                o.push_str(&format!(
                    "{:<9}{:>11} {:>11} {:>11}\n",
                    "Comm:",
                    sc(m.commit_limit),
                    sc(m.committed),
                    sc(m.commit_limit.wrapping_sub(m.committed))
                ));
            }
        }
        {
            let out = crate::cio::COut;
            let mut w = out.lock();
            let _ = w.write_all(o.as_bytes());
            let _ = w.flush();
        }
        if repeat_count {
            counter -= 1;
            if counter < 1 {
                crate::cio::exit(0);
            }
        }
        if !repeat {
            break;
        }
        print!("\n");
        unsafe { libc::usleep(interval.clamp(0, u32::MAX as i64) as u32) };
    }
    crate::cio::exit(0)
}
