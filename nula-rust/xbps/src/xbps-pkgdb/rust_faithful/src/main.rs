//! main.c — xbps-pkgdb: XBPS package database management utility.
//! Faithful pure-Rust reconstruction of void-linux/xbps b834536 bin/xbps-pkgdb.


// NulaOS: alocador mimalloc (feature "mimalloc", desligada por padrão)
#[cfg(feature = "mimalloc")]
#[global_allocator]
static NULA_ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

mod check;
mod check_pkg_alternatives;
mod check_pkg_files;
mod check_pkg_rundeps;
mod check_pkg_symlinks;
mod check_pkg_unneeded;
#[macro_use]
mod xbps;

use check::*;
use plist::Value;
use std::process::exit;
use xbps::*;

const PROGNAME: &str = "xbps-pkgdb";

fn usage(status: i32) -> ! {
    print!(
        "Usage: xbps-pkgdb [OPTIONS] [PKGNAME...]\n\n\
OPTIONS\n \
-a, --all                               Process all packages\n \
--checks <files,dependencies,alternatives,pkgdb>\n                                         \
Choose checks to run\n \
-C, --config <dir>                      Path to confdir (xbps.d)\n \
-d, --debug                             Debug mode shown to stderr\n \
-h, --help                              Show usage\n \
-m, --mode <auto|manual|hold|unhold|repolock|repounlock>\n                                         \
Change PKGNAME to this mode\n \
-r, --rootdir <dir>                     Full path to rootdir\n \
-u, --update                            Update pkgdb to the latest format\n \
-v, --verbose                           Verbose messages\n \
-V, --version                           Show XBPS version\n"
    );
    use std::io::Write;
    let _ = std::io::stdout().flush();
    exit(status);
}

fn change_pkg_mode(xhp: &mut Handle, pkgname: &str, mode: &str) -> i32 {
    let Some(key) = xhp.pkgdb_get_pkg(pkgname) else { return xhp.errno };
    let pkgd = xhp.pkgd_mut(&key).unwrap();
    match mode {
        "auto" => {
            pkgd.insert("automatic-install".into(), Value::Boolean(true));
        }
        "manual" => {
            pkgd.insert("automatic-install".into(), Value::Boolean(false));
        }
        "hold" => {
            pkgd.insert("hold".into(), Value::Boolean(true));
        }
        "unhold" => {
            pkgd.remove("hold");
        }
        "repolock" => {
            pkgd.insert("repolock".into(), Value::Boolean(true));
        }
        "repounlock" => {
            pkgd.remove("repolock");
        }
        _ => {
            xbps_error_printf!("unknown mode: '{}'\n", mode);
            usage(1);
        }
    }
    0
}

fn parse_checks(s: &str) -> u32 {
    let mut checks = 0;
    for p in s.split(',') {
        // trim spaces (strtok_r skips empty tokens)
        let p = p.trim_matches(' ');
        if p.is_empty() {
            continue;
        }
        match p {
            "files" => checks |= CHECK_FILES,
            "dependencies" => checks |= CHECK_DEPENDENCIES,
            "alternatives" => checks |= CHECK_ALTERNATIVES,
            "pkgdb" => checks |= CHECK_PKGDB,
            _ => {
                xbps_error_printf!("unknown check: '{}'\n", p);
                usage(1);
            }
        }
    }
    if checks == 0 {
        xbps_error_printf!("no checks to run\n");
        usage(1);
    }
    checks
}

/// Minimal GNU getopt_long(3) emulation (argument permutation, "--",
/// clustered short options, long-option unique-prefix matching).
enum Opt {
    Short(char, Option<String>),
    Checks(String),
    Bad,
}

fn getopt_long(args: &[String]) -> (Vec<Opt>, Vec<String>) {
    const SHORT: &str = "aC:dhm:r:uVv";
    // (name, has_arg, val) ; val '\0' == --checks
    const LONG: &[(&str, bool, char)] = &[
        ("all", false, 'a'),
        ("config", true, 'C'),
        ("debug", false, 'd'),
        ("help", false, 'h'),
        ("mode", true, 'm'),
        ("rootdir", true, 'r'),
        ("update", false, 'u'),
        ("verbose", false, 'v'),
        ("version", false, 'V'),
        ("checks", true, '\0'),
    ];
    let mut opts = Vec::new();
    let mut operands = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        i += 1;
        if a == "--" {
            operands.extend(args[i..].iter().cloned());
            break;
        }
        if let Some(body) = a.strip_prefix("--") {
            let (name, val) = match body.split_once('=') {
                Some((n, v)) => (n, Some(v.to_string())),
                None => (body, None),
            };
            let exact: Vec<_> = LONG.iter().filter(|l| l.0 == name).collect();
            let cands: Vec<_> = if !exact.is_empty() { exact } else { LONG.iter().filter(|l| l.0.starts_with(name)).collect() };
            if cands.is_empty() {
                eprintln!("{}: unrecognized option '--{}'", PROGNAME, name);
                opts.push(Opt::Bad);
                continue;
            }
            if cands.len() > 1 {
                let poss: Vec<String> = cands.iter().map(|c| format!("'--{}'", c.0)).collect();
                eprintln!("{}: option '--{}' is ambiguous; possibilities: {}", PROGNAME, name, poss.join(" "));
                opts.push(Opt::Bad);
                continue;
            }
            let (lname, has_arg, v) = *cands[0];
            let arg = if has_arg {
                match val {
                    Some(v) => Some(v),
                    None if i < args.len() => {
                        i += 1;
                        Some(args[i - 1].clone())
                    }
                    None => {
                        eprintln!("{}: option '--{}' requires an argument", PROGNAME, lname);
                        opts.push(Opt::Bad);
                        continue;
                    }
                }
            } else {
                if val.is_some() {
                    eprintln!("{}: option '--{}' doesn't allow an argument", PROGNAME, lname);
                    opts.push(Opt::Bad);
                    continue;
                }
                None
            };
            if v == '\0' {
                opts.push(Opt::Checks(arg.unwrap()));
            } else {
                opts.push(Opt::Short(v, arg));
            }
            continue;
        }
        if a.len() > 1 && a.starts_with('-') {
            let chars: Vec<char> = a[1..].chars().collect();
            let mut j = 0;
            while j < chars.len() {
                let c = chars[j];
                j += 1;
                let Some(pos) = SHORT.find(c).filter(|_| c != ':') else {
                    eprintln!("{}: invalid option -- '{}'", PROGNAME, c);
                    opts.push(Opt::Bad);
                    continue;
                };
                let needs = SHORT[pos + 1..].starts_with(':');
                if needs {
                    let rest: String = chars[j..].iter().collect();
                    if !rest.is_empty() {
                        opts.push(Opt::Short(c, Some(rest)));
                    } else if i < args.len() {
                        opts.push(Opt::Short(c, Some(args[i].clone())));
                        i += 1;
                    } else {
                        eprintln!("{}: option requires an argument -- '{}'", PROGNAME, c);
                        opts.push(Opt::Bad);
                    }
                    break;
                }
                opts.push(Opt::Short(c, None));
            }
            continue;
        }
        operands.push(a.clone());
    }
    (opts, operands)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut confdir: Option<String> = None;
    let mut rootdir: Option<String> = None;
    let mut instmode: Option<String> = None;
    let mut flags = 0u32;
    /* we want all checks to run if no checks are specified */
    let mut checks: u32 = !0;
    let mut update_format = false;
    let mut all = false;
    let mut rv: i32 = 0;

    // getopt_long processes options in order; errors exit at first bad one.
    let (opts, operands) = getopt_long(&args);
    for o in opts {
        match o {
            Opt::Short('a', _) => all = true,
            Opt::Short('C', a) => confdir = a,
            Opt::Short('d', _) => flags |= XBPS_FLAG_DEBUG,
            Opt::Short('h', _) => usage(0),
            Opt::Short('m', a) => instmode = a,
            Opt::Short('r', a) => rootdir = a,
            Opt::Short('u', _) => update_format = true,
            Opt::Short('v', _) => flags |= XBPS_FLAG_VERBOSE,
            Opt::Short('V', _) => {
                println!("{}", XBPS_RELVER);
                exit(0);
            }
            Opt::Checks(s) => checks = parse_checks(&s),
            _ => usage(1),
        }
    }
    if !update_format && !all && operands.is_empty() {
        usage(1);
    }

    let mut xh = Handle::new();
    if let Some(r) = rootdir {
        xh.rootdir = r;
    }
    if let Some(c) = confdir {
        xh.confdir = c;
    }
    xh.flags = flags;

    let r = xh.init();
    if r != 0 {
        xbps_error_printf!("Failed to initialize libxbps: {}\n", strerror(r));
        exit(1);
    }

    if xh.pkgdb_lock() < 0 {
        xh.end();
        exit(1);
    }

    if update_format {
        /* nothing to do; xbps_pkgdb_lock() runs the conversion for us */
    } else if let Some(mode) = instmode.as_deref() {
        if operands.is_empty() {
            xbps_error_printf!("xbps-pkgdb: missing PKGNAME argument\n");
            xh.end();
            exit(1);
        }
        for p in &operands {
            rv = change_pkg_mode(&mut xh, p, mode);
            if rv != 0 {
                xbps_error_printf!("xbps-pkgdb: failed to change to {} mode to {}: {}\n", mode, p, strerror(rv));
                xh.end();
                exit(1);
            }
        }
    } else if all {
        rv = check_all(&mut xh, checks);
    } else {
        for p in &operands {
            rv = check_pkg(&mut xh, None, p, checks);
            if rv != 0 {
                eprintln!("Failed to check `{}'", p);
            }
        }
    }

    // out:
    if rv == 0 {
        xh.pkgdb_update(true, false);
    }
    xh.end();
    exit(if rv != 0 { 1 } else { 0 });
}
