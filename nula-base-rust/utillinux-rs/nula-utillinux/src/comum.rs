//! Peças comuns: saída com buffer igual à do stdio da glibc, o close_stdout do util-linux,
//! mensagens de erro (warn/warnx/errx) e o repasse pro binário em C.

use std::ffi::{CStr, OsStr};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;

/// Vira true quando uma escrita no stderr falha (como o ferror(stderr) do C). O close_stdout
/// do util-linux olha isso no fim e sai com o código de erro (stderr cheio ou fechado).
static STDERR_FALHOU: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Escreve no stderr de uma vez (o stderr do C não tem buffer).
pub fn eprint_bytes(b: &[u8]) {
    let mut s = b;
    while !s.is_empty() {
        let r = unsafe { libc::write(2, s.as_ptr() as *const libc::c_void, s.len()) };
        if r < 0 {
            if errno() == libc::EINTR {
                continue;
            }
            STDERR_FALHOU.store(true, std::sync::atomic::Ordering::Relaxed);
            return;
        }
        s = &s[r as usize..];
    }
}

pub fn errno() -> i32 {
    unsafe { *libc::__errno_location() }
}

pub fn strerror(e: i32) -> String {
    unsafe { CStr::from_ptr(libc::strerror(e)).to_string_lossy().into_owned() }
}

/// program_invocation_short_name: o nome depois da última barra.
pub fn short_name(a0: &[u8]) -> Vec<u8> {
    match a0.iter().rposition(|&c| c == b'/') {
        Some(k) => a0[k + 1..].to_vec(),
        None => a0.to_vec(),
    }
}

/// warnx: "nome: mensagem\n"
pub fn warnx(prog: &[u8], msg: &[u8]) {
    let mut m = prog.to_vec();
    m.extend_from_slice(b": ");
    m.extend_from_slice(msg);
    m.push(b'\n');
    eprint_bytes(&m);
}

/// warn: "nome: mensagem: strerror\n"
pub fn warn(prog: &[u8], msg: &[u8], e: i32) {
    let mut m = prog.to_vec();
    m.extend_from_slice(b": ");
    m.extend_from_slice(msg);
    m.extend_from_slice(b": ");
    m.extend_from_slice(strerror(e).as_bytes());
    m.push(b'\n');
    eprint_bytes(&m);
}

/// stdout com buffer como o da glibc: linha a linha num terminal, blocos de st_blksize (até
/// BUFSIZ) no resto. Guarda o "ferror" pra imitar o close_stdout.
pub struct Out {
    buf: Vec<u8>,
    cap: usize,
    line: bool,
    pub ferror: bool,
}

impl Out {
    pub fn new() -> Out {
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        let mut cap = 8192usize;
        let mut line = false;
        if unsafe { libc::fstat(1, &mut st) } == 0 {
            if (st.st_mode & libc::S_IFMT) == libc::S_IFCHR && unsafe { libc::isatty(1) } == 1 {
                line = true;
            }
            if st.st_blksize > 0 && (st.st_blksize as usize) < 8192 {
                cap = st.st_blksize as usize;
            }
        }
        Out { buf: Vec::with_capacity(cap), cap, line, ferror: false }
    }

    fn raw_write(&mut self, mut b: &[u8]) -> bool {
        while !b.is_empty() {
            let r = unsafe { libc::write(1, b.as_ptr() as *const libc::c_void, b.len()) };
            if r < 0 {
                if errno() == libc::EINTR {
                    continue;
                }
                self.ferror = true;
                return false;
            }
            b = &b[r as usize..];
        }
        true
    }

    /// fflush: devolve o errno da falha (0 = ok).
    pub fn flush(&mut self) -> i32 {
        if self.buf.is_empty() {
            return 0;
        }
        let b = std::mem::take(&mut self.buf);
        let ok = self.raw_write(&b);
        let e = if ok { 0 } else { errno() };
        self.buf = b;
        self.buf.clear();
        e
    }

    #[inline]
    pub fn put(&mut self, b: &[u8]) {
        if self.buf.len() + b.len() > self.cap {
            if self.flush() != 0 {
                // com erro a glibc descarta o buffer; o que vier depois tenta de novo
            }
            if b.len() >= self.cap {
                let _ = self.raw_write(b);
                return;
            }
        }
        self.buf.extend_from_slice(b);
        if self.line && b.contains(&b'\n') {
            self.flush();
        }
    }

    #[inline]
    pub fn byte(&mut self, c: u8) {
        self.put(&[c]);
    }

    /// close_stdout() do util-linux (include/closestream.h). Devolve Some(código) se tiver
    /// que sair com erro.
    pub fn close_stdout(&mut self, prog: &[u8], close_code: i32) -> Option<i32> {
        let mut e;
        let fail = if self.ferror {
            e = 0;
            true
        } else {
            e = self.flush();
            if e == 0 {
                let fd = unsafe { libc::dup(1) };
                if fd < 0 || unsafe { libc::close(fd) } != 0 {
                    e = errno();
                    e != 0
                } else {
                    false
                }
            } else {
                true
            }
        };
        let fail = fail && e != libc::EBADF;
        if fail && e != libc::EPIPE {
            if e != 0 {
                warn(prog, b"write error", e);
            } else {
                warnx(prog, b"write error");
            }
            return Some(close_code);
        }
        // a segunda metade do close_stdout: flush_standard_stream(stderr) falha se alguma
        // escrita no stderr já falhou (ferror), e aí sai com CLOSE_EXIT_CODE
        if STDERR_FALHOU.load(std::sync::atomic::Ordering::Relaxed) {
            return Some(close_code);
        }
        None
    }
}

impl Default for Out {
    fn default() -> Self {
        Self::new()
    }
}

/// Sai como o exit() do C depois do atexit(close_stdout).
pub fn fim(out: &mut Out, prog: &[u8], code: i32, close_code: i32) -> ! {
    if let Some(c) = out.close_stdout(prog, close_code) {
        unsafe { libc::_exit(c) };
    }
    unsafe { libc::_exit(code) };
}

/// Verdadeiro se o C traduziria as mensagens (locale de mensagens que não é C/POSIX e com
/// tradução instalada do util-linux ou da glibc). Nesse caso a gente passa pro binário em C.
pub fn traduziria() -> bool {
    let get = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let loc = get("LC_ALL").or_else(|| get("LC_MESSAGES")).or_else(|| get("LANG"));
    let Some(loc) = loc else { return false };
    if loc == "C" || loc == "POSIX" || loc.starts_with("C.") {
        return false;
    }
    // Não conferimos se o locale existe de verdade (o binário é estático): se não existir, o C
    // fala inglês e a saída continua igual, só custa um exec a mais.
    let atual = loc;
    let mut nomes: Vec<String> = Vec::new();
    if let Some(l) = get("LANGUAGE") {
        nomes.extend(l.split(':').filter(|s| !s.is_empty()).map(|s| s.to_string()));
    }
    nomes.push(atual);
    for n in nomes {
        let sem_cod = n.split('.').next().unwrap_or("").to_string();
        let sem_mod = sem_cod.split('@').next().unwrap_or("").to_string();
        let lingua = sem_mod.split('_').next().unwrap_or("").to_string();
        for cand in [n.clone(), sem_cod, sem_mod, lingua] {
            if cand.is_empty() {
                continue;
            }
            for dom in ["util-linux", "libc"] {
                // /usr/share/locale-langpack é onde o Ubuntu guarda as traduções
                for base in ["/usr/share/locale", "/usr/share/locale-langpack"] {
                    if std::path::Path::new(&format!("{}/{}/LC_MESSAGES/{}.mo", base, cand, dom)).exists() {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// Passa a vez pro programa em C (mesmos argumentos e argv[0]). A pasta do C pode ser trocada
/// com NULA_UTILLINUX_C (padrão /usr/bin). Nunca chama a si mesmo.
pub fn repassa_c(ferramenta: &str, args: &[Vec<u8>]) -> ! {
    let dir = std::env::var("NULA_UTILLINUX_C").unwrap_or_else(|_| "/usr/bin".to_string());
    let c = format!("{}/{}", dir, ferramenta);
    if std::env::var_os("NULA_UTILLINUX_DEBUG").is_some() {
        eprint_bytes(format!("nula-utillinux: passando pro C ({})\n", c).as_bytes());
    }
    let me = std::fs::metadata("/proc/self/exe").ok();
    let them = std::fs::metadata(&c).ok();
    if let (Some(a), Some(b)) = (&me, &them) {
        use std::os::unix::fs::MetadataExt;
        if a.dev() == b.dev() && a.ino() == b.ino() {
            eprint_bytes(format!("{}: o {} do util-linux não foi achado em {}\n", ferramenta, ferramenta, dir).as_bytes());
            unsafe { libc::_exit(1) };
        }
    }
    let mut cmd = std::process::Command::new(&c);
    cmd.arg0(OsStr::from_bytes(&args[0]));
    for a in &args[1..] {
        cmd.arg(OsStr::from_bytes(a));
    }
    let e = cmd.exec();
    eprint_bytes(format!("{}: não deu pra rodar {}: {}\n", ferramenta, c, e).as_bytes());
    unsafe { libc::_exit(1) };
}

/// Como repassa_c, mas depois de já ter lido o stdin: o C recebe a mesma entrada por um cano.
/// Sai com o mesmo código (ou morre do mesmo sinal) que o C.
pub fn repassa_c_entrada(ferramenta: &str, args: &[Vec<u8>], entrada: Option<&[u8]>) -> ! {
    let Some(dados) = entrada else { repassa_c(ferramenta, args) };
    use std::io::Write;
    use std::os::unix::process::ExitStatusExt;
    let dir = std::env::var("NULA_UTILLINUX_C").unwrap_or_else(|_| "/usr/bin".to_string());
    let c = format!("{}/{}", dir, ferramenta);
    if std::env::var_os("NULA_UTILLINUX_DEBUG").is_some() {
        eprint_bytes(format!("nula-utillinux: passando pro C com a entrada ({})\n", c).as_bytes());
    }
    let mut cmd = std::process::Command::new(&c);
    cmd.arg0(OsStr::from_bytes(&args[0]));
    for a in &args[1..] {
        cmd.arg(OsStr::from_bytes(a));
    }
    cmd.stdin(std::process::Stdio::piped());
    let mut filho = match cmd.spawn() {
        Ok(f) => f,
        Err(e) => {
            eprint_bytes(format!("{}: não deu pra rodar {}: {}\n", ferramenta, c, e).as_bytes());
            unsafe { libc::_exit(1) };
        }
    };
    // o filho pode sair sem ler tudo: o SIGPIPE aqui não pode matar a gente
    let velho = unsafe { libc::signal(libc::SIGPIPE, libc::SIG_IGN) };
    if let Some(mut si) = filho.stdin.take() {
        let _ = si.write_all(dados);
    }
    unsafe { libc::signal(libc::SIGPIPE, velho) };
    let st = filho.wait();
    match st {
        Ok(s) => {
            if let Some(code) = s.code() {
                unsafe { libc::_exit(code) };
            }
            if let Some(sig) = s.signal() {
                unsafe {
                    libc::signal(sig, libc::SIG_DFL);
                    let mut set: libc::sigset_t = std::mem::zeroed();
                    libc::sigemptyset(&mut set);
                    libc::sigaddset(&mut set, sig);
                    libc::sigprocmask(libc::SIG_UNBLOCK, &set, std::ptr::null_mut());
                    libc::kill(libc::getpid(), sig);
                    libc::_exit(128 + sig);
                }
            }
            unsafe { libc::_exit(1) };
        }
        Err(_) => unsafe { libc::_exit(1) },
    }
}
