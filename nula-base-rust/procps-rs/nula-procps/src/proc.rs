//! Leitura do /proc no jeito da libproc2 (procps-ng 4.0.x): mesmos campos, mesmo escape de
//! nomes e linhas de comando, mesmo nome de terminal.

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;

/// Tamanho do buffer da libproc2 para cmdline (MAX_BUFSZ).
pub(crate) const MAX_BUFSZ: usize = 128 * 1024;

static mut UTF_SW: i32 = 0;

/// Quando ligado, Task segue o procps-ng 4.0.6 (escape novo e "-" pra linha de comando vazia).
/// O pgrep/pkill/pidwait ligam (o ps usa direto escape_str6/cmdline6 do 4.0.6).
pub static mut V6: bool = false;

fn v6() -> bool {
    unsafe { V6 }
}

pub fn init_locale() {
    unsafe {
        libc::setlocale(libc::LC_ALL, b"\0".as_ptr() as *const libc::c_char);
        let enc = libc::nl_langinfo(libc::CODESET);
        let utf = !enc.is_null() && libc::strcasecmp(enc, b"UTF-8\0".as_ptr() as *const libc::c_char) == 0;
        UTF_SW = if utf { 1 } else { -1 };
    }
}

fn utf_tab(c: u8) -> i32 {
    match c {
        0x00..=0x7f => 1,
        0x80..=0xc1 => -1,
        0xc2..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf4 => 4,
        _ => -1,
    }
}

fn esc_all(s: &mut [u8]) {
    // tabela ESC_tab: controle e DEL viram '.', bytes altos viram '?'
    for c in s.iter_mut() {
        if *c < 0x20 || *c == 0x7f {
            *c = b'.';
        } else if *c >= 0x80 {
            *c = b'?';
        }
    }
}

fn esc_ctl(s: &mut [u8]) {
    let len = s.len();
    let mut i = 0usize;
    while i < len {
        let n = utf_tab(s[i]);
        if n < 0 || i + n as usize > len {
            esc_all(&mut s[i..]);
            return;
        }
        if s[i] < 0x20 || s[i] == 0x7f {
            s[i] = b'?';
        }
        i += n as usize;
    }
}

/// escape_str: corta no primeiro NUL e em bufsize-1 bytes e troca o que não imprime por '?'.
pub fn escape_str(src: &[u8], bufsize: usize) -> Vec<u8> {
    let end = src.iter().position(|&c| c == 0).unwrap_or(src.len());
    let n = end.min(bufsize.saturating_sub(1));
    let mut d = src[..n].to_vec();
    if unsafe { UTF_SW } < 0 {
        esc_all(&mut d);
    } else {
        esc_ctl(&mut d);
    }
    d
}

/// u8charlen do escape.c do procps-ng 4.0.6 (mudou em relação ao 4.0.4): valida UTF-8 e troca
/// por '?' o que é inválido, controle (< 0x20, DEL, U+0080–U+009F) ou de uso privado (PUA).
fn u8charlen6(s: &mut [u8]) {
    let mut i = 0usize;
    let mut size = s.len();
    while size > 0 {
        let c0 = s[i];
        let at = |k: usize| -> u32 { s[i + k] as u32 };
        let mut n: isize;
        let mut definitely = false;
        let mut ok = false;
        if c0 <= 0x7f {
            n = 1;
        } else {
            n = -1;
            if size >= 2 && (s[i + 1] & 0xc0) == 0x80 {
                if (0xc2..=0xdf).contains(&c0) {
                    n = 2;
                } else if size >= 3 && (s[i + 2] & 0xc0) == 0x80 {
                    let x = (at(0) << 16) + (at(1) << 8) + at(2);
                    if (0xee8080..=0xefa3bf).contains(&x) {
                        definitely = true;
                    } else {
                        let x = at(0) << 6 | (at(1) & 0x3f);
                        if (0x3820..=0x3b5f).contains(&x) || (0x3b80..=0x3bff).contains(&x) {
                            n = 3;
                            ok = true;
                        } else if size >= 4 && (s[i + 3] & 0xc0) == 0x80 {
                            let y = (at(0) << 24) + (at(1) << 16) + (at(2) << 8) + at(3);
                            if (0xf3b08080..=0xf3bfbfbd).contains(&y) || (0xf4808080..=0xf48fbfbd).contains(&y) {
                                definitely = true;
                            } else if (0x3c10..=0x3d0f).contains(&x) {
                                n = 4;
                                ok = true;
                            }
                        }
                    }
                }
            }
            if definitely {
                n = -1;
            }
        }
        if !ok {
            // esc_maybe
            if n < 0 || s[i] < 0x20 || s[i] == 0x7f || (s[i] == 0xc2 && n == 2 && (0x80..=0x9f).contains(&s[i + 1])) {
                s[i] = b'?';
                n = 1;
            }
        }
        i += n as usize;
        size -= n as usize;
    }
}

/// escape_str do procps-ng 4.0.6: corta no NUL e em bufsize-1; fora de UTF-8 troca por '?' tudo
/// que o isprint() do locale não aceita.
pub fn escape_str6(src: &[u8], bufsize: usize) -> Vec<u8> {
    let end = src.iter().position(|&c| c == 0).unwrap_or(src.len());
    let n = end.min(bufsize.saturating_sub(1));
    let mut d = src[..n].to_vec();
    if unsafe { UTF_SW } < 0 {
        for c in d.iter_mut() {
            if unsafe { libc::isprint(*c as i32) } == 0 {
                *c = b'?';
            }
        }
    } else {
        u8charlen6(&mut d);
    }
    d
}

pub fn read_file(path: &[u8], max: usize) -> Option<Vec<u8>> {
    use std::io::Read;
    let p = std::ffi::OsStr::from_bytes(path);
    let mut f = std::fs::File::open(p).ok()?;
    let mut v = Vec::with_capacity(512.min(max));
    let mut buf = [0u8; 4096];
    loop {
        match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let room = max - v.len();
                v.extend_from_slice(&buf[..n.min(room)]);
                if v.len() >= max {
                    break;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => {
                if v.is_empty() {
                    return None;
                }
                break;
            }
        }
    }
    Some(v)
}

/// read_unvectored: NUL e '\n' viram espaço (menos os NUL do fim) e um espaço final some.
pub(crate) fn read_unvectored(path: &[u8]) -> Vec<u8> {
    let Some(mut d) = read_file(path, MAX_BUFSZ - 1) else { return Vec::new() };
    let n = d.len();
    if n > 0 {
        let mut i = n;
        while i > 0 && d[i - 1] == 0 {
            i -= 1;
        }
        while i > 0 {
            i -= 1;
            if d[i] == b'\n' || d[i] == 0 {
                d[i] = b' ';
            }
        }
        if d[n - 1] == b' ' {
            d[n - 1] = 0;
        }
    }
    d
}

pub struct Task {
    pub pid: i32,
    pub tgid: i32,
    pub cmd: Vec<u8>,
    pub state: u8,
    pub ppid: i32,
    pub pgrp: i32,
    pub session: i32,
    pub tty: i32,
    pub tpgid: i32,
    pub utime: u64,
    pub stime: u64,
    pub start: u64,
    pub ruid: u32,
    pub euid: u32,
    pub rgid: u32,
    pub sigcatch: Vec<u8>,
    dir: Vec<u8>,
}

fn parse_i64(s: &[u8]) -> i64 {
    // strtol simples: sinal e dígitos
    let mut i = 0;
    let mut neg = false;
    if i < s.len() && (s[i] == b'-' || s[i] == b'+') {
        neg = s[i] == b'-';
        i += 1;
    }
    let mut v: i64 = 0;
    while i < s.len() && s[i].is_ascii_digit() {
        v = v.wrapping_mul(10).wrapping_add((s[i] - b'0') as i64);
        i += 1;
    }
    if neg {
        -v
    } else {
        v
    }
}

impl Task {
    /// Lê /proc/<pid> (ou /proc/<pid>/task/<tid>). None se sumiu ou não deu para ler.
    pub fn read(dir: Vec<u8>, pid: i32, tgid: i32) -> Option<Task> {
        let mut p = dir.clone();
        p.extend_from_slice(b"/stat");
        let st = read_file(&p, 4096)?;
        let open = st.iter().position(|&c| c == b'(')?;
        let close = st.iter().rposition(|&c| c == b')')?;
        if close < open {
            return None;
        }
        let mut raw = st[open + 1..close].to_vec();
        raw.truncate(63);
        let cmd = if v6() { escape_str6(&raw, 64) } else { escape_str(&raw, 64) };
        let rest = &st[close + 1..];
        let f: Vec<&[u8]> = rest.split(|&c| c == b' ').filter(|x| !x.is_empty()).collect();
        if f.len() < 20 {
            return None;
        }
        let state = f[0][0];
        let ppid = parse_i64(f[1]) as i32;
        let pgrp = parse_i64(f[2]) as i32;
        let session = parse_i64(f[3]) as i32;
        let tty = parse_i64(f[4]) as i32;
        let tpgid = parse_i64(f[5]) as i32;
        let utime = parse_i64(f[11]) as u64;
        let stime = parse_i64(f[12]) as u64;
        let start = parse_i64(f[19]) as u64;

        let mut p = dir.clone();
        p.extend_from_slice(b"/status");
        let stt = read_file(&p, 64 * 1024)?;
        let (mut ruid, mut euid, mut rgid) = (0u32, 0u32, 0u32);
        let mut sigcatch = Vec::new();
        for line in stt.split(|&c| c == b'\n') {
            if let Some(v) = line.strip_prefix(b"Uid:") {
                let n: Vec<&[u8]> = v.split(|&c| c == b'\t' || c == b' ').filter(|x| !x.is_empty()).collect();
                if n.len() >= 2 {
                    ruid = parse_i64(n[0]) as u32;
                    euid = parse_i64(n[1]) as u32;
                }
            } else if let Some(v) = line.strip_prefix(b"Gid:") {
                let n: Vec<&[u8]> = v.split(|&c| c == b'\t' || c == b' ').filter(|x| !x.is_empty()).collect();
                if !n.is_empty() {
                    rgid = parse_i64(n[0]) as u32;
                }
            } else if let Some(v) = line.strip_prefix(b"SigCgt:") {
                sigcatch = v.iter().copied().filter(|c| !c.is_ascii_whitespace()).collect();
            }
        }
        Some(Task { pid, tgid, cmd, state, ppid, pgrp, session, tty, tpgid, utime, stime, start, ruid, euid, rgid, sigcatch, dir })
    }

    /// Linha de comando como a libproc2 mostra (fill_cmdline_cvt).
    pub fn cmdline(&self) -> Vec<u8> {
        if v6() {
            return self.cmdline6();
        }
        let mut p = self.dir.clone();
        p.extend_from_slice(b"/cmdline");
        let src = read_unvectored(&p);
        let len = src.iter().position(|&c| c == 0).unwrap_or(src.len());
        if len > 0 {
            return escape_str(&src, MAX_BUFSZ);
        }
        // escape_command com colchetes e " <defunct>"
        let mut out = Vec::with_capacity(self.cmd.len() + 12);
        out.push(b'[');
        out.extend_from_slice(&escape_str(&self.cmd, MAX_BUFSZ));
        out.push(b']');
        if self.state == b'Z' {
            out.extend_from_slice(b" <defunct>");
        }
        out
    }

    /// fill_cmdline_cvt do 4.0.6: se o arquivo tem algum byte, escape dele (mesmo que dê vazio);
    /// senão "[comm]" (+ " <defunct>"); vazio vira "-".
    fn cmdline6(&self) -> Vec<u8> {
        let mut p = self.dir.clone();
        p.extend_from_slice(b"/cmdline");
        let src = read_unvectored(&p);
        let out = if !src.is_empty() {
            escape_str6(&src, MAX_BUFSZ)
        } else {
            let over = if self.state == b'Z' { 12 } else { 2 };
            let mut o = Vec::with_capacity(self.cmd.len() + 12);
            o.push(b'[');
            o.extend_from_slice(&escape_str6(&self.cmd, MAX_BUFSZ - over));
            o.push(b']');
            if self.state == b'Z' {
                o.extend_from_slice(b" <defunct>");
            }
            o
        };
        if out.is_empty() {
            b"-".to_vec()
        } else {
            out
        }
    }

    /// file2strvec da libproc2: separa em NUL e '\n'; arquivo vazio ou que não abre vira ["-"].
    pub fn strvec(&self, what: &[u8]) -> Vec<Vec<u8>> {
        let mut p = self.dir.clone();
        p.push(b'/');
        p.extend_from_slice(what);
        let d = read_file(&p, usize::MAX >> 1).unwrap_or_default();
        if d.is_empty() {
            return vec![b"-".to_vec()];
        }
        let mut v: Vec<Vec<u8>> = d.split(|&c| c == 0 || c == b'\n').map(|x| x.to_vec()).collect();
        if d.last() == Some(&0) {
            v.pop();
        }
        v
    }

}

/// Inodes dos namespaces de um pid, na ordem da libproc2 (0 quando não dá para ler).
pub const NS_NAMES: [&str; 8] = ["cgroup", "ipc", "mnt", "net", "pid", "time", "user", "uts"];

pub fn ns_read(pid: i32) -> [u64; 8] {
    let mut r = [0u64; 8];
    for (i, n) in NS_NAMES.iter().enumerate() {
        let p = format!("/proc/{}/ns/{}", pid, n);
        if let Ok(m) = std::fs::metadata(&p) {
            use std::os::unix::fs::MetadataExt;
            r[i] = m.ino();
        }
    }
    r
}

// ---------------------------------------------------------------- terminal (devname.c)

fn major_of(d: u32) -> u32 {
    (d >> 8) & 0xfff
}
fn minor_of(d: u32) -> u32 {
    ((d >> 12) & 0xfff00) | (d & 0xff)
}

fn stat_rdev(path: &[u8]) -> Option<(u32, u32)> {
    let c = CString::new(path).ok()?;
    let mut sb: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe { libc::stat(c.as_ptr(), &mut sb) } < 0 {
        return None;
    }
    let r = sb.st_rdev;
    Some((libc::major(r) as u32, libc::minor(r) as u32))
}

struct TtyMap {
    name: Vec<u8>,
    major: u32,
    first: u32,
    last: u32,
}

pub struct TtyNames {
    map: Option<Vec<TtyMap>>,
}

fn atoi_prefix(s: &[u8]) -> (i64, usize) {
    let mut i = 0;
    let mut neg = false;
    while i < s.len() && (s[i] == b' ' || (9..=13).contains(&s[i])) {
        i += 1;
    }
    if i < s.len() && (s[i] == b'-' || s[i] == b'+') {
        neg = s[i] == b'-';
        i += 1;
    }
    let st = i;
    let mut v: i64 = 0;
    while i < s.len() && s[i].is_ascii_digit() {
        v = v.wrapping_mul(10).wrapping_add((s[i] - b'0') as i64);
        i += 1;
    }
    (if neg { -v } else { v }, if i == st { 0 } else { i })
}

fn find(h: &[u8], n: &[u8], from: usize) -> Option<usize> {
    if from > h.len() {
        return None;
    }
    h[from..].windows(n.len()).position(|w| w == n).map(|k| k + from)
}

impl TtyNames {
    pub fn new() -> Self {
        TtyNames { map: None }
    }

    fn load(&mut self) {
        let mut out: Vec<TtyMap> = Vec::new();
        if let Some(buf) = read_file(b"/proc/tty/drivers", 9999) {
            let mut p = 0usize;
            while let Some(k) = find(&buf, b" /dev/", p) {
                p = k + 6;
                let Some(sp) = buf[p..].iter().position(|&c| c == b' ') else { continue };
                let end = p + sp;
                let mut len = end - p;
                if len >= 3 && &buf[end - 2..end] == b"%d" {
                    len -= 2;
                }
                len = len.min(31);
                let name = buf[p..p + len].to_vec();
                p = end;
                while p < buf.len() && buf[p] == b' ' {
                    p += 1;
                }
                let (maj, _) = atoi_prefix(&buf[p..]);
                while p < buf.len() && buf[p].is_ascii_digit() {
                    p += 1;
                }
                while p < buf.len() && buf[p] == b' ' {
                    p += 1;
                }
                // sscanf "%u-%u"
                let r = &buf[p..];
                let (a, la) = atoi_prefix(r);
                if la == 0 {
                    continue;
                }
                let (first, last) = if r.get(la) == Some(&b'-') {
                    let (b, lb) = atoi_prefix(&r[la + 1..]);
                    if lb == 0 {
                        (a, a)
                    } else {
                        (a, b)
                    }
                } else {
                    (a, a)
                };
                out.push(TtyMap { name, major: maj as u32, first: first as u32, last: last as u32 });
            }
        }
        out.reverse();
        self.map = Some(out);
    }

    fn driver_name(&mut self, maj: u32, min: u32) -> Option<Vec<u8>> {
        if self.map.is_none() {
            self.load();
        }
        let m = self.map.as_ref().unwrap().iter().find(|t| t.major == maj && t.first <= min && t.last >= min)?;
        let mut b = format!("/dev/{}{}", String::from_utf8_lossy(&m.name), min).into_bytes();
        let mut r = stat_rdev(&b);
        if r.is_none() {
            b = format!("/dev/{}/{}", String::from_utf8_lossy(&m.name), min).into_bytes();
            r = stat_rdev(&b);
        }
        let (rmaj, rmin) = r?;
        if rmin != min || rmaj != maj {
            return None;
        }
        Some(b)
    }

    pub fn dev_to_tty(&mut self, dev: u32, pid: i32) -> Vec<u8> {
        if dev == 0 {
            return b"?".to_vec();
        }
        let (maj, min) = (major_of(dev), minor_of(dev));
        let name = self
            .driver_name(maj, min)
            .or_else(|| link_name(maj, min, pid, "fd/2"))
            .or_else(|| guess_name(maj, min))
            .or_else(|| link_name(maj, min, pid, "fd/255"));
        let Some(n) = name else { return b"?".to_vec() };
        let mut t: &[u8] = &n;
        if t.starts_with(b"/dev/") && t.len() > 5 {
            t = &t[5..];
        }
        t.iter().map(|&c| if c <= b' ' || c > 126 { b'?' } else { c }).collect()
    }
}

fn link_name(maj: u32, min: u32, pid: i32, what: &str) -> Option<Vec<u8>> {
    let p = format!("/proc/{}/{}", pid, what);
    let l = std::fs::read_link(&p).ok()?;
    let b = l.as_os_str().as_bytes().to_vec();
    if b.is_empty() || b.len() >= 127 {
        return None;
    }
    let (rmaj, rmin) = stat_rdev(&b)?;
    if rmin != min || rmaj != maj {
        return None;
    }
    Some(b)
}

fn guess_name(maj: u32, min: u32) -> Option<Vec<u8>> {
    let mut tmpmin = min;
    let b = match maj {
        4 if min < 64 => format!("/dev/tty{}", min),
        4 if min < 128 => format!("/dev/ttyS{}", min - 64),
        3 | 4 => {
            if maj == 4 {
                tmpmin = min & 0x3f;
            }
            if tmpmin > 255 {
                return None;
            }
            let t0 = b"pqrstuvwxyzabcde"[(tmpmin >> 4) as usize] as char;
            let t1 = b"0123456789abcdef"[(tmpmin & 0xf) as usize] as char;
            format!("/dev/tty{}{}", t0, t1)
        }
        11 => format!("/dev/ttyB{}", min),
        17 => format!("/dev/ttyH{}", min),
        19 => format!("/dev/ttyC{}", min),
        22 | 23 => format!("/dev/ttyD{}", min),
        24 => format!("/dev/ttyE{}", min),
        32 => format!("/dev/ttyX{}", min),
        43 => format!("/dev/ttyI{}", min),
        46 => format!("/dev/ttyR{}", min),
        48 => format!("/dev/ttyL{}", min),
        57 => format!("/dev/ttyP{}", min),
        71 => format!("/dev/ttyF{}", min),
        75 => format!("/dev/ttyW{}", min),
        78 | 112 => format!("/dev/ttyM{}", min),
        105 => format!("/dev/ttyV{}", min),
        136..=143 => format!("/dev/pts/{}", min + (maj - 136) * 256),
        148 => format!("/dev/ttyT{}", min),
        154 => format!("/dev/ttySR{}", min),
        156 => format!("/dev/ttySR{}", min + 256),
        164 => format!("/dev/ttyCH{}", min),
        166 => format!("/dev/ttyACM{}", min),
        172 => format!("/dev/ttyMX{}", min),
        174 => format!("/dev/ttySI{}", min),
        188 => format!("/dev/ttyUSB{}", min),
        208 => format!("/dev/ttyU{}", min),
        216 => format!("/dev/ttyUB{}", min),
        224 => format!("/dev/ttyY{}", min),
        227 => format!("/dev/3270/tty{}", min),
        229 => format!("/dev/iseries/vtty{}", min),
        256 => format!("/dev/ttyEQ{}", min),
        _ => return None,
    };
    let b = b.into_bytes();
    let (rmaj, rmin) = stat_rdev(&b)?;
    if rmin != min || rmaj != maj {
        return None;
    }
    Some(b)
}

pub fn hertz() -> u64 {
    let h = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    if h > 0 {
        h as u64
    } else {
        100
    }
}

pub fn uptime_secs() -> f64 {
    read_file(b"/proc/uptime", 256)
        .and_then(|d| {
            let s = String::from_utf8_lossy(&d).into_owned();
            s.split_whitespace().next().and_then(|x| x.parse::<f64>().ok())
        })
        .unwrap_or(0.0)
}

pub fn ppid_of(pid: i32) -> Option<i32> {
    let st = read_file(format!("/proc/{}/stat", pid).as_bytes(), 4096)?;
    let close = st.iter().rposition(|&c| c == b')')?;
    let f: Vec<&[u8]> = st[close + 1..].split(|&c| c == b' ').filter(|x| !x.is_empty()).collect();
    Some(parse_i64(f.get(1)?) as i32)
}
