//! nula-which: o `which` do GNU (2.25) em Rust.
use std::ffi::CString;
use std::io::{BufRead, Write};

const HELP: &str = "Usage: which [options] [--] COMMAND [...]
Write the full path of COMMAND(s) to standard output.

  --version, -[vV] Print version and exit successfully.
  --help,          Print this help and exit successfully.
  --skip-dot       Skip directories in PATH that start with a dot.
  --skip-tilde     Skip directories in PATH that start with a tilde.
  --show-dot       Don't expand a dot to current directory in output.
  --show-tilde     Output a tilde for HOME directory for non-root.
  --tty-only       Stop processing options on the right if not on tty.
  --all, -a        Print all matches in PATH, not just the first
  --read-alias, -i Read list of aliases from stdin.
  --skip-alias     Ignore option --read-alias; don't read stdin.
  --read-functions Read shell functions from stdin.
  --skip-functions Ignore option --read-functions; don't read stdin.

Recommended use is to write the output of (alias; declare -f) to standard
input, so that which can show aliases and shell functions. See which(1) for
examples.

If the options --read-alias and/or --read-functions are specified then the
output can be a full alias or function definition, optionally followed by
the full path of each command used inside of those.

Report bugs to <which-bugs@gnu.org>.
";

const VERSION: &str = "GNU which v2.25, Copyright (C) 1999 - 2024 Carlo Wood.
GNU which comes with ABSOLUTELY NO WARRANTY;
This program is free software; your freedom to use, change
and distribute this program is protected by the GPL.
";

#[derive(Default)]
struct Opt {
    skip_dot: bool,
    skip_tilde: bool,
    show_dot: bool,
    show_tilde: bool,
    all: bool,
    read_alias: bool,
    read_functions: bool,
}

struct Ctx {
    o: Opt,
    home: String,
    cwd: String,
    uid: libc::uid_t,
    gid: libc::gid_t,
    groups: Vec<libc::gid_t>,
}

impl Ctx {
    /// Arquivo comum que o usuário efetivo pode executar (mesma regra do which.c).
    fn executable(&self, path: &str) -> bool {
        let c = match CString::new(path) {
            Ok(c) => c,
            Err(_) => return false,
        };
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        if unsafe { libc::stat(c.as_ptr(), &mut st) } != 0 {
            return false;
        }
        if st.st_mode & libc::S_IFMT != libc::S_IFREG {
            return false;
        }
        let m = st.st_mode;
        if self.uid == 0 {
            return m & 0o111 != 0;
        }
        if st.st_uid == self.uid {
            return m & 0o100 != 0;
        }
        if st.st_gid == self.gid || self.groups.contains(&st.st_gid) {
            return m & 0o010 != 0;
        }
        m & 0o001 != 0
    }

    fn tilde(&self, p: String) -> String {
        if self.o.show_tilde && self.uid != 0 && !self.home.is_empty() && self.home != "/" {
            if let Some(rest) = p.strip_prefix(&self.home) {
                if rest.is_empty() || rest.starts_with('/') {
                    return format!("~{}", rest);
                }
            }
        }
        p
    }

    /// Devolve todos (ou o primeiro) caminhos achados pra um comando.
    fn find(&self, cmd: &str, path: &str) -> Vec<String> {
        let mut out = Vec::new();
        if cmd.contains('/') {
            let full = if cmd.starts_with('/') { cmd.to_string() } else { format!("{}/{}", self.cwd, cmd.trim_start_matches("./")) };
            if self.executable(&full) {
                let shown = if cmd.starts_with('/') || self.o.show_dot { cmd.to_string() } else { full };
                out.push(self.tilde(shown));
            }
            return out;
        }
        for el in path.split(':') {
            let el = if el.is_empty() { "." } else { el };
            if self.o.skip_dot && el.starts_with('.') {
                continue;
            }
            let is_tilde = el.starts_with('~') || (!self.home.is_empty() && self.home != "/" && el.starts_with(&self.home) && self.uid != 0);
            if self.o.skip_tilde && is_tilde {
                continue;
            }
            let dir = if let Some(r) = el.strip_prefix('~') { format!("{}{}", self.home, r) } else { el.to_string() };
            let real_dir = if dir.starts_with('/') {
                dir.clone()
            } else if dir == "." {
                self.cwd.clone()
            } else {
                format!("{}/{}", self.cwd, dir.trim_start_matches("./"))
            };
            let full = format!("{}/{}", real_dir.trim_end_matches('/'), cmd);
            if !self.executable(&full) {
                continue;
            }
            let shown = if self.o.show_dot && el.starts_with('.') {
                format!("{}/{}", el.trim_end_matches('/'), cmd)
            } else {
                full
            };
            out.push(self.tilde(shown));
            if !self.o.all {
                break;
            }
        }
        out
    }
}

struct Alias {
    name: String,
    line: String,
    value: String,
}

fn parse_alias(line: &str) -> Option<Alias> {
    let l = line.trim_end();
    let body = l.strip_prefix("alias ").unwrap_or(l);
    let (name, val) = body.split_once('=')?;
    if name.is_empty() || name.contains(' ') {
        return None;
    }
    let v = val.trim();
    let v = v.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')).or_else(|| v.strip_prefix('"').and_then(|x| x.strip_suffix('"'))).unwrap_or(v);
    Some(Alias { name: name.to_string(), line: l.to_string(), value: v.replace("'\\''", "'") })
}

/// Saída de `declare -f`: "nome () " numa linha, depois o corpo até "}" na coluna 0.
fn parse_functions(lines: &[String]) -> Vec<(String, Vec<String>)> {
    let mut fs = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i].trim_end();
        let head = l.strip_suffix("()").or_else(|| l.strip_suffix("() ")).map(|s| s.trim_end());
        if let Some(name) = head.filter(|n| !n.is_empty() && !n.contains(' ')).or_else(|| {
            l.strip_prefix("function ").map(|s| s.trim_end_matches(|c| c == '(' || c == ')' || c == ' ' || c == '{'))
        }) {
            let mut body = vec![lines[i].clone()];
            i += 1;
            while i < lines.len() {
                body.push(lines[i].clone());
                if lines[i].starts_with('}') {
                    break;
                }
                i += 1;
            }
            fs.push((name.to_string(), body));
        }
        i += 1;
    }
    fs
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut o = Opt::default();
    let mut skip_alias = false;
    let mut skip_functions = false;
    let mut i = 1;
    let tty = unsafe { libc::isatty(1) } == 1;
    let mut stdout = std::io::stdout().lock();
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--" {
            i += 1;
            break;
        }
        if !a.starts_with('-') || a == "-" {
            break;
        }
        match a {
            "--version" | "-v" | "-V" => {
                let _ = stdout.write_all(VERSION.as_bytes());
                std::process::exit(0);
            }
            "--help" => {
                let _ = stdout.write_all(HELP.as_bytes());
                std::process::exit(0);
            }
            "--skip-dot" => o.skip_dot = true,
            "--skip-tilde" => o.skip_tilde = true,
            "--show-dot" => o.show_dot = true,
            "--show-tilde" => o.show_tilde = true,
            "--all" | "-a" => o.all = true,
            "--read-alias" | "-i" => o.read_alias = true,
            "--skip-alias" => skip_alias = true,
            "--read-functions" => o.read_functions = true,
            "--skip-functions" => skip_functions = true,
            "--tty-only" => {
                if !tty {
                    // ignora as opções à direita
                    i += 1;
                    while i < args.len() && args[i].starts_with('-') {
                        if args[i] == "--" {
                            i += 1;
                            break;
                        }
                        i += 1;
                    }
                    break;
                }
            }
            _ => {
                // opções curtas juntas, ex.: -ai
                if !a.starts_with("--") && a[1..].chars().all(|c| "avVi".contains(c)) {
                    for c in a[1..].chars() {
                        match c {
                            'a' => o.all = true,
                            'i' => o.read_alias = true,
                            _ => {
                                let _ = stdout.write_all(VERSION.as_bytes());
                                std::process::exit(0);
                            }
                        }
                    }
                } else {
                    let _ = writeln!(std::io::stderr(), "which: unrecognized option '{}'", a);
                    let _ = std::io::stderr().write_all(HELP.as_bytes());
                    std::process::exit(255);
                }
            }
        }
        i += 1;
    }
    if skip_alias {
        o.read_alias = false;
    }
    if skip_functions {
        o.read_functions = false;
    }
    let cmds: Vec<String> = args[i..].to_vec();
    if cmds.is_empty() {
        let _ = std::io::stderr().write_all(HELP.as_bytes());
        std::process::exit(255);
    }
    let uid = unsafe { libc::geteuid() };
    let gid = unsafe { libc::getegid() };
    let n = unsafe { libc::getgroups(0, std::ptr::null_mut()) };
    let mut groups = vec![0 as libc::gid_t; n.max(0) as usize];
    if n > 0 {
        unsafe { libc::getgroups(n, groups.as_mut_ptr()) };
    }
    let home = std::env::var("HOME").unwrap_or_default().trim_end_matches('/').to_string();
    let cwd = std::env::current_dir().map(|p| p.display().to_string()).unwrap_or_else(|_| ".".into());
    let ctx = Ctx { o, home, cwd, uid, gid, groups };
    let path = std::env::var("PATH").unwrap_or_default();

    let mut aliases = Vec::new();
    let mut funcs = Vec::new();
    if ctx.o.read_alias || ctx.o.read_functions {
        let lines: Vec<String> = std::io::stdin().lock().lines().map_while(Result::ok).collect();
        if ctx.o.read_alias {
            aliases = lines.iter().filter_map(|l| parse_alias(l)).collect();
        }
        if ctx.o.read_functions {
            funcs = parse_functions(&lines);
        }
    }

    let mut fails = 0;
    for c in &cmds {
        let mut found = false;
        if let Some(a) = aliases.iter().find(|a| &a.name == c) {
            let _ = writeln!(stdout, "{}", a.line);
            found = true;
            let first = a.value.split_whitespace().next().unwrap_or("");
            if !first.is_empty() {
                for p in ctx.find(first, &path) {
                    let _ = writeln!(stdout, "\t{}", p);
                }
            }
            if !ctx.o.all {
                continue;
            }
        }
        if let Some((_, body)) = funcs.iter().find(|(n, _)| n == c) {
            for l in body {
                let _ = writeln!(stdout, "{}", l);
            }
            found = true;
            if !ctx.o.all {
                continue;
            }
        }
        let r = ctx.find(c, &path);
        for p in &r {
            let _ = writeln!(stdout, "{}", p);
        }
        if r.is_empty() && !found {
            let _ = stdout.flush();
            let _ = writeln!(std::io::stderr(), "which: no {} in ({})", c, path);
            fails += 1;
        }
    }
    let _ = stdout.flush();
    std::process::exit(fails);
}
