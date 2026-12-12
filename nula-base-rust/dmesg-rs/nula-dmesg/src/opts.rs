//! Linha de comando: getopt_long do glibc (abreviações, permutação, mensagens iguais) e os
//! mesmos tratamentos do dmesg do util-linux.

use crate::{errx, timefmt, Ctl, Method, Tf, ACT_CLEAR, ACT_CONSOLE_LEVEL, ACT_CONSOLE_OFF, ACT_CONSOLE_ON, ACT_READ_CLEAR, FAC_NAMES, LEV_NAMES};

#[derive(Clone, Copy, PartialEq)]
enum Has {
    No,
    Req,
    Opt,
}

const OPT_TIME_FORMAT: i32 = 256;
const OPT_NOESC: i32 = 257;
const OPT_SINCE: i32 = 258;
const OPT_UNTIL: i32 = 259;

const LONG: [(&str, Has, i32); 31] = [
    ("buffer-size", Has::Req, b's' as i32),
    ("clear", Has::No, b'C' as i32),
    ("color", Has::Opt, b'L' as i32),
    ("console-level", Has::Req, b'n' as i32),
    ("console-off", Has::No, b'D' as i32),
    ("console-on", Has::No, b'E' as i32),
    ("decode", Has::No, b'x' as i32),
    ("file", Has::Req, b'F' as i32),
    ("facility", Has::Req, b'f' as i32),
    ("follow", Has::No, b'w' as i32),
    ("follow-new", Has::No, b'W' as i32),
    ("human", Has::No, b'H' as i32),
    ("help", Has::No, b'h' as i32),
    ("json", Has::No, b'J' as i32),
    ("kernel", Has::No, b'k' as i32),
    ("level", Has::Req, b'l' as i32),
    ("since", Has::Req, OPT_SINCE),
    ("syslog", Has::No, b'S' as i32),
    ("raw", Has::No, b'r' as i32),
    ("read-clear", Has::No, b'c' as i32),
    ("reltime", Has::No, b'e' as i32),
    ("show-delta", Has::No, b'd' as i32),
    ("ctime", Has::No, b'T' as i32),
    ("noescape", Has::No, OPT_NOESC),
    ("notime", Has::No, b't' as i32),
    ("nopager", Has::No, b'P' as i32),
    ("until", Has::Req, OPT_UNTIL),
    ("userspace", Has::No, b'u' as i32),
    ("version", Has::No, b'V' as i32),
    ("time-format", Has::Req, OPT_TIME_FORMAT),
    ("force-prefix", Has::No, b'p' as i32),
];

const SHORT: &str = "CcDdEeF:f:HhJkL::l:n:iPprSs:TtuVWwx";

const EXCL: [&[u8]; 9] = [
    b"CDEcnr",
    b"Hr",
    b"Lr",
    b"Sw",
    b"Tr",
    b"dr",
    b"er",
    b"rx",
    b"rt",
];

fn try_help() -> ! {
    eprintln!("Try 'dmesg --help' for more information.");
    std::process::exit(1);
}

fn short_has(c: u8) -> Option<Has> {
    let b = SHORT.as_bytes();
    let i = b.iter().position(|&x| x == c && x != b':')?;
    if b.get(i + 1) == Some(&b':') {
        if b.get(i + 2) == Some(&b':') {
            Some(Has::Opt)
        } else {
            Some(Has::Req)
        }
    } else {
        Some(Has::No)
    }
}

fn longname(v: u8) -> Option<&'static str> {
    LONG.iter().find(|o| o.2 == v as i32).map(|o| o.0)
}

fn excl_check(c: i32, st: &mut [i32; 9]) {
    for (e, row) in EXCL.iter().enumerate() {
        if row[0] as i32 > c {
            break;
        }
        for &op in row.iter() {
            if op as i32 > c {
                break;
            }
            if op as i32 != c {
                continue;
            }
            if st[e] == 0 {
                st[e] = c;
            } else if st[e] != c {
                let mut s = String::from("dmesg: mutually exclusive arguments:");
                for &o in row.iter() {
                    match longname(o) {
                        Some(n) => s.push_str(&format!(" --{}", n)),
                        None => s.push_str(&format!(" -{}", o as char)),
                    }
                }
                eprintln!("{}", s);
                std::process::exit(1);
            }
            break;
        }
    }
}

/// string_to_bitarray do util-linux (com "+nome" e "nome+" quando allow_range > 0).
fn string_to_bitarray(list: &[u8], ary: &mut [bool], name2bit: &dyn Fn(&[u8], usize) -> i32, allow_range: usize) -> i32 {
    let at = |i: usize| -> u8 { *list.get(i).unwrap_or(&0) };
    let mut begin: Option<usize> = None;
    let mut p = 0usize;
    while at(p) != 0 {
        let mut end: Option<usize> = None;
        if begin.is_none() {
            begin = Some(p);
        }
        if at(p) == b',' {
            end = Some(p);
        }
        if at(p + 1) == 0 {
            end = Some(p + 1);
        }
        let (Some(mut b), Some(mut e)) = (begin, end) else {
            p += 1;
            continue;
        };
        if e <= b {
            return -1;
        }
        let (mut lower, mut higher) = (false, false);
        if allow_range > 0 {
            if at(e - 1) == b'+' {
                e -= 1;
                higher = true;
            } else if at(b) == b'+' {
                b += 1;
                lower = true;
            }
        }
        let bit = name2bit(&list[b..], e - b);
        if bit < 0 {
            return bit;
        }
        let mut bit = bit as usize;
        ary[bit] = true;
        if lower {
            loop {
                bit += 1;
                if bit >= allow_range {
                    break;
                }
                ary[bit] = true;
            }
        } else if higher {
            while bit > 0 {
                bit -= 1;
                ary[bit] = true;
            }
        }
        begin = None;
        if at(e) == 0 {
            break;
        }
        p += 1;
    }
    0
}

/// parse_level / parse_facility: nome (sem diferenciar maiúsculas) ou número.
fn parse_name(s: &[u8], len0: usize, names: &[&str], what: &str) -> i32 {
    let mut len = len0;
    if len == 0 {
        len = s.iter().position(|&c| c == 0).unwrap_or(s.len());
    }
    let len = len.min(s.len());
    let item = &s[..len];
    if item.first().map_or(false, |c| c.is_ascii_digit()) {
        if item.iter().all(|c| c.is_ascii_digit()) {
            if let Ok(x) = std::str::from_utf8(item).unwrap().parse::<u64>() {
                if (x as usize) < names.len() {
                    return x as i32;
                }
            }
        }
    } else {
        for (i, n) in names.iter().enumerate() {
            if n.len() == len && n.as_bytes().eq_ignore_ascii_case(item) {
                return i as i32;
            }
        }
    }
    eprintln!("dmesg: unknown {} '{}'", what, String::from_utf8_lossy(s));
    -1
}

pub fn parse_level(s: &[u8], len: usize) -> i32 {
    parse_name(s, len, &LEV_NAMES, "level")
}

fn parse_facility(s: &[u8], len: usize) -> i32 {
    parse_name(s, len, &FAC_NAMES, "facility")
}

#[derive(Clone, Copy, PartialEq)]
enum Color {
    Undef,
    Auto,
    Never,
    Always,
}

fn colormode(s: &str) -> Color {
    match s.to_ascii_lowercase().as_str() {
        "auto" => Color::Auto,
        "never" => Color::Never,
        "always" => Color::Always,
        _ => errx(&format!("unsupported color mode: '{}'", s)),
    }
}

fn usage() -> ! {
    print!("{}", include_str!("help.txt"));
    std::process::exit(0);
}

pub fn parse(ctl: &mut Ctl, args: &[String]) {
    let mut delta = false;
    let mut nopager = false;
    let mut cmode = Color::Undef;
    let mut st = [0i32; 9];
    let mut positional = 0usize;

    // getopt_long com permutação: opções em qualquer lugar até "--"
    let mut items: Vec<(i32, Option<String>)> = Vec::new();
    let mut i = 1usize;
    let mut stop = false;
    let mut handle = |ctl: &mut Ctl, c: i32, optarg: Option<String>| {
        excl_check(c, &mut st);
        let _ = &mut items;
        match c {
            0x43 /* C */ => ctl.action = ACT_CLEAR,
            0x63 /* c */ => ctl.action = ACT_READ_CLEAR,
            0x44 /* D */ => ctl.action = ACT_CONSOLE_OFF,
            0x64 /* d */ => delta = true,
            0x45 /* E */ => ctl.action = ACT_CONSOLE_ON,
            0x65 /* e */ => ctl.time_fmt = Tf::Reltime,
            0x46 /* F */ => {
                ctl.filename = optarg;
                ctl.method = Method::Mmap;
            }
            0x66 /* f */ => {
                ctl.fltr_fac = true;
                let a = optarg.unwrap();
                if string_to_bitarray(a.as_bytes(), &mut ctl.facilities, &parse_facility, 0) < 0 {
                    std::process::exit(1);
                }
            }
            0x48 /* H */ => {
                ctl.time_fmt = Tf::Reltime;
                cmode = Color::Auto;
                ctl.pager = true;
            }
            0x68 /* h */ => usage(),
            0x4a /* J */ => ctl.json = true,
            0x6b /* k */ => {
                ctl.fltr_fac = true;
                ctl.facilities[0] = true;
            }
            0x4c /* L */ => {
                cmode = Color::Auto;
                if let Some(mut a) = optarg {
                    if a.starts_with('=') {
                        a.remove(0);
                    }
                    cmode = colormode(&a);
                }
            }
            0x6c /* l */ => {
                ctl.fltr_lev = true;
                let a = optarg.unwrap();
                if string_to_bitarray(a.as_bytes(), &mut ctl.levels, &parse_level, LEV_NAMES.len()) < 0 {
                    std::process::exit(1);
                }
            }
            0x6e /* n */ => {
                ctl.action = ACT_CONSOLE_LEVEL;
                let a = optarg.unwrap();
                ctl.console_level = parse_level(a.as_bytes(), 0) + 1;
            }
            0x50 /* P */ => nopager = true,
            0x70 /* p */ => ctl.force_prefix = true,
            0x72 /* r */ => ctl.raw = true,
            0x53 /* S */ => ctl.method = Method::Syslog,
            0x73 /* s */ => {
                let a = optarg.unwrap();
                ctl.bufsize = strtou32_or_err(&a, "invalid buffer size argument");
                if ctl.bufsize < 4096 {
                    ctl.bufsize = 4096;
                }
            }
            0x54 /* T */ => ctl.time_fmt = Tf::Ctime,
            0x74 /* t */ => ctl.time_fmt = Tf::None,
            0x75 /* u */ => {
                ctl.fltr_fac = true;
                for f in 1..FAC_NAMES.len() {
                    ctl.facilities[f] = true;
                }
            }
            0x56 /* V */ => {
                println!("dmesg (nula-dmesg) {}, compatível com o dmesg do util-linux", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            0x77 /* w */ => ctl.follow = true,
            0x57 /* W */ => {
                ctl.follow = true;
                ctl.end = true;
            }
            0x78 /* x */ => ctl.decode = true,
            OPT_TIME_FORMAT => {
                ctl.time_fmt = match optarg.as_deref().unwrap() {
                    "notime" => Tf::None,
                    "ctime" => Tf::Ctime,
                    "delta" => Tf::Delta,
                    "reltime" => Tf::Reltime,
                    "iso" | "iso8601" => Tf::Iso,
                    o => errx(&format!("unknown time format: {}", o)),
                }
            }
            OPT_NOESC => ctl.noesc = true,
            OPT_SINCE | OPT_UNTIL => {
                let a = optarg.unwrap();
                match timefmt::parse_timestamp(&a) {
                    Some(p) => {
                        if c == OPT_SINCE {
                            ctl.since = p;
                        } else {
                            ctl.until = p;
                        }
                    }
                    None => errx(&format!("invalid time value \"{}\"", a)),
                }
            }
            _ => try_help(),
        }
    };

    while i < args.len() {
        let a = &args[i];
        let ab = a.as_bytes();
        if stop || ab.len() < 2 || ab[0] != b'-' {
            positional += 1;
            i += 1;
            continue;
        }
        if a == "--" {
            stop = true;
            i += 1;
            continue;
        }
        if ab[1] == b'-' {
            // opção longa
            let body = &a[2..];
            let (name, val) = match body.find('=') {
                Some(k) => (&body[..k], Some(body[k + 1..].to_string())),
                None => (body, None),
            };
            let mut found: Option<usize> = LONG.iter().position(|o| o.0 == name);
            if found.is_none() {
                let cands: Vec<usize> = (0..LONG.len()).filter(|&k| LONG[k].0.starts_with(name)).collect();
                if cands.len() == 1 {
                    found = Some(cands[0]);
                } else if cands.len() > 1 {
                    let first = LONG[cands[0]];
                    if cands.iter().all(|&k| LONG[k].1 == first.1 && LONG[k].2 == first.2) {
                        found = Some(cands[0]);
                    } else {
                        let mut s = format!("{}: option '--{}' is ambiguous; possibilities:", argv0(), body);
                        for &k in &cands {
                            s.push_str(&format!(" '--{}'", LONG[k].0));
                        }
                        eprintln!("{}", s);
                        try_help();
                    }
                }
            }
            let Some(k) = found else {
                eprintln!("{}: unrecognized option '--{}'", argv0(), body);
                try_help();
            };
            let (lname, has, v) = LONG[k];
            let mut optarg = None;
            match has {
                Has::No => {
                    if val.is_some() {
                        eprintln!("{}: option '--{}' doesn't allow an argument", argv0(), lname);
                        try_help();
                    }
                }
                Has::Req => {
                    if val.is_some() {
                        optarg = val;
                    } else if i + 1 < args.len() {
                        i += 1;
                        optarg = Some(args[i].clone());
                    } else {
                        eprintln!("{}: option '--{}' requires an argument", argv0(), lname);
                        try_help();
                    }
                }
                Has::Opt => optarg = val,
            }
            i += 1;
            handle(ctl, v, optarg);
            continue;
        }
        // opções curtas agrupadas
        let mut j = 1usize;
        while j < ab.len() {
            let c = ab[j];
            let Some(has) = short_has(c) else {
                eprintln!("{}: invalid option -- '{}'", argv0(), c as char);
                try_help();
            };
            match has {
                Has::No => {
                    j += 1;
                    handle(ctl, c as i32, None);
                }
                Has::Req => {
                    let optarg = if j + 1 < ab.len() {
                        Some(a[j + 1..].to_string())
                    } else if i + 1 < args.len() {
                        i += 1;
                        Some(args[i].clone())
                    } else {
                        eprintln!("{}: option requires an argument -- '{}'", argv0(), c as char);
                        try_help();
                    };
                    handle(ctl, c as i32, optarg);
                    break;
                }
                Has::Opt => {
                    let optarg = if j + 1 < ab.len() { Some(a[j + 1..].to_string()) } else { None };
                    handle(ctl, c as i32, optarg);
                    break;
                }
            }
        }
        i += 1;
    }
    drop(handle);

    if positional > 0 {
        eprintln!("dmesg: bad usage");
        try_help();
    }

    if matches!(ctl.time_fmt, Tf::Reltime | Tf::Ctime | Tf::Iso) || ctl.since != 0 || ctl.until != 0 {
        boot_time(ctl);
    }
    if delta {
        match ctl.time_fmt {
            Tf::Ctime => ctl.time_fmt = Tf::CtimeDelta,
            Tf::Time => ctl.time_fmt = Tf::TimeDelta,
            Tf::Iso => eprintln!("dmesg: --show-delta is ignored when used together with iso8601 time format"),
            _ => ctl.time_fmt = Tf::Delta,
        }
    }
    ctl.color = colors_init(cmode);
    if ctl.follow {
        nopager = true;
    }
    ctl.pager = if nopager { false } else { ctl.pager };
    if ctl.json {
        ctl.time_fmt = Tf::Time;
        ctl.force_prefix = false;
        ctl.raw = false;
        ctl.noesc = true;
        ctl.color = false;
        ctl.pager = false;
    }
    let _ = ACT_READ_CLEAR;
}

fn colors_init(m: Color) -> bool {
    match m {
        Color::Always => true,
        Color::Never => false,
        Color::Undef | Color::Auto => {
            if unsafe { libc::isatty(1) } == 0 {
                return false;
            }
            if std::env::var_os("NO_COLOR").is_some() {
                return false;
            }
            match std::env::var("TERM") {
                Ok(t) if !t.is_empty() && t != "dumb" => {}
                _ => return false,
            }
            !std::path::Path::new("/etc/terminal-colors.d/dmesg.disable").exists()
                && !std::path::Path::new("/etc/terminal-colors.d/disable").exists()
        }
    }
}

fn strtou32_or_err(s: &str, msg: &str) -> u32 {
    // imita ul_strtou64 + strtou32_or_err do util-linux:
    // espaço no começo e sinal são aceitos, negativo != 0 é ERANGE, sobra no fim é EINVAL
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() && matches!(b[i], b' ' | b'\t' | b'\n' | b'\x0b' | b'\x0c' | b'\r') {
        i += 1;
    }
    let neg = i < b.len() && b[i] == b'-';
    if i < b.len() && (b[i] == b'-' || b[i] == b'+') {
        i += 1;
    }
    let ds = i;
    let mut v: u128 = 0;
    while i < b.len() && b[i].is_ascii_digit() {
        v = (v * 10 + (b[i] - b'0') as u128).min(u128::MAX / 100);
        i += 1;
    }
    let nodig = i == ds;
    let erange = || -> ! {
        eprintln!("dmesg: {}: '{}': {}", msg, s, crate::strerror(libc::ERANGE));
        std::process::exit(1);
    };
    if !nodig && neg && v != 0 {
        erange();
    }
    if !nodig && v > u64::MAX as u128 {
        erange();
    }
    if nodig || i != b.len() {
        errx(&format!("{}: '{}'", msg, s));
    }
    if v > u32::MAX as u128 {
        erange();
    }
    v as u32
}

/// Hora do boot = relógio de parede - CLOCK_BOOTTIME (como o util-linux) e tempo suspenso.
fn boot_time(ctl: &mut Ctl) {
    let mut tv: libc::timeval = unsafe { std::mem::zeroed() };
    let mut bt: libc::timespec = unsafe { std::mem::zeroed() };
    let mut rt: libc::timespec = unsafe { std::mem::zeroed() };
    unsafe {
        // mesma ordem do util-linux: gettimeofday e logo depois CLOCK_BOOTTIME
        libc::gettimeofday(&mut tv, std::ptr::null_mut());
        if libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut bt) != 0 {
            ctl.time_fmt = Tf::None;
            return;
        }
        rt.tv_sec = tv.tv_sec;
        rt.tv_nsec = tv.tv_usec * 1000;
    }
    let bus = bt.tv_nsec as i64 / 1000;
    let mut s = tv.tv_sec as i64 - bt.tv_sec as i64;
    let mut u = tv.tv_usec as i64 - bus;
    if u < 0 {
        s -= 1;
        u += 1_000_000;
    }
    ctl.boot_sec = s;
    ctl.boot_usec = u;
    let fine_ns = (rt.tv_sec as i128 * 1_000_000_000 + rt.tv_nsec as i128) - (bt.tv_sec as i128 * 1_000_000_000 + bt.tv_nsec as i128);
    ctl.boot_us_fine = (fine_ns / 1000) as i64;
    let mut mono: libc::timespec = unsafe { std::mem::zeroed() };
    let mut boot2: libc::timespec = unsafe { std::mem::zeroed() };
    unsafe {
        if libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut mono) == 0 && libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut boot2) == 0 {
            ctl.suspended = boot2.tv_sec as i64 - mono.tv_sec as i64;
        }
    }
}

/// Como o getopt da glibc, as mensagens de opção usam o argv[0] do jeito que veio.
fn argv0() -> String {
    std::env::args_os().next().map(|a| a.to_string_lossy().into_owned()).unwrap_or_else(|| "dmesg".into())
}
