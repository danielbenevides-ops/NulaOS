//! xbps-reconfigure — faithful pure-Rust port of bin/xbps-reconfigure/main.c
//! (void-linux/xbps b834536).


// NulaOS: alocador mimalloc (feature "mimalloc", desligada por padrão)
#[cfg(feature = "mimalloc")]
#[global_allocator]
static NULA_ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

mod configure;
mod pkgdb;
mod script;
mod util;

use configure::*;
use pkgdb::*;
use std::process::exit;
use util::*;

const XBPS_RELVER: &str = "XBPS: 0.60.5 API: 20250629 GIT: b834536";

fn usage(fail: bool) -> ! {
    print!(
        "Usage: xbps-reconfigure [OPTIONS] [PKGNAME...]\n\n\
OPTIONS\n \
-a, --all            Process all packages\n \
-C, --config <dir>   Path to confdir (xbps.d)\n \
-d, --debug          Debug mode shown to stderr\n \
-f, --force          Force reconfiguration\n     \
--fulldeptree    Full dependency tree for -x/--deps\n \
-h, --help           Show usage\n \
-i, --ignore PKG     Ignore PKG with -a/--all\n \
-r, --rootdir <dir>  Full path to rootdir\n \
-x, --deps           Also process dependencies for each package\n \
-v, --verbose        Verbose messages\n \
-V, --version        Show XBPS version\n"
    );
    exit(if fail { 1 } else { 0 });
}

/// syslog(3) to /dev/log, facility LOG_USER (Unix only; no-op elsewhere).
fn syslog(prio: u8, msg: &str) {
    #[cfg(unix)]
    {
        use std::os::unix::net::UnixDatagram;
        if let Ok(s) = UnixDatagram::unbound() {
            let line = format!("<{}>xbps-reconfigure: {}", 8 + prio as u32, msg);
            let _ = s.send_to(line.as_bytes(), "/dev/log");
        }
    }
    #[cfg(not(unix))]
    let _ = (prio, msg);
}
const LOG_ERR: u8 = 3;
const LOG_NOTICE: u8 = 5;

fn state_cb(xhp: &Handle, xscd: &CbData) {
    let slog = xhp.flags & XBPS_FLAG_DISABLE_SYSLOG == 0;
    match xscd.state {
        CbState::Configure => {
            println!("{}: configuring ...", xscd.arg);
            if slog {
                syslog(LOG_NOTICE, &format!("{}: configuring ...", xscd.arg));
            }
        }
        CbState::ConfigureDone => {
            println!("{}: configured successfully.", xscd.arg);
            if slog {
                syslog(LOG_NOTICE, &format!("{}: configured successfully.", xscd.arg));
            }
        }
        CbState::ConfigureFail => {
            let desc = xscd.desc.as_deref().unwrap_or("(null)");
            error_printf(&format!("{}\n", desc));
            if slog {
                syslog(LOG_ERR, desc);
            }
        }
    }
}

// ------------------------------------------------------------ getopt_long

#[derive(Clone, Copy, PartialEq)]
enum Has {
    No,
    Req,
}

const LONGOPTS: &[(&str, Has, char)] = &[
    ("all", Has::No, 'a'),
    ("config", Has::Req, 'C'),
    ("debug", Has::No, 'd'),
    ("force", Has::No, 'f'),
    ("help", Has::No, 'h'),
    ("ignore", Has::Req, 'i'),
    ("rootdir", Has::Req, 'r'),
    ("deps", Has::No, 'x'),
    ("verbose", Has::No, 'v'),
    ("version", Has::No, 'V'),
    ("fulldeptree", Has::No, '\u{1}'),
];
const SHORTOPTS: &str = "aC:dfhi:r:xVv";

/// GNU getopt_long with argument permutation. Yields (opt, optarg) in order;
/// '?' on error (diagnostic already printed). Non-options are collected.
fn getopt_long(argv: &[String], mut handle: impl FnMut(char, Option<String>)) -> Vec<String> {
    let prog = &argv[0];
    let mut operands = Vec::new();
    let mut i = 1;
    while i < argv.len() {
        let a = &argv[i];
        i += 1;
        if a == "--" {
            operands.extend(argv[i..].iter().cloned());
            break;
        }
        if let Some(body) = a.strip_prefix("--") {
            let (name, val) = match body.split_once('=') {
                Some((n, v)) => (n, Some(v.to_string())),
                None => (body, None),
            };
            let exact = LONGOPTS.iter().find(|o| o.0 == name);
            let cands: Vec<_> = LONGOPTS.iter().filter(|o| o.0.starts_with(name)).collect();
            let opt = match exact {
                Some(o) => o,
                None if cands.len() == 1 => cands[0],
                None if cands.len() > 1 => {
                    let poss: Vec<String> = cands.iter().map(|o| format!("'--{}'", o.0)).collect();
                    eprintln!("{}: option '--{}' is ambiguous; possibilities: {}", prog, name, poss.join(" "));
                    handle('?', None);
                    continue;
                }
                None => {
                    eprintln!("{}: unrecognized option '--{}'", prog, name);
                    handle('?', None);
                    continue;
                }
            };
            match opt.1 {
                Has::No => {
                    if val.is_some() {
                        eprintln!("{}: option '--{}' doesn't allow an argument", prog, opt.0);
                        handle('?', None);
                    } else {
                        handle(opt.2, None);
                    }
                }
                Has::Req => {
                    let v = match val {
                        Some(v) => Some(v),
                        None if i < argv.len() => {
                            i += 1;
                            Some(argv[i - 1].clone())
                        }
                        None => None,
                    };
                    match v {
                        Some(v) => handle(opt.2, Some(v)),
                        None => {
                            eprintln!("{}: option '--{}' requires an argument", prog, opt.0);
                            handle('?', None);
                        }
                    }
                }
            }
            continue;
        }
        if a.len() > 1 && a.starts_with('-') {
            let chars: Vec<char> = a[1..].chars().collect();
            let mut j = 0;
            while j < chars.len() {
                let c = chars[j];
                j += 1;
                let pos = SHORTOPTS.find(c).filter(|_| c != ':');
                let Some(pos) = pos else {
                    eprintln!("{}: invalid option -- '{}'", prog, c);
                    handle('?', None);
                    continue;
                };
                if SHORTOPTS[pos + c.len_utf8()..].starts_with(':') {
                    let rest: String = chars[j..].iter().collect();
                    if !rest.is_empty() {
                        handle(c, Some(rest));
                    } else if i < argv.len() {
                        i += 1;
                        handle(c, Some(argv[i - 1].clone()));
                    } else {
                        eprintln!("{}: option requires an argument -- '{}'", prog, c);
                        handle('?', None);
                    }
                    break;
                }
                handle(c, None);
            }
            continue;
        }
        operands.push(a.clone());
    }
    operands
}

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    let mut confdir: Option<String> = None;
    let mut rootdir: Option<String> = None;
    let mut flags = 0i32;
    let (mut all, mut rdeps, mut fulldeptree) = (false, false, false);
    let mut ignpkgs: Vec<String> = Vec::new();

    let operands = getopt_long(&argv, |c, optarg| match c {
        'a' => all = true,
        'C' => confdir = optarg,
        'd' => flags |= XBPS_FLAG_DEBUG,
        'f' => flags |= XBPS_FLAG_FORCE_CONFIGURE,
        'h' => usage(false),
        'i' => ignpkgs.push(optarg.unwrap()),
        'r' => rootdir = optarg,
        'x' => rdeps = true,
        'v' => flags |= XBPS_FLAG_VERBOSE,
        'V' => {
            println!("{}", XBPS_RELVER);
            exit(0);
        }
        '\u{1}' => fulldeptree = true,
        _ => usage(true),
    });
    if !all && operands.is_empty() {
        usage(true);
    }

    let mut xh = Handle::new();
    xh.state_cb = Some(state_cb);
    if let Some(r) = rootdir {
        xh.rootdir = r;
    }
    if let Some(c) = confdir {
        xh.confdir = c;
    }
    xh.flags = flags;

    let rv = xh.init();
    if rv != 0 {
        error_printf(&format!("Failed to initialize libxbps: {}\n", strerror(rv)));
        exit(1);
    }

    // Reconstruction safety guard: never touch the real host from a
    // non-Unix build (there "/" would be the current drive root).
    if !cfg!(unix) && xh.rootdir == "/" {
        error_printf("refusing to operate on host rootdir `/' on a non-Unix host; use -r <dir>\n");
        exit(1);
    }

    if xh.pkgdb_lock() < 0 {
        xh.end();
        exit(1);
    }

    let mut rv = 0;
    if all {
        rv = configure_packages(&mut xh, &ignpkgs);
    } else {
        let mut deps: Option<Vec<String>> = None;
        for pkg in &operands {
            if rdeps {
                match find_pkg_deps(&mut xh, pkg, fulldeptree) {
                    Ok(d) => {
                        deps = d;
                        rv = 0;
                    }
                    Err(e) => {
                        rv = e;
                        error_printf(&format!(
                            "failed to collect dependencies for `{}': {}\n",
                            pkg,
                            strerror(rv)
                        ));
                    }
                }
                for pkgdep in deps.clone().unwrap_or_default() {
                    let name = if fulldeptree { pkg_name(&pkgdep) } else { pkgpattern_name(&pkgdep) };
                    let Some(pkgname) = name else {
                        error_printf(&format!("unable to get package name for dependency `{}'\n", pkgdep));
                        exit(1);
                    };
                    rv = configure_pkg(&mut xh, &pkgname, true, false);
                    if rv != 0 {
                        error_printf(&format!("failed to reconfigure `{}': {}\n", pkgname, strerror(rv)));
                    }
                }
            }
            rv = configure_pkg(&mut xh, pkg, true, false);
            if rv != 0 {
                error_printf(&format!("failed to reconfigure `{}': {}\n", pkg, strerror(rv)));
            }
        }
    }
    if rv == 0 {
        xh.pkgdb_update(true, false);
    }
    xh.end();
    exit(if rv != 0 { 1 } else { 0 });
}
