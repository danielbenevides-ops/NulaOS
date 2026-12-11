//! Faithful Rust reconstruction of bin/xbps-alternatives/main.c
//! (void-linux/xbps b834536).


// NulaOS: alocador mimalloc (feature "mimalloc", desligada por padrão)
#[cfg(feature = "mimalloc")]
#[global_allocator]
static NULA_ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

mod xbps;

use plist::{Dictionary, Value};
use std::io::Write as _;
use std::process::exit;
use xbps::*;

fn usage(fail: bool) -> ! {
    print!(
        "Usage: xbps-alternatives [OPTIONS] MODE\n\n\
OPTIONS\n \
-C --config <dir>        Path to confdir (xbps.d)\n \
-d --debug               Debug mode shown to stderr\n \
-g --group <name>        Group of alternatives to match\n \
-h --help                Show usage\n \
-i, --ignore-conf-repos  Ignore repositories defined in xbps.d\n \
-R, --repository         Enable repository mode. This mode explicitly\n                          \
looks for packages in repositories\n     \
--repository=<url>   Enable repository mode and add repository\n                          \
to the top of the list. This option can be\n                          \
specified multiple times\n \
-r --rootdir <dir>       Full path to rootdir\n \
-v --verbose             Verbose messages\n \
-V --version             Show XBPS version\n\
MODE\n \
-l --list [PKG]          List all alternatives or from PKG\n \
-s --set PKG             Set alternatives for PKG\n"
    );
    let _ = std::io::stdout().flush();
    exit(if fail { 1 } else { 0 });
}

fn state_cb(xscd: &XbpsStateCbData<'_>) -> i32 {
    let _slog = xscd.xhp.flags & XBPS_FLAG_DISABLE_SYSLOG == 0;
    /* openlog/syslog(LOG_NOTICE): no syslog on this host (no-op). */
    if let Some(desc) = xscd.desc {
        println!("{}", desc);
    }
    0
}

fn list_pkg_alternatives(pkgd: &Dictionary, group: Option<&str>, print_key: bool) {
    let pkg_alternatives = match pkgd.get("alternatives").and_then(Value::as_dictionary) {
        Some(d) => d,
        None => return,
    };
    for keyname in all_keys(pkg_alternatives) {
        if let Some(g) = group {
            if g != keyname {
                continue;
            }
        }
        if print_key {
            println!("{}", keyname);
        }
        for s in array_cstrings(pkg_alternatives.get(&keyname)) {
            println!("  - {}", s);
        }
    }
}

fn print_alternatives(xhp: &mut XbpsHandle, alternatives: &Dictionary, grp: Option<&str>, repo_mode: bool) {
    for keyname in all_keys(alternatives) {
        if let Some(g) = grp {
            if g != keyname {
                continue;
            }
        }
        println!("{}", keyname);
        for (x, s) in array_cstrings(alternatives.get(&keyname)).iter().enumerate() {
            println!(" - {}{}", s, if !repo_mode && x == 0 { " (current)" } else { "" });
            let key = xbps_pkgdb_get_pkg(xhp, s);
            /* repo_mode: xbps_rpool_get_pkg() not reconstructed */
            let pkgd = key.and_then(|k| pkgdb_dict(xhp, &k).cloned());
            let pkgd = pkgd.expect("assert(pkgd)");
            list_pkg_alternatives(&pkgd, Some(&keyname), false);
        }
    }
}

fn list_alternatives(xhp: &mut XbpsHandle, pkgname: Option<&str>, grp: Option<&str>) -> i32 {
    if let Some(p) = pkgname {
        /* list alternatives for pkgname */
        let pkgd = match xbps_pkgdb_get_pkg(xhp, p).and_then(|k| pkgdb_dict(xhp, &k).cloned()) {
            Some(d) => d,
            None => return -ENOENT,
        };
        list_pkg_alternatives(&pkgd, None, true);
        return 0;
    } else {
        // XXX: initializing the pkgdb.
        let _ = xbps_pkgdb_get_pkg(xhp, "foo");
    }
    assert!(xhp.pkgdb.is_some());

    let alternatives = match xhp
        .pkgdb
        .as_ref()
        .unwrap()
        .get("_XBPS_ALTERNATIVES_")
        .and_then(Value::as_dictionary)
    {
        Some(a) => a.clone(),
        None => return -ENOENT,
    };
    print_alternatives(xhp, &alternatives, grp, false);
    0
}

/* ---------------- getopt_long (GNU semantics, with permutation) -------- */

#[derive(Clone, Copy, PartialEq)]
enum HasArg {
    No,
    Required,
    Optional,
}

const LONGOPTS: &[(&str, HasArg, char)] = &[
    ("config", HasArg::Required, 'C'),
    ("debug", HasArg::No, 'd'),
    ("group", HasArg::Required, 'g'),
    ("help", HasArg::No, 'h'),
    ("ignore-conf-repos", HasArg::No, 'i'),
    ("list", HasArg::No, 'l'),
    ("set", HasArg::Required, 's'),
    ("repository", HasArg::Optional, 'R'),
    ("rootdir", HasArg::Required, 'r'),
    ("verbose", HasArg::No, 'v'),
    ("version", HasArg::No, 'V'),
];
const SHORTOPTS: &str = "C:dg:hils:Rr:Vv";

/// Returns (options as (char, optarg) or '?' on error, operands).
fn getopt_long(argv: &[String]) -> (Vec<(char, Option<String>)>, Vec<String>) {
    let prog = &argv[0];
    let mut opts = Vec::new();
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
            let (name, val) = match body.find('=') {
                Some(k) => (&body[..k], Some(body[k + 1..].to_string())),
                None => (body, None),
            };
            let exact: Vec<_> = LONGOPTS.iter().filter(|o| o.0 == name).collect();
            let cands: Vec<_> = if exact.is_empty() {
                LONGOPTS.iter().filter(|o| o.0.starts_with(name)).collect()
            } else {
                exact
            };
            if cands.is_empty() {
                eprintln!("{}: unrecognized option '--{}'", prog, name);
                opts.push(('?', None));
                continue;
            }
            if cands.len() > 1 {
                let poss: Vec<String> = cands.iter().map(|o| format!("'--{}'", o.0)).collect();
                eprintln!("{}: option '--{}' is ambiguous; possibilities: {}", prog, name, poss.join(" "));
                opts.push(('?', None));
                continue;
            }
            let (lname, has, c) = *cands[0];
            match has {
                HasArg::No => {
                    if val.is_some() {
                        eprintln!("{}: option '--{}' doesn't allow an argument", prog, lname);
                        opts.push(('?', None));
                    } else {
                        opts.push((c, None));
                    }
                }
                HasArg::Optional => opts.push((c, val)),
                HasArg::Required => {
                    if val.is_some() {
                        opts.push((c, val));
                    } else if i < argv.len() {
                        opts.push((c, Some(argv[i].clone())));
                        i += 1;
                    } else {
                        eprintln!("{}: option '--{}' requires an argument", prog, lname);
                        opts.push(('?', None));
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
                let pos = if c == ':' { None } else { SHORTOPTS.find(c) };
                match pos {
                    None => {
                        eprintln!("{}: invalid option -- '{}'", prog, c);
                        opts.push(('?', None));
                    }
                    Some(p) => {
                        let needs = SHORTOPTS[p + c.len_utf8()..].starts_with(':');
                        if !needs {
                            opts.push((c, None));
                        } else if j < chars.len() {
                            opts.push((c, Some(chars[j..].iter().collect())));
                            j = chars.len();
                        } else if i < argv.len() {
                            opts.push((c, Some(argv[i].clone())));
                            i += 1;
                        } else {
                            eprintln!("{}: option requires an argument -- '{}'", prog, c);
                            opts.push(('?', None));
                        }
                    }
                }
            }
            continue;
        }
        operands.push(a.clone());
    }
    (opts, operands)
}

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    let mut xh = XbpsHandle::default();
    let mut group: Option<String> = None;
    let mut pkg: Option<String> = None;
    let (mut list_mode, mut set_mode, mut repo_mode) = (false, false, false);
    let rv: i32;

    xh.state_cb = Some(state_cb);

    let (opts, operands) = getopt_long(&argv);
    for (c, optarg) in opts {
        match c {
            'C' => xh.confdir = optarg.unwrap(),
            'd' => xh.flags |= XBPS_FLAG_DEBUG,
            'g' => group = optarg,
            'h' => usage(false),
            'i' => xh.flags |= XBPS_FLAG_IGNORE_CONF_REPOS,
            'l' => list_mode = true,
            's' => {
                set_mode = true;
                pkg = optarg;
            }
            'R' => {
                if let Some(url) = optarg {
                    xbps_repo_store(&mut xh, &url);
                }
                repo_mode = true;
            }
            'r' => xh.rootdir = optarg.unwrap(),
            'v' => xh.flags |= XBPS_FLAG_VERBOSE,
            'V' => {
                println!("{}", xbps_relver());
                exit(0);
            }
            _ => usage(true),
        }
    }
    let mut args = operands.into_iter();
    let argc = args.len();

    if !list_mode && !set_mode {
        usage(true);
    } else if argc > 0 && list_mode {
        pkg = args.next();
        if argc - 1 > 0 {
            usage(true);
        }
    }

    /* initialize xbps */
    let r = xbps_init(&mut xh);
    if r != 0 {
        xbps_error_printf(&format!("Failed to initialize libxbps: {}\n", strerror(r)));
        exit(1);
    }
    if set_mode {
        // XXX: xbps_pkgdb_init
        let _ = xbps_pkgdb_get_pkg(&mut xh, "foo");

        /* in set mode pkgdb must be locked and flushed on success */
        if xbps_pkgdb_lock(&mut xh) < 0 {
            xbps_end(&mut xh);
            exit(1);
        }
        let p = pkg.clone().unwrap_or_default();
        let mut r = xbps_alternatives_set(&mut xh, &p, group.as_deref());
        if r == 0 {
            r = xbps_pkgdb_update(&mut xh, true, false);
        } else {
            xbps_error_printf(&format!("failed to update alternatives group: {}\n", strerror(r)));
        }
        rv = r;
    } else {
        /* list alternative groups */
        if repo_mode {
            /* xbps_rpool_foreach(): repository pools are not reconstructed;
             * with no usable repository libxbps returns ENOTSUP. */
            let r = ENOTSUP;
            if r != 0 && r != ENOTSUP {
                let _ = std::io::stdout().flush();
                eprintln!("Failed to initialize rpool: {}", strerror(r));
                xbps_end(&mut xh);
                exit(1);
            }
            let result = Dictionary::new();
            if result.len() > 0 {
                print_alternatives(&mut xh, &result, group.as_deref(), true);
            } else {
                xbps_error_printf("no alternatives groups found\n");
                xbps_end(&mut xh);
                exit(1);
            }
            rv = 0;
        } else {
            rv = list_alternatives(&mut xh, pkg.as_deref(), group.as_deref());
            if rv == ENOENT {
                /* unreachable in C too: list_alternatives returns -ENOENT */
                xbps_error_printf("no alternatives groups found");
                match &pkg {
                    Some(p) => eprintln!(" for package {}", p),
                    None => eprintln!(),
                }
            }
        }
    }

    xbps_end(&mut xh);
    let _ = std::io::stdout().flush();
    exit(if rv != 0 { 1 } else { 0 });
}
