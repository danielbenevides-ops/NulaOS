//! Peças comuns: saída com buffer (como o stdout do C), log no formato do kmod, strerror,
//! funções de texto do shared/util.c e a tabela hash do shared/hash.c (a ordem de iteração dela
//! decide a ordem das linhas que o depmod escreve, então ela é copiada como é).

use std::cell::RefCell;
use std::io::Write;

pub const PATH_MAX: usize = 4096;

pub const ENOENT: i32 = libc::ENOENT;
pub const EINVAL: i32 = libc::EINVAL;
pub const EEXIST: i32 = libc::EEXIST;
pub const ENOSYS: i32 = libc::ENOSYS;
pub const ENODATA: i32 = libc::ENODATA;
pub const ENOEXEC: i32 = libc::ENOEXEC;
pub const ENOMEM: i32 = libc::ENOMEM;
pub const ENAMETOOLONG: i32 = libc::ENAMETOOLONG;

pub const LOG_EMERG: i32 = 0;
pub const LOG_CRIT: i32 = 2;
pub const LOG_ERR: i32 = 3;
pub const LOG_WARNING: i32 = 4;
pub const LOG_NOTICE: i32 = 5;
pub const LOG_INFO: i32 = 6;
pub const LOG_DEBUG: i32 = 7;

// ---------------------------------------------------------------- stdout com buffer

/// Tamanho do buffer do stdout. Pequeno de propósito: menos memória tocada (o C usa 4 KB).
const OUT_CAP: usize = 16 * 1024;

thread_local! {
    static OUT: RefCell<Vec<u8>> = RefCell::new(Vec::with_capacity(OUT_CAP));
}

/// Escreve no stdout (com buffer, como o printf do C). O buffer nunca cresce além de OUT_CAP.
pub fn out(b: &[u8]) {
    OUT.with(|o| {
        let mut o = o.borrow_mut();
        if o.len() + b.len() > OUT_CAP {
            raw_write(1, &o);
            o.clear();
            if b.len() >= OUT_CAP {
                raw_write(1, b);
                return;
            }
        }
        o.extend_from_slice(b);
    });
}

pub fn outs(s: &str) {
    out(s.as_bytes());
}

/// fflush(stdout)
pub fn flush() {
    OUT.with(|o| {
        let mut o = o.borrow_mut();
        if !o.is_empty() {
            raw_write(1, &o);
            o.clear();
        }
    });
}

pub fn raw_write(fd: i32, mut b: &[u8]) {
    while !b.is_empty() {
        let r = unsafe { libc::write(fd, b.as_ptr() as *const libc::c_void, b.len()) };
        if r < 0 {
            if errno() == libc::EINTR {
                continue;
            }
            return;
        }
        b = &b[r as usize..];
    }
}

/// stderr não tem buffer no C.
pub fn err(b: &[u8]) {
    raw_write(2, b);
}

/// exit() do C: esvazia o stdout e sai.
pub fn exit(code: i32) -> ! {
    flush();
    unsafe { libc::_exit(code) }
}

pub fn errno() -> i32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
}

pub fn strerror(e: i32) -> Vec<u8> {
    unsafe {
        let p = libc::strerror(e);
        std::ffi::CStr::from_ptr(p).to_bytes().to_vec()
    }
}

/// assert() que falhou: mesma mensagem da glibc e abort() (sem esvaziar o stdout).
pub fn assert_fail(file: &str, line: u32, func: &str, expr: &str) -> ! {
    let mut m = Vec::new();
    m.extend_from_slice(&prog());
    m.extend_from_slice(b": ");
    let _ = write!(m, "{}:{}: {}: Assertion `{}' failed.\n", file, line, func, expr);
    err(&m);
    unsafe { libc::abort() }
}

// ---------------------------------------------------------------- nome do programa e log

thread_local! {
    static PROG: RefCell<Vec<u8>> = RefCell::new(b"kmod".to_vec());
    static TOOL_PRIO: RefCell<i32> = const { RefCell::new(LOG_WARNING) };
}

pub fn set_prog(p: &[u8]) {
    PROG.with(|x| *x.borrow_mut() = p.to_vec());
}

/// program_invocation_short_name
pub fn prog() -> Vec<u8> {
    PROG.with(|x| x.borrow().clone())
}

pub fn set_tool_prio(p: i32) {
    TOOL_PRIO.with(|x| *x.borrow_mut() = p);
}

pub fn prio_name(prio: i32) -> Vec<u8> {
    match prio {
        LOG_CRIT => b"FATAL".to_vec(),
        LOG_ERR => b"ERROR".to_vec(),
        LOG_WARNING => b"WARNING".to_vec(),
        LOG_NOTICE => b"NOTICE".to_vec(),
        LOG_INFO => b"INFO".to_vec(),
        LOG_DEBUG => b"DEBUG".to_vec(),
        _ => format!("LOG-{:03}", prio).into_bytes(),
    }
}

/// log_printf() de tools/log.c (ERR, WRN, INF, CRIT das ferramentas).
pub fn log_printf(prio: i32, msg: &[u8]) {
    let lp = TOOL_PRIO.with(|x| *x.borrow());
    if prio > lp {
        return;
    }
    let mut m = prog();
    m.extend_from_slice(b": ");
    m.extend_from_slice(&prio_name(prio));
    m.extend_from_slice(b": ");
    m.extend_from_slice(msg);
    err(&m);
    if prio <= LOG_CRIT {
        exit(1);
    }
}

#[macro_export]
macro_rules! terr {
    ($($a:tt)*) => { $crate::base::log_printf($crate::base::LOG_ERR, &$crate::fmtb!($($a)*)) };
}
#[macro_export]
macro_rules! twrn {
    ($($a:tt)*) => { $crate::base::log_printf($crate::base::LOG_WARNING, &$crate::fmtb!($($a)*)) };
}
#[macro_export]
macro_rules! tinf {
    ($($a:tt)*) => { $crate::base::log_printf($crate::base::LOG_INFO, &$crate::fmtb!($($a)*)) };
}
#[macro_export]
macro_rules! tcrit {
    ($($a:tt)*) => { $crate::base::log_printf($crate::base::LOG_CRIT, &$crate::fmtb!($($a)*)) };
}

/// Monta bytes: aceita &[u8], Vec<u8>, &str e números misturados com B(..).
#[macro_export]
macro_rules! fmtb {
    ($($e:expr),* $(,)?) => {{
        let mut v: Vec<u8> = Vec::new();
        $( $crate::base::Push::push_to(&$e, &mut v); )*
        v
    }};
}

pub trait Push {
    fn push_to(&self, v: &mut Vec<u8>);
}
impl Push for &str {
    fn push_to(&self, v: &mut Vec<u8>) {
        v.extend_from_slice(self.as_bytes())
    }
}
impl Push for str {
    fn push_to(&self, v: &mut Vec<u8>) {
        v.extend_from_slice(self.as_bytes())
    }
}
impl Push for String {
    fn push_to(&self, v: &mut Vec<u8>) {
        v.extend_from_slice(self.as_bytes())
    }
}
impl Push for Vec<u8> {
    fn push_to(&self, v: &mut Vec<u8>) {
        v.extend_from_slice(self)
    }
}
impl Push for &[u8] {
    fn push_to(&self, v: &mut Vec<u8>) {
        v.extend_from_slice(self)
    }
}
impl Push for &Vec<u8> {
    fn push_to(&self, v: &mut Vec<u8>) {
        v.extend_from_slice(self)
    }
}
impl<const N: usize> Push for &[u8; N] {
    fn push_to(&self, v: &mut Vec<u8>) {
        v.extend_from_slice(&self[..])
    }
}
impl Push for i32 {
    fn push_to(&self, v: &mut Vec<u8>) {
        v.extend_from_slice(self.to_string().as_bytes())
    }
}
impl Push for i64 {
    fn push_to(&self, v: &mut Vec<u8>) {
        v.extend_from_slice(self.to_string().as_bytes())
    }
}
impl Push for u32 {
    fn push_to(&self, v: &mut Vec<u8>) {
        v.extend_from_slice(self.to_string().as_bytes())
    }
}
impl Push for usize {
    fn push_to(&self, v: &mut Vec<u8>) {
        v.extend_from_slice(self.to_string().as_bytes())
    }
}
impl Push for u8 {
    fn push_to(&self, v: &mut Vec<u8>) {
        v.push(*self)
    }
}

// ---------------------------------------------------------------- texto (shared/util.c)

pub fn basename(p: &[u8]) -> &[u8] {
    match p.iter().rposition(|&c| c == b'/') {
        Some(k) => &p[k + 1..],
        None => p,
    }
}

#[inline]
pub fn cstr(b: &[u8]) -> &[u8] {
    // memchr da libc (vetorizado), como o strlen do C
    let z = unsafe { libc::memchr(b.as_ptr() as *const libc::c_void, 0, b.len()) };
    if z.is_null() {
        b
    } else {
        &b[..z as usize - b.as_ptr() as usize]
    }
}

pub fn modname_normalize(m: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(m.len());
    for &c in m.iter().take(PATH_MAX - 1) {
        match c {
            b'-' => v.push(b'_'),
            0 | b'.' => break,
            _ => v.push(c),
        }
    }
    v
}

pub fn path_to_modname(path: &[u8]) -> Option<Vec<u8>> {
    let b = basename(path);
    if b.is_empty() {
        return None;
    }
    Some(modname_normalize(b))
}

/// alias_normalize(): '-' vira '_' fora de [..]; ']' solto ou '[' sem fim é erro.
pub fn alias_normalize(a: &[u8]) -> Result<Vec<u8>, ()> {
    let mut v = Vec::with_capacity(a.len());
    let mut i = 0;
    while i < PATH_MAX - 1 {
        let c = a.get(i).copied().unwrap_or(0);
        match c {
            b'-' => v.push(b'_'),
            b']' => return Err(()),
            b'[' => {
                while i < a.len() && a[i] != b']' {
                    v.push(a[i]);
                    i += 1;
                }
                if i >= a.len() {
                    return Err(());
                }
                v.push(b']');
            }
            0 => break,
            _ => v.push(c),
        }
        i += 1;
    }
    Ok(v)
}

/// underscores(): mesma regra, mas modifica no lugar.
pub fn underscores(s: &mut [u8]) -> Result<(), ()> {
    let mut i = 0;
    while i < s.len() {
        match s[i] {
            b'-' => s[i] = b'_',
            b']' => return Err(()),
            b'[' => {
                let rest = &s[i..];
                let k = rest.iter().position(|&c| c == b']').unwrap_or(rest.len());
                i += k;
                if i >= s.len() {
                    return Err(());
                }
            }
            _ => {}
        }
        i += 1;
    }
    Ok(())
}

pub fn kmod_exts() -> &'static [&'static [u8]] {
    #[cfg(feature = "gzip")]
    {
        &[b".ko", b".ko.gz", b".ko.xz", b".ko.zst"]
    }
    #[cfg(not(feature = "gzip"))]
    {
        &[b".ko", b".ko.xz", b".ko.zst"]
    }
}

pub fn path_ends_with_kmod_ext(p: &[u8]) -> bool {
    for e in kmod_exts() {
        if p.len() > e.len() && p.ends_with(e) {
            return true;
        }
    }
    false
}

/// get_current_dir_name(): usa $PWD se ele aponta pro mesmo lugar que ".".
pub fn current_dir_name() -> Option<Vec<u8>> {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    if let Some(pwd) = std::env::var_os("PWD") {
        let pb = pwd.as_bytes();
        if pb.first() == Some(&b'/') {
            if let (Ok(a), Ok(b)) = (std::fs::metadata(&pwd), std::fs::metadata(".")) {
                if a.dev() == b.dev() && a.ino() == b.ino() {
                    return Some(pb.to_vec());
                }
            }
        }
    }
    std::env::current_dir().ok().map(|p| p.as_os_str().as_bytes().to_vec())
}

pub fn path_make_absolute_cwd(p: &[u8]) -> Option<Vec<u8>> {
    if p.first() == Some(&b'/') {
        return Some(p.to_vec());
    }
    let mut c = current_dir_name()?;
    c.push(b'/');
    c.extend_from_slice(p);
    Some(c)
}

/// freadline_wrapped(): uma linha lógica (barra invertida no fim junta linhas).
/// Devolve a linha e quantas linhas físicas andou.
pub fn freadline_wrapped(data: &[u8], pos: &mut usize) -> Option<(Vec<u8>, u32)> {
    let mut buf = Vec::new();
    let mut n = 0u32;
    loop {
        if *pos >= data.len() {
            if buf.is_empty() {
                return None;
            }
            n += 1;
            return Some((cut_nul(buf), n));
        }
        let ch = data[*pos];
        *pos += 1;
        match ch {
            b'\n' => {
                n += 1;
                return Some((cut_nul(buf), n));
            }
            b'\\' => {
                if *pos >= data.len() {
                    buf.push(0xff); // getc devolveu EOF (-1) e o C guarda como char
                    continue;
                }
                let c2 = data[*pos];
                *pos += 1;
                if c2 == b'\n' {
                    n += 1;
                    continue;
                }
                buf.push(c2);
            }
            _ => buf.push(ch),
        }
    }
}

fn cut_nul(mut b: Vec<u8>) -> Vec<u8> {
    if let Some(k) = b.iter().position(|&c| c == 0) {
        b.truncate(k);
    }
    b
}

/// strtok_r(…, "\t ") sobre um texto: devolve o próximo pedaço e avança.
pub fn strtok<'a>(s: &'a [u8], pos: &mut usize, delim: &[u8]) -> Option<&'a [u8]> {
    let mut i = *pos;
    while i < s.len() && delim.contains(&s[i]) {
        i += 1;
    }
    if i >= s.len() {
        *pos = s.len();
        return None;
    }
    let st = i;
    while i < s.len() && !delim.contains(&s[i]) {
        i += 1;
    }
    let tok = &s[st..i];
    *pos = if i < s.len() { i + 1 } else { i };
    Some(tok)
}

/// strtok_r(NULL, "\0", …): o resto do texto, ou nada se estiver vazio.
pub fn strtok_rest<'a>(s: &'a [u8], pos: &mut usize) -> Option<&'a [u8]> {
    if *pos >= s.len() {
        return None;
    }
    let r = &s[*pos..];
    *pos = s.len();
    Some(r)
}

pub fn cs(b: &[u8]) -> std::ffi::CString {
    std::ffi::CString::new(cstr(b)).unwrap()
}

pub fn fnmatch(pat: &[u8], s: &[u8]) -> bool {
    let p = cs(pat);
    let t = cs(s);
    unsafe { libc::fnmatch(p.as_ptr(), t.as_ptr(), 0) == 0 }
}

pub fn read_file(path: &[u8]) -> std::io::Result<Vec<u8>> {
    use std::os::unix::ffi::OsStrExt;
    std::fs::read(std::ffi::OsStr::from_bytes(path))
}

pub fn osp(path: &[u8]) -> &std::path::Path {
    use std::os::unix::ffi::OsStrExt;
    std::path::Path::new(std::ffi::OsStr::from_bytes(path))
}

/// read_str_safe() num arquivo pequeno (/sys, /proc): até buflen-1 bytes.
#[allow(dead_code)]
pub fn read_str_safe(path: &[u8], buflen: usize) -> Result<Vec<u8>, i32> {
    let c = cs(path);
    let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC) };
    if fd < 0 {
        return Err(errno());
    }
    let r = read_fd_str(fd, buflen);
    unsafe { libc::close(fd) };
    r
}

pub fn read_fd_str(fd: i32, buflen: usize) -> Result<Vec<u8>, i32> {
    let mut buf = vec![0u8; buflen];
    let mut done = 0;
    let mut todo = buflen - 1;
    while todo > 0 {
        let r = unsafe { libc::read(fd, buf[done..].as_mut_ptr() as *mut libc::c_void, todo) };
        if r == 0 {
            break;
        } else if r > 0 {
            todo -= r as usize;
            done += r as usize;
        } else {
            let e = errno();
            if e == libc::EAGAIN || e == libc::EINTR {
                continue;
            }
            return Err(e);
        }
    }
    buf.truncate(done);
    Ok(buf)
}

/// strtol(buf, &end, 10) + "end == buf || !isspace(*end)" de read_str_long().
pub fn parse_str_long(b: &[u8], base: u32) -> Option<i64> {
    let s = cstr(b);
    let mut i = 0;
    while i < s.len() && is_space(s[i]) {
        i += 1;
    }
    let mut neg = false;
    if i < s.len() && (s[i] == b'+' || s[i] == b'-') {
        neg = s[i] == b'-';
        i += 1;
    }
    if base == 16 && i + 1 < s.len() && s[i] == b'0' && (s[i + 1] | 0x20) == b'x' && s.get(i + 2).map_or(false, |c| c.is_ascii_hexdigit()) {
        i += 2;
    }
    let st = i;
    let mut v: i128 = 0;
    let mut over = false;
    while i < s.len() {
        let d = match (s[i] as char).to_digit(base) {
            Some(d) => d,
            None => break,
        };
        v = v * base as i128 + d as i128;
        if v > i64::MAX as i128 + 1 {
            over = true;
            v = i64::MAX as i128 + 1;
        }
        i += 1;
    }
    if i == st {
        return None;
    }
    // o byte depois do número precisa ser espaço (o '\0' final não é)
    if i >= s.len() || !is_space(s[i]) {
        return None;
    }
    let r = if neg { -v } else { v };
    let r = if over || r > i64::MAX as i128 {
        if neg { i64::MIN } else { i64::MAX }
    } else if r < i64::MIN as i128 {
        i64::MIN
    } else {
        r as i64
    };
    Some(r)
}

pub fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

// ---------------------------------------------------------------- hash do kmod

pub fn hash_superfast(key: &[u8]) -> u32 {
    let mut len = key.len() as u32;
    let mut hash: u32 = len;
    let rem = len & 3;
    len /= 4;
    let g16 = |k: &[u8], o: usize| -> u32 { (k[o] as u32) | ((k[o + 1] as u32) << 8) };
    let mut p = 0usize;
    while len > 0 {
        hash = hash.wrapping_add(g16(key, p));
        let tmp = (g16(key, p + 2) << 11) ^ hash;
        hash = (hash << 16) ^ tmp;
        p += 4;
        hash = hash.wrapping_add(hash >> 11);
        len -= 1;
    }
    match rem {
        3 => {
            hash = hash.wrapping_add(g16(key, p));
            hash ^= hash << 16;
            hash ^= ((key[p + 2] as i8 as i32) << 18) as u32;
            hash = hash.wrapping_add(hash >> 11);
        }
        2 => {
            hash = hash.wrapping_add(g16(key, p));
            hash ^= hash << 11;
            hash = hash.wrapping_add(hash >> 17);
        }
        1 => {
            hash = hash.wrapping_add(key[p] as i8 as i32 as u32);
            hash ^= hash << 10;
            hash = hash.wrapping_add(hash >> 1);
        }
        _ => {}
    }
    hash ^= hash << 3;
    hash = hash.wrapping_add(hash >> 5);
    hash ^= hash << 4;
    hash = hash.wrapping_add(hash >> 17);
    hash ^= hash << 25;
    hash = hash.wrapping_add(hash >> 6);
    hash
}

/// struct hash do kmod: baldes com chaves ordenadas por strcmp.
pub struct KHash<V> {
    buckets: Vec<Vec<(Vec<u8>, V)>>,
    count: usize,
}

impl<V> KHash<V> {
    pub fn new(n: usize) -> Self {
        let n = n.next_power_of_two();
        let mut buckets = Vec::with_capacity(n);
        buckets.resize_with(n, Vec::new);
        KHash { buckets, count: 0 }
    }
    fn bucket(&self, k: &[u8]) -> usize {
        (hash_superfast(k) as usize) & (self.buckets.len() - 1)
    }
    /// hash_add: troca o valor se a chave já existe.
    pub fn add(&mut self, k: Vec<u8>, v: V) {
        let b = self.bucket(&k);
        let bk = &mut self.buckets[b];
        match bk.binary_search_by(|e| e.0.as_slice().cmp(&k)) {
            Ok(i) => {
                bk[i].0 = k;
                bk[i].1 = v;
            }
            Err(i) => {
                bk.insert(i, (k, v));
                self.count += 1;
            }
        }
    }
    pub fn add_unique(&mut self, k: Vec<u8>, v: V) -> bool {
        let b = self.bucket(&k);
        let bk = &mut self.buckets[b];
        match bk.binary_search_by(|e| e.0.as_slice().cmp(&k)) {
            Ok(_) => false,
            Err(i) => {
                bk.insert(i, (k, v));
                self.count += 1;
                true
            }
        }
    }
    pub fn find(&self, k: &[u8]) -> Option<&V> {
        let b = self.bucket(k);
        let bk = &self.buckets[b];
        bk.binary_search_by(|e| e.0.as_slice().cmp(k)).ok().map(|i| &bk[i].1)
    }
    /// hash_find() devolvendo também a chave guardada
    pub fn find_kv(&self, k: &[u8]) -> Option<(&Vec<u8>, &V)> {
        let b = self.bucket(k);
        let bk = &self.buckets[b];
        bk.binary_search_by(|e| e.0.as_slice().cmp(k)).ok().map(|i| (&bk[i].0, &bk[i].1))
    }
    pub fn del(&mut self, k: &[u8]) -> bool {
        let b = self.bucket(k);
        let bk = &mut self.buckets[b];
        match bk.binary_search_by(|e| e.0.as_slice().cmp(k)) {
            Ok(i) => {
                bk.remove(i);
                self.count -= 1;
                true
            }
            Err(_) => false,
        }
    }
    pub fn count(&self) -> usize {
        self.count
    }
    pub fn iter(&self) -> impl Iterator<Item = (&Vec<u8>, &V)> {
        self.buckets.iter().flat_map(|b| b.iter().map(|(k, v)| (k, v)))
    }
}
