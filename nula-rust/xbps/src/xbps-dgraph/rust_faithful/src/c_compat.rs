//! C-compatible xbps-dgraph front end.
//!
//! Port of `bin/xbps-dgraph/main.c` (xbps 0.60.7): prints a graphviz `dot`
//! graph of an installed package (pkgdb mode) or of a repository package
//! (`-R`), either its metadata (`-m`, default) or its full dependency tree
//! (`-f`). `-g` writes the default graph configuration file.
//!
//! It is used whenever the command line does not name one of the extended
//! subcommands of this crate (resolve, dot, list, ...).

use plist::{Dictionary, Value};
use std::io::{Read, Write};
use xbps_depgraph::version::pkgpattern_match;

const XBPS_RELVER: &str = "XBPS: 0.60.7 API: 20250629 GIT: b8345365";
const DGRAPH_CFFILE: &str = "xbps-dgraph.conf";
const XBPS_PKGDB: &str = "pkgdb-0.38.plist";

const DFPROPS: [(&str, &str, &str); 21] = [
    ("graph", "rankdir", "LR"),
    ("graph", "ranksep", ".1"),
    ("graph", "nodesep", ".1"),
    ("graph", "splines", "polyline"),
    ("graph", "ratio", "compress"),
    ("edge", "constraint", "true"),
    ("edge", "arrowhead", "vee"),
    ("edge", "arrowsize", ".4"),
    ("edge", "fontname", "Sans"),
    ("edge", "fontsize", "8"),
    ("node", "height", ".1"),
    ("node", "width", ".1"),
    ("node", "shape", "ellipse"),
    ("node", "fontname", "Sans"),
    ("node", "fontsize", "8"),
    ("node-sub", "main-style", "filled"),
    ("node-sub", "main-fillcolor", "darksalmon"),
    ("node-sub", "style", "filled"),
    ("node-sub", "fillcolor", "yellowgreen"),
    ("node-sub", "opt-style", "filled"),
    ("node-sub", "opt-fillcolor", "grey"),
];

/// Subcommands (and aliases) of the extended CLI in `cli.rs`.
const EXTENDED_SUBCOMMANDS: [&str; 12] = [
    "resolve", "R", "install-order", "I", "check-conflicts", "C", "dot", "D", "list", "L",
    "show", "S",
];

/// True when argv names one of the extended subcommands (handled by clap).
pub fn wants_extended_cli(args: &[String]) -> bool {
    let mut skip_next = false;
    for a in args.iter().skip(1) {
        if skip_next {
            skip_next = false;
            continue;
        }
        if a.starts_with('-') {
            // options of the C CLI that take a separate argument
            skip_next = matches!(a.as_str(), "-C" | "-c" | "-r" | "--config" | "--graph-config" | "--rootdir");
            continue;
        }
        return EXTENDED_SUBCOMMANDS.contains(&a.as_str());
    }
    false
}

/// strerror(3) text without Rust's " (os error N)" suffix.
fn strerror(e: &std::io::Error) -> String {
    match e.raw_os_error() {
        Some(n) => unsafe { std::ffi::CStr::from_ptr(libc::strerror(n)) }.to_string_lossy().into_owned(),
        None => e.to_string(),
    }
}

fn die(msg: &str, errno: Option<&std::io::Error>) -> ! {
    match errno {
        Some(e) => eprintln!("xbps-dgraph: ERROR {} ({})", msg, strerror(e)),
        None => eprintln!("xbps-dgraph: ERROR {}", msg),
    }
    std::process::exit(1);
}

fn usage(fail: bool) -> ! {
    print!(
        "Usage: xbps-dgraph [OPTIONS] [MODE] <pkgname>\n\n\
OPTIONS\n \
-C, --config <dir>        Path to confdir (xbps.d)\n \
-c, --graph-config <file> Path to the graph configuration file\n \
-d, --debug               Debug mode shown to stderr\n \
-h, --help                Show usage\n \
-M, --memory-sync         Remote repository data is fetched and stored\n                           \
in memory, ignoring on-disk repodata archives.\n \
-r, --rootdir <dir>       Full path to rootdir\n \
-R, --repository          Enable repository mode. This mode explicitly\n                           \
looks for packages in repositories.\n\
MODE\n \
-g, --gen-config          Generate a configuration file\n \
-f, --fulldeptree         Generate a dependency graph\n \
-m, --metadata            Generate a metadata graph (default mode)\n"
    );
    std::process::exit(if fail { 1 } else { 0 });
}

// ---------------------------------------------------------------- helpers

fn dstr<'a>(d: &'a Dictionary, k: &str) -> Option<&'a str> {
    d.get(k).and_then(|v| v.as_string())
}

fn str_array(d: &Dictionary, k: &str) -> Vec<String> {
    d.get(k)
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|v| v.as_string().map(String::from)).collect())
        .unwrap_or_default()
}

/// xbps_pkg_name(): "foo-1.0_1" -> "foo"
fn pkg_name(pkgver: &str) -> Option<String> {
    let i = pkgver.rfind('-')?;
    let ver = &pkgver[i + 1..];
    let rev = ver.rfind('_')?;
    if ver[rev + 1..].is_empty() || !ver[rev + 1..].bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(pkgver[..i].to_string())
}

/// xbps_pkgpattern_version() != NULL
fn is_pattern(s: &str) -> bool {
    s.contains(|c| "<>*?[]".contains(c))
}

/// xbps_pkgpattern_name() / xbps_pkg_name() for a dependency string.
fn dep_name(dep: &str) -> String {
    if let Some(i) = dep.find(|c| c == '<' || c == '>') {
        return dep[..i].to_string();
    }
    if is_pattern(dep) {
        // "foo-[0-9]*" style glob
        if let Some(i) = dep.rfind('-') {
            return dep[..i].to_string();
        }
    }
    pkg_name(dep).unwrap_or_else(|| dep.to_string())
}

/// xbps_match_virtual_pkg_in_array()
fn match_virtual_pkg_in_array(provides: &[String], s: &str) -> bool {
    if is_pattern(s) {
        provides.iter().any(|p| pkgpattern_match(p, s) == 1)
    } else if pkg_name(s).is_some() {
        provides.iter().any(|p| p == s)
    } else {
        provides.iter().any(|p| pkg_name(p).as_deref() == Some(s))
    }
}

// ---------------------------------------------------------------- package source

/// Packages from the pkgdb or from the repository pool, keyed by pkgname
/// (sorted, like proplib dictionaries). Each dict carries "pkgname".
struct Source {
    pkgs: Vec<(String, Dictionary)>,
}

impl Source {
    fn by_name(&self, name: &str) -> Option<&Dictionary> {
        self.pkgs.iter().find(|(n, _)| n == name).map(|(_, d)| d)
    }

    /// xbps_find_pkg_in_dict()
    fn get_pkg(&self, pkg: &str) -> Option<&Dictionary> {
        if is_pattern(pkg) {
            self.pkgs
                .iter()
                .map(|(_, d)| d)
                .find(|d| dstr(d, "pkgver").is_some_and(|v| pkgpattern_match(v, pkg) == 1))
        } else if let Some(name) = pkg_name(pkg) {
            self.by_name(&name).filter(|d| dstr(d, "pkgver") == Some(pkg))
        } else {
            self.by_name(pkg)
        }
    }

    /// get_virtualpkg(): a package whose "provides" matches.
    fn get_virtualpkg(&self, pkg: &str) -> Option<&Dictionary> {
        self.pkgs
            .iter()
            .map(|(_, d)| d)
            .find(|d| match_virtual_pkg_in_array(&str_array(d, "provides"), pkg))
    }

    fn get_pkg_or_virtual(&self, pkg: &str) -> Option<&Dictionary> {
        self.get_pkg(pkg).or_else(|| self.get_virtualpkg(pkg))
    }

    /// xbps_pkgdb_get_pkg_revdeps(): by dependency *name*.
    fn pkgdb_revdeps(&self, pkgname: &str) -> Vec<String> {
        let mut out = Vec::new();
        for (_, d) in &self.pkgs {
            let Some(pkgver) = dstr(d, "pkgver") else { continue };
            if str_array(d, "run_depends").iter().any(|dep| dep_name(dep) == pkgname)
                && !out.iter().any(|x| x == pkgver)
            {
                out.push(pkgver.to_string());
            }
        }
        out
    }

    /// xbps_rpool_get_pkg_revdeps() (repo.c revdeps_match), single pool.
    fn repo_revdeps(&self, pkg: &str, target: &Dictionary) -> Vec<String> {
        let provides = str_array(target, "provides");
        let vpkg = provides.iter().find(|v| pkg_name(v).as_deref() == Some(pkg)).cloned();
        let tpkgver = dstr(target, "pkgver").unwrap_or("");
        let mut out: Vec<String> = Vec::new();
        for (_, d) in &self.pkgs {
            if d == target {
                continue;
            }
            let deps = str_array(d, "run_depends");
            if deps.is_empty() {
                continue;
            }
            let matches = |s: &str| deps.iter().any(|dep| pkgpattern_match(s, dep) == 1);
            let hit = match &vpkg {
                Some(v) => matches(v),
                None => provides.iter().any(|v| matches(v)) || matches(tpkgver),
            };
            if hit {
                if let Some(pv) = dstr(d, "pkgver") {
                    if !out.iter().any(|x| x == pv) {
                        out.push(pv.to_string());
                    }
                }
            }
        }
        out
    }
}

fn load_pkgdb(metadir: &str) -> Option<Source> {
    let path = format!("{}/{}", metadir, XBPS_PKGDB);
    let d = plist::Value::from_file(&path).ok()?.into_dictionary()?;
    let mut pkgs = Vec::new();
    for (k, v) in d {
        if k.starts_with('_') {
            continue; // _XBPS_ALTERNATIVES_
        }
        if let Value::Dictionary(mut pd) = v {
            pd.insert("pkgname".into(), Value::String(k.clone()));
            pkgs.push((k, pd));
        }
    }
    pkgs.sort_by(|a, b| a.0.cmp(&b.0));
    Some(Source { pkgs })
}

fn native_arch() -> String {
    for var in ["XBPS_TARGET_ARCH", "XBPS_ARCH"] {
        if let Ok(a) = std::env::var(var) {
            if !a.is_empty() {
                return a;
            }
        }
    }
    let mut u: libc::utsname = unsafe { std::mem::zeroed() };
    if unsafe { libc::uname(&mut u) } == 0 {
        let m = unsafe { std::ffi::CStr::from_ptr(u.machine.as_ptr()) };
        return m.to_string_lossy().into_owned();
    }
    std::env::consts::ARCH.to_string()
}

/// `repository=` entries of xbps.d: confdir files override sysconfdir
/// files with the same name; files are processed in name order.
fn configured_repos(rootdir: &str, confdir: &str) -> Vec<String> {
    let sysconfdir = format!("{}/usr/share/xbps.d", rootdir.trim_end_matches('/'));
    let mut files: std::collections::BTreeMap<String, std::path::PathBuf> = Default::default();
    for dir in [sysconfdir.as_str(), confdir] {
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.ends_with(".conf") {
                    files.insert(name, e.path());
                }
            }
        }
    }
    let mut repos = Vec::new();
    for path in files.values() {
        let Ok(text) = std::fs::read_to_string(path) else { continue };
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            if let Some(v) = line.strip_prefix("repository") {
                let v = v.trim_start();
                if let Some(v) = v.strip_prefix('=') {
                    let v = v.trim().to_string();
                    if !v.is_empty() && !repos.contains(&v) {
                        repos.push(v);
                    }
                }
            }
        }
    }
    repos
}

fn read_repo_index(repo: &str, arch: &str) -> Option<Dictionary> {
    let path = format!("{}/{}-repodata", repo.trim_start_matches("file://"), arch);
    let raw = std::fs::read(&path).ok()?;
    let tar_data = if raw.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
        zstd::stream::decode_all(&raw[..]).ok()?
    } else {
        raw
    };
    let mut ar = tar::Archive::new(&tar_data[..]);
    for entry in ar.entries().ok()? {
        let mut entry = entry.ok()?;
        let name = entry.path().ok()?.to_string_lossy().trim_start_matches("./").to_string();
        if name == "index.plist" {
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf).ok()?;
            if buf.is_empty() {
                return Some(Dictionary::new());
            }
            return Value::from_reader(std::io::Cursor::new(buf)).ok()?.into_dictionary();
        }
    }
    None
}

/// Repository pool: the first repository that has a package wins.
fn load_rpool(rootdir: &str, confdir: &str, debug: bool) -> Source {
    let arch = native_arch();
    let mut pkgs: Vec<(String, Dictionary)> = Vec::new();
    for repo in configured_repos(rootdir, confdir) {
        if repo.contains("://") && !repo.starts_with("file://") {
            eprintln!("WARNING: remote repository `{}' not supported, skipping", repo);
            continue;
        }
        let Some(idx) = read_repo_index(&repo, &arch) else {
            if debug {
                eprintln!("[DEBUG] [repo] `{}' failed to open repodata", repo);
            }
            continue;
        };
        for (k, v) in idx {
            if pkgs.iter().any(|(n, _)| *n == k) {
                continue;
            }
            if let Value::Dictionary(mut pd) = v {
                pd.insert("pkgname".into(), Value::String(k.clone()));
                pd.insert("repository".into(), Value::String(repo.clone()));
                pkgs.push((k, pd));
            }
        }
    }
    pkgs.sort_by(|a, b| a.0.cmp(&b.0));
    Source { pkgs }
}

// ---------------------------------------------------------------- fulldeptree

fn node_of(d: &Dictionary) -> xbps_depgraph::fulldeptree::PkgNode {
    xbps_depgraph::fulldeptree::PkgNode {
        pkgname: dstr(d, "pkgname").unwrap_or("").to_string(),
        pkgver: dstr(d, "pkgver").unwrap_or("").to_string(),
        run_depends: str_array(d, "run_depends"),
        provides: str_array(d, "provides"),
    }
}

/// xbps_{pkgdb,rpool}_get_pkg_fulldeptree() (shared port in xbps-depgraph).
fn fulldeptree(src: &Source, pkgd: &Dictionary, rpool: bool) -> Result<Vec<String>, String> {
    xbps_depgraph::fulldeptree::fulldeptree(
        |dep| src.get_pkg_or_virtual(dep).map(node_of),
        &node_of(pkgd),
        rpool,
    )
}

// ---------------------------------------------------------------- dot output

fn conf_section(confd: &Dictionary, section: &str) -> String {
    let Some(sect) = confd.get(section).and_then(|v| v.as_dictionary()) else {
        return String::new();
    };
    let mut keys: Vec<&String> = sect.keys().collect();
    keys.sort();
    keys.iter()
        .map(|k| format!("{}=\"{}\"", k, sect.get(k.as_str()).and_then(|v| v.as_string()).unwrap_or("")))
        .collect::<Vec<_>>()
        .join(",")
}

fn proptype(v: &Value) -> &'static str {
    match v {
        Value::Array(_) => "array",
        Value::Boolean(_) => "bool",
        Value::Dictionary(_) => "dictionary",
        Value::Integer(_) => "integer",
        Value::String(_) => "string",
        Value::Data(_) => "data",
        _ => "(null)",
    }
}

fn metadata_graph(out: &mut String, plistd: &Dictionary, sub: &Dictionary) {
    let style = dstr(sub, "style").unwrap_or("");
    let fill = dstr(sub, "fillcolor").unwrap_or("");
    let mut keys: Vec<&String> = plistd.keys().collect();
    keys.sort();
    for k in keys {
        let v = &plistd[k.as_str()];
        let key = k.replace('-', "_");
        out.push_str(&format!("\tmain -> {} [label=\"{}\"];\n", key, proptype(v)));
        if let Value::Array(a) = v {
            for (x, item) in a.iter().enumerate() {
                if let Value::String(s) = item {
                    out.push_str(&format!("\t{} -> {}_{}_string [label=\"string\"];\n", key, key, x));
                    out.push_str(&format!(
                        "\t{}_{}_string [style=\"{}\",fillcolor=\"{}\",label=\"{}\"];\n",
                        key, x, style, fill, s
                    ));
                }
            }
            continue;
        }
        out.push_str(&format!("\t{} -> {}_value;\n", key, key));
        out.push_str(&format!("\t{}_value [style=\"{}\",fillcolor=\"{}\"", key, style, fill));
        match v {
            Value::Boolean(b) => out.push_str(&format!(",label=\"{}\"", b)),
            Value::Data(d) => out.push_str(&format!(",label=\"{} bytes\"", d.len())),
            Value::Integer(i) => {
                let n = i.as_unsigned().or_else(|| i.as_signed().map(|s| s as u64)).unwrap_or(0);
                out.push_str(&format!(",label=\"{} bytes\"", n))
            }
            Value::String(s) => out.push_str(&format!(",label=\"{}\"", s)),
            _ => {}
        }
        out.push_str("];\n");
    }
}

/// process_fulldeptree() — keeps the C index bookkeeping exactly (the list
/// is a LIFO, and a found entry uses its list position as index).
fn fulldeptree_graph(out: &mut String, src: &Source, pkgdb: Option<&Source>, pkgd: &Dictionary, rdeps: &[String], repomode: bool) {
    struct Pd {
        idx: usize,
        pkgver: String,
        provides: Vec<String>,
    }
    let pkgver = dstr(pkgd, "pkgver").unwrap_or("");
    let mut list: Vec<Pd> = Vec::new(); // index 0 = list head
    let edges = |out: &mut String, list: &[Pd], from: usize, deps: &[String]| {
        for dep in deps {
            for pd in list {
                if pkgpattern_match(&pd.pkgver, dep) == 1
                    || (!pd.provides.is_empty() && match_virtual_pkg_in_array(&pd.provides, dep))
                {
                    out.push_str(&format!("\t{} -> {};\n", from, pd.idx));
                }
            }
        }
    };
    for pkgdep in rdeps.iter().rev() {
        if pkgdep == pkgver {
            continue;
        }
        let (found, pkgidx) = match list.iter().position(|pd| pd.pkgver == *pkgdep) {
            Some(pos) => (true, pos),
            None => (false, list.len()),
        };
        let rpkgd = src.get_pkg(pkgdep).cloned().unwrap_or_default();
        if !found {
            list.insert(0, Pd { idx: pkgidx, pkgver: pkgdep.clone(), provides: str_array(&rpkgd, "provides") });
        }
        edges(out, &list, pkgidx, &str_array(&rpkgd, "run_depends"));
        out.push_str(&format!("\t{} [label=\"{}\"", pkgidx, pkgdep));
        if repomode && pkgdb.is_some_and(|db| db.get_pkg(pkgdep).is_some()) {
            out.push_str(",style=\"filled\",fillcolor=\"yellowgreen\"");
        }
        out.push_str("]\n");
    }
    let i = list.len();
    out.push_str(&format!("\t{} [label=\"{}\",style=\"filled\",fillcolor=\"darksalmon\"];\n", i, pkgver));
    edges(out, &list, i, &str_array(pkgd, "run_depends"));
}

fn create_defconf() -> Dictionary {
    let mut d = Dictionary::new();
    for (sect, prop, val) in DFPROPS {
        if !d.contains_key(sect) {
            d.insert(sect.to_string(), Value::Dictionary(Dictionary::new()));
        }
        if let Some(Value::Dictionary(sd)) = d.get_mut(sect) {
            sd.insert(prop.to_string(), Value::String(val.to_string()));
        }
    }
    d
}

fn sorted(v: &Value) -> Value {
    match v {
        Value::Dictionary(d) => {
            let mut keys: Vec<&String> = d.keys().collect();
            keys.sort();
            let mut nd = Dictionary::new();
            for k in keys {
                nd.insert(k.clone(), sorted(&d[k.as_str()]));
            }
            Value::Dictionary(nd)
        }
        x => x.clone(),
    }
}

fn generate_conf_file() -> ! {
    let v = sorted(&Value::Dictionary(create_defconf()));
    let mut buf = Vec::new();
    if v.to_writer_xml(&mut buf).is_err() || std::fs::write(DGRAPH_CFFILE, {
        buf.push(b'\n');
        &buf
    })
    .is_err()
    {
        die(&format!("couldn't write conf_file to {}", DGRAPH_CFFILE), None);
    }
    println!("Wrote configuration file: {}", DGRAPH_CFFILE);
    std::process::exit(0);
}

// ---------------------------------------------------------------- main

pub fn main(args: Vec<String>) -> ! {
    let mut confdir: Option<String> = None;
    let mut conf_file: Option<String> = None;
    let mut rootdir: Option<String> = None;
    let mut debug = false;
    let (mut opmode, mut repomode, mut fulldepgraph) = (false, false, false);
    let mut positional: Vec<String> = Vec::new();

    let mut it = args.into_iter().skip(1);
    let mut only_positional = false;
    while let Some(a) = it.next() {
        if only_positional || a == "-" || !a.starts_with('-') {
            positional.push(a);
            continue;
        }
        if a == "--" {
            only_positional = true;
            continue;
        }
        // expand into (option-char, inline-value) pairs
        let mut opts: Vec<(char, Option<String>)> = Vec::new();
        if let Some(long) = a.strip_prefix("--") {
            let (name, val) = match long.split_once('=') {
                Some((n, v)) => (n, Some(v.to_string())),
                None => (long, None),
            };
            let c = match name {
                "config" => 'C',
                "graph-config" => 'c',
                "debug" => 'd',
                "fulldeptree" => 'f',
                "gen-config" => 'g',
                "help" => 'h',
                "memory-sync" => 'M',
                "metadata" => 'm',
                "repository" => 'R',
                "rootdir" => 'r',
                "version" => 'V',
                _ => {
                    eprintln!("xbps-dgraph: unrecognized option '--{}'", name);
                    usage(true)
                }
            };
            opts.push((c, val));
        } else {
            let chars: Vec<char> = a[1..].chars().collect();
            let mut i = 0;
            while i < chars.len() {
                let c = chars[i];
                if matches!(c, 'C' | 'c' | 'r') && i + 1 < chars.len() {
                    opts.push((c, Some(chars[i + 1..].iter().collect())));
                    break;
                }
                opts.push((c, None));
                i += 1;
            }
        }
        for (c, val) in opts {
            let mut need = |val: Option<String>| -> String {
                val.or_else(|| it.next()).unwrap_or_else(|| {
                    eprintln!("xbps-dgraph: option requires an argument -- '{}'", c);
                    usage(true)
                })
            };
            match c {
                'C' => confdir = Some(need(val)),
                'c' => conf_file = Some(need(val)),
                'r' => rootdir = Some(need(val)),
                'd' => debug = true,
                'f' => {
                    opmode = true;
                    fulldepgraph = true;
                }
                'g' => generate_conf_file(),
                'h' => usage(false),
                'M' => {} // memory sync: remote repositories are not supported anyway
                'm' => opmode = true,
                'R' => {
                    opmode = true;
                    repomode = true;
                }
                // C declares 'V' in shortopts but handles 'v', so -V prints
                // usage there; printing the version is the intended behaviour.
                'V' => {
                    println!("{}", XBPS_RELVER);
                    std::process::exit(0);
                }
                _ => {
                    eprintln!("xbps-dgraph: invalid option -- '{}'", c);
                    usage(true)
                }
            }
        }
    }

    if positional.is_empty() && !opmode {
        usage(true);
    }
    let Some(pkg) = positional.first().cloned() else { usage(true) };

    // xbps_init(): rootdir / confdir / metadir
    let cwd = std::env::current_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let mut root = rootdir.unwrap_or_else(|| "/".into());
    if !root.starts_with('/') {
        root = format!("{}/{}", cwd, root);
    }
    let root_trim = if root == "/" { "" } else { root.trim_end_matches('/') };
    let metadir = format!("{}/var/db/xbps", root_trim);
    let confdir = match confdir {
        Some(c) if c.starts_with('/') => c,
        Some(c) => format!("{}/{}", root_trim, c),
        None => format!("{}/etc/xbps.d", root_trim),
    };
    if debug {
        eprintln!("[DEBUG] rootdir={}", root);
        eprintln!("[DEBUG] metadir={}", metadir);
        eprintln!("[DEBUG] confdir={}", confdir);
    }

    let conf_file = conf_file.unwrap_or_else(|| DGRAPH_CFFILE.into());
    let confd = match Value::from_file(&conf_file) {
        Ok(v) => v.into_dictionary().unwrap_or_else(|| die(&format!("cannot read conf file `{}'", conf_file), None)),
        Err(e) => match e.as_io() {
            Some(ioe) if ioe.kind() == std::io::ErrorKind::NotFound => create_defconf(),
            _ => die(&format!("cannot read conf file `{}'", conf_file), None),
        },
    };

    let pkgdb = load_pkgdb(&metadir);
    let src: Source = if repomode {
        load_rpool(&root, &confdir, debug)
    } else {
        match pkgdb {
            Some(ref db) => Source { pkgs: db.pkgs.clone() },
            None => Source { pkgs: Vec::new() },
        }
    };

    let Some(plistd) = src.get_pkg(&pkg).cloned() else {
        let enoent = std::io::Error::from_raw_os_error(libc::ENOENT);
        die(&format!("cannot find `{}' package", pkg), Some(&enoent))
    };

    let pkgver = dstr(&plistd, "pkgver").unwrap_or("").to_string();
    let mut out = String::new();
    out.push_str(&format!("/* Graph created for {} by xbps-graph {} */\n\n", pkgver, XBPS_RELVER));
    out.push_str("digraph pkg_dictionary {\n");
    out.push_str(&format!("\tgraph [{}", conf_section(&confd, "graph")));
    if fulldepgraph {
        out.push_str(&format!(
            ",label=\"[XBPS] {} full dependency graph [{}]\"];\n",
            pkgver,
            if repomode { "repo" } else { "pkgdb" }
        ));
    } else {
        out.push_str(&format!(",label=\"[XBPS] {} metadata properties\"];\n", pkgver));
    }
    out.push_str(&format!("\tedge [{}];\n", conf_section(&confd, "edge")));
    out.push_str(&format!("\tnode [{}];\n", conf_section(&confd, "node")));

    if fulldepgraph {
        let rdeps = match fulldeptree(&src, &plistd, repomode) {
            Ok(r) => r,
            Err(msg) => {
                if debug {
                    eprintln!("[DEBUG] {}", msg);
                }
                die("package depends on missing dependencies\n", None)
            }
        };
        fulldeptree_graph(&mut out, &src, pkgdb.as_ref(), &plistd, &rdeps, repomode);
    } else {
        out.push_str("\tmain [");
        let sub = confd.get("node-sub").and_then(|v| v.as_dictionary()).cloned().unwrap_or_default();
        if let Some(s) = dstr(&sub, "main-style") {
            out.push_str(&format!("style={},", s));
        }
        if let Some(s) = dstr(&sub, "main-fillcolor") {
            out.push_str(&format!("fillcolor=\"{}\",", s));
        }
        out.push_str("label=\"Dictionary\"];\n");
        let mut plistd = plistd.clone();
        let revdeps = if repomode {
            src.repo_revdeps(&pkg, &plistd)
        } else {
            pkg_name(&pkgver).map(|n| src.pkgdb_revdeps(&n)).unwrap_or_default()
        };
        if !revdeps.is_empty() {
            plistd.insert(
                "requiredby".into(),
                Value::Array(revdeps.into_iter().map(Value::String).collect()),
            );
        }
        metadata_graph(&mut out, &plistd, &sub);
    }
    out.push_str("}\n");

    let stdout = std::io::stdout();
    let mut lock = stdout.lock();
    let _ = lock.write_all(out.as_bytes());
    let _ = lock.flush();
    std::process::exit(0);
}
