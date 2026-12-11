//! Command line handling, compatible with C xbps-rindex's getopt_long():
//! `xbps-rindex [OPTIONS] MODE ARGUMENTS` where MODE is one of
//! -a/--add, -c/--clean, -r/--remove-obsoletes, -s/--sign, -S/--sign-pkg.

pub const USAGE: &str = "Usage: xbps-rindex [OPTIONS] MODE ARGUMENTS\n\n\
OPTIONS\n \
-d, --debug                        Debug mode shown to stderr\n \
-f, --force                        Force mode to overwrite entry in add mode\n \
-h, --help                         Show usage\n \
-v, --verbose                      Verbose messages\n \
-V, --version                      Show XBPS version\n \
-C, --hashcheck                    Consider file hashes for cleaning up packages\n     \
--compression <fmt>            Compression format: none, gzip, bzip2, lz4, xz, zstd (default)\n     \
--privkey <key>                Path to the private key for signing\n     \
--signedby <string>            Signature details, i.e \"name <email>\"\n\n\
MODE\n \
-a, --add <repodir/file.xbps> ...  Add package(s) to repository index\n \
-c, --clean <repodir>              Clean repository index\n \
-r, --remove-obsoletes <repodir>   Removes obsolete packages from repository\n \
-s, --sign <repodir>               Initialize repository metadata signature\n \
-S, --sign-pkg <file.xbps> ...     Sign binary package archive\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Add,
    Clean,
    RemoveObsoletes,
    Sign,
    SignPkg,
}

#[derive(Debug, Default)]
pub struct Cli {
    pub modes: Vec<Mode>,
    pub debug: bool,
    pub verbose: bool,
    pub force: bool,
    pub hashcheck: bool,
    pub help: bool,
    pub version: bool,
    pub compression: Option<String>,
    pub privkey: Option<String>,
    pub signedby: Option<String>,
    pub args: Vec<String>,
}

/// Parse argv (without argv[0]). Err(msg) == usage error.
pub fn parse<I: IntoIterator<Item = String>>(argv: I) -> Result<Cli, String> {
    let mut cli = Cli::default();
    let mut it = argv.into_iter();
    let mut only_args = false;
    while let Some(a) = it.next() {
        if only_args || a == "-" || !a.starts_with('-') {
            // getopt_long permutes: non-options anywhere are operands
            cli.args.push(a);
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
            let mut value = |n: &str| -> Result<String, String> {
                match &inline {
                    Some(v) => Ok(v.clone()),
                    None => it.next().ok_or_else(|| format!("option '--{}' requires an argument", n)),
                }
            };
            match name {
                "add" => cli.modes.push(Mode::Add),
                "clean" => cli.modes.push(Mode::Clean),
                "debug" => cli.debug = true,
                "force" => cli.force = true,
                "help" => cli.help = true,
                "remove-obsoletes" => cli.modes.push(Mode::RemoveObsoletes),
                "version" => cli.version = true,
                "verbose" => cli.verbose = true,
                "sign" => cli.modes.push(Mode::Sign),
                "sign-pkg" => cli.modes.push(Mode::SignPkg),
                "hashcheck" => cli.hashcheck = true,
                "privkey" => cli.privkey = Some(value(name)?),
                "signedby" => cli.signedby = Some(value(name)?),
                "compression" => cli.compression = Some(value(name)?),
                _ => return Err(format!("unrecognized option '--{}'", name)),
            }
            if cli.help || cli.version {
                return Ok(cli);
            }
            continue;
        }
        for c in a[1..].chars() {
            match c {
                'a' => cli.modes.push(Mode::Add),
                'c' => cli.modes.push(Mode::Clean),
                'd' => cli.debug = true,
                'f' => cli.force = true,
                'h' => {
                    cli.help = true;
                    return Ok(cli);
                }
                'r' => cli.modes.push(Mode::RemoveObsoletes),
                's' => cli.modes.push(Mode::Sign),
                'C' => cli.hashcheck = true,
                'S' => cli.modes.push(Mode::SignPkg),
                'v' => cli.verbose = true,
                'V' => {
                    cli.version = true;
                    return Ok(cli);
                }
                _ => return Err(format!("invalid option -- '{}'", c)),
            }
        }
    }
    Ok(cli)
}
