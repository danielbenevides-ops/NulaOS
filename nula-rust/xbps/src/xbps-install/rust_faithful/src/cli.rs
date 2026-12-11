//! Command line handling, compatible with C xbps-install's getopt_long():
//! `xbps-install [OPTIONS] [PKGNAME...]` (bin/xbps-install/main.c).

pub const USAGE: &str = "Usage: xbps-install [OPTIONS] [PKGNAME...]\n\n\
OPTIONS\n \
-A, --automatic             Set automatic installation mode\n \
-C, --config <dir>          Path to confdir (xbps.d)\n \
-c, --cachedir <dir>        Path to cachedir\n \
-d, --debug                 Debug mode shown to stderr\n \
-D, --download-only         Download packages and check integrity, nothing else\n \
-f, --force                 Force package re-installation\n                             \
If specified twice, all files will be overwritten.\n \
-h, --help                  Show usage\n \
-i, --ignore-conf-repos     Ignore repositories defined in xbps.d\n \
-I, --ignore-file-conflicts Ignore detected file conflicts\n \
-U, --unpack-only           Unpack packages in transaction, do not configure them\n \
-M, --memory-sync           Remote repository data is fetched and stored\n                             \
in memory, ignoring on-disk repodata archives\n \
-n, --dry-run               Dry-run mode\n \
-R, --repository <url>      Add repository to the top of the list\n                             \
This option can be specified multiple times\n \
-r, --rootdir <dir>         Full path to rootdir\n     \
--reproducible          Enable reproducible mode in pkgdb\n     \
--staging               Enable use of staged packages\n \
-S, --sync                  Sync remote repository index\n \
-u, --update                Update target package(s)\n \
-v, --verbose               Verbose messages\n \
-y, --yes                   Assume yes to all questions\n \
-V, --version               Show XBPS version\n";

#[derive(Debug, Default, Clone)]
pub struct Cli {
    pub automatic: bool,
    pub confdir: Option<String>,
    pub cachedir: Option<String>,
    pub debug: bool,
    pub download_only: bool,
    /// number of -f given (C: fflag)
    pub force: u32,
    pub help: bool,
    pub ignore_conf_repos: bool,
    pub ignore_file_conflicts: bool,
    pub memory_sync: bool,
    pub dry_run: bool,
    pub repositories: Vec<String>,
    pub rootdir: Option<String>,
    pub sync: bool,
    pub unpack_only: bool,
    pub update: bool,
    pub verbose: bool,
    pub version: bool,
    pub yes: bool,
    pub reproducible: bool,
    pub staging: bool,
    pub packages: Vec<String>,
}

/// Parse argv (without argv[0]). Err(msg) == usage error.
pub fn parse<I: IntoIterator<Item = String>>(argv: I) -> Result<Cli, String> {
    let mut cli = Cli::default();
    let mut it = argv.into_iter();
    let mut only_args = false;
    while let Some(a) = it.next() {
        if only_args || a == "-" || !a.starts_with('-') {
            cli.packages.push(a);
            continue;
        }
        if a == "--" {
            only_args = true;
            continue;
        }
        if let Some(long) = a.strip_prefix("--") {
            let (name, inline) = match long.split_once('=') {
                Some((n, v)) => (n, Some(v.to_string())),
                None => (long, None),
            };
            let mut value = || -> Result<String, String> {
                match &inline {
                    Some(v) => Ok(v.clone()),
                    None => it.next().ok_or_else(|| format!("option '--{}' requires an argument", name)),
                }
            };
            match name {
                "automatic" => cli.automatic = true,
                "config" => cli.confdir = Some(value()?),
                "cachedir" => cli.cachedir = Some(value()?),
                "debug" => cli.debug = true,
                "download-only" => cli.download_only = true,
                "force" => cli.force += 1,
                "help" => cli.help = true,
                "ignore-conf-repos" => cli.ignore_conf_repos = true,
                "ignore-file-conflicts" => cli.ignore_file_conflicts = true,
                "memory-sync" => cli.memory_sync = true,
                "dry-run" => cli.dry_run = true,
                "repository" => cli.repositories.push(value()?),
                "rootdir" => cli.rootdir = Some(value()?),
                "sync" => cli.sync = true,
                "unpack-only" => cli.unpack_only = true,
                "update" => cli.update = true,
                "verbose" => cli.verbose = true,
                "version" => cli.version = true,
                "yes" => cli.yes = true,
                "reproducible" => cli.reproducible = true,
                "staging" => cli.staging = true,
                _ => return Err(format!("unrecognized option '--{}'", name)),
            }
            continue;
        }
        // short options, possibly bundled; an option with an argument takes
        // the rest of the word or the next word (getopt semantics)
        let chars: Vec<char> = a[1..].chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            let takes_arg = matches!(c, 'C' | 'c' | 'R' | 'r');
            if takes_arg {
                let rest: String = chars[i + 1..].iter().collect();
                let v = if !rest.is_empty() {
                    rest
                } else {
                    it.next().ok_or_else(|| format!("option requires an argument -- '{}'", c))?
                };
                match c {
                    'C' => cli.confdir = Some(v),
                    'c' => cli.cachedir = Some(v),
                    'R' => cli.repositories.push(v),
                    _ => cli.rootdir = Some(v),
                }
                break;
            }
            match c {
                'A' => cli.automatic = true,
                'd' => cli.debug = true,
                'D' => cli.download_only = true,
                'f' => cli.force += 1,
                'h' => cli.help = true,
                'i' => cli.ignore_conf_repos = true,
                'I' => cli.ignore_file_conflicts = true,
                'M' => cli.memory_sync = true,
                'n' => cli.dry_run = true,
                'S' => cli.sync = true,
                'U' => cli.unpack_only = true,
                'u' => cli.update = true,
                'v' => cli.verbose = true,
                'V' => cli.version = true,
                'y' => cli.yes = true,
                _ => return Err(format!("invalid option -- '{}'", c)),
            }
            i += 1;
        }
    }
    Ok(cli)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(v: &[&str]) -> Cli {
        parse(v.iter().map(|s| s.to_string())).unwrap()
    }

    #[test]
    fn c_style_args() {
        let c = p(&["-r", "/tmp/root", "-R", "/tmp/repo", "-y", "app"]);
        assert_eq!(c.rootdir.as_deref(), Some("/tmp/root"));
        assert_eq!(c.repositories, vec!["/tmp/repo"]);
        assert!(c.yes);
        assert_eq!(c.packages, vec!["app"]);
        let c = p(&["-Syuff", "--repository=/r"]);
        assert!(c.sync && c.yes && c.update);
        assert_eq!(c.force, 2);
        assert_eq!(c.repositories, vec!["/r"]);
        let c = p(&["-R/x", "pkg"]);
        assert_eq!(c.repositories, vec!["/x"]);
    }
}
