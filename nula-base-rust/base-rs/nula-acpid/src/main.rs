//! nula-acpid: daemon de eventos ACPI (compatível com acpid 2.0.34) em Rust.
//! Fontes de evento: arquivo (/proc/acpi/event ou -e), netlink genérico
//! (família acpi_event) e camada de input (/dev/input/event*).
// Saída sem panic: o C ignora erro de escrita (stdout/stderr cheio ou fechado); o print! da std
// daria panic, que no perfil enxuto (panic=immediate-abort) vira SIGILL.

macro_rules! println { ($($t:tt)*) => {{ use std::io::Write as _; let _ = writeln!(std::io::stdout(), $($t)*); }} }

macro_rules! eprintln { ($($t:tt)*) => {{ use std::io::Write as _; let _ = writeln!(std::io::stderr(), $($t)*); }} }
mod tabela;

use regex_lite::Regex;
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::fs;
use std::io::{Read, Write};
use std::mem::{size_of, zeroed};
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::io::{AsRawFd, RawFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::{AtomicI32, Ordering};

const VERSION: &str = "acpid-2.0.34";

static SIGPIPE_W: AtomicI32 = AtomicI32::new(-1);
static LAST_SIG: AtomicI32 = AtomicI32::new(0);

extern "C" fn on_sig(s: i32) {
    LAST_SIG.store(s, Ordering::SeqCst);
    let fd = SIGPIPE_W.load(Ordering::SeqCst);
    if fd >= 0 {
        let b = s as u8;
        unsafe { libc::write(fd, &b as *const u8 as *const libc::c_void, 1) };
    }
}

struct Cfg {
    confdir: String,
    clientmax: usize,
    debug: u32,
    eventfile: String,
    foreground: bool,
    logevents: bool,
    socketgroup: Option<String>,
    socketmode: u32,
    socketfile: String,
    nosocket: bool,
    pidfile: String,
    lockfile: String,
    netlink: bool,
    dropaction: String,
    tpmutefix: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Lvl {
    Err,
    Info,
    Debug,
}

struct Log {
    fg: bool,
}

impl Log {
    fn log(&self, l: Lvl, m: &str) {
        if self.fg {
            eprintln!("{}", m);
        } else {
            let pri = match l {
                Lvl::Err => libc::LOG_ERR,
                Lvl::Info => libc::LOG_INFO,
                Lvl::Debug => libc::LOG_DEBUG,
            };
            let c = CString::new(m.replace('\0', "")).unwrap();
            let f = CString::new("%s").unwrap();
            unsafe { libc::syslog(pri, f.as_ptr(), c.as_ptr()) };
        }
    }
}

enum Kind {
    Cmd(String),
    Client(UnixStream, bool),
}

struct Rule {
    origin: String,
    re: Option<Regex>,
    kind: Kind,
}

fn errstr(e: &std::io::Error) -> String {
    e.to_string().split(" (os error").next().unwrap_or("").to_string()
}

fn plural(n: usize) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

/// Converte uma regex POSIX estendida (regcomp REG_EXTENDED) para a sintaxe do crate regex.
fn posix_to_rust(p: &str) -> String {
    let mut out = String::new();
    let cs: Vec<char> = p.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c == '[' {
            // classe: copia até o ']' de fechamento, traduzindo [:classes:]
            let mut j = i + 1;
            out.push('[');
            if j < cs.len() && cs[j] == '^' {
                out.push('^');
                j += 1;
            }
            if j < cs.len() && cs[j] == ']' {
                out.push_str("\\]");
                j += 1;
            }
            while j < cs.len() && cs[j] != ']' {
                if cs[j] == '[' && j + 1 < cs.len() && cs[j + 1] == ':' {
                    if let Some(end) = (j + 2..cs.len().saturating_sub(1)).find(|&k| cs[k] == ':' && cs[k + 1] == ']') {
                        let name: String = cs[j..end + 2].iter().collect();
                        out.push_str(&name);
                        j = end + 2;
                        continue;
                    }
                }
                if matches!(cs[j], '\\' | '[' | '&' | '~' | '-' if cs[j] != '-') {
                    out.push('\\');
                }
                out.push(cs[j]);
                j += 1;
            }
            out.push(']');
            i = j + 1;
            continue;
        }
        if c == '\\' && i + 1 < cs.len() {
            let n = cs[i + 1];
            if n.is_ascii_alphanumeric() {
                // em ERE, \x literal para letras sem significado especial
                out.push_str(&regex_lite::escape(&n.to_string()));
            } else {
                out.push('\\');
                out.push(n);
            }
            i += 2;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

fn valid_name(n: &str) -> bool {
    !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn load_rules(cfg: &Cfg, log: &Log) -> Vec<Rule> {
    let mut rules = Vec::new();
    let rd = match fs::read_dir(&cfg.confdir) {
        Ok(r) => r,
        Err(e) => {
            log.log(Lvl::Err, &format!("opendir({}): {}", cfg.confdir, errstr(&e)));
            return rules;
        }
    };
    // mesma ordem do readdir, como o acpid
    for ent in rd.flatten() {
        let name = ent.file_name().to_string_lossy().into_owned();
        let path = format!("{}/{}", cfg.confdir, name);
        if !valid_name(&name) {
            if cfg.debug > 0 {
                log.log(Lvl::Debug, &format!("skipping conf file {}", path));
            }
            continue;
        }
        let md = match fs::metadata(&path) {
            Ok(m) => m,
            Err(e) => {
                log.log(Lvl::Err, &format!("fstatat({}): {}", path, errstr(&e)));
                continue;
            }
        };
        if !md.is_file() {
            if cfg.debug > 0 {
                log.log(Lvl::Debug, &format!("skipping non-file {}", path));
            }
            continue;
        }
        if cfg.debug > 0 {
            log.log(Lvl::Debug, &format!("parsing conf file {}", path));
        }
        let text = match fs::read(&path) {
            Ok(t) => String::from_utf8_lossy(&t).into_owned(),
            Err(e) => {
                log.log(Lvl::Err, &format!("fopen({}): {}", path, errstr(&e)));
                continue;
            }
        };
        let mut event: Option<String> = None;
        let mut action: Option<String> = None;
        let mut bad = false;
        for (ln, line) in text.lines().enumerate() {
            let l = line.trim_start();
            if l.is_empty() || l.starts_with('#') {
                continue;
            }
            let (k, v) = match l.split_once('=') {
                Some((k, v)) if !k.is_empty() && !v.is_empty() => (k, v),
                _ => {
                    log.log(Lvl::Err, &format!("can't parse {} at line {}", path, ln + 1));
                    continue;
                }
            };
            let k: String = k.chars().take(63).collect();
            let v: String = v.chars().take(255).collect();
            let k = k.trim_end();
            let v = v.trim();
            if cfg.debug > 2 {
                log.log(Lvl::Debug, &format!("    key=\"{}\" val=\"{}\"", k, v));
            }
            if k.eq_ignore_ascii_case("event") {
                event = Some(v.to_string());
            } else if k.eq_ignore_ascii_case("action") {
                action = Some(v.to_string());
            } else {
                log.log(Lvl::Err, &format!("unknown option '{}' in {} at line {}", k, path, ln + 1));
            }
        }
        let (ev, ac) = match (event, action) {
            (Some(e), Some(a)) => (e, a),
            _ => {
                if cfg.debug > 0 {
                    log.log(Lvl::Debug, &format!("skipping incomplete file {}", path));
                }
                continue;
            }
        };
        if let Some(x) = bad_escape(&ac) {
            log.log(Lvl::Err, &format!("invalid escape \"%{}\"", x));
            log.log(Lvl::Err, &format!("can't load file {}", path));
            continue;
        }
        let re = match Regex::new(&posix_to_rust(&ev)) {
            Ok(r) => r,
            Err(e) => {
                log.log(Lvl::Err, &format!("regcomp(): {}", e));
                bad = true;
                Regex::new("$^").unwrap()
            }
        };
        if bad {
            log.log(Lvl::Err, &format!("can't load file {}", path));
            continue;
        }
        rules.push(Rule { origin: path, re: Some(re), kind: Kind::Cmd(ac) });
    }
    let n = rules.len();
    log.log(Lvl::Info, &format!("{} rule{} loaded", n, plural(n)));
    rules
}

fn bad_escape(a: &str) -> Option<char> {
    let mut it = a.chars();
    while let Some(c) = it.next() {
        if c == '%' {
            match it.next() {
                Some('e') | Some('%') | None => {}
                Some(x) => return Some(x),
            }
        }
    }
    None
}

fn expand(action: &str, event: &str, log: &Log) -> String {
    let mut out = String::new();
    let mut it = action.chars().peekable();
    while let Some(c) = it.next() {
        if c == '%' {
            match it.next() {
                Some('e') => out.push_str(event),
                Some('%') => out.push('%'),
                Some(x) => {
                    log.log(Lvl::Err, &format!("invalid escape \"%{}\"", x));
                    out.push('%');
                    out.push(x);
                }
                None => out.push('%'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn run_action(cmd: &str, log: &Log, cfg: &Cfg) {
    let c_sh = CString::new("/bin/sh").unwrap();
    let a0 = CString::new("sh").unwrap();
    let a1 = CString::new("-c").unwrap();
    let a2 = match CString::new(cmd) {
        Ok(c) => c,
        Err(_) => return,
    };
    let _ = std::io::stderr().flush();
    let pid = unsafe { libc::fork() };
    if pid < 0 {
        log.log(Lvl::Err, &format!("fork(): {}", errstr(&std::io::Error::last_os_error())));
        return;
    }
    if pid == 0 {
        unsafe {
            // filho: sinais padrão, sem máscara, e roda o shell
            let mut set: libc::sigset_t = zeroed();
            libc::sigemptyset(&mut set);
            libc::sigprocmask(libc::SIG_SETMASK, &set, std::ptr::null_mut());
            for s in [libc::SIGHUP, libc::SIGTERM, libc::SIGINT, libc::SIGQUIT, libc::SIGPIPE, libc::SIGCHLD] {
                libc::signal(s, libc::SIG_DFL);
            }
            libc::execl(c_sh.as_ptr(), a0.as_ptr(), a1.as_ptr(), a2.as_ptr(), std::ptr::null::<libc::c_char>());
            let e = std::io::Error::last_os_error();
            log.log(Lvl::Err, &format!("execl(): {}", errstr(&e)));
            libc::_exit(1);
        }
    }
    let mut st = 0;
    loop {
        let r = unsafe { libc::waitpid(pid, &mut st, 0) };
        if r == pid || (r < 0 && std::io::Error::last_os_error().raw_os_error() != Some(libc::EINTR)) {
            break;
        }
    }
    if cfg.logevents {
        if libc::WIFEXITED(st) {
            log.log(Lvl::Info, &format!("action exited with status {}", libc::WEXITSTATUS(st)));
        } else if libc::WIFSIGNALED(st) {
            log.log(Lvl::Info, &format!("action exited on signal {}", libc::WTERMSIG(st)));
        }
    }
}

struct D {
    cfg: Cfg,
    log: Log,
    rules: Vec<Rule>,
    nonroot_clients: usize,
}

impl D {
    fn handle_event(&mut self, ev: &str, src: &str) -> bool {
        let (pre_recv, pre_done, pre_lock) = match src {
            "input" => ("received input layer event", "completed input layer event", "lockfile present, not processing input layer event"),
            "netlink" => ("received netlink event", "completed netlink event", "lockfile present, not processing netlink event"),
            _ => ("procfs received event", "procfs completed event", "lockfile present, not processing event"),
        };
        if std::path::Path::new(&self.cfg.lockfile).exists() {
            if self.cfg.logevents {
                self.log.log(Lvl::Info, &format!("{} \"{}\"", pre_lock, ev));
            }
            return false;
        }
        if self.cfg.logevents {
            self.log.log(Lvl::Info, &format!("{} \"{}\"", pre_recv, ev));
        }
        // bloqueia sinais enquanto as regras rodam (como o acpid: "rule lock")
        let mut set: libc::sigset_t = unsafe { zeroed() };
        let mut old: libc::sigset_t = unsafe { zeroed() };
        unsafe {
            libc::sigemptyset(&mut set);
            for s in [libc::SIGHUP, libc::SIGTERM, libc::SIGINT, libc::SIGQUIT] {
                libc::sigaddset(&mut set, s);
            }
            libc::sigprocmask(libc::SIG_BLOCK, &set, &mut old);
        }
        let mut nmatch = 0usize;
        let mut i = 0;
        while i < self.rules.len() {
            let matched = match &self.rules[i].re {
                Some(re) => re.is_match(ev),
                None => true,
            };
            if !matched {
                if self.cfg.debug > 2 {
                    self.log.log(Lvl::Debug, &format!("rule from {} did not match", self.rules[i].origin));
                }
                i += 1;
                continue;
            }
            nmatch += 1;
            if self.cfg.logevents {
                self.log.log(Lvl::Info, &format!("rule from {} matched", self.rules[i].origin));
            }
            let origin = self.rules[i].origin.clone();
            match &mut self.rules[i].kind {
                Kind::Cmd(a) => {
                    if *a == self.cfg.dropaction {
                        if self.cfg.logevents {
                            self.log.log(Lvl::Info, "event dropped");
                        }
                        break;
                    }
                    let a = a.clone();
                    let exp = expand(&a, ev, &self.log);
                    if self.cfg.debug > 1 {
                        self.log.log(Lvl::Debug, &format!("expanded \"{}\" -> \"{}\"", a, exp));
                    }
                    if self.cfg.logevents {
                        self.log.log(Lvl::Info, &format!("executing action \"{}\"", exp));
                    }
                    run_action(&exp, &self.log, &self.cfg);
                    // como o acpid: um SIGTERM que chegou durante a ação encerra já
                    let mut pend: libc::sigset_t = unsafe { zeroed() };
                    unsafe { libc::sigpending(&mut pend) };
                    if [libc::SIGTERM, libc::SIGINT, libc::SIGQUIT].iter().any(|&s| unsafe { libc::sigismember(&pend, s) } == 1) {
                        return true;
                    }
                }
                Kind::Client(s, root) => {
                    if self.cfg.logevents {
                        self.log.log(Lvl::Info, &format!("notifying client {}", origin));
                    }
                    let msg = format!("{}\n", ev);
                    let r = unsafe { libc::send(s.as_raw_fd(), msg.as_ptr() as *const libc::c_void, msg.len(), libc::MSG_NOSIGNAL | libc::MSG_DONTWAIT) };
                    if r < 0 || (r as usize) < msg.len() {
                        let root = *root;
                        if self.cfg.debug > 0 {
                            self.log.log(Lvl::Debug, &format!("client {} has disconnected", origin));
                        }
                        self.rules.remove(i);
                        if !root {
                            self.nonroot_clients = self.nonroot_clients.saturating_sub(1);
                        }
                        continue;
                    }
                }
            }
            i += 1;
        }
        unsafe { libc::sigprocmask(libc::SIG_SETMASK, &old, std::ptr::null_mut()) };
        if self.cfg.logevents {
            self.log.log(Lvl::Info, &format!("{} total rule{} matched", nmatch, plural(nmatch)));
            self.log.log(Lvl::Info, &format!("{} \"{}\"", pre_done, ev));
        }
        false
    }

    fn reload(&mut self) {
        let clients: Vec<Rule> = self.rules.drain(..).filter(|r| matches!(r.kind, Kind::Client(..))).collect();
        if self.cfg.debug > 2 {
            self.log.log(Lvl::Debug, "cleaning up rules");
        }
        self.rules = load_rules(&self.cfg, &self.log);
        self.rules.extend(clients);
    }

    fn accept(&mut self, l: &UnixListener) {
        let (s, _) = match l.accept() {
            Ok(x) => x,
            Err(e) => {
                self.log.log(Lvl::Err, &format!("can't accept client: {}", errstr(&e)));
                return;
            }
        };
        let mut cr: libc::ucred = unsafe { zeroed() };
        let mut len = size_of::<libc::ucred>() as u32;
        unsafe { libc::getsockopt(s.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, &mut cr as *mut _ as *mut libc::c_void, &mut len) };
        let root = cr.uid == 0;
        if !root && self.nonroot_clients >= self.cfg.clientmax {
            self.log.log(Lvl::Err, &format!("too many non-root clients, refusing {}[{}:{}]", cr.pid, cr.uid, cr.gid));
            return;
        }
        if !root {
            self.nonroot_clients += 1;
        }
        let who = format!("{}[{}:{}]", cr.pid, cr.uid, cr.gid);
        if self.cfg.debug > 0 {
            self.log.log(Lvl::Debug, &format!("client connected from {}", who));
        }
        let _ = s.set_nonblocking(true);
        self.rules.push(Rule { origin: who, re: None, kind: Kind::Client(s, root) });
        let n = self.rules.iter().filter(|r| matches!(r.kind, Kind::Client(..))).count();
        if self.cfg.debug > 0 {
            self.log.log(Lvl::Debug, &format!("{} client rule{} loaded", n, plural(n)));
        }
    }
}

// ---------------- netlink genérico (família acpi_event) ----------------
const GENL_ID_CTRL: u16 = 0x10;
const CTRL_CMD_GETFAMILY: u8 = 3;
const CTRL_ATTR_FAMILY_ID: u16 = 1;
const CTRL_ATTR_FAMILY_NAME: u16 = 2;
const CTRL_ATTR_MCAST_GROUPS: u16 = 7;
const CTRL_ATTR_MCAST_GRP_NAME: u16 = 1;
const CTRL_ATTR_MCAST_GRP_ID: u16 = 2;

fn attrs(mut b: &[u8]) -> Vec<(u16, &[u8])> {
    let mut v = Vec::new();
    while b.len() >= 4 {
        let len = u16::from_ne_bytes([b[0], b[1]]) as usize;
        let ty = u16::from_ne_bytes([b[2], b[3]]) & 0x3fff;
        if len < 4 || len > b.len() {
            break;
        }
        v.push((ty, &b[4..len]));
        let al = (len + 3) & !3;
        b = &b[al.min(b.len())..];
    }
    v
}

fn open_netlink(log: &Log) -> Option<RawFd> {
    unsafe {
        let fd = libc::socket(libc::AF_NETLINK, libc::SOCK_RAW | libc::SOCK_CLOEXEC, libc::NETLINK_GENERIC);
        if fd < 0 {
            log.log(Lvl::Err, "cannot open generic netlink socket");
            return None;
        }
        let mut sa: libc::sockaddr_nl = zeroed();
        sa.nl_family = libc::AF_NETLINK as u16;
        if libc::bind(fd, &sa as *const _ as *const libc::sockaddr, size_of::<libc::sockaddr_nl>() as u32) < 0 {
            log.log(Lvl::Err, "Cannot bind netlink socket");
            libc::close(fd);
            return None;
        }
        // CTRL_CMD_GETFAMILY "acpi_event"
        let name = b"acpi_event\0";
        let alen = 4 + name.len();
        let total = 16 + 4 + ((alen + 3) & !3);
        let mut m = vec![0u8; total];
        m[0..4].copy_from_slice(&(total as u32).to_ne_bytes());
        m[4..6].copy_from_slice(&GENL_ID_CTRL.to_ne_bytes());
        m[6..8].copy_from_slice(&(libc::NLM_F_REQUEST as u16).to_ne_bytes());
        m[8..12].copy_from_slice(&1u32.to_ne_bytes());
        m[16] = CTRL_CMD_GETFAMILY;
        m[17] = 1;
        m[20..22].copy_from_slice(&(alen as u16).to_ne_bytes());
        m[22..24].copy_from_slice(&CTRL_ATTR_FAMILY_NAME.to_ne_bytes());
        m[24..24 + name.len()].copy_from_slice(name);
        let mut to: libc::sockaddr_nl = zeroed();
        to.nl_family = libc::AF_NETLINK as u16;
        if libc::sendto(fd, m.as_ptr() as *const libc::c_void, m.len(), 0, &to as *const _ as *const libc::sockaddr, size_of::<libc::sockaddr_nl>() as u32) < 0 {
            log.log(Lvl::Err, "acpid: error talking to the kernel via netlink");
            libc::close(fd);
            return None;
        }
        let mut buf = vec![0u8; 8192];
        let n = libc::recv(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len(), 0);
        if n < 20 {
            log.log(Lvl::Err, "acpid: error talking to the kernel via netlink");
            libc::close(fd);
            return None;
        }
        let ty = u16::from_ne_bytes([buf[4], buf[5]]);
        if ty == libc::NLMSG_ERROR as u16 {
            // família inexistente (kernel sem ACPI ou módulo não carregado)
            log.log(Lvl::Err, "acpid: failed to get acpi_event netlink multicast group");
            libc::close(fd);
            return None;
        }
        let len = (u32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize).min(n as usize);
        let mut group: Option<u32> = None;
        for (t, v) in attrs(&buf[20..len]) {
            if t == CTRL_ATTR_MCAST_GROUPS {
                for (_, g) in attrs(v) {
                    let mut gname = None;
                    let mut gid = None;
                    for (gt, gv) in attrs(g) {
                        if gt == CTRL_ATTR_MCAST_GRP_NAME {
                            gname = Some(CStr::from_bytes_until_nul(gv).map(|c| c.to_string_lossy().into_owned()).unwrap_or_default());
                        } else if gt == CTRL_ATTR_MCAST_GRP_ID && gv.len() >= 4 {
                            gid = Some(u32::from_ne_bytes([gv[0], gv[1], gv[2], gv[3]]));
                        }
                    }
                    if gname.as_deref() == Some("acpi_mc_group") {
                        group = gid;
                    }
                }
            } else if t == CTRL_ATTR_FAMILY_ID {
                // só confirma que é a família certa
            }
        }
        let g = match group {
            Some(g) => g,
            None => {
                log.log(Lvl::Err, "acpid: failed to get acpi_event netlink multicast group");
                libc::close(fd);
                return None;
            }
        };
        if libc::setsockopt(fd, 270 /* SOL_NETLINK */, libc::NETLINK_ADD_MEMBERSHIP, &g as *const u32 as *const libc::c_void, 4) < 0 {
            log.log(Lvl::Err, "Cannot bind netlink socket");
            libc::close(fd);
            return None;
        }
        Some(fd)
    }
}

/// Lê mensagens do netlink e devolve os eventos já formatados.
fn read_netlink(fd: RawFd, log: &Log) -> Vec<String> {
    let mut out = Vec::new();
    let mut buf = vec![0u8; 8192];
    let n = unsafe { libc::recv(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len(), libc::MSG_DONTWAIT) };
    if n < 0 {
        let e = std::io::Error::last_os_error();
        if e.raw_os_error() != Some(libc::EAGAIN) {
            log.log(Lvl::Err, &format!("netlink read error: {} ({})", errstr(&e), e.raw_os_error().unwrap_or(0)));
        }
        return out;
    }
    let mut b = &buf[..n as usize];
    while b.len() >= 16 {
        let len = u32::from_ne_bytes([b[0], b[1], b[2], b[3]]) as usize;
        if len < 16 || len > b.len() {
            log.log(Lvl::Err, &format!("malformed netlink msg, length {}", len));
            break;
        }
        let msg = &b[16..len];
        if msg.len() > 4 {
            for (t, v) in attrs(&msg[4..]) {
                if t == 1 && v.len() >= 44 {
                    // struct acpi_genl_event { char device_class[20]; char bus_id[15]; u32 type; u32 data; }
                    let cls = CStr::from_bytes_until_nul(&v[0..20]).map(|c| c.to_string_lossy().into_owned()).unwrap_or_default();
                    let bus = CStr::from_bytes_until_nul(&v[20..35]).map(|c| c.to_string_lossy().into_owned()).unwrap_or_default();
                    let ty = u32::from_ne_bytes([v[36], v[37], v[38], v[39]]);
                    let data = u32::from_ne_bytes([v[40], v[41], v[42], v[43]]);
                    out.push(format!("{} {} {:08x} {:08x}", cls, bus, ty, data));
                }
            }
        }
        let al = (len + 3) & !3;
        b = &b[al.min(b.len())..];
    }
    out
}

// ---------------- camada de input ----------------
fn input_dir() -> String {
    std::env::var("NULA_ACPID_INPUT_DIR").unwrap_or_else(|_| "/dev/input".into())
}

fn ioc(dir: u64, ty: u64, nr: u64, size: u64) -> u64 {
    (dir << 30) | (size << 16) | (ty << 8) | nr
}

fn bit(b: &[u8], n: usize) -> bool {
    b.get(n / 8).map(|x| x & (1 << (n % 8)) != 0).unwrap_or(false)
}

/// Abre um /dev/input/eventN se ele tiver alguma tecla/switch da tabela.
fn open_input(path: &str, log: &Log, cfg: &Cfg) -> Option<RawFd> {
    let c = CString::new(path).ok()?;
    let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY | libc::O_NONBLOCK | libc::O_CLOEXEC) };
    if fd < 0 {
        return None;
    }
    let md = fs::metadata(path).ok()?;
    let mut name = String::from("?");
    if md.file_type().is_char_device() {
        let mut keys = [0u8; 96];
        let mut sws = [0u8; 8];
        unsafe {
            libc::ioctl(fd, ioc(2, b'E' as u64, 0x20 + 1, keys.len() as u64) as _, keys.as_mut_ptr());
            libc::ioctl(fd, ioc(2, b'E' as u64, 0x20 + 5, sws.len() as u64) as _, sws.as_mut_ptr());
        }
        let useful = tabela::TABELA.iter().any(|&(t, code, _, _)| (t == 1 && bit(&keys, code as usize)) || (t == 5 && bit(&sws, code as usize)));
        if !useful {
            unsafe { libc::close(fd) };
            return None;
        }
        let mut nb = [0u8; 256];
        let r = unsafe { libc::ioctl(fd, ioc(2, b'E' as u64, 0x06, nb.len() as u64) as _, nb.as_mut_ptr()) };
        if r > 0 {
            name = CStr::from_bytes_until_nul(&nb).map(|c| c.to_string_lossy().into_owned()).unwrap_or_default();
        }
    }
    if cfg.debug > 0 {
        log.log(Lvl::Debug, &format!("input layer {} ({}) opened successfully, fd {}", path, name, fd));
    }
    Some(fd)
}

fn read_input(fd: RawFd, cfg: &Cfg, log: &Log) -> (Vec<String>, bool) {
    let mut out = Vec::new();
    let mut buf = [0u8; 24 * 64];
    let n = unsafe { libc::read(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
    if n == 0 {
        return (out, true);
    }
    if n < 0 {
        let e = std::io::Error::last_os_error();
        if e.raw_os_error() == Some(libc::ENODEV) {
            log.log(Lvl::Info, &format!("input device has been disconnected, fd {}", fd));
            return (out, true);
        }
        if e.raw_os_error() != Some(libc::EAGAIN) {
            log.log(Lvl::Err, &format!("input layer read error: {} ({})", errstr(&e), e.raw_os_error().unwrap_or(0)));
        }
        return (out, false);
    }
    for ev in buf[..n as usize].chunks_exact(24) {
        let ty = u16::from_ne_bytes([ev[16], ev[17]]);
        let code = u16::from_ne_bytes([ev[18], ev[19]]);
        let val = i32::from_ne_bytes([ev[20], ev[21], ev[22], ev[23]]);
        if cfg.debug > 2 {
            log.log(Lvl::Debug, &format!("Input Layer:  Type: {}  Code: {}  Value: {}", ty, code, val));
        }
        if cfg.tpmutefix && ty == 1 && code == 113 && val == 2 {
            continue;
        }
        if let Some(&(_, _, _, s)) = tabela::TABELA.iter().find(|&&(t, c, v, _)| t == ty && c == code && v == val) {
            out.push(s.to_string());
        }
    }
    (out, false)
}

// ---------------- principal ----------------
const OPTS: &[(char, &str, &str, bool)] = &[
    ('c', "confdir", "Set the configuration directory.", true),
    ('C', "clientmax", "Set the limit on non-root socket connections.", true),
    ('d', "debug", "Increase debugging level.", false),
    ('e', "eventfile", "Use the specified file for events.", true),
    ('f', "foreground", "Run in the foreground.", false),
    ('l', "logevents", "Log all event activity.", false),
    ('g', "socketgroup", "Set the group on the socket file.", true),
    ('m', "socketmode", "Set the permissions on the socket file.", true),
    ('s', "socketfile", "Use the specified socket file.", true),
    ('S', "nosocket", "Do not listen on a UNIX socket (overrides -s).", false),
    ('p', "pidfile", "Use the specified PID file.", true),
    ('L', "lockfile", "Use the specified lockfile to stop processing.", true),
    ('n', "netlink", "Force netlink/input layer mode. (overrides -e)", false),
    ('r', "dropaction", "Define the pseudo-action to drop an event.", true),
    ('t', "tpmutefix", "Fixup for ThinkPad mute-repeat behaviour.", false),
    ('v', "version", "Print version information.", false),
    ('h', "help", "Print this message.", false),
];

fn usage() -> ! {
    eprintln!("Usage: acpid [OPTIONS]");
    for (c, l, h, _) in OPTS {
        let opt = format!("  -{}, --{}", c, l);
        eprintln!("{:<21}{}", opt, h);
    }
    std::process::exit(1);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let prog = args.first().cloned().unwrap_or_else(|| "acpid".into());
    let mut cfg = Cfg {
        confdir: "/etc/acpi/events".into(),
        clientmax: 256,
        debug: 0,
        eventfile: "/proc/acpi/event".into(),
        foreground: false,
        logevents: false,
        socketgroup: None,
        socketmode: 0o666,
        socketfile: "/var/run/acpid.socket".into(),
        nosocket: false,
        pidfile: "/var/run/acpid.pid".into(),
        lockfile: "/var/lock/acpid".into(),
        netlink: false,
        dropaction: "<drop>".into(),
        tpmutefix: false,
    };
    let mut eventfile_set = false;
    let mut i = 1;
    while i < args.len() {
        let a = args[i].clone();
        i += 1;
        let mut items: Vec<(char, Option<String>)> = Vec::new();
        if let Some(l) = a.strip_prefix("--") {
            let (k, v) = match l.split_once('=') {
                Some((k, v)) => (k, Some(v.to_string())),
                None => (l, None),
            };
            let m: Vec<_> = OPTS.iter().filter(|o| o.1.starts_with(k)).collect();
            let o = OPTS.iter().find(|o| o.1 == k).or(if m.len() == 1 { Some(m[0]) } else { None });
            match o {
                Some(o) => {
                    let v = if o.3 && v.is_none() {
                        if i < args.len() {
                            i += 1;
                            Some(args[i - 1].clone())
                        } else {
                            eprintln!("{}: option '--{}' requires an argument", prog, o.1);
                            usage();
                        }
                    } else {
                        v
                    };
                    items.push((o.0, v));
                }
                None => {
                    eprintln!("{}: unrecognized option '--{}'", prog, k);
                    usage();
                }
            }
        } else if a.starts_with('-') && a.len() > 1 {
            let cs: Vec<char> = a[1..].chars().collect();
            let mut k = 0;
            while k < cs.len() {
                let c = cs[k];
                k += 1;
                match OPTS.iter().find(|o| o.0 == c) {
                    Some(o) if o.3 => {
                        let rest: String = cs[k..].iter().collect();
                        k = cs.len();
                        let v = if !rest.is_empty() {
                            rest
                        } else if i < args.len() {
                            i += 1;
                            args[i - 1].clone()
                        } else {
                            eprintln!("{}: option requires an argument -- '{}'", prog, c);
                            usage();
                        };
                        items.push((c, Some(v)));
                    }
                    Some(_) => items.push((c, None)),
                    None => {
                        eprintln!("{}: invalid option -- '{}'", prog, c);
                        usage();
                    }
                }
            }
        } else {
            usage();
        }
        for (c, v) in items {
            let v = v.unwrap_or_default();
            match c {
                'c' => cfg.confdir = v,
                'C' => cfg.clientmax = v.parse().unwrap_or(0),
                'd' => {
                    cfg.debug += 1;
                }
                'e' => {
                    cfg.eventfile = v;
                    eventfile_set = true;
                }
                'f' => cfg.foreground = true,
                'l' => cfg.logevents = true,
                'g' => cfg.socketgroup = Some(v),
                'm' => cfg.socketmode = u32::from_str_radix(&v, 8).unwrap_or(0o666),
                's' => cfg.socketfile = v,
                'S' => cfg.nosocket = true,
                'p' => cfg.pidfile = v,
                'L' => cfg.lockfile = v,
                'n' => cfg.netlink = true,
                'r' => cfg.dropaction = v,
                't' => cfg.tpmutefix = true,
                'v' => {
                    println!("{}", VERSION);
                    std::process::exit(0);
                }
                _ => usage(),
            }
        }
    }
    let _ = eventfile_set;
    let log = Log { fg: cfg.foreground };
    if !cfg.foreground {
        let ident = CString::new("acpid").unwrap();
        unsafe { libc::openlog(Box::leak(ident.into_boxed_c_str()).as_ptr(), libc::LOG_PID, libc::LOG_DAEMON) };
    }

    // fontes de evento
    let mut evfile: Option<fs::File> = None;
    let mut nlfd: Option<RawFd> = None;
    let mut inputs: HashMap<RawFd, String> = HashMap::new();
    let mut inotify: Option<RawFd> = None;
    let mode;
    if !cfg.netlink {
        match fs::OpenOptions::new().read(true).custom_flags_cloexec().open(&cfg.eventfile) {
            Ok(f) => {
                if cfg.debug > 0 {
                    log.log(Lvl::Debug, "proc fs opened successfully");
                }
                evfile = Some(f);
            }
            Err(_) => {
                if cfg.debug > 0 {
                    log.log(Lvl::Debug, &format!("Deprecated {} was not found.  Trying netlink and the input layer...", cfg.eventfile));
                }
            }
        }
    }
    if evfile.is_some() {
        mode = "proc fs";
    } else {
        // camada de input + inotify para dispositivos novos
        let dir = input_dir();
        let mut found = false;
        if let Ok(rd) = fs::read_dir(&dir) {
            let mut names: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.starts_with("event")).collect();
            names.sort_by_key(|n| n[5..].parse::<u32>().unwrap_or(u32::MAX));
            for n in names {
                let p = format!("{}/{}", dir, n);
                if let Some(fd) = open_input(&p, &log, &cfg) {
                    inputs.insert(fd, p);
                    found = true;
                }
            }
        }
        if !found {
            log.log(Lvl::Info, "cannot open input layer");
        }
        unsafe {
            let ifd = libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK);
            if ifd >= 0 {
                if cfg.debug > 0 {
                    log.log(Lvl::Debug, &format!("inotify fd: {}", ifd));
                }
                let c = CString::new(dir.clone()).unwrap();
                let wd = libc::inotify_add_watch(ifd, c.as_ptr(), libc::IN_CREATE | libc::IN_ATTRIB);
                if wd < 0 {
                    let e = std::io::Error::last_os_error();
                    log.log(Lvl::Err, &format!("inotify_add_watch() failed: {} ({})", errstr(&e), e.raw_os_error().unwrap_or(0)));
                    libc::close(ifd);
                } else {
                    if cfg.debug > 0 {
                        log.log(Lvl::Debug, &format!("inotify wd: {}", wd));
                    }
                    inotify = Some(ifd);
                }
            } else {
                let e = std::io::Error::last_os_error();
                log.log(Lvl::Err, &format!("inotify_init() failed: {} ({})", errstr(&e), e.raw_os_error().unwrap_or(0)));
            }
        }
        nlfd = open_netlink(&log);
        if nlfd.is_some() && cfg.debug > 0 {
            log.log(Lvl::Debug, "netlink opened successfully");
        }
        mode = match (nlfd.is_some(), found) {
            (true, true) => "netlink and the input layer",
            (true, false) => "netlink",
            (false, true) => "the input layer",
            (false, false) => "the input layer",
        };
    }

    // socket UNIX para clientes (acpi_listen)
    let listener = if cfg.nosocket {
        None
    } else {
        let _ = fs::remove_file(&cfg.socketfile);
        match UnixListener::bind(&cfg.socketfile) {
            Ok(l) => {
                let _ = l.set_nonblocking(true);
                if let Err(e) = fs::set_permissions(&cfg.socketfile, fs::Permissions::from_mode(cfg.socketmode)) {
                    log.log(Lvl::Err, &format!("fchmod() on socket {}: {}", cfg.socketfile, errstr(&e)));
                }
                if let Some(g) = &cfg.socketgroup {
                    let cg = CString::new(g.as_str()).unwrap();
                    let gr = unsafe { libc::getgrnam(cg.as_ptr()) };
                    if gr.is_null() {
                        log.log(Lvl::Err, &format!("group {} does not exist", g));
                        std::process::exit(1);
                    }
                    let cp = CString::new(cfg.socketfile.as_str()).unwrap();
                    if unsafe { libc::chown(cp.as_ptr(), u32::MAX, (*gr).gr_gid) } < 0 {
                        log.log(Lvl::Err, &format!("can't chown {}: {}", cfg.socketfile, errstr(&std::io::Error::last_os_error())));
                        std::process::exit(1);
                    }
                }
                Some(l)
            }
            Err(e) => {
                log.log(Lvl::Err, &format!("can't open socket {}: {}", cfg.socketfile, errstr(&e)));
                std::process::exit(1);
            }
        }
    };

    if !cfg.foreground {
        unsafe {
            let pid = libc::fork();
            if pid < 0 {
                log.log(Lvl::Err, &format!("fork: {}", errstr(&std::io::Error::last_os_error())));
                std::process::exit(1);
            }
            if pid > 0 {
                libc::_exit(0);
            }
            if libc::setsid() < 0 {
                log.log(Lvl::Err, &format!("setsid: {}", errstr(&std::io::Error::last_os_error())));
                std::process::exit(1);
            }
            let root = CString::new("/").unwrap();
            libc::chdir(root.as_ptr());
            libc::umask(0);
            let nul = CString::new("/dev/null").unwrap();
            let n = libc::open(nul.as_ptr(), libc::O_RDWR);
            if n >= 0 {
                libc::dup2(n, 0);
                libc::dup2(n, 1);
                libc::dup2(n, 2);
                if n > 2 {
                    libc::close(n);
                }
            }
        }
        if let Err(e) = fs::write(&cfg.pidfile, format!("{}\n", std::process::id())) {
            log.log(Lvl::Err, &format!("can't create pidfile {}: {}", cfg.pidfile, errstr(&e)));
        }
    }

    let mut d = D { rules: Vec::new(), log, cfg, nonroot_clients: 0 };
    d.rules = load_rules(&d.cfg, &d.log);

    // sinais pelo self-pipe
    let mut sp = [0i32; 2];
    unsafe {
        libc::pipe2(sp.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK);
        SIGPIPE_W.store(sp[1], Ordering::SeqCst);
        let mut sa: libc::sigaction = zeroed();
        sa.sa_sigaction = on_sig as *const () as usize;
        for s in [libc::SIGHUP, libc::SIGTERM, libc::SIGINT, libc::SIGQUIT] {
            libc::sigaction(s, &sa, std::ptr::null_mut());
        }
        libc::signal(libc::SIGPIPE, libc::SIG_IGN);
    }
    d.log.log(Lvl::Info, &format!("starting up with {}", mode));
    d.log.log(Lvl::Info, &format!("waiting for events: event logging is {}", if d.cfg.logevents { "on" } else { "off" }));

    let mut pend = Vec::<u8>::new();
    let mut ev_errors = 0;
    loop {
        let mut pfds: Vec<libc::pollfd> = Vec::new();
        let mut tags: Vec<u8> = Vec::new();
        let mut push = |fd: RawFd, tag: u8| {
            pfds.push(libc::pollfd { fd, events: libc::POLLIN, revents: 0 });
            tags.push(tag);
        };
        push(sp[0], b's');
        if let Some(f) = &evfile {
            push(f.as_raw_fd(), b'e');
        }
        if let Some(fd) = nlfd {
            push(fd, b'n');
        }
        if let Some(fd) = inotify {
            push(fd, b'w');
        }
        if let Some(l) = &listener {
            push(l.as_raw_fd(), b'l');
        }
        let input_fds: Vec<RawFd> = inputs.keys().copied().collect();
        for fd in &input_fds {
            push(*fd, b'i');
        }
        let client_fds: Vec<RawFd> = d.rules.iter().filter_map(|r| if let Kind::Client(s, _) = &r.kind { Some(s.as_raw_fd()) } else { None }).collect();
        for fd in &client_fds {
            push(*fd, b'c');
        }
        let r = unsafe { libc::poll(pfds.as_mut_ptr(), pfds.len() as u64, -1) };
        if r < 0 {
            let e = std::io::Error::last_os_error();
            if e.raw_os_error() == Some(libc::EINTR) {
                continue;
            }
            d.log.log(Lvl::Err, &format!("poll(): {}", errstr(&e)));
            break;
        }
        let mut quit = false;
        for (k, p) in pfds.iter().enumerate() {
            if p.revents == 0 {
                continue;
            }
            match tags[k] {
                b's' => {
                    let mut b = [0u8; 16];
                    let n = unsafe { libc::read(sp[0], b.as_mut_ptr() as *mut libc::c_void, 16) };
                    for &s in &b[..n.max(0) as usize] {
                        match s as i32 {
                            libc::SIGHUP => {
                                d.log.log(Lvl::Info, "reloading configuration");
                                d.reload();
                            }
                            _ => quit = true,
                        }
                    }
                }
                b'e' => {
                    let f = evfile.as_mut().unwrap();
                    let mut b = [0u8; 4096];
                    match f.read(&mut b) {
                        Ok(0) => {
                            if !pend.is_empty() {
                                let ev = String::from_utf8_lossy(&pend).into_owned();
                                pend.clear();
                                quit |= d.handle_event(&ev, "proc");
                            }
                            d.log.log(Lvl::Info, "events file connection closed");
                            evfile = None;
                        }
                        Ok(n) => {
                            pend.extend_from_slice(&b[..n]);
                            while let Some(pos) = pend.iter().position(|&c| c == b'\n') {
                                let line: Vec<u8> = pend.drain(..=pos).collect();
                                let ev = String::from_utf8_lossy(&line[..line.len() - 1]).into_owned();
                                if d.handle_event(&ev, "proc") {
                                    quit = true;
                                    break;
                                }
                            }
                            ev_errors = 0;
                        }
                        Err(e) => {
                            if e.kind() != std::io::ErrorKind::Interrupted && e.kind() != std::io::ErrorKind::WouldBlock {
                                d.log.log(Lvl::Err, &format!("read(): {}", errstr(&e)));
                                ev_errors += 1;
                                if ev_errors > 5 {
                                    d.log.log(Lvl::Err, "too many errors reading events file - aborting");
                                    quit = true;
                                }
                            }
                        }
                    }
                }
                b'n' => {
                    for ev in read_netlink(nlfd.unwrap(), &d.log) {
                        quit |= d.handle_event(&ev, "netlink");
                    }
                }
                b'w' => {
                    let mut b = [0u8; 4096];
                    let n = unsafe { libc::read(inotify.unwrap(), b.as_mut_ptr() as *mut libc::c_void, b.len()) };
                    let mut off = 0usize;
                    while n > 0 && off + 16 <= n as usize {
                        let len = u32::from_ne_bytes([b[off + 12], b[off + 13], b[off + 14], b[off + 15]]) as usize;
                        let name = CStr::from_bytes_until_nul(&b[off + 16..off + 16 + len]).map(|c| c.to_string_lossy().into_owned()).unwrap_or_default();
                        off += 16 + len;
                        if name.starts_with("event") {
                            let p = format!("{}/{}", input_dir(), name);
                            if inputs.values().any(|v| *v == p) {
                                continue;
                            }
                            if d.cfg.debug > 0 {
                                d.log.log(Lvl::Debug, &format!("inotify about to open: {}", p));
                            }
                            if let Some(fd) = open_input(&p, &d.log, &d.cfg) {
                                inputs.insert(fd, p);
                            }
                        }
                    }
                }
                b'l' => d.accept(listener.as_ref().unwrap()),
                b'c' => {
                    // cliente fechou (ou mandou algo, que o acpid ignora)
                    let mut b = [0u8; 256];
                    let n = unsafe { libc::recv(p.fd, b.as_mut_ptr() as *mut libc::c_void, b.len(), libc::MSG_DONTWAIT) };
                    if n == 0 || (n < 0 && std::io::Error::last_os_error().raw_os_error() != Some(libc::EAGAIN)) {
                        if let Some(pos) = d.rules.iter().position(|r| matches!(&r.kind, Kind::Client(s, _) if s.as_raw_fd() == p.fd)) {
                            let r = d.rules.remove(pos);
                            if let Kind::Client(_, root) = r.kind {
                                if !root {
                                    d.nonroot_clients = d.nonroot_clients.saturating_sub(1);
                                }
                            }
                            if d.cfg.debug > 0 {
                                d.log.log(Lvl::Debug, &format!("client {} has disconnected", r.origin));
                            }
                        }
                    }
                }
                b'i' => {
                    let fd = p.fd;
                    let (evs, gone) = read_input(fd, &d.cfg, &d.log);
                    for ev in evs {
                        quit |= d.handle_event(&ev, "input");
                    }
                    if gone || p.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0 && p.revents & libc::POLLIN == 0 {
                        unsafe { libc::close(fd) };
                        inputs.remove(&fd);
                    }
                }
                _ => {}
            }
        }
        if quit {
            break;
        }
        // sem nenhuma fonte e sem socket, não há o que esperar
        if evfile.is_none() && nlfd.is_none() && inputs.is_empty() && inotify.is_none() && listener.is_none() {
            break;
        }
    }
    if d.cfg.debug > 0 {
        d.log.log(Lvl::Debug, "exiting");
    }
    if !d.cfg.foreground {
        let _ = fs::remove_file(&d.cfg.pidfile);
    }
}

trait CloExec {
    fn custom_flags_cloexec(&mut self) -> &mut Self;
}
impl CloExec for fs::OpenOptions {
    fn custom_flags_cloexec(&mut self) -> &mut Self {
        use std::os::unix::fs::OpenOptionsExt;
        self.custom_flags(libc::O_CLOEXEC)
    }
}
