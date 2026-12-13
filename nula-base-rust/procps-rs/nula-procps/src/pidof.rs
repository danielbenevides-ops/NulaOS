//! pidof compatível com o do procps-ng 4.0.6 (o Void usa o pidof do procps-ng; o Ubuntu usa o do
//! sysvinit). Mesma regra de casamento (argv[0], nome-base, exe, scripts com -x, "setproctitle"),
//! mesma ordem de saída (do último achado pro primeiro) e os mesmos avisos.
//!
//! Diferença de implementação (não de saída): o C lê /proc/PID/stat de todo processo; aqui o stat
//! só é lido quando o comm é preciso (-w, -x, argv[0] com espaço) ou com LIBPROC_HIDE_KERNEL.

use crate::cio::{self, cstr, out, pf, warnx};
use crate::getopt::{Ev, Getopt, Has, LongOpt};
use crate::proc;

const LONGOPTS: [LongOpt; 9] = [
    LongOpt { name: "check-root", has: Has::No, val: b'c' as i32 },
    LongOpt { name: "single-shot", has: Has::No, val: b's' as i32 },
    LongOpt { name: "omit-pid", has: Has::Req, val: b'o' as i32 },
    LongOpt { name: "separator", has: Has::Req, val: b'S' as i32 },
    LongOpt { name: "quiet", has: Has::No, val: b'q' as i32 },
    LongOpt { name: "with-workers", has: Has::No, val: b'w' as i32 },
    LongOpt { name: "lightweight", has: Has::No, val: b't' as i32 },
    LongOpt { name: "help", has: Has::No, val: b'h' as i32 },
    LongOpt { name: "version", has: Has::No, val: b'V' as i32 },
];

fn basename(s: &[u8]) -> &[u8] {
    match s.iter().rposition(|&c| c == b'/') {
        Some(k) => &s[k + 1..],
        None => s,
    }
}

fn readlink(path: &[u8]) -> Vec<u8> {
    let c = cstr(path);
    let mut buf = vec![0u8; 4096];
    loop {
        let n = unsafe { libc::readlink(c.as_ptr(), buf.as_mut_ptr() as *mut _, buf.len()) };
        if n < 0 {
            return Vec::new();
        }
        if (n as usize) < buf.len() {
            buf.truncate(n as usize);
            // o C guarda como string C: corta no primeiro NUL (não acontece em link)
            return buf;
        }
        let l = buf.len() * 2;
        buf.resize(l, 0);
    }
}

fn read_all(path: &[u8]) -> Option<Vec<u8>> {
    let c = cstr(path);
    let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC) };
    if fd < 0 {
        return None;
    }
    let mut v = Vec::with_capacity(512);
    let mut buf = [0u8; 4096];
    let mut ok = true;
    loop {
        let n = unsafe { libc::read(fd, buf.as_mut_ptr() as *mut _, buf.len()) };
        if n < 0 {
            ok = false;
            break;
        }
        if n == 0 {
            break;
        }
        v.extend_from_slice(&buf[..n as usize]);
    }
    unsafe { libc::close(fd) };
    if ok {
        Some(v)
    } else {
        None
    }
}

/// file2strvec da libproc2: NUL e '\n' separam; vazio (ou erro) vira ["-"].
fn strvec(d: Option<Vec<u8>>) -> Vec<Vec<u8>> {
    let Some(mut d) = d.filter(|d| !d.is_empty()) else { return vec![b"-".to_vec()] };
    if *d.last().unwrap() != 0 {
        d.push(0);
    }
    let mut v = Vec::new();
    let mut s = 0;
    for i in 0..d.len() {
        if d[i] == 0 || d[i] == b'\n' {
            v.push(d[s..i].to_vec());
            s = i + 1;
        }
    }
    v
}

/// strtoul(s, &end, 10) e diz se acabou no fim da string.
fn strtoul_all(s: &[u8]) -> (u64, bool) {
    let mut i = 0;
    while i < s.len() && (s[i] == b' ' || (b'\t'..=b'\r').contains(&s[i])) {
        i += 1;
    }
    let mut neg = false;
    if i < s.len() && (s[i] == b'+' || s[i] == b'-') {
        neg = s[i] == b'-';
        i += 1;
    }
    let st = i;
    let mut v: u64 = 0;
    let mut over = false;
    while i < s.len() && s[i].is_ascii_digit() {
        match v.checked_mul(10).and_then(|x| x.checked_add((s[i] - b'0') as u64)) {
            Some(x) => v = x,
            None => over = true,
        }
        i += 1;
    }
    if i == st {
        return (0, s.is_empty());
    }
    let r = if over { u64::MAX } else if neg { v.wrapping_neg() } else { v };
    (r, i == s.len())
}

struct Proc {
    tid: i32,
    dir: Vec<u8>,
    comm: Option<Option<Vec<u8>>>,
}

impl Proc {
    /// comm do stat (escape_str, buf 64); None se o stat não dá pra ler.
    fn comm(&mut self) -> Option<&Vec<u8>> {
        if self.comm.is_none() {
            let mut p = self.dir.clone();
            p.extend_from_slice(b"/stat");
            let r = read_all(&p).and_then(|st| {
                let o = st.iter().position(|&c| c == b'(')?;
                let c = st.iter().rposition(|&c| c == b')')?;
                if c < o + 1 || c + 1 >= st.len() {
                    return None;
                }
                let raw = &st[o + 1..c];
                Some(proc::escape_str(raw, 64))
            });
            self.comm = Some(r);
        }
        self.comm.as_ref().unwrap().as_ref()
    }
}

fn ppid_tid2(dir: &[u8]) -> Option<i32> {
    let mut p = dir.to_vec();
    p.extend_from_slice(b"/stat");
    let st = read_all(&p)?;
    let c = st.iter().rposition(|&c| c == b')')?;
    let f: Vec<&[u8]> = st[c + 1..].split(|&c| c == b' ').filter(|x| !x.is_empty()).collect();
    let pp = f.get(1)?;
    Some(std::str::from_utf8(pp).ok()?.parse().ok()?)
}

struct Opts {
    scripts: bool,
    workers: bool,
    threads: bool,
    root: Option<Vec<u8>>,
    omit: Vec<i32>,
    hide_kernel: bool,
}

fn dir_entries(path: &[u8]) -> Vec<i32> {
    let c = cstr(path);
    let dp = unsafe { libc::opendir(c.as_ptr()) };
    let mut v = Vec::new();
    if dp.is_null() {
        return v;
    }
    loop {
        let de = unsafe { libc::readdir(dp) };
        if de.is_null() {
            break;
        }
        let n = unsafe { std::ffi::CStr::from_ptr((*de).d_name.as_ptr()).to_bytes() };
        if n.is_empty() {
            break;
        }
        if n[0] > b'0' && n[0] <= b'9' {
            let (val, _) = strtoul_all(n);
            v.push(val as i32);
        }
    }
    unsafe { libc::closedir(dp) };
    v
}

/// Lista (tid, pasta) na ordem da libproc2.
fn all_tasks(threads: bool) -> Vec<(i32, Vec<u8>)> {
    let mut v = Vec::new();
    for pid in dir_entries(b"/proc") {
        let dir = format!("/proc/{}", pid).into_bytes();
        if !threads {
            v.push((pid, dir));
        } else {
            let mut td = dir.clone();
            td.extend_from_slice(b"/task");
            for tid in dir_entries(&td) {
                v.push((tid, format!("/proc/{}/task/{}", pid, tid).into_bytes()));
            }
        }
    }
    v
}

fn select(o: &Opts, tasks: &[(i32, Vec<u8>)], program: &[u8]) -> Vec<i32> {
    let program_base = basename(program);
    let mut found = Vec::new();
    for (tid, dir) in tasks {
        let tid = *tid;
        let mut p = Proc { tid, dir: dir.clone(), comm: None };
        if o.hide_kernel {
            match ppid_tid2(dir) {
                None => continue,
                Some(pp) => {
                    if pp == 2 || tid == 2 {
                        continue;
                    }
                }
            }
        }
        let mut cl = dir.clone();
        cl.extend_from_slice(b"/cmdline");
        // o C pula o processo se o stat não puder ser lido
        let cmdline = strvec(read_all(&cl));
        if let Some(root) = &o.root {
            let r = readlink(format!("/proc/{}/root", p.tid).as_bytes());
            if *root != r {
                continue;
            }
        }
        if o.omit.contains(&tid) {
            continue;
        }
        // p_cmdline sempre tem ao menos um item ("-" quando vazio)
        let mut arg0: &[u8] = &cmdline[0];
        if arg0.first() == Some(&b'-') {
            arg0 = &arg0[1..];
        }
        let arg0base = basename(arg0);
        let mut m = program == arg0base || program_base == arg0 || program == arg0;
        if !m && o.workers {
            match p.comm() {
                Some(c) => m = program == c.as_slice(),
                None => continue,
            }
        }
        if !m {
            let exe = readlink(format!("/proc/{}/exe", tid).as_bytes());
            m = program == basename(&exe) || program == exe.as_slice();
        }
        if !m && o.scripts && cmdline.len() > 1 {
            let a1 = &cmdline[1];
            let a1base = basename(a1);
            if let Some(c) = p.comm() {
                if a1base.starts_with(c) && (program == a1base || program_base == a1.as_slice() || program == a1.as_slice()) {
                    m = true;
                }
            } else {
                continue;
            }
        }
        if !m && arg0.contains(&b' ') {
            match p.comm() {
                Some(c) => m = program == c.as_slice(),
                None => continue,
            }
        }
        if m {
            // o C só considera o processo se o stat existir
            if p.comm().is_none() {
                continue;
            }
            found.push(tid);
        }
    }
    found
}

fn usage(to_err: bool) -> ! {
    let mut t = b"\nUsage:\n ".to_vec();
    t.extend_from_slice(cio::prog());
    t.extend_from_slice(include_bytes!("pidof.help"));
    if to_err {
        cio::err(&t);
        cio::exit(1);
    }
    out(&t);
    cio::exit(0);
}

pub fn main(args: Vec<Vec<u8>>) -> i32 {
    cio::init(&args[0]);
    cio::short_name_everywhere();
    proc::init_locale();
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) };
    let mut single = false;
    let mut quiet = false;
    let mut o = Opts {
        scripts: false,
        workers: false,
        threads: false,
        root: None,
        omit: Vec::new(),
        hide_kernel: std::env::var_os("LIBPROC_HIDE_KERNEL").is_some(),
    };
    let mut sep: Vec<u8> = b" ".to_vec();
    let mut g = Getopt::new(&args, b"scnqxwtmo:S:?Vh", &LONGOPTS);
    while let Some(ev) = g.next() {
        match ev {
            Ev::Err => usage(true),
            Ev::Opt(c, arg) => match c as u8 {
                b'q' => {
                    quiet = true;
                    single = true;
                }
                b's' => single = true,
                b'o' => {
                    let a = arg.unwrap_or_default();
                    let a = &a[..a.iter().position(|&c| c == 0).unwrap_or(a.len())];
                    for tok in a.split(|&c| c == b',' || c == b';' || c == b':').filter(|t| !t.is_empty()) {
                        let (pid, ok) = if tok == b"%PPID" {
                            (unsafe { libc::getppid() } as u64, true)
                        } else {
                            strtoul_all(tok)
                        };
                        if ok {
                            o.omit.push(pid as i32);
                        } else {
                            let mut m = b"illegal omit pid value (".to_vec();
                            m.extend_from_slice(tok);
                            m.extend_from_slice(b")!\n");
                            warnx(&m);
                        }
                    }
                }
                b'x' => o.scripts = true,
                b'w' => o.workers = true,
                b'c' => {
                    if unsafe { libc::geteuid() } == 0 {
                        o.root = Some(readlink(format!("/proc/{}/root", unsafe { libc::getpid() }).as_bytes()));
                    }
                }
                b't' => o.threads = true,
                b'S' => {
                    let a = arg.unwrap_or_default();
                    sep = a[..a.iter().position(|&c| c == 0).unwrap_or(a.len())].to_vec();
                }
                b'V' => {
                    let mut v = cio::prog().to_vec();
                    v.extend_from_slice(format!(" from procps-ng 4.0.6 (nula-procps {})\n", env!("CARGO_PKG_VERSION")).as_bytes());
                    out(&v);
                    cio::exit(0);
                }
                b'h' => usage(false),
                b'?' => usage(true),
                _ => {}
            },
        }
    }
    let programs = std::mem::take(&mut g.positional);
    let mut found = false;
    let mut first = true;
    let mut tasks: Option<Vec<(i32, Vec<u8>)>> = None;
    for prog in &programs {
        if prog.is_empty() {
            continue;
        }
        // a libproc2 relê o /proc a cada programa; aqui a lista de pids é lida uma vez só
        if tasks.is_none() {
            tasks = Some(all_tasks(o.threads));
        }
        let procs = select(&o, tasks.as_ref().unwrap(), prog);
        if !procs.is_empty() {
            found = true;
            for &pid in procs.iter().rev() {
                if !quiet {
                    if first {
                        first = false;
                        pf(b"%s\0", &[pid.to_string().as_bytes()]);
                    } else {
                        pf(b"%s%s\0", &[&sep, pid.to_string().as_bytes()]);
                    }
                }
                if single {
                    break;
                }
            }
        }
    }
    if !quiet && found {
        pf(b"\n\0", &[]);
    }
    cio::exit(if found { 0 } else { 1 });
}
