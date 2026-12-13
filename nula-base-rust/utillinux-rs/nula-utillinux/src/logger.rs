//! logger(1) do util-linux (misc-utils/logger.c, BSD-4-Clause-UC), em Rust.
//!
//! Segue o 2.41.4 (o do Void, que vem sem systemd: não há --journald nem sd_booted()).
//! Diferenças pro 2.39 seguidas com NULA_UL_COMPAT=2.39: o aviso do --file com mensagem e o
//! limite do -S na leitura do prefixo <PRI> do --prio-prefix.
//!
//! Feito aqui: socket Unix (-u, ou /dev/log), -d/-T, -i/--id, -t, -p, -s, -f, -e, -S, --no-act,
//! --octet-count, --prio-prefix, --rfc3164, --rfc5424[=notime,notq,nohost], --msgid, --sd-id,
//! --sd-param, --socket-errors. Vai pro C, com os mesmos argumentos: -n/--server (rede), -h, -V,
//! locale traduzido, -S 0 (o C fica em laço sem fim) ou maior que 256 MiB, e quando o nome do
//! usuário (tag padrão) não está no /etc/passwd (o C perguntaria ao NSS).

use crate::comum::{eprint_bytes, errno, fim, short_name, warn, warnx, Out};
use crate::gnu_getopt::{Getopt, LongOpt, NO, OPT, REQ};

const TYPE_UDP: i32 = 1 << 1;
const TYPE_TCP: i32 = 1 << 2;

const OPT_PRIO_PREFIX: i32 = 128;
const OPT_JOURNALD: i32 = 129;
const OPT_RFC3164: i32 = 130;
const OPT_RFC5424: i32 = 131;
const OPT_SOCKET_ERRORS: i32 = 132;
const OPT_MSGID: i32 = 133;
const OPT_NOACT: i32 = 134;
const OPT_ID: i32 = 135;
const OPT_SD_ID: i32 = 136;
const OPT_SD_PARAM: i32 = 137;
const OPT_OCTET_COUNT: i32 = 138;

#[derive(Clone, Copy, PartialEq)]
enum Fmt {
    Nenhum,
    Local,
    R3164,
    R5424,
}

type Sds = Vec<(Vec<u8>, Vec<Vec<u8>>)>;

struct Ctl {
    prog: Vec<u8>,
    out: Out,
    fd: i32,
    pri: i32,
    pid: i32,
    hdr: Vec<u8>,
    tag: Vec<u8>,
    msgid: Option<Vec<u8>>,
    unix_socket: Vec<u8>,
    socket_type: i32,
    max: usize,
    user_sds: Sds,
    reserved_sds: Sds,
    fmt: Fmt,
    unix_socket_errors: bool,
    noact: bool,
    prio_prefix: bool,
    stderr_printout: bool,
    r5424_time: bool,
    r5424_tq: bool,
    r5424_host: bool,
    skip_empty: bool,
    octet_count: bool,
    // stdin com buffer (getchar)
    ibuf: Vec<u8>,
    ipos: usize,
    ilen: usize,
    ieof: bool,
}

fn errx(ctl: &mut Ctl, msg: &[u8]) -> ! {
    warnx(&ctl.prog, msg);
    let p = ctl.prog.clone();
    fim(&mut ctl.out, &p, 1, 1)
}

fn err(ctl: &mut Ctl, msg: &[u8], e: i32) -> ! {
    warn(&ctl.prog, msg, e);
    let p = ctl.prog.clone();
    fim(&mut ctl.out, &p, 1, 1)
}

// nomes do <syslog.h> (SYSLOG_NAMES), na ordem da glibc
const PRIORIDADES: [(&[u8], i32); 12] = [
    (b"alert", 1),
    (b"crit", 2),
    (b"debug", 7),
    (b"emerg", 0),
    (b"err", 3),
    (b"error", 3),
    (b"info", 6),
    (b"none", 0x10),
    (b"notice", 5),
    (b"panic", 0),
    (b"warn", 4),
    (b"warning", 4),
];
const FACILIDADES: [(&[u8], i32); 22] = [
    (b"auth", 4 << 3),
    (b"authpriv", 10 << 3),
    (b"cron", 9 << 3),
    (b"daemon", 3 << 3),
    (b"ftp", 11 << 3),
    (b"kern", 0),
    (b"lpr", 6 << 3),
    (b"mail", 2 << 3),
    (b"mark", 24 << 3),
    (b"news", 7 << 3),
    (b"security", 4 << 3),
    (b"syslog", 5 << 3),
    (b"user", 1 << 3),
    (b"uucp", 8 << 3),
    (b"local0", 16 << 3),
    (b"local1", 17 << 3),
    (b"local2", 18 << 3),
    (b"local3", 19 << 3),
    (b"local4", 20 << 3),
    (b"local5", 21 << 3),
    (b"local6", 22 << 3),
    (b"local7", 23 << 3),
];

fn decode(name: &[u8], tab: &[(&[u8], i32)]) -> i32 {
    if name.is_empty() {
        return -1;
    }
    if name[0].is_ascii_digit() {
        // strtol base 10 até o fim, sem estouro
        if !name.iter().all(|c| c.is_ascii_digit()) {
            return -1;
        }
        let Ok(n) = std::str::from_utf8(name).unwrap_or("x").parse::<i64>() else { return -1 };
        if n > i32::MAX as i64 {
            // strtol cabe num long; o int trunca, mas nenhum valor da tabela casa
            let t = n as i32;
            return if tab.iter().any(|(_, v)| *v == t) { t } else { -1 };
        }
        let n = n as i32;
        return if tab.iter().any(|(_, v)| *v == n) { n } else { -1 };
    }
    for (nome, v) in tab {
        if nome.eq_ignore_ascii_case(name) {
            return *v;
        }
    }
    -1
}

fn pencode(ctl: &mut Ctl, s: &[u8]) -> i32 {
    let (mut facility, nivel) = match s.iter().position(|&c| c == b'.') {
        Some(k) => {
            let f = decode(&s[..k], &FACILIDADES);
            if f < 0 {
                errx(ctl, &[b"unknown facility name: ".as_slice(), &s[..k]].concat());
            }
            (f, &s[k + 1..])
        }
        None => (1 << 3, s),
    };
    let level = decode(nivel, &PRIORIDADES);
    if level < 0 {
        errx(ctl, &[b"unknown priority name: ".as_slice(), nivel].concat());
    }
    if facility == 0 {
        facility = 1 << 3;
    }
    (level & 7) | (facility & 0x3f8)
}

fn ul_strchr_escaped(s: &[u8], ini: usize, c: u8) -> Option<usize> {
    let mut esc = false;
    for (k, &ch) in s.iter().enumerate().skip(ini) {
        if !esc && ch == b'\\' {
            esc = true;
            continue;
        }
        if ch == c && (!esc || c == b'\\') {
            return Some(k);
        }
        esc = false;
    }
    None
}

fn valid_sd_param(s: &[u8]) -> bool {
    let eq = s.iter().position(|&c| c == b'=');
    let qm1 = s.iter().position(|&c| c == b'"');
    let qm2 = qm1.and_then(|q| ul_strchr_escaped(s, q + 1, b'"'));
    let (Some(eq), Some(qm1), Some(qm2)) = (eq, qm1, qm2) else { return false };
    // ']' precisa de escape
    let mut p = qm1 + 1;
    while p < s.len() {
        let Some(k) = s[p..].iter().position(|&c| c == b']').map(|k| k + p) else { break };
        if k > qm2 || Some(k) == ul_strchr_escaped(s, p, b']') {
            return false;
        }
        p = k + 1;
    }
    // '\' só antes de [ ] " \
    let mut p = qm1 + 1;
    while p < s.len() {
        let Some(k) = s[p..].iter().position(|&c| c == b'\\').map(|k| k + p) else { break };
        let prox = s.get(k + 1).copied().unwrap_or(0);
        // strchr("[]\"\\", 0) acha o fim da string: barra no fim passa
        if !(prox == 0 || b"[]\"\\".contains(&prox)) {
            return false;
        }
        p = k + 1;
        if s.get(p) == Some(&b'\\') {
            p += 1;
        }
    }
    eq > 0 && eq < qm1 && eq + 1 == qm1 && qm1 < qm2 && qm2 + 1 == s.len()
}

fn valid_sd_id(s: &[u8]) -> bool {
    let at = s.iter().position(|&c| c == b'@');
    if at.is_none() && (s == b"timeQuality" || s == b"origin" || s == b"meta") {
        return true;
    }
    let Some(at) = at else { return false };
    if at == 0 || at + 1 >= s.len() {
        return false;
    }
    let mut p = at + 1;
    while p < s.len() {
        // isdigit_strend
        let mut e = p;
        while e < s.len() && s[e].is_ascii_digit() {
            e += 1;
        }
        if e > p && e == s.len() {
            break;
        }
        if e == p || e >= s.len() || s[e] != b'.' || e + 1 >= s.len() {
            return false;
        }
        p = e + 1;
    }
    for &c in &s[..at] {
        if c == b'[' || c == b'=' || c == b'"' || c == b'@' {
            return false;
        }
        if c == b' ' || c == b'\t' || c < 0x20 || c == 0x7f {
            return false;
        }
    }
    true
}

fn tem_sd(ls: &Sds, id: &[u8]) -> bool {
    ls.iter().any(|(i, _)| i == id)
}

fn sd_string(ls: &Sds) -> Option<Vec<u8>> {
    let mut r: Option<Vec<u8>> = None;
    for (id, ps) in ls {
        if ps.is_empty() {
            continue;
        }
        let mut one = b"[".to_vec();
        one.extend_from_slice(id);
        one.push(b' ');
        one.extend_from_slice(&ps.join(&b' '));
        one.push(b']');
        r = Some(match r {
            Some(mut a) => {
                a.extend_from_slice(&one);
                a
            }
            None => one,
        });
    }
    r
}

fn gethostname() -> Option<Vec<u8>> {
    let mut b = [0u8; 65];
    if unsafe { libc::gethostname(b.as_mut_ptr() as *mut libc::c_char, 65) } != 0 {
        return None;
    }
    b[64] = 0;
    let n = b.iter().position(|&c| c == 0).unwrap_or(64);
    Some(b[..n].to_vec())
}

fn agora(ctl: &mut Ctl) -> (libc::timeval, libc::tm) {
    let mut tv: libc::timeval = unsafe { std::mem::zeroed() };
    if unsafe { libc::gettimeofday(&mut tv, std::ptr::null_mut()) } == -1 {
        let e = errno();
        err(ctl, b"gettimeofday() failed", e);
    }
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let ok = !unsafe { libc::localtime_r(&tv.tv_sec, &mut tm) }.is_null();
    if !ok && ctl.fmt == Fmt::R5424 {
        let e = errno();
        err(ctl, b"localtime() failed", e);
    }
    (tv, tm)
}

fn rfc3164_time(ctl: &mut Ctl) -> Vec<u8> {
    const MESES: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (_, tm) = agora(ctl);
    format!(
        "{} {:2} {:02}:{:02}:{:02}",
        MESES.get(tm.tm_mon as usize).copied().unwrap_or("Jan"),
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec
    )
    .into_bytes()
}

impl Ctl {
    fn header(&mut self) {
        let pidtxt: Vec<u8> = if self.pid != 0 { format!("[{}]", self.pid).into_bytes() } else { Vec::new() };
        match self.fmt {
            Fmt::R3164 => {
                let host = match gethostname() {
                    Some(mut h) => {
                        if let Some(k) = h.iter().position(|&c| c == b'.') {
                            h.truncate(k);
                        }
                        h
                    }
                    None => b"-".to_vec(),
                };
                let t = rfc3164_time(self);
                let mut h = format!("<{}>", self.pri).into_bytes();
                h.extend_from_slice(&t[..t.len().min(15)]);
                h.push(b' ');
                h.extend_from_slice(&host);
                h.push(b' ');
                h.extend_from_slice(&self.tag[..self.tag.len().min(200)]);
                h.extend_from_slice(&pidtxt);
                h.extend_from_slice(b": ");
                self.hdr = h;
            }
            Fmt::R5424 => self.header5424(),
            _ => {
                let t = rfc3164_time(self);
                let mut h = format!("<{}>", self.pri).into_bytes();
                h.extend_from_slice(&t);
                h.push(b' ');
                h.extend_from_slice(&self.tag);
                h.extend_from_slice(&pidtxt);
                h.extend_from_slice(b": ");
                self.hdr = h;
            }
        }
    }

    fn header5424(&mut self) {
        let msgid = self.msgid.clone().unwrap_or_else(|| b"-".to_vec());
        let time: Vec<u8> = if self.r5424_time {
            let (tv, tm) = agora(self);
            let off = tm.tm_gmtoff;
            let (s, a) = if off < 0 { ('-', -off) } else { ('+', off) };
            format!(
                "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:06}{}{:02}:{:02}",
                tm.tm_year as i64 + 1900,
                tm.tm_mon + 1,
                tm.tm_mday,
                tm.tm_hour,
                tm.tm_min,
                tm.tm_sec,
                tv.tv_usec,
                s,
                a / 3600,
                (a / 60) % 60
            )
            .into_bytes()
        } else {
            b"-".to_vec()
        };
        let host = if self.r5424_host {
            let h = gethostname().unwrap_or_else(|| b"-".to_vec());
            if h.len() > 255 {
                errx(self, &[b"hostname '".as_slice(), &h, b"' is too long"].concat());
            }
            h
        } else {
            b"-".to_vec()
        };
        if self.tag.len() > 48 {
            let t = self.tag.clone();
            errx(self, &[b"tag '".as_slice(), &t, b"' is too long"].concat());
        }
        let procid = if self.pid != 0 { self.pid.to_string().into_bytes() } else { b"-".to_vec() };
        if self.r5424_tq && !tem_sd(&self.reserved_sds, b"timeQuality") {
            let mut ps = vec![b"tzKnown=\"1\"".to_vec()];
            // ntp_gettime(): adjtimex sem mudar nada
            let mut tx: libc::timex = unsafe { std::mem::zeroed() };
            let st = unsafe { libc::adjtimex(&mut tx) };
            if st == libc::TIME_OK {
                ps.push(b"isSynced=\"1\"".to_vec());
                ps.push(format!("syncAccuracy=\"{}\"", tx.maxerror).into_bytes());
            } else {
                ps.push(b"isSynced=\"0\"".to_vec());
            }
            self.reserved_sds.push((b"timeQuality".to_vec(), ps));
        }
        let sys = if self.reserved_sds.is_empty() { None } else { sd_string(&self.reserved_sds) };
        let usr = if self.user_sds.is_empty() { None } else { sd_string(&self.user_sds) };
        let sd = match (sys, usr) {
            (Some(mut a), Some(b)) => {
                a.extend_from_slice(&b);
                a
            }
            (Some(a), None) | (None, Some(a)) => a,
            (None, None) => b"-".to_vec(),
        };
        let mut h = format!("<{}>1 ", self.pri).into_bytes();
        for (k, parte) in [&time, &host, &self.tag, &procid, &msgid, &sd].iter().enumerate() {
            if k > 0 {
                h.push(b' ');
            }
            h.extend_from_slice(parte);
        }
        h.push(b' ');
        self.hdr = h;
    }

    fn unix_socket(&mut self) -> i32 {
        let path = self.unix_socket.clone();
        let mut sa: libc::sockaddr_un = unsafe { std::mem::zeroed() };
        if path.len() >= sa.sun_path.len() {
            errx(self, &[b"openlog ".as_slice(), &path, b": pathname too long"].concat());
        }
        sa.sun_family = libc::AF_UNIX as libc::sa_family_t;
        for (k, &c) in path.iter().enumerate() {
            sa.sun_path[k] = c as libc::c_char;
        }
        let mut tipo = -1;
        let mut fd = -1;
        let mut achou = false;
        for i in [2, 1] {
            let mut st = -1;
            if i == 2 && self.socket_type & TYPE_UDP != 0 {
                st = libc::SOCK_DGRAM;
                tipo = TYPE_UDP;
            }
            if i == 1 && self.socket_type & TYPE_TCP != 0 {
                st = libc::SOCK_STREAM;
                tipo = TYPE_TCP;
            }
            if st == -1 {
                continue;
            }
            fd = unsafe { libc::socket(libc::AF_UNIX, st, 0) };
            if fd == -1 {
                continue;
            }
            let r = unsafe { libc::connect(fd, &sa as *const libc::sockaddr_un as *const libc::sockaddr, std::mem::size_of::<libc::sockaddr_un>() as u32) };
            if r == -1 {
                let e = errno();
                unsafe { libc::close(fd) };
                unsafe { *libc::__errno_location() = e };
                fd = -1;
                continue;
            }
            achou = true;
            break;
        }
        if !achou {
            if self.unix_socket_errors {
                let e = errno();
                err(self, &[b"socket ".as_slice(), &path].concat(), e);
            }
            return -1;
        }
        if tipo > 0 && tipo != self.socket_type {
            self.socket_type = tipo;
        }
        fd
    }

    fn reopen(&mut self) {
        if self.fd != -1 {
            unsafe { libc::close(self.fd) };
        }
        self.fd = -1;
        self.fd = self.unix_socket();
    }

    fn write_output(&mut self, msg: &[u8]) {
        if !self.noact && self.fd < 0 {
            self.reopen();
        }
        let mut partes: Vec<Vec<u8>> = Vec::with_capacity(4);
        if self.octet_count {
            partes.push(format!("{} ", self.hdr.len() + msg.len()).into_bytes());
        }
        partes.push(self.hdr.clone());
        partes.push(msg.to_vec());
        if !self.noact && self.fd >= 0 {
            if self.socket_type == TYPE_TCP && !self.octet_count {
                partes.push(b"\n".to_vec());
            }
            let iov: Vec<libc::iovec> =
                partes.iter().map(|p| libc::iovec { iov_base: p.as_ptr() as *mut libc::c_void, iov_len: p.len() }).collect();
            let mut m: libc::msghdr = unsafe { std::mem::zeroed() };
            m.msg_iov = iov.as_ptr() as *mut libc::iovec;
            m.msg_iovlen = iov.len();
            // SCM_CREDENTIALS com o --id de outro processo (só root)
            const ESP: usize = 32; // CMSG_SPACE(sizeof(struct ucred))
            let mut cbuf = [0u64; ESP / 8];
            let me = unsafe { libc::getpid() };
            if self.pid != 0 && self.pid != me && unsafe { libc::geteuid() } == 0 && unsafe { libc::kill(self.pid, 0) } == 0 {
                m.msg_control = cbuf.as_mut_ptr() as *mut libc::c_void;
                m.msg_controllen = ESP;
                unsafe {
                    let c = libc::CMSG_FIRSTHDR(&m);
                    (*c).cmsg_len = libc::CMSG_LEN(std::mem::size_of::<libc::ucred>() as u32) as usize;
                    (*c).cmsg_level = libc::SOL_SOCKET;
                    (*c).cmsg_type = libc::SCM_CREDENTIALS;
                    let cred = libc::CMSG_DATA(c) as *mut libc::ucred;
                    (*cred).pid = self.pid;
                }
            }
            if unsafe { libc::sendmsg(self.fd, &m, libc::MSG_NOSIGNAL) } < 0 {
                self.reopen();
                if unsafe { libc::sendmsg(self.fd, &m, libc::MSG_NOSIGNAL) } < 0 {
                    let e = errno();
                    warn(&self.prog, b"send message failed", e);
                }
            }
        }
        if self.stderr_printout {
            if partes.last().and_then(|p| p.first()).copied().unwrap_or(0) != b'\n' {
                partes.push(b"\n".to_vec());
            }
            let iov: Vec<libc::iovec> =
                partes.iter().map(|p| libc::iovec { iov_base: p.as_ptr() as *mut libc::c_void, iov_len: p.len() }).collect();
            unsafe { libc::writev(2, iov.as_ptr(), iov.len() as i32) };
        }
    }

    fn command_line(&mut self, args: &[Vec<u8>]) {
        let max = self.max as isize;
        let mut buf: Vec<u8> = Vec::with_capacity(self.max.min(1 << 20) + 1);
        for a in args {
            let a = a.split(|&c| c == 0).next().unwrap_or(&[]);
            let len = a.len() as isize;
            // endp = buf + max - 1; "endp < p + len"
            if max - 1 < buf.len() as isize + len && !buf.is_empty() {
                let b = std::mem::take(&mut buf);
                self.write_output(&b);
            }
            if max < len {
                let t = &a[..self.max];
                let t = t.to_vec();
                self.write_output(&t);
                continue;
            }
            if !buf.is_empty() {
                buf.push(b' ');
            }
            buf.extend_from_slice(a);
        }
        if !buf.is_empty() {
            self.write_output(&buf);
        }
    }

    fn getchar(&mut self) -> Option<u8> {
        if self.ipos < self.ilen {
            self.ipos += 1;
            return Some(self.ibuf[self.ipos - 1]);
        }
        if self.ieof {
            return None;
        }
        loop {
            let r = unsafe { libc::read(0, self.ibuf.as_mut_ptr() as *mut libc::c_void, self.ibuf.len()) };
            if r < 0 && errno() == libc::EINTR {
                continue;
            }
            if r <= 0 {
                self.ieof = true;
                return None;
            }
            self.ilen = r as usize;
            self.ipos = 1;
            return Some(self.ibuf[0]);
        }
    }

    fn stdin(&mut self, c239: bool) {
        let padrao = self.pri;
        let max = self.max;
        let mut buf: Vec<u8> = Vec::with_capacity(max.min(1 << 20) + 4);
        let mut c = self.getchar();
        while c.is_some() {
            buf.clear();
            if self.prio_prefix && c == Some(b'<') {
                let mut pri: i32 = 0;
                buf.push(b'<');
                loop {
                    if !c239 && buf.len() >= max {
                        break;
                    }
                    c = self.getchar();
                    match c {
                        Some(d) if d.is_ascii_digit() && pri <= 191 => {
                            buf.push(d);
                            pri = pri * 10 + (d - b'0') as i32;
                        }
                        _ => break,
                    }
                }
                if let Some(d) = c {
                    if d != b'\n' {
                        buf.push(d);
                    }
                }
                if c == Some(b'>') && (0..=191).contains(&pri) {
                    buf.clear();
                    if pri & 0x3f8 == 0 {
                        pri |= padrao & 0x3f8;
                    }
                    self.pri = pri;
                } else {
                    self.pri = padrao;
                }
                if c.is_some() && c != Some(b'\n') {
                    c = self.getchar();
                }
            }
            while let Some(d) = c {
                if d == b'\n' || buf.len() >= max {
                    break;
                }
                buf.push(d);
                c = self.getchar();
            }
            // o C escreve buf[i] = 0: um NUL lido corta a mensagem
            let fim_msg = buf.iter().position(|&x| x == 0).unwrap_or(buf.len());
            if !buf.is_empty() || !self.skip_empty {
                self.header();
                let m = buf[..fim_msg].to_vec();
                self.write_output(&m);
            }
            if c == Some(b'\n') {
                c = self.getchar();
            }
        }
    }
}

/// xgetlogin(): getpwuid(getuid()) pelo /etc/passwd. None = não achou (o C perguntaria ao NSS).
fn login() -> Option<Vec<u8>> {
    let uid = unsafe { libc::getuid() };
    let dados = std::fs::read("/etc/passwd").ok()?;
    for l in dados.split(|&c| c == b'\n') {
        let campos: Vec<&[u8]> = l.split(|&c| c == b':').collect();
        if campos.len() >= 3 && std::str::from_utf8(campos[2]).ok().and_then(|s| s.parse::<u32>().ok()) == Some(uid) {
            if !campos[0].is_empty() && !campos[0].starts_with(b"+") && !campos[0].starts_with(b"-") {
                return Some(campos[0].to_vec());
            }
            return None;
        }
    }
    None
}

pub fn main(mut argv: Vec<Vec<u8>>) -> i32 {
    let orig = argv.clone();
    let prog = short_name(&argv[0]);
    let c239 = std::env::var("NULA_UL_COMPAT").map(|v| v == "2.39").unwrap_or(false);
    let mut ctl = Ctl {
        prog: prog.clone(),
        out: Out::new(),
        fd: -1,
        pri: (1 << 3) | 5,
        pid: 0,
        hdr: Vec::new(),
        tag: Vec::new(),
        msgid: None,
        unix_socket: b"/dev/log".to_vec(),
        socket_type: TYPE_UDP | TYPE_TCP,
        max: 1024,
        user_sds: Vec::new(),
        reserved_sds: Vec::new(),
        fmt: Fmt::Nenhum,
        unix_socket_errors: false,
        noact: false,
        prio_prefix: false,
        stderr_printout: false,
        r5424_time: true,
        r5424_tq: true,
        r5424_host: true,
        skip_empty: false,
        octet_count: false,
        ibuf: vec![0u8; 4096],
        ipos: 0,
        ilen: 0,
        ieof: false,
    };
    let lo = [
        LongOpt::new("id", OPT, OPT_ID),
        LongOpt::new("stderr", NO, b's' as i32),
        LongOpt::new("file", REQ, b'f' as i32),
        LongOpt::new("no-act", NO, OPT_NOACT),
        LongOpt::new("priority", REQ, b'p' as i32),
        LongOpt::new("tag", REQ, b't' as i32),
        LongOpt::new("socket", REQ, b'u' as i32),
        LongOpt::new("socket-errors", REQ, OPT_SOCKET_ERRORS),
        LongOpt::new("udp", NO, b'd' as i32),
        LongOpt::new("tcp", NO, b'T' as i32),
        LongOpt::new("server", REQ, b'n' as i32),
        LongOpt::new("port", REQ, b'P' as i32),
        LongOpt::new("version", NO, b'V' as i32),
        LongOpt::new("help", NO, b'h' as i32),
        LongOpt::new("octet-count", NO, OPT_OCTET_COUNT),
        LongOpt::new("prio-prefix", NO, OPT_PRIO_PREFIX),
        LongOpt::new("rfc3164", NO, OPT_RFC3164),
        LongOpt::new("rfc5424", OPT, OPT_RFC5424),
        LongOpt::new("size", REQ, b'S' as i32),
        LongOpt::new("msgid", REQ, OPT_MSGID),
        LongOpt::new("skip-empty", NO, b'e' as i32),
        LongOpt::new("sd-id", REQ, OPT_SD_ID),
        LongOpt::new("sd-param", REQ, OPT_SD_PARAM),
    ];
    let _ = OPT_JOURNALD;
    let mut tag: Option<Vec<u8>> = None;
    let mut reaberto = false;
    let mut erros_modo = 2; // auto
    let mut g = Getopt::new();
    let mut li = 0;
    loop {
        let c = g.next(&mut argv, b"ef:ip:S:st:u:dTn:P:Vh", Some(&lo), &mut li, false);
        if c == -1 {
            break;
        }
        let arg = g.optarg.clone().unwrap_or_default();
        match c {
            c if c == b'f' as i32 => {
                let mut z = arg.clone();
                z.push(0);
                let fd = unsafe { libc::open(z.as_ptr() as *const libc::c_char, libc::O_RDONLY) };
                if fd < 0 {
                    let e = errno();
                    unsafe { libc::close(0) };
                    err(&mut ctl, &[b"file ".as_slice(), &arg].concat(), e);
                }
                if fd != 0 {
                    unsafe {
                        libc::dup2(fd, 0);
                        libc::close(fd);
                    }
                }
                ctl.ipos = 0;
                ctl.ilen = 0;
                ctl.ieof = false;
                reaberto = true;
            }
            c if c == b'e' as i32 => ctl.skip_empty = true,
            c if c == b'i' as i32 => ctl.pid = unsafe { libc::getpid() },
            OPT_ID => {
                if g.optarg.is_some() {
                    let n = crate::numeros::str2unum_or_err(&mut ctl.out, &prog, &arg, 10, b"failed to parse id", u64::MAX);
                    ctl.pid = n as i32;
                } else {
                    ctl.pid = unsafe { libc::getpid() };
                }
            }
            c if c == b'p' as i32 => ctl.pri = pencode(&mut ctl, &arg),
            c if c == b's' as i32 => ctl.stderr_printout = true,
            c if c == b't' as i32 => tag = Some(arg.split(|&x| x == 0).next().unwrap_or(&[]).to_vec()),
            c if c == b'u' as i32 => ctl.unix_socket = arg.split(|&x| x == 0).next().unwrap_or(&[]).to_vec(),
            c if c == b'S' as i32 => match crate::hexdump::strtosize(&arg) {
                Ok(n) => {
                    if n == 0 || n > (256 << 20) {
                        crate::comum::repassa_c("logger", &orig);
                    }
                    ctl.max = n as usize;
                }
                Err(0) => crate::comum::repassa_c("logger", &orig),
                Err(e) => err(&mut ctl, &[b"failed to parse message size: '".as_slice(), &arg, b"'"].concat(), e),
            },
            c if c == b'd' as i32 => ctl.socket_type = TYPE_UDP,
            c if c == b'T' as i32 => ctl.socket_type = TYPE_TCP,
            c if c == b'n' as i32 => crate::comum::repassa_c("logger", &orig),
            c if c == b'P' as i32 => {}
            OPT_OCTET_COUNT => ctl.octet_count = true,
            OPT_PRIO_PREFIX => ctl.prio_prefix = true,
            OPT_RFC3164 => ctl.fmt = Fmt::R3164,
            OPT_RFC5424 => {
                ctl.fmt = Fmt::R5424;
                if let Some(a) = &g.optarg {
                    // strtok(",")
                    for tok in a.split(|&x| x == b',').filter(|t| !t.is_empty()) {
                        match tok {
                            b"notime" => {
                                ctl.r5424_time = false;
                                ctl.r5424_tq = false;
                            }
                            b"notq" => ctl.r5424_tq = false,
                            b"nohost" => ctl.r5424_host = false,
                            _ => warnx(&prog, &[b"ignoring unknown option argument: ".as_slice(), tok].concat()),
                        }
                    }
                }
            }
            OPT_MSGID => {
                if arg.contains(&b' ') {
                    errx(&mut ctl, b"--msgid cannot contain space");
                }
                ctl.msgid = Some(arg.clone());
            }
            OPT_SOCKET_ERRORS => {
                erros_modo = match arg.as_slice() {
                    b"off" => 0,
                    b"on" => 1,
                    b"auto" => 2,
                    _ => {
                        warnx(&prog, &[b"invalid argument: ".as_slice(), &arg, b": using automatic errors"].concat());
                        2
                    }
                }
            }
            OPT_NOACT => ctl.noact = true,
            OPT_SD_ID => {
                if !valid_sd_id(&arg) {
                    errx(&mut ctl, &[b"invalid structured data ID: '".as_slice(), &arg, b"'"].concat());
                }
                if tem_sd(&ctl.user_sds, &arg) {
                    errx(&mut ctl, &[b"structured data ID '".as_slice(), &arg, b"' is not unique"].concat());
                }
                ctl.user_sds.push((arg.clone(), Vec::new()));
            }
            OPT_SD_PARAM => {
                if !valid_sd_param(&arg) {
                    errx(&mut ctl, &[b"invalid structured data parameter: '".as_slice(), &arg, b"'"].concat());
                }
                match ctl.user_sds.last_mut() {
                    Some(sd) => sd.1.push(arg.clone()),
                    None => errx(&mut ctl, &[b"--sd-id was not specified for --sd-param ".as_slice(), &arg].concat()),
                }
            }
            c if c == b'V' as i32 || c == b'h' as i32 => crate::comum::repassa_c("logger", &orig),
            _ => {
                eprint_bytes(&[b"Try '".as_slice(), &prog, b" --help' for more information.\n"].concat());
                fim(&mut ctl.out, &prog, 1, 1);
            }
        }
    }
    let args: Vec<Vec<u8>> = argv[g.optind..].to_vec();
    if reaberto && !args.is_empty() {
        if c239 {
            warnx(&prog, b"--file <file> and <message> are mutually exclusive, message is ignored");
        } else {
            warnx(&prog, b"--file <file> and <message> are mutually exclusive; file is ignored");
        }
    }
    if tem_sd(&ctl.user_sds, b"timeQuality") {
        ctl.r5424_tq = false;
    }
    ctl.unix_socket_errors = match erros_modo {
        0 => false,
        1 => true,
        _ => ctl.noact || ctl.stderr_printout,
    };
    // logger_open()
    ctl.fd = ctl.unix_socket();
    if ctl.fmt == Fmt::Nenhum {
        ctl.fmt = Fmt::Local;
    }
    ctl.tag = match tag {
        Some(t) => t,
        None => match login() {
            Some(l) => l,
            None => crate::comum::repassa_c("logger", &orig),
        },
    };
    if !args.is_empty() {
        ctl.header();
        ctl.command_line(&args);
    } else {
        ctl.stdin(c239);
    }
    if ctl.fd != -1 && unsafe { libc::close(ctl.fd) } != 0 {
        let e = errno();
        err(&mut ctl, b"close failed", e);
    }
    let p = ctl.prog.clone();
    fim(&mut ctl.out, &p, 0, 1)
}
