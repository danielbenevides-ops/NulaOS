//! xbps-query — XBPS utility to query for package and repository information
//! Faithful pure-Rust reconstruction of Void Linux xbps-query (upstream void-linux/xbps b834536)


// NulaOS: alocador mimalloc (feature "mimalloc", desligada por padrão)
#[cfg(feature = "mimalloc")]
#[global_allocator]
static NULA_ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

mod cli;
mod error;
mod pkgdb;
mod repo;
mod search;
mod ownedby;
mod show_info;
mod show_deps;
mod list;
mod format;
mod xbps;

use cli::{Args, OutputFormat, QueryMode};
use error::{Result, XbpsQueryError};
use pkgdb::PkgDb;
use repo::RepoPool;
use search::SearchEngine;
use ownedby::OwnedByEngine;
use show_info::ShowInfoEngine;
use show_deps::ShowDepsEngine;
use list::ListEngine;
use format::Formatter;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args = match cli::parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("xbps-query: {}", e);
            return ExitCode::FAILURE;
        }
    };

    if let Err(e) = run(args) {
        eprintln!("xbps-query: {}", e);
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}

fn run(args: cli::Args) -> Result<()> {
    let mut formatter = Formatter::new(args.format)?;

    // Initialize package database
    let mut pkgdb = PkgDb::new(
        args.rootdir.as_deref(),
        args.confdir.as_deref(),
        args.cachedir.as_deref(),
        args.flags
    )?;

    // Initialize repository pool if in repo mode (either -R or --repository-url)
    let repo_pool = if args.repo_mode || !args.repositories.is_empty() {
        Some(RepoPool::with_confdir(&args.repositories,
            args.rootdir.as_deref().unwrap_or("/"),
            args.confdir.as_deref(),
            args.flags)?)
    } else {
        None
    };

    match args.mode {
        QueryMode::ListPkgs => {
            let mut engine = ListEngine::new(&mut pkgdb);
            engine.list_packages(&mut formatter, args.regex)?;
        }
        QueryMode::ListRepos => {
            let Some(pool) = repo_pool else {
                return Err(XbpsQueryError::RepoModeRequired);
            };
            let mut engine = ListEngine::new_repo(&pool);
            engine.list_repositories(&mut formatter)?;
        }
        QueryMode::ListHoldPkgs => {
            let mut engine = ListEngine::new(&mut pkgdb);
            engine.list_hold_packages(&mut formatter)?;
        }
        QueryMode::ListRepolockPkgs => {
            let mut engine = ListEngine::new(&mut pkgdb);
            engine.list_repolock_packages(&mut formatter)?;
        }
        QueryMode::ListManualPkgs => {
            let mut engine = ListEngine::new(&mut pkgdb);
            engine.list_manual_packages(&mut formatter)?;
        }
        QueryMode::ListOrphans => {
            let mut engine = ListEngine::new(&mut pkgdb);
            engine.list_orphans(&mut formatter)?;
        }
        QueryMode::OwnedBy { pattern } => {
            let mut engine = OwnedByEngine::new(&mut pkgdb, repo_pool.as_ref(), args.regex);
            engine.find_owner(&pattern, &mut formatter)?;
        }
        QueryMode::Search { pattern, properties } => {
            let mut engine = SearchEngine::new(&mut pkgdb, repo_pool.as_ref(), args.regex);
            engine.search(&pattern, properties.as_deref(), &mut formatter)?;
        }
        QueryMode::Show { pkg, properties } => {
            let mut engine = ShowInfoEngine::new(&mut pkgdb, repo_pool.as_ref());
            engine.show_package(&pkg, properties.as_deref(), &mut formatter)?;
        }
        QueryMode::Files { pkg } => {
            let mut engine = ShowInfoEngine::new(&mut pkgdb, repo_pool.as_ref());
            engine.show_files(&pkg, &mut formatter)?;
        }
        QueryMode::Deps { pkg, full_tree } => {
            let mut engine = ShowDepsEngine::new(&mut pkgdb, repo_pool.as_ref());
            engine.show_dependencies(&pkg, full_tree, &mut formatter)?;
        }
        QueryMode::RevDeps { pkg } => {
            let mut engine = ShowDepsEngine::new(&mut pkgdb, repo_pool.as_ref());
            engine.show_reverse_dependencies(&pkg, &mut formatter)?;
        }
        QueryMode::CatFile { file, pkg } => {
            let mut engine = ShowInfoEngine::new(&mut pkgdb, repo_pool.as_ref());
            engine.cat_file(&pkg, &file)?;
        }
    }

    Ok(())
}

fn print_usage() {
    println!(
        "Usage: xbps-query [OPTIONS] MODE [ARGUMENTS]

OPTIONS
 -C, --config <dir>         Path to confdir (xbps.d)
 -c, --cachedir <dir>       Path to cachedir
 -d, --debug                Debug mode shown to stderr
 -h, --help                 Show usage
 -i, --ignore-conf-repos    Ignore repositories defined in xbps.d
 -M, --memory-sync          Remote repository data is fetched and stored
                            in memory, ignoring on-disk repodata archives
 -p, --property PROP[,...]  Show properties for PKGNAME
 -R                         Enable repository mode. This mode explicitly
                            looks for packages in repositories
     --repository <url>     Enable repository mode and add repository
                            to the top of the list. This option can be
                            specified multiple times
     --staging              Enable use of staged packages
     --regex                Use Extended Regular Expressions to match
     --fulldeptree          Full dependency tree for -x/--deps
 -r, --rootdir <dir>        Full path to rootdir
 -V, --version              Show XBPS version
 -v, --verbose              Verbose messages
     --format <fmt>         Output format: plain, json, csv (default: plain)

MODE
 -l, --list-pkgs            List installed packages
 -L, --list-repos           List registered repositories
 -H, --list-hold-pkgs       List packages on hold state
     --list-repolock-pkgs   List repolocked packages
 -m, --list-manual-pkgs     List packages installed explicitly
 -O, --list-orphans         List package orphans
 -o, --ownedby FILE         Search for package files by matching STRING or REGEX
 -S, --show PKG             Show information for PKG [default mode]
     --cat=FILE PKG         Print FILE from PKG binpkg to stdout
 -f, --files PKG            Show package files for PKG
 -x, --deps PKG             Show dependencies for PKG
 -X, --revdeps PKG          Show reverse dependencies for PKG
"
    );
}