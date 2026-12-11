//! xbps-install - pure-Rust reconstruction of Void Linux xbps-install
//!
//! Same command line as bin/xbps-install/main.c:
//!   xbps-install [OPTIONS] [PKGNAME...]


// NulaOS: alocador mimalloc (feature "mimalloc", desligada por padrão)
#[cfg(feature = "mimalloc")]
#[global_allocator]
static NULA_ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use xbps_install::cli;
use xbps_install::install::{Installer, InstallOptions};
use xbps_install::Handle;

/// XBPS release this tool tracks (C: XBPS_RELVER)
const XBPS_RELVER: &str = "0.60.7";

fn usage(fail: bool) -> ! {
    print!("{}", cli::USAGE);
    std::process::exit(if fail { 1 } else { 0 });
}

fn main() {
    let cli = match cli::parse(std::env::args().skip(1)) {
        Ok(c) => c,
        Err(msg) => {
            eprintln!("xbps-install: {}", msg);
            usage(true);
        }
    };
    if cli.help {
        usage(false);
    }
    if cli.version {
        println!("{}", XBPS_RELVER);
        std::process::exit(0);
    }
    // C: if (!syncf && !update && (argc == optind)) usage(true);
    if !cli.sync && !cli.update && cli.packages.is_empty() {
        usage(true);
    }

    // Options the Rust installer does not implement yet: say so instead of
    // silently ignoring them.
    for (on, name) in [
        (cli.automatic, "-A/--automatic"),
        (cli.unpack_only, "-U/--unpack-only"),
        (cli.memory_sync, "-M/--memory-sync"),
        (cli.staging, "--staging"),
        (cli.reproducible, "--reproducible"),
        (cli.force > 1, "-ff (overwrite all files)"),
    ] {
        if on {
            eprintln!("WARNING: {} is not implemented in this Rust xbps-install, ignored.", name);
        }
    }
    if cli.repositories.len() > 1 {
        eprintln!(
            "WARNING: only one repository is supported for now, using `{}'.",
            cli.repositories[0]
        );
    }

    let mut handle = Handle::new();
    handle.rootdir = cli.rootdir.clone().unwrap_or_else(|| "/".to_string());
    handle.confdir = cli.confdir.clone().unwrap_or_default();
    handle.cachedir = cli.cachedir.clone().unwrap_or_default();
    handle.flags = if cli.verbose { xbps_install::XBPS_FLAG_VERBOSE } else { 0 };
    handle.flags |= if cli.debug { xbps_install::XBPS_FLAG_DEBUG } else { 0 };
    handle.repo_uri = cli.repositories.first().cloned();

    let rv = handle.init();
    if rv != 0 {
        eprintln!("ERROR: Failed to initialize libxbps: {}", xbps_install::strerror(rv));
        std::process::exit(1);
    }
    let rv = handle.pkgdb_init();
    if rv != 0 {
        eprintln!("ERROR: Failed to initialize pkgdb: {}", xbps_install::strerror(rv));
        std::process::exit(1);
    }

    if cli.sync && cli.packages.is_empty() && !cli.update {
        // Local repositories are read directly; nothing to sync.
        std::process::exit(0);
    }

    let options = InstallOptions {
        dry_run: cli.dry_run,
        force: cli.force > 0,
        update: cli.update,
        recursive: true,
        ignore_conflicts: cli.ignore_file_conflicts,
        download_only: cli.download_only,
        yes: cli.yes,
        packages: cli.packages.clone(),
    };
    let result = Installer::new(handle, options).and_then(|mut i| i.run());
    if let Err(e) = result {
        eprintln!("ERROR: {}", e);
        std::process::exit(1);
    }
}
