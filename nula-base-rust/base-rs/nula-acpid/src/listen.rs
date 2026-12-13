//! acpi_listen: mostra os eventos que o acpid repassa pelo socket.
// Saída sem panic: o C ignora erro de escrita (stdout/stderr cheio ou fechado); o print! da std
// daria panic, que no perfil enxuto (panic=immediate-abort) vira SIGILL.
macro_rules! print { ($($t:tt)*) => {{ use std::io::Write as _; let _ = write!(std::io::stdout(), $($t)*); }} }
macro_rules! println { ($($t:tt)*) => {{ use std::io::Write as _; let _ = writeln!(std::io::stdout(), $($t)*); }} }
macro_rules! eprint { ($($t:tt)*) => {{ use std::io::Write as _; let _ = write!(std::io::stderr(), $($t)*); }} }
macro_rules! eprintln { ($($t:tt)*) => {{ use std::io::Write as _; let _ = writeln!(std::io::stderr(), $($t)*); }} }
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

const OPTS: &[(char, &str, &str, bool)] = &[
    ('c', "count", "Set the maximum number of events.", true),
    ('s', "socketfile", "Use the specified socket file.", true),
    ('t', "time", "Listen for the specified time (in seconds).", true),
    ('v', "version", "Print version information.", false),
    ('h', "help", "Print this message.", false),
];

fn usage(code: i32) -> ! {
    let mut o = String::from("Usage: acpi_listen [OPTIONS]\n");
    for (c, l, h, _) in OPTS {
        o += &format!("{:<20}{}\n", format!("  -{}, --{}", c, l), h);
    }
    if code == 0 { print!("{}", o) } else { eprint!("{}", o) }
    std::process::exit(code);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let prog = args.first().map(|a| a.rsplit('/').next().unwrap_or(a).to_string()).unwrap_or_else(|| "acpi_listen".into());
    let mut count: Option<u64> = None;
    let mut sock = String::from("/var/run/acpid.socket");
    let mut time: Option<u64> = None;
    let mut i = 1;
    while i < args.len() {
        let a = args[i].clone();
        i += 1;
        let (c, inline): (char, Option<String>) = if let Some(l) = a.strip_prefix("--") {
            let (k, v) = match l.split_once('=') { Some((k, v)) => (k, Some(v.to_string())), None => (l, None) };
            match OPTS.iter().find(|o| o.1 == k).or_else(|| { let m: Vec<_> = OPTS.iter().filter(|o| o.1.starts_with(k)).collect(); if m.len() == 1 { Some(m[0]) } else { None } }) {
                Some(o) => (o.0, v),
                None => { eprintln!("{}: unrecognized option '--{}'", prog, k); usage(1) }
            }
        } else if a.len() >= 2 && a.starts_with('-') {
            let r = &a[2..];
            (a.chars().nth(1).unwrap(), if r.is_empty() { None } else { Some(r.to_string()) })
        } else { usage(1) };
        let needs = OPTS.iter().find(|o| o.0 == c).map(|o| o.3);
        let v = match needs {
            None => { eprintln!("{}: invalid option -- '{}'", prog, c); usage(1) }
            Some(true) => inline.or_else(|| { i += 1; args.get(i - 1).cloned() }).unwrap_or_else(|| { eprintln!("{}: option requires an argument -- '{}'", prog, c); usage(1) }),
            Some(false) => String::new(),
        };
        match c {
            'c' => count = Some(v.parse().unwrap_or(0)),
            's' => sock = v,
            't' => time = Some(v.parse().unwrap_or(0)),
            'v' => { println!("acpid-2.0.34"); std::process::exit(0) }
            'h' => usage(0),
            _ => {}
        }
    }
    let s = match UnixStream::connect(&sock) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{}: can't open socket {}: {}", prog, sock, e.to_string().split(" (os error").next().unwrap_or(""));
            std::process::exit(1);
        }
    };
    let end = time.filter(|&t| t > 0).map(|t| Instant::now() + Duration::from_secs(t));
    let mut r = BufReader::new(s.try_clone().unwrap());
    let out = std::io::stdout();
    let mut n = 0u64;
    loop {
        if let Some(e) = end {
            let left = e.saturating_duration_since(Instant::now());
            if left.is_zero() { break; }
            let _ = s.set_read_timeout(Some(left));
        }
        let mut line = String::new();
        match r.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                let mut o = out.lock();
                let _ = o.write_all(line.as_bytes());
                let _ = o.flush();
                n += 1;
                if count.map(|c| c > 0 && n >= c).unwrap_or(false) { break; }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => break,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => { eprintln!("ERR: read(): {}", e); std::process::exit(1) }
        }
    }
}
