//! Datas: strftime/localtime da libc (mesmo resultado e mesmo idioma que o C) e o parse de
//! --since/--until (parse_timestamp do util-linux).

use std::ffi::CString;

pub fn localtime(t: i64) -> libc::tm {
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let tt = t as libc::time_t;
    unsafe { libc::localtime_r(&tt, &mut tm) };
    tm
}

pub fn strftime_tm(fmt: &str, tm: &libc::tm) -> String {
    let f = CString::new(fmt).unwrap();
    let mut buf = [0u8; 128];
    let n = unsafe { libc::strftime(buf.as_mut_ptr() as *mut libc::c_char, buf.len(), f.as_ptr(), tm) };
    String::from_utf8_lossy(&buf[..n]).into_owned()
}

pub fn strftime_local(fmt: &str, t: i64) -> (String, libc::tm) {
    let tm = localtime(t);
    (strftime_tm(fmt, &tm), tm)
}

/// printf("%+W.06f")
pub fn plus_f(d: f64, width: usize) -> String {
    let s = format!("{:+.6}", d);
    format!("{:>w$}", s, w = width)
}

/// strtimeval_iso com ISO_TIMESTAMP_COMMA_T: 2026-12-12T03:15:33,439272+00:00
pub fn iso(sec: i64, usec: i64) -> String {
    let tm = localtime(sec);
    let tmin = (tm.tm_gmtoff / 60) as i32;
    let zh = tmin / 60;
    let zm = (tmin % 60).abs();
    format!(
        "{:4}-{:02}-{:02}T{:02}:{:02}:{:02},{:06}{:+03}:{:02}",
        tm.tm_year as i64 + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec,
        usec,
        zh,
        zm
    )
}

const USEC: u64 = 1_000_000;

/// parse_sec: "1h 30min", "5", "1.5d" ... em microssegundos.
pub fn parse_sec(t: &[u8]) -> Option<u64> {
    const TABLE: [(&str, u64); 27] = [
        ("seconds", USEC),
        ("second", USEC),
        ("sec", USEC),
        ("s", USEC),
        ("minutes", 60 * USEC),
        ("minute", 60 * USEC),
        ("min", 60 * USEC),
        ("months", 2_629_800 * USEC),
        ("month", 2_629_800 * USEC),
        ("msec", 1000),
        ("ms", 1000),
        ("m", 60 * USEC),
        ("hours", 3600 * USEC),
        ("hour", 3600 * USEC),
        ("hr", 3600 * USEC),
        ("h", 3600 * USEC),
        ("days", 86400 * USEC),
        ("day", 86400 * USEC),
        ("d", 86400 * USEC),
        ("weeks", 604800 * USEC),
        ("week", 604800 * USEC),
        ("w", 604800 * USEC),
        ("years", 31_557_600 * USEC),
        ("year", 31_557_600 * USEC),
        ("y", 31_557_600 * USEC),
        ("usec", 1),
        ("us", 1),
    ];
    let ws = |c: u8| c == b' ' || c == b'\t' || c == b'\n' || c == b'\r';
    let at = |i: usize| -> u8 { *t.get(i).unwrap_or(&0) };
    let mut p = 0usize;
    let mut r: u64 = 0;
    let mut something = false;
    loop {
        while ws(at(p)) {
            p += 1;
        }
        if at(p) == 0 {
            if !something {
                return None;
            }
            break;
        }
        // strtoll
        let mut e = p;
        while ws(at(e)) {
            e += 1;
        }
        let mut neg = false;
        if at(e) == b'+' || at(e) == b'-' {
            neg = at(e) == b'-';
            e += 1;
        }
        let ds = e;
        let mut l: u64 = 0;
        while at(e).is_ascii_digit() {
            l = l.checked_mul(10)?.checked_add((at(e) - b'0') as u64)?;
            e += 1;
        }
        let no_digits = e == ds;
        if neg && l > 0 {
            return None;
        }
        let mut z: u64 = 0;
        let mut n = 0u32;
        if at(e) == b'.' {
            let b = e + 1;
            let mut q = b;
            while at(q).is_ascii_digit() {
                z = z.checked_mul(10)?.checked_add((at(q) - b'0') as u64)?;
                q += 1;
            }
            if q == b {
                return None;
            }
            n = (q - b) as u32;
            e = q;
        } else if no_digits {
            return None;
        }
        while ws(at(e)) {
            e += 1;
        }
        let rest = &t[e.min(t.len())..];
        let mut hit = None;
        for (suf, mult) in TABLE.iter() {
            if rest.starts_with(suf.as_bytes()) {
                hit = Some((suf.len(), *mult));
                break;
            }
        }
        let (slen, mult) = hit.unwrap_or((0, USEC));
        let mut k = z.wrapping_mul(mult);
        for _ in 0..n {
            k /= 10;
        }
        r = r.wrapping_add(l.wrapping_mul(mult)).wrapping_add(k);
        p = e + slen;
        something = true;
    }
    Some(r)
}

extern "C" {
    fn strptime(s: *const libc::c_char, format: *const libc::c_char, tm: *mut libc::tm) -> *mut libc::c_char;
}

/// strptime que precisa consumir a string inteira; aceita ".frac" quando `frac` é true.
fn try_fmt(s: &str, fmt: &str, base: &libc::tm, frac: bool) -> Option<(libc::tm, u64)> {
    let cs = CString::new(s).ok()?;
    let cf = CString::new(fmt).unwrap();
    let mut tm = *base;
    let k = unsafe { strptime(cs.as_ptr(), cf.as_ptr(), &mut tm) };
    if k.is_null() {
        return None;
    }
    let off = k as usize - cs.as_ptr() as usize;
    let rest = &s.as_bytes()[off..];
    if rest.is_empty() {
        return Some((tm, 0));
    }
    if frac && rest[0] == b'.' {
        let d = &rest[1..];
        if d.is_empty() || !d.iter().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let mut us: u64 = 0;
        let mut scale = 100_000u64;
        for &c in d.iter().take(6) {
            us += (c - b'0') as u64 * scale;
            scale /= 10;
        }
        return Some((tm, us));
    }
    None
}

/// parse_timestamp do util-linux (subconjunto do systemd). Devolve microssegundos desde 1970.
pub fn parse_timestamp(t: &str) -> Option<u64> {
    let mut now_ts: libc::timespec = unsafe { std::mem::zeroed() };
    unsafe { libc::clock_gettime(libc::CLOCK_REALTIME, &mut now_ts) };
    let x: u64 = now_ts.tv_sec as u64 * USEC + now_ts.tv_nsec as u64 / 1000;
    let mut tm = localtime((x / USEC) as i64);
    tm.tm_isdst = -1;
    let mut plus: u64 = 0;
    let mut minus: u64 = 0;
    let mut weekday: i32 = -1;
    let mut frac: u64 = 0;

    enum R {
        Now,
        Tm,
    }
    let r: R;
    let bt = t.as_bytes();
    if bt.first() == Some(&b'@') {
        return parse_sec(&bt[1..]);
    } else if t == "now" {
        r = R::Now;
    } else if bt.first() == Some(&b'+') {
        plus = parse_sec(&bt[1..])?;
        r = R::Now;
    } else if bt.first() == Some(&b'-') {
        minus = parse_sec(&bt[1..])?;
        r = R::Now;
    } else if t.ends_with(" ago") {
        minus = parse_sec(&bt[..bt.len() - 4])?;
        r = R::Now;
    } else if t.ends_with(" left") {
        plus = parse_sec(&bt[..bt.len() - 5])?;
        r = R::Now;
    } else if t == "today" {
        tm.tm_sec = 0;
        tm.tm_min = 0;
        tm.tm_hour = 0;
        r = R::Tm;
    } else if t == "yesterday" {
        tm.tm_mday -= 1;
        tm.tm_sec = 0;
        tm.tm_min = 0;
        tm.tm_hour = 0;
        r = R::Tm;
    } else if t == "tomorrow" {
        tm.tm_mday += 1;
        tm.tm_sec = 0;
        tm.tm_min = 0;
        tm.tm_hour = 0;
        r = R::Tm;
    } else {
        const DAYS: [(&str, i32); 14] = [
            ("Sunday", 0),
            ("Sun", 0),
            ("Monday", 1),
            ("Mon", 1),
            ("Tuesday", 2),
            ("Tue", 2),
            ("Wednesday", 3),
            ("Wed", 3),
            ("Thursday", 4),
            ("Thu", 4),
            ("Friday", 5),
            ("Fri", 5),
            ("Saturday", 6),
            ("Sat", 6),
        ];
        let mut s = t;
        for (name, nr) in DAYS.iter() {
            if s.len() > name.len()
                && s.as_bytes()[..name.len()].eq_ignore_ascii_case(name.as_bytes())
                && s.as_bytes()[name.len()] == b' '
            {
                weekday = *nr;
                s = &s[name.len() + 1..];
                break;
            }
        }
        let fmts: [(&str, bool, u8); 9] = [
            ("%y-%m-%d %H:%M:%S", true, 0),
            ("%Y-%m-%d %H:%M:%S", true, 0),
            ("%y-%m-%d %H:%M", false, 1),
            ("%Y-%m-%d %H:%M", false, 1),
            ("%y-%m-%d", false, 2),
            ("%Y-%m-%d", false, 2),
            ("%H:%M:%S", true, 0),
            ("%H:%M", false, 1),
            ("%Y%m%d%H%M%S", false, 0),
        ];
        let mut got = None;
        for (f, fr, zero) in fmts.iter() {
            if let Some((mut m, us)) = try_fmt(s, f, &tm, *fr) {
                if *zero >= 1 {
                    m.tm_sec = 0;
                }
                if *zero >= 2 {
                    m.tm_min = 0;
                    m.tm_hour = 0;
                }
                got = Some((m, us));
                break;
            }
        }
        let (m, us) = got?;
        tm = m;
        frac = us;
        r = R::Tm;
    }
    let mut ret: u64 = match r {
        R::Now => x,
        R::Tm => {
            tm.tm_isdst = -1;
            let xx = unsafe { libc::mktime(&mut tm) };
            if xx == -1 {
                return None;
            }
            if weekday >= 0 && tm.tm_wday != weekday {
                return None;
            }
            xx as u64 * USEC + frac
        }
    };
    ret = ret.wrapping_add(plus);
    ret = if ret > minus { ret - minus } else { 0 };
    Some(ret)
}
