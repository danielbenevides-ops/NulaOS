//! nula-dmesg: o dmesg do util-linux reescrito em Rust (NulaOS).
//!
//! Lê o log do kernel por /dev/kmsg (padrão), syslog(2) (-S) ou arquivo (-F) e imprime no
//! mesmo formato do dmesg do util-linux: carimbo de tempo, decodificação (-x), cores, JSON,
//! filtros por nível/facility e por data (--since/--until).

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
mod opts;
mod timefmt;

use std::ffi::CString;
use std::io::{self, Write};

pub const FAC_NAMES: [&str; 12] = [
    "kern", "user", "mail", "daemon", "auth", "syslog", "lpr", "news", "uucp", "cron", "authpriv",
    "ftp",
];
pub const LEV_NAMES: [&str; 8] = ["emerg", "alert", "crit", "err", "warn", "notice", "info", "debug"];

// ações do syslog(2)
pub const ACT_CLOSE: i32 = 0;
pub const ACT_READ_ALL: i32 = 3;
pub const ACT_READ_CLEAR: i32 = 4;
pub const ACT_CLEAR: i32 = 5;
pub const ACT_CONSOLE_OFF: i32 = 6;
pub const ACT_CONSOLE_ON: i32 = 7;
pub const ACT_CONSOLE_LEVEL: i32 = 8;
pub const ACT_SIZE_BUFFER: i32 = 10;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Method {
    Kmsg,
    Syslog,
    Mmap,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tf {
    None,
    Ctime,
    CtimeDelta,
    Delta,
    Reltime,
    Time,
    TimeDelta,
    Iso,
}

// cores (mesmas sequências do util-linux)
const C_SUBSYS: &str = "\x1b[33m";
const C_TIME: &str = "\x1b[32m";
const C_TIMEBREAK: &str = "\x1b[32m\x1b[1m";
const C_ALERT: &str = "\x1b[7m\x1b[31m";
const C_CRIT: &str = "\x1b[1m\x1b[31m";
const C_ERR: &str = "\x1b[31m";
const C_WARN: &str = "\x1b[1m";
const C_SEGFAULT: &str = "\x1b[2m\x1b[31m";
const C_RESET: &str = "\x1b[0m";

pub struct Ctl {
    pub action: i32,
    pub method: Method,
    pub bufsize: u32,
    pub mmap_base: Option<(usize, usize)>,
    pub mmap_liberado: usize,
    pub filename: Option<String>,
    pub time_fmt: Tf,
    pub follow: bool,
    pub end: bool,
    pub raw: bool,
    pub noesc: bool,
    pub fltr_lev: bool,
    pub fltr_fac: bool,
    pub decode: bool,
    pub pager: bool,
    pub color: bool,
    pub json: bool,
    pub force_prefix: bool,
    pub levels: [bool; 8],
    pub facilities: [bool; 13],
    pub since: u64,
    pub until: u64,
    pub console_level: i32,
    // estado
    pub boot_sec: i64,
    pub boot_usec: i64,
    pub boot_us_fine: i64,
    pub suspended: i64,
    pub lasttime: (i64, i64),
    pub lasttm: (i32, i32, i32),
    pub indent: usize,
    pub jready: bool,
    pub j: Json,
    pub out: Out,
    pub utf8: bool,
}

/// Registro: mensagem é um intervalo dentro de `buf` (o C lê além do fim em alguns casos;
/// aqui o que está fora do buffer vale 0).
pub struct Rec<'a> {
    pub buf: &'a [u8],
    pub mesg: usize,
    pub mesg_size: usize,
    pub level: i32,
    pub facility: i32,
    pub tv: (i64, i64),
}

impl<'a> Rec<'a> {
    fn at(&self, i: usize) -> u8 {
        *self.buf.get(i).unwrap_or(&0)
    }
}

// ---------------------------------------------------------------- saída

/// O stdout de verdade: com o fd 1 fechado (`>&-`) a std põe /dev/null no lugar, então aqui a
/// escrita vira EBADF, como no C.
pub struct Fd1;

impl Write for Fd1 {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        if saida::FD1_FECHADO.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(io::Error::from_raw_os_error(libc::EBADF));
        }
        io::stdout().write(b)
    }
    fn flush(&mut self) -> io::Result<()> {
        io::stdout().flush()
    }
}

pub struct Out {
    w: io::BufWriter<Fd1>,
    line: bool,
}

impl Out {
    fn new() -> Out {
        Out { w: io::BufWriter::with_capacity(8192, Fd1), line: false }
    }
    pub fn put(&mut self, b: &[u8]) {
        if let Err(e) = self.w.write_all(b) {
            write_failed(e);
        }
    }
    pub fn s(&mut self, s: &str) {
        self.put(s.as_bytes())
    }
    pub fn c(&mut self, c: u8) {
        self.put(&[c]);
        if c == b'\n' && self.line {
            self.flush();
        }
    }
    pub fn flush(&mut self) {
        if let Err(e) = self.w.flush() {
            // é o fflush/close_stdout do C: EBADF (stdout fechado) não conta como erro
            let n = e.raw_os_error().unwrap_or(libc::EIO);
            if n != libc::EBADF {
                write_error(n);
            }
        }
    }
}

/// safe_fwrite do C: err(EXIT_FAILURE, "write failed"), e o close_stdout no exit ainda diz
/// "write error" (o stdout ficou com erro).
fn write_failed(e: io::Error) -> ! {
    let n = e.raw_os_error().unwrap_or(libc::EIO);
    if n == libc::EPIPE {
        std::process::exit(1);
    }
    eprintln!("dmesg: write failed: {}", strerror(n));
    eprintln!("dmesg: write error");
    std::process::exit(1);
}

/// close_stdout do C quando o fflush final falha: "write error: ..." e saída 1.
fn write_error(n: i32) -> ! {
    if n != libc::EPIPE {
        eprintln!("dmesg: write error: {}", strerror(n));
    }
    std::process::exit(1); // não passa pelo sair(): o stdout já deu erro e foi avisado
}

/// Sai como o exit() do C depois do close_stdout do util-linux: erro no stdout (menos EPIPE) ->
/// "dmesg: write error: ..." e 1; escrita no stderr que falhou -> 1.
pub fn sair(code: i32) -> ! {
    let e = saida::erro_stdout();
    // EBADF (stdout fechado) no flush final não conta, como no flush_standard_stream do C
    if e != 0 && e != libc::EPIPE && e != libc::EBADF {
        if e > 0 {
            eprintln!("dmesg: write error: {}", strerror(e));
        } else {
            eprintln!("dmesg: write error");
        }
        std::process::exit(1);
    }
    if saida::ERR_FALHOU.load(std::sync::atomic::Ordering::Relaxed) {
        std::process::exit(1);
    }
    std::process::exit(code);
}

pub fn strerror(e: i32) -> String {
    unsafe {
        let p = libc::strerror(e);
        std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned()
    }
}

pub fn errx(msg: &str) -> ! {
    eprintln!("dmesg: {}", msg);
    sair(1);
}

pub fn err(msg: &str, e: i32) -> ! {
    eprintln!("dmesg: {}: {}", msg, strerror(e));
    sair(1);
}

pub fn errno() -> i32 {
    io::Error::last_os_error().raw_os_error().unwrap_or(0)
}

// ---------------------------------------------------------------- JSON (lib/jsonwrt.c)

#[derive(Default)]
pub struct Json {
    indent: usize,
    after_close: bool,
}

fn json_quoted(o: &mut Out, data: &[u8]) {
    o.c(b'"');
    for &c in data {
        if c == 0 {
            break;
        }
        if c == b'"' || c == b'\\' {
            o.c(b'\\');
            o.c(c);
            continue;
        }
        if c >= 0x20 {
            // o C deixa o 0x7f passar cru
            o.c(c);
            continue;
        }
        match c {
            8 => o.s("\\b"),
            12 => o.s("\\f"),
            b'\n' => o.s("\\n"),
            b'\r' => o.s("\\r"),
            b'\t' => o.s("\\t"),
            _ => o.s(&format!("\\u00{:02x}", c)),
        }
    }
    o.c(b'"');
}

impl Ctl {
    fn j_indent(&mut self) {
        for _ in 0..self.j.indent {
            self.out.s("   ");
        }
    }
    fn j_open(&mut self, name: Option<&str>, typ: u8) {
        if let Some(n) = name {
            if self.j.after_close {
                self.out.s(",\n");
            }
            self.j_indent();
            json_quoted(&mut self.out, n.to_ascii_lowercase().as_bytes());
        } else if self.j.after_close {
            self.out.s(",");
        } else {
            self.j_indent();
        }
        match typ {
            b'o' => {
                self.out.s(if name.is_some() { ": {\n" } else { "{\n" });
                self.j.indent += 1;
            }
            b'a' => {
                self.out.s(if name.is_some() { ": [\n" } else { "[\n" });
                self.j.indent += 1;
            }
            _ => self.out.s(if name.is_some() { ": " } else { " " }),
        }
        self.j.after_close = false;
    }
    fn j_close(&mut self, typ: u8) {
        match typ {
            b'o' => {
                self.j.indent -= 1;
                self.out.c(b'\n');
                self.j_indent();
                self.out.s("}");
                if self.j.indent == 0 {
                    self.out.s("\n");
                }
            }
            b'a' => {
                self.j.indent -= 1;
                self.out.c(b'\n');
                self.j_indent();
                self.out.s("]");
            }
            _ => {}
        }
        self.j.after_close = true;
    }
    fn j_value_s(&mut self, name: &str, v: &[u8]) {
        self.j_open(Some(name), b'v');
        json_quoted(&mut self.out, v);
        self.j_close(b'v');
    }
    fn j_value_raw(&mut self, name: &str, v: &str) {
        self.j_open(Some(name), b'v');
        self.out.s(v);
        self.j_close(b'v');
    }
}

// ---------------------------------------------------------------- escrita segura (safe_fwrite)

extern "C" {
    fn mbrtowc(pwc: *mut libc::wchar_t, s: *const libc::c_char, n: libc::size_t, ps: *mut libc::mbstate_t) -> libc::size_t;
    fn iswprint(wc: u32) -> libc::c_int;
    fn iswspace(wc: u32) -> libc::c_int;
}

fn c_isprint(c: u8) -> bool {
    (0x20..0x7f).contains(&c)
}
fn c_isspace(c: u8) -> bool {
    c == b' ' || (9..=13).contains(&c)
}

impl Ctl {
    fn fwrite_hex(&mut self, b: &[u8]) {
        for &c in b {
            self.out.s(&format!("\\x{:02x}", c));
        }
    }

    /// Escreve buf[start..start+size], escapando o que não é imprimível (\xNN) e indentando
    /// as linhas seguintes de uma mensagem com várias linhas.
    fn safe_fwrite(&mut self, buf: &[u8], start: usize, size: usize, indent: usize) {
        let at = |i: usize| -> u8 { *buf.get(i).unwrap_or(&0) };
        let mut st: libc::mbstate_t = unsafe { std::mem::zeroed() };
        let mut i = 0usize;
        while i < size {
            let p = start + i;
            let mut hex = false;
            let mut len = 1usize;
            let c = at(p);
            if (0x20..0x7f).contains(&c) {
                // atalho: ASCII imprimível sai igual em qualquer locale
                let lim = (start + size).min(buf.len());
                let run = buf[p..lim].iter().position(|&x| !(0x20..0x7f).contains(&x)).unwrap_or(lim - p);
                self.out.put(&buf[p..p + run]);
                i += run;
                continue;
            }
            if !self.noesc {
                if c == 0 {
                    hex = true;
                } else if self.utf8 {
                    let mut wc: libc::wchar_t = 0;
                    let avail = size - i;
                    // o C passa o ponteiro do buffer; aqui o pedaço é cópia limitada ao que existe
                    let end = (p + avail).min(buf.len());
                    let chunk: &[u8] = if p < buf.len() { &buf[p..end] } else { &[] };
                    let r = if chunk.is_empty() {
                        0
                    } else {
                        unsafe { mbrtowc(&mut wc, chunk.as_ptr() as *const libc::c_char, chunk.len(), &mut st) }
                    };
                    if r == 0 {
                        return;
                    }
                    if r == usize::MAX || r == usize::MAX - 1 {
                        st = unsafe { std::mem::zeroed() };
                        len = 1;
                        hex = true;
                    } else if r > 1 {
                        if unsafe { iswprint(wc as u32) } == 0
                            && unsafe { iswspace(wc as u32) } == 0
                        {
                            hex = true;
                        }
                        len = r;
                    } else {
                        len = 1;
                        if !c_isprint(c) && !c_isspace(c) {
                            hex = true;
                        }
                    }
                } else {
                    // locale C: bytes >= 0x80 são sequência inválida
                    if c >= 0x80 || (!c_isprint(c) && !c_isspace(c)) {
                        hex = true;
                    }
                }
            }
            if hex {
                let b: Vec<u8> = (0..len).map(|k| at(p + k)).collect();
                self.fwrite_hex(&b);
            } else if c == b'\n' && at(p + 1) != 0 && indent > 0 {
                self.out.c(b'\n');
                for _ in 0..indent {
                    self.out.c(b' ');
                }
            } else {
                let b: Vec<u8> = (0..len).map(|k| at(p + k)).collect();
                self.out.put(&b);
            }
            i += len;
        }
    }
}

// ---------------------------------------------------------------- parse dos registros

/// strtol base 10: espaços, sinal, dígitos; o bool diz se estourou (errno = ERANGE)
fn strtol_dec_e(b: &[u8], mut i: usize) -> Option<(i64, usize, bool)> {
    let at = |i: usize| -> u8 { *b.get(i).unwrap_or(&0) };
    while c_isspace(at(i)) {
        i += 1;
    }
    let mut neg = false;
    if at(i) == b'+' || at(i) == b'-' {
        neg = at(i) == b'-';
        i += 1;
    }
    let s = i;
    let mut v: i128 = 0;
    while at(i).is_ascii_digit() {
        v = (v * 10 + (at(i) - b'0') as i128).min(1i128 << 70);
        i += 1;
    }
    if i == s {
        return None;
    }
    let v = if neg { -v } else { v };
    if v > i64::MAX as i128 {
        Some((i64::MAX, i, true))
    } else if v < i64::MIN as i128 {
        Some((i64::MIN, i, true))
    } else {
        Some((v as i64, i, false))
    }
}

/// parse_faclev: "N" + separador; devolve a posição depois do separador.
fn parse_faclev(b: &[u8], i: usize, fac: &mut i32, lev: &mut i32) -> usize {
    if let Some((num, end, over)) = strtol_dec_e(b, i) {
        if over {
            return i;
        }
        let f = ((num as i64 & 0x3f8) >> 3) as i32;
        let l = (num & 7) as i32;
        // o C compara com '>' (não '>='): a facility 12 passa nos filtros mas não tem nome
        *fac = if (f as usize) <= FAC_NAMES.len() { f } else { -1 };
        *lev = l;
        return end + 1;
    }
    i
}

fn skip_item(b: &[u8], mut i: usize, end: usize, sep: &[u8]) -> usize {
    while i < end {
        let c = *b.get(i).unwrap_or(&0);
        i += 1;
        if c == 0 || sep.contains(&c) {
            break;
        }
    }
    i
}

fn parse_syslog_timestamp(b: &[u8], i0: usize, tv: &mut (i64, i64)) -> usize {
    let at = |i: usize| -> u8 { *b.get(i).unwrap_or(&0) };
    let mut tvs = 0i64;
    let mut tvu = 0i64;
    let mut str_ = i0;
    // igual ao C: strtol nos segundos; se não estourou e vem '.', strtol nos micros
    let (mut endp, mut errno) = match strtol_dec_e(b, i0) {
        Some((v, e, o)) => {
            tvs = v;
            (e, o)
        }
        None => (i0, false),
    };
    if !errno && at(endp) == b'.' && at(endp + 1) != 0 {
        str_ = endp + 1;
        match strtol_dec_e(b, str_) {
            Some((v, e2, o)) => {
                tvu = v;
                endp = e2;
                errno = o;
            }
            None => endp = str_,
        }
    }
    tv.0 = tvs;
    tv.1 = tvu;
    if errno || endp == str_ || at(endp) != b']' {
        return i0;
    }
    endp + 1
}

impl Ctl {
    /// Percorre um buffer no formato do syslog(2) ("<6>[    1.000000] msg\n<6>...").
    fn print_syslog_buffer(&mut self, buf: &[u8]) {
        if self.raw {
            self.raw_print(buf);
            return;
        }
        let at = |i: usize| -> u8 { *buf.get(i).unwrap_or(&0) };
        let mut next = 0usize;
        let mut next_size = buf.len();
        loop {
            if next_size == 0 {
                return;
            }
            let mut rec = Rec { buf, mesg: 0, mesg_size: 0, level: -1, facility: -1, tv: (0, 0) };
            let mut begin: Option<usize> = None;
            let mut found = false;
            let mut i = 0usize;
            while i < next_size {
                let p = next + i;
                let mut end: Option<usize> = None;
                if begin.is_none() {
                    begin = Some(p);
                }
                if i + 1 == next_size {
                    end = Some(p + 1);
                    i += 1;
                } else if at(p) == b'\n' && at(p + 1) == b'<' {
                    end = Some(p);
                }
                if let Some(bg) = begin {
                    if at(bg) == 0 {
                        begin = None;
                    }
                }
                let (Some(mut bg), Some(end)) = (begin, end) else {
                    // atalho: com o começo já marcado, nada acontece até o próximo '\n'
                    // (ou o último byte), então pula direto pra lá
                    if begin.is_some() && i + 1 < next_size {
                        let lim = next + next_size - 1;
                        let from = (p + 1).min(buf.len());
                        let to = lim.min(buf.len());
                        let j = if from < to { buf[from..to].iter().position(|&c| c == b'\n') } else { None };
                        i = match j {
                            Some(k) => from + k - next,
                            None => next_size - 1,
                        };
                        continue;
                    }
                    i += 1;
                    continue;
                };
                if end <= bg {
                    i += 1;
                    continue;
                }
                if at(bg) == b'<' {
                    // o C só decodifica o <pri> quando precisa; senão pula até o '>'
                    if self.fltr_lev || self.fltr_fac || self.decode || self.color || self.json {
                        bg = parse_faclev(buf, bg + 1, &mut rec.facility, &mut rec.level);
                    } else {
                        bg = skip_item(buf, bg, end, b">");
                    }
                    if bg > end {
                        // o C aqui lê fora do buffer (lixo ou "Bus error"); nós pulamos o registro
                        begin = Some(bg);
                        i += 1;
                        continue;
                    }
                }
                if at(bg) == b'[' && (at(bg + 1) == b' ' || at(bg + 1).is_ascii_digit()) {
                    if self.time_fmt != Tf::None {
                        bg = parse_syslog_timestamp(buf, bg + 1, &mut rec.tv);
                    } else {
                        bg = skip_item(buf, bg, end, b"]");
                    }
                    if bg < end && at(bg) == b' ' {
                        bg += 1;
                    }
                }
                rec.mesg = bg;
                rec.mesg_size = end.saturating_sub(bg);
                if at(end) != b'\n' && end > 0 && at(end - 1) == b'\n' && rec.mesg_size > 0 {
                    rec.mesg_size -= 1;
                }
                let consumed = end - next;
                next_size -= consumed;
                if next_size > 0 {
                    next = end + 1;
                    next_size -= 1;
                } else {
                    next = buf.len();
                }
                found = true;
                break;
            }
            if !found {
                return;
            }
            self.print_record(&rec);
            self.liberar_lido(next);
        }
    }

    fn raw_print(&mut self, buf: &[u8]) {
        if buf.is_empty() {
            return;
        }
        self.safe_fwrite(buf, 0, buf.len(), 0);
        if buf[buf.len() - 1] != b'\n' {
            self.out.c(b'\n');
        }
    }
}

/// unhexmangle: "\xNN" -> byte. Devolve a mensagem decodificada.
fn unhexmangle(s: &[u8], len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let at = |i: usize| -> u8 { *s.get(i).unwrap_or(&0) };
    let mut i = 0usize;
    let mut sz = 0usize;
    while at(i) != 0 && sz + 1 < len {
        if at(i) == b'\\' && sz + 3 < len - 1 && at(i + 1) == b'x' && at(i + 2).is_ascii_hexdigit() && at(i + 3).is_ascii_hexdigit() {
            let h = |c: u8| -> u8 { (c as char).to_digit(16).unwrap() as u8 };
            out.push(h(at(i + 2)) << 4 | h(at(i + 3)));
            i += 4;
            sz += 4;
        } else {
            out.push(at(i));
            i += 1;
            sz += 1;
        }
    }
    out
}

impl Ctl {
    /// Um registro do /dev/kmsg: "pri,seq,usec,flags[,...];mensagem\n KEY=VAL\n".
    fn process_kmsg_record(&mut self, raw: &[u8]) {
        if raw.is_empty() || raw[0] == 0 {
            return;
        }
        let sz = raw.len();
        let end = sz - 1;
        let at = |i: usize| -> u8 { *raw.get(i).unwrap_or(&0) };
        let mut fac = -1;
        let mut lev = -1;
        let mut tv = (0i64, 0i64);
        let mut p = 0usize;
        while p < end && c_isspace(at(p)) {
            p += 1;
        }
        let last = |p: usize| -> bool { at(p) == 0 || (p > 0 && at(p - 1) == b';') };
        'fields: {
            if self.fltr_lev || self.fltr_fac || self.decode || self.raw || self.color || self.json {
                p = parse_faclev(raw, p, &mut fac, &mut lev);
            } else {
                p = skip_item(raw, p, end, b",");
            }
            if last(p) {
                break 'fields;
            }
            p = skip_item(raw, p, end, b",;");
            if last(p) {
                break 'fields;
            }
            if self.time_fmt == Tf::None {
                p = skip_item(raw, p, end, b",;");
            } else {
                // parse_kmsg_timestamp
                let mut i = p;
                let s = i;
                let mut v: u64 = 0;
                while at(i).is_ascii_digit() {
                    v = v.wrapping_mul(10).wrapping_add((at(i) - b'0') as u64);
                    i += 1;
                }
                if i > s && (at(i) == b';' || at(i) == b',') {
                    tv = ((v / 1_000_000) as i64, (v % 1_000_000) as i64);
                    p = i + 1;
                }
            }
            if last(p) {
                break 'fields;
            }
            p = skip_item(raw, p, end, b";");
        }
        let mesg = p;
        let mut q = skip_item(raw, p, end, b"\n");
        if at(q) != 0 && at(q) != b'\n' {
            q -= 1;
        }
        let len = q - mesg + 1;
        let m = unhexmangle(&raw[mesg.min(sz)..], len);
        let mut mbuf = m.clone();
        let msize = m.len();
        mbuf.push(0);
        let rec = Rec { buf: &mbuf, mesg: 0, mesg_size: msize, level: lev, facility: fac, tv };
        self.print_record(&rec);
    }
}

// ---------------------------------------------------------------- impressão

fn get_subsys_delimiter(r: &Rec, start: usize, size: usize) -> Option<usize> {
    let mut p = start;
    let mut sz = size;
    while sz > 0 {
        let d = (p..p + sz).find(|&i| r.at(i) == b':')?;
        sz -= d - p + 1;
        // como no C: o espaço depois do ':' não pode ser o último caractere
        if sz > 1 {
            let n = r.at(d + 1);
            if n == b' ' || n == b'\t' {
                return Some(d + 2);
            }
        }
        p = d + 1;
    }
    None
}

impl Ctl {
    fn record_time_tv(&self, r: &Rec) -> (i64, i64) {
        let mut s = self.boot_sec + self.suspended + r.tv.0;
        let mut u = self.boot_usec + r.tv.1;
        while u >= 1_000_000 {
            s += 1;
            u -= 1_000_000;
        }
        (s, u)
    }

    fn accept_record(&self, r: &Rec) -> bool {
        if self.fltr_lev && (r.facility < 0 || !(0..8).contains(&r.level) || !self.levels[r.level as usize]) {
            return false;
        }
        if self.fltr_fac && (r.facility < 0 || !self.facilities[r.facility as usize]) {
            return false;
        }
        if self.since != 0 || self.until != 0 {
            let t = (self.boot_us_fine + r.tv.0 * 1_000_000 + r.tv.1) as i128;
            if self.since != 0 && (self.since as i128) > t {
                return false;
            }
            if self.until != 0 && (self.until as i128) <= t {
                return false;
            }
        }
        true
    }

    fn count_delta(&mut self, r: &Rec) -> f64 {
        let mut d = 0.0;
        if self.lasttime != (0, 0) {
            d = (r.tv.0 - self.lasttime.0) as f64 + (r.tv.1 - self.lasttime.1) as f64 / 1_000_000.0;
        }
        self.lasttime = r.tv;
        d
    }

    fn print_record(&mut self, r: &Rec) {
        if !self.accept_record(r) {
            return;
        }
        if r.mesg_size == 0 {
            if !self.json {
                self.out.c(b'\n');
            }
            return;
        }
        if self.json {
            if !self.jready {
                self.jready = true;
                self.j = Json::default();
                self.j_open(None, b'o');
                self.j_open(Some("dmesg"), b'a');
            }
            self.j_open(None, b'o');
        }
        let mut fpbuf = String::new();
        let mut tsbuf = String::new();
        let mut timebreak = false;
        if self.raw {
            let pri = r.facility | r.level;
            tsbuf = format!("<{}>[{:5}.{:06}] ", pri, r.tv.0, r.tv.1);
            self.indent = tsbuf.len();
        } else {
            if self.decode && (0..8).contains(&r.level) && r.facility >= 0 && (r.facility as usize) < FAC_NAMES.len() {
                fpbuf = format!("{:<6}:{:<6}: ", FAC_NAMES[r.facility as usize], LEV_NAMES[r.level as usize]);
            }
            match self.time_fmt {
                Tf::None => self.indent = 0,
                Tf::Ctime => {
                    let t = self.record_time_tv(r);
                    tsbuf = format!("[{}] ", timefmt::strftime_local("%a %b %e %H:%M:%S %Y", t.0).0);
                }
                Tf::CtimeDelta => {
                    let t = self.record_time_tv(r);
                    let d = self.count_delta(r);
                    tsbuf = format!("[{} <{:12.6}>] ", timefmt::strftime_local("%a %b %e %H:%M:%S %Y", t.0).0, d);
                }
                Tf::Delta => {
                    let d = self.count_delta(r);
                    tsbuf = format!("[<{:12.6}>] ", d);
                }
                Tf::Reltime => {
                    let t = self.record_time_tv(r);
                    let (s, tm) = timefmt::strftime_local("%b%e %H:%M", t.0);
                    let d = self.count_delta(r);
                    let cur = (tm.tm_min, tm.tm_hour, tm.tm_yday);
                    if cur != self.lasttm {
                        timebreak = true;
                        tsbuf = format!("[{}] ", s);
                    } else if d < 10.0 {
                        tsbuf = format!("[  {}] ", timefmt::plus_f(d, 8));
                    } else {
                        tsbuf = format!("[ {}] ", timefmt::plus_f(d, 9));
                    }
                    self.lasttm = cur;
                }
                Tf::Time => {
                    tsbuf = if self.json {
                        format!("{:5}.{:06}", r.tv.0, r.tv.1)
                    } else {
                        format!("[{:5}.{:06}] ", r.tv.0, r.tv.1)
                    };
                }
                Tf::TimeDelta => {
                    let d = self.count_delta(r);
                    tsbuf = format!("[{:5}.{:06} <{:12.6}>] ", r.tv.0, r.tv.1, d);
                }
                Tf::Iso => {
                    let t = self.record_time_tv(r);
                    tsbuf = format!("{} ", timefmt::iso(t.0, t.1));
                }
            }
            if self.time_fmt != Tf::None {
                self.indent = tsbuf.len();
            }
            self.indent += fpbuf.len();
        }

        // força o prefixo em cada linha (só nos registros do /dev/kmsg, como no C)
        let mut lines: Vec<(usize, usize)> = Vec::new();
        if self.force_prefix && self.method == Method::Kmsg {
            let mut s = r.mesg;
            let endm = r.mesg + r.mesg_size;
            while s < endm {
                while s < endm && r.at(s) == b'\n' {
                    s += 1;
                }
                if s >= endm {
                    break;
                }
                let e = (s..endm).find(|&i| r.at(i) == b'\n').unwrap_or(endm);
                lines.push((s, e - s));
                s = e;
            }
            if lines.is_empty() {
                self.done_record();
                return;
            }
        } else {
            lines.push((r.mesg, r.mesg_size));
        }

        let nlines = lines.len();
        for (li, (mut line, mut msize)) in lines.into_iter().enumerate() {
            if li > 0 {
                self.out.c(b'\n');
            }
            if !fpbuf.is_empty() {
                if self.json {
                    let f = FAC_NAMES[r.facility as usize];
                    let l = LEV_NAMES[r.level as usize];
                    self.j_value_s("fac", f.as_bytes());
                    self.j_value_s("pri", l.as_bytes());
                } else {
                    self.out.s(&fpbuf);
                }
            } else if self.json && r.level > -1 && r.facility > -1 && (r.facility as usize) < FAC_NAMES.len() {
                let v = (r.facility | r.level).to_string();
                self.j_value_raw("pri", &v);
            }
            if !tsbuf.is_empty() {
                if self.color {
                    self.out.s(if timebreak { C_TIMEBREAK } else { C_TIME });
                }
                if self.json {
                    self.j_value_raw("time", &tsbuf);
                } else {
                    self.out.s(&tsbuf);
                }
                if self.color {
                    self.out.s(C_RESET);
                }
            }
            let ind = self.indent;
            if self.color {
                if let Some(d) = get_subsys_delimiter(r, line, msize) {
                    self.out.s(C_SUBSYS);
                    self.safe_fwrite(r.buf, line, d - line, ind);
                    self.out.s(C_RESET);
                    msize -= d - line;
                    line = d;
                }
                let mut id = match r.level {
                    1 => Some(C_ALERT),
                    2 => Some(C_CRIT),
                    3 => Some(C_ERR),
                    4 => Some(C_WARN),
                    _ => None,
                };
                if id.is_none() {
                    let m: Vec<u8> = (line..line + msize).map(|i| r.at(i)).collect();
                    if m.windows(11).any(|w| w == b"segfault at") {
                        id = Some(C_SEGFAULT);
                    }
                }
                if let Some(c) = id {
                    self.out.s(c);
                }
                self.safe_fwrite(r.buf, line, msize, ind);
                if id.is_some() {
                    self.out.s(C_RESET);
                }
            } else if self.json {
                // o C usa a string até o primeiro NUL (no modo syslog isso vai até o fim do buffer)
                let s: &[u8] = if line < r.buf.len() { &r.buf[line..] } else { &[] };
                self.j_value_s("msg", s);
            } else {
                self.safe_fwrite(r.buf, line, msize, ind);
            }
            let _ = nlines;
        }
        self.done_record();
    }

    fn done_record(&mut self) {
        if self.json {
            self.j_close(b'o');
        } else {
            self.out.c(b'\n');
        }
    }
}

// ---------------------------------------------------------------- leitura

impl Ctl {
    fn read_syslog_buffer(&mut self) -> Result<Vec<u8>, i32> {
        if self.bufsize == 0 {
            // como o C: pergunta o tamanho do buffer do kernel (SYSLOG_ACTION_SIZE_BUFFER)
            let n = unsafe { libc::klogctl(10, std::ptr::null_mut(), 0) };
            if n > 0 {
                self.bufsize = n as u32;
            }
        }
        if self.bufsize != 0 {
            let sz = self.bufsize as usize + 8;
            let mut buf = vec![0u8; sz];
            let rc = unsafe { libc::klogctl(self.action, buf.as_mut_ptr() as *mut libc::c_char, sz as i32) };
            if rc < 0 {
                return Err(errno());
            }
            buf.truncate(rc as usize);
            Ok(buf)
        } else {
            let mut sz: usize = 16392;
            let mut buf;
            let mut rc;
            loop {
                buf = vec![0u8; sz];
                rc = unsafe { libc::klogctl(ACT_READ_ALL, buf.as_mut_ptr() as *mut libc::c_char, sz as i32) };
                if rc < 0 {
                    return Err(errno());
                }
                if rc as usize != sz || sz > (1 << 28) {
                    break;
                }
                sz *= 4;
            }
            if rc > 0 && self.action == ACT_READ_CLEAR {
                rc = unsafe { libc::klogctl(ACT_READ_CLEAR, buf.as_mut_ptr() as *mut libc::c_char, sz as i32) };
                if rc < 0 {
                    return Err(errno());
                }
            }
            buf.truncate(rc as usize);
            Ok(buf)
        }
    }

    fn read_file(&mut self) -> Mapeado {
        let name = self.filename.clone().unwrap();
        let c = CString::new(name.clone()).unwrap_or_default();
        let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY) };
        if fd < 0 {
            err(&format!("cannot open {}", name), errno());
        }
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        if unsafe { libc::fstat(fd, &mut st) } != 0 {
            err(&format!("stat of {} failed", name), errno());
        }
        let size = st.st_size as usize;
        let p = unsafe { libc::mmap(std::ptr::null_mut(), size, libc::PROT_READ, libc::MAP_PRIVATE, fd, 0) };
        if p == libc::MAP_FAILED {
            err(&format!("cannot mmap: {}", name), errno());
        }
        unsafe {
            libc::close(fd);
        }
        self.mmap_base = Some((p as usize, size));
        Mapeado { p: p as *const u8, len: size }
    }

    /// Como o C (que desmapeia o arquivo do -F aos poucos): devolve ao kernel as páginas já
    /// lidas, pra memória não crescer com o tamanho do arquivo. O mapeamento continua válido.
    fn liberar_lido(&mut self, ate: usize) {
        let Some((base, len)) = self.mmap_base else { return };
        const PASSO: usize = 64 << 10;
        let ate = ate.min(len) & !(4096 - 1);
        if ate >= self.mmap_liberado + PASSO {
            unsafe {
                libc::madvise((base + self.mmap_liberado) as *mut libc::c_void, ate - self.mmap_liberado, libc::MADV_DONTNEED);
            }
            self.mmap_liberado = ate;
        }
    }
}

/// Arquivo do -F mapeado na memória (só leitura); desmapeia no fim.
struct Mapeado {
    p: *const u8,
    len: usize,
}

impl std::ops::Deref for Mapeado {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        if self.len == 0 {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(self.p, self.len) }
        }
    }
}

impl Drop for Mapeado {
    fn drop(&mut self) {
        if self.len > 0 {
            unsafe {
                libc::munmap(self.p as *mut libc::c_void, self.len);
            }
        }
    }
}

struct Kmsg {
    fd: i32,
    buf: Vec<u8>,
}

impl Kmsg {
    fn read_one(&mut self) -> isize {
        loop {
            let n = unsafe { libc::read(self.fd, self.buf.as_mut_ptr() as *mut libc::c_void, self.buf.len() - 1) };
            if n < 0 && errno() == libc::EPIPE {
                continue;
            }
            return n;
        }
    }
}

fn init_kmsg(ctl: &mut Ctl) -> Option<(Kmsg, isize)> {
    let mut mode = libc::O_RDONLY;
    if !ctl.follow {
        mode |= libc::O_NONBLOCK;
    } else {
        ctl.out.line = true;
    }
    let fd = unsafe { libc::open(c"/dev/kmsg".as_ptr(), mode) };
    if fd < 0 {
        return None;
    }
    unsafe {
        libc::lseek(fd, 0, if ctl.end { libc::SEEK_END } else { libc::SEEK_DATA });
    }
    let mut k = Kmsg { fd, buf: vec![0u8; 8192] };
    let first = k.read_one();
    if first < 0 {
        unsafe { libc::close(fd) };
        return None;
    }
    Some((k, first))
}

fn pager_redirect(ctl: &mut Ctl) {
    if unsafe { libc::isatty(1) } == 0 {
        return;
    }
    let pager = std::env::var("PAGER").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "less".into());
    if pager == "cat" {
        return;
    }
    let mut fds = [0i32; 2];
    if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
        return;
    }
    let mut cmd = std::process::Command::new("/bin/sh");
    cmd.arg("-c").arg(&pager);
    if std::env::var_os("LESS").is_none() {
        cmd.env("LESS", "FRSX");
    }
    if std::env::var_os("LV").is_none() {
        cmd.env("LV", "-c");
    }
    use std::os::unix::io::FromRawFd;
    cmd.stdin(unsafe { std::process::Stdio::from_raw_fd(fds[0]) });
    match cmd.spawn() {
        Ok(child) => {
            unsafe {
                libc::dup2(fds[1], 1);
                if libc::isatty(2) != 0 {
                    libc::dup2(fds[1], 2);
                }
                libc::close(fds[1]);
            }
            PAGER_PID.store(child.id() as i32, std::sync::atomic::Ordering::SeqCst);
            let _ = ctl;
        }
        Err(_) => unsafe {
            libc::close(fds[0]);
            libc::close(fds[1]);
        },
    }
}

static PAGER_PID: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

fn pager_close(ctl: &mut Ctl) {
    let pid = PAGER_PID.load(std::sync::atomic::Ordering::SeqCst);
    if pid > 0 {
        ctl.out.flush();
        unsafe {
            libc::close(1);
            libc::close(2);
            let mut st = 0;
            libc::waitpid(pid, &mut st, 0);
        }
    }
}

fn main() {
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
        libc::setlocale(libc::LC_ALL, c"".as_ptr());
    }
    let utf8 = unsafe {
        let cs = libc::nl_langinfo(libc::CODESET);
        !cs.is_null() && std::ffi::CStr::from_ptr(cs).to_bytes() == b"UTF-8"
    };
    let mut ctl = Ctl {
        action: ACT_READ_ALL,
        method: Method::Kmsg,
        bufsize: 0,
        mmap_base: None,
        mmap_liberado: 0,
        filename: None,
        time_fmt: Tf::Time,
        follow: false,
        end: false,
        raw: false,
        noesc: false,
        fltr_lev: false,
        fltr_fac: false,
        decode: false,
        pager: false,
        color: false,
        json: false,
        force_prefix: false,
        levels: [false; 8],
        facilities: [false; 13],
        since: 0,
        until: 0,
        console_level: 0,
        boot_sec: 0,
        boot_usec: 0,
        boot_us_fine: 0,
        suspended: 0,
        lasttime: (0, 0),
        lasttm: (0, 0, 0),
        indent: 0,
        jready: false,
        j: Json::default(),
        out: Out::new(),
        utf8,
    };
    let args: Vec<String> = std::env::args().collect();
    opts::parse(&mut ctl, &args);

    match ctl.action {
        ACT_READ_ALL | ACT_READ_CLEAR => {
            let mut kmsg = None;
            if ctl.method == Method::Kmsg {
                match init_kmsg(&mut ctl) {
                    Some(k) => kmsg = Some(k),
                    None => ctl.method = Method::Syslog,
                }
            }
            if ctl.raw && ctl.method != Method::Kmsg && (ctl.fltr_lev || ctl.fltr_fac) {
                errx("--raw can be used together with --level or --facility only when reading messages from /dev/kmsg");
            }
            if ctl.pager {
                pager_redirect(&mut ctl);
            }
            let mut failed: Option<i32> = None;
            match ctl.method {
                Method::Kmsg => {
                    let (mut k, mut sz) = kmsg.take().unwrap();
                    while sz > 0 {
                        let rec = k.buf[..sz as usize].to_vec();
                        ctl.process_kmsg_record(&rec);
                        if ctl.follow {
                            ctl.out.flush();
                        }
                        sz = k.read_one();
                    }
                    if ctl.action == ACT_READ_CLEAR {
                        if unsafe { libc::klogctl(ACT_CLEAR, std::ptr::null_mut(), 0) } < 0 {
                            ctl.out.flush();
                            err("clear kernel buffer failed", errno());
                        }
                    }
                }
                Method::Mmap => {
                    let buf = ctl.read_file();
                    if !buf.is_empty() {
                        ctl.print_syslog_buffer(&buf);
                    }
                }
                Method::Syslog => match ctl.read_syslog_buffer() {
                    Ok(buf) => {
                        if !buf.is_empty() {
                            ctl.print_syslog_buffer(&buf);
                        }
                    }
                    Err(e) => failed = Some(e),
                },
            }
            if let Some(e) = failed {
                ctl.out.flush();
                err("read kernel buffer failed", e);
            }
            if ctl.json && ctl.jready {
                ctl.j_close(b'a');
                ctl.j_close(b'o');
            }
            ctl.out.flush();
            pager_close(&mut ctl);
        }
        ACT_CLEAR => {
            if unsafe { libc::klogctl(ACT_CLEAR, std::ptr::null_mut(), 0) } < 0 {
                err("clear kernel buffer failed", errno());
            }
        }
        ACT_CONSOLE_OFF | ACT_CONSOLE_ON => {
            if unsafe { libc::klogctl(ctl.action, std::ptr::null_mut(), 0) } < 0 {
                err("klogctl failed", errno());
            }
        }
        ACT_CONSOLE_LEVEL => {
            if unsafe { libc::klogctl(ctl.action, std::ptr::null_mut(), ctl.console_level) } < 0 {
                err("klogctl failed", errno());
            }
        }
        _ => errx("unsupported command"),
    }
    let _ = (ACT_CLOSE, ACT_SIZE_BUFFER);
    sair(0);
}
