//! Faithful pure-Rust reconstruction of bin/xbps-remove/main.c
//! (plus exec_transaction() & helpers from bin/xbps-install/{transaction,util,question}.c)


// NulaOS: alocador mimalloc (feature "mimalloc", desligada por padrão)
#[cfg(feature = "mimalloc")]
#[global_allocator]
static NULA_ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

mod clean_cache;
mod xbps_impl;

use std::io::{IsTerminal, Read, Write};
use std::process::exit;
use xbps_impl::*;

fn usage(fail: bool) -> ! {
    print!(
        "Usage: xbps-remove [OPTIONS] [PKGNAME...]\n\n\
OPTIONS\n \
-C, --config <dir>        Path to confdir (xbps.d)\n \
-c, --cachedir <dir>      Path to cachedir\n \
-d, --debug               Debug mode shown to stderr\n \
-F, --force-revdeps       Force package removal even with revdeps or\n                           \
unresolved shared libraries\n \
-f, --force               Force package files removal\n \
-h, --help                Show usage\n \
-n, --dry-run             Dry-run mode\n \
-O, --clean-cache         Remove outdated packages from the cache\n                           \
If specified twice, also remove uninstalled packages\n \
-o, --remove-orphans      Remove package orphans\n \
-R, --recursive           Recursively remove dependencies\n \
-r, --rootdir <dir>       Full path to rootdir\n \
-v, --verbose             Verbose messages\n \
-y, --yes                 Assume yes to all questions\n \
-V, --version             Show XBPS version\n"
    );
    let _ = std::io::stdout().flush();
    exit(if fail { 1 } else { 0 });
}

/// state_cb_rm(). syslog(3) is not available: logging calls are no-ops.
fn state_cb_rm(x: &StateCbData) -> i32 {
    let desc = x.desc.unwrap_or("");
    match x.state {
        State::Remove => println!("Removing `{}' ...", x.arg.unwrap_or("")),
        State::RemoveFile | State::RemoveFileObsolete => {
            if x.flags & XBPS_FLAG_VERBOSE != 0 {
                println!("{}", desc);
            }
        }
        State::RemoveDone => println!("Removed `{}' successfully.", x.arg.unwrap_or("")),
        State::RemoveFail => error_printf(&format!("{}\n", desc)),
        State::RemoveFileFail | State::RemoveFileHashFail | State::RemoveFileObsoleteFail => {
            if x.err == ENOTEMPTY || x.err == EBUSY || x.err == ENOENT {
                return 0;
            }
            error_printf(&format!("{}\n", desc));
        }
        State::AltGroupAdded
        | State::AltGroupRemoved
        | State::AltGroupSwitched
        | State::AltGroupLinkAdded
        | State::AltGroupLinkRemoved => {
            if x.desc.is_some() {
                println!("{}", desc);
            }
        }
        _ => {}
    }
    let _ = std::io::stdout().flush();
    0
}

fn remove_pkg(xhp: &mut Handle, pkgname: &str, recursive: bool) -> i32 {
    let rv = xhp.transaction_remove_pkg(pkgname, recursive);
    if rv == EEXIST {
        return rv;
    } else if rv == ENOENT {
        println!("Package `{}' is not currently installed.", pkgname);
        return rv;
    } else if rv != 0 {
        error_printf(&format!(
            "Failed to queue `{}' for removing: {}\n",
            pkgname,
            strerror(rv)
        ));
        return rv;
    }
    0
}

// ---------------------------------------------------------------------------
// bin/xbps-install/util.c
// ---------------------------------------------------------------------------
fn get_maxcols() -> u32 {
    if !std::io::stdout().is_terminal() {
        return 0;
    }
    std::env::var("COLUMNS").ok().and_then(|c| c.parse().ok()).unwrap_or(80)
}

struct LineState {
    cols: u32,
    first: bool,
}

fn print_package_line(st: &mut LineState, s: Option<&str>, maxcols: u32, reset: bool) {
    if reset {
        st.cols = 0;
        st.first = false;
        return;
    }
    let s = s.unwrap_or("");
    st.cols += s.len() as u32 + 4;
    if st.cols <= maxcols {
        if !st.first {
            print!("  ");
            st.first = true;
        }
    } else {
        print!("\n  ");
        st.cols = s.len() as u32 + 4;
    }
    print!("{} ", s);
}

fn ttype2str(t: u8) -> &'static str {
    match t {
        XBPS_TRANS_INSTALL => "install",
        XBPS_TRANS_REINSTALL => "reinstall",
        XBPS_TRANS_UPDATE => "update",
        XBPS_TRANS_REMOVE => "remove",
        XBPS_TRANS_CONFIGURE => "configure",
        XBPS_TRANS_HOLD => "hold",
        XBPS_TRANS_DOWNLOAD => "download",
        _ => "unknown",
    }
}

fn print_trans_colmode(xhp: &mut Handle, cols: u32) -> bool {
    let pkgs = xhp.transd.as_ref().unwrap().packages.clone();
    let mut max = 0u32;
    for o in pkgs.iter() {
        if let Some(n) = dget_str(o, "pkgname") {
            let l = n.len() as u32;
            if max == 0 || l > max {
                max = l;
            }
        }
    }
    let mut pnamelen = max + 1;
    let hdrlen = pnamelen + 61;
    if cols <= hdrlen {
        return false;
    }
    print!("\nName ");
    if pnamelen < 5 {
        pnamelen = 5;
    }
    for _ in 5..pnamelen {
        print!(" ");
    }
    println!("Action    Version           New version            Download size");
    for obj in pkgs.iter() {
        let pkgver = dget_str(obj, "pkgver").unwrap_or("");
        let pkgname = dget_str(obj, "pkgname").unwrap_or("");
        let dlsize = dget_u64(obj, "filename-size");
        let dload = dget_bool(obj, "download");
        let replaced = dget_bool(obj, "replaced");
        let ttype = pkg_type(obj);
        let mut tract = ttype2str(ttype);
        if replaced {
            tract = "replaced";
        }
        if xhp.flags & XBPS_FLAG_DOWNLOAD_ONLY != 0 {
            tract = "download";
        }
        let ipkgd = if xhp.flags & XBPS_FLAG_DOWNLOAD_ONLY != 0 {
            None
        } else {
            xhp.pkgdb_get_pkg(pkgname)
        };
        let ipkgver = ipkgd.as_ref().and_then(|d| dget_str(d, "pkgver")).map(String::from);
        let mut iver: Option<String> = ipkgver.as_deref().and_then(pkg_version).map(String::from);
        let mut ver = pkg_version(pkgver).unwrap_or("").to_string();
        if let Some(iv) = &iver {
            if cmpver(iv, &ver) == 1 && ttype != XBPS_TRANS_HOLD {
                tract = "downgrade";
            }
        }
        print!("{}", pkgname);
        for _ in 0..(pnamelen.saturating_sub(pkgname.len() as u32)) {
            print!(" ");
        }
        print!("{} ", tract);
        for _ in tract.len()..9 {
            print!(" ");
        }
        if iver.is_none() {
            iver = Some("-".into());
        }
        let iv = iver.unwrap();
        print!("{} ", iv);
        for _ in iv.len()..17 {
            print!(" ");
        }
        if ttype == XBPS_TRANS_REMOVE {
            ver = "-".into();
        }
        let size = if dload { humanize_number(dlsize as i64) } else { "-".into() };
        print!("{} ", ver);
        for _ in ver.len()..22 {
            print!(" ");
        }
        print!("{} ", size);
        println!();
    }
    true
}

// ---------------------------------------------------------------------------
// bin/xbps-install/transaction.c
// ---------------------------------------------------------------------------
fn show_package_list(xhp: &mut Handle, ttype: u8, cols: u32) {
    let pkgs = xhp.transd.as_ref().unwrap().packages.clone();
    let mut st = LineState { cols: 0, first: false };
    for obj in pkgs.iter() {
        let pkgver = dget_str(obj, "pkgver").unwrap_or("");
        let pkgname = dget_str(obj, "pkgname").unwrap_or("");
        let dload = dget_bool(obj, "download");
        let mut tt;
        if ttype == XBPS_TRANS_DOWNLOAD && dload {
            tt = XBPS_TRANS_DOWNLOAD;
        } else {
            tt = pkg_type(obj);
            if ttype == XBPS_TRANS_INSTALL && tt == XBPS_TRANS_REINSTALL {
                tt = XBPS_TRANS_INSTALL;
            }
        }
        let mut buf: Option<String> = None;
        if tt == XBPS_TRANS_UPDATE {
            let ipkgd = xhp.pkgdb_get_pkg(pkgname).expect("assert(ipkgd)");
            let ipkgver = dget_str(&ipkgd, "pkgver").unwrap_or("").to_string();
            buf = Some(format!(
                "{} ({} -> {})",
                pkgname,
                pkg_version(&ipkgver).unwrap_or(""),
                pkg_version(pkgver).unwrap_or("")
            ));
        }
        if ttype == tt {
            print_package_line(&mut st, Some(buf.as_deref().unwrap_or(pkgver)), cols, false);
        }
    }
    print_package_line(&mut st, None, cols, true);
}

fn show_transaction_sizes(xhp: &mut Handle, cols: u32) -> i32 {
    let (dl, inst, up, cf, rm, hold) = {
        let t = xhp.transd.as_ref().unwrap();
        (
            t.total_download_pkgs,
            t.total_install_pkgs,
            t.total_update_pkgs,
            t.total_configure_pkgs,
            t.total_remove_pkgs,
            t.total_hold_pkgs,
        )
    };
    let pl = |n: u32| if n == 1 { "" } else { "s" };
    if !print_trans_colmode(xhp, cols) {
        let sections = [
            (dl, "will be downloaded", XBPS_TRANS_DOWNLOAD),
            (inst, "will be installed", XBPS_TRANS_INSTALL),
            (up, "will be updated", XBPS_TRANS_UPDATE),
            (cf, "will be configured", XBPS_TRANS_CONFIGURE),
            (rm, "will be removed", XBPS_TRANS_REMOVE),
            (hold, "are on hold", XBPS_TRANS_HOLD),
        ];
        for (n, what, t) in sections {
            if n != 0 {
                println!("{} package{} {}:", n, pl(n), what);
                show_package_list(xhp, t, cols);
                println!();
            }
        }
    }
    let t = xhp.transd.as_ref().unwrap();
    let (dlsize, instsize, rmsize, free) = (
        t.total_download_size,
        t.total_installed_size,
        t.total_removed_size,
        t.disk_free_size,
    );
    if dlsize != 0 || instsize != 0 || rmsize != 0 || free != 0 {
        println!();
    }
    if dlsize != 0 {
        println!("Size to download:             {:>6}", humanize_number(dlsize as i64));
    }
    if instsize != 0 {
        println!("Size required on disk:        {:>6}", humanize_number(instsize as i64));
    }
    if rmsize != 0 {
        println!("Size freed on disk:           {:>6}", humanize_number(rmsize as i64));
    }
    if free != 0 {
        println!("Space available on disk:      {:>6}", humanize_number(free as i64));
    }
    println!();
    0
}

fn show_transaction_messages(xhp: &mut Handle) -> i32 {
    let pkgs = xhp.transd.as_ref().unwrap().packages.clone();
    for obj in pkgs.iter() {
        let ttype = pkg_type(obj);
        let key = match ttype {
            XBPS_TRANS_REMOVE => "remove-msg",
            XBPS_TRANS_UPDATE | XBPS_TRANS_INSTALL => "install-msg",
            _ => continue,
        };
        let Some(msg) = obj.get(key).and_then(|v| v.as_data()) else { continue };
        if msg.is_empty() {
            continue;
        }
        let pkgname = dget_str(obj, "pkgname").unwrap_or("?");
        println!("[*] {} {} message:", pkgname, ttype2str(ttype));
        let _ = std::io::stdout().write_all(msg);
        print!("\n\n");
    }
    0
}

fn show_dry_run_actions(xhp: &Handle) {
    for obj in xhp.transd.as_ref().unwrap().packages.iter() {
        println!(
            "{} {} {} {} {} {}",
            dget_str(obj, "pkgver").unwrap_or("(null)"),
            ttype2str(pkg_type(obj)),
            dget_str(obj, "architecture").unwrap_or("-"),
            dget_str(obj, "repository").unwrap_or("-"),
            dget_u64(obj, "installed_size"),
            dget_u64(obj, "filename-size")
        );
    }
}

/// bin/xbps-install/question.c: yesno()
fn yesno(q: &str) -> bool {
    eprint!("{} [Y/n] ", q);
    let _ = std::io::stderr().flush();
    let mut stdin = std::io::stdin().lock();
    let mut b = [0u8; 1];
    let mut first: Option<u8> = None;
    loop {
        match stdin.read(&mut b) {
            Ok(1) => {
                if first.is_none() {
                    first = Some(b[0]);
                }
                if b[0] == b'\n' {
                    break;
                }
            }
            _ => break,
        }
    }
    match first {
        Some(b'\n') => true,
        Some(b'y') | Some(b'Y') => true,
        _ => false,
    }
}

fn print_array(a: &[String]) {
    for s in a {
        eprintln!("{}", s);
    }
}

fn exec_transaction(xhp: &mut Handle, maxcols: u32, yes: bool, drun: bool) -> i32 {
    let mut rv = xhp.transaction_prepare();
    if rv != 0 {
        let t = xhp.transd.as_ref();
        if rv == ENODEV {
            if let Some(a) = t.and_then(|t| t.missing_deps.as_ref()) {
                if !a.is_empty() {
                    print_array(a);
                    error_printf("Transaction aborted due to unresolved dependencies.\n");
                }
            }
        } else if rv == ENOEXEC {
            if let Some(a) = t.and_then(|t| t.missing_shlibs.as_ref()) {
                if !a.is_empty() {
                    print_array(a);
                    error_printf("Transaction aborted due to unresolved shlibs.\n");
                }
            }
        } else if rv == EAGAIN {
            if let Some(a) = t.and_then(|t| t.conflicts.as_ref()) {
                print_array(a);
            }
            error_printf("Transaction aborted due to conflicting packages.\n");
        } else if rv == ENOSPC {
            let t = t.unwrap();
            error_printf(&format!(
                "Transaction aborted due to insufficient disk space (need {}, got {} free).\n",
                humanize_number(t.total_installed_size as i64),
                humanize_number(t.disk_free_size as i64)
            ));
            if !drun {
                return rv;
            }
        } else {
            error_printf(&format!("Unexpected error: {} ({})\n", strerror(rv), rv));
        }
        if !(rv == ENOSPC && drun) {
            return rv;
        }
    }
    // proceed:
    if drun {
        show_dry_run_actions(xhp);
        return rv;
    }
    if xhp
        .transd
        .as_ref()
        .unwrap()
        .packages
        .iter()
        .all(|p| pkg_type(p) == XBPS_TRANS_HOLD)
    {
        return rv;
    }
    rv = show_transaction_sizes(xhp, maxcols);
    if rv != 0 {
        return rv;
    }
    rv = show_transaction_messages(xhp);
    if rv != 0 {
        return rv;
    }
    let _ = std::io::stdout().flush();
    if !yes && !yesno("Do you want to continue?") {
        println!("Aborting!");
        return rv;
    }
    rv = xhp.transaction_commit();
    if rv == 0 {
        let t = xhp.transd.as_ref().unwrap();
        println!(
            "\n{} downloaded, {} installed, {} updated, {} configured, {} removed, {} on hold.",
            t.total_download_pkgs,
            t.total_install_pkgs,
            t.total_update_pkgs,
            t.total_configure_pkgs + t.total_install_pkgs + t.total_update_pkgs,
            t.total_remove_pkgs,
            t.total_hold_pkgs
        );
    } else {
        error_printf("Transaction failed! see above for errors.\n");
    }
    rv
}

// ---------------------------------------------------------------------------
// getopt_long("C:c:dFfhnOoRr:vVy")
// ---------------------------------------------------------------------------
fn main() {
    let argv: Vec<String> = std::env::args().collect();
    let prog = "xbps-remove";
    let longopts: &[(&str, bool, char)] = &[
        ("config", true, 'C'),
        ("cachedir", true, 'c'),
        ("debug", false, 'd'),
        ("force-revdeps", false, 'F'),
        ("force", false, 'f'),
        ("help", false, 'h'),
        ("dry-run", false, 'n'),
        ("clean-cache", false, 'O'),
        ("remove-orphans", false, 'o'),
        ("recursive", false, 'R'),
        ("rootdir", true, 'r'),
        ("verbose", false, 'v'),
        ("version", false, 'V'),
        ("yes", false, 'y'),
    ];
    let shortopts = "C:c:dFfhnOoRr:vVy";

    let (mut rootdir, mut cachedir, mut confdir): (Option<String>, Option<String>, Option<String>) =
        (None, None, None);
    let mut flags: u32 = 0;
    let (mut drun, mut recursive, mut yes, mut orphans) = (false, false, false, false);
    let mut clean_cache = 0;

    // GNU getopt permutes: collect options anywhere, operands kept in order.
    let mut opts: Vec<(char, Option<String>)> = Vec::new();
    let mut operands: Vec<String> = Vec::new();
    let mut i = 1;
    while i < argv.len() {
        let a = &argv[i];
        if a == "--" {
            operands.extend(argv[i + 1..].iter().cloned());
            break;
        } else if let Some(long) = a.strip_prefix("--") {
            let (name, inline) = match long.split_once('=') {
                Some((n, v)) => (n, Some(v.to_string())),
                None => (long, None),
            };
            let cands: Vec<_> = longopts.iter().filter(|(n, _, _)| n.starts_with(name)).collect();
            let exact = longopts.iter().find(|(n, _, _)| *n == name);
            let m = exact.or(if cands.len() == 1 { Some(cands[0]) } else { None });
            match m {
                None => {
                    if cands.len() > 1 {
                        eprintln!("{}: option '--{}' is ambiguous", prog, name);
                    } else {
                        eprintln!("{}: unrecognized option '--{}'", prog, name);
                    }
                    opts.push(('?', None));
                }
                Some((n, has_arg, c)) => {
                    if *has_arg {
                        if let Some(v) = inline {
                            opts.push((*c, Some(v)));
                        } else if i + 1 < argv.len() {
                            i += 1;
                            opts.push((*c, Some(argv[i].clone())));
                        } else {
                            eprintln!("{}: option '--{}' requires an argument", prog, n);
                            opts.push(('?', None));
                        }
                    } else if inline.is_some() {
                        eprintln!("{}: option '--{}' doesn't allow an argument", prog, n);
                        opts.push(('?', None));
                    } else {
                        opts.push((*c, None));
                    }
                }
            }
        } else if a.len() > 1 && a.starts_with('-') {
            let chars: Vec<char> = a[1..].chars().collect();
            let mut j = 0;
            while j < chars.len() {
                let c = chars[j];
                match shortopts.find(c) {
                    Some(p) if c != ':' => {
                        let has_arg = shortopts[p + 1..].starts_with(':');
                        if has_arg {
                            let rest: String = chars[j + 1..].iter().collect();
                            if !rest.is_empty() {
                                opts.push((c, Some(rest)));
                            } else if i + 1 < argv.len() {
                                i += 1;
                                opts.push((c, Some(argv[i].clone())));
                            } else {
                                eprintln!("{}: option requires an argument -- '{}'", prog, c);
                                opts.push(('?', None));
                            }
                            break;
                        }
                        opts.push((c, None));
                    }
                    _ => {
                        eprintln!("{}: invalid option -- '{}'", prog, c);
                        opts.push(('?', None));
                    }
                }
                j += 1;
            }
        } else {
            operands.push(a.clone());
        }
        i += 1;
    }

    for (c, arg) in opts {
        match c {
            'C' => confdir = arg,
            'c' => cachedir = arg,
            'd' => flags |= XBPS_FLAG_DEBUG,
            'F' => flags |= XBPS_FLAG_FORCE_REMOVE_REVDEPS,
            'f' => flags |= XBPS_FLAG_FORCE_REMOVE_FILES,
            'h' => usage(false),
            'n' => drun = true,
            'O' => clean_cache += 1,
            'o' => orphans = true,
            'R' => recursive = true,
            'r' => rootdir = arg,
            'v' => flags |= XBPS_FLAG_VERBOSE,
            'V' => {
                println!("{}", xbps_relver());
                exit(0);
            }
            'y' => yes = true,
            _ => usage(true),
        }
    }
    if clean_cache == 0 && !orphans && operands.is_empty() {
        usage(true);
    }

    // Safety guard (reconstruction-only): never operate on the real host root.
    if rootdir.is_none() && std::env::var_os("XBPS_REMOVE_ALLOW_HOST_ROOT").is_none() {
        error_printf("refusing to operate on host root; pass -r/--rootdir <fixture>\n");
        exit(1);
    }

    let mut xh = Handle::new();
    xh.state_cb = Some(state_cb_rm);
    if let Some(r) = rootdir {
        xh.rootdir = r;
    }
    if let Some(c) = cachedir {
        xh.cachedir = c;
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

    let maxcols = get_maxcols();

    if clean_cache > 0 {
        let rv = clean_cache::clean_cachedir(&mut xh, clean_cache > 1, drun);
        if rv != 0 {
            xh.end();
            exit(1);
        }
        if !orphans {
            exit(0);
        }
    }

    if !drun && xh.pkgdb_lock() < 0 {
        xh.end();
        exit(1);
    }

    if orphans {
        let rv = xh.transaction_autoremove_pkgs();
        if rv != 0 {
            xh.end();
            if rv != ENOENT {
                error_printf(&format!("Failed to queue package orphans: {}\n", strerror(rv)));
                exit(1);
            }
            exit(0);
        }
    }

    let mut rv = 0;
    let mut missing = 0usize;
    for p in operands.iter() {
        rv = remove_pkg(&mut xh, p, recursive);
        if rv == ENOENT {
            missing += 1;
            continue;
        } else if rv != 0 {
            xh.end();
            exit(rv);
        }
    }
    if !(!orphans && missing == operands.len()) && (orphans || !operands.is_empty()) {
        rv = exec_transaction(&mut xh, maxcols, yes, drun);
    }
    let _ = std::io::stdout().flush();
    xh.end();
    exit(rv);
}
