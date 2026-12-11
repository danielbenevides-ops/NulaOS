use clap::{ArgAction, Parser, ValueEnum};
use crate::error::Result;

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum OutputFormat {
    Plain,
    Json,
    Csv,
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum Format {
    Plain,
    Json,
    Csv,
}

// Re-export from crate::xbps for use in other modules
pub use crate::xbps::*;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum QueryMode {
    #[default]
    ListPkgs,
    ListRepos,
    ListHoldPkgs,
    ListRepolockPkgs,
    ListManualPkgs,
    ListOrphans,
    OwnedBy { pattern: String },
    Search { pattern: String, properties: Option<String> },
    Show { pkg: String, properties: Option<String> },
    Files { pkg: String },
    Deps { pkg: String, full_tree: bool },
    RevDeps { pkg: String },
    CatFile { pkg: String, file: String },
}

#[derive(Parser, Debug)]
#[command(name = "xbps-query", version = "XBPS: 0.60.5 API: 20250629 GIT: b834536", about = "XBPS utility to query for package and repository information")]
pub struct Args {
    #[arg(short = 'C', long = "config", help = "Path to confdir (xbps.d)")]
    pub confdir: Option<String>,

    #[arg(short = 'c', long = "cachedir", help = "Path to cachedir")]
    pub cachedir: Option<String>,

    #[arg(short = 'd', long = "debug", help = "Debug mode shown to stderr", action = ArgAction::SetTrue)]
    pub debug: bool,

    #[arg(short = 'i', long = "ignore-conf-repos", help = "Ignore repositories defined in xbps.d", action = ArgAction::SetTrue)]
    pub ignore_conf_repos: bool,

    #[arg(short = 'M', long = "memory-sync", help = "Remote repository data is fetched and stored in memory", action = ArgAction::SetTrue)]
    pub memory_sync: bool,

    #[arg(short = 'p', long = "property", help = "Show properties for PKGNAME")]
    pub property: Option<String>,

    #[arg(short = 'R', long = "repository", help = "Enable repository mode", action = ArgAction::SetTrue)]
    pub repo_mode: bool,

    #[arg(long = "repository-url", help = "Enable repository mode and add repository to the top of the list", action = ArgAction::Append)]
    pub repositories: Vec<String>,

    #[arg(long = "staging", help = "Enable use of staged packages", action = ArgAction::SetTrue)]
    pub staging: bool,

    #[arg(long = "regex", help = "Use Extended Regular Expressions to match", action = ArgAction::SetTrue)]
    pub regex: bool,

    #[arg(long = "fulldeptree", help = "Full dependency tree for -x/--deps", action = ArgAction::SetTrue)]
    pub fulldeptree: bool,

    #[arg(short = 'r', long = "rootdir", help = "Full path to rootdir")]
    pub rootdir: Option<String>,

    #[arg(short = 'v', long = "verbose", help = "Verbose messages", action = ArgAction::SetTrue)]
    pub verbose: bool,

    #[arg(long = "format", help = "Output format: plain, json, csv", value_enum, default_value = "plain")]
    pub format: Format,

    #[arg(short = 'l', long = "list-pkgs", help = "List installed packages", action = ArgAction::SetTrue, conflicts_with_all = ["list_repos", "list_hold_pkgs", "list_repolock_pkgs", "list_manual_pkgs", "list_orphans", "ownedby", "search", "show", "files", "deps", "revdeps", "cat"])]
    pub list_pkgs: bool,

    #[arg(short = 'L', long = "list-repos", help = "List registered repositories", action = ArgAction::SetTrue, conflicts_with_all = ["list_pkgs", "list_hold_pkgs", "list_repolock_pkgs", "list_manual_pkgs", "list_orphans", "ownedby", "search", "show", "files", "deps", "revdeps", "cat"])]
    pub list_repos: bool,

    #[arg(short = 'H', long = "list-hold-pkgs", help = "List packages on hold state", action = ArgAction::SetTrue, conflicts_with_all = ["list_pkgs", "list_repos", "list_repolock_pkgs", "list_manual_pkgs", "list_orphans", "ownedby", "search", "show", "files", "deps", "revdeps", "cat"])]
    pub list_hold_pkgs: bool,

    #[arg(long = "list-repolock-pkgs", help = "List repolocked packages", action = ArgAction::SetTrue, conflicts_with_all = ["list_pkgs", "list_repos", "list_hold_pkgs", "list_manual_pkgs", "list_orphans", "ownedby", "search", "show", "files", "deps", "revdeps", "cat"])]
    pub list_repolock_pkgs: bool,

    #[arg(short = 'm', long = "list-manual-pkgs", help = "List packages installed explicitly", action = ArgAction::SetTrue, conflicts_with_all = ["list_pkgs", "list_repos", "list_hold_pkgs", "list_repolock_pkgs", "list_orphans", "ownedby", "search", "show", "files", "deps", "revdeps", "cat"])]
    pub list_manual_pkgs: bool,

    #[arg(short = 'O', long = "list-orphans", help = "List package orphans", action = ArgAction::SetTrue, conflicts_with_all = ["list_pkgs", "list_repos", "list_hold_pkgs", "list_repolock_pkgs", "list_manual_pkgs", "ownedby", "search", "show", "files", "deps", "revdeps", "cat"])]
    pub list_orphans: bool,

    #[arg(short = 'o', long = "ownedby", help = "Search for package files by matching STRING or REGEX", conflicts_with_all = ["list_pkgs", "list_repos", "list_hold_pkgs", "list_repolock_pkgs", "list_manual_pkgs", "list_orphans", "search", "show", "files", "deps", "revdeps", "cat"])]
    pub ownedby: Option<String>,

    #[arg(short = 's', long = "search", help = "Search for packages by matching PKG, STRING or REGEX", conflicts_with_all = ["list_pkgs", "list_repos", "list_hold_pkgs", "list_repolock_pkgs", "list_manual_pkgs", "list_orphans", "ownedby", "show", "files", "deps", "revdeps", "cat"])]
    pub search: Option<String>,

    #[arg(short = 'S', long = "show", help = "Show information for PKG", conflicts_with_all = ["list_pkgs", "list_repos", "list_hold_pkgs", "list_repolock_pkgs", "list_manual_pkgs", "list_orphans", "ownedby", "search", "files", "deps", "revdeps", "cat"])]
    pub show: Option<String>,

    #[arg(short = 'f', long = "files", help = "Show package files for PKG", conflicts_with_all = ["list_pkgs", "list_repos", "list_hold_pkgs", "list_repolock_pkgs", "list_manual_pkgs", "list_orphans", "ownedby", "search", "show", "deps", "revdeps", "cat"])]
    pub files: Option<String>,

    #[arg(short = 'x', long = "deps", help = "Show dependencies for PKG", conflicts_with_all = ["list_pkgs", "list_repos", "list_hold_pkgs", "list_repolock_pkgs", "list_manual_pkgs", "list_orphans", "ownedby", "search", "show", "files", "revdeps", "cat"])]
    pub deps: Option<String>,

    #[arg(short = 'X', long = "revdeps", help = "Show reverse dependencies for PKG", conflicts_with_all = ["list_pkgs", "list_repos", "list_hold_pkgs", "list_repolock_pkgs", "list_manual_pkgs", "list_orphans", "ownedby", "search", "show", "files", "deps", "cat"])]
    pub revdeps: Option<String>,

    #[arg(long = "cat", help = "Print FILE from PKG binpkg to stdout", conflicts_with_all = ["list_pkgs", "list_repos", "list_hold_pkgs", "list_repolock_pkgs", "list_manual_pkgs", "list_orphans", "ownedby", "search", "show", "files", "deps", "revdeps"])]
    pub cat: Option<String>,

    #[arg(help = "Additional arguments")]
    pub extra_args: Vec<String>,

    // Computed fields (not from CLI)
    #[arg(skip)]
    pub flags: u32,
    #[arg(skip)]
    pub mode: QueryMode,
}

impl Args {
    pub fn parse_args() -> Result<Args> {
        // C xbps-query: `--repository` has an optional argument
        // (`--repository=URL` adds URL and enables repository mode).
        // clap cannot express "flag or =value" on one long option, so map
        // `--repository=URL` to `--repository-url=URL` before parsing.
        let argv = std::env::args().map(|a| match a.strip_prefix("--repository=") {
            Some(url) => format!("--repository-url={}", url),
            None => a,
        });
        let args = Args::parse_from(argv);

        // Set flags bitmask
        let mut flags: u32 = 0;
        if args.debug {
            flags |= super::xbps::XBPS_FLAG_DEBUG;
        }
        if args.verbose {
            flags |= super::xbps::XBPS_FLAG_VERBOSE;
        }
        if args.ignore_conf_repos {
            flags |= super::xbps::XBPS_FLAG_IGNORE_CONF_REPOS;
        }
        if args.memory_sync {
            flags |= super::xbps::XBPS_FLAG_REPOS_MEMSYNC;
        }
        if args.staging {
            flags |= super::xbps::XBPS_FLAG_USE_STAGE;
        }

        // Determine the mode
        let mode = if args.list_pkgs {
            QueryMode::ListPkgs
        } else if args.list_repos {
            QueryMode::ListRepos
        } else if args.list_hold_pkgs {
            QueryMode::ListHoldPkgs
        } else if args.list_repolock_pkgs {
            QueryMode::ListRepolockPkgs
        } else if args.list_manual_pkgs {
            QueryMode::ListManualPkgs
        } else if args.list_orphans {
            QueryMode::ListOrphans
        } else if let Some(ref pattern) = args.ownedby {
            QueryMode::OwnedBy { pattern: pattern.clone() }
        } else if let Some(ref pattern) = args.search {
            QueryMode::Search {
                pattern: pattern.clone(),
                properties: args.property.clone(),
            }
        } else if let Some(ref pkg) = args.show {
            QueryMode::Show {
                pkg: pkg.clone(),
                properties: args.property.clone(),
            }
        } else if let Some(ref pkg) = args.files {
            QueryMode::Files { pkg: pkg.clone() }
        } else if let Some(ref pkg) = args.deps {
            QueryMode::Deps {
                pkg: pkg.clone(),
                full_tree: args.fulldeptree,
            }
        } else if let Some(ref pkg) = args.revdeps {
            QueryMode::RevDeps { pkg: pkg.clone() }
        } else if let Some(ref file) = args.cat {
            let pkg = args.extra_args.first().cloned().unwrap_or_default();
            QueryMode::CatFile { pkg, file: file.clone() }
        } else if let Some(pkg) = args.extra_args.first().cloned() {
            // Default to show mode if just a package name is given
            QueryMode::Show {
                pkg,
                properties: args.property.clone(),
            }
        } else {
            return Err(crate::error::XbpsQueryError::InvalidArgument(
                "no mode specified".to_string(),
            ));
        };

        let mut result = args;
        result.flags = flags;
        result.mode = mode;
        Ok(result)
    }
}

pub fn parse_args() -> Result<Args> {
    Args::parse_args()
}