//! Peças comuns: stdout com buffer igual ao stdio da glibc, stderr sem buffer, com_err (da
//! lib/et do e2fsprogs, licença MIT), perror, iterate_on_dir (lib/e2p, LGPL) e o repasse pro
//! binário em C do e2fsprogs.
//! Nada aqui dá panic: erro de escrita só fica anotado, como no C.

use std::ffi::{CStr, CString, OsStr};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;

pub fn errno() -> i32 {
    unsafe { *libc::__errno_location() }
}

pub fn set_errno(e: i32) {
    unsafe { *libc::__errno_location() = e };
}

/// strerror da glibc (mesmo texto, "Unknown error N" pros desconhecidos).
pub fn strerror(e: i32) -> Vec<u8> {
    unsafe { CStr::from_ptr(libc::strerror(e)).to_bytes().to_vec() }
}

/// Escreve no stderr de uma vez (o stderr do C não tem buffer). Erro é ignorado, como no C.
pub fn eprint_bytes(b: &[u8]) {
    let mut s = b;
    while !s.is_empty() {
        let r = unsafe { libc::write(2, s.as_ptr() as *const libc::c_void, s.len()) };
        if r < 0 {
            if errno() == libc::EINTR {
                continue;
            }
            return;
        }
        s = &s[r as usize..];
    }
}

/// program_invocation_short_name: o nome depois da última barra.
pub fn short_name(a0: &[u8]) -> &[u8] {
    match a0.iter().rposition(|&c| c == b'/') {
        Some(k) => &a0[k + 1..],
        None => a0,
    }
}

/// default_com_err_proc (lib/et/com_err.c): "quem: strerror(código) mensagem\n". Se o stderr é
/// um terminal sem OPOST|ONLCR, põe um \r antes do \n.
pub fn com_err(whoami: &[u8], code: i32, msg: &[u8]) {
    let mut m = Vec::with_capacity(whoami.len() + msg.len() + 64);
    m.extend_from_slice(whoami);
    m.extend_from_slice(b": ");
    if code != 0 {
        m.extend_from_slice(&strerror(code));
        m.push(b' ');
    }
    m.extend_from_slice(msg);
    if unsafe { libc::isatty(2) } == 1 {
        let mut t: libc::termios = unsafe { std::mem::zeroed() };
        let cr = !(unsafe { libc::tcgetattr(2, &mut t) } == 0
            && (t.c_oflag & libc::OPOST) != 0
            && (t.c_oflag & libc::ONLCR) != 0);
        if cr {
            m.push(b'\r');
        }
    }
    m.push(b'\n');
    eprint_bytes(&m);
}

/// perror da glibc: "s: strerror\n" (só "strerror\n" se s vazio).
pub fn perror(s: &[u8], e: i32) {
    let mut m = Vec::with_capacity(s.len() + 64);
    if !s.is_empty() {
        m.extend_from_slice(s);
        m.extend_from_slice(b": ");
    }
    m.extend_from_slice(&strerror(e));
    m.push(b'\n');
    eprint_bytes(&m);
}

pub fn cstr(b: &[u8]) -> CString {
    // argv do C nunca tem byte 0 no meio; um nome de arquivo também não
    match CString::new(b) {
        Ok(c) => c,
        Err(_) => CString::new(&b[..b.iter().position(|&c| c == 0).unwrap_or(0)]).unwrap_or_default(),
    }
}

/// stdout com buffer como o da glibc: linha a linha num terminal, blocos de st_blksize (até
/// BUFSIZ) no resto. Erro de escrita fica anotado e o resto continua (como printf).
pub struct Out {
    buf: Vec<u8>,
    cap: usize,
    line: bool,
    iniciado: bool,
}

impl Out {
    pub const fn new() -> Out {
        Out { buf: Vec::new(), cap: 4096, line: false, iniciado: false }
    }

    /// O stdio decide o tamanho do buffer na primeira escrita (fstat do fd 1 naquela hora).
    fn inicia(&mut self) {
        self.iniciado = true;
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        let mut cap = 8192usize;
        if unsafe { libc::fstat(1, &mut st) } == 0 {
            if (st.st_mode & libc::S_IFMT) == libc::S_IFCHR && unsafe { libc::isatty(1) } == 1 {
                self.line = true;
            }
            if st.st_blksize > 0 && (st.st_blksize as usize) < 8192 {
                cap = st.st_blksize as usize;
            }
        } else {
            cap = 8192;
        }
        self.cap = cap;
        self.buf.reserve(cap);
    }

    fn raw_write(mut b: &[u8]) -> bool {
        while !b.is_empty() {
            let r = unsafe { libc::write(1, b.as_ptr() as *const libc::c_void, b.len()) };
            if r < 0 {
                if errno() == libc::EINTR {
                    continue;
                }
                return false;
            }
            b = &b[r as usize..];
        }
        true
    }

    pub fn flush(&mut self) {
        if !self.buf.is_empty() {
            let _ = Out::raw_write(&self.buf);
            self.buf.clear();
        }
    }

    #[inline]
    pub fn put(&mut self, b: &[u8]) {
        if !self.iniciado {
            self.inicia();
        }
        if self.buf.len() + b.len() > self.cap {
            // a glibc enche o buffer até o fim antes de escrever
            let k = self.cap - self.buf.len();
            self.buf.extend_from_slice(&b[..k]);
            self.flush();
            let mut resto = &b[k..];
            while resto.len() >= self.cap {
                let _ = Out::raw_write(&resto[..self.cap]);
                resto = &resto[self.cap..];
            }
            self.buf.extend_from_slice(resto);
        } else {
            self.buf.extend_from_slice(b);
        }
        if self.line && b.contains(&b'\n') {
            self.flush();
        }
    }

    #[inline]
    pub fn byte(&mut self, c: u8) {
        self.put(&[c]);
    }
}

/// Número sem sinal em decimal.
pub fn num(n: u64) -> Vec<u8> {
    let mut v = Vec::with_capacity(20);
    let mut t = [0u8; 20];
    let mut i = 20;
    let mut x = n;
    loop {
        i -= 1;
        t[i] = b'0' + (x % 10) as u8;
        x /= 10;
        if x == 0 {
            break;
        }
    }
    v.extend_from_slice(&t[i..]);
    v
}

pub fn hex(n: u64) -> Vec<u8> {
    let mut v = Vec::with_capacity(16);
    let mut t = [0u8; 16];
    let mut i = 16;
    let mut x = n;
    loop {
        i -= 1;
        t[i] = b"0123456789abcdef"[(x & 15) as usize];
        x >>= 4;
        if x == 0 {
            break;
        }
    }
    v.extend_from_slice(&t[i..]);
    v
}

/// printf "%*s" / "%-*s": completa com espaços até `w` bytes.
pub fn pad(s: &[u8], w: i64, esquerda: bool) -> Vec<u8> {
    let w = if w < 0 { (-w) as usize } else { w as usize };
    let mut v = Vec::with_capacity(w.max(s.len()));
    if s.len() >= w {
        v.extend_from_slice(s);
    } else if esquerda {
        v.extend_from_slice(s);
        v.resize(w, b' ');
    } else {
        v.resize(w - s.len(), b' ');
        v.extend_from_slice(s);
    }
    v
}

/// strtol(s, &end, 0) da glibc no locale C: devolve (valor, índice do fim).
pub fn strtol0(s: &[u8]) -> (i64, usize) {
    let mut i = 0;
    while i < s.len() && matches!(s[i], b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r') {
        i += 1;
    }
    let mut neg = false;
    if i < s.len() && (s[i] == b'+' || s[i] == b'-') {
        neg = s[i] == b'-';
        i += 1;
    }
    let (v, fim, ok) = strtoul_corpo(s, i, 0);
    if !ok {
        return (0, 0);
    }
    // estouro: LONG_MAX / LONG_MIN
    let r = match v {
        None => {
            if neg {
                i64::MIN
            } else {
                i64::MAX
            }
        }
        Some(x) => {
            if neg {
                if x > (i64::MAX as u64) + 1 {
                    i64::MIN
                } else {
                    (x as i64).wrapping_neg()
                }
            } else if x > i64::MAX as u64 {
                i64::MAX
            } else {
                x as i64
            }
        }
    };
    (r, fim)
}

/// strtoul(s, &end, 0) da glibc no locale C: (valor, índice do fim).
pub fn strtoul0(s: &[u8]) -> (u64, usize) {
    let mut i = 0;
    while i < s.len() && matches!(s[i], b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r') {
        i += 1;
    }
    let mut neg = false;
    if i < s.len() && (s[i] == b'+' || s[i] == b'-') {
        neg = s[i] == b'-';
        i += 1;
    }
    let (v, fim, ok) = strtoul_corpo(s, i, 0);
    if !ok {
        return (0, 0);
    }
    match v {
        None => (u64::MAX, fim),
        Some(x) => (if neg { x.wrapping_neg() } else { x }, fim),
    }
}

/// Corpo comum: dígitos a partir de i, base 0. Devolve (Some(valor) ou None se estourou,
/// fim, achou dígitos?).
fn strtoul_corpo(s: &[u8], mut i: usize, _b: u32) -> (Option<u64>, usize, bool) {
    let mut base = 10u64;
    if i < s.len() && s[i] == b'0' {
        if i + 1 < s.len() && (s[i + 1] == b'x' || s[i + 1] == b'X') && i + 2 < s.len() && s[i + 2].is_ascii_hexdigit() {
            base = 16;
            i += 2;
        } else {
            base = 8;
        }
    }
    let ini = i;
    let mut v: Option<u64> = Some(0);
    while i < s.len() {
        let d = match s[i] {
            c @ b'0'..=b'9' => (c - b'0') as u64,
            c @ b'a'..=b'z' => (c - b'a' + 10) as u64,
            c @ b'A'..=b'Z' => (c - b'A' + 10) as u64,
            _ => break,
        };
        if d >= base {
            break;
        }
        v = v.and_then(|x| x.checked_mul(base)).and_then(|x| x.checked_add(d));
        i += 1;
    }
    if i == ini {
        return (Some(0), 0, false);
    }
    (v, i, true)
}

/// iterate_on_dir (lib/e2p/iod.c): chama f pra cada entrada (com . e ..), na ordem do
/// readdir. Devolve -1 se não abriu a pasta, senão quantas chamadas devolveram não zero.
pub fn iterate_on_dir(dir: &[u8], f: &mut dyn FnMut(&[u8], &[u8]) -> i32) -> i32 {
    let c = cstr(dir);
    let d = unsafe { libc::opendir(c.as_ptr()) };
    if d.is_null() {
        return -1;
    }
    let mut ret = 0;
    loop {
        let de = unsafe { libc::readdir64(d) };
        if de.is_null() {
            break;
        }
        let nome = unsafe { CStr::from_ptr((*de).d_name.as_ptr()) }.to_bytes().to_vec();
        if f(dir, &nome) != 0 {
            ret += 1;
        }
    }
    unsafe { libc::closedir(d) };
    ret
}

/// Verdadeiro se o C traduziria as mensagens (locale de mensagens que não é C/POSIX e com
/// tradução instalada do e2fsprogs ou da glibc). Nesse caso a gente passa pro binário em C.
pub fn traduziria() -> bool {
    let get = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let loc = get("LC_ALL").or_else(|| get("LC_MESSAGES")).or_else(|| get("LANG"));
    let Some(loc) = loc else { return false };
    if loc == "C" || loc == "POSIX" || loc.starts_with("C.") {
        return false;
    }
    let mut nomes: Vec<String> = Vec::new();
    if let Some(l) = get("LANGUAGE") {
        nomes.extend(l.split(':').filter(|s| !s.is_empty()).map(|s| s.to_string()));
    }
    nomes.push(loc);
    for n in nomes {
        let sem_cod = n.split('.').next().unwrap_or("").to_string();
        let sem_mod = sem_cod.split('@').next().unwrap_or("").to_string();
        let lingua = sem_mod.split('_').next().unwrap_or("").to_string();
        for cand in [n.clone(), sem_cod, sem_mod, lingua] {
            if cand.is_empty() {
                continue;
            }
            for dom in ["e2fsprogs", "libc"] {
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
/// com NULA_E2FS_C; sem ela, procura em /usr/bin e depois /usr/sbin. Nunca chama a si mesmo.
pub fn repassa_c(ferramenta: &str, args: &[Vec<u8>]) -> ! {
    let dirs: Vec<String> = match std::env::var("NULA_E2FS_C") {
        Ok(d) if !d.is_empty() => vec![d],
        _ => vec!["/usr/bin".to_string(), "/usr/sbin".to_string()],
    };
    let me = std::fs::metadata("/proc/self/exe").ok();
    let mut achado: Option<String> = None;
    for d in &dirs {
        let c = format!("{}/{}", d, ferramenta);
        if let Ok(b) = std::fs::metadata(&c) {
            use std::os::unix::fs::MetadataExt;
            if let Some(a) = &me {
                if a.dev() == b.dev() && a.ino() == b.ino() {
                    continue;
                }
            }
            achado = Some(c);
            break;
        }
    }
    let Some(c) = achado else {
        eprint_bytes(format!("{}: o {} do e2fsprogs não foi achado em {}\n", ferramenta, ferramenta, dirs.join(" nem em ")).as_bytes());
        unsafe { libc::_exit(1) };
    };
    if std::env::var_os("NULA_E2FS_DEBUG").is_some() {
        eprint_bytes(format!("nula-e2fs: passando pro C ({})\n", c).as_bytes());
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

/// Verdadeiro se algum argumento de opção (antes de "--") tem a letra `l`. Usado pra mandar
/// -V (versão) pro C: repassar a mais nunca muda a saída, só custa um exec.
pub fn tem_opcao(args: &[Vec<u8>], l: u8) -> bool {
    for a in args.iter().skip(1) {
        if a.as_slice() == b"--" {
            break;
        }
        if a.len() > 1 && a[0] == b'-' && a[1..].contains(&l) {
            return true;
        }
    }
    false
}
