//! nula-ping: ping (estilo iputils) em Rust. IPv4 e IPv6, socket ICMP sem
//! privilégio quando o kernel deixa (ping_group_range), senão socket raw.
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

use std::ffi::{CStr, CString};
use std::mem::{size_of, zeroed};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

extern "C" {
    fn inet_ntop(af: i32, src: *const libc::c_void, dst: *mut libc::c_char, size: libc::socklen_t) -> *const libc::c_char;
    fn inet_pton(af: i32, src: *const libc::c_char, dst: *mut libc::c_void) -> i32;
}

static STOP: AtomicBool = AtomicBool::new(false);
static STATUS: AtomicBool = AtomicBool::new(false);

extern "C" fn on_int(_: i32) {
    STOP.store(true, Ordering::SeqCst);
}
extern "C" fn on_quit(_: i32) {
    STATUS.store(true, Ordering::SeqCst);
}

static PROG: std::sync::OnceLock<String> = std::sync::OnceLock::new();

fn prog() -> &'static str {
    PROG.get().map(|s| s.as_str()).unwrap_or("ping")
}

fn die(msg: &str) -> ! {
    eprintln!("{}: {}", prog(), msg);
    sair(2);
}

fn errno_str() -> String {
    std::io::Error::last_os_error().to_string().split(" (os error").next().unwrap_or("").to_string()
}

fn fmt_g(v: f64) -> String {
    let mut b = [0u8; 64];
    let f = CString::new("%g").unwrap();
    unsafe { libc::snprintf(b.as_mut_ptr() as *mut libc::c_char, b.len(), f.as_ptr(), v) };
    unsafe { CStr::from_ptr(b.as_ptr() as *const libc::c_char) }.to_string_lossy().into_owned()
}

fn checksum(d: &[u8]) -> u16 {
    let mut s: u32 = 0;
    let mut i = 0;
    while i + 1 < d.len() {
        s += u16::from_be_bytes([d[i], d[i + 1]]) as u32;
        i += 2;
    }
    if i < d.len() {
        s += (d[i] as u32) << 8;
    }
    while s >> 16 != 0 {
        s = (s & 0xffff) + (s >> 16);
    }
    !(s as u16)
}

/// tempo em microssegundos, formatado como o iputils
fn fmt_ms(us: i64) -> String {
    if us >= 100000 - 50 {
        format!("{}", (us + 500) / 1000)
    } else if us >= 10000 - 5 {
        format!("{}.{:01}", (us + 50) / 1000, ((us + 50) % 1000) / 100)
    } else if us >= 1000 {
        format!("{}.{:02}", (us + 5) / 1000, ((us + 5) % 1000) / 10)
    } else {
        format!("{}.{:03}", us / 1000, us % 1000)
    }
}

fn fmt_us3(us: i64) -> String {
    format!("{}.{:03}", us / 1000, us % 1000)
}

#[derive(Default)]
struct Opt {
    count: u64,
    interval_ms: Option<u64>,
    timeout: Option<f64>,
    deadline: Option<u64>,
    size: usize,
    ttl: Option<i32>,
    quiet: bool,
    numeric: bool,
    v6: Option<bool>,
    iface: Option<String>,
    tstamp: bool,
    outstanding: bool,
    audible: bool,
    pattern: Vec<u8>,
    preload: u64,
    flood: bool,
    verbose: bool,
    bcast: bool,
}

const HELP: &str = "
Usage
  ping [options] <destination>

Options:
  <destination>      DNS name or IP address
  -a                 use audible ping
  -b                 allow pinging broadcast
  -c <count>         stop after <count> replies
  -D                 print timestamps
  -f                 flood ping
  -h                 print help and exit
  -I <interface>     either interface name or address
  -i <interval>      seconds between sending each packet
  -l <preload>       send <preload> number of packages while waiting replies
  -n                 no reverse DNS name resolution
  -O                 report outstanding replies
  -p <pattern>       contents of padding byte
  -q                 quiet output
  -s <size>          use <size> as number of data bytes to be sent
  -t <ttl>           define time to live
  -v                 verbose output
  -V                 print version and exit
  -w <deadline>      reply wait <deadline> in seconds
  -W <timeout>       time to wait for response

IPv4 options:
  -4                 use IPv4

IPv6 options:
  -6                 use IPv6

For more details see ping(8).
";

fn usage() -> ! {
    eprint!("{}", HELP);
    sair(2);
}

fn die1(msg: &str) -> ! {
    eprintln!("{}: {}", prog(), msg);
    sair(1);
}

fn parse_num<T: std::str::FromStr>(s: &str, what: &str) -> T {
    s.parse().unwrap_or_else(|_| die(&format!("invalid argument: '{}'", s).replace("invalid argument", what)))
}

struct Target {
    v6: bool,
    addr: libc::sockaddr_storage,
    alen: libc::socklen_t,
    ip: String,
}

fn ntop(sa: &libc::sockaddr_storage) -> String {
    let mut b = [0 as libc::c_char; 64];
    unsafe {
        if sa.ss_family as i32 == libc::AF_INET {
            let s = &*(sa as *const _ as *const libc::sockaddr_in);
            inet_ntop(libc::AF_INET, &s.sin_addr as *const _ as *const libc::c_void, b.as_mut_ptr(), 64);
        } else {
            let s = &*(sa as *const _ as *const libc::sockaddr_in6);
            inet_ntop(libc::AF_INET6, &s.sin6_addr as *const _ as *const libc::c_void, b.as_mut_ptr(), 64);
        }
        CStr::from_ptr(b.as_ptr()).to_string_lossy().into_owned()
    }
}

fn reverse(sa: &libc::sockaddr_storage, len: libc::socklen_t) -> Option<String> {
    let mut b = [0 as libc::c_char; 1025];
    let r = unsafe { libc::getnameinfo(sa as *const _ as *const libc::sockaddr, len, b.as_mut_ptr(), 1025, std::ptr::null_mut(), 0, libc::NI_NAMEREQD) };
    if r == 0 {
        Some(unsafe { CStr::from_ptr(b.as_ptr()) }.to_string_lossy().into_owned())
    } else {
        None
    }
}

fn resolve(host: &str, v6: Option<bool>) -> Target {
    let c = CString::new(host).unwrap_or_else(|_| die("invalid host"));
    let mut hints: libc::addrinfo = unsafe { zeroed() };
    hints.ai_family = match v6 {
        Some(true) => libc::AF_INET6,
        Some(false) => libc::AF_INET,
        None => libc::AF_UNSPEC,
    };
    hints.ai_socktype = libc::SOCK_DGRAM;
    hints.ai_flags = libc::AI_CANONNAME;
    let mut res: *mut libc::addrinfo = std::ptr::null_mut();
    let r = unsafe { libc::getaddrinfo(c.as_ptr(), std::ptr::null(), &hints, &mut res) };
    if r != 0 {
        let m = unsafe { CStr::from_ptr(libc::gai_strerror(r)) }.to_string_lossy().into_owned();
        die(&format!("{}: {}", host, m));
    }
    // prefere IPv4 quando não pedido, como o iputils faz na prática com AF_UNSPEC (ordem do getaddrinfo)
    let ai = unsafe { &*res };
    let mut addr: libc::sockaddr_storage = unsafe { zeroed() };
    unsafe { std::ptr::copy_nonoverlapping(ai.ai_addr as *const u8, &mut addr as *mut _ as *mut u8, ai.ai_addrlen as usize) };
    let t = Target { v6: ai.ai_family == libc::AF_INET6, addr, alen: ai.ai_addrlen, ip: String::new() };
    unsafe { libc::freeaddrinfo(res) };
    let ip = ntop(&t.addr);
    Target { ip, ..t }
}

struct Ping {
    o: Opt,
    fd: i32,
    raw: bool,
    v6: bool,
    ident: u16,
    host: String,
    numeric_target: bool,
    t: Target,
    sent: u64,
    recv: u64,
    dups: u64,
    errors: u64,
    tmin: i64,
    tmax: i64,
    tsum: i64,
    tsum2: i64,
    rtt_ewma: i64,
    seen: Vec<u8>,
    start: Instant,
    last_send: Option<Instant>,
    last_reply_seq: u64,
    names: std::collections::HashMap<String, String>,
    rbuf: Vec<u8>,
}

impl Ping {
    fn now_us() -> (i64, i64) {
        let mut tv: libc::timeval = unsafe { zeroed() };
        unsafe { libc::gettimeofday(&mut tv, std::ptr::null_mut()) };
        (tv.tv_sec as i64, tv.tv_usec as i64)
    }

    fn open(&mut self) {
        let (fam, proto) = if self.v6 { (libc::AF_INET6, libc::IPPROTO_ICMPV6) } else { (libc::AF_INET, libc::IPPROTO_ICMP) };
        let mut fd = unsafe { libc::socket(fam, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, proto) };
        self.raw = false;
        if fd < 0 {
            let e1 = std::io::Error::last_os_error();
            let perm = matches!(e1.raw_os_error(), Some(libc::EPERM) | Some(libc::EACCES));
            let (kind, e) = if perm {
                fd = unsafe { libc::socket(fam, libc::SOCK_RAW | libc::SOCK_CLOEXEC, proto) };
                self.raw = true;
                ("SOCK_RAW", std::io::Error::last_os_error())
            } else {
                ("SOCK_DGRAM", e1)
            };
            if fd < 0 {
                eprintln!("{}: socktype: {}", prog(), kind);
                eprintln!("{}: socket: {}", prog(), e.to_string().split(" (os error").next().unwrap_or(""));
                if matches!(e.raw_os_error(), Some(libc::EPERM) | Some(libc::EACCES)) {
                    eprintln!("{}: => missing cap_net_raw+p capability or setuid?", prog());
                }
                sair(2);
            }
        }
        // larga privilégios de setuid assim que o socket existe
        unsafe {
            let uid = libc::getuid();
            if libc::geteuid() != uid {
                libc::setuid(uid);
            }
        }
        self.fd = fd;
        let one: i32 = 1;
        let so = |lvl: i32, opt: i32, v: &i32| unsafe { libc::setsockopt(fd, lvl, opt, v as *const i32 as *const libc::c_void, 4) };
        if self.v6 {
            so(libc::IPPROTO_IPV6, libc::IPV6_RECVERR, &one);
            so(libc::IPPROTO_IPV6, libc::IPV6_RECVHOPLIMIT, &one);
            if let Some(t) = self.o.ttl {
                so(libc::IPPROTO_IPV6, libc::IPV6_UNICAST_HOPS, &t);
                so(libc::IPPROTO_IPV6, libc::IPV6_MULTICAST_HOPS, &t);
            }
            if self.raw {
                // filtro: só echo reply e erros
                let mut f = [0xffu32; 8];
                for ty in [129u32, 1, 2, 3, 4] {
                    f[(ty >> 5) as usize] &= !(1 << (ty & 31));
                }
                unsafe { libc::setsockopt(fd, libc::IPPROTO_ICMPV6, 1 /* ICMP6_FILTER */, f.as_ptr() as *const libc::c_void, 32) };
            }
        } else {
            so(libc::IPPROTO_IP, libc::IP_RECVERR, &one);
            so(libc::IPPROTO_IP, libc::IP_RECVTTL, &one);
            if let Some(t) = self.o.ttl {
                so(libc::IPPROTO_IP, libc::IP_TTL, &t);
                so(libc::IPPROTO_IP, libc::IP_MULTICAST_TTL, &t);
            }
            if self.o.bcast {
                so(libc::SOL_SOCKET, libc::SO_BROADCAST, &one);
            }
            if self.raw {
                // ICMP_FILTER: deixa passar echo reply e erros
                let mask: u32 = !((1 << 0) | (1 << 3) | (1 << 4) | (1 << 5) | (1 << 11) | (1 << 12));
                unsafe { libc::setsockopt(fd, libc::SOL_RAW, 1, &mask as *const u32 as *const libc::c_void, 4) };
            }
        }
        if let Some(i) = self.o.iface.clone() {
            // endereço de origem ou nome de interface
            let c = CString::new(i.clone()).unwrap();
            let mut a4: libc::in_addr = unsafe { zeroed() };
            let mut a6: libc::in6_addr = unsafe { zeroed() };
            if !self.v6 && unsafe { inet_pton(libc::AF_INET, c.as_ptr(), &mut a4 as *mut _ as *mut libc::c_void) } == 1 {
                let mut sa: libc::sockaddr_in = unsafe { zeroed() };
                sa.sin_family = libc::AF_INET as u16;
                sa.sin_addr = a4;
                if unsafe { libc::bind(fd, &sa as *const _ as *const libc::sockaddr, size_of::<libc::sockaddr_in>() as u32) } < 0 {
                    die(&format!("bind: {}", errno_str()));
                }
            } else if self.v6 && unsafe { inet_pton(libc::AF_INET6, c.as_ptr(), &mut a6 as *mut _ as *mut libc::c_void) } == 1 {
                let mut sa: libc::sockaddr_in6 = unsafe { zeroed() };
                sa.sin6_family = libc::AF_INET6 as u16;
                sa.sin6_addr = a6;
                if unsafe { libc::bind(fd, &sa as *const _ as *const libc::sockaddr, size_of::<libc::sockaddr_in6>() as u32) } < 0 {
                    die(&format!("bind: {}", errno_str()));
                }
            } else if unsafe { libc::setsockopt(fd, libc::SOL_SOCKET, libc::SO_BINDTODEVICE, c.as_ptr() as *const libc::c_void, i.len() as u32 + 1) } < 0 {
                die(&format!("SO_BINDTODEVICE {}: {}", i, errno_str()));
            }
        }
        if self.raw {
            self.ident = (std::process::id() & 0xffff) as u16;
        } else {
            // o kernel escolhe o id; lê de volta com getsockname
            let mut sa: libc::sockaddr_storage = unsafe { zeroed() };
            let mut l = size_of::<libc::sockaddr_storage>() as u32;
            // conecta? não: bind implícito acontece no primeiro envio. Força bind em porta 0.
            if self.o.iface.is_none() {
                let mut b: libc::sockaddr_storage = unsafe { zeroed() };
                b.ss_family = if self.v6 { libc::AF_INET6 as u16 } else { libc::AF_INET as u16 };
                let bl = if self.v6 { size_of::<libc::sockaddr_in6>() } else { size_of::<libc::sockaddr_in>() } as u32;
                unsafe { libc::bind(fd, &b as *const _ as *const libc::sockaddr, bl) };
            }
            unsafe { libc::getsockname(fd, &mut sa as *mut _ as *mut libc::sockaddr, &mut l) };
            let port = unsafe { *(&sa as *const _ as *const u8).add(2).cast::<u16>() };
            self.ident = u16::from_be(port);
        }
    }

    fn send(&mut self) -> bool {
        let seq = (self.sent + 1) as u16;
        let mut pkt = vec![0u8; 8 + self.o.size];
        pkt[0] = if self.v6 { 128 } else { 8 };
        pkt[4..6].copy_from_slice(&self.ident.to_be_bytes());
        pkt[6..8].copy_from_slice(&seq.to_be_bytes());
        let data = &mut pkt[8..];
        let ts = data.len() >= 16;
        let first = if ts { 16 } else { 0 };
        if self.o.pattern.is_empty() {
            for (i, b) in data.iter_mut().enumerate().skip(first) {
                *b = i as u8;
            }
        } else {
            let p = &self.o.pattern;
            for (k, b) in data.iter_mut().skip(first).enumerate() {
                *b = p[k % p.len()];
            }
        }
        if ts {
            let (s, u) = Self::now_us();
            data[0..8].copy_from_slice(&s.to_ne_bytes());
            data[8..16].copy_from_slice(&u.to_ne_bytes());
        }
        if !self.v6 {
            let c = checksum(&pkt);
            pkt[2..4].copy_from_slice(&c.to_be_bytes());
        }
        let r = unsafe { libc::sendto(self.fd, pkt.as_ptr() as *const libc::c_void, pkt.len(), 0, &self.t.addr as *const _ as *const libc::sockaddr, self.t.alen) };
        self.sent += 1;
        let idx = (self.sent as usize) % 65536;
        if self.seen.len() <= idx {
            self.seen.resize(65536, 0);
        }
        self.seen[idx] = 0;
        if self.o.outstanding && self.sent > 1 && self.last_reply_seq < self.sent - 1 && !self.o.quiet && !self.o.flood {
            println!("no answer yet for icmp_seq={}", self.sent - 1);
        }
        self.last_send = Some(Instant::now());
        if r < 0 {
            let e = std::io::Error::last_os_error();
            let en = e.raw_os_error().unwrap_or(0);
            if en == libc::ENOBUFS || en == libc::ENOMEM {
                if !self.o.quiet {
                    eprintln!("{}: sendmsg: No buffer space available", prog());
                }
                return true;
            }
            // erros locais (rede inalcançável etc.): conta como erro e segue
            self.recv_errqueue();
            if self.errors == 0 {
                eprintln!("{}: sendmsg: {}", prog(), e.to_string().split(" (os error").next().unwrap_or(""));
                self.errors += 1;
            }
            return false;
        }
        if self.o.flood && !self.o.quiet {
            print!(".");
            flush();
        }
        true
    }

    fn name_of(&mut self, sa: &libc::sockaddr_storage, len: libc::socklen_t) -> String {
        let ip = ntop(sa);
        if self.o.numeric || self.numeric_target {
            return ip;
        }
        if let Some(n) = self.names.get(&ip) {
            return n.clone();
        }
        let n = match reverse(sa, len) {
            Some(h) => format!("{} ({})", h, ip),
            None => ip.clone(),
        };
        self.names.insert(ip, n.clone());
        n
    }

    fn prefix(&self) -> String {
        if self.o.tstamp {
            let (s, u) = Self::now_us();
            format!("[{}.{:06}] ", s, u)
        } else {
            String::new()
        }
    }

    /// Lê respostas; devolve true se leu algo.
    fn recv(&mut self) -> bool {
        let mut buf = std::mem::take(&mut self.rbuf);
        if buf.len() < 65536 + 512 {
            buf.resize(65536 + 512, 0);
        }
        let r = self.recv_into(&mut buf);
        self.rbuf = buf;
        r
    }

    fn recv_into(&mut self, buf: &mut [u8]) -> bool {
        let mut cbuf = [0u8; 512];
        let mut from: libc::sockaddr_storage = unsafe { zeroed() };
        let mut iov = libc::iovec { iov_base: buf.as_mut_ptr() as *mut libc::c_void, iov_len: buf.len() };
        let mut mh: libc::msghdr = unsafe { zeroed() };
        mh.msg_name = &mut from as *mut _ as *mut libc::c_void;
        mh.msg_namelen = size_of::<libc::sockaddr_storage>() as u32;
        mh.msg_iov = &mut iov;
        mh.msg_iovlen = 1;
        mh.msg_control = cbuf.as_mut_ptr() as *mut libc::c_void;
        mh.msg_controllen = cbuf.len();
        let n = unsafe { libc::recvmsg(self.fd, &mut mh, libc::MSG_DONTWAIT) };
        if n < 0 {
            return false;
        }
        let (rs, ru) = Self::now_us();
        let mut ttl: i32 = -1;
        unsafe {
            let mut c = libc::CMSG_FIRSTHDR(&mh);
            while !c.is_null() {
                let h = &*c;
                if (h.cmsg_level == libc::IPPROTO_IP && h.cmsg_type == libc::IP_TTL) || (h.cmsg_level == libc::IPPROTO_IPV6 && h.cmsg_type == libc::IPV6_HOPLIMIT) {
                    ttl = *(libc::CMSG_DATA(c) as *const i32);
                }
                c = libc::CMSG_NXTHDR(&mh, c);
            }
        }
        let mut d = &buf[..n as usize];
        if self.raw && !self.v6 {
            if d.len() < 20 {
                return true;
            }
            let hl = ((d[0] & 0x0f) as usize) * 4;
            ttl = d[8] as i32;
            if d.len() < hl + 8 {
                return true;
            }
            d = &d[hl..];
        }
        if d.len() < 8 {
            return true;
        }
        let ty = d[0];
        let echo_reply = if self.v6 { 129 } else { 0 };
        let id = u16::from_be_bytes([d[4], d[5]]);
        let seq = u16::from_be_bytes([d[6], d[7]]);
        if ty == echo_reply {
            if self.raw && id != self.ident {
                return true;
            }
            let data = &d[8..];
            let mut rtt: Option<i64> = None;
            if data.len() >= 16 {
                let s = i64::from_ne_bytes(data[0..8].try_into().unwrap());
                let u = i64::from_ne_bytes(data[8..16].try_into().unwrap());
                let mut t = (rs - s) * 1_000_000 + (ru - u);
                if t < 0 {
                    eprintln!("Warning: time of day goes back ({}us), taking countermeasures", t);
                    t = 0;
                }
                rtt = Some(t);
            }
            // reconstroi o número de sequência completo perto do último enviado
            let full = {
                let base = self.sent & !0xffff;
                let mut f = base | seq as u64;
                if f > self.sent {
                    f = f.wrapping_sub(0x10000);
                }
                f
            };
            let idx = (full as usize) % 65536;
            let dup = self.seen.get(idx).copied().unwrap_or(0) != 0;
            if self.seen.len() > idx {
                self.seen[idx] = 1;
            }
            if dup {
                self.dups += 1;
            } else {
                self.recv += 1;
                if full > self.last_reply_seq {
                    self.last_reply_seq = full;
                }
            }
            if let Some(t) = rtt {
                if self.recv + self.dups == 1 || t < self.tmin {
                    self.tmin = t;
                }
                if t > self.tmax {
                    self.tmax = t;
                }
                self.tsum += t;
                self.tsum2 += t * t;
                self.rtt_ewma = if self.rtt_ewma == 0 { t * 8 } else { self.rtt_ewma + t - self.rtt_ewma / 8 };
            }
            if self.o.flood {
                if !self.o.quiet {
                    print!("\x08 \x08");
                    flush();
                }
                return true;
            }
            if self.o.quiet {
                return true;
            }
            let who = self.name_of(&from, mh.msg_namelen);
            let mut line = format!("{}{} bytes from {}: icmp_seq={}", self.prefix(), d.len(), who, seq);
            if ttl >= 0 {
                line += &format!(" ttl={}", ttl);
            }
            if let Some(t) = rtt {
                line += &format!(" time={} ms", fmt_ms(t));
            }
            if dup {
                line += " (DUP!)";
            }
            // confere o padrão dos dados
            if data.len() == self.o.size {
                let first = if data.len() >= 16 { 16 } else { 0 };
                for (i, &b) in data.iter().enumerate().skip(first) {
                    let exp = if self.o.pattern.is_empty() { i as u8 } else { self.o.pattern[(i - first) % self.o.pattern.len()] };
                    if b != exp {
                        line += &format!("\nwrong data byte #{} should be 0x{:x} but was 0x{:x}", i, exp, b);
                        break;
                    }
                }
            }
            if self.o.audible {
                line.push('\x07');
            }
            println!("{}", line);
            return true;
        }
        // erro ICMP recebido pelo socket raw: confere se é sobre um pacote nosso
        if self.raw {
            let inner = &d[8..];
            let (ok, iseq) = if self.v6 {
                if inner.len() >= 48 && inner[6] == 58 && inner[40] == 128 {
                    (u16::from_be_bytes([inner[44], inner[45]]) == self.ident, u16::from_be_bytes([inner[46], inner[47]]))
                } else {
                    (false, 0)
                }
            } else if inner.len() >= 20 {
                let hl = ((inner[0] & 0xf) as usize) * 4;
                if inner.len() >= hl + 8 && inner[9] == 1 && inner[hl] == 8 {
                    (u16::from_be_bytes([inner[hl + 4], inner[hl + 5]]) == self.ident, u16::from_be_bytes([inner[hl + 6], inner[hl + 7]]))
                } else {
                    (false, 0)
                }
            } else {
                (false, 0)
            };
            if ok {
                self.errors += 1;
                if self.o.flood {
                    if !self.o.quiet {
                        print!("\x08E");
                        flush();
                    }
                } else if !self.o.quiet {
                    let who = self.name_of(&from, mh.msg_namelen);
                    println!("{}From {} icmp_seq={} {}", self.prefix(), who, iseq, icmp_msg(self.v6, ty, d[1]));
                }
            }
        }
        true
    }

    /// Erros que o kernel entrega pela fila de erros (IP_RECVERR).
    fn recv_errqueue(&mut self) -> bool {
        let mut buf = [0u8; 4096];
        let mut cbuf = [0u8; 1024];
        let mut from: libc::sockaddr_storage = unsafe { zeroed() };
        let mut iov = libc::iovec { iov_base: buf.as_mut_ptr() as *mut libc::c_void, iov_len: buf.len() };
        let mut mh: libc::msghdr = unsafe { zeroed() };
        mh.msg_name = &mut from as *mut _ as *mut libc::c_void;
        mh.msg_namelen = size_of::<libc::sockaddr_storage>() as u32;
        mh.msg_iov = &mut iov;
        mh.msg_iovlen = 1;
        mh.msg_control = cbuf.as_mut_ptr() as *mut libc::c_void;
        mh.msg_controllen = cbuf.len();
        let n = unsafe { libc::recvmsg(self.fd, &mut mh, libc::MSG_ERRQUEUE | libc::MSG_DONTWAIT) };
        if n < 0 {
            return false;
        }
        unsafe {
            let mut c = libc::CMSG_FIRSTHDR(&mh);
            while !c.is_null() {
                let h = &*c;
                if (h.cmsg_level == libc::IPPROTO_IP && h.cmsg_type == libc::IP_RECVERR) || (h.cmsg_level == libc::IPPROTO_IPV6 && h.cmsg_type == libc::IPV6_RECVERR) {
                    let ee = &*(libc::CMSG_DATA(c) as *const libc::sock_extended_err);
                    let off = libc::SO_EE_OFFENDER(ee as *const _ as *const libc::sock_extended_err) as *const libc::sockaddr_storage;
                    let d = &buf[..n as usize];
                    let seq = if d.len() >= 8 { u16::from_be_bytes([d[6], d[7]]) } else { 0 };
                    let mine = self.raw || d.len() < 8 || u16::from_be_bytes([d[4], d[5]]) == self.ident;
                    if !mine {
                        c = libc::CMSG_NXTHDR(&mh, c);
                        continue;
                    }
                    self.errors += 1;
                    if ee.ee_origin == libc::SO_EE_ORIGIN_LOCAL {
                        if !self.o.quiet {
                            eprintln!("{}: local error: message too long, mtu={}", prog(), ee.ee_info);
                        }
                    } else if ee.ee_origin == libc::SO_EE_ORIGIN_ICMP || ee.ee_origin == libc::SO_EE_ORIGIN_ICMP6 {
                        if self.o.flood {
                            if !self.o.quiet {
                                print!("\x08E");
                                flush();
                            }
                        } else if !self.o.quiet {
                            let mut sa: libc::sockaddr_storage = zeroed();
                            let fam = (*off).ss_family;
                            let l = if fam as i32 == libc::AF_INET6 { size_of::<libc::sockaddr_in6>() } else { size_of::<libc::sockaddr_in>() };
                            std::ptr::copy_nonoverlapping(off as *const u8, &mut sa as *mut _ as *mut u8, l);
                            let who = self.name_of(&sa, l as u32);
                            println!("{}From {} icmp_seq={} {}", self.prefix(), who, seq, icmp_msg(self.v6, ee.ee_type, ee.ee_code));
                        }
                    }
                }
                c = libc::CMSG_NXTHDR(&mh, c);
            }
        }
        true
    }

    fn summary(&self) -> String {
        let (n, r) = (self.sent, self.recv);
        let mut s = format!("\n--- {} ping statistics ---\n{} packets transmitted, {} received", self.host, n, r);
        if self.dups > 0 {
            s += &format!(", +{} duplicates", self.dups);
        }
        if self.errors > 0 {
            s += &format!(", +{} errors", self.errors);
        }
        if n > 0 {
            s += &format!(", {}% packet loss", fmt_g(((n - r.min(n)) as f64 * 100.0) / n as f64));
            s += &format!(", time {}ms", self.start.elapsed().as_millis());
        }
        s.push('\n');
        if r > 0 && self.o.size >= 16 {
            let cnt = (r + self.dups) as i64;
            let cnt = if cnt == 0 { 1 } else { cnt };
            let _ = cnt;
            let tot = (r + self.dups) as i64;
            let avg = self.tsum / tot;
            let var = self.tsum2 / tot - avg * avg;
            let mdev = (var.max(0) as f64).sqrt() as i64;
            s += &format!("rtt min/avg/max/mdev = {}/{}/{}/{} ms", fmt_us3(self.tmin), fmt_us3(avg), fmt_us3(self.tmax), fmt_us3(mdev));
            if self.o.preload > 1 {
                s += &format!(", pipe {}", self.o.preload);
            }
            if self.o.flood || self.o.interval_ms == Some(0) {
                let ipg = if n > 1 { self.start.elapsed().as_micros() as i64 / (n as i64 - 1) } else { 0 };
                s += &format!(", ipg/ewma {}/{} ms", fmt_us3(ipg), fmt_us3(self.rtt_ewma / 8));
            }
            s.push('\n');
        } else if self.o.preload > 1 {
            s += &format!("pipe {}\n", self.o.preload);
        } else {
            s.push('\n');
        }
        s
    }

    fn status_line(&self) {
        let loss = if self.sent > 0 { (self.sent - self.recv.min(self.sent)) * 100 / self.sent } else { 0 };
        let mut s = format!("\r{}/{} packets, {}% loss", self.recv, self.sent, loss);
        if self.recv > 0 {
            let avg = self.tsum / self.recv as i64;
            s += &format!(", min/avg/ewma/max = {}/{}/{}/{} ms", fmt_us3(self.tmin), fmt_us3(avg), fmt_us3(self.rtt_ewma / 8), fmt_us3(self.tmax));
        }
        eprintln!("{}", s);
    }
}

fn icmp_msg(v6: bool, ty: u8, code: u8) -> String {
    if v6 {
        return match (ty, code) {
            (1, 0) => "Destination unreachable: No route".into(),
            (1, 1) => "Destination unreachable: Administratively prohibited".into(),
            (1, 2) => "Destination unreachable: Beyond scope of source address".into(),
            (1, 3) => "Destination unreachable: Address unreachable".into(),
            (1, 4) => "Destination unreachable: Port unreachable".into(),
            (1, c) => format!("Destination unreachable: Unknown code {}", c),
            (2, _) => "Packet too big".into(),
            (3, 0) => "Time exceeded: Hop limit".into(),
            (3, 1) => "Time exceeded: Defragmentation failure".into(),
            (3, c) => format!("Time exceeded: code {}", c),
            (4, 0) => "Parameter problem: Wrong header field".into(),
            (4, 1) => "Parameter problem: Unknown header".into(),
            (4, 2) => "Parameter problem: Unknown option".into(),
            (4, c) => format!("Parameter problem: code {}", c),
            (t, c) => format!("Unknown icmp type: {} code {}", t, c),
        };
    }
    match ty {
        3 => match code {
            0 => "Destination Net Unreachable".into(),
            1 => "Destination Host Unreachable".into(),
            2 => "Destination Protocol Unreachable".into(),
            3 => "Destination Port Unreachable".into(),
            4 => "Frag needed and DF set".into(),
            5 => "Source Route Failed".into(),
            6 => "Destination Net Unknown".into(),
            7 => "Destination Host Unknown".into(),
            8 => "Source Host Isolated".into(),
            9 => "Destination Net Prohibited".into(),
            10 => "Destination Host Prohibited".into(),
            11 => "Destination Net Unreachable for Type of Service".into(),
            12 => "Destination Host Unreachable for Type of Service".into(),
            13 => "Packet filtered".into(),
            14 => "Precedence Violation".into(),
            15 => "Precedence Cutoff".into(),
            c => format!("Dest Unreachable, Bad Code: {}", c),
        },
        4 => "Source Quench".into(),
        5 => match code {
            0 => "Redirect Network".into(),
            1 => "Redirect Host".into(),
            2 => "Redirect Type of Service and Network".into(),
            3 => "Redirect Type of Service and Host".into(),
            c => format!("Redirect, Bad Code: {}", c),
        },
        11 => match code {
            0 => "Time to live exceeded".into(),
            1 => "Frag reassembly time exceeded".into(),
            c => format!("Time exceeded, Bad Code: {}", c),
        },
        12 => format!("Parameter problem: pointer = {}", code),
        t => format!("Bad ICMP type: {}", t),
    }
}

/// Um fflush(stdout) já falhou (o C passa a ter ferror e o close_stdout diz só "write error").
static FLUSH_FALHOU: AtomicBool = AtomicBool::new(false);

fn flush() {
    use std::io::Write;
    if saida::OUT_ERRNO.load(Ordering::Relaxed) != 0 {
        FLUSH_FALHOU.store(true, Ordering::Relaxed);
    }
    if let Err(e) = std::io::stdout().flush() {
        let r = e.raw_os_error().unwrap_or(-1);
        let _ = saida::OUT_ERRNO.compare_exchange(0, r, Ordering::Relaxed, Ordering::Relaxed);
        FLUSH_FALHOU.store(true, Ordering::Relaxed);
    }
}

/// Sai como o exit() do C com o close_stdout do iputils: erro no stdout (menos EPIPE) ->
/// "PROG: write error" e 1; escrita no stderr que falhou -> 1.
fn sair(code: i32) -> ! {
    let e = saida::erro_stdout();
    if e != 0 && e != libc::EPIPE {
        // como o C aqui: com o stdout fechado e sem fflush antes, o fclose dá o errno (EBADF);
        // nos outros casos o erro já tinha ficado no ferror e sai só "write error"
        if e == libc::EBADF && !FLUSH_FALHOU.load(Ordering::Relaxed) {
            eprintln!("{}: write error: {}", prog(), saida::strerror(e));
        } else {
            eprintln!("{}: write error", prog());
        }
        std::process::exit(1);
    }
    if saida::ERR_FALHOU.load(Ordering::Relaxed) {
        std::process::exit(1);
    }
    std::process::exit(code);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut o = Opt { size: 56, ..Default::default() };
    let mut host = None;
    let mut i = 1;
    let _ = PROG.set(args.first().cloned().unwrap_or_else(|| "ping".into()));
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) }; // como o C (a std do Rust ignora o SIGPIPE)
    let argv0 = args.first().map(|s| s.rsplit('/').next().unwrap_or(s).to_string()).unwrap_or_default();
    if argv0 == "ping6" {
        o.v6 = Some(true);
    } else if argv0 == "ping4" {
        o.v6 = Some(false);
    }
    while i < args.len() {
        let a = &args[i];
        i += 1;
        if !a.starts_with('-') || a == "-" {
            if host.is_some() {
                usage();
            }
            host = Some(a.clone());
            continue;
        }
        let cs: Vec<char> = a[1..].chars().collect();
        let mut k = 0;
        while k < cs.len() {
            let c = cs[k];
            k += 1;
            let mut arg = || -> String {
                let rest: String = cs[k..].iter().collect();
                k = cs.len();
                if !rest.is_empty() {
                    rest
                } else if i < args.len() {
                    i += 1;
                    args[i - 1].clone()
                } else {
                    eprintln!("{}: option requires an argument -- '{}'", prog(), c);
                    usage();
                }
            };
            match c {
                'a' => o.audible = true,
                'b' => o.bcast = true,
                'c' => {
                    let v: u64 = parse_num(&arg(), "invalid argument");
                    if v == 0 {
                        die1("invalid argument: '0': out of range: 1 <= value <= 9223372036854775807");
                    }
                    o.count = v;
                }
                'D' => o.tstamp = true,
                'f' => o.flood = true,
                'h' => {
                    eprint!("{}", HELP);
                    sair(2);
                }
                'I' => o.iface = Some(arg()),
                'i' => {
                    let s = arg();
                    let v: f64 = s.replace(',', ".").parse().unwrap_or_else(|_| die(&format!("bad timing interval: {}", s)));
                    if v < 0.0 {
                        die(&format!("bad timing interval: {}", s));
                    }
                    let ms = (v * 1000.0) as u64;
                    if ms < 2 && unsafe { libc::getuid() } != 0 {
                        die("cannot flood, minimal interval for user must be >= 2 ms, use -i 0.002 (or higher)");
                    }
                    o.interval_ms = Some(ms);
                }
                'l' => {
                    let v: u64 = parse_num(&arg(), "invalid argument");
                    if v > 3 && unsafe { libc::getuid() } != 0 {
                        die("cannot set preload to value greater than 3: 4");
                    }
                    o.preload = v;
                }
                'n' => o.numeric = true,
                'O' => o.outstanding = true,
                'p' => {
                    let s = arg();
                    if s.len() > 32 || !s.chars().all(|c| c.is_ascii_hexdigit()) {
                        die(&format!("patterns must be specified as hex digits: {}", s));
                    }
                    let s = if s.len() % 2 == 1 { format!("{}0", s) } else { s };
                    o.pattern = (0..s.len()).step_by(2).map(|j| u8::from_str_radix(&s[j..j + 2], 16).unwrap()).collect();
                    let hex: Vec<String> = o.pattern.iter().map(|b| format!("{:02x}", b)).collect();
                    println!("PATTERN: 0x{}", hex.join(""));
                }
                'q' => o.quiet = true,
                's' => {
                    let v: usize = parse_num(&arg(), "invalid argument");
                    if v > 127992 {
                        die1(&format!("invalid argument: '{}': out of range: 0 <= value <= 127992", v));
                    }
                    o.size = v;
                }
                't' => {
                    let v: i32 = parse_num(&arg(), "invalid argument");
                    if !(0..=255).contains(&v) {
                        die1(&format!("invalid argument: '{}': out of range: 0 <= value <= 255", v));
                    }
                    o.ttl = Some(v);
                }
                'v' => o.verbose = true,
                'V' => {
                    println!("ping from nula-ping {} (compatível com iputils 20240117)", env!("CARGO_PKG_VERSION"));
                    sair(0);
                }
                'w' => o.deadline = Some(parse_num(&arg(), "invalid argument")),
                'W' => {
                    let s = arg();
                    o.timeout = Some(s.replace(',', ".").parse().unwrap_or_else(|_| die(&format!("bad linger time: {}", s))));
                }
                '4' => o.v6 = Some(false),
                '6' => o.v6 = Some(true),
                _ => {
                    eprintln!("{}: invalid option -- '{}'", prog(), c);
                    usage();
                }
            }
        }
    }
    let host = host.unwrap_or_else(|| usage());
    if o.flood && o.interval_ms.is_none() {
        o.interval_ms = Some(0);
    }
    let t = resolve(&host, o.v6);
    let numeric_target = {
        let c = CString::new(host.clone()).unwrap();
        let mut b = [0u8; 16];
        unsafe { inet_pton(libc::AF_INET, c.as_ptr(), b.as_mut_ptr() as *mut libc::c_void) == 1 || inet_pton(libc::AF_INET6, c.as_ptr(), b.as_mut_ptr() as *mut libc::c_void) == 1 }
    };
    let mut p = Ping {
        v6: t.v6,
        o,
        fd: -1,
        raw: false,
        ident: 0,
        host: host.clone(),
        numeric_target,
        t,
        sent: 0,
        recv: 0,
        dups: 0,
        errors: 0,
        tmin: 0,
        tmax: 0,
        tsum: 0,
        tsum2: 0,
        rtt_ewma: 0,
        seen: vec![0u8; 65536],
        start: Instant::now(),
        last_send: None,
        last_reply_seq: 0,
        names: Default::default(),
        rbuf: Vec::new(),
    };
    p.open();
    unsafe {
        let mut sa: libc::sigaction = zeroed();
        sa.sa_sigaction = on_int as *const () as usize;
        libc::sigaction(libc::SIGINT, &sa, std::ptr::null_mut());
        libc::sigaction(libc::SIGALRM, &sa, std::ptr::null_mut());
        let mut sq: libc::sigaction = zeroed();
        sq.sa_sigaction = on_quit as *const () as usize;
        libc::sigaction(libc::SIGQUIT, &sq, std::ptr::null_mut());
    }
    // sonda UDP como o iputils: descobre rota/origem antes de começar
    unsafe {
        let pf = libc::socket(if p.v6 { libc::AF_INET6 } else { libc::AF_INET }, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0);
        if pf >= 0 {
            if let Some(i) = p.o.iface.clone() {
                let c = CString::new(i.clone()).unwrap();
                libc::setsockopt(pf, libc::SOL_SOCKET, libc::SO_BINDTODEVICE, c.as_ptr() as *const libc::c_void, i.len() as u32 + 1);
            }
            let mut dst = p.t.addr;
            *(&mut dst as *mut _ as *mut u8).add(2).cast::<u16>() = 1025u16.to_be();
            if p.o.bcast {
                let one: i32 = 1;
                libc::setsockopt(pf, libc::SOL_SOCKET, libc::SO_BROADCAST, &one as *const i32 as *const libc::c_void, 4);
            }
            if libc::connect(pf, &dst as *const _ as *const libc::sockaddr, p.t.alen) < 0 {
                let e = std::io::Error::last_os_error();
                if e.raw_os_error() == Some(libc::EACCES) && !p.o.bcast {
                    eprintln!("{}: Do you want to ping broadcast? Then -b. If not, check your local firewall rules", prog());
                } else {
                    eprintln!("{}: connect: {}", prog(), e.to_string().split(" (os error").next().unwrap_or(""));
                }
                sair(2);
            }
            libc::close(pf);
        }
    }
    let shown = if numeric_target { p.t.ip.clone() } else { host.clone() };
    if p.v6 {
        println!("PING {} ({}) {} data bytes", shown, p.t.ip, p.o.size);
    } else {
        println!("PING {} ({}) {}({}) bytes of data.", shown, p.t.ip, p.o.size, p.o.size + 28);
    }
    p.start = Instant::now();
    let interval = Duration::from_millis(p.o.interval_ms.unwrap_or(1000));
    let deadline = p.o.deadline.map(|d| p.start + Duration::from_secs(d));
    let linger = Duration::from_secs_f64(p.o.timeout.unwrap_or(10.0));
    // pré-carga
    for _ in 0..p.o.preload.saturating_sub(1) {
        if p.o.count > 0 && p.sent >= p.o.count {
            break;
        }
        p.send();
    }
    let mut next_send = Instant::now();
    let mut last_sent_at: Option<Instant> = None;
    loop {
        if STOP.load(Ordering::SeqCst) {
            break;
        }
        if STATUS.swap(false, Ordering::SeqCst) {
            p.status_line();
        }
        let now = Instant::now();
        if let Some(d) = deadline {
            if now >= d {
                break;
            }
        }
        let done_sending = p.o.count > 0 && p.sent >= p.o.count;
        if done_sending && p.recv + p.errors >= p.o.count {
            break;
        }
        // depois do último envio espera max(2×rtt máx, intervalo) se já houve resposta, senão -W (10 s), como o iputils
        let exit_at = if done_sending && deadline.is_none() {
            let w = if p.recv > 0 { Duration::from_micros((2 * p.tmax).max(0) as u64).max(interval) } else { linger };
            Some(last_sent_at.unwrap_or(now) + w)
        } else {
            None
        };
        if let Some(e) = exit_at {
            if now >= e {
                break;
            }
        }
        // em flood, manda o próximo assim que o anterior respondeu (ou depois de 10 ms)
        let flood_ready = p.o.flood && p.last_reply_seq >= p.sent;
        if !done_sending && (now >= next_send || flood_ready) {
            p.send();
            last_sent_at = Some(Instant::now());
            next_send = if p.o.flood && p.o.interval_ms == Some(0) { now + Duration::from_millis(10) } else { now + interval };
            continue;
        }
        let mut until = exit_at.unwrap_or(next_send);
        if done_sending && exit_at.is_none() {
            until = now + Duration::from_secs(1);
        }
        if let Some(d) = deadline {
            if d < until {
                until = d;
            }
        }
        let ms = until.saturating_duration_since(now).as_millis().min(1000) as i32;
        let mut pfd = libc::pollfd { fd: p.fd, events: libc::POLLIN | libc::POLLERR, revents: 0 };
        let r = unsafe { libc::poll(&mut pfd, 1, ms) };
        if r > 0 {
            if pfd.revents & libc::POLLERR != 0 {
                while p.recv_errqueue() {}
            }
            if pfd.revents & libc::POLLIN != 0 {
                while p.recv() {}
            }
        }
        if p.o.count > 0 && p.recv >= p.o.count {
            break;
        }
    }
    print!("{}", p.summary());
    flush();
    let code = if p.recv == 0 {
        1
    } else if let (Some(_), true) = (deadline, p.o.count > 0 && p.recv < p.o.count) {
        1
    } else {
        0
    };
    sair(code);
}
