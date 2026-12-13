//! runsv: supervisiona um serviço (e o log dele), compatível com o formato supervise/ do runit.
use crate::common::*;
use std::os::raw::c_int;

const S_DOWN: u8 = 0;
const S_RUN: u8 = 1;
const S_FINISH: u8 = 2;
const C_PAUSE: u8 = 1;
const C_TERM: u8 = 2;
const W_UP: u8 = 0;
const W_DOWN: u8 = 1;
const W_EXIT: u8 = 2;

struct Svd {
    pid: c_int,
    state: u8,
    ctrl: u8,
    want: u8,
    islog: bool,
    start: Taia,
    wstat: c_int,
    fdlock: c_int,
    fdcontrol: c_int,
    fdcontrolwrite: c_int,
    fdok: c_int,
    pre: &'static str,
}

struct Runsv {
    dir: String,
    svd: [Svd; 2],
    haslog: bool,
    logpipe: [c_int; 2],
    pidchanged: bool,
}

impl Svd {
    fn new(islog: bool) -> Svd {
        Svd {
            pid: 0,
            state: S_DOWN,
            ctrl: 0,
            want: W_UP,
            islog,
            start: taia_now(),
            wstat: 0,
            fdlock: -1,
            fdcontrol: -1,
            fdcontrolwrite: -1,
            fdok: -1,
            pre: if islog { "log/supervise/" } else { "supervise/" },
        }
    }
}

impl Runsv {
    fn fatal(&self, m: &str) -> ! {
        eprint(&["runsv ", &self.dir, ": fatal: ", m]);
        exit(111)
    }
    fn fatal_e(&self, m: &str) -> ! {
        let e = lasterr();
        self.fatal(&format!("{}: {}", m, e))
    }
    fn warn(&self, m: &str) {
        eprint(&["runsv ", &self.dir, ": warning: ", m]);
    }
    fn warn_e(&self, m: &str) {
        let e = lasterr();
        self.warn(&format!("{}: {}", m, e));
    }

    fn update_status(&mut self, i: usize) {
        let s = &self.svd[i];
        let pre = s.pre;
        if self.pidchanged {
            let txt = if s.pid != 0 { format!("{}\n", s.pid) } else { String::new() };
            if let Err(e) = write_atomic(&format!("{}pid", pre), txt.as_bytes()) {
                self.warn(&format!("unable to rename {}pid.new to {}pid: {}", pre, pre, errstr(e)));
                return;
            }
            self.pidchanged = false;
        }
        let s = &self.svd[i];
        let mut st = String::from(match s.state {
            S_DOWN => "down",
            S_RUN => "run",
            _ => "finish",
        });
        if s.ctrl & C_PAUSE != 0 {
            st.push_str(", paused");
        }
        if s.ctrl & C_TERM != 0 {
            st.push_str(", got TERM");
        }
        if s.state != S_DOWN {
            match s.want {
                W_DOWN => st.push_str(", want down"),
                W_EXIT => st.push_str(", want exit"),
                _ => {}
            }
        }
        st.push('\n');
        if let Err(e) = write_atomic(&format!("{}stat", pre), st.as_bytes()) {
            self.warn(&format!("unable to rename {}stat.new to {}stat: {}", pre, pre, errstr(e)));
            return;
        }
        // compatível com o supervise do daemontools
        let mut b = [0u8; 20];
        taia_pack(s.start, &mut b[0..12]);
        let pid = s.pid as u32;
        b[12..16].copy_from_slice(&pid.to_le_bytes());
        b[16] = if s.ctrl & C_PAUSE != 0 { 1 } else { 0 };
        b[17] = if s.want == W_UP { b'u' } else { b'd' };
        b[18] = if s.ctrl & C_TERM != 0 { 1 } else { 0 };
        b[19] = s.state;
        if let Err(e) = write_atomic(&format!("{}status", pre), &b) {
            self.warn(&format!("unable to rename {}status.new to {}status: {}", pre, pre, errstr(e)));
        }
    }

    /// control/<c> personalizado. Devolve true se existiu e saiu com 0.
    fn custom(&mut self, i: usize, c: u8) -> bool {
        if self.svd[i].islog {
            return false;
        }
        let a = format!("control/{}", c as char);
        match stat(&a) {
            Some(st) => {
                if st.st_mode & libc::S_IXUSR == 0 {
                    return false;
                }
                let argv = Argv::new(&[a.as_str()]);
                let lw = self.logpipe[1];
                let pfx = format!("runsv {}: ", self.dir);
                let haslog = self.haslog;
                let pid = unsafe { libc::fork() };
                if pid == -1 {
                    self.warn_e(&format!("unable to fork for {}", a));
                    return false;
                }
                if pid == 0 {
                    unsafe {
                        if haslog && libc::dup2(lw, 1) == -1 {
                            eprint(&[&pfx, "warning: unable to setup stdout for ", &a]);
                        }
                    }
                    child_signals_reset();
                    argv.execv();
                    eprint(&[&pfx, "fatal: unable to run ", &a, ": ", &lasterr()]);
                    exit(111);
                }
                let mut w: c_int = 0;
                loop {
                    let r = unsafe { libc::waitpid(pid, &mut w, 0) };
                    if r == -1 {
                        if errno() == libc::EINTR {
                            continue;
                        }
                        self.warn_e(&format!("unable to wait for child {}", a));
                        return false;
                    }
                    break;
                }
                libc::WIFEXITED(w) && libc::WEXITSTATUS(w) == 0
            }
            None => {
                if errno() != libc::ENOENT {
                    self.warn_e(&format!("unable to stat {}", a));
                }
                false
            }
        }
    }

    fn stopservice(&mut self, i: usize) {
        if self.svd[i].pid != 0 && !self.custom(i, b't') {
            unsafe { libc::kill(self.svd[i].pid, libc::SIGTERM) };
            self.svd[i].ctrl |= C_TERM;
            self.update_status(i);
        }
        if self.svd[i].want == W_DOWN {
            unsafe { libc::kill(self.svd[i].pid, libc::SIGCONT) };
            self.custom(i, b'd');
            return;
        }
        if self.svd[i].want == W_EXIT {
            unsafe { libc::kill(self.svd[i].pid, libc::SIGCONT) };
            self.custom(i, b'x');
        }
    }

    fn startservice(&mut self, i: usize) {
        let argv = if self.svd[i].state == S_FINISH {
            let w = self.svd[i].wstat;
            let code = if libc::WIFEXITED(w) { libc::WEXITSTATUS(w).to_string() } else { "-1".to_string() };
            let low = (w & 0xff).to_string();
            Argv::new(&["./finish", code.as_str(), low.as_str()])
        } else {
            if !self.svd[i].islog {
                self.custom(i, b'u');
            }
            Argv::new(&["./run"])
        };
        if self.svd[i].pid != 0 {
            self.stopservice(i);
        }
        let islog = self.svd[i].islog;
        let (haslog, lp) = (self.haslog, self.logpipe);
        let pfx = format!("runsv {}: fatal: ", self.dir);
        let pid = unsafe { libc::fork() };
        if pid == -1 {
            self.warn_e("unable to fork, sleeping");
            sleep_ms(5000);
            return;
        }
        if pid == 0 {
            unsafe {
                if haslog {
                    if islog {
                        if libc::dup2(lp[0], 0) == -1 {
                            eprint(&[&pfx, "unable to setup filedescriptor for ./log/run"]);
                            libc::_exit(111);
                        }
                        libc::close(lp[1]);
                        let d = cs("./log");
                        if libc::chdir(d.as_ptr()) == -1 {
                            eprint(&[&pfx, "unable to change directory to ./log: ", &lasterr()]);
                            libc::_exit(111);
                        }
                    } else {
                        if libc::dup2(lp[1], 1) == -1 {
                            eprint(&[&pfx, "unable to setup filedescriptor for ./run"]);
                            libc::_exit(111);
                        }
                        libc::close(lp[0]);
                    }
                }
                child_signals_reset();
                libc::setsid();
            }
            argv.execv();
            let what = if islog { "./log/run" } else if argv_is_finish(&argv) { "./finish" } else { "./run" };
            eprint(&[&pfx, "unable to start ", what, ": ", &lasterr()]);
            exit(111);
        }
        let s = &mut self.svd[i];
        if s.state != S_FINISH {
            s.start = taia_now();
            s.state = S_RUN;
        }
        s.pid = pid;
        self.pidchanged = true;
        s.ctrl = 0;
        self.update_status(i);
    }

    fn ctrl(&mut self, i: usize, c: u8) {
        let sig = match c {
            b'd' => {
                self.svd[i].want = W_DOWN;
                self.update_status(i);
                if self.svd[i].pid != 0 && self.svd[i].state != S_FINISH {
                    self.stopservice(i);
                }
                return;
            }
            b'u' => {
                self.svd[i].want = W_UP;
                self.update_status(i);
                if self.svd[i].pid == 0 {
                    self.startservice(i);
                }
                return;
            }
            b'x' => {
                if self.svd[i].islog {
                    return;
                }
                self.svd[i].want = W_EXIT;
                self.update_status(i);
                if self.svd[i].pid != 0 && self.svd[i].state != S_FINISH {
                    self.stopservice(i);
                }
                return;
            }
            b't' => {
                if self.svd[i].pid != 0 && self.svd[i].state != S_FINISH {
                    self.stopservice(i);
                }
                return;
            }
            b'k' => {
                if self.svd[i].pid != 0 && !self.custom(i, c) {
                    unsafe { libc::kill(self.svd[i].pid, libc::SIGKILL) };
                }
                self.svd[i].state = S_DOWN;
                return;
            }
            b'p' => {
                if self.svd[i].pid != 0 && !self.custom(i, c) {
                    unsafe { libc::kill(self.svd[i].pid, libc::SIGSTOP) };
                }
                self.svd[i].ctrl |= C_PAUSE;
                self.update_status(i);
                return;
            }
            b'c' => {
                if self.svd[i].pid != 0 && !self.custom(i, c) {
                    unsafe { libc::kill(self.svd[i].pid, libc::SIGCONT) };
                }
                self.svd[i].ctrl &= !C_PAUSE;
                self.update_status(i);
                return;
            }
            b'o' => {
                self.svd[i].want = W_DOWN;
                self.update_status(i);
                if self.svd[i].pid == 0 {
                    self.startservice(i);
                }
                return;
            }
            b'a' => libc::SIGALRM,
            b'h' => libc::SIGHUP,
            b'i' => libc::SIGINT,
            b'q' => libc::SIGQUIT,
            b'1' => libc::SIGUSR1,
            b'2' => libc::SIGUSR2,
            _ => return,
        };
        if self.svd[i].pid != 0 && !self.custom(i, c) {
            unsafe { libc::kill(self.svd[i].pid, sig) };
        }
    }

    fn setup_supervise(&mut self, i: usize) {
        let base = if i == 1 { "log/supervise" } else { "supervise" };
        let cb = cs(base);
        if unsafe { libc::mkdir(cb.as_ptr(), 0o700) } == -1 {
            // supervise pode ser symlink (no Void aponta pra /run/runit/supervise.X)
            let mut buf = [0u8; 256];
            let r = unsafe { libc::readlink(cb.as_ptr(), buf.as_mut_ptr() as *mut libc::c_char, 256) };
            if r != -1 {
                if r == 256 {
                    self.fatal(&format!("unable to readlink ./{}: symbolic link too long", base));
                }
                let mut t = buf[..r as usize].to_vec();
                // destino relativo é relativo ao diretório do link
                if i == 1 && t.first() != Some(&b'/') {
                    let mut p = b"log/".to_vec();
                    p.extend_from_slice(&t);
                    t = p;
                }
                let ct = cs_bytes(&t);
                unsafe { libc::mkdir(ct.as_ptr(), 0o700) };
            } else {
                let e = errno();
                if e != libc::ENOENT && e != libc::EINVAL {
                    self.fatal(&format!("unable to readlink ./{}: {}", base, errstr(e)));
                }
            }
        }
        let lock = format!("{}/lock", base);
        let fd = open(&lock, libc::O_WRONLY | libc::O_NONBLOCK | libc::O_APPEND | libc::O_CREAT, 0o600);
        if fd == -1 {
            self.fatal_e(&format!("unable to open {}", lock));
        }
        if unsafe { libc::flock(fd, libc::LOCK_EX | libc::LOCK_NB) } == -1 {
            self.fatal_e(&format!("unable to lock {}", lock));
        }
        let control = format!("{}/control", base);
        let cc = cs(&control);
        if unsafe { libc::mkfifo(cc.as_ptr(), 0o600) } == -1 && errno() != libc::EEXIST {
            self.fatal_e(&format!("unable to mkfifo {}", control));
        }
        let fdc = open(&control, libc::O_RDONLY | libc::O_NONBLOCK, 0);
        if fdc == -1 {
            self.fatal_e(&format!("unable to open {}", control));
        }
        let fdcw = open(&control, libc::O_WRONLY | libc::O_NONBLOCK, 0);
        if fdcw == -1 {
            self.fatal_e(&format!("unable to open {}", control));
        }
        let ok = format!("{}/ok", base);
        let co = cs(&ok);
        if unsafe { libc::mkfifo(co.as_ptr(), 0o600) } == -1 && errno() != libc::EEXIST {
            self.fatal_e(&format!("unable to mkfifo {}", ok));
        }
        let fdok = open(&ok, libc::O_RDONLY | libc::O_NONBLOCK, 0);
        if fdok == -1 {
            self.fatal_e(&format!("unable to open {}", ok));
        }
        let s = &mut self.svd[i];
        s.fdlock = fd;
        s.fdcontrol = fdc;
        s.fdcontrolwrite = fdcw;
        s.fdok = fdok;
    }
}

fn argv_is_finish(a: &Argv) -> bool {
    cstr_to_string(a.prog()) == "./finish"
}

pub fn main(args: Vec<String>) -> ! {
    if args.len() != 2 || args[1].starts_with('-') {
        eprint(&["usage: runsv dir\n"]);
        exit(1);
    }
    let dir = args[1].clone();
    let mut r = Runsv { dir: dir.clone(), svd: [Svd::new(false), Svd::new(true)], haslog: false, logpipe: [-1, -1], pidchanged: true };
    let sp = selfpipe(&[libc::SIGCHLD, libc::SIGTERM]);
    if sp == -1 {
        r.fatal_e("unable to create selfpipe");
    }
    if !chdir(&dir) {
        r.fatal_e("unable to change to directory");
    }
    if exists("down") {
        r.svd[0].want = W_DOWN;
    }
    match stat("log") {
        None => {
            if errno() != libc::ENOENT {
                r.warn_e("unable to stat() ./log");
            }
        }
        Some(st) => {
            if st.st_mode & libc::S_IFMT != libc::S_IFDIR {
                r.warn("./log: not a directory.");
            } else {
                r.haslog = true;
                if exists("log/down") {
                    r.svd[1].want = W_DOWN;
                }
                let mut p = [0 as c_int; 2];
                if unsafe { libc::pipe2(p.as_mut_ptr(), libc::O_CLOEXEC) } == -1 {
                    r.fatal_e("unable to create log pipe");
                }
                r.logpipe = p;
            }
        }
    }
    r.setup_supervise(0);
    if r.haslog {
        r.setup_supervise(1);
    }
    r.update_status(0);
    if r.haslog {
        r.pidchanged = true;
        r.update_status(1);
    }

    loop {
        if r.haslog && r.svd[1].pid == 0 && r.svd[1].want == W_UP {
            r.startservice(1);
        }
        if r.svd[0].pid == 0 && (r.svd[0].want == W_UP || r.svd[0].state == S_FINISH) {
            r.startservice(0);
        }

        let mut fds = vec![
            libc::pollfd { fd: sp, events: libc::POLLIN, revents: 0 },
            libc::pollfd { fd: r.svd[0].fdcontrol, events: libc::POLLIN, revents: 0 },
        ];
        if r.haslog {
            fds.push(libc::pollfd { fd: r.svd[1].fdcontrol, events: libc::POLLIN, revents: 0 });
        }
        unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, 3_600_000) };

        let mut term = false;
        for s in drain(sp) {
            if s == libc::SIGTERM {
                term = true;
            }
        }
        if term {
            r.ctrl(0, b'x');
        }

        // filhos que terminaram
        loop {
            let mut w: c_int = 0;
            let child = unsafe { libc::waitpid(-1, &mut w, libc::WNOHANG) };
            if child <= 0 {
                break;
            }
            if child == r.svd[0].pid {
                r.svd[0].pid = 0;
                r.pidchanged = true;
                r.svd[0].wstat = w;
                r.svd[0].ctrl &= !C_TERM;
                if r.svd[0].state != S_FINISH && exists("finish") {
                    r.svd[0].state = S_FINISH;
                    r.update_status(0);
                    continue;
                }
                r.svd[0].state = S_DOWN;
                let started = r.svd[0].start;
                r.svd[0].start = taia_now();
                r.update_status(0);
                if r.svd[0].start.sec < started.sec + 1
                    || (r.svd[0].start.sec == started.sec + 1 && r.svd[0].start.nano < started.nano)
                {
                    sleep_ms(1000);
                }
            }
            if r.haslog && child == r.svd[1].pid {
                r.svd[1].pid = 0;
                r.pidchanged = true;
                r.svd[1].state = S_DOWN;
                r.svd[1].ctrl &= !C_TERM;
                let started = r.svd[1].start;
                r.svd[1].start = taia_now();
                r.update_status(1);
                if r.svd[1].start.sec < started.sec + 1
                    || (r.svd[1].start.sec == started.sec + 1 && r.svd[1].start.nano < started.nano)
                {
                    sleep_ms(1000);
                }
            }
        }

        for i in 0..(if r.haslog { 2 } else { 1 }) {
            let mut b = [0u8; 1];
            loop {
                let n = unsafe { libc::read(r.svd[i].fdcontrol, b.as_mut_ptr() as *mut libc::c_void, 1) };
                if n != 1 {
                    break;
                }
                r.ctrl(i, b[0]);
            }
        }

        if r.svd[0].want == W_EXIT && r.svd[0].state == S_DOWN {
            if r.svd[1].pid == 0 {
                exit(0);
            }
            if r.svd[1].want != W_EXIT {
                r.svd[1].want = W_EXIT;
                r.update_status(1);
                close(r.logpipe[1]);
                close(r.logpipe[0]);
                r.logpipe = [-1, -1];
            }
        }
    }
}
