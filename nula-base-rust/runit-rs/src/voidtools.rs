//! Os programas em C do void-runit: halt/poweroff/reboot, pause e vlogger.
use crate::common::*;
use std::ffi::CString;
use std::io::BufRead;
use std::os::raw::c_int;

/// getopt simples: devolve (opções, índice do primeiro operando).
pub fn getopt(args: &[String], spec: &str) -> Result<(Vec<(char, String)>, usize), char> {
    let mut out = Vec::new();
    let mut i = 1;
    while i < args.len() {
        let a = &args[i];
        if a == "--" {
            i += 1;
            break;
        }
        if !a.starts_with('-') || a.len() < 2 {
            break;
        }
        let cs: Vec<char> = a[1..].chars().collect();
        let mut k = 0;
        while k < cs.len() {
            let c = cs[k];
            let pos = match spec.find(c) {
                Some(p) if c != ':' => p,
                _ => {
                    eprint(&[&args[0], ": invalid option -- '", &c.to_string(), "'"]);
                    return Err(c);
                }
            };
            let takes = spec[pos + c.len_utf8()..].starts_with(':');
            if takes {
                let rest: String = cs[k + 1..].iter().collect();
                let v = if rest.is_empty() {
                    i += 1;
                    match args.get(i) {
                        Some(v) => v.clone(),
                        None => {
                            eprint(&[&args[0], ": option requires an argument -- '", &c.to_string(), "'"]);
                            return Err(c);
                        }
                    }
                } else {
                    rest
                };
                out.push((c, v));
                break;
            }
            out.push((c, String::new()));
            k += 1;
        }
        i += 1;
    }
    Ok((out, i))
}

fn write_wtmp(boot: bool) {
    // registro utmp do glibc x86_64 (384 bytes)
    let mut u = [0u8; 384];
    let ty: i16 = if boot { 2 } else { 1 }; // BOOT_TIME / RUN_LVL
    u[0..2].copy_from_slice(&ty.to_ne_bytes());
    let line: &[u8] = if boot { b"~" } else { b"~~" };
    u[8..8 + line.len()].copy_from_slice(line);
    u[40..42].copy_from_slice(b"~~");
    let user: &[u8] = if boot { b"reboot" } else { b"shutdown" };
    u[44..44 + user.len()].copy_from_slice(user);
    let mut un: libc::utsname = unsafe { std::mem::zeroed() };
    if unsafe { libc::uname(&mut un) } == 0 {
        let rel = cstr_to_string(un.release.as_ptr());
        let b = rel.as_bytes();
        let n = b.len().min(256);
        u[76..76 + n].copy_from_slice(&b[..n]);
    }
    let mut tv = libc::timeval { tv_sec: 0, tv_usec: 0 };
    unsafe { libc::gettimeofday(&mut tv, std::ptr::null_mut()) };
    u[340..344].copy_from_slice(&(tv.tv_sec as i32).to_ne_bytes());
    u[344..348].copy_from_slice(&(tv.tv_usec as i32).to_ne_bytes());
    for (path, only_boot) in [("/var/log/wtmp", false), ("/run/utmp", true)] {
        if only_boot && !boot {
            continue;
        }
        let fd = open(path, libc::O_WRONLY | libc::O_APPEND, 0);
        if fd < 0 {
            return;
        }
        unsafe { libc::write(fd, u.as_ptr() as *const libc::c_void, u.len()) };
        close(fd);
    }
}

pub fn halt(args: Vec<String>) -> ! {
    let prog = basename(&args[0]).to_string();
    #[derive(PartialEq)]
    enum A {
        Noop,
        Halt,
        Reboot,
        Poweroff,
    }
    let mut action = if prog.starts_with("halt") {
        A::Halt
    } else if prog.starts_with("reboot") {
        A::Reboot
    } else if prog.starts_with("poweroff") {
        A::Poweroff
    } else {
        eprint(&[&prog, ": no default behavior, needs to be called as halt/reboot/poweroff."]);
        A::Noop
    };
    let (opts, _) = match getopt(&args, "dfhinwB") {
        Ok(x) => x,
        Err(_) => {
            eprint(&[&prog, ": Usage: ", &prog, " [-n] [-f] [-d] [-w] [-B]"]);
            exit(1)
        }
    };
    let (mut sync, mut force, mut wtmp) = (true, false, true);
    for (c, _) in opts {
        match c {
            'n' => sync = false,
            'w' => {
                action = A::Noop;
                sync = false
            }
            'd' => wtmp = false,
            'f' => force = true,
            'B' => {
                write_wtmp(true);
                exit(0)
            }
            _ => {}
        }
    }
    if wtmp {
        write_wtmp(false);
    }
    if sync {
        unsafe { libc::sync() };
    }
    let (cmd, arg, what) = match action {
        A::Halt => (libc::RB_HALT_SYSTEM, "0", "halt"),
        A::Poweroff => (libc::RB_POWER_OFF, "0", "poweroff"),
        A::Reboot => (libc::RB_AUTOBOOT, "6", "reboot"),
        A::Noop => exit(0),
    };
    if force {
        unsafe { libc::reboot(cmd) };
    } else {
        let a = Argv::new(&["init", arg]);
        let p = cs("/bin/runit-init");
        unsafe { libc::execv(p.as_ptr(), a.as_ptr()) };
    }
    eprint(&[&prog, ": ", what, " failed: ", &oserr()]);
    exit(1)
}

extern "C" fn nop(_: c_int) {}

pub fn pause(_args: Vec<String>) -> ! {
    unsafe {
        libc::signal(libc::SIGTERM, nop as *const () as usize);
        libc::signal(libc::SIGINT, nop as *const () as usize);
        libc::signal(libc::SIGHUP, libc::SIG_IGN);
        libc::pause();
    }
    exit(0)
}

const PRIOS: &[(&str, c_int)] = &[
    ("alert", libc::LOG_ALERT),
    ("crit", libc::LOG_CRIT),
    ("debug", libc::LOG_DEBUG),
    ("emerg", libc::LOG_EMERG),
    ("err", libc::LOG_ERR),
    ("error", libc::LOG_ERR),
    ("info", libc::LOG_INFO),
    ("notice", libc::LOG_NOTICE),
    ("panic", libc::LOG_EMERG),
    ("warn", libc::LOG_WARNING),
    ("warning", libc::LOG_WARNING),
];
const FACS: &[(&str, c_int)] = &[
    ("auth", libc::LOG_AUTH),
    ("authpriv", libc::LOG_AUTHPRIV),
    ("cron", libc::LOG_CRON),
    ("daemon", libc::LOG_DAEMON),
    ("ftp", libc::LOG_FTP),
    ("kern", libc::LOG_KERN),
    ("lpr", libc::LOG_LPR),
    ("mail", libc::LOG_MAIL),
    ("news", libc::LOG_NEWS),
    ("security", libc::LOG_AUTH),
    ("syslog", libc::LOG_SYSLOG),
    ("user", libc::LOG_USER),
    ("uucp", libc::LOG_UUCP),
    ("local0", libc::LOG_LOCAL0),
    ("local1", libc::LOG_LOCAL1),
    ("local2", libc::LOG_LOCAL2),
    ("local3", libc::LOG_LOCAL3),
    ("local4", libc::LOG_LOCAL4),
    ("local5", libc::LOG_LOCAL5),
    ("local6", libc::LOG_LOCAL6),
    ("local7", libc::LOG_LOCAL7),
];

fn syslog_bytes(pri: c_int, msg: &[u8]) {
    let m: Vec<u8> = msg.iter().map(|&b| if b == 0 { b' ' } else { b }).collect();
    let c = CString::new(m).unwrap();
    let fmt = b"%s\0";
    unsafe { libc::syslog(pri, fmt.as_ptr() as *const libc::c_char, c.as_ptr()) };
}

pub fn vlogger(args: Vec<String>) -> ! {
    let argv0 = args[0].clone();
    let prog = basename(&argv0).to_string();
    let mut tag: Option<String> = {
        let p = unsafe { libc::getlogin() };
        if p.is_null() {
            None
        } else {
            Some(cstr_to_string(p))
        }
    };
    let mut sflag = 0;
    let mut logflags = 0;
    let mut facility = libc::LOG_USER;
    let mut level = libc::LOG_NOTICE;
    if argv0 == "./run" {
        // chamado como log/run de um serviço: tag = nome do serviço
        if let Ok(cwd) = std::env::current_dir() {
            let s = cwd.to_string_lossy().trim_end_matches('/').to_string();
            if s.starts_with('/') {
                let mut parts = s.rsplitn(2, '/');
                let last = parts.next().unwrap_or("");
                let parent = parts.next().unwrap_or("");
                if last.starts_with("log") {
                    if let Some(svc) = parent.rsplit('/').next() {
                        if !svc.is_empty() {
                            tag = Some(svc.to_string());
                            facility = libc::LOG_DAEMON;
                            level = libc::LOG_NOTICE;
                        }
                    }
                }
            }
        }
    } else if prog == "logger" {
        sflag += 1;
    }
    let (opts, idx) = match getopt(&args, "f:ip:Sst:") {
        Ok(x) => x,
        Err(_) => {
            eprint(&["usage: vlogger [-isS] [-f file] [-p pri] [-t tag] [message ...]"]);
            exit(1)
        }
    };
    let mut input: Option<std::fs::File> = None;
    for (c, v) in opts {
        match c {
            'f' => match std::fs::File::open(&v) {
                Ok(f) => input = Some(f),
                Err(e) => {
                    eprint(&["vlogger: ", &v, ": ", &strerr(e.raw_os_error().unwrap_or(0))]);
                    exit(1)
                }
            },
            'i' => logflags |= libc::LOG_PID,
            'p' => {
                let (f, l) = match v.find('.') {
                    Some(p) => (&v[..p], Some(&v[p + 1..])),
                    None => (&v[..], None),
                };
                if let Some(l) = l {
                    if let Some(x) = PRIOS.iter().find(|x| x.0 == l) {
                        level = x.1;
                    }
                }
                if !f.is_empty() {
                    if let Some(x) = FACS.iter().find(|x| x.0 == f) {
                        facility = x.1;
                    }
                }
            }
            'S' => sflag += 1,
            's' => logflags |= libc::LOG_PERROR,
            't' => tag = Some(v),
            _ => {}
        }
    }
    let msgs: Vec<String> = args[idx..].to_vec();
    if !msgs.is_empty() {
        sflag += 1;
    }
    if sflag == 0 {
        let hook = cs("/etc/vlogger");
        if unsafe { libc::access(hook.as_ptr(), libc::X_OK) } != -1 {
            let sl = PRIOS.iter().find(|x| x.1 == level).map(|x| x.0).unwrap_or("");
            let sf = FACS.iter().find(|x| x.1 == facility).map(|x| x.0).unwrap_or("");
            let a = Argv::new(&[argv0.as_str(), tag.as_deref().unwrap_or(""), sl, sf]);
            unsafe { libc::execv(hook.as_ptr(), a.as_ptr()) };
            eprint(&["vlogger: exec: ", &oserr()]);
            exit(1);
        }
    }
    // openlog guarda o ponteiro da tag: tem que viver até o fim
    let ctag: &'static CString = Box::leak(Box::new(cs(tag.as_deref().unwrap_or(""))));
    unsafe { libc::openlog(if tag.is_some() { ctag.as_ptr() } else { std::ptr::null() }, logflags, facility) };
    let pri = level | facility;
    if !msgs.is_empty() {
        // junta as palavras em mensagens de até ~1022 bytes, como o C
        let mut buf: Vec<u8> = Vec::new();
        for m in &msgs {
            let mb = m.as_bytes();
            if buf.len() + mb.len() > 1022 && !buf.is_empty() {
                syslog_bytes(pri, &buf);
                buf.clear();
            }
            if mb.len() > 1023 {
                syslog_bytes(pri, mb);
            } else {
                if !buf.is_empty() {
                    buf.push(b' ');
                }
                buf.extend_from_slice(mb);
            }
        }
        if !buf.is_empty() {
            syslog_bytes(pri, &buf);
        }
        exit(0);
    }
    let rd: Box<dyn std::io::Read> = match input {
        Some(f) => Box::new(f),
        None => Box::new(std::io::stdin()),
    };
    let mut r = std::io::BufReader::with_capacity(4096, rd);
    let mut line = Vec::new();
    loop {
        line.clear();
        // fgets com buffer de 1024: no máximo 1023 bytes por mensagem
        let mut got = 0;
        loop {
            let avail = match r.fill_buf() {
                Ok(b) => b,
                Err(_) => break,
            };
            if avail.is_empty() {
                break;
            }
            let room = 1023 - got;
            let take = avail.len().min(room);
            let nl = avail[..take].iter().position(|&b| b == b'\n');
            let n = match nl {
                Some(p) => p + 1,
                None => take,
            };
            line.extend_from_slice(&avail[..n]);
            r.consume(n);
            got += n;
            if nl.is_some() || got >= 1023 {
                break;
            }
        }
        if line.is_empty() {
            break;
        }
        syslog_bytes(pri, &line);
    }
    exit(0)
}

fn strerr(e: c_int) -> String {
    cstr_to_string(unsafe { libc::strerror(e) })
}

fn oserr() -> String {
    strerr(errno())
}
