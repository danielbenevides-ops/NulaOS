//! pmap do procps-ng 4.0.6, mesma saída byte a byte.
//!
//! É quase uma tradução linha a linha do pmap.c: a leitura do maps/smaps usa o fgets da libc
//! (com o mesmo buffer de 1024 bytes, que corta linhas longas no mesmo ponto), o sscanf da libc
//! (mesmas regras de conversão) e o printf da libc (mesma formatação e mesmo buffer do stdout).
//! O que muda é que não há libproc2: pid, tgid, linha de comando e início da pilha são lidos aqui
//! do jeito que a libproc2 lê (readproc com lista de pids).

use crate::cio::{self, cstr, out, warnx};
use crate::getopt::{Ev, Getopt, Has, LongOpt};
use crate::proc;
use std::ffi::CString;

extern "C" {
    static mut stdout: *mut libc::FILE;
    fn mblen(s: *const libc::c_char, n: libc::size_t) -> libc::c_int;
    fn putc(c: libc::c_int, f: *mut libc::FILE) -> libc::c_int;
}

type Cs = *const libc::c_char;

macro_rules! c {
    ($s:expr) => {
        concat!($s, "\0").as_ptr() as *const libc::c_char
    };
}

static LONGOPTS: [LongOpt; 12] = [
    LongOpt { name: "extended", has: Has::No, val: b'x' as i32 },
    LongOpt { name: "device", has: Has::No, val: b'd' as i32 },
    LongOpt { name: "quiet", has: Has::No, val: b'q' as i32 },
    LongOpt { name: "range", has: Has::Req, val: b'A' as i32 },
    LongOpt { name: "help", has: Has::No, val: b'h' as i32 },
    LongOpt { name: "version", has: Has::No, val: b'V' as i32 },
    LongOpt { name: "read-rc", has: Has::No, val: b'c' as i32 },
    LongOpt { name: "read-rc-from", has: Has::Req, val: b'C' as i32 },
    LongOpt { name: "create-rc", has: Has::No, val: b'n' as i32 },
    LongOpt { name: "create-rc-to", has: Has::Req, val: b'N' as i32 },
    LongOpt { name: "show-path", has: Has::No, val: b'p' as i32 },
    LongOpt { name: "use-kernel-name", has: Has::No, val: b'k' as i32 },
];

const DETAIL_LENGTH: usize = 32;
const NUM_LENGTH: usize = 21;
const VMFLAGS_LENGTH: usize = 128;

struct ListNode {
    description: [u8; DETAIL_LENGTH],
    value_str: [u8; NUM_LENGTH],
    value: libc::c_ulong,
    total: libc::c_ulong,
    max_width: i32,
}

/// Um processo como a libproc2 devolve pro pmap.
struct Pid {
    tgid: i32,
    cmdline: CString,
    start_stack: u64,
}

enum Nome {
    Fixo(Vec<u8>),
    Buf(usize),
}

struct St {
    mapbuf: [u8; 1024],
    range_low: libc::c_ulong,
    range_high: libc::c_ulong,
    c_option: bool,
    d_option: bool,
    q_option: bool,
    x_option: bool,
    x_big: i32,
    map_desc_showpath: bool,
    shm_minor: u32,
    list: Vec<ListNode>,
    cnf: Vec<Vec<u8>>,
    /// a variável global `start_To_Avoid_Warning` do C (sobrevive de um pid pro outro)
    start_g: libc::c_ulong,
}

fn usage(to_err: bool) -> ! {
    let mut t = b"\nUsage:\n ".to_vec();
    t.extend_from_slice(cio::prog());
    t.extend_from_slice(include_bytes!("pmap.help"));
    if to_err {
        cio::err(&t);
        cio::exit(1);
    }
    out(&t);
    cio::exit(0);
}

fn so() -> *mut libc::FILE {
    unsafe { stdout }
}

fn strlen(p: &[u8]) -> usize {
    p.iter().position(|&c| c == 0).unwrap_or(p.len())
}

fn justify_print(s: &[u8], width: i32, right: bool) -> i32 {
    let cs = cstr(s);
    if width < 1 {
        unsafe { libc::puts(cs.as_ptr()) };
        width
    } else {
        let len = s.len() as i32;
        let w = if width < len { len } else { width };
        unsafe {
            if right {
                libc::printf(c!("%*.*s "), w, w, cs.as_ptr());
            } else {
                libc::printf(c!("%-*.*s "), w, w, cs.as_ptr());
            }
        }
        w
    }
}

fn integer_width(mut n: u64) -> i32 {
    let mut r = (n == 0) as i32;
    while n != 0 {
        r += 1;
        n /= 10;
    }
    r
}

fn is_unimportant(s: &[u8]) -> bool {
    matches!(
        s,
        b"AnonHugePages" | b"KernelPageSize" | b"MMUPageSize" | b"Shared_Dirty" | b"Private_Dirty" | b"Shared_Clean" | b"Private_Clean" | b"VmFlags"
    )
}

impl St {
    fn is_enabled(&self, s: &[u8]) -> bool {
        if self.x_big == 1 {
            return !is_unimportant(s);
        }
        if self.c_option {
            return self.cnf.iter().any(|d| d.as_slice() == s);
        }
        true
    }

    fn fgets(&mut self, f: *mut libc::FILE) -> bool {
        unsafe { !libc::fgets(self.mapbuf.as_mut_ptr() as *mut libc::c_char, 1024, f).is_null() }
    }

    fn mb(&self) -> Cs {
        self.mapbuf.as_ptr() as Cs
    }

    fn mlen(&self) -> usize {
        strlen(&self.mapbuf)
    }

    /// Limpa o que não é caractere válido no locale (mblen < 0 vira '?'), como o C.
    fn clean_mapbuf(&mut self) {
        let n = self.mlen();
        if let Some(p) = self.mapbuf[..n].iter().position(|&c| c == b'\n') {
            self.mapbuf[p] = 0;
        }
        let mut i = 0usize;
        loop {
            let len = self.mlen();
            if i >= len {
                break;
            }
            let r = unsafe { mblen(self.mapbuf.as_ptr().add(i) as Cs, len - i) };
            if r < 0 {
                self.mapbuf[i] = b'?';
                i += 1;
            } else {
                i += r as usize;
            }
        }
    }

    /// Como no C, o nome pode ser um ponteiro pra dentro do mapbuf: no -x ele só é impresso na
    /// linha "Swap:", quando o mapbuf já tem outra linha, e o C imprime o que estiver lá.
    fn mapping_name(&self, p: &Pid, addr: u64, len: u64, dev_major: u32, dev_minor: u32, inode: u64, use_kname: bool) -> Nome {
        let mb = &self.mapbuf[..self.mlen()];
        let has = |n: &[u8]| mb.windows(n.len()).any(|w| w == n);
        if dev_major == 0 && dev_minor == self.shm_minor && has(b"/SYSV") {
            return Nome::Fixo(format!("  [ shmid=0x{:x} ]", inode).into_bytes());
        }
        if let Some(k) = mb.iter().rposition(|&c| c == b'/') {
            if self.map_desc_showpath {
                let f = mb.iter().position(|&c| c == b'/').unwrap();
                return Nome::Buf(f);
            }
            return if k + 1 < mb.len() { Nome::Buf(k + 1) } else { Nome::Buf(k) };
        }
        if use_kname {
            if let Some(k) = mb.iter().rposition(|&c| c == b']') {
                if k + 1 == mb.len() {
                    if let Some(o) = mb.iter().position(|&c| c == b'[') {
                        return Nome::Buf(o);
                    }
                }
            }
        }
        if p.start_stack >= addr && p.start_stack <= addr.wrapping_add(len) {
            Nome::Fixo(b"  [ stack ]".to_vec())
        } else {
            Nome::Fixo(b"  [ anon ]".to_vec())
        }
    }

    fn nome(&self, n: &Nome) -> CString {
        match n {
            Nome::Fixo(v) => cstr(v),
            Nome::Buf(o) => cstr(&self.mapbuf[*o..]),
        }
    }

    fn print_extended_maps(&mut self, f: *mut libc::FILE) {
        let mut perms = [0u8; DETAIL_LENGTH];
        let mut map_desc = [0u8; 128];
        let mut detail_desc = [0u8; DETAIL_LENGTH];
        let mut value_str = [0u8; NUM_LENGTH];
        let mut start = [0u8; NUM_LENGTH];
        let mut end = [0u8; NUM_LENGTH];
        let mut offset = [0u8; NUM_LENGTH];
        let mut inode = [0u8; NUM_LENGTH];
        let mut dev = [0u8; 64];
        let mut vmflags = [0u8; VMFLAGS_LENGTH];
        let (mut maxw1, mut maxw2, mut maxw3, mut maxw4, mut maxw5, mut maxwv) = (0i32, 0i32, 0i32, 0i32, 0i32, 0i32);
        let mut has_vmflags = false;
        let mut cc: libc::c_char = 0;
        macro_rules! p {
            ($a:expr) => {
                $a.as_mut_ptr() as *mut libc::c_char
            };
        }
        let detail = |st: &St, dd: &mut [u8; DETAIL_LENGTH], vs: &mut [u8; NUM_LENGTH], cc: &mut libc::c_char| -> i32 {
            unsafe { libc::sscanf(st.mb(), c!("%31[^:]: %20[0-9] kB %c"), dd.as_mut_ptr() as *mut libc::c_char, vs.as_mut_ptr() as *mut libc::c_char, cc as *mut libc::c_char) }
        };

        let mut ret = self.fgets(f);
        let mut firstmapping = 2;
        while ret {
            map_desc[0] = 0;
            let nfields = unsafe {
                libc::sscanf(
                    self.mb(),
                    c!("%20[0-9a-f]-%20[0-9a-f] %31s %20[0-9a-f] %63[0-9a-f:] %20s %127[^\n]"),
                    p!(start),
                    p!(end),
                    p!(perms),
                    p!(offset),
                    p!(dev),
                    p!(inode),
                    p!(map_desc),
                )
            };
            if nfields < 6 {
                cio::errx(1, b"Unknown format in smaps file!");
            }
            let mut c = self.mapbuf[self.mlen().wrapping_sub(1).min(1023)];
            if self.mlen() == 0 {
                c = 0;
            }
            while c != b'\n' {
                self.fgets(f);
                if self.mapbuf[0] == 0 {
                    cio::errx(1, b"Unknown format in smaps file!");
                }
                let l = self.mlen();
                c = if l == 0 { 0 } else { self.mapbuf[l - 1] };
            }
            let sl = |a: &[u8]| strlen(a) as i32;
            maxw1 = maxw1.max(sl(&start));
            maxw2 = maxw2.max(sl(&perms));
            maxw3 = maxw3.max(sl(&offset));
            maxw4 = maxw4.max(sl(&dev));
            maxw5 = maxw5.max(sl(&inode));

            ret = self.fgets(f);
            let mut nf = if ret { detail(self, &mut detail_desc, &mut value_str, &mut cc) } else { 0 };
            let mut li = 0usize;
            while ret && nf == 2 {
                let dd = detail_desc[..strlen(&detail_desc)].to_vec();
                if self.is_enabled(&dd) {
                    if li >= self.list.len() {
                        if firstmapping != 2 {
                            // assert(firstmapping == 2) do C
                            cio::err(b"pmap: pmap.c: assertion failed\n");
                            unsafe { libc::abort() };
                        }
                        let mut n = ListNode { description: [0; DETAIL_LENGTH], value_str: [0; NUM_LENGTH], value: 0, total: 0, max_width: 0 };
                        n.description = detail_desc;
                        n.max_width = if !self.q_option { dd.len() as i32 } else { 0 };
                        self.list.push(n);
                    } else if self.list[li].description[..strlen(&self.list[li].description)] != dd[..] {
                        let mut m = b"ERROR: inconsistent detail field in smaps file, line:\n ".to_vec();
                        m.extend_from_slice(&self.mapbuf[..self.mlen()]);
                        cio::errx(1, &m);
                    }
                    let q = self.q_option;
                    let node = &mut self.list[li];
                    node.value_str = value_str;
                    unsafe { libc::sscanf(value_str.as_ptr() as Cs, c!("%lu"), &mut node.value as *mut libc::c_ulong) };
                    if firstmapping == 2 {
                        node.total = node.total.wrapping_add(node.value);
                        if q {
                            let w = strlen(&node.value_str) as i32;
                            if w > node.max_width {
                                node.max_width = w;
                            }
                        }
                    }
                    li += 1;
                }
                ret = self.fgets(f);
                nf = if ret { detail(self, &mut detail_desc, &mut value_str, &mut cc) } else { 0 };
            }

            let nf = if ret { unsafe { libc::sscanf(self.mb(), c!("VmFlags: %127[a-z ]"), p!(vmflags)) } } else { 0 };
            if nf == 1 {
                let mut len = strlen(&vmflags);
                if len > 0 && vmflags[len - 1] == b' ' {
                    len -= 1;
                    vmflags[len] = 0;
                }
                if len as i32 > maxwv {
                    maxwv = len as i32;
                }
                has_vmflags = true;
                ret = self.fgets(f);
            }

            if firstmapping == 2 {
                if !ret {
                    firstmapping = 1;
                    unsafe { libc::fseek(f, 0, libc::SEEK_SET) };
                    ret = self.fgets(f);
                    if !self.q_option {
                        for n in self.list.iter_mut() {
                            let w = integer_width(n.total as u64);
                            if w > n.max_width {
                                n.max_width = w;
                            }
                        }
                    }
                }
            } else {
                if firstmapping != 0 && !self.q_option {
                    maxw1 = justify_print(b"Address", maxw1, true);
                    if self.is_enabled(b"Perm") {
                        maxw2 = justify_print(b"Perm", maxw2, true);
                    }
                    if self.is_enabled(b"Offset") {
                        maxw3 = justify_print(b"Offset", maxw3, true);
                    }
                    if self.is_enabled(b"Device") {
                        maxw4 = justify_print(b"Device", maxw4, true);
                    }
                    if self.is_enabled(b"Inode") {
                        maxw5 = justify_print(b"Inode", maxw5, true);
                    }
                    for n in &self.list {
                        justify_print(&n.description[..strlen(&n.description)], n.max_width, true);
                    }
                    if has_vmflags && self.is_enabled(b"VmFlags") {
                        maxwv = justify_print(b"VmFlags", maxwv, true);
                    }
                    if self.is_enabled(b"Mapping") {
                        justify_print(b"Mapping", 0, false);
                    } else {
                        unsafe { libc::printf(c!("\n")) };
                    }
                }
                unsafe {
                    libc::printf(c!("%*s"), maxw1, start.as_ptr() as Cs);
                    if self.is_enabled(b"Perm") {
                        libc::printf(c!(" %*s"), maxw2, perms.as_ptr() as Cs);
                    }
                    if self.is_enabled(b"Offset") {
                        libc::printf(c!(" %*s"), maxw3, offset.as_ptr() as Cs);
                    }
                    if self.is_enabled(b"Device") {
                        libc::printf(c!(" %*s"), maxw4, dev.as_ptr() as Cs);
                    }
                    if self.is_enabled(b"Inode") {
                        libc::printf(c!(" %*s"), maxw5, inode.as_ptr() as Cs);
                    }
                    for n in &self.list {
                        libc::printf(c!(" %*s"), n.max_width, n.value_str.as_ptr() as Cs);
                    }
                    if has_vmflags && self.is_enabled(b"VmFlags") {
                        libc::printf(c!(" %*s"), maxwv, vmflags.as_ptr() as Cs);
                    }
                    if self.is_enabled(b"Mapping") {
                        let md = &map_desc[..strlen(&map_desc)];
                        let shown: &[u8] = if self.map_desc_showpath {
                            md
                        } else {
                            match md.iter().rposition(|&c| c == b'/') {
                                Some(k) => &md[k + 1..],
                                None => md,
                            }
                        };
                        let cs = cstr(shown);
                        libc::printf(c!(" %s"), cs.as_ptr());
                    }
                    libc::printf(c!("\n"));
                }
                firstmapping = 0;
            }
        }
        if !self.q_option && !self.list.is_empty() {
            let mut gap = maxw1 + 1;
            if self.is_enabled(b"Perm") {
                gap += maxw2 + 1;
            }
            if self.is_enabled(b"Offset") {
                gap += maxw3 + 1;
            }
            if self.is_enabled(b"Device") {
                gap += maxw4 + 1;
            }
            if self.is_enabled(b"Inode") {
                gap += maxw5 + 1;
            }
            unsafe {
                for _ in 0..gap {
                    putc(b' ' as i32, so());
                }
                for n in &self.list {
                    for _ in 0..n.max_width {
                        putc(b'=' as i32, so());
                    }
                    putc(b' ' as i32, so());
                }
                putc(b'\n' as i32, so());
                for _ in 0..gap {
                    putc(b' ' as i32, so());
                }
                for n in self.list.iter_mut() {
                    libc::printf(c!("%*lu "), n.max_width, n.total);
                    n.total = 0;
                }
                libc::fputs(c!("KB \n"), so());
            }
        }
    }

    fn one_proc(&mut self, p: &Pid, use_kname: bool) -> i32 {
        unsafe { libc::printf(c!("%u:   %s\n"), p.tgid as libc::c_uint, p.cmdline.as_ptr()) };
        let path = if self.x_option || self.x_big != 0 || self.c_option {
            format!("/proc/{}/smaps\0", p.tgid as u32)
        } else {
            format!("/proc/{}/maps\0", p.tgid as u32)
        };
        let fp = unsafe { libc::fopen(path.as_ptr() as Cs, c!("r")) };
        if fp.is_null() {
            return 1;
        }
        if self.x_big != 0 || self.c_option {
            self.print_extended_maps(fp);
            unsafe { libc::fclose(fp) };
            return 0;
        }
        let (mut maxw1, mut maxw2, mut maxw3, mut maxw4, mut maxw5) = (0i32, 0i32, 0i32, 0i32, 0i32);
        let mut total_shared: libc::c_ulong = 0;
        let mut total_private_readonly: libc::c_ulong = 0;
        let mut total_private_writeable: libc::c_ulong = 0;
        let mut diff: libc::c_ulong = 0;
        let mut end: libc::c_ulong = 0;
        let mut perms = [0u8; 32];
        let mut cp2: Option<Nome> = None;
        // no C estas quatro são declaradas dentro do laço sem valor inicial; na prática guardam o
        // valor da volta anterior (importa quando uma linha longa chega em dois pedaços)
        let mut file_offset: libc::c_ulonglong = 0;
        let mut inode: libc::c_ulonglong = 0;
        let mut dev_major: libc::c_uint = 0;
        let mut dev_minor: libc::c_uint = 0;
        let (mut rss, mut private_dirty, mut shared_dirty) = (0u64, 0u64, 0u64);
        let (mut total_rss, mut total_private_dirty, mut total_shared_dirty) = (0u64, 0u64, 0u64);

        if self.x_option {
            maxw1 = 16;
            maxw2 = 7;
            maxw3 = 7;
            maxw4 = 7;
            maxw5 = 5;
            if !self.q_option {
                maxw1 = justify_print(b"Address", maxw1, false);
                maxw2 = justify_print(b"Kbytes", maxw2, true);
                maxw3 = justify_print(b"RSS", maxw3, true);
                maxw4 = justify_print(b"Dirty", maxw4, true);
                maxw5 = justify_print(b"Mode", maxw5, false);
                justify_print(b"Mapping", 0, false);
            }
        }
        if self.d_option {
            maxw1 = 16;
            maxw2 = 7;
            maxw3 = 5;
            maxw4 = 16;
            maxw5 = 9;
            if !self.q_option {
                maxw1 = justify_print(b"Address", maxw1, false);
                maxw2 = justify_print(b"Kbytes", maxw2, true);
                maxw3 = justify_print(b"Mode", maxw3, false);
                maxw4 = justify_print(b"Offset", maxw4, false);
                maxw5 = justify_print(b"Device", maxw5, false);
                justify_print(b"Mapping", 0, false);
            }
        }

        while self.fgets(fp) {
            if self.mapbuf[0] >= b'A' && self.mapbuf[0] <= b'Z' {
                let mut key = [0u8; 21];
                let mut val: libc::c_ulonglong = 0;
                let n = unsafe { libc::sscanf(self.mb(), c!("%20[^:]: %llu"), key.as_mut_ptr() as *mut libc::c_char, &mut val as *mut libc::c_ulonglong) };
                if n == 2 {
                    let k = &key[..strlen(&key)];
                    if k == b"Rss" {
                        rss = val;
                        total_rss = total_rss.wrapping_add(val);
                        continue;
                    }
                    if k == b"Shared_Dirty" {
                        shared_dirty = val;
                        total_shared_dirty = total_shared_dirty.wrapping_add(val);
                        continue;
                    }
                    if k == b"Private_Dirty" {
                        private_dirty = val;
                        total_private_dirty = total_private_dirty.wrapping_add(val);
                        continue;
                    }
                    if k == b"Swap" {
                        if let Some(name) = &cp2 {
                            let cs = self.nome(name);
                            unsafe {
                                libc::printf(
                                    c!("%0*lx %*lu %*llu %*llu %*s %s\n"),
                                    maxw1,
                                    self.start_g,
                                    maxw2,
                                    diff >> 10,
                                    maxw3,
                                    rss,
                                    maxw4,
                                    private_dirty.wrapping_add(shared_dirty),
                                    maxw5,
                                    perms.as_ptr() as Cs,
                                    cs.as_ptr(),
                                )
                            };
                        }
                        rss = 0;
                        shared_dirty = 0;
                        private_dirty = 0;
                        diff = 0;
                        end = 0;
                        perms[0] = 0;
                        cp2 = None;
                        continue;
                    }
                }
                continue;
            }
            unsafe {
                libc::sscanf(
                    self.mb(),
                    c!("%lx-%lx %31s %llx %x:%x %llu"),
                    &mut self.start_g as *mut libc::c_ulong,
                    &mut end as *mut libc::c_ulong,
                    perms.as_mut_ptr() as *mut libc::c_char,
                    &mut file_offset as *mut libc::c_ulonglong,
                    &mut dev_major as *mut libc::c_uint,
                    &mut dev_minor as *mut libc::c_uint,
                    &mut inode as *mut libc::c_ulonglong,
                )
            };
            if end.wrapping_sub(1) < self.range_low {
                continue;
            }
            if self.range_high < self.start_g {
                break;
            }
            self.clean_mapbuf();
            diff = end.wrapping_sub(self.start_g);
            if perms[3] == b's' {
                total_shared = total_shared.wrapping_add(diff);
            }
            if perms[3] == b'p' {
                perms[3] = b'-';
                if perms[1] == b'w' {
                    total_private_writeable = total_private_writeable.wrapping_add(diff);
                } else {
                    total_private_readonly = total_private_readonly.wrapping_add(diff);
                }
            }
            perms[4] = b'-';
            perms[5] = 0;
            let start = self.start_g;
            if self.x_option {
                cp2 = Some(self.mapping_name(p, start, diff, dev_major, dev_minor, inode, use_kname));
                continue;
            }
            let nm = self.mapping_name(p, start, diff, dev_major, dev_minor, inode, use_kname);
            let name = self.nome(&nm);
            unsafe {
                if self.d_option {
                    libc::printf(
                        c!("%0*lx %*lu %*s %0*llx %*.*s%03x:%05x %s\n"),
                        maxw1,
                        start,
                        maxw2,
                        diff >> 10,
                        maxw3,
                        perms.as_ptr() as Cs,
                        maxw4,
                        file_offset,
                        maxw5 - 9,
                        maxw5 - 9,
                        c!(" "),
                        dev_major,
                        dev_minor,
                        name.as_ptr(),
                    );
                } else {
                    libc::printf(c!("%016lx %6luK %s %s\n"), start, diff >> 10, perms.as_ptr() as Cs, name.as_ptr());
                }
            }
        }
        unsafe { libc::fclose(fp) };
        let _ = end;
        if !self.q_option {
            let mapped = total_shared.wrapping_add(total_private_writeable).wrapping_add(total_private_readonly) >> 10;
            unsafe {
                if self.x_option {
                    justify_print(b"----------------", maxw1, false);
                    justify_print(b"-------", maxw2, true);
                    justify_print(b"-------", maxw3, true);
                    justify_print(b"-------", maxw4, true);
                    libc::printf(c!("\n"));
                    libc::printf(c!("%-*s "), maxw1, c!("total kB"));
                    libc::printf(c!("%*ld %*llu %*llu\n"), maxw2, mapped, maxw3, total_rss, maxw4, total_shared_dirty.wrapping_add(total_private_dirty));
                }
                if self.d_option {
                    libc::printf(
                        c!("mapped: %ldK    writeable/private: %ldK    shared: %ldK\n"),
                        mapped,
                        total_private_writeable >> 10,
                        total_shared >> 10,
                    );
                }
                if !self.x_option && !self.d_option {
                    libc::printf(c!(" total %16ldK\n"), mapped);
                }
            }
        }
        0
    }

    /// discover_shm_minor do C: cria um segmento SysV, procura em /proc/self/maps e apaga.
    fn discover_shm_minor(&mut self) {
        unsafe {
            let fp = libc::fopen(c!("/proc/self/maps"), c!("r"));
            if fp.is_null() {
                return;
            }
            let shmid = libc::shmget(libc::IPC_PRIVATE, 42, libc::IPC_CREAT | 0o666);
            if shmid == -1 {
                libc::fclose(fp);
                return;
            }
            let addr = libc::shmat(shmid, std::ptr::null(), libc::SHM_RDONLY);
            if addr as isize != -1 {
                let mut b = [0u8; 256];
                while !libc::fgets(b.as_mut_ptr() as *mut libc::c_char, 256, fp).is_null() {
                    let mut perms = [0u8; 32];
                    let (mut start, mut end): (libc::c_ulong, libc::c_ulong) = (0, 0);
                    let (mut off, mut inode): (libc::c_ulonglong, libc::c_ulonglong) = (0, 0);
                    let (mut maj, mut min): (libc::c_uint, libc::c_uint) = (0, 0);
                    let n = libc::sscanf(
                        b.as_ptr() as Cs,
                        c!("%lx-%lx %31s %llx %x:%x %llu"),
                        &mut start as *mut libc::c_ulong,
                        &mut end as *mut libc::c_ulong,
                        perms.as_mut_ptr() as *mut libc::c_char,
                        &mut off as *mut libc::c_ulonglong,
                        &mut maj as *mut libc::c_uint,
                        &mut min as *mut libc::c_uint,
                        &mut inode as *mut libc::c_ulonglong,
                    );
                    if n < 6 {
                        continue;
                    }
                    if start > addr as libc::c_ulong || maj != 0 || perms[3] != b's' {
                        continue;
                    }
                    let l = strlen(&b);
                    if b[..l].windows(5).any(|w| w == b"/SYSV") {
                        self.shm_minor = min;
                        break;
                    }
                }
                if libc::shmdt(addr) != 0 {
                    libc::perror(c!("shared memory detach"));
                }
            }
            libc::fclose(fp);
            if libc::shmctl(shmid, libc::IPC_RMID, std::ptr::null_mut()) != 0 && cio::errno() != libc::EINVAL {
                libc::perror(c!("shared memory remove"));
            }
        }
    }
}

/// Lê os processos pedidos do jeito do readproc com lista de pids (PIDS_SELECT_PID).
fn pids_select(list: &[u32]) -> Vec<Pid> {
    let hide_kernel = std::env::var_os("LIBPROC_HIDE_KERNEL").is_some();
    let mut v = Vec::new();
    for &pid in list {
        let dir = format!("/proc/{}", pid as i32);
        let cdir = CString::new(dir.clone()).unwrap();
        let fd = unsafe { libc::open(cdir.as_ptr(), libc::O_RDONLY | libc::O_DIRECTORY) };
        let mut tgid = pid as i32;
        if fd >= 0 {
            if let Some(st) = proc::read_file(format!("{}/status", dir).as_bytes(), 1 << 20) {
                if let Some(k) = st.windows(5).position(|w| w == b"Tgid:") {
                    tgid = unsafe { libc::atoi(cstr(&st[k + 5..]).as_ptr()) };
                }
            }
        }
        let mut sb: libc::stat = unsafe { std::mem::zeroed() };
        if fd < 0 || unsafe { libc::fstat(fd, &mut sb) } == -1 {
            if fd >= 0 {
                unsafe { libc::close(fd) };
            }
            continue;
        }
        unsafe { libc::close(fd) };
        let Some(stat) = proc::read_file(format!("{}/stat", dir).as_bytes(), 1 << 20).filter(|s| !s.is_empty()) else { continue };
        // stat2proc: nome entre o primeiro '(' e o último ')', depois os campos
        let mut cmd: Vec<u8> = b"(null)".to_vec();
        let mut state = 0u8;
        let mut ppid = 0i64;
        let mut start_stack = 0u64;
        if let Some(a) = stat.iter().position(|&c| c == b'(') {
            let s = &stat[a + 1..];
            if let Some(b) = s.iter().rposition(|&c| c == b')') {
                if b + 1 < s.len() {
                    cmd = proc::escape_str6(&s[..b], 64);
                    let rest = if b + 2 <= s.len() { &s[b + 2..] } else { &[][..] };
                    let toks: Vec<&[u8]> = rest.split(|c| c.is_ascii_whitespace()).filter(|t| !t.is_empty()).collect();
                    if let Some(t) = toks.first() {
                        state = t[0];
                    }
                    if let Some(t) = toks.get(1) {
                        ppid = std::str::from_utf8(t).ok().and_then(|x| x.parse().ok()).unwrap_or(0);
                    }
                    if let Some(t) = toks.get(25) {
                        start_stack = std::str::from_utf8(t).ok().and_then(|x| x.parse().ok()).unwrap_or(0);
                    }
                }
            }
        }
        if hide_kernel && (ppid == 2 || pid == 2) {
            continue;
        }
        // fill_cmdline_cvt
        let raw = proc::read_unvectored(format!("{}/cmdline", dir).as_bytes());
        let mut line = if !raw.is_empty() {
            proc::escape_str6(&raw, proc::MAX_BUFSZ)
        } else {
            let mut o = b"[".to_vec();
            o.extend_from_slice(&proc::escape_str6(&cmd, proc::MAX_BUFSZ - 2));
            o.push(b']');
            if state == b'Z' {
                o.extend_from_slice(b" <defunct>");
            }
            o
        };
        if line.is_empty() {
            line = b"-".to_vec();
        }
        v.push(Pid { tgid, cmdline: cstr(&line), start_stack });
    }
    v
}

fn range_arguments(arg: &[u8]) {
    let arg = &arg[..strlen(arg)];
    let fail = || -> ! {
        let mut m = b"failed to parse argument: '".to_vec();
        m.extend_from_slice(arg);
        m.push(b'\'');
        cio::errx(1, &m)
    };
    let (a1, a2) = match arg.iter().position(|&c| c == b',') {
        Some(k) => (&arg[..k], &arg[k + 1..]),
        None => (arg, arg),
    };
    let mut ok = true;
    let parse = |s: &[u8], ok: &mut bool| -> libc::c_ulong {
        let cs = cstr(s);
        let mut e: *mut libc::c_char = std::ptr::null_mut();
        let v = unsafe { libc::strtoul(cs.as_ptr(), &mut e, 16) };
        if unsafe { *e } != 0 {
            *ok = false;
        }
        v
    };
    let mut lo = None;
    let mut hi = None;
    if !a1.is_empty() {
        lo = Some(parse(a1, &mut ok));
    }
    if !a2.is_empty() {
        hi = Some(parse(a2, &mut ok));
    }
    if !ok {
        fail();
    }
    unsafe {
        if let Some(v) = lo {
            RANGE.0 = v;
        }
        if let Some(v) = hi {
            RANGE.1 = v;
        }
    }
}

static mut RANGE: (libc::c_ulong, libc::c_ulong) = (0, !0);

fn config_read(st: &mut St, name: &[u8]) -> bool {
    let cn = cstr(name);
    let f = unsafe { libc::fopen(cn.as_ptr(), c!("r")) };
    if f.is_null() {
        return false;
    }
    let mut line = [0u8; 1025];
    let mut tmp = [0u8; 1025];
    let mut line_cnt = 0;
    let mut section = 0; // 0 nenhuma, 1 sem suporte, 2 Fields Display, 3 Mapping
    let warn_line = |fmt: &str, n: i32| warnx(fmt.replace("%d", &n.to_string()).as_bytes());
    while unsafe { !libc::fgets(line.as_mut_ptr() as *mut libc::c_char, 1025, f).is_null() } {
        line_cnt += 1;
        let length = strlen(&line);
        if length > 0 && line[length - 1] == b'\n' {
            line[length - 1] = 0;
        } else if length == 1024 {
            warn_line("config line too long - line %d", line_cnt);
            loop {
                if unsafe { libc::fgets(tmp.as_mut_ptr() as *mut libc::c_char, 1025, f).is_null() } {
                    break;
                }
                let l = strlen(&tmp);
                if l == 0 || tmp[l - 1] == b'\n' {
                    break;
                }
            }
        }
        let full = line[..strlen(&line)].to_vec();
        let mut t = 0usize;
        while t < full.len() && (full[t] == b' ' || full[t] == b'\t') {
            t += 1;
        }
        if t >= full.len() || full[t] == b'#' {
            continue;
        }
        if full[t] == b'[' {
            let rest = &full[t..];
            if rest.starts_with(b"[Fields Display]") {
                t += 16;
                section = 2;
            } else if rest.starts_with(b"[Mapping]") {
                t += 9;
                section = 3;
            } else {
                while t < full.len() && full[t] != b']' {
                    t += 1;
                }
                if t < full.len() {
                    section = 1;
                    warn_line("unsupported section found in the config - line %d", line_cnt);
                    t += 1;
                } else {
                    warn_line("syntax error found in the config - line %d", line_cnt);
                }
            }
            while t < full.len() && (full[t] == b' ' || full[t] == b'\t') {
                t += 1;
            }
            if t >= full.len() || full[t] == b'#' {
                continue;
            }
            warn_line("syntax error found in the config - line %d", line_cnt);
        }
        let rest = &full[t..];
        let mut toks = rest.split(|&c| c == b' ' || c == b'\t').filter(|x| !x.is_empty());
        match section {
            2 | 3 => {
                if let Some(tok) = toks.next() {
                    if let Some(tail) = toks.next() {
                        if tail[0] != b'#' {
                            warn_line("syntax error found in the config - line %d", line_cnt);
                        }
                    }
                    if section == 2 {
                        st.cnf.push(tok[..tok.len().min(DETAIL_LENGTH - 1)].to_vec());
                    } else if tok == b"ShowPath" {
                        st.map_desc_showpath = !st.map_desc_showpath;
                    }
                }
            }
            1 => {}
            _ => warn_line("syntax error found in the config - line %d", line_cnt),
        }
    }
    unsafe { libc::fclose(f) };
    true
}

const RC_TEMPLATE: &[u8] = b"# pmap's Config File\n\n# All the entries are case sensitive.\n# Unsupported entries are ignored!\n\n[Fields Display]\n\n# To enable a field uncomment its entry\n\n#Perm\n#Offset\n#Device\n#Inode\n#Size\n#Rss\n#Pss\n#Shared_Clean\n#Shared_Dirty\n#Private_Clean\n#Private_Dirty\n#Referenced\n#Anonymous\n#AnonHugePages\n#Swap\n#KernelPageSize\n#MMUPageSize\n#Locked\n#VmFlags\n#Mapping\n\n\n[Mapping]\n\n# to show paths in the mapping column uncomment the following line\n#ShowPath\n\n";

fn config_create(name: &[u8]) -> bool {
    let cn = cstr(name);
    unsafe {
        let f = libc::fopen(cn.as_ptr(), c!("r"));
        if !f.is_null() {
            libc::fclose(f);
            warnx(b"the file already exists - delete or rename it first");
            return false;
        }
        let f = libc::fopen(cn.as_ptr(), c!("w"));
        if f.is_null() {
            return false;
        }
        libc::fwrite(RC_TEMPLATE.as_ptr() as *const libc::c_void, 1, RC_TEMPLATE.len(), f);
        libc::fclose(f);
    }
    true
}

fn default_rc() -> Option<Vec<u8>> {
    use std::os::unix::ffi::OsStrExt;
    let Some(h) = std::env::var_os("HOME") else {
        warnx(b"HOME variable undefined");
        return None;
    };
    let mut v = h.as_bytes().to_vec();
    v.truncate(strlen(&v));
    v.extend_from_slice(b"/.");
    v.extend_from_slice(cio::prog());
    v.extend_from_slice(b"rc");
    Some(v)
}

pub fn main(args: Vec<Vec<u8>>) -> i32 {
    cio::init(&args[0]);
    cio::short_name_everywhere();
    proc::init_locale();
    let mut st = St {
        mapbuf: [0; 1024],
        range_low: 0,
        range_high: !0,
        c_option: false,
        d_option: false,
        q_option: false,
        x_option: false,
        x_big: 0,
        map_desc_showpath: false,
        shm_minor: !0,
        list: Vec::new(),
        cnf: Vec::new(),
        start_g: 0,
    };
    if args.len() < 2 {
        usage(true);
    }
    let (mut c_big, mut n_opt, mut n_big) = (false, false, false);
    let mut rc_filename: Option<Vec<u8>> = None;
    let mut use_kname = false;
    let mut g = Getopt::new(&args, b"xXrdqA:hVcC:nN:pk", &LONGOPTS);
    while let Some(ev) = g.next() {
        match ev {
            Ev::Err => usage(true),
            Ev::Opt(c, arg) => match c as u8 {
                b'x' => st.x_option = true,
                b'X' => st.x_big += 1,
                b'r' => warnx(b"option -r is ignored as SunOS compatibility"),
                b'd' => st.d_option = true,
                b'q' => st.q_option = true,
                b'A' => range_arguments(&arg.unwrap_or_default()),
                b'h' => usage(false),
                b'V' => {
                    let mut v = cio::prog().to_vec();
                    v.extend_from_slice(format!(" from procps-ng 4.0.6 (nula-procps {})\n", env!("CARGO_PKG_VERSION")).as_bytes());
                    out(&v);
                    cio::exit(0);
                }
                b'c' => st.c_option = true,
                b'C' => {
                    c_big = true;
                    rc_filename = arg;
                }
                b'n' => n_opt = true,
                b'N' => {
                    n_big = true;
                    rc_filename = arg;
                }
                b'p' => st.map_desc_showpath = true,
                b'k' => use_kname = true,
                _ => usage(true),
            },
        }
    }
    unsafe {
        st.range_low = RANGE.0;
        st.range_high = RANGE.1;
    }
    let pos = std::mem::take(&mut g.positional);
    let n = st.c_option as i32 + c_big as i32 + st.d_option as i32 + n_opt as i32 + n_big as i32 + st.x_option as i32 + (st.x_big != 0) as i32;
    if n > 1 {
        cio::errx(1, b"options -c, -C, -d, -n, -N, -x, -X are mutually exclusive");
    }
    if (n_opt || n_big) && (st.q_option || st.map_desc_showpath) {
        cio::errx(1, b"options -p, -q are mutually exclusive with -n, -N");
    }
    if (n_opt || n_big) && !pos.is_empty() {
        cio::errx(1, b"too many arguments");
    }
    if n_big {
        if config_create(&rc_filename.unwrap_or_default()) {
            warnx(b"rc file successfully created, feel free to edit the content");
            cio::exit(0);
        }
        cio::errx(1, b"couldn't create the rc file");
    }
    if n_opt {
        let Some(f) = default_rc() else { cio::exit(1) };
        let mut m = b"~/.".to_vec();
        m.extend_from_slice(cio::prog());
        if config_create(&f) {
            m.extend_from_slice(b"rc file successfully created, feel free to edit the content");
            warnx(&m);
            cio::exit(0);
        }
        let mut e = b"couldn't create ~/.".to_vec();
        e.extend_from_slice(cio::prog());
        e.extend_from_slice(b"rc");
        cio::errx(1, &e);
    }
    if pos.is_empty() {
        cio::errx(1, b"argument missing");
    }
    if c_big {
        st.c_option = true;
    }
    if st.c_option {
        if !c_big {
            rc_filename = default_rc();
        }
        let Some(f) = rc_filename.clone() else { cio::exit(1) };
        if !config_read(&mut st, &f) {
            if c_big {
                cio::errx(1, b"couldn't read the rc file");
            }
            let mut m = b"couldn't read ~/.".to_vec();
            m.extend_from_slice(cio::prog());
            m.extend_from_slice(b"rc");
            warnx(&m);
            cio::exit(1);
        }
    }
    let mut pidlist: Vec<u32> = Vec::new();
    for a in &pos {
        let mut w: &[u8] = &a[..strlen(a)];
        if w.starts_with(b"/proc/") {
            w = &w[6..];
            if w.is_empty() || !w[0].is_ascii_digit() {
                continue;
            }
        }
        if w.is_empty() || !w[0].is_ascii_digit() {
            usage(true);
        }
        let cs = cstr(w);
        let mut e: *mut libc::c_char = std::ptr::null_mut();
        let pid = unsafe { libc::strtoul(cs.as_ptr(), &mut e, 0) };
        if pid < 1 || pid > 0x7fff_ffff || unsafe { *e } != 0 {
            usage(true);
        }
        pidlist.push(pid as u32);
    }
    st.discover_shm_minor();
    if pidlist.is_empty() {
        cio::errx(1, b"library failed pids statistics");
    }
    let procs = pids_select(&pidlist);
    let mut ret = 0;
    for p in &procs {
        ret |= st.one_proc(p, use_kname);
    }
    if procs.len() < pidlist.len() {
        ret |= 42;
    }
    cio::exit(ret)
}
