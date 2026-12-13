//! runit (PID 1), runit-init e runsvchdir.
use crate::common::*;
use std::os::raw::c_int;

const STOPIT: &str = "/etc/runit/stopit";
const REBOOT: &str = "/etc/runit/reboot";
const CTRLALTDEL: &str = "/etc/runit/ctrlaltdel";
const STAGES: [&str; 3] = ["/etc/runit/1", "/etc/runit/2", "/etc/runit/3"];

fn info(m: &str) {
    eprint(&["- runit: ", m]);
}
fn warn(m: &str) {
    eprint(&["- runit: warning: ", m]);
}

fn executable(p: &str) -> bool {
    stat(p).map(|s| s.st_mode & libc::S_IXUSR != 0).unwrap_or(false)
}

fn spawn(path: &str) -> c_int {
    let argv = Argv::new(&[path]);
    let pid = unsafe { libc::fork() };
    if pid == 0 {
        child_signals_reset();
        unsafe { libc::setsid() };
        argv.execv();
        eprint(&["- runit: fatal: unable to start child: ", path, ": ", &lasterr()]);
        exit(111);
    }
    pid
}

pub fn runit(_args: Vec<String>) -> ! {
    if unsafe { libc::getpid() } != 1 {
        eprint(&["- runit: fatal: must be run as process no 1."]);
        exit(111);
    }
    unsafe { libc::setsid() };
    let sp = selfpipe(&[libc::SIGCHLD, libc::SIGCONT, libc::SIGINT]);
    // o kernel nunca entrega TERM/HUP etc. pro init sem handler, mas ignora por garantia
    for s in [libc::SIGTERM, libc::SIGHUP, libc::SIGPIPE, libc::SIGQUIT, libc::SIGUSR1, libc::SIGUSR2, libc::SIGALRM] {
        sig_ignore(s);
    }
    unsafe { libc::reboot(libc::RB_DISABLE_CAD) };
    info("$Id: nula-runit 0.1 (Rust) $: booting.");

    let mut st = 0usize;
    while st < 3 {
        let path = STAGES[st];
        let mut pid = spawn(path);
        if pid == -1 {
            warn(&format!("unable to fork for \"{}\" pausing: {}", path, lasterr()));
            sleep_ms(5000);
            continue;
        }
        info(&format!("enter stage: {}", path));
        let mut stopping = false;
        let mut wstat: c_int = 0;
        // espera o estágio terminar, atendendo sinais
        'wait: loop {
            let mut fds = [libc::pollfd { fd: sp, events: libc::POLLIN, revents: 0 }];
            unsafe { libc::poll(fds.as_mut_ptr(), 1, 14_000) };
            let sigs = drain(sp);
            for s in &sigs {
                if *s == libc::SIGCONT && st == 1 && !stopping && executable(STOPIT) {
                    info("received signal SIGCONT, stopit is set, leaving stage 2.");
                    stopping = true;
                    unsafe {
                        libc::kill(pid, libc::SIGTERM);
                        libc::kill(pid, libc::SIGCONT);
                    }
                    // até 5s pra sair; depois KILL
                    let mut gone = false;
                    for _ in 0..50 {
                        let r = unsafe { libc::waitpid(pid, &mut wstat, libc::WNOHANG) };
                        if r == pid {
                            gone = true;
                            break;
                        }
                        sleep_ms(100);
                    }
                    if !gone {
                        warn("child stage 2 did not exit, sending SIGKILL.");
                        unsafe {
                            libc::kill(pid, libc::SIGKILL);
                            libc::waitpid(pid, &mut wstat, 0);
                        }
                    }
                    pid = 0;
                    break 'wait;
                }
                if *s == libc::SIGINT && executable(CTRLALTDEL) {
                    info(&format!("ctrl-alt-del request: {}", CTRLALTDEL));
                    spawn(CTRLALTDEL);
                }
            }
            loop {
                let mut w = 0;
                let r = unsafe { libc::waitpid(-1, &mut w, libc::WNOHANG) };
                if r <= 0 {
                    break;
                }
                if r == pid {
                    wstat = w;
                    pid = 0;
                    break 'wait;
                }
                // órfãos adotados pelo init: só colhe
            }
        }
        let _ = pid;
        let crashed = libc::WIFSIGNALED(wstat);
        let code = if libc::WIFEXITED(wstat) { libc::WEXITSTATUS(wstat) } else { -1 };
        info(&format!("leave stage: {}", path));
        match st {
            0 => {
                if crashed || code == 100 {
                    warn("child crashed or exited 100: skipping stage 2.");
                    st = 2;
                    continue;
                }
                st = 1;
            }
            1 => {
                if !stopping && (crashed || code == 111) {
                    warn("child crashed: restarting stage 2.");
                    sleep_ms(1000);
                    continue;
                }
                st = 2;
            }
            _ => st = 3,
        }
    }
    // igual ao runit em C: mata o que sobrou antes de desligar
    info("sending KILL signal to all processes...");
    unsafe {
        libc::kill(-1, libc::SIGKILL);
        libc::sync();
    }
    if executable(REBOOT) {
        info("system reboot.");
        unsafe { libc::reboot(libc::RB_AUTOBOOT) };
    } else {
        info("power off...");
        unsafe { libc::reboot(libc::RB_POWER_OFF) };
        sleep_ms(2000);
        info("system halt.");
        unsafe { libc::reboot(libc::RB_HALT_SYSTEM) };
    }
    loop {
        sleep_ms(5000);
        // continua colhendo órfãos
        let mut w = 0;
        while unsafe { libc::waitpid(-1, &mut w, libc::WNOHANG) } > 0 {}
    }
}

fn touch_mode(p: &str, mode: libc::mode_t) -> bool {
    let fd = open(p, libc::O_WRONLY | libc::O_CREAT | libc::O_TRUNC, 0o600);
    if fd == -1 {
        return false;
    }
    let r = unsafe { libc::fchmod(fd, mode) } == 0;
    close(fd);
    r
}

pub fn runit_init(args: Vec<String>) -> ! {
    if unsafe { libc::getpid() } == 1 {
        // somos PID 1: o runit está neste mesmo binário, então vira ele direto
        // (sem exec: no boot o /proc ainda não está montado e o caminho do runit em C
        // poderia ganhar no modo opt-in)
        let _ = args;
        runit(vec!["runit".to_string()]);
    }
    let usage = || -> ! {
        let a0 = args.first().map(|s| s.as_str()).unwrap_or("runit-init");
        eprint(&["usage: ", a0, " 0|6\n"]);
        exit(0)
    };
    let a = args.get(1).map(|s| s.as_str()).unwrap_or_else(|| usage());
    match a {
        "0" => {
            if !touch_mode(STOPIT, 0o100) {
                eprint(&["init: fatal: unable to create ", STOPIT, ": ", &lasterr()]);
                exit(111);
            }
            if exists(REBOOT) {
                let c = cs(REBOOT);
                if unsafe { libc::chmod(c.as_ptr(), 0) } == -1 {
                    eprint(&["init: fatal: unable to unset ", REBOOT, ": ", &lasterr()]);
                    exit(111);
                }
            }
        }
        "6" => {
            if !touch_mode(STOPIT, 0o100) {
                eprint(&["init: fatal: unable to create ", STOPIT, ": ", &lasterr()]);
                exit(111);
            }
            if !touch_mode(REBOOT, 0o100) {
                eprint(&["init: fatal: unable to create ", REBOOT, ": ", &lasterr()]);
                exit(111);
            }
        }
        _ => usage(),
    }
    if unsafe { libc::kill(1, libc::SIGCONT) } == -1 {
        eprint(&["init: fatal: unable to signal pid 1: ", &lasterr()]);
        exit(111);
    }
    exit(0)
}

pub fn runsvchdir(args: Vec<String>) -> ! {
    let dir = match args.get(1) {
        Some(d) if !d.is_empty() => d.clone(),
        _ => {
            let a0 = args.first().map(|s| s.as_str()).unwrap_or("runsvchdir");
            eprint(&["usage: ", a0, " dir\n"]);
            exit(1)
        }
    };
    let fatal = |m: String| -> ! {
        eprint(&["runsvchdir: fatal: ", &m]);
        exit(111)
    };
    if dir.starts_with('.') || dir.contains('/') && !dir.starts_with('/') {
        fatal(format!("{}: invalid directory name", dir));
    }
    if !chdir("/etc/runit/runsvdir") {
        fatal(format!("unable to chdir to /etc/runit/runsvdir: {}", lasterr()));
    }
    match stat(&dir) {
        None => fatal(format!("unable to stat {}: {}", dir, lasterr())),
        Some(s) => {
            if s.st_mode & libc::S_IFMT != libc::S_IFDIR {
                fatal(format!("{}: not a directory.", dir));
            }
        }
    }
    let new = cs("current.new");
    unsafe { libc::unlink(new.as_ptr()) };
    let d = cs(&dir);
    if unsafe { libc::symlink(d.as_ptr(), new.as_ptr()) } == -1 {
        fatal(format!("unable to create symlink current.new: {}", lasterr()));
    }
    if let Ok(old) = std::fs::read_link("current") {
        let pn = cs("previous.new");
        unsafe { libc::unlink(pn.as_ptr()) };
        let o = cs(&old.to_string_lossy());
        if unsafe { libc::symlink(o.as_ptr(), pn.as_ptr()) } == 0 {
            let p = cs("previous");
            unsafe { libc::rename(pn.as_ptr(), p.as_ptr()) };
        }
    }
    let cur = cs("current");
    if unsafe { libc::rename(new.as_ptr(), cur.as_ptr()) } == -1 {
        fatal(format!("unable to move current.new to current: {}", lasterr()));
    }
    eprint(&["runsvchdir: ", &dir, ": now current."]);
    exit(0)
}
