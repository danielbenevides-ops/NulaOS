//! nula-gzip: gzip/gunzip/zcat em Rust (deflate do zlib-rs, sem C).
// print!/println!/eprint!/eprintln! sem panic (ver saida.rs). Ficam antes dos módulos.
#[allow(unused_macros)]
macro_rules! eprint {
    ($($t:tt)*) => { $crate::saida::err(format!($($t)*).as_bytes()) };
}
#[allow(unused_macros)]
macro_rules! eprintln {
    () => { $crate::saida::err(b"\n") };
    ($($t:tt)*) => {{
        let mut s = format!($($t)*);
        s.push('\n');
        $crate::saida::err(s.as_bytes());
    }};
}
#[allow(unused_macros)]
macro_rules! print {
    ($($t:tt)*) => { $crate::saida::out(format_args!($($t)*)) };
}
#[allow(unused_macros)]
macro_rules! println {
    () => { $crate::saida::out(format_args!("\n")) };
    ($($t:tt)*) => { $crate::saida::out(format_args!("{}\n", format_args!($($t)*))) };
}
mod saida;
use flate2::{Compress, Compression, Decompress, FlushCompress, FlushDecompress, Status};
use std::ffi::CString;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::io::{AsRawFd, FromRawFd};

const OK: i32 = 0;
const ERROR: i32 = 1;
const WARNING: i32 = 2;
const SUFFIXES: &[&str] = &[".gz", "-gz", ".z", "-z", "_z", ".Z"];

struct G {
    prog: String,
    to_stdout: bool,
    decompress: bool,
    force: u32,
    keep: bool,
    list: bool,
    no_name: Option<bool>, // None = padrão (salva ao comprimir, não restaura ao descomprimir)
    quiet: bool,
    recursive: bool,
    suffix: String,
    test: bool,
    verbose: u32,
    level: u32,
    synchronous: bool,
    exit_code: i32,
    // -l
    first_list: bool,
    total_in: u64,
    total_out: u64,
    last_header: u64,
    // erro dentro de -t começa com \n (igual ao gzip)
    in_test_line: bool,
}

#[derive(Debug)]
enum DErr {
    NotGzip,
    Eof,
    Crc,
    Length,
    Format,
    Method(u8),
    Flags(u8),
    Io(io::Error),
}

impl G {
    fn warn(&mut self, msg: &str) {
        if !self.quiet {
            eprintln!("{}: {}", self.prog, msg);
        }
        if self.exit_code == OK {
            self.exit_code = WARNING;
        }
    }
    fn err(&mut self, msg: &str) {
        eprintln!("{}: {}", self.prog, msg);
        self.exit_code = ERROR;
    }
    fn derr(&mut self, name: &str, e: &DErr) {
        eprintln!();
        self.err(&format!("{}: {}", name, derr_msg(e)));
    }
    fn garbage(&mut self, name: &str) {
        if !self.quiet {
            eprintln!();
        }
        self.warn(&format!("{}: decompression OK, trailing garbage ignored", name));
    }
    fn ratio(num: i64, den: i64) -> String {
        let r = if den == 0 { 0.0 } else { 100.0 * num as f64 / den as f64 };
        format!("{:5.1}%", r)
    }
}

fn strerror(e: &io::Error) -> String {
    match e.raw_os_error() {
        Some(n) => unsafe { std::ffi::CStr::from_ptr(libc::strerror(n)).to_string_lossy().into_owned() },
        None => e.to_string(),
    }
}

// ---------------- compressão ----------------
struct Counted<W: Write> {
    w: W,
    n: u64,
}
impl<W: Write> Write for Counted<W> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        let n = self.w.write(b)?;
        self.n += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.w.flush()
    }
}

/// Escreve um membro gzip completo. Devolve (bytes lidos, bytes escritos, bytes de cabeçalho+trailer).
fn compress_stream<R: Read, W: Write>(level: u32, name: Option<&[u8]>, mtime: u32, r: &mut R, w: W) -> io::Result<(u64, u64, u64)> {
    let mut out = Counted { w, n: 0 };
    let flags = if name.is_some() { 0x08 } else { 0 };
    let xfl = if level == 9 { 2 } else if level == 1 { 4 } else { 0 };
    let mut h = vec![0x1f, 0x8b, 8, flags];
    h.extend_from_slice(&mtime.to_le_bytes());
    h.push(xfl);
    h.push(3);
    if let Some(n) = name {
        h.extend_from_slice(n);
        h.push(0);
    }
    out.write_all(&h)?;
    let header = h.len() as u64 + 8;
    // o nível 1 do zlib-rs usa uma estratégia rápida que fica ~18% maior que o gzip -1 do GNU;
    // o nível 2 dele já é menor que o -1 do GNU e ainda 1,8x mais rápido.
    let real = if level == 1 { 2 } else { level };
    let mut c = Compress::new(Compression::new(real), false);
    let mut crc = crc32fast::Hasher::new();
    let mut inb = vec![0u8; 128 * 1024];
    let mut ob = vec![0u8; 128 * 1024];
    let mut total_in = 0u64;
    loop {
        let n = r.read(&mut inb)?;
        let flush = if n == 0 { FlushCompress::Finish } else { FlushCompress::None };
        crc.update(&inb[..n]);
        total_in += n as u64;
        let mut off = 0;
        loop {
            let bi = c.total_in();
            let bo = c.total_out();
            let st = c.compress(&inb[off..n], &mut ob, flush).map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
            off += (c.total_in() - bi) as usize;
            let produced = (c.total_out() - bo) as usize;
            out.write_all(&ob[..produced])?;
            if st == Status::StreamEnd {
                break;
            }
            if off >= n && produced < ob.len() && flush == FlushCompress::None {
                break;
            }
        }
        if n == 0 {
            break;
        }
    }
    let mut t = crc.finalize().to_le_bytes().to_vec();
    t.extend_from_slice(&(total_in as u32).to_le_bytes());
    out.write_all(&t)?;
    out.flush()?;
    Ok((total_in, out.n, header))
}

// ---------------- descompressão ----------------
struct In<R: Read> {
    r: R,
    buf: Vec<u8>,
    pos: usize,
    len: usize,
    eof: bool,
    consumed: u64,
}
impl<R: Read> In<R> {
    fn new(r: R) -> Self {
        In { r, buf: vec![0u8; 128 * 1024], pos: 0, len: 0, eof: false, consumed: 0 }
    }
    fn fill(&mut self) -> io::Result<usize> {
        if self.pos < self.len {
            return Ok(self.len - self.pos);
        }
        if self.eof {
            return Ok(0);
        }
        self.pos = 0;
        self.len = 0;
        loop {
            match self.r.read(&mut self.buf) {
                Ok(0) => {
                    self.eof = true;
                    return Ok(0);
                }
                Ok(n) => {
                    self.len = n;
                    return Ok(n);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }
    }
    fn byte(&mut self) -> Result<u8, DErr> {
        if self.fill().map_err(DErr::Io)? == 0 {
            return Err(DErr::Eof);
        }
        let b = self.buf[self.pos];
        self.pos += 1;
        self.consumed += 1;
        Ok(b)
    }
    fn peek(&mut self) -> io::Result<Option<u8>> {
        if self.fill()? == 0 {
            return Ok(None);
        }
        Ok(Some(self.buf[self.pos]))
    }
}

struct Header {
    name: Option<Vec<u8>>,
    mtime: u32,
    len: u64,
}

fn read_header<R: Read>(i: &mut In<R>, first: bool) -> Result<Header, DErr> {
    let start = i.consumed;
    let m0 = i.byte().map_err(|e| if first { if let DErr::Eof = e { DErr::NotGzip } else { e } } else { e })?;
    let m1 = i.byte().map_err(|e| if let DErr::Eof = e { DErr::NotGzip } else { e })?;
    if m0 != 0x1f || (m1 != 0x8b && m1 != 0x9e) {
        return Err(DErr::NotGzip);
    }
    let method = i.byte()?;
    if method != 8 {
        return Err(DErr::Method(method));
    }
    let flags = i.byte()?;
    if flags & 0xe0 != 0 {
        return Err(DErr::Flags(flags));
    }
    let mut mt = [0u8; 4];
    for b in mt.iter_mut() {
        *b = i.byte()?;
    }
    i.byte()?;
    i.byte()?;
    if flags & 4 != 0 {
        let lo = i.byte()? as usize;
        let hi = i.byte()? as usize;
        for _ in 0..(lo | hi << 8) {
            i.byte()?;
        }
    }
    let mut name = None;
    if flags & 8 != 0 {
        let mut n = Vec::new();
        loop {
            let b = i.byte()?;
            if b == 0 {
                break;
            }
            n.push(b);
        }
        name = Some(n);
    }
    if flags & 16 != 0 {
        while i.byte()? != 0 {}
    }
    if flags & 2 != 0 {
        i.byte()?;
        i.byte()?;
    }
    Ok(Header { name, mtime: u32::from_le_bytes(mt), len: i.consumed - start })
}

/// Descomprime todos os membros. Devolve (cabeçalho do primeiro, bytes de saída, aviso de lixo no fim).
fn decompress_stream<R: Read, W: Write>(i: &mut In<R>, w: &mut W) -> Result<(Header, u64, bool), DErr> {
    let mut first_header = None;
    let mut total_out = 0u64;
    let mut first = true;
    let mut ob = vec![0u8; 128 * 1024];
    loop {
        let h = read_header(i, first)?;
        first = false;
        let mut d = Decompress::new(false);
        let mut crc = crc32fast::Hasher::new();
        let mut out_member = 0u64;
        loop {
            let avail = i.fill().map_err(DErr::Io)?;
            if avail == 0 {
                return Err(DErr::Eof);
            }
            let bi = d.total_in();
            let bo = d.total_out();
            let st = d.decompress(&i.buf[i.pos..i.len], &mut ob, FlushDecompress::None).map_err(|_| DErr::Format)?;
            let used = (d.total_in() - bi) as usize;
            let made = (d.total_out() - bo) as usize;
            i.pos += used;
            i.consumed += used as u64;
            crc.update(&ob[..made]);
            out_member += made as u64;
            w.write_all(&ob[..made]).map_err(DErr::Io)?;
            if st == Status::StreamEnd {
                break;
            }
            if used == 0 && made == 0 {
                // precisa de mais entrada
                if i.pos < i.len {
                    return Err(DErr::Format);
                }
            }
        }
        let mut t = [0u8; 8];
        for b in t.iter_mut() {
            *b = i.byte()?;
        }
        if u32::from_le_bytes([t[0], t[1], t[2], t[3]]) != crc.finalize() {
            return Err(DErr::Crc);
        }
        if u32::from_le_bytes([t[4], t[5], t[6], t[7]]) != out_member as u32 {
            return Err(DErr::Length);
        }
        total_out += out_member;
        if first_header.is_none() {
            first_header = Some(h);
        }
        // mais um membro? zeros no fim são ignorados; outra coisa é lixo
        match i.peek().map_err(DErr::Io)? {
            None => return Ok((first_header.unwrap(), total_out, false)),
            Some(0x1f) => {
                let save = (i.pos, i.consumed);
                if i.len - i.pos >= 2 && (i.buf[i.pos + 1] == 0x8b || i.buf[i.pos + 1] == 0x9e) {
                    continue;
                }
                let _ = save;
                return Ok((first_header.unwrap(), total_out, true));
            }
            Some(_) => {
                let mut zeros = true;
                loop {
                    let n = i.fill().map_err(DErr::Io)?;
                    if n == 0 {
                        break;
                    }
                    if i.buf[i.pos..i.len].iter().any(|&b| b != 0) {
                        zeros = false;
                        break;
                    }
                    i.pos = i.len;
                }
                return Ok((first_header.unwrap(), total_out, !zeros));
            }
        }
    }
}

fn derr_msg(e: &DErr) -> String {
    match e {
        DErr::NotGzip => "not in gzip format".into(),
        DErr::Eof => "unexpected end of file".into(),
        DErr::Crc => "invalid compressed data--crc error".into(),
        DErr::Length => "invalid compressed data--length error".into(),
        DErr::Format => "invalid compressed data--format violated".into(),
        DErr::Method(m) => format!("unknown method {} -- not supported", m),
        DErr::Flags(f) => format!("has flags 0x{:x} -- not supported", f),
        DErr::Io(e) => strerror(e),
    }
}

// ---------------- arquivos ----------------
fn cstr(p: &str) -> CString {
    CString::new(p).unwrap_or_default()
}

fn copy_meta(fd: i32, md: &std::fs::Metadata, mtime: Option<i64>) {
    unsafe {
        let _ = libc::fchown(fd, md.uid(), md.gid());
        libc::fchmod(fd, md.mode() & 0o7777);
        let ts = [
            libc::timespec { tv_sec: md.atime(), tv_nsec: md.atime_nsec() },
            match mtime {
                Some(t) => libc::timespec { tv_sec: t, tv_nsec: 0 },
                None => libc::timespec { tv_sec: md.mtime(), tv_nsec: md.mtime_nsec() },
            },
        ];
        libc::futimens(fd, ts.as_ptr());
    }
}

fn base_name(s: &str) -> &str {
    s.rsplit('/').next().unwrap_or(s)
}

fn strip_suffix(g: &G, name: &str) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    if !g.suffix.is_empty() && name.ends_with(&g.suffix) && name.len() > g.suffix.len() {
        return Some(name[..name.len() - g.suffix.len()].to_string());
    }
    for s in SUFFIXES {
        if name.ends_with(s) && name.len() > s.len() && !base_name(name).eq(&s[..]) {
            return Some(name[..name.len() - s.len()].to_string());
        }
    }
    if lower.ends_with(".tgz") || lower.ends_with(".taz") {
        return Some(format!("{}.tar", &name[..name.len() - 4]));
    }
    None
}

fn has_suffix(g: &G, name: &str) -> bool {
    if name.ends_with(&g.suffix) {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    SUFFIXES.iter().any(|s| name.ends_with(s)) || lower.ends_with(".tgz") || lower.ends_with(".taz")
}

fn ask_overwrite(g: &G, out: &str) -> bool {
    if g.force > 0 {
        return true;
    }
    if !g.quiet && unsafe { libc::isatty(0) } == 1 {
        eprint!("{}: {} already exists; do you wish to overwrite (y or n)? ", g.prog, out);
        let mut s = String::new();
        let _ = io::stdin().read_line(&mut s);
        return s.trim_start().starts_with(['y', 'Y']);
    }
    false
}

fn open_out(g: &mut G, out: &str) -> Option<File> {
    if std::fs::symlink_metadata(out).is_ok() {
        if !ask_overwrite(g, out) {
            if g.quiet || unsafe { libc::isatty(0) } != 1 {
                g.warn(&format!("{} already exists;\tnot overwritten", out));
            } else {
                eprintln!("\tnot overwritten");
                if g.exit_code == OK {
                    g.exit_code = WARNING;
                }
            }
            return None;
        }
        let _ = std::fs::remove_file(out);
    }
    let c = cstr(out);
    let fd = unsafe { libc::open(c.as_ptr(), libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_CLOEXEC, 0o600) };
    if fd < 0 {
        let e = io::Error::last_os_error();
        g.err(&format!("{}: {}", out, strerror(&e)));
        return None;
    }
    Some(unsafe { File::from_raw_fd(fd) })
}

fn finish_out(g: &mut G, f: File, md: &std::fs::Metadata, mtime: Option<i64>, out: &str) -> bool {
    copy_meta(f.as_raw_fd(), md, mtime);
    if g.synchronous {
        let _ = f.sync_all();
    }
    drop(f);
    let _ = out;
    true
}

fn do_file(g: &mut G, name: &str) {
    if name == "-" {
        do_stdin(g);
        return;
    }
    let decomp = g.decompress || g.test || g.list;
    let mut iname = name.to_string();
    let md = match std::fs::symlink_metadata(&iname) {
        Ok(m) => m,
        Err(e) => {
            // ao descomprimir, tenta com os sufixos (gzip -d foo acha foo.gz)
            let mut found = None;
            if decomp && e.kind() == io::ErrorKind::NotFound && !has_suffix(g, name) {
                let mut cands = vec![g.suffix.clone()];
                cands.extend(SUFFIXES.iter().map(|s| s.to_string()));
                for s in cands {
                    let t = format!("{}{}", name, s);
                    if let Ok(m) = std::fs::symlink_metadata(&t) {
                        found = Some((t, m));
                        break;
                    }
                }
            }
            match found {
                Some((t, m)) => {
                    iname = t;
                    m
                }
                None => {
                    let shown = if decomp && !has_suffix(g, name) { format!("{}{}", name, g.suffix) } else { name.to_string() };
                    g.err(&format!("{}: {}", shown, strerror(&e)));
                    return;
                }
            }
        }
    };
    let md = if md.file_type().is_symlink() {
        if g.force == 0 && !g.to_stdout {
            g.warn(&format!("{}: Too many levels of symbolic links", iname));
            return;
        }
        match std::fs::metadata(&iname) {
            Ok(m) => m,
            Err(e) => {
                g.err(&format!("{}: {}", iname, strerror(&e)));
                return;
            }
        }
    } else {
        md
    };
    if md.is_dir() {
        if g.recursive {
            if let Ok(rd) = std::fs::read_dir(&iname) {
                let mut names: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
                names.sort();
                for n in names {
                    do_file(g, &format!("{}/{}", iname.trim_end_matches('/'), n));
                }
            }
        } else {
            g.warn(&format!("{} is a directory -- ignored", iname));
        }
        return;
    }
    if !md.is_file() {
        g.warn(&format!("{} is not a directory or a regular file - ignored", iname));
        return;
    }
    if md.nlink() > 1 && !g.to_stdout && !g.test && !g.list && g.force == 0 {
        let n = md.nlink() - 1;
        g.warn(&format!("{} has {} other link{} -- file ignored", iname, n, if n > 1 { "s" } else { "" }));
        return;
    }
    let f = match File::open(&iname) {
        Ok(f) => f,
        Err(e) => {
            g.err(&format!("{}: {}", iname, strerror(&e)));
            return;
        }
    };
    if g.list {
        list_file(g, f, &iname, &md);
        return;
    }
    if decomp {
        decompress_file(g, f, &iname, &md);
    } else {
        compress_file(g, f, &iname, &md);
    }
}

fn compress_file(g: &mut G, mut f: File, iname: &str, md: &std::fs::Metadata) {
    if !g.to_stdout && has_suffix(g, iname) {
        g.warn(&format!("{} already has {} suffix -- unchanged", iname, iname_suffix(g, iname)));
        return;
    }
    let save_name = g.no_name != Some(true);
    let mtime = if g.no_name == Some(true) { 0 } else { md.mtime().clamp(0, u32::MAX as i64) as u32 };
    let bname = base_name(iname).as_bytes().to_vec();
    let name = if save_name { Some(bname.as_slice()) } else { None };
    if g.verbose > 0 && g.to_stdout {
        eprint!("{}:\t", iname);
    }
    let r = if g.to_stdout {
        if fd1_fechado() {
            Err(io::Error::from_raw_os_error(libc::EBADF))
        } else {
            let so = io::stdout();
            let lock = io::BufWriter::with_capacity(128 * 1024, so.lock());
            compress_stream(g.level, name, mtime, &mut f, lock)
        }
    } else {
        let out = format!("{}{}", iname, g.suffix);
        let of = match open_out(g, &out) {
            Some(o) => o,
            None => return,
        };
        if g.verbose > 0 {
            eprint!("{}:\t", iname);
        }
        let r = compress_stream(g.level, name, mtime, &mut f, io::BufWriter::with_capacity(128 * 1024, &of));
        match r {
            Ok(v) => {
                finish_out(g, of, md, None, &out);
                if g.verbose > 0 {
                    eprintln!("{} -- {} {}", G::ratio(v.0 as i64 - (v.1 - v.2) as i64, v.0 as i64), if g.keep { "created" } else { "replaced with" }, out);
                }
                if !g.keep {
                    let _ = std::fs::remove_file(iname);
                }
                return;
            }
            Err(e) => {
                let _ = std::fs::remove_file(&out);
                g.err(&format!("{}: {}", out, strerror(&e)));
                return;
            }
        }
    };
    match r {
        Ok(v) => {
            if g.verbose > 0 {
                eprintln!("{}", G::ratio(v.0 as i64 - (v.1 - v.2) as i64, v.0 as i64));
            }
        }
        Err(e) => {
            eprintln!();
            g.err(&format!("stdout: {}", strerror(&e)))
        }
    }
}

fn iname_suffix(g: &G, n: &str) -> String {
    if n.ends_with(&g.suffix) {
        return g.suffix.clone();
    }
    for s in SUFFIXES {
        if n.ends_with(s) {
            return s.to_string();
        }
    }
    n[n.len().saturating_sub(4)..].to_string()
}

fn decompress_file(g: &mut G, f: File, iname: &str, md: &std::fs::Metadata) {
    let outname = if g.to_stdout || g.test {
        String::new()
    } else {
        match strip_suffix(g, iname) {
            Some(o) => o,
            None => {
                g.warn(&format!("{}: unknown suffix -- ignored", iname));
                return;
            }
        }
    };
    let mut inp = In::new(f);
    if g.verbose > 0 && (g.test || g.to_stdout) {
        eprint!("{}:\t", iname);
    }
    if g.test {
        let mut sink = io::sink();
        match decompress_stream(&mut inp, &mut sink) {
            Ok((_, _, garbage)) => {
                if garbage {
                    g.garbage(iname);
                }
                if g.verbose > 0 {
                    eprintln!(" OK");
                }
            }
            Err(e) => g.derr(iname, &e),
        }
        return;
    }
    if g.to_stdout {
        if fd1_fechado() {
            eprintln!();
            g.err("stdout: Bad file descriptor");
            return;
        }
        let so = io::stdout();
        let mut w = io::BufWriter::with_capacity(128 * 1024, so.lock());
        // zcat -f / gzip -dcf em arquivo que não é gzip: copia como está
        if g.force > 0 {
            if let Ok(n) = inp.fill() {
                if n == 0 || inp.buf[0] != 0x1f {
                    let _ = w.write_all(&inp.buf[inp.pos..inp.len]);
                    inp.pos = inp.len;
                    let _ = io::copy(&mut inp.r, &mut w);
                    return;
                }
            }
        }
        let r = decompress_stream(&mut inp, &mut w);
        confere_flush(g, w.flush());
        match r {
            Ok((h, out, garbage)) => {
                if garbage {
                    g.garbage(iname);
                }
                if g.verbose > 0 {
                    eprintln!("{}", G::ratio(out as i64 - (inp.consumed as i64 - h.len as i64 - 8), out as i64));
                }
            }
            Err(e) => g.derr(iname, &e),
        }
        return;
    }
    // descobre o nome antes de criar a saída quando -N
    let mut outname = outname;
    let mut hdr_mtime = None;
    if g.no_name == Some(false) {
        // lê só o cabeçalho num descritor separado
        if let Ok(f2) = File::open(iname) {
            let mut i2 = In::new(f2);
            if let Ok(h) = read_header(&mut i2, true) {
                if let Some(n) = h.name {
                    let n = String::from_utf8_lossy(&n).into_owned();
                    let n = base_name(&n).to_string();
                    if !n.is_empty() {
                        let dir = match iname.rfind('/') {
                            Some(p) => &iname[..=p],
                            None => "",
                        };
                        outname = format!("{}{}", dir, n);
                    }
                }
                if h.mtime != 0 {
                    hdr_mtime = Some(h.mtime as i64);
                }
            }
        }
    }
    let of = match open_out(g, &outname) {
        Some(o) => o,
        None => return,
    };
    if g.verbose > 0 {
        eprint!("{}:\t", iname);
    }
    let r = {
        let mut w = io::BufWriter::with_capacity(128 * 1024, &of);
        let r = decompress_stream(&mut inp, &mut w);
        let f = w.flush();
        match (r, f) {
            (Ok(v), Ok(())) => Ok(v),
            (Err(e), _) => Err(e),
            (_, Err(e)) => Err(DErr::Io(e)),
        }
    };
    match r {
        Ok((h, out, garbage)) => {
            finish_out(g, of, md, hdr_mtime, &outname);
            if garbage {
                g.garbage(iname);
            }
            if g.verbose > 0 {
                eprintln!(
                    "{} -- {} {}",
                    G::ratio(out as i64 - (inp.consumed as i64 - h.len as i64 - 8), out as i64),
                    if g.keep { "created" } else { "replaced with" },
                    outname
                );
            }
            if !g.keep {
                let _ = std::fs::remove_file(iname);
            }
        }
        Err(e) => {
            drop(of);
            let _ = std::fs::remove_file(&outname);
            g.derr(iname, &e);
        }
    }
}

fn ctime_short(t: i64) -> String {
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let tt = t as libc::time_t;
    unsafe { libc::localtime_r(&tt, &mut tm) };
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{} {:2} {:02}:{:02}", M[tm.tm_mon as usize % 12], tm.tm_mday, tm.tm_hour, tm.tm_min)
}

fn list_file(g: &mut G, f: File, iname: &str, md: &std::fs::Metadata) {
    let size = md.len();
    let mut f = f;
    let mut inp = In::new(&mut f);
    let h = match read_header(&mut inp, true) {
        Ok(h) => h,
        Err(e) => {
            g.err(&format!("{}: {}", iname, derr_msg(&e)));
            return;
        }
    };
    let mut tr = [0u8; 8];
    use std::io::Seek;
    let ok = size >= 8 && f.seek(io::SeekFrom::End(-8)).is_ok() && f.read_exact(&mut tr).is_ok();
    if !ok {
        g.err(&format!("{}: unexpected end of file", iname));
        return;
    }
    let crc = u32::from_le_bytes([tr[0], tr[1], tr[2], tr[3]]);
    let usize_ = u32::from_le_bytes([tr[4], tr[5], tr[6], tr[7]]) as u64;
    let uname = if g.no_name == Some(false) {
        h.name.as_ref().map(|n| String::from_utf8_lossy(n).into_owned()).unwrap_or_else(|| strip_suffix(g, iname).unwrap_or_else(|| iname.to_string()))
    } else {
        strip_suffix(g, iname).unwrap_or_else(|| iname.to_string())
    };
    if g.first_list {
        if g.verbose > 0 {
            print!("method  crc     date  time  ");
        }
        if !g.quiet {
            println!("         compressed        uncompressed  ratio uncompressed_name");
        }
        g.first_list = false;
    }
    let hb = h.len + 8;
    let mt = if h.mtime != 0 { h.mtime as i64 } else { md.mtime() };
    if g.verbose > 0 {
        print!("defla {:08x} {} ", crc, ctime_short(mt));
    }
    if let Ok(mut n) = NOME_SAIDA.lock() {
        n.clear();
        n.push_str(&uname);
    }
    println!("{:>19} {:>19} {} {}", size, usize_, G::ratio(usize_ as i64 - (size as i64 - hb as i64), usize_ as i64), uname);
    g.total_in += size;
    g.total_out += usize_;
    g.last_header = hb;
}

fn do_stdin(g: &mut G) {
    let decomp = g.decompress || g.test || g.list;
    if !decomp && g.force == 0 && unsafe { libc::isatty(1) } == 1 {
        eprintln!("{}: compressed data not written to a terminal. Use -f to force compression.\nFor help, type: {} -h", g.prog, g.prog);
        sair(1);
    }
    if decomp && g.force == 0 && unsafe { libc::isatty(0) } == 1 {
        eprintln!("{}: compressed data not read from a terminal. Use -f to force decompression.\nFor help, type: {} -h", g.prog, g.prog);
        sair(1);
    }
    let stdin = unsafe { File::from_raw_fd(0) };
    let md = stdin.metadata().ok();
    let stdin = std::mem::ManuallyDrop::new(stdin);
    let mut r: &File = &stdin;
    if g.list {
        eprintln!("{}: stdin: option --list not supported for this file type", g.prog);
        g.exit_code = ERROR;
        return;
    }
    if !decomp {
        let mtime = match &md {
            Some(m) if m.is_file() && g.no_name != Some(true) => m.mtime().clamp(0, u32::MAX as i64) as u32,
            _ => 0,
        };
        let so = io::stdout();
        let w = io::BufWriter::with_capacity(128 * 1024, so.lock());
        let res = if fd1_fechado() { Err(io::Error::from_raw_os_error(libc::EBADF)) } else { compress_stream(g.level, None, mtime, &mut r, w) };
        match res {
            Ok(v) => {
                if g.verbose > 0 {
                    eprintln!("{}", G::ratio(v.0 as i64 - (v.1 - v.2) as i64, v.0 as i64));
                }
            }
            Err(e) => {
            eprintln!();
            g.err(&format!("stdout: {}", strerror(&e)))
        }
        }
        return;
    }
    let mut inp = In::new(r);
    if g.test {
        match decompress_stream(&mut inp, &mut io::sink()) {
            Ok((_, _, garbage)) => {
                if garbage {
                    g.garbage("stdin");
                }
                if g.verbose > 0 {
                    eprintln!(" OK");
                }
            }
            Err(e) => g.derr("stdin", &e),
        }
        return;
    }
    if fd1_fechado() {
        eprintln!();
        g.err("stdout: Bad file descriptor");
        return;
    }
    let so = io::stdout();
    let mut w = io::BufWriter::with_capacity(128 * 1024, so.lock());
    if g.force > 0 {
        if let Ok(n) = inp.fill() {
            if n == 0 || inp.buf[0] != 0x1f {
                let _ = w.write_all(&inp.buf[inp.pos..inp.len]);
                inp.pos = inp.len;
                let _ = io::copy(&mut inp.r, &mut w);
                let _ = w.flush();
                return;
            }
        }
    }
    let res = decompress_stream(&mut inp, &mut w);
    confere_flush(g, w.flush());
    match res {
        Ok((h, out, garbage)) => {
            if garbage {
                g.garbage("stdin");
            }
            if g.verbose > 0 {
                eprintln!("{}", G::ratio(out as i64 - (inp.consumed as i64 - h.len as i64 - 8), out as i64));
            }
        }
        Err(e) => g.derr("stdin", &e),
    }
}

/// fd 1 veio fechado (`>&-`): a std pôs /dev/null no lugar, mas o C daria EBADF ao escrever.
fn fd1_fechado() -> bool {
    saida::FD1_FECHADO.load(std::sync::atomic::Ordering::Relaxed)
}

/// Erro no flush final do stdout: como o write_error do C ("\ngzip: stdout: ...", saída 1).
fn confere_flush(g: &mut G, r: io::Result<()>) {
    if let Err(e) = r {
        eprintln!();
        g.err(&format!("stdout: {}", strerror(&e)));
    }
}

/// Nome que o C põe na mensagem de erro de escrita (o ofname dele): o arquivo do -l.
static NOME_SAIDA: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// Sai como o C: se um print! no stdout falhou (-V, --help, -L, -l com o stdout cheio), o
/// write_error do gzip diz "\ngzip: [NOME: ]erro" e sai com 1.
fn sair(code: i32) -> ! {
    let e = saida::OUT_ERRNO.load(std::sync::atomic::Ordering::Relaxed);
    if e != 0 && e != libc::EPIPE {
        let nome = NOME_SAIDA.lock().map(|n| n.clone()).unwrap_or_default();
        let msg = if e > 0 { saida::strerror(e) } else { "write error".into() };
        if nome.is_empty() {
            eprintln!("\ngzip: {}", msg);
        } else {
            eprintln!("\ngzip: {}: {}", nome, msg);
        }
        std::process::exit(1);
    }
    std::process::exit(code);
}

fn usage(prog: &str) -> String {
    format!(
        "Usage: {} [OPTION]... [FILE]...
Compress or uncompress FILEs (by default, compress FILES in-place).

Mandatory arguments to long options are mandatory for short options too.

  -c, --stdout      write on standard output, keep original files unchanged
  -d, --decompress  decompress
  -f, --force       force overwrite of output file and compress links
  -h, --help        give this help
  -k, --keep        keep (don't delete) input files
  -l, --list        list compressed file contents
  -L, --license     display software license
  -n, --no-name     do not save or restore the original name and timestamp
  -N, --name        save or restore the original name and timestamp
  -q, --quiet       suppress all warnings
  -r, --recursive   operate recursively on directories
      --rsyncable   make rsync-friendly archive
  -S, --suffix=SUF  use suffix SUF on compressed files
      --synchronous synchronous output (safer if system crashes, but slower)
  -t, --test        test compressed file integrity
  -v, --verbose     verbose mode
  -V, --version     display version number
  -1, --fast        compress faster
  -9, --best        compress better

With no FILE, or when FILE is -, read standard input.

Report bugs to <bug-gzip@gnu.org>.
",
        prog
    )
}

fn main() {
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) }; // como o C (a std do Rust ignora o SIGPIPE)
    let args: Vec<String> = std::env::args().collect();
    let prog0 = args.first().map(|s| base_name(s).to_string()).unwrap_or_else(|| "gzip".into());
    let mut g = G {
        prog: "gzip".into(),
        to_stdout: false,
        decompress: false,
        force: 0,
        keep: false,
        list: false,
        no_name: None,
        quiet: false,
        recursive: false,
        suffix: ".gz".into(),
        test: false,
        verbose: 0,
        level: 6,
        synchronous: false,
        exit_code: OK,
        first_list: true,
        total_in: 0,
        total_out: 0,
        last_header: 0,
        in_test_line: false,
    };
    if prog0.starts_with("un") || prog0.starts_with("gun") {
        g.decompress = true;
    } else if prog0.ends_with("cat") {
        g.decompress = true;
        g.to_stdout = true;
    }
    let mut files = Vec::new();
    let mut i = 1;
    let mut only_files = false;
    let bad = |g: &G, m: String| -> ! {
        eprintln!("{}: {}", g.prog, m);
        eprintln!("Try `{} --help' for more information.", g.prog);
        sair(1);
    };
    while i < args.len() {
        let a = args[i].clone();
        i += 1;
        if only_files || a == "-" || !a.starts_with('-') {
            files.push(a);
            continue;
        }
        if a == "--" {
            only_files = true;
            continue;
        }
        if let Some(long) = a.strip_prefix("--") {
            let (k, v) = match long.split_once('=') {
                Some((k, v)) => (k, Some(v.to_string())),
                None => (long, None),
            };
            let opts = [
                "ascii", "stdout", "to-stdout", "decompress", "uncompress", "force", "help", "keep", "list", "license", "no-name", "name", "quiet", "silent",
                "recursive", "rsyncable", "suffix", "synchronous", "test", "verbose", "version", "fast", "best", "no-time", "no-rsyncable",
            ];
            let m: Vec<&&str> = opts.iter().filter(|o| o.starts_with(k)).collect();
            let key = if opts.contains(&k) { k } else if m.len() == 1 { m[0] } else { bad(&g, format!("unrecognized option '--{}'", k)) };
            match key {
                "ascii" => {}
                "stdout" | "to-stdout" => g.to_stdout = true,
                "decompress" | "uncompress" => g.decompress = true,
                "force" => g.force += 1,
                "help" => {
                    print!("{}", usage(&g.prog));
                    sair(0);
                }
                "keep" => g.keep = true,
                "list" => {
                    g.list = true;
                    g.decompress = true;
                }
                "license" | "version" => {
                    println!("gzip 1.15 (nula-gzip {})\nCopyright (C) 2025 NulaOS.\nDeflate: zlib-rs.", env!("CARGO_PKG_VERSION"));
                    sair(0);
                }
                "no-name" => g.no_name = Some(true),
                "name" => g.no_name = Some(false),
                "quiet" | "silent" => {
                    g.quiet = true;
                    g.verbose = 0;
                }
                "recursive" => g.recursive = true,
                "rsyncable" | "no-rsyncable" | "no-time" => {}
                "suffix" => {
                    let v = v.or_else(|| {
                        i += 1;
                        args.get(i - 1).cloned()
                    });
                    g.suffix = v.unwrap_or_else(|| bad(&g, "option '--suffix' requires an argument".into()));
                }
                "synchronous" => g.synchronous = true,
                "test" => g.test = true,
                "verbose" => {
                    g.verbose += 1;
                    g.quiet = false;
                }
                "fast" => g.level = 1,
                "best" => g.level = 9,
                _ => {}
            }
            continue;
        }
        let cs: Vec<char> = a[1..].chars().collect();
        let mut k = 0;
        while k < cs.len() {
            let c = cs[k];
            k += 1;
            match c {
                'a' => {}
                'c' => g.to_stdout = true,
                'd' => g.decompress = true,
                'f' => g.force += 1,
                'h' | 'H' | '?' => {
                    print!("{}", usage(&g.prog));
                    sair(0);
                }
                'k' => g.keep = true,
                'l' => {
                    g.list = true;
                    g.decompress = true;
                }
                'L' | 'V' => {
                    println!("gzip 1.15 (nula-gzip {})\nCopyright (C) 2025 NulaOS.\nDeflate: zlib-rs.", env!("CARGO_PKG_VERSION"));
                    sair(0);
                }
                'n' => g.no_name = Some(true),
                'N' => g.no_name = Some(false),
                'q' => {
                    g.quiet = true;
                    g.verbose = 0;
                }
                'r' => g.recursive = true,
                'S' => {
                    let rest: String = cs[k..].iter().collect();
                    k = cs.len();
                    g.suffix = if !rest.is_empty() {
                        rest
                    } else {
                        i += 1;
                        args.get(i - 1).cloned().unwrap_or_else(|| bad(&g, "option requires an argument -- 'S'".into()))
                    };
                }
                't' => g.test = true,
                'v' => {
                    g.verbose += 1;
                    g.quiet = false;
                }
                '1'..='9' => g.level = c as u32 - '0' as u32,
                _ => bad(&g, format!("invalid option -- '{}'", c)),
            }
        }
    }
    if g.suffix.is_empty() || g.suffix.contains('/') {
        eprintln!("{}: invalid suffix '{}'", g.prog, g.suffix);
        sair(1);
    }
    if g.test {
        g.to_stdout = true;
    }
    if files.is_empty() {
        files.push("-".into());
    }
    let _ = g.in_test_line;
    for f in &files {
        do_file(&mut g, f);
    }
    if g.list && files.len() > 1 && !g.quiet {
        if g.verbose > 0 {
            print!("                            ");
        }
        println!(
            "{:>19} {:>19} {} (totals)",
            g.total_in,
            g.total_out,
            G::ratio(g.total_out as i64 - (g.total_in as i64 - g.last_header as i64), g.total_out as i64)
        );
    }
    let _ = io::stdout().flush();
    sair(g.exit_code);
}
