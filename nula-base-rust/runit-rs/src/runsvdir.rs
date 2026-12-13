//! runsvdir: inicia um runsv pra cada subdiretório do diretório de serviços e acompanha mudanças.
use crate::common::*;
use std::os::raw::{c_char, c_int};

// argv cru, pra escrever o "log" de erros no título do processo (aparece no ps), como o runit faz.
static mut RAW_ARGC: c_int = 0;
static mut RAW_ARGV: *mut *mut c_char = std::ptr::null_mut();

extern "C" fn capture_argv(argc: c_int, argv: *mut *mut c_char, _env: *mut *mut c_char) {
    unsafe {
        RAW_ARGC = argc;
        RAW_ARGV = argv;
    }
}

#[used]
#[link_section = ".init_array"]
static INIT_ARGV: extern "C" fn(c_int, *mut *mut c_char, *mut *mut c_char) = capture_argv;

struct Service {
    dev: u64,
    ino: u64,
    pid: c_int,
    seen: bool,
}

fn warn(dir: &str, m: &str) {
    eprint(&["runsvdir ", dir, ": warning: ", m]);
}

fn start_runsv(name: &[u8], pgrp: bool, logfd: c_int) -> c_int {
    let argv = Argv::new(&[b"runsv".as_ref(), name]);
    let pid = unsafe { libc::fork() };
    if pid == 0 {
        unsafe {
            if pgrp {
                libc::setsid();
            }
            if logfd >= 0 {
                libc::dup2(logfd, 2);
            }
        }
        child_signals_reset();
        argv.execvp();
        eprint(&["runsvdir: fatal: unable to start runsv ", &String::from_utf8_lossy(name), ": ", &lasterr()]);
        exit(111);
    }
    pid
}

pub fn main(args: Vec<String>) -> ! {
    let mut i = 1;
    let mut pgrp = false;
    if args.get(1).map(|s| s.as_str()) == Some("-P") {
        pgrp = true;
        i = 2;
    }
    let svdir = match args.get(i) {
        Some(s) => s.clone(),
        None => {
            eprint(&["usage: runsvdir [-P] dir\n"]);
            exit(1)
        }
    };
    // área de log no argv (precisa ter pelo menos 7 caracteres)
    let mut rplog: Option<(*mut u8, usize)> = None;
    let mut logpipe = [-1 as c_int; 2];
    if let Some(l) = args.get(i + 1) {
        if l.len() < 7 {
            warn(&svdir, "log must have at least seven characters.");
        } else { unsafe {
            let idx = (i + 1) as c_int;
            if !RAW_ARGV.is_null() && idx < RAW_ARGC {
                let p = *RAW_ARGV.add(idx as usize) as *mut u8;
                if !p.is_null() && libc::pipe2(logpipe.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) == 0 {
                    rplog = Some((p, l.len()));
                }
            }
        } }
    }
    let sp = selfpipe(&[libc::SIGCHLD, libc::SIGTERM, libc::SIGHUP]);
    // volta pra cá depois de cada scan, pra caminho relativo continuar valendo
    let curdir = open(".", libc::O_RDONLY | libc::O_DIRECTORY, 0);
    let mut services: Vec<Service> = Vec::new();
    let mut last: Option<(u64, u64, i64, i64)> = None;
    let mut need_scan = true;
    let mut last_scan = std::time::Instant::now() - std::time::Duration::from_secs(10);

    loop {
        // filhos que morreram: marca pra reiniciar no próximo scan
        loop {
            let mut w = 0;
            let pid = unsafe { libc::waitpid(-1, &mut w, libc::WNOHANG) };
            if pid <= 0 {
                break;
            }
            for s in services.iter_mut() {
                if s.pid == pid {
                    s.pid = 0;
                    need_scan = true;
                }
            }
        }

        match stat(&svdir) {
            None => {
                if last.is_some() {
                    warn(&svdir, &format!("unable to stat {}: {}", svdir, lasterr()));
                }
                last = None;
            }
            Some(st) => {
                let key = (st.st_dev as u64, st.st_ino as u64, st.st_mtime as i64, st.st_mtime_nsec as i64);
                if last != Some(key) {
                    last = Some(key);
                    need_scan = true;
                }
            }
        }

        if need_scan && last.is_some() && last_scan.elapsed() >= std::time::Duration::from_secs(1) {
            need_scan = false;
            last_scan = std::time::Instant::now();
            if !chdir(&svdir) {
                warn(&svdir, &format!("unable to change directory to {}: {}", svdir, lasterr()));
            } else {
                for s in services.iter_mut() {
                    s.seen = false;
                }
                match std::fs::read_dir(".") {
                    Err(e) => warn(&svdir, &format!("unable to open directory {}: {}", svdir, errstr(e.raw_os_error().unwrap_or(0)))),
                    Ok(rd) => {
                        for e in rd.flatten() {
                            let name = e.file_name();
                            use std::os::unix::ffi::OsStrExt;
                            let nb = name.as_bytes().to_vec();
                            if nb.first() == Some(&b'.') {
                                continue;
                            }
                            let st = match stat(&String::from_utf8_lossy(&nb)) {
                                Some(s) => s,
                                None => {
                                    warn(&svdir, &format!("unable to stat {}: {}", String::from_utf8_lossy(&nb), lasterr()));
                                    continue;
                                }
                            };
                            if st.st_mode & libc::S_IFMT != libc::S_IFDIR {
                                continue;
                            }
                            let (dev, ino) = (st.st_dev as u64, st.st_ino as u64);
                            if let Some(s) = services.iter_mut().find(|s| s.dev == dev && s.ino == ino) {
                                s.seen = true;
                                if s.pid == 0 {
                                    s.pid = start_runsv(&nb, pgrp, logpipe[1]);
                                }
                                continue;
                            }
                            if services.len() >= 1000 {
                                warn(&svdir, "unable to start runsv: too many services");
                                continue;
                            }
                            let pid = start_runsv(&nb, pgrp, logpipe[1]);
                            services.push(Service { dev, ino, pid, seen: true });
                        }
                    }
                }
                if curdir >= 0 {
                    unsafe { libc::fchdir(curdir) };
                }
                services.retain(|s| {
                    if !s.seen && s.pid > 0 {
                        unsafe { libc::kill(s.pid, libc::SIGTERM) };
                    }
                    s.seen
                });
            }
        }

        let mut fds = vec![libc::pollfd { fd: sp, events: libc::POLLIN, revents: 0 }];
        if rplog.is_some() {
            fds.push(libc::pollfd { fd: logpipe[0], events: libc::POLLIN, revents: 0 });
        }
        let timeout = if need_scan { 1000 } else { 1000 };
        unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout) };

        for s in drain(sp) {
            if s == libc::SIGTERM {
                exit(0);
            }
            if s == libc::SIGHUP {
                for sv in &services {
                    if sv.pid > 0 {
                        unsafe { libc::kill(sv.pid, libc::SIGTERM) };
                    }
                }
                exit(111);
            }
        }

        if let Some((p, len)) = rplog {
            let mut buf = [0u8; 512];
            loop {
                let n = unsafe { libc::read(logpipe[0], buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
                if n <= 0 {
                    break;
                }
                // rola o texto pra esquerda (mantém os 5 primeiros caracteres, ex. "log: ")
                let keep = 5.min(len);
                let area = len - keep;
                let data: Vec<u8> = buf[..n as usize].iter().map(|&b| if b == b'\n' || b == 0 { b' ' } else { b }).collect();
                unsafe {
                    let base = p.add(keep);
                    let d = if data.len() > area { &data[data.len() - area..] } else { &data[..] };
                    std::ptr::copy(base.add(d.len()), base, area - d.len());
                    std::ptr::copy_nonoverlapping(d.as_ptr(), base.add(area - d.len()), d.len());
                }
            }
        }
    }
}
