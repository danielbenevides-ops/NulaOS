//! sv: controla e mostra o estado de serviços do runsv.
use crate::common::*;
use std::io::Write;
use std::os::raw::c_int;

struct Sv {
    out: String,
    rc: i32,
    varservice: String,
    tstart: Taia,
    lsb: bool,
    verbose: bool,
}

fn status_get(sv: &mut Sv, name: &str) -> Option<[u8; 20]> {
    let fd = open("supervise/ok", libc::O_WRONLY | libc::O_NONBLOCK, 0);
    if fd == -1 {
        let e = errno();
        if e == libc::ENODEV || e == libc::ENXIO {
            fail(sv, name, "runsv not running", None);
        } else {
            warn(sv, name, "unable to open supervise/ok", Some(e));
        }
        return None;
    }
    close(fd);
    let fd = open("supervise/status", libc::O_RDONLY | libc::O_NONBLOCK, 0);
    if fd == -1 {
        warn(sv, name, "unable to open supervise/status", Some(errno()));
        return None;
    }
    let mut b = [0u8; 20];
    let n = unsafe { libc::read(fd, b.as_mut_ptr() as *mut libc::c_void, 20) };
    close(fd);
    if n != 20 {
        let e = if n == -1 { Some(errno()) } else { None };
        warn(sv, name, "unable to read supervise/status", e);
        if e.is_none() {
            // C imprime "bad format"
        }
        return None;
    }
    Some(b)
}

fn status_print(sv: &mut Sv, m: &str, st: &[u8; 20]) -> c_int {
    let normallyup = !exists("down");
    let pid = u32::from_le_bytes([st[12], st[13], st[14], st[15]]);
    sv.out.push_str(match st[19] {
        0 => "down: ",
        1 => "run: ",
        2 => "finish: ",
        _ => "",
    });
    sv.out.push_str(m);
    sv.out.push_str(": ");
    if st[19] != 0 {
        sv.out.push_str(&format!("(pid {}) ", pid));
    }
    let t = taia_unpack(&st[0..12]);
    let now = taia_now();
    let diff = if now.sec > t.sec { now.sec - t.sec } else { 0 };
    sv.out.push_str(&format!("{}s", diff));
    if pid != 0 && !normallyup {
        sv.out.push_str(", normally down");
    }
    if pid == 0 && normallyup {
        sv.out.push_str(", normally up");
    }
    if pid != 0 && st[16] != 0 {
        sv.out.push_str(", paused");
    }
    if pid == 0 && st[17] == b'u' {
        sv.out.push_str(", want up");
    }
    if pid != 0 && st[17] == b'd' {
        sv.out.push_str(", want down");
    }
    if pid != 0 && st[18] != 0 {
        sv.out.push_str(", got TERM");
    }
    if pid != 0 {
        1
    } else {
        2
    }
}

fn flush(sv: &mut Sv) {
    let _ = std::io::stdout().write_all(sv.out.as_bytes());
    let _ = std::io::stdout().flush();
    sv.out.clear();
}

fn fail(sv: &mut Sv, name: &str, m: &str, e: Option<c_int>) {
    sv.rc += 1;
    sv.out.push_str("fail: ");
    sv.out.push_str(name);
    sv.out.push_str(": ");
    sv.out.push_str(m);
    if let Some(e) = e {
        sv.out.push_str(": ");
        sv.out.push_str(&errstr(e));
    }
    sv.out.push('\n');
    flush(sv);
}

fn warn(sv: &mut Sv, name: &str, m: &str, e: Option<c_int>) {
    sv.rc += 1;
    sv.out.push_str("warning: ");
    sv.out.push_str(name);
    sv.out.push_str(": ");
    sv.out.push_str(m);
    if let Some(e) = e {
        sv.out.push_str(": ");
        sv.out.push_str(&errstr(e));
    } else {
        sv.out.push_str(": bad format");
    }
    sv.out.push('\n');
    flush(sv);
}

/// Imprime o status do serviço (e do log). Devolve 0 se falhou, 1 se rodando, 2 se parado.
fn status(sv: &mut Sv, name: &str) -> c_int {
    let st = match status_get(sv, name) {
        Some(s) => s,
        None => return 0,
    };
    let r = status_print(sv, name, &st);
    if let Some(s) = stat("log") {
        if s.st_mode & libc::S_IFMT == libc::S_IFDIR && chdir("log") {
            // sem runsv no log não é erro aqui: só não imprime
            let fd = open("supervise/ok", libc::O_WRONLY | libc::O_NONBLOCK, 0);
            if fd != -1 {
                close(fd);
                let fd = open("supervise/status", libc::O_RDONLY | libc::O_NONBLOCK, 0);
                if fd != -1 {
                    let mut b = [0u8; 20];
                    let n = unsafe { libc::read(fd, b.as_mut_ptr() as *mut libc::c_void, 20) };
                    close(fd);
                    if n == 20 {
                        sv.out.push_str("; ");
                        status_print(sv, "log", &b);
                    }
                }
            }
            chdir("..");
        }
    }
    sv.out.push('\n');
    flush(sv);
    r
}

fn checkscript() -> bool {
    match stat("check") {
        None => true,
        Some(st) => {
            if st.st_mode & libc::S_IXUSR == 0 {
                return true;
            }
            let argv = Argv::new(&["./check"]);
            let pid = unsafe { libc::fork() };
            if pid == -1 {
                return false;
            }
            if pid == 0 {
                unsafe {
                    let n = cs("/dev/null");
                    let fd = libc::open(n.as_ptr(), libc::O_WRONLY);
                    if fd != -1 {
                        libc::dup2(fd, 1);
                    }
                }
                argv.execv();
                exit(111);
            }
            let mut w = 0;
            loop {
                let r = unsafe { libc::waitpid(pid, &mut w, 0) };
                if r == -1 && errno() == libc::EINTR {
                    continue;
                }
                break;
            }
            libc::WIFEXITED(w) && libc::WEXITSTATUS(w) == 0
        }
    }
}

/// Confere se o serviço já chegou no estado pedido. true = pronto (e imprime "ok: ...").
fn check(sv: &mut Sv, name: &str, acts: &str) -> bool {
    // lê status sem imprimir falhas
    let st: Option<[u8; 20]> = {
        let fd = open("supervise/ok", libc::O_WRONLY | libc::O_NONBLOCK, 0);
        if fd == -1 {
            None
        } else {
            close(fd);
            let fd = open("supervise/status", libc::O_RDONLY | libc::O_NONBLOCK, 0);
            if fd == -1 {
                None
            } else {
                let mut b = [0u8; 20];
                let n = unsafe { libc::read(fd, b.as_mut_ptr() as *mut libc::c_void, 20) };
                close(fd);
                if n == 20 {
                    Some(b)
                } else {
                    None
                }
            }
        }
    };
    let st = match st {
        None => {
            if acts.starts_with('x') {
                sv.out.push_str("ok: ");
                sv.out.push_str(name);
                sv.out.push_str(": runsv not running\n");
                flush(sv);
                return true;
            }
            return false;
        }
        Some(s) => s,
    };
    let pid = u32::from_le_bytes([st[12], st[13], st[14], st[15]]);
    let tstatus = taia_unpack(&st[0..12]);
    for a in acts.bytes() {
        match a {
            b'x' => return false,
            b'u' => {
                if pid == 0 || st[19] != 1 {
                    return false;
                }
                if !checkscript() {
                    return false;
                }
            }
            b'd' => {
                if pid != 0 {
                    return false;
                }
            }
            b'c' => {
                if pid != 0 && !checkscript() {
                    return false;
                }
            }
            b't' => {
                if pid == 0 && st[17] == b'd' {
                    continue;
                }
                if sv.tstart > tstatus || pid == 0 || st[18] != 0 || !checkscript() {
                    return false;
                }
            }
            b'o' => {
                if (pid == 0 && sv.tstart > tstatus) || (pid != 0 && st[17] != b'd') {
                    return false;
                }
            }
            _ => {}
        }
    }
    sv.out.push_str("ok: ");
    status_print(sv, name, &st);
    sv.out.push('\n');
    flush(sv);
    true
}

fn control(sv: &mut Sv, name: &str, c: &str) -> bool {
    let fd = open("supervise/control", libc::O_WRONLY | libc::O_NONBLOCK, 0);
    if fd == -1 {
        let e = errno();
        if (e == libc::ENODEV || e == libc::ENXIO) && c.starts_with('x') {
            // igual ao C: "sv exit" num serviço cujo runsv já saiu não é erro
            sv.out.push_str("ok: ");
            sv.out.push_str(name);
            sv.out.push_str(": runsv not running\n");
            flush(sv);
        } else if e == libc::ENODEV || e == libc::ENXIO {
            fail(sv, name, "runsv not running", None);
        } else {
            fail(sv, name, "unable to open supervise/control", Some(e));
        }
        return false;
    }
    let n = unsafe { libc::write(fd, c.as_ptr() as *const libc::c_void, c.len()) };
    close(fd);
    if n != c.len() as isize {
        fail(sv, name, "unable to write to supervise/control", Some(errno()));
        return false;
    }
    true
}

fn usage() -> ! {
    eprint(&["usage: sv [-v] [-w sec] command service ...\n"]);
    exit(100)
}

pub fn main(args: Vec<String>) -> ! {
    let prog = basename(&args[0]).to_string();
    let mut sv = Sv {
        out: String::new(),
        rc: 0,
        varservice: std::env::var("SVDIR").unwrap_or_else(|_| "/var/service".to_string()),
        tstart: taia_now(),
        lsb: prog != "sv",
        verbose: false,
    };
    let mut wait: u64 = std::env::var("SVWAIT").ok().and_then(|s| s.parse().ok()).unwrap_or(7);
    let mut i = 1;
    let (action, services): (String, Vec<String>);
    if sv.lsb {
        // chamado como /etc/init.d/<serviço>
        if args.len() < 2 {
            usage();
        }
        action = args[1].clone();
        services = vec![prog.clone()];
        sv.verbose = true;
    } else {
        while i < args.len() && args[i].starts_with('-') && args[i].len() > 1 {
            let a = &args[i];
            if a == "--" {
                i += 1;
                break;
            }
            let mut chars = a[1..].chars();
            while let Some(ch) = chars.next() {
                match ch {
                    'v' => sv.verbose = true,
                    'w' => {
                        let rest: String = chars.collect();
                        let v = if rest.is_empty() {
                            i += 1;
                            args.get(i).cloned().unwrap_or_default()
                        } else {
                            rest
                        };
                        wait = v.parse().unwrap_or_else(|_| usage());
                        sv.verbose = true;
                        break;
                    }
                    'V' => {
                        eprint(&["$Id: nula-runit sv 0.1 $"]);
                    }
                    _ => usage(),
                }
            }
            i += 1;
        }
        if args.len() < i + 2 {
            usage();
        }
        action = args[i].clone();
        services = args[i + 1..].to_vec();
    }

    let mut acts = String::new();
    let mut is_status = false;
    let mut cbk = false;
    let mut kll = false;
    match action.as_str() {
        "status" => is_status = true,
        "start" => {
            acts = "u".into();
            cbk = true
        }
        "stop" => {
            acts = "d".into();
            cbk = true
        }
        "shutdown" => {
            acts = "x".into();
            cbk = true
        }
        "restart" => {
            acts = "tcu".into();
            cbk = true
        }
        "reload" => acts = "h".into(),
        "try-restart" => {
            acts = "tc".into();
            cbk = true
        }
        "check" => {
            acts = "C".into();
            cbk = true
        }
        "force-reload" => {
            acts = "tc".into();
            kll = true;
            cbk = true
        }
        "force-restart" => {
            acts = "tcu".into();
            kll = true;
            cbk = true
        }
        "force-shutdown" => {
            acts = "x".into();
            kll = true;
            cbk = true
        }
        "force-stop" => {
            acts = "d".into();
            kll = true;
            cbk = true
        }
        _ => {
            let c = action.chars().next().unwrap_or(' ');
            match c {
                'x' | 'e' => acts = "x".into(),
                'X' | 'E' => {
                    acts = "x".into();
                    kll = true
                }
                'D' => {
                    acts = "d".into();
                    kll = true
                }
                'T' => {
                    acts = "tc".into();
                    kll = true
                }
                'c' if action == "cont" || action.len() == 1 => acts = "c".into(),
                'u' | 'd' | 'o' | 't' | 'p' | 'c' | 'h' | 'a' | 'i' | 'k' | 'q' | '1' | '2' => acts = c.to_string(),
                's' => is_status = true,
                _ => usage(),
            }
        }
    }
    if sv.verbose && !is_status && !acts.is_empty() && acts != "C" {
        cbk = true;
    }
    if sv.lsb && is_status && action != "status" {
        usage();
    }
    // tamanho de wait com -v sem -w: padrão 7s
    let cwd = open(".", libc::O_RDONLY | libc::O_DIRECTORY, 0);
    if cwd == -1 {
        eprint(&[&prog, ": fatal: unable to open current directory: ", &lasterr()]);
        exit(100);
    }
    let restore = || unsafe {
        libc::fchdir(cwd);
    };
    sv.tstart = taia_now();
    let mut pending: Vec<String> = Vec::new();
    let mut lsb_status_rc = 0;
    for name in &services {
        let path = if !name.starts_with('/') && !name.starts_with('.') && !name.ends_with('/') && !name.contains('/') {
            format!("{}/{}", sv.varservice, name)
        } else {
            name.clone()
        };
        if !chdir(&path) {
            fail(&mut sv, name, "unable to change to service directory", Some(errno()));
            restore();
            continue;
        }
        if is_status {
            let r = status(&mut sv, name);
            if sv.lsb {
                lsb_status_rc = match r {
                    1 => 0,
                    2 => 3,
                    _ => 4,
                };
            }
        } else if acts == "C" {
            pending.push(name.clone());
        } else if control(&mut sv, name, &acts) {
            if cbk {
                pending.push(name.clone());
            }
        }
        restore();
    }
    if !pending.is_empty() {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(wait);
        let checkacts = if acts == "C" { "u".to_string() } else { acts.clone() };
        loop {
            let mut still = Vec::new();
            for name in &pending {
                let path = if !name.contains('/') && !name.starts_with('.') {
                    format!("{}/{}", sv.varservice, name)
                } else {
                    name.clone()
                };
                if !chdir(&path) {
                    fail(&mut sv, name, "unable to change to service directory", Some(errno()));
                    restore();
                    continue;
                }
                if !check(&mut sv, name, &checkacts) {
                    still.push(name.clone());
                }
                restore();
            }
            pending = still;
            if pending.is_empty() {
                break;
            }
            if std::time::Instant::now() >= deadline {
                for name in &pending {
                    let path = if !name.contains('/') && !name.starts_with('.') {
                        format!("{}/{}", sv.varservice, name)
                    } else {
                        name.clone()
                    };
                    if chdir(&path) {
                        sv.out.push_str("timeout: ");
                        if let Some(st) = status_get(&mut sv, name) {
                            status_print(&mut sv, name, &st);
                        }
                        sv.out.push('\n');
                        flush(&mut sv);
                        if kll {
                            sv.out.push_str("kill: ");
                            if let Some(st) = status_get(&mut sv, name) {
                                status_print(&mut sv, name, &st);
                            }
                            sv.out.push('\n');
                            flush(&mut sv);
                            control(&mut sv, name, "k");
                        }
                    }
                    sv.rc += 1;
                    restore();
                }
                break;
            }
            sleep_ms(250);
        }
    }
    flush(&mut sv);
    if sv.lsb && is_status {
        exit(lsb_status_rc);
    }
    exit(if sv.rc > 99 { 99 } else { sv.rc })
}
