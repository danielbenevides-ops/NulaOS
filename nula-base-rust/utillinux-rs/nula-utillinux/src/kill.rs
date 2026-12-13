//! kill(1) do util-linux (misc-utils/kill.c, com lib/signames.c e pedaços de lib/procfs.c).
//! Licença: BSD-4-Clause-UC (kill.c, Universidade da Califórnia); signames.c é domínio público;
//! o pedaço do procfs.c é LGPL-2.1-or-later.
//!
//! Segue o kill 2.41.4 (o do Void): `-l 0xMÁSCARA`, `--list=0x...` e `-d/--show-process-state`.
//! Com NULA_UL_COMPAT=2.39 faz como o 2.39 (sem essas opções; ajuda e versão do 2.39).
//!
//! O Void não instala o kill do util-linux (o /usr/bin/kill de lá é o do procps-ng), então aqui
//! não existe "C" pra onde repassar: tudo é feito em Rust, inclusive -h e -V. Num locale com
//! tradução as mensagens saem em inglês.

use crate::comum::{eprint_bytes, errno, fim, short_name, Out};
use crate::numeros::{str2num_or_err, ul_strtou64};

const KILL_EXIT_SOMEOK: i32 = 64;
const KILL_FIELD_WIDTH: usize = 11;
const KILL_OUTPUT_WIDTH: usize = 72;
const NSIG: i32 = 65;

/// Tabela do lib/signames.c (só os sinais que existem no Linux com a glibc atual).
const SIGNAMES: [(&str, i32); 34] = [
    ("HUP", libc::SIGHUP),
    ("INT", libc::SIGINT),
    ("QUIT", libc::SIGQUIT),
    ("ILL", libc::SIGILL),
    ("TRAP", libc::SIGTRAP),
    ("ABRT", libc::SIGABRT),
    ("IOT", libc::SIGIOT),
    ("BUS", libc::SIGBUS),
    ("FPE", libc::SIGFPE),
    ("KILL", libc::SIGKILL),
    ("USR1", libc::SIGUSR1),
    ("SEGV", libc::SIGSEGV),
    ("USR2", libc::SIGUSR2),
    ("PIPE", libc::SIGPIPE),
    ("ALRM", libc::SIGALRM),
    ("TERM", libc::SIGTERM),
    ("STKFLT", libc::SIGSTKFLT),
    ("CHLD", libc::SIGCHLD),
    ("CLD", libc::SIGCHLD),
    ("CONT", libc::SIGCONT),
    ("STOP", libc::SIGSTOP),
    ("TSTP", libc::SIGTSTP),
    ("TTIN", libc::SIGTTIN),
    ("TTOU", libc::SIGTTOU),
    ("URG", libc::SIGURG),
    ("XCPU", libc::SIGXCPU),
    ("XFSZ", libc::SIGXFSZ),
    ("VTALRM", libc::SIGVTALRM),
    ("PROF", libc::SIGPROF),
    ("WINCH", libc::SIGWINCH),
    ("IO", libc::SIGIO),
    ("POLL", libc::SIGPOLL),
    ("PWR", libc::SIGPWR),
    ("SYS", libc::SIGSYS),
];

fn rtmin() -> i32 {
    libc::SIGRTMIN()
}
fn rtmax() -> i32 {
    libc::SIGRTMAX()
}

fn compat239() -> bool {
    std::env::var("NULA_UL_COMPAT").map(|v| v == "2.39").unwrap_or(false)
}

fn espaco(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

/// strtol(s, &end, 10) da glibc: (valor com saturação, errno ERANGE?, fim)
fn strtol(s: &[u8]) -> (i64, bool, usize) {
    let mut i = 0;
    while i < s.len() && espaco(s[i]) {
        i += 1;
    }
    let mut neg = false;
    if i < s.len() && (s[i] == b'+' || s[i] == b'-') {
        neg = s[i] == b'-';
        i += 1;
    }
    let ini = i;
    let mut v: u64 = 0;
    let mut est = false;
    while i < s.len() && s[i].is_ascii_digit() {
        match v.checked_mul(10).and_then(|x| x.checked_add((s[i] - b'0') as u64)) {
            Some(x) => v = x,
            None => est = true,
        }
        i += 1;
    }
    if i == ini {
        return (0, false, 0);
    }
    if neg {
        if est || v > (i64::MAX as u64) + 1 {
            return (i64::MIN, true, i);
        }
        ((v as i64).wrapping_neg(), false, i)
    } else {
        if est || v > i64::MAX as u64 {
            return (i64::MAX, true, i);
        }
        (v as i64, false, i)
    }
}

fn comeca_ci(s: &[u8], p: &[u8]) -> bool {
    s.len() >= p.len() && s[..p.len()].eq_ignore_ascii_case(p)
}

fn rtsig_to_signum(mut sig: &[u8]) -> i32 {
    let mut maxi = false;
    if comeca_ci(sig, b"min+") {
        sig = &sig[4..];
    } else if comeca_ci(sig, b"max-") {
        sig = &sig[4..];
        maxi = true;
    }
    if sig.first().map_or(true, |c| !c.is_ascii_digit()) {
        return -1;
    }
    let (v, erro, fim) = strtol(sig);
    let num = v as i32;
    if fim == 0 || erro || num < 0 {
        return -1;
    }
    let num = if maxi { rtmax().wrapping_sub(num) } else { rtmin().wrapping_add(num) };
    if num < rtmin() || rtmax() < num {
        return -1;
    }
    num
}

fn signame_to_signum(mut sig: &[u8]) -> i32 {
    if comeca_ci(sig, b"sig") {
        sig = &sig[3..];
    }
    if comeca_ci(sig, b"rt") {
        return rtsig_to_signum(&sig[2..]);
    }
    for (n, v) in SIGNAMES {
        if n.as_bytes().eq_ignore_ascii_case(sig) {
            return v;
        }
    }
    -1
}

fn signum_to_signame(signum: i32) -> Option<&'static str> {
    SIGNAMES.iter().find(|(_, v)| *v == signum).map(|(n, _)| *n)
}

fn arg_to_signum(arg: &[u8], maskbit: bool) -> i32 {
    if arg.first().map_or(false, |c| c.is_ascii_digit()) {
        let (v, erro, fim) = strtol(arg);
        let mut numsig = v as i32;
        if NSIG <= numsig && maskbit && (numsig & 128) != 0 {
            numsig -= 128;
        }
        if erro || fim != arg.len() || numsig < 0 || NSIG <= numsig {
            return -1;
        }
        return numsig;
    }
    signame_to_signum(arg)
}

fn nome_sinal(signum: i32, nl: bool) -> Vec<u8> {
    let mut s = if let Some(n) = signum_to_signame(signum) {
        n.as_bytes().to_vec()
    } else if rtmin() <= signum && signum <= rtmax() {
        format!("RT{}", signum - rtmin()).into_bytes()
    } else {
        format!("{}", signum).into_bytes()
    };
    if nl {
        s.push(b'\n');
    }
    s
}

fn mascara(m: u64, sep: u8) -> Vec<u8> {
    let mut s = Vec::new();
    for i in 0..64 {
        if (1u64 << i) & m != 0 {
            s.extend_from_slice(&nome_sinal(i + 1, false));
            s.push(sep);
        }
    }
    s
}

/// get_terminal_width(): ioctl no stdout, senão $COLUMNS, senão o padrão
fn largura_terminal(padrao: usize) -> usize {
    let mut ws: libc::winsize = unsafe { std::mem::zeroed() };
    let mut c: i64 = 0;
    if unsafe { libc::ioctl(1, libc::TIOCGWINSZ, &mut ws) } == 0 {
        c = ws.ws_col as i64;
    }
    if c <= 0 {
        c = -1;
        if let Some(v) = std::env::var_os("COLUMNS") {
            use std::os::unix::ffi::OsStrExt;
            let b = v.as_bytes();
            let (x, erro, fim) = strtol(b);
            if !erro && fim == b.len() && fim > 0 && x > 0 && x <= i32::MAX as i64 {
                c = x;
            }
        }
    }
    if c > 0 {
        c as usize
    } else {
        padrao
    }
}

fn lista_sinais(pretty: bool) -> Vec<u8> {
    let mut s = Vec::new();
    if !pretty {
        let mut lpos = 0usize;
        for (n, _) in SIGNAMES {
            let lth = 1 + n.len();
            if KILL_OUTPUT_WIDTH < lpos + lth {
                s.push(b'\n');
                lpos = 0;
            } else if lpos != 0 {
                s.push(b' ');
            }
            lpos += lth;
            s.extend_from_slice(n.as_bytes());
        }
        s.extend_from_slice(b" RT<N> RTMIN+<N> RTMAX-<N>\n");
        return s;
    }
    let width = largura_terminal(KILL_OUTPUT_WIDTH + 1).wrapping_sub(1);
    let mut lpos = 0usize;
    let mut um = |s: &mut Vec<u8>, num: i32, nome: &str| {
        if width < lpos + KILL_FIELD_WIDTH {
            s.push(b'\n');
            lpos = 0;
        }
        lpos += KILL_FIELD_WIDTH;
        s.extend_from_slice(format!("{:2} {:<8}", num, nome).as_bytes());
    };
    for (n, v) in SIGNAMES {
        um(&mut s, v, n);
    }
    um(&mut s, rtmin(), "RTMIN");
    um(&mut s, rtmax(), "RTMAX");
    s.push(b'\n');
    s
}

const AJUDA_241: &str = " -l, --list[=<signal>|=0x<sigmask>]\n                        list signal names, convert a signal number to a name,\n                         or convert a signal mask to names\n -L, --table            list signal names and numbers\n -r, --require-handler  do not send signal if signal handler is not present\n -d, --show-process-state <pid>\n                        show signal related fields in /proc/<pid>/status\n";
const AJUDA_239: &str = " -l, --list[=<signal>]  list signal names, or convert a signal number to a name\n -L, --table            list signal names and numbers\n -r, --require-handler  do not send signal if signal handler is not present\n";

struct Ctl {
    prog: Vec<u8>,
    out: Out,
    numsig: i32,
    sigdata: i32,
    follow_ups: Vec<(i32, i32)>,
    check_all: bool,
    do_kill: bool,
    do_pid: bool,
    require_handler: bool,
    use_sigval: bool,
    timeout: bool,
    verbose: bool,
}

impl Ctl {
    fn sai(&mut self, code: i32) -> ! {
        let p = self.prog.clone();
        fim(&mut self.out, &p, code, 1)
    }

    fn errx(&mut self, msg: &[u8]) -> ! {
        let mut m = self.prog.clone();
        m.extend_from_slice(b": ");
        m.extend_from_slice(msg);
        m.push(b'\n');
        eprint_bytes(&m);
        self.sai(1)
    }

    fn err(&mut self, msg: &[u8], e: i32) -> ! {
        crate::comum::warn(&self.prog, msg, e);
        self.sai(1)
    }

    fn err_nosig(&mut self, nome: &[u8]) -> ! {
        let mut m = self.prog.clone();
        m.extend_from_slice(b": unknown signal ");
        m.extend_from_slice(nome);
        m.extend_from_slice(b"; valid signals:\n");
        eprint_bytes(&m);
        eprint_bytes(&lista_sinais(true));
        self.sai(1)
    }

    fn exclusivas(&mut self, b: &str) -> ! {
        self.errx(format!("--pid and {} are mutually exclusive", b).as_bytes())
    }

    fn usage(&mut self) -> ! {
        let mut s = b"\nUsage:\n ".to_vec();
        s.extend_from_slice(&self.prog);
        s.extend_from_slice(b" [options] <pid>|<name>...\n\nForcibly terminate a process.\n\nOptions:\n");
        s.extend_from_slice(b" -a, --all              do not restrict the name-to-pid conversion to processes\n                          with the same uid as the present process\n -s, --signal <signal>  send this <signal> instead of SIGTERM\n -q, --queue <value>    use sigqueue(2), not kill(2), and pass <value> as data\n     --timeout <milliseconds> <follow-up signal>\n                        wait up to timeout and send follow-up signal\n -p, --pid              print pids without signaling them\n");
        s.extend_from_slice(if compat239() { AJUDA_239 } else { AJUDA_241 }.as_bytes());
        s.extend_from_slice(b"     --verbose          print pids that will be signaled\n\n -h, --help             display this help\n -V, --version          display version\n\nFor more details see kill(1).\n");
        self.out.put(&s);
        self.sai(0)
    }

    fn versao(&mut self) -> ! {
        let mut s = self.prog.clone();
        s.extend_from_slice(if compat239() { b" from util-linux 2.39.3" } else { b" from util-linux 2.41.4" });
        s.extend_from_slice(b" (with: sigqueue, pidfd)\n");
        self.out.put(&s);
        self.sai(0)
    }

    /// -l 0x... / --list=0x...: devolve true se tratou
    fn lista_mascara(&mut self, arg: &[u8], msg_arg: &[u8]) {
        if compat239() || arg.len() < 2 || arg[0] != b'0' || arg[1] != b'x' {
            return;
        }
        match ul_strtou64(&arg[2..], 16) {
            Ok(m) => {
                let s = mascara(m, b'\n');
                self.out.put(&s);
                self.sai(0)
            }
            Err(_) => {
                let mut m = b"invalid sigmask format: ".to_vec();
                m.extend_from_slice(msg_arg);
                self.errx(&m)
            }
        }
    }

    fn estado(&mut self, pid: i32) -> ! {
        let dir = format!("/proc/{}", pid as u32 as usize);
        let cdir = std::ffi::CString::new(dir.clone()).unwrap_or_default();
        let fd = unsafe { libc::open(cdir.as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC) };
        if fd < 0 {
            let e = errno();
            self.err(b"failed to initialize procfs handler", e);
        }
        let dados = std::fs::read(format!("{}/status", dir));
        unsafe { libc::close(fd) };
        let dados = match dados {
            Ok(d) => d,
            Err(e) => {
                let e = e.raw_os_error().unwrap_or(0);
                self.err(format!("cannot open /proc/{}/status", pid).as_bytes(), e)
            }
        };
        const CAMPOS: [(&[u8], &str); 5] = [
            (b"SigPnd:\t", "Pending (thread)"),
            (b"ShdPnd:\t", "Pending (process)"),
            (b"SigBlk:\t", "Blocked"),
            (b"SigIgn:\t", "Ignored"),
            (b"SigCgt:\t", "Caught"),
        ];
        // fgets com buffer de BUFSIZ (8192)
        let mut i = 0;
        while i < dados.len() {
            let mut j = i;
            while j < dados.len() && j - i < 8191 {
                j += 1;
                if dados[j - 1] == b'\n' {
                    break;
                }
            }
            let linha = &dados[i..j];
            i = j;
            let linha = linha.split(|&c| c == 0).next().unwrap_or(&[]);
            for (chave, rotulo) in CAMPOS {
                if linha.starts_with(chave) {
                    let mut val = &linha[chave.len()..];
                    while let Some(&c) = val.last() {
                        if espaco(c) {
                            val = &val[..val.len() - 1];
                        } else {
                            break;
                        }
                    }
                    match ul_strtou64(val, 16) {
                        Err(_) => {
                            let mut m = self.prog.clone();
                            m.extend_from_slice(b": unexpected sigmask format: ");
                            m.extend_from_slice(val);
                            m.extend_from_slice(b" (");
                            m.extend_from_slice(chave);
                            m.extend_from_slice(b")\n");
                            eprint_bytes(&m);
                        }
                        Ok(0) => {}
                        Ok(m) => {
                            let mut s = rotulo.as_bytes().to_vec();
                            s.extend_from_slice(b": ");
                            s.extend_from_slice(&mascara(m, b' '));
                            s.push(b'\n');
                            self.out.put(&s);
                        }
                    }
                }
            }
        }
        self.sai(0)
    }

    /// check_signal_handler(): <= 0 quer dizer "não manda"
    fn tem_tratador(&mut self, pid: i32) -> i32 {
        if !self.require_handler {
            return 1;
        }
        let dir = format!("/proc/{}", pid as u32 as usize);
        let cdir = std::ffi::CString::new(dir).unwrap_or_default();
        let dfd = unsafe { libc::open(cdir.as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC) };
        if dfd < 0 {
            return -libc::ENOMEM;
        }
        let fd = unsafe { libc::openat(dfd, b"stat\0".as_ptr() as *const libc::c_char, libc::O_RDONLY | libc::O_CLOEXEC) };
        unsafe { libc::close(dfd) };
        if fd < 0 {
            return -libc::EINVAL;
        }
        let mut buf = vec![0u8; 8192];
        let mut n = 0usize;
        while n < buf.len() {
            let r = unsafe { libc::read(fd, buf[n..].as_mut_ptr() as *mut libc::c_void, buf.len() - n) };
            if r < 0 {
                if errno() == libc::EINTR || errno() == libc::EAGAIN {
                    continue;
                }
                break;
            }
            if r == 0 {
                break;
            }
            n += r as usize;
        }
        unsafe { libc::close(fd) };
        if n == 0 {
            return -libc::EINVAL;
        }
        buf.truncate(n);
        for c in buf.iter_mut() {
            if *c == 0 {
                *c = b' ';
            }
        }
        buf[n - 1] = 0;
        let s = &buf[..n - 1];
        // strtok_r com " " e o pulo do nome do processo (campo 2)
        let mut k = 0usize;
        let mut i = 0usize;
        let mut sigcgt: Option<u64> = None;
        loop {
            while k < s.len() && s[k] == b' ' {
                k += 1;
            }
            if k >= s.len() {
                break;
            }
            let ini = k;
            while k < s.len() && s[k] != b' ' {
                k += 1;
            }
            let tok = &s[ini..k];
            if k < s.len() {
                k += 1;
            }
            i += 1;
            if i == 34 {
                sigcgt = ul_strtou64(tok, 10).ok();
                if sigcgt.is_none() {
                    return -libc::EINVAL;
                }
                break;
            }
            if i == 2 {
                if let Some(p) = s[k.min(s.len())..].iter().rposition(|&c| c == b')') {
                    k = k + p + 2;
                }
            }
        }
        let Some(sigcgt) = sigcgt else { return -libc::EINVAL };
        let has = 1u64.wrapping_shl((self.numsig - 1) as u32) & sigcgt != 0;
        if self.verbose && !has {
            let m = format!("not signalling pid {}, it has no userspace handler for signal {}\n", pid, self.numsig);
            self.out.put(m.as_bytes());
        }
        has as i32
    }

    fn com_timeout(&mut self, pid: i32) -> i32 {
        // siginfo_t do kill_with_timeout(): si_code SI_QUEUE, valor = use_sigval ? 1 : numsig
        let mut info = [0u8; 128];
        let por = |b: &mut [u8; 128], off: usize, v: i32| b[off..off + 4].copy_from_slice(&v.to_ne_bytes());
        por(&mut info, 0, self.numsig);
        por(&mut info, 8, libc::SI_QUEUE);
        por(&mut info, 16, unsafe { libc::getpid() });
        por(&mut info, 20, unsafe { libc::getuid() } as i32);
        por(&mut info, 24, if self.use_sigval { 1 } else { self.numsig });
        let pfd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) } as i32;
        if pfd < 0 {
            let e = errno();
            self.err(format!("pidfd_open() failed: {}", pid).as_bytes(), e);
        }
        if unsafe { libc::syscall(libc::SYS_pidfd_send_signal, pfd, self.numsig, info.as_ptr(), 0) } < 0 {
            let e = errno();
            self.err(b"pidfd_send_signal() failed", e);
        }
        let fus = self.follow_ups.clone();
        for (periodo, sig) in fus {
            let mut p = libc::pollfd { fd: pfd, events: libc::POLLIN, revents: 0 };
            let n = unsafe { libc::poll(&mut p, 1, periodo) };
            if n < 0 {
                let e = errno();
                self.err(b"poll() failed", e);
            }
            if n == 0 {
                por(&mut info, 0, sig);
                if self.verbose {
                    let m = format!("timeout, sending signal {} to pid {}\n", sig, pid);
                    self.out.put(m.as_bytes());
                }
                if unsafe { libc::syscall(libc::SYS_pidfd_send_signal, pfd, sig, info.as_ptr(), 0) } < 0 {
                    let e = errno();
                    self.err(b"pidfd_send_signal() failed", e);
                }
            }
        }
        0
    }

    fn manda(&mut self, pid: i32, arg: &[u8]) -> i32 {
        if self.verbose {
            let m = format!("sending signal {} to pid {}\n", self.numsig, pid);
            self.out.put(m.as_bytes());
        }
        if self.do_pid {
            let m = format!("{}\n", pid);
            self.out.put(m.as_bytes());
            return 0;
        }
        let rc = if self.timeout {
            self.com_timeout(pid)
        } else if self.use_sigval {
            // sigqueue() da glibc: rt_sigqueueinfo com SI_QUEUE, pid e uid de quem manda
            let mut info = [0u8; 128];
            info[0..4].copy_from_slice(&self.numsig.to_ne_bytes());
            info[8..12].copy_from_slice(&libc::SI_QUEUE.to_ne_bytes());
            info[16..20].copy_from_slice(&unsafe { libc::getpid() }.to_ne_bytes());
            info[20..24].copy_from_slice(&unsafe { libc::getuid() }.to_ne_bytes());
            info[24..28].copy_from_slice(&self.sigdata.to_ne_bytes());
            unsafe { libc::syscall(libc::SYS_rt_sigqueueinfo, pid, self.numsig, info.as_ptr()) as i32 }
        } else {
            unsafe { libc::kill(pid, self.numsig) }
        };
        if rc < 0 {
            let e = errno();
            let mut m = b"sending signal to ".to_vec();
            m.extend_from_slice(arg);
            m.extend_from_slice(b" failed");
            crate::comum::warn(&self.prog, &m, e);
        }
        rc
    }
}

/// procfs_dirent_get_name(): o nome entre os parênteses do /proc/PID/stat (até 32 bytes)
fn nome_processo(dfd: i32, d: &[u8]) -> Option<Vec<u8>> {
    let mut caminho = d.to_vec();
    caminho.extend_from_slice(b"/stat\0");
    let fd = unsafe { libc::openat(dfd, caminho.as_ptr() as *const libc::c_char, libc::O_RDONLY | libc::O_CLOEXEC) };
    if fd < 0 {
        return None;
    }
    // fgets(tmp, 1024): até 1023 bytes ou o primeiro \n
    let mut buf = [0u8; 1023];
    let mut n = 0usize;
    loop {
        if n >= buf.len() {
            break;
        }
        let r = unsafe { libc::read(fd, buf[n..].as_mut_ptr() as *mut libc::c_void, buf.len() - n) };
        if r <= 0 {
            break;
        }
        n += r as usize;
        if buf[..n].contains(&b'\n') {
            break;
        }
    }
    unsafe { libc::close(fd) };
    if n == 0 {
        return None;
    }
    let mut l = &buf[..n];
    if let Some(k) = l.iter().position(|&c| c == b'\n') {
        l = &l[..=k];
    }
    let l = l.split(|&c| c == 0).next().unwrap_or(&[]);
    let mut p = 0;
    while p < l.len() && l[p] != b'(' {
        p += 1;
    }
    while p < l.len() && l[p] == b'(' {
        p += 1;
    }
    let mut e = p;
    while e < l.len() && l[e] != b')' {
        e += 1;
    }
    let sz = (e - p).min(32);
    Some(l[p..p + sz].to_vec())
}

pub fn main(argv: Vec<Vec<u8>>) -> i32 {
    let mut ctl = Ctl {
        prog: short_name(&argv[0]),
        out: Out::new(),
        numsig: libc::SIGTERM,
        sigdata: 0,
        follow_ups: Vec::new(),
        check_all: false,
        do_kill: false,
        do_pid: false,
        require_handler: false,
        use_sigval: false,
        timeout: false,
        verbose: false,
    };
    let c239 = compat239();
    let a = &argv[1..];
    let mut i = 0usize;
    while i < a.len() {
        let arg = a[i].as_slice();
        let resto = a.len() - i; // argc do C
        if arg.first() != Some(&b'-') {
            break;
        }
        if arg == b"--" {
            i += 1;
            break;
        }
        if matches!(arg, b"-v" | b"-V" | b"--version") {
            ctl.versao();
        }
        if matches!(arg, b"-h" | b"--help") {
            ctl.usage();
        }
        if arg == b"--verbose" {
            ctl.verbose = true;
            i += 1;
            continue;
        }
        if matches!(arg, b"-a" | b"--all") {
            ctl.check_all = true;
            i += 1;
            continue;
        }
        if matches!(arg, b"-l" | b"--list") {
            if resto < 2 {
                let s = lista_sinais(false);
                ctl.out.put(&s);
                ctl.sai(0);
            }
            if 2 < resto {
                ctl.errx(b"too many arguments");
            }
            let x = a[i + 1].as_slice();
            ctl.lista_mascara(x, x);
            ctl.numsig = arg_to_signum(x, true);
            if ctl.numsig < 0 {
                let mut m = b"unknown signal: ".to_vec();
                m.extend_from_slice(x);
                ctl.errx(&m);
            }
            let s = nome_sinal(ctl.numsig, true);
            ctl.out.put(&s);
            ctl.sai(0);
        }
        if arg.starts_with(b"--list=") || arg.starts_with(b"-l=") {
            let k = arg.iter().position(|&c| c == b'=').unwrap_or(0);
            let p = &arg[k + 1..];
            ctl.lista_mascara(p, p);
            ctl.numsig = arg_to_signum(p, true);
            if ctl.numsig < 0 {
                let mut m = b"unknown signal: ".to_vec();
                m.extend_from_slice(p);
                ctl.errx(&m);
            }
            let s = nome_sinal(ctl.numsig, true);
            ctl.out.put(&s);
            ctl.sai(0);
        }
        if matches!(arg, b"-L" | b"--table") {
            let s = lista_sinais(true);
            ctl.out.put(&s);
            ctl.sai(0);
        }
        if !c239 {
            if matches!(arg, b"-d" | b"--show-process-state") {
                if resto < 2 {
                    ctl.errx(b"too few arguments");
                }
                if 2 < resto {
                    ctl.errx(b"too many arguments");
                }
                let prog = ctl.prog.clone();
                let pid = str2num_or_err(&mut ctl.out, &prog, &a[i + 1], 10, b"invalid pid argument", 1, i32::MAX as i64) as i32;
                ctl.estado(pid);
            }
            if arg.starts_with(b"-d=") || arg.starts_with(b"--show-process-state=") {
                let k = arg.iter().position(|&c| c == b'=').unwrap_or(0);
                let prog = ctl.prog.clone();
                let pid = str2num_or_err(&mut ctl.out, &prog, &arg[k + 1..], 10, b"invalid pid argument", 1, i32::MAX as i64) as i32;
                ctl.estado(pid);
            }
        }
        if matches!(arg, b"-r" | b"--require-handler") {
            ctl.require_handler = true;
            i += 1;
            continue;
        }
        if matches!(arg, b"-p" | b"--pid") {
            ctl.do_pid = true;
            if ctl.do_kill {
                ctl.exclusivas("--signal");
            }
            if ctl.use_sigval {
                ctl.exclusivas("--queue");
            }
            i += 1;
            continue;
        }
        if matches!(arg, b"-s" | b"--signal") {
            if resto < 2 {
                ctl.errx(b"not enough arguments");
            }
            ctl.do_kill = true;
            if ctl.do_pid {
                ctl.exclusivas("--signal");
            }
            i += 1;
            let x = a[i].clone();
            ctl.numsig = arg_to_signum(&x, false);
            if ctl.numsig < 0 {
                ctl.err_nosig(&x);
            }
            i += 1;
            continue;
        }
        if matches!(arg, b"-q" | b"--queue") {
            if resto < 2 {
                let mut m = b"option '".to_vec();
                m.extend_from_slice(arg);
                m.extend_from_slice(b"' requires an argument");
                ctl.errx(&m);
            }
            if ctl.do_pid {
                ctl.exclusivas("--queue");
            }
            i += 1;
            let prog = ctl.prog.clone();
            ctl.sigdata = str2num_or_err(&mut ctl.out, &prog, &a[i], 10, b"argument error", i32::MIN as i64, i32::MAX as i64) as i32;
            ctl.use_sigval = true;
            i += 1;
            continue;
        }
        if arg == b"--timeout" {
            ctl.timeout = true;
            if resto < 2 {
                ctl.errx(b"option '--timeout' requires an argument");
            }
            i += 1;
            let prog = ctl.prog.clone();
            let periodo = str2num_or_err(&mut ctl.out, &prog, &a[i], 10, b"argument error", i32::MIN as i64, i32::MAX as i64) as i32;
            i += 1;
            if i >= a.len() {
                // o C lê argv[argc] (NULL) e cai com SIGSEGV
                unsafe {
                    libc::signal(libc::SIGSEGV, libc::SIG_DFL);
                    libc::raise(libc::SIGSEGV);
                    libc::_exit(139);
                }
            }
            let x = a[i].clone();
            let sig = arg_to_signum(&x, false);
            if sig < 0 {
                ctl.err_nosig(&x);
            }
            ctl.follow_ups.push((periodo, sig));
            i += 1;
            continue;
        }
        // -SINAL (ou -n, que pode ser um grupo depois que o sinal já foi dado)
        if ctl.do_kill {
            break;
        }
        let x = &arg[1..];
        ctl.numsig = arg_to_signum(x, false);
        if ctl.numsig < 0 {
            let mut m = b"invalid signal name or number: ".to_vec();
            m.extend_from_slice(x);
            ctl.errx(&m);
        }
        ctl.do_kill = true;
        if ctl.do_pid {
            ctl.exclusivas("--signal");
        }
        i += 1;
    }
    if i >= a.len() {
        ctl.errx(b"not enough arguments");
    }
    let mut nerrs = 0;
    let mut ct = 0;
    for arg in &a[i..] {
        let arg = arg.as_slice();
        let (v, erro, fimn) = strtol(arg);
        if !erro && fimn == arg.len() && fimn > 0 {
            let pid = v as i32;
            if ctl.tem_tratador(pid) <= 0 {
                continue;
            }
            if ctl.manda(pid, arg) != 0 {
                nerrs += 1;
            }
            ct += 1;
            continue;
        }
        let dir = unsafe { libc::opendir(b"/proc\0".as_ptr() as *const libc::c_char) };
        if dir.is_null() {
            continue;
        }
        let dfd = unsafe { libc::dirfd(dir) };
        let uid = if !ctl.check_all { unsafe { libc::getuid() } } else { 0 };
        let mut achou = false;
        loop {
            let d = unsafe { libc::readdir(dir) };
            if d.is_null() {
                break;
            }
            let nome = unsafe { std::ffi::CStr::from_ptr((*d).d_name.as_ptr()) }.to_bytes().to_vec();
            if nome == b"." || nome == b".." {
                continue;
            }
            let tipo = unsafe { (*d).d_type };
            let processo = (tipo == libc::DT_DIR || tipo == libc::DT_UNKNOWN) && nome.first().map_or(false, |c| c.is_ascii_digit());
            if !ctl.check_all {
                if !processo {
                    continue;
                }
                let mut st: libc::stat = unsafe { std::mem::zeroed() };
                let mut cn = nome.clone();
                cn.push(0);
                if unsafe { libc::fstatat(dfd, cn.as_ptr() as *const libc::c_char, &mut st, 0) } != 0 || st.st_uid != uid {
                    continue;
                }
            }
            if !processo {
                continue;
            }
            match nome_processo(dfd, &nome) {
                Some(n) if n == arg => {}
                _ => continue,
            }
            let Ok(p) = ul_strtou64(&nome, 10) else { continue };
            let pid = p as i32;
            if ctl.tem_tratador(pid) <= 0 {
                continue;
            }
            if ctl.manda(pid, arg) != 0 {
                nerrs += 1;
            }
            ct += 1;
            achou = true;
        }
        unsafe { libc::closedir(dir) };
        if !achou {
            nerrs += 1;
            ct += 1;
            let mut m = ctl.prog.clone();
            m.extend_from_slice(b": cannot find process \"");
            m.extend_from_slice(arg);
            m.extend_from_slice(b"\"\n");
            eprint_bytes(&m);
        }
    }
    if ct != 0 && nerrs == 0 {
        ctl.sai(0);
    }
    if ct == nerrs {
        ctl.sai(1);
    }
    ctl.sai(KILL_EXIT_SOMEOK)
}
