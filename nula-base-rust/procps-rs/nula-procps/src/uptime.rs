//! uptime compatível com o do procps-ng 4.0.4 (contagem de usuários pelo utmp, como no Void).

use crate::getopt::{Ev, Getopt, Has, LongOpt};
use crate::proc;
use std::io::Write;

const LONGOPTS: [LongOpt; 4] = [
    LongOpt { name: "help", has: Has::No, val: b'h' as i32 },
    LongOpt { name: "pretty", has: Has::No, val: b'p' as i32 },
    LongOpt { name: "since", has: Has::No, val: b's' as i32 },
    LongOpt { name: "version", has: Has::No, val: b'V' as i32 },
];

fn usage(prog: &str, err: bool) -> ! {
    let t = include_str!("uptime.help").replacen(" uptime [options]", &format!(" {} [options]", prog), 1);
    if err {
        eprint!("{}", t);
        std::process::exit(1);
    }
    print!("{}", t);
    crate::close_stdout();
    std::process::exit(0);
}

/// Lê "%lf %lf" de /proc/uptime e /proc/loadavg com ponto decimal (locale C).
fn read_nums(path: &[u8], n: usize) -> Option<Vec<f64>> {
    let d = proc::read_file(path, 1024)?;
    let s = String::from_utf8_lossy(&d).into_owned();
    let v: Vec<f64> = s.split_whitespace().take(n).filter_map(|x| x.parse::<f64>().ok()).collect();
    if v.len() == n {
        Some(v)
    } else {
        None
    }
}

fn count_users() -> i32 {
    let mut n = 0;
    unsafe {
        libc::setutxent();
        loop {
            let u = libc::getutxent();
            if u.is_null() {
                break;
            }
            if (*u).ut_type == libc::USER_PROCESS && (*u).ut_user[0] != 0 {
                n += 1;
            }
        }
        libc::endutxent();
    }
    n
}

pub fn cfmt(fmt: &str, v: f64) -> String {
    let mut buf = [0u8; 128];
    let f = std::ffi::CString::new(fmt).unwrap();
    let n = unsafe { libc::snprintf(buf.as_mut_ptr() as *mut libc::c_char, buf.len(), f.as_ptr(), v) };
    String::from_utf8_lossy(&buf[..(n.max(0) as usize).min(127)]).into_owned()
}

fn localtime(t: i64) -> libc::tm {
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let tt = t as libc::time_t;
    unsafe { libc::localtime_r(&tt, &mut tm) };
    tm
}

fn since() -> i32 {
    let mut tv = libc::timeval { tv_sec: 0, tv_usec: 0 };
    unsafe { libc::gettimeofday(&mut tv, std::ptr::null_mut()) };
    // como o uptime.c 4.0.4: (sec*1e6 + usec) / 1e6, e o resultado é truncado (sem +0.5)
    let now = (tv.tv_sec as f64 * 1000000.0 + tv.tv_usec as f64) / 1000000.0;
    let Some(u) = read_nums(b"/proc/uptime", 2) else {
        eprintln!("uptime: Cannot get system uptime");
        return 1;
    };
    let up = (now - u[0]) as i64;
    let tm = localtime(up);
    println!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec
    );
    0
}

/// Conversão double -> int como o cvttsd2si (fora da faixa vira INT_MIN).
fn ci(x: f64) -> i32 {
    if x.is_nan() || x >= 2147483648.0 || x <= -2147483649.0 {
        i32::MIN
    } else {
        x as i32
    }
}

fn plural(n: i32, one: &str, many: &str) -> String {
    format!("{} {}", n, if n > 1 { many } else { one })
}

pub fn main(args: Vec<Vec<u8>>) -> i32 {
    let a0 = String::from_utf8_lossy(&args[0]).into_owned();
    let prog = a0.rsplit('/').next().unwrap_or(&a0).to_string();
    proc::init_locale();
    let mut pretty = false;
    let mut g = Getopt::new(&args, b"phsV", &LONGOPTS);
    while let Some(ev) = g.next() {
        match ev {
            Ev::Err => usage(&prog, true),
            Ev::Opt(c, _) => match c as u8 {
                b'p' => pretty = true,
                b'h' => usage(&prog, false),
                b's' => {
                    let r = since();
                    crate::close_stdout();
                    return r;
                }
                b'V' => {
                    println!("{} from procps-ng 4.0.4 (nula-procps {})", prog, env!("CARGO_PKG_VERSION"));
                    crate::close_stdout();
                    return 0;
                }
                _ => usage(&prog, true),
            },
        }
    }
    if !g.positional.is_empty() {
        usage(&prog, true);
    }
    let Some(u) = read_nums(b"/proc/uptime", 2) else {
        eprintln!("{}: Cannot get system uptime", prog);
        return 1;
    };
    let secs = ci(u[0]);
    let mut s = String::new();
    if pretty {
        // Mesmo algoritmo do libproc2 4.0.4: cada unidade só é tirada se o resto for
        // estritamente maior que ela, e o "0 minutes" depende do resto final.
        let mut r = u[0];
        let mut take = |unit: i32| -> i32 {
            if r > unit as f64 {
                let n = ci(r) / unit;
                r -= n.wrapping_mul(unit) as f64;
                n
            } else {
                0
            }
        };
        let decades = take(60 * 60 * 24 * 365 * 10);
        let years = take(60 * 60 * 24 * 365);
        let weeks = take(60 * 60 * 24 * 7);
        let days = take(60 * 60 * 24);
        let hours = take(60 * 60);
        let mins = take(60);
        s.push_str("up ");
        let mut parts: Vec<String> = Vec::new();
        if decades != 0 {
            parts.push(plural(decades, "decade", "decades"));
        }
        if years != 0 {
            parts.push(plural(years, "year", "years"));
        }
        if weeks != 0 {
            parts.push(plural(weeks, "week", "weeks"));
        }
        if days != 0 {
            parts.push(plural(days, "day", "days"));
        }
        if hours != 0 {
            parts.push(plural(hours, "hour", "hours"));
        }
        if mins != 0 || r < 60.0 {
            parts.push(format!("{} {}", mins, if mins != 1 { "minutes" } else { "minute" }));
        }
        s.push_str(&parts.join(", "));
    } else {
        let now = unsafe { libc::time(std::ptr::null_mut()) } as i64;
        let tm = localtime(now);
        let days = secs / (60 * 60 * 24);
        let hours = (secs / (60 * 60)) % 24;
        let mins = (secs / 60) % 60;
        s.push_str(&format!(" {:02}:{:02}:{:02} up ", tm.tm_hour, tm.tm_min, tm.tm_sec));
        if days != 0 {
            s.push_str(&format!("{} {}, ", days, if days > 1 { "days" } else { "day" }));
        }
        if hours != 0 {
            s.push_str(&format!("{:2}:{:02}, ", hours, mins));
        } else {
            s.push_str(&format!("{} min, ", mins));
        }
        let users = count_users();
        s.push_str(&format!("{:2} {}, ", users, if users > 1 { "users" } else { "user" }));
        let la = read_nums(b"/proc/loadavg", 3).unwrap_or(vec![0.0, 0.0, 0.0]);
        s.push_str(" load average: ");
        s.push_str(&cfmt("%.2f", la[0]));
        s.push_str(", ");
        s.push_str(&cfmt("%.2f", la[1]));
        s.push_str(", ");
        s.push_str(&cfmt("%.2f", la[2]));
    }
    let out = std::io::stdout();
    let mut w = out.lock();
    let _ = writeln!(w, "{}", s);
    drop(w);
    crate::close_stdout();
    0
}
