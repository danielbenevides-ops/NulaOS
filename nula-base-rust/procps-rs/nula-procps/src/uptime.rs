//! uptime compatível com o do procps-ng 4.0.6 (contagem de usuários pelo utmp, como no Void).
//! O 4.0.6 trouxe -c/--container, -r/--raw e a variável PROCPS_CONTAINER, e mudou o texto
//! (ex.: "0 users", "up 0 minute"), por isso este arquivo segue o uptime.c e o library/uptime.c
//! do 4.0.6 linha por linha.

use crate::getopt::{Ev, Getopt, Has, LongOpt};
use crate::proc;
use std::io::Write;

const LONGOPTS: [LongOpt; 6] = [
    LongOpt { name: "container", has: Has::No, val: b'c' as i32 },
    LongOpt { name: "pretty", has: Has::No, val: b'p' as i32 },
    LongOpt { name: "help", has: Has::No, val: b'h' as i32 },
    LongOpt { name: "raw", has: Has::No, val: b'r' as i32 },
    LongOpt { name: "since", has: Has::No, val: b's' as i32 },
    LongOpt { name: "version", has: Has::No, val: b'V' as i32 },
];

const UPTIME_LEN: usize = 100;

/// errno que sobra do setlocale no começo do programa. O C chama err() depois de um fscanf que
/// falhou (que não mexe no errno), então a mensagem mostra esse resto: "Success" no locale C e
/// "No such file or directory" no C.UTF-8. Guardamos pra imitar.
static mut ERRNO_INICIAL: i32 = 0;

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

fn strerror(e: i32) -> String {
    unsafe { std::ffi::CStr::from_ptr(libc::strerror(e)).to_string_lossy().into_owned() }
}

/// err(3): "prog: msg: strerror(errno)" e sai com 1.
fn die(prog: &str, msg: &str, e: i32) -> ! {
    let _ = std::io::stdout().flush();
    eprintln!("{}: {}: {}", prog, msg, strerror(e));
    crate::close_stdout();
    std::process::exit(1);
}

/// errx(3)
fn diex(prog: &str, msg: &str) -> ! {
    let _ = std::io::stdout().flush();
    eprintln!("{}: {}", prog, msg);
    crate::close_stdout();
    std::process::exit(1);
}

/// fopen + fscanf(fp, "%lf %lf ...") + fclose, pela própria libc: assim até o errno que sobra
/// fica igual ao do C (o fscanf zera o errno quando chega no fim do arquivo, e o err() mostra
/// isso). Devolve os valores (os que faltam ficam 0, como as variáveis zeradas do C), quantos
/// foram lidos e o errno no fim; Err(errno) se não abriu.
pub(crate) fn scan(path: &str, n: usize) -> Result<([f64; 3], i32, i32), i32> {
    let c = crate::cio::cstr(path.as_bytes());
    let (mut a, mut b, mut d3) = (0f64, 0f64, 0f64);
    unsafe {
        let fp = libc::fopen(c.as_ptr(), b"r\0".as_ptr() as *const libc::c_char);
        if fp.is_null() {
            return Err(*libc::__errno_location());
        }
        let rc = if n == 2 {
            libc::fscanf(fp, b"%lf %lf\0".as_ptr() as *const libc::c_char, &mut a, &mut b)
        } else {
            libc::fscanf(fp, b"%lf %lf %lf\0".as_ptr() as *const libc::c_char, &mut a, &mut b, &mut d3)
        };
        libc::fclose(fp);
        Ok(([a, b, d3], rc, *libc::__errno_location()))
    }
}

/// procps_uptime: Err(errno) quando falha (o errno que o err() do C vai mostrar).
pub(crate) fn uptime_secs() -> Result<f64, i32> {
    match scan("/proc/uptime", 2) {
        Err(e) => Err(e),
        Ok((_, rc, e)) if rc < 2 => Err(e),
        Ok((v, _, _)) => Ok(v[0]),
    }
}

/// procps_container_uptime: tempo desde o início do processo 1 (CLOCK_BOOTTIME - starttime).
pub(crate) fn container_secs() -> Result<f64, i32> {
    let mut tp = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut tp) };
    let d = match std::fs::read("/proc/1/stat") {
        Ok(d) => d,
        Err(e) => return Err(e.raw_os_error().unwrap_or(libc::ENOENT)),
    };
    // campo 22 (starttime), contado depois do ")" do comm
    let Some(p) = d.iter().rposition(|&c| c == b')') else { return Err(libc::EINVAL) };
    let resto = String::from_utf8_lossy(&d[p + 1..]).into_owned();
    let start: u64 = resto.split_whitespace().nth(19).and_then(|x| x.parse().ok()).unwrap_or(0);
    let boot = tp.tv_sec as f64 + tp.tv_nsec as f64 * 1.0e-9;
    let st = start as f64 / proc::hertz() as f64;
    Ok(if boot > st { boot - st } else { 0.0 })
}

fn get_uptime_secs(prog: &str, container: bool) -> f64 {
    if container {
        match container_secs() {
            Ok(v) => v,
            Err(e) => die(prog, "Cannot get container uptime", e),
        }
    } else {
        match uptime_secs() {
            Ok(v) => v,
            Err(e) => die(prog, "Cannot get system uptime", e),
        }
    }
}

pub(crate) fn count_users() -> i32 {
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

/// "%.Nf" de um double. Pra número finito usa a formatação do próprio Rust, que arredonda igual
/// à libc (conferido em milhões de valores, empates incluídos) e não puxa o código de float do
/// printf da libc (~190 KB a mais de RSS). NaN e infinito ficam com a libc ("nan", "-inf").
pub fn cfmt(fmt: &str, v: f64) -> String {
    if v.is_finite() {
        match fmt {
            "%.1f" => return format!("{:.1}", v),
            "%.2f" => return format!("{:.2}", v),
            "%f" => return format!("{:.6}", v),
            _ => {}
        }
    }
    let f = std::ffi::CString::new(fmt).unwrap();
    let n = unsafe { libc::snprintf(std::ptr::null_mut(), 0, f.as_ptr(), v) };
    let mut buf = vec![0u8; n.max(0) as usize + 1];
    unsafe { libc::snprintf(buf.as_mut_ptr() as *mut libc::c_char, buf.len(), f.as_ptr(), v) };
    buf.truncate(n.max(0) as usize);
    String::from_utf8_lossy(&buf).into_owned()
}

pub(crate) fn localtime(t: i64) -> libc::tm {
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let tt = t as libc::time_t;
    unsafe { libc::localtime_r(&tt, &mut tm) };
    tm
}

fn since(prog: &str, container: bool) -> i32 {
    let mut tv = libc::timeval { tv_sec: 0, tv_usec: 0 };
    unsafe { libc::gettimeofday(&mut tv, std::ptr::null_mut()) };
    let now = tv.tv_sec as f64 * 1000000.0 + tv.tv_usec as f64;
    let up = get_uptime_secs(prog, container);
    // (time_t) de um double: fora da faixa (ou NaN) vira INT64_MIN, como no x86
    let x = (now / 1000000.0) - up;
    let t = if x.is_nan() || x >= 9.223372036854775807e18 || x < -9.223372036854775808e18 { i64::MIN } else { x as i64 };
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let tt = t as libc::time_t;
    if unsafe { libc::localtime_r(&tt, &mut tm) }.is_null() {
        diex(prog, "localtime");
    }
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

/// -r: "%lld %f %d %.2f %.2f %.2f" (ignora o modo contêiner, como no C)
fn raw(prog: &str) -> i32 {
    let real = unsafe { libc::time(std::ptr::null_mut()) } as i64;
    let up = match uptime_secs() {
        Ok(v) => v,
        Err(_) => diex(prog, "procps_uptime_secs"),
    };
    let users = count_users();
    let la = match scan("/proc/loadavg", 3) {
        Ok((v, rc, _)) if rc >= 3 => v,
        _ => diex(prog, "procps_loadavg"),
    };
    println!(
        "{} {} {} {} {} {}",
        real,
        cfmt("%f", up),
        users,
        cfmt("%.2f", la[0]),
        cfmt("%.2f", la[1]),
        cfmt("%.2f", la[2])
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

/// Tira de `secs` quantas `unidade` couberem (só se sobrar estritamente mais que uma), como o
/// "if (uptime_secs > X) { n = (int) uptime_secs / X; uptime_secs -= n * X; }" do C.
fn tira(secs: &mut f64, unidade: i32) -> i32 {
    if *secs > unidade as f64 {
        let n = ci(*secs) / unidade;
        *secs -= n.wrapping_mul(unidade) as f64;
        n
    } else {
        0
    }
}

fn poe(s: &mut String, virgula: &mut i32, v: i32, u: &str) {
    if *virgula > 0 {
        s.push_str(", ");
    }
    s.push_str(&format!("{} {}", v, u));
    *virgula += 1;
}

/// snprint_uptime_only do library/uptime.c 4.0.6.
pub(crate) fn uptime_only(mut secs: f64, pretty: bool) -> String {
    const DECADA: i32 = 60 * 60 * 24 * 365 * 10;
    const ANO: i32 = 60 * 60 * 24 * 365;
    const SEMANA: i32 = 60 * 60 * 24 * 7;
    const DIA: i32 = 60 * 60 * 24;
    let (mut dec, mut anos, mut sem) = (0, 0, 0);
    if pretty {
        dec = tira(&mut secs, DECADA);
        anos = tira(&mut secs, ANO);
        sem = tira(&mut secs, SEMANA);
    }
    let dias = tira(&mut secs, DIA);
    let horas = tira(&mut secs, 60 * 60);
    let mins = tira(&mut secs, 60);
    let mut s = String::new();
    let mut v = 0;
    if pretty {
        if dec != 0 {
            poe(&mut s, &mut v, dec, if dec > 1 { "decades" } else { "decade" });
        }
        if anos != 0 {
            poe(&mut s, &mut v, anos, if anos > 1 { "years" } else { "year" });
        }
        if sem != 0 {
            poe(&mut s, &mut v, sem, if sem > 1 { "weeks" } else { "week" });
        }
    }
    if dias != 0 {
        poe(&mut s, &mut v, dias, if dias != 1 { "days" } else { "day" });
    }
    if pretty {
        if horas != 0 {
            poe(&mut s, &mut v, horas, if horas > 1 { "hours" } else { "hour" });
        }
        if mins != 0 || secs <= 60.0 {
            poe(&mut s, &mut v, mins, if mins > 1 { "minutes" } else { "minute" });
        }
    } else if horas != 0 {
        if v > 0 {
            s.push_str(", ");
        }
        s.push_str(&format!("{:2}:{:02}", horas, mins));
    } else {
        poe(&mut s, &mut v, mins, "min");
    }
    s
}

pub fn main(args: Vec<Vec<u8>>) -> i32 {
    let a0 = String::from_utf8_lossy(&args[0]).into_owned();
    let prog = a0.rsplit('/').next().unwrap_or(&a0).to_string();
    unsafe {
        *libc::__errno_location() = 0;
    }
    proc::init_locale();
    unsafe {
        ERRNO_INICIAL = *libc::__errno_location();
    }
    let mut pretty = false;
    let mut container = std::env::var_os("PROCPS_CONTAINER").is_some();
    let mut g = Getopt::new(&args, b"cphrsV", &LONGOPTS);
    while let Some(ev) = g.next() {
        match ev {
            Ev::Err => usage(&prog, true),
            Ev::Opt(c, _) => match c as u8 {
                b'c' => container = true,
                b'p' => pretty = true,
                b'h' => usage(&prog, false),
                b'r' => {
                    let r = raw(&prog);
                    crate::close_stdout();
                    return r;
                }
                b's' => {
                    let r = since(&prog, container);
                    crate::close_stdout();
                    return r;
                }
                b'V' => {
                    println!("{} from procps-ng 4.0.6 (nula-procps {})", prog, env!("CARGO_PKG_VERSION"));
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
    let up = get_uptime_secs(&prog, container);
    let mut s = String::new();
    // errno que o err() do fim mostraria (no -p nada mexe nele depois do setlocale)
    let mut ultimo_errno = unsafe { ERRNO_INICIAL };
    if pretty {
        s.push_str("up ");
        s.push_str(&uptime_only(up, true));
    } else {
        let now = unsafe { libc::time(std::ptr::null_mut()) } as i64;
        let tm = localtime(now);
        s.push_str(&format!(" {:02}:{:02}:{:02} up ", tm.tm_hour, tm.tm_min, tm.tm_sec));
        s.push_str(&uptime_only(up, false));
        let users = count_users();
        s.push_str(&format!(", {:2} {},  ", users, if users != 1 { "users" } else { "user" }));
        // procps_loadavg: o erro é ignorado e o que o fscanf conseguiu ler fica
        let (la, e) = match scan("/proc/loadavg", 3) {
            Ok((v, _, e)) => (v, e),
            Err(e) => ([0.0; 3], e),
        };
        ultimo_errno = e;
        s.push_str("load average: ");
        s.push_str(&cfmt("%.2f", la[0]));
        s.push_str(", ");
        s.push_str(&cfmt("%.2f", la[1]));
        s.push_str(", ");
        s.push_str(&cfmt("%.2f", la[2]));
    }
    // o buffer do C tem 100 bytes: se não coube, err("Cannot get system uptime")
    if s.len() >= UPTIME_LEN {
        die(&prog, "Cannot get system uptime", ultimo_errno);
    }
    let out = std::io::stdout();
    let mut w = out.lock();
    let _ = writeln!(w, "{}", s);
    drop(w);
    crate::close_stdout();
    0
}
