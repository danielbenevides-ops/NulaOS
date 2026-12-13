//! chpst: roda um programa com outro estado de processo (usuário, env, limites, lock...).
//! Também responde pelos nomes envdir, envuidgid, pgrphack, setuidgid, setlock e softlimit.
use crate::common::*;
use std::os::raw::c_int;
use std::os::unix::ffi::OsStrExt;

struct User {
    uid: libc::uid_t,
    gid: libc::gid_t,
    groups: Vec<libc::gid_t>,
}

fn fatal(prog: &str, m: &str) -> ! {
    eprint(&[prog, ": fatal: ", m]);
    exit(111)
}

fn usage(prog: &str) -> ! {
    let u = match prog {
        "envdir" => "usage: envdir dir child\n",
        "envuidgid" => "usage: envuidgid account child\n",
        "pgrphack" => "usage: pgrphack child\n",
        "setuidgid" => "usage: setuidgid account child\n",
        "setlock" => "usage: setlock [ -nNxX ] file program [ arg ... ]\n",
        "softlimit" => "usage: softlimit [-a allbytes] [-c corebytes] [-d databytes] [-f filebytes] [-l lockbytes] [-m membytes] [-o openfiles] [-p processes] [-r residentbytes] [-s stackbytes] [-t cpusecs] child\n",
        _ => "usage: chpst [-vVP012] [-u user[:group]] [-U user[:group]] [-b argv0] [-e dir] [-/ root] [-n nice] [-l|-L lock] [-m n] [-d n] [-o n] [-p n] [-f n] [-c n] [-t n] prog\n",
    };
    eprint(&[u]);
    exit(100)
}

fn getpw(name: &str) -> Option<(libc::uid_t, libc::gid_t)> {
    let c = cs(name);
    let p = unsafe { libc::getpwnam(c.as_ptr()) };
    if p.is_null() {
        None
    } else {
        unsafe { Some(((*p).pw_uid, (*p).pw_gid)) }
    }
}

fn getgr(name: &str) -> Option<libc::gid_t> {
    let c = cs(name);
    let g = unsafe { libc::getgrnam(c.as_ptr()) };
    if g.is_null() {
        None
    } else {
        unsafe { Some((*g).gr_gid) }
    }
}

/// "user[:group[:group...]]" ou ":uid[:gid[:gid...]]" (numérico).
fn uidgid(prog: &str, s: &str, with_supplementary: bool) -> User {
    if let Some(rest) = s.strip_prefix(':') {
        let mut it = rest.split(':');
        let uid: libc::uid_t = it.next().and_then(|x| x.parse().ok()).unwrap_or_else(|| fatal(prog, &format!("invalid uid/gids: {}", s)));
        let gids: Vec<libc::gid_t> = it.map(|x| x.parse().unwrap_or_else(|_| fatal(prog, &format!("invalid uid/gids: {}", s)))).collect();
        let gid = *gids.first().unwrap_or_else(|| fatal(prog, &format!("invalid uid/gids: {}", s)));
        return User { uid, gid, groups: gids };
    }
    let mut it = s.split(':');
    let user = it.next().unwrap_or("");
    let (uid, pgid) = getpw(user).unwrap_or_else(|| fatal(prog, &format!("unknown user/group: {}", user)));
    let extra: Vec<&str> = it.collect();
    let mut groups = Vec::new();
    for g in &extra {
        groups.push(getgr(g).unwrap_or_else(|| fatal(prog, &format!("unknown user/group: {}", g))));
    }
    if groups.is_empty() {
        if with_supplementary {
            // grupos suplementares do usuário, como initgroups()
            let mut n: c_int = 64;
            let mut buf: Vec<libc::gid_t> = vec![0; 64];
            let cu = cs(user);
            loop {
                let r = unsafe { libc::getgrouplist(cu.as_ptr(), pgid, buf.as_mut_ptr(), &mut n) };
                if r == -1 {
                    buf.resize(n as usize + 1, 0);
                    continue;
                }
                break;
            }
            buf.truncate(n as usize);
            // o primário primeiro
            groups.push(pgid);
            for g in buf {
                if g != pgid {
                    groups.push(g);
                }
            }
        } else {
            groups.push(pgid);
        }
    }
    let gid = groups[0];
    User { uid, gid, groups }
}

fn envdir(prog: &str, dir: &str) {
    let rd = std::fs::read_dir(dir).unwrap_or_else(|e| {
        // o C faz chdir(dir) e depois opendir("."): diretório que não existe cai no chdir
        let n = e.raw_os_error().unwrap_or(0);
        let m = if n == libc::ENOENT || n == libc::ENOTDIR { "unable to switch to directory" } else { "unable to open directory" };
        fatal(prog, &format!("{}: {}: {}", m, dir, errstr(n)))
    });
    let mut ents: Vec<_> = rd.filter_map(|e| e.ok()).collect();
    ents.sort_by_key(|e| e.file_name());
    for e in ents {
        let name = e.file_name();
        let nb = name.as_bytes();
        if nb.first() == Some(&b'.') || nb.contains(&b'=') {
            continue;
        }
        let p = e.path();
        let data = match std::fs::read(&p) {
            Ok(d) => d,
            Err(err) => {
                if err.raw_os_error() == Some(libc::EISDIR) {
                    continue;
                }
                fatal(prog, &format!("unable to read {}/{}: {}", dir, name.to_string_lossy(), errstr(err.raw_os_error().unwrap_or(0))))
            }
        };
        if data.is_empty() {
            std::env::remove_var(&name);
            continue;
        }
        let mut line: Vec<u8> = data.split(|&b| b == b'\n').next().unwrap_or(&[]).to_vec();
        while let Some(&b) = line.last() {
            if b == b' ' || b == b'\t' {
                line.pop();
            } else {
                break;
            }
        }
        for b in line.iter_mut() {
            if *b == 0 {
                *b = b'\n';
            }
        }
        std::env::set_var(&name, std::ffi::OsStr::from_bytes(&line));
    }
}

fn setlimit(prog: &str, res: libc::__rlimit_resource_t, v: i64) {
    let mut r = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    if unsafe { libc::getrlimit(res, &mut r) } == -1 {
        fatal(prog, &format!("unable to getrlimit(): {}", lasterr()));
    }
    let v = v as libc::rlim_t;
    r.rlim_cur = if v > r.rlim_max { r.rlim_max } else { v };
    if unsafe { libc::setrlimit(res, &r) } == -1 {
        fatal(prog, &format!("unable to setrlimit(): {}", lasterr()));
    }
}

fn num(prog: &str, s: &str) -> i64 {
    if s == "=" {
        return -1; // softlimit: "=" vira o limite máximo
    }
    s.parse().unwrap_or_else(|_| usage(prog))
}

pub fn main(args: Vec<String>) -> ! {
    let prog = basename(&args[0]).to_string();
    let mut set_user: Option<String> = None;
    let mut env_user: Option<String> = None;
    let mut argv0: Option<String> = None;
    let mut env_dir: Option<String> = None;
    let mut root: Option<String> = None;
    let mut pwd: Option<String> = None;
    let mut nicelvl: i32 = 0;
    let mut lock: Option<(String, bool)> = None; // (arquivo, espera?)
    let mut lim: Vec<(libc::__rlimit_resource_t, i64)> = Vec::new();
    let mut verbose = false;
    let mut pgrp = false;
    let (mut c0, mut c1, mut c2) = (false, false, false);
    let mut i = 1;

    let need = |i: usize| -> String { args.get(i).cloned().unwrap_or_else(|| usage(&prog)) };
    match prog.as_str() {
        "envdir" => {
            env_dir = Some(need(1));
            i = 2;
        }
        "envuidgid" => {
            env_user = Some(need(1));
            i = 2;
        }
        "pgrphack" => {
            pgrp = true;
        }
        "setuidgid" => {
            set_user = Some(need(1));
            i = 2;
        }
        "setlock" => {
            let mut wait = true;
            let mut silent_fail = false;
            while i < args.len() && args[i].starts_with('-') {
                for ch in args[i][1..].chars() {
                    match ch {
                        'n' => wait = false,
                        'N' => wait = true,
                        'x' => silent_fail = true,
                        'X' => silent_fail = false,
                        _ => usage(&prog),
                    }
                }
                i += 1;
            }
            let f = need(i);
            i += 1;
            let _ = silent_fail;
            lock = Some((f, wait));
        }
        "softlimit" => {
            while i < args.len() && args[i].starts_with('-') && args[i].len() > 1 {
                let o = args[i].clone();
                let (flag, val) = if o.len() > 2 { (o[1..2].to_string(), o[2..].to_string()) } else { i += 1; (o[1..].to_string(), need(i)) };
                let v = num(&prog, &val);
                match flag.as_str() {
                    "a" => lim.push((libc::RLIMIT_AS, v)),
                    "c" => lim.push((libc::RLIMIT_CORE, v)),
                    "d" => lim.push((libc::RLIMIT_DATA, v)),
                    "f" => lim.push((libc::RLIMIT_FSIZE, v)),
                    "l" => lim.push((libc::RLIMIT_MEMLOCK, v)),
                    "m" => {
                        for r in [libc::RLIMIT_DATA, libc::RLIMIT_STACK, libc::RLIMIT_MEMLOCK, libc::RLIMIT_AS] {
                            lim.push((r, v));
                        }
                    }
                    "o" => lim.push((libc::RLIMIT_NOFILE, v)),
                    "p" => lim.push((libc::RLIMIT_NPROC, v)),
                    "r" => lim.push((libc::RLIMIT_RSS, v)),
                    "s" => lim.push((libc::RLIMIT_STACK, v)),
                    "t" => lim.push((libc::RLIMIT_CPU, v)),
                    _ => usage(&prog),
                }
                i += 1;
            }
        }
        _ => {
            // chpst: opções no estilo getopt (agrupáveis; valor colado ou no próximo arg)
            while i < args.len() {
                let a = args[i].clone();
                if a == "--" {
                    i += 1;
                    break;
                }
                if !a.starts_with('-') || a.len() < 2 {
                    break;
                }
                let b: Vec<char> = a[1..].chars().collect();
                let mut k = 0;
                while k < b.len() {
                    let ch = b[k];
                    let takes = "ubUe/Cnl LmdopfcrtVs".contains(ch) && ch != ' ' && ch != 'V';
                    let val = if takes {
                        let rest: String = b[k + 1..].iter().collect();
                        if rest.is_empty() {
                            i += 1;
                            need(i)
                        } else {
                            rest
                        }
                    } else {
                        String::new()
                    };
                    match ch {
                        'u' => set_user = Some(val),
                        'U' => env_user = Some(val),
                        'b' => argv0 = Some(val),
                        'e' => env_dir = Some(val),
                        '/' => root = Some(val),
                        'C' => pwd = Some(val),
                        'n' => nicelvl = val.parse().unwrap_or_else(|_| usage(&prog)),
                        'l' => lock = Some((val, true)),
                        'L' => lock = Some((val, false)),
                        'm' => {
                            let v = num(&prog, &val);
                            for r in [libc::RLIMIT_DATA, libc::RLIMIT_STACK, libc::RLIMIT_MEMLOCK, libc::RLIMIT_AS] {
                                lim.push((r, v));
                            }
                        }
                        'd' => lim.push((libc::RLIMIT_DATA, num(&prog, &val))),
                        'o' => lim.push((libc::RLIMIT_NOFILE, num(&prog, &val))),
                        'p' => lim.push((libc::RLIMIT_NPROC, num(&prog, &val))),
                        'f' => lim.push((libc::RLIMIT_FSIZE, num(&prog, &val))),
                        'c' => lim.push((libc::RLIMIT_CORE, num(&prog, &val))),
                        'r' => lim.push((libc::RLIMIT_RSS, num(&prog, &val))),
                        't' => lim.push((libc::RLIMIT_CPU, num(&prog, &val))),
                        's' => lim.push((libc::RLIMIT_STACK, num(&prog, &val))),
                        'v' => verbose = true,
                        'V' => eprint(&["$Id: nula-runit chpst 0.1 $"]),
                        'P' => pgrp = true,
                        '0' => c0 = true,
                        '1' => c1 = true,
                        '2' => c2 = true,
                        _ => {
                            eprint(&[&prog, ": illegal option -- ", &ch.to_string()]);
                            usage(&prog)
                        }
                    }
                    if takes {
                        break;
                    }
                    k += 1;
                }
                i += 1;
            }
        }
    }
    if i >= args.len() {
        usage(&prog);
    }
    let mut cmd: Vec<String> = args[i..].to_vec();
    let file = cmd[0].clone();
    if let Some(a0) = argv0 {
        cmd[0] = a0;
    }

    // usuários são resolvidos antes do chroot (no passwd do sistema de fora)
    let su = set_user.as_ref().map(|s| uidgid(&prog, s, true));
    let eu = env_user.as_ref().map(|s| uidgid(&prog, s, false));

    if pgrp {
        unsafe { libc::setsid() };
    }
    if let Some(d) = &env_dir {
        envdir(&prog, d);
    }
    if let Some(r) = &root {
        if !chdir(r) {
            fatal(&prog, &format!("unable to change directory: {}", lasterr()));
        }
        let c = cs(".");
        if unsafe { libc::chroot(c.as_ptr()) } == -1 {
            fatal(&prog, &format!("unable to change root directory: {}", lasterr()));
        }
    }
    if let Some(p) = &pwd {
        if !chdir(p) {
            fatal(&prog, &format!("unable to change directory: {}", lasterr()));
        }
    }
    if nicelvl != 0 {
        unsafe { *libc::__errno_location() = 0 };
        if unsafe { libc::nice(nicelvl) } == -1 && errno() != 0 {
            fatal(&prog, &format!("unable to set nice level: {}", lasterr()));
        }
    }
    if let Some(u) = &eu {
        std::env::set_var("UID", u.uid.to_string());
        std::env::set_var("GID", u.gid.to_string());
    }
    if let Some((f, wait)) = &lock {
        let fd = open(f, libc::O_WRONLY | libc::O_APPEND | libc::O_CREAT, 0o600);
        // o lock tem que sobreviver ao exec
        if fd == -1 {
            fatal(&prog, &format!("unable to open lock: {}: {}", f, lasterr()));
        }
        unsafe { libc::fcntl(fd, libc::F_SETFD, 0) };
        let op = if *wait { libc::LOCK_EX } else { libc::LOCK_EX | libc::LOCK_NB };
        if unsafe { libc::flock(fd, op) } == -1 {
            fatal(&prog, &format!("unable to lock: {}: {}", f, lasterr()));
        }
    }
    for (r, v) in &lim {
        let v = if *v < 0 {
            let mut rl = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
            unsafe { libc::getrlimit(*r, &mut rl) };
            rl.rlim_max as i64
        } else {
            *v
        };
        setlimit(&prog, *r, v);
    }
    if let Some(u) = &su {
        unsafe {
            if libc::setgroups(u.groups.len(), u.groups.as_ptr()) == -1 {
                fatal(&prog, &format!("unable to setgroups: {}", lasterr()));
            }
            if libc::setgid(u.gid) == -1 {
                fatal(&prog, &format!("unable to setgid: {}", lasterr()));
            }
            if libc::setuid(u.uid) == -1 {
                fatal(&prog, &format!("unable to setuid: {}", lasterr()));
            }
        }
    }
    unsafe {
        if c0 {
            libc::close(0);
        }
        if c1 {
            libc::close(1);
        }
        if c2 {
            libc::close(2);
        }
    }
    let _ = verbose; // o chpst em C também não imprime nada aqui
    let a = Argv::new(&cmd);
    let f = cs(&file);
    unsafe { libc::execvp(f.as_ptr(), a.as_ptr()) };
    fatal(&prog, &format!("unable to run: {}: {}", file, lasterr()))
}
