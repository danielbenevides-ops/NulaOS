//! A parte do libpci que o lspci usa: métodos de acesso (sysfs, proc, dump),
//! preenchimento de informações, capabilities, parâmetros e filtros.

use crate::header::*;
use crate::{die, epf, pf};
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::os::unix::fs::FileExt;

pub const PCI_ACCESS_AUTO: u32 = 0;
pub const PCI_ACCESS_SYS_BUS_PCI: u32 = 1;
pub const PCI_ACCESS_PROC_BUS_PCI: u32 = 2;
pub const PCI_ACCESS_DUMP: u32 = 9;
pub const PCI_ACCESS_MAX: u32 = 21;

pub const PCI_FILL_IDENT: u32 = 0x0001;
pub const PCI_FILL_IRQ: u32 = 0x0002;
pub const PCI_FILL_BASES: u32 = 0x0004;
pub const PCI_FILL_ROM_BASE: u32 = 0x0008;
pub const PCI_FILL_SIZES: u32 = 0x0010;
pub const PCI_FILL_CLASS: u32 = 0x0020;
pub const PCI_FILL_CAPS: u32 = 0x0040;
pub const PCI_FILL_EXT_CAPS: u32 = 0x0080;
pub const PCI_FILL_PHYS_SLOT: u32 = 0x0100;
pub const PCI_FILL_MODULE_ALIAS: u32 = 0x0200;
pub const PCI_FILL_LABEL: u32 = 0x0400;
pub const PCI_FILL_NUMA_NODE: u32 = 0x0800;
pub const PCI_FILL_IO_FLAGS: u32 = 0x1000;
pub const PCI_FILL_DT_NODE: u32 = 0x2000;
pub const PCI_FILL_IOMMU_GROUP: u32 = 0x4000;
pub const PCI_FILL_BRIDGE_BASES: u32 = 0x8000;
pub const PCI_FILL_RESCAN: u32 = 0x0001_0000;
pub const PCI_ADDR_MEM_MASK: u64 = !0xf;
pub const PCI_ADDR_IO_MASK: u64 = !0x3;
pub const PCI_FILL_CLASS_EXT: u32 = 0x0002_0000;
pub const PCI_FILL_SUBSYS: u32 = 0x0004_0000;
pub const PCI_FILL_PARENT: u32 = 0x0008_0000;
pub const PCI_FILL_DRIVER: u32 = 0x0010_0000;
pub const PCI_FILL_RCD_LNK: u32 = 0x0020_0000;

pub const PCI_CAP_NORMAL: u16 = 1;
pub const PCI_CAP_EXTENDED: u16 = 2;

pub const PCI_PATH_SYS_BUS_PCI: &str = "/sys/bus/pci";
pub const PCI_PATH_PROC_BUS_PCI: &str = "/proc/bus/pci";
pub const PCI_ID_FILE: &str = "/usr/share/hwdata/pci.ids.gz";

#[derive(Clone, Copy)]
pub struct Cap {
    pub id: u16,
    pub typ: u16,
    pub addr: u32,
}

#[derive(Default)]
pub struct Dev {
    pub uid: u64,
    pub linked: bool,
    pub domain: i32,
    pub bus: u8,
    pub dev: u8,
    pub func: u8,
    pub known_fields: u32,
    pub vendor_id: u16,
    pub device_id: u16,
    pub device_class: u16,
    pub irq: i32,
    pub base_addr: [u64; 6],
    pub size: [u64; 6],
    pub rom_base_addr: u64,
    pub rom_size: u64,
    pub caps: Vec<Cap>,
    pub phy_slot: Option<String>,
    pub module_alias: Option<String>,
    pub label: Option<String>,
    pub numa_node: i32,
    pub flags: [u64; 6],
    pub rom_flags: u64,
    pub bridge_base_addr: [u64; 4],
    pub bridge_size: [u64; 4],
    pub bridge_flags: [u64; 4],
    pub prog_if: u8,
    pub rev_id: u8,
    pub subsys_vendor_id: u16,
    pub subsys_id: u16,
    pub parent: Option<usize>,
    pub no_config_access: bool,
    pub rcd_link_cap: u32,
    pub rcd_link_status: u16,
    pub rcd_link_ctrl: u16,
    pub cache_len: usize,
    pub hdrtype: i32,
    pub props: Vec<(u32, String)>,
    /// dados do dump (backend_data do método dump): bytes e tamanho válido
    pub dump: Option<(Vec<u8>, usize)>,
    // ---- visão do lspci (struct device) ----
    pub l_scanned: bool,
    pub l_no_config_access: bool,
    pub config_cached: u32,
    pub config_bufsize: u32,
    pub config: Vec<u8>,
    pub present: Vec<u8>,
    pub bridge: Option<usize>,
    pub parent_bus: Option<usize>,
    pub bus_next: Option<usize>,
}

impl Dev {
    pub fn get_prop(&self, key: u32) -> Option<&str> {
        self.props.iter().find(|p| p.0 == key).map(|p| p.1.as_str())
    }
    pub fn set_prop(&mut self, key: u32, v: &str) {
        self.props.retain(|p| p.0 != key);
        self.props.push((key, v.to_string()));
    }
}

pub struct Param {
    pub name: &'static str,
    pub value: String,
    pub help: &'static str,
}

#[derive(Clone, Copy)]
pub struct Filter {
    pub domain: i32,
    pub bus: i32,
    pub slot: i32,
    pub func: i32,
    pub vendor: i32,
    pub device: i32,
    pub device_class: i32,
    pub device_class_mask: u32,
    pub prog_if: i32,
}

impl Default for Filter {
    fn default() -> Self {
        Filter { domain: -1, bus: -1, slot: -1, func: -1, vendor: -1, device: -1, device_class: -1, device_class_mask: !0, prog_if: -1 }
    }
}

pub struct Bridge {
    pub chain: Option<usize>,
    pub next: Option<usize>,
    pub prev: Option<usize>,
    pub child: Option<usize>,
    pub first_bus: Option<usize>,
    pub last_bus: Option<usize>,
    pub domain: u32,
    pub primary: u32,
    pub secondary: u32,
    pub subordinate: u32,
    pub br_dev: Option<usize>,
}

pub struct Bus {
    pub domain: u32,
    pub number: u32,
    pub sibling: Option<usize>,
    pub parent_bridge: Option<usize>,
    pub first_dev: Option<usize>,
    pub last_dev: Option<usize>,
}

/// Estado completo: pci_access + opções e listas do lspci.
pub struct L {
    // pci_access
    pub method: u32,
    pub buscentric: bool,
    pub numeric_ids: i32,
    pub id_lookup_mode: u32,
    pub debugging: i32,
    pub id_file_name: String,
    pub id_load_attempted: bool,
    pub names: Option<crate::names::Names>,
    pub params: Vec<Param>,
    pub devs: Vec<Dev>,
    next_uid: u64,
    fd: Option<File>,
    fd_vpd: Option<File>,
    fd_vpd_tried: bool,
    cached_dev: Option<u64>,
    // lspci
    pub verbose: i32,
    pub opt_hex: i32,
    pub filter: Filter,
    pub opt_filter: bool,
    pub opt_tree: i32,
    pub opt_path: i32,
    pub opt_machine: i32,
    pub opt_map_mode: i32,
    pub opt_domains: i32,
    pub opt_kernel: i32,
    pub opt_pcimap: Option<String>,
    pub need_topology: bool,
    pub seen_errors: bool,
    /// lista de devices do lspci (first_dev), índices em devs
    pub first: Vec<usize>,
    pub bridges: Vec<Bridge>,
    pub buses: Vec<Bus>,
    pub kernel: crate::kernel::KState,
}

pub fn strerror(e: i32) -> String {
    extern "C" {
        fn strerror(e: i32) -> *const std::os::raw::c_char;
    }
    unsafe {
        let p = strerror(e);
        std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned()
    }
}

fn errno_of(e: &std::io::Error) -> i32 {
    e.raw_os_error().unwrap_or(5)
}

/// strtol(buf, NULL, 0) truncado pra int
pub fn strtol0(s: &str) -> i64 {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() && (b[i] == b' ' || b[i] == b'\t' || b[i] == b'\n' || b[i] == b'\r' || b[i] == 0x0b || b[i] == 0x0c) {
        i += 1;
    }
    let mut neg = false;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        neg = b[i] == b'-';
        i += 1;
    }
    let mut base = 10;
    if i + 1 < b.len() && b[i] == b'0' && (b[i + 1] == b'x' || b[i + 1] == b'X') && i + 2 < b.len() && b[i + 2].is_ascii_hexdigit() {
        base = 16;
        i += 2;
    } else if i < b.len() && b[i] == b'0' {
        base = 8;
    }
    let mut v: i64 = 0;
    while i < b.len() {
        let d = match b[i] {
            c @ b'0'..=b'9' => (c - b'0') as i64,
            c @ b'a'..=b'f' => (c - b'a' + 10) as i64,
            c @ b'A'..=b'F' => (c - b'A' + 10) as i64,
            _ => break,
        };
        if d >= base {
            break;
        }
        v = v.wrapping_mul(base).wrapping_add(d);
        i += 1;
    }
    if neg {
        -v
    } else {
        v
    }
}

/// strtoul(buf, NULL, 16)
pub fn strtoul16(s: &str) -> u64 {
    let t = s.trim_start();
    let t = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")).unwrap_or(t);
    let mut v: u64 = 0;
    for c in t.bytes() {
        let d = match c {
            b'0'..=b'9' => c - b'0',
            b'a'..=b'f' => c - b'a' + 10,
            b'A'..=b'F' => c - b'A' + 10,
            _ => break,
        };
        v = v.wrapping_mul(16).wrapping_add(d as u64);
    }
    v
}

/// Mini sscanf pra "%x" com largura opcional; devolve (valor, nova posição) ou None.
pub fn scan_hex(b: &[u8], mut i: usize, width: usize) -> Option<(u64, usize)> {
    while i < b.len() && (b[i] as char).is_ascii_whitespace() {
        i += 1;
    }
    let start = i;
    let lim = if width == 0 { usize::MAX } else { width };
    let mut n = 0;
    if i + 1 < b.len() && b[i] == b'0' && (b[i + 1] == b'x' || b[i + 1] == b'X') && lim >= 2 {
        // "0x" conta na largura
        if i + 2 < b.len() && b[i + 2].is_ascii_hexdigit() && lim > 2 {
            i += 2;
            n = 2;
        }
    }
    let mut v: u64 = 0;
    let digits_start = i;
    while i < b.len() && n < lim && b[i].is_ascii_hexdigit() {
        v = v.wrapping_mul(16).wrapping_add((b[i] as char).to_digit(16).unwrap() as u64);
        i += 1;
        n += 1;
    }
    if i == digits_start {
        if digits_start > start {
            // só "0x": o C leria o 0
            return Some((0, start + 1));
        }
        return None;
    }
    Some((v, i))
}

/// sscanf "%d"
pub fn scan_dec(b: &[u8], mut i: usize) -> Option<(i64, usize)> {
    while i < b.len() && (b[i] as char).is_ascii_whitespace() {
        i += 1;
    }
    let mut neg = false;
    if i < b.len() && (b[i] == b'-' || b[i] == b'+') {
        neg = b[i] == b'-';
        i += 1;
    }
    let s = i;
    let mut v: i64 = 0;
    while i < b.len() && b[i].is_ascii_digit() {
        v = v * 10 + (b[i] - b'0') as i64;
        i += 1;
    }
    if i == s {
        return None;
    }
    Some((if neg { -v } else { v }, i))
}

/// sscanf(s, "%x:%x:%x.%d") — devolve quantos campos leu e os valores
pub fn scan_bdf4(s: &str) -> (usize, [u64; 4]) {
    let b = s.as_bytes();
    let mut r = [0u64; 4];
    let mut i = 0;
    let seps = [b':', b':', b'.'];
    for k in 0..4 {
        if k == 3 {
            match scan_dec(b, i) {
                Some((v, _)) => r[3] = v as u64,
                None => return (3, r),
            }
            return (4, r);
        }
        match scan_hex(b, i, 0) {
            Some((v, j)) => {
                r[k] = v;
                i = j;
            }
            None => return (k, r),
        }
        if i < b.len() && b[i] == seps[k] {
            i += 1;
        } else {
            return (k + 1, r);
        }
    }
    (4, r)
}

fn method_name(m: u32) -> Option<&'static str> {
    match m {
        PCI_ACCESS_SYS_BUS_PCI => Some("linux-sysfs"),
        PCI_ACCESS_PROC_BUS_PCI => Some("linux-proc"),
        PCI_ACCESS_DUMP => Some("dump"),
        _ => None,
    }
}

impl L {
    pub fn new() -> L {
        let mut l = L {
            method: PCI_ACCESS_AUTO,
            buscentric: false,
            numeric_ids: 0,
            id_lookup_mode: 0,
            debugging: 0,
            id_file_name: PCI_ID_FILE.to_string(),
            id_load_attempted: false,
            names: None,
            params: Vec::new(),
            devs: Vec::new(),
            next_uid: 1,
            fd: None,
            fd_vpd: None,
            fd_vpd_tried: false,
            cached_dev: None,
            verbose: 0,
            opt_hex: 0,
            filter: Filter::default(),
            opt_filter: false,
            opt_tree: 0,
            opt_path: 0,
            opt_machine: 0,
            opt_map_mode: 0,
            opt_domains: 0,
            opt_kernel: 0,
            opt_pcimap: None,
            need_topology: false,
            seen_errors: false,
            first: Vec::new(),
            bridges: Vec::new(),
            buses: Vec::new(),
            kernel: Default::default(),
        };
        l.define_param("sysfs.path", PCI_PATH_SYS_BUS_PCI, "Path to the sysfs device tree");
        l.define_param("proc.path", PCI_PATH_PROC_BUS_PCI, "Path to the procfs bus tree");
        l.define_param("dump.name", "", "Name of the bus dump file to read from");
        l
    }

    // ---------- parâmetros ----------
    fn define_param(&mut self, name: &'static str, value: &str, help: &'static str) {
        let pos = self.params.iter().position(|p| p.name > name).unwrap_or(self.params.len());
        self.params.insert(pos, Param { name, value: value.to_string(), help });
    }
    pub fn get_param(&self, name: &str) -> String {
        self.params.iter().find(|p| p.name == name).map(|p| p.value.clone()).unwrap_or_default()
    }
    pub fn set_param(&mut self, name: &str, value: &str) -> bool {
        match self.params.iter_mut().find(|p| p.name == name) {
            Some(p) => {
                p.value = value.to_string();
                true
            }
            None => false,
        }
    }

    pub fn lookup_method(name: &str) -> Option<u32> {
        (0..PCI_ACCESS_MAX).find(|&i| method_name(i) == Some(name))
    }
    pub fn get_method_name(i: u32) -> Option<&'static str> {
        if i >= PCI_ACCESS_MAX {
            None
        } else {
            Some(method_name(i).unwrap_or(""))
        }
    }

    // ---------- mensagens ----------
    pub fn warning(&self, m: &str) {
        epf!("pcilib: %s\n", m);
    }
    pub fn debug(&self, m: &str) {
        if self.debugging > 0 {
            crate::fmt::puts(m);
        }
    }

    // ---------- init / scan ----------
    pub fn init(&mut self) {
        if self.method != PCI_ACCESS_AUTO {
            if self.method >= PCI_ACCESS_MAX || method_name(self.method).is_none() {
                die!("This access method is not supported.");
            }
        } else {
            let mut found = false;
            for m in [PCI_ACCESS_SYS_BUS_PCI, PCI_ACCESS_PROC_BUS_PCI] {
                self.debug(&crate::sf!("Trying method %s...", method_name(m).unwrap()));
                if self.detect(m) {
                    self.debug("...OK\n");
                    self.method = m;
                    found = true;
                    break;
                }
                self.debug("...No.\n");
            }
            if !found {
                die!("Cannot find any working access method.");
            }
        }
        self.debug(&crate::sf!("Decided to use %s\n", method_name(self.method).unwrap()));
        if self.method == PCI_ACCESS_DUMP {
            self.dump_init();
        }
    }

    fn detect(&self, m: u32) -> bool {
        match m {
            PCI_ACCESS_SYS_BUS_PCI => {
                let p = self.get_param("sysfs.path");
                if access_r(&p) {
                    self.debug(&crate::sf!("...using %s", &p));
                    true
                } else {
                    self.debug(&crate::sf!("...cannot open %s", &p));
                    false
                }
            }
            PCI_ACCESS_PROC_BUS_PCI => {
                let p = self.get_param("proc.path");
                if access_r(&p) {
                    self.debug(&crate::sf!("...using %s", &p));
                    true
                } else {
                    self.warning(&crate::sf!("Cannot open %s", &p));
                    false
                }
            }
            PCI_ACCESS_DUMP => !self.get_param("dump.name").is_empty(),
            _ => false,
        }
    }

    pub fn alloc_dev(&mut self) -> usize {
        let d = Dev { uid: self.next_uid, hdrtype: -1, numa_node: -1, ..Default::default() };
        self.next_uid += 1;
        self.devs.push(d);
        self.devs.len() - 1
    }

    pub fn get_dev(&mut self, domain: i32, bus: u8, dev: u8, func: u8) -> usize {
        let i = self.alloc_dev();
        let d = &mut self.devs[i];
        d.domain = domain;
        d.bus = bus;
        d.dev = dev;
        d.func = func;
        i
    }

    /// pci_free_dev de um device temporário (o último alocado)
    pub fn free_dev(&mut self, i: usize) {
        if self.cached_dev == Some(self.devs[i].uid) {
            self.fd = None;
            self.fd_vpd = None;
            self.fd_vpd_tried = false;
            self.cached_dev = None;
        }
        if i == self.devs.len() - 1 {
            self.devs.pop();
        }
    }

    /// iteração como "for (p = a->devices; p; p = p->next)" (lista com inserção na frente)
    pub fn linked_rev(&self) -> Vec<usize> {
        (0..self.devs.len()).rev().filter(|&i| self.devs[i].linked).collect()
    }

    pub fn scan_bus(&mut self) {
        match self.method {
            PCI_ACCESS_SYS_BUS_PCI => self.sysfs_scan(),
            PCI_ACCESS_PROC_BUS_PCI => self.proc_scan(),
            _ => {}
        }
    }

    fn sysfs_obj_name(&self, i: usize, object: &str) -> String {
        let d = &self.devs[i];
        let s = crate::sf!("%s/devices/%04x:%02x:%02x.%d/%s", &self.get_param("sysfs.path"), d.domain, d.bus, d.dev, d.func, object);
        if s.len() >= 1024 {
            die!("File name too long");
        }
        s
    }

    fn sysfs_scan(&mut self) {
        let dirname = crate::sf!("%s/devices", &self.get_param("sysfs.path"));
        let rd = match std::fs::read_dir(&dirname) {
            Ok(r) => r,
            Err(_) => die!("Cannot open %s", &dirname),
        };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let (n, v) = scan_bdf4(&name);
            if n < 4 {
                die!("sysfs_scan: Couldn't parse entry name %s", &name);
            }
            if v[0] > 0x7fffffff {
                die!("sysfs_scan: Invalid domain %x", v[0] as u32);
            }
            let i = self.alloc_dev();
            let d = &mut self.devs[i];
            d.domain = v[0] as i32;
            d.bus = v[1] as u8;
            d.dev = v[2] as u8;
            d.func = v[3] as u8;
            d.linked = true;
        }
    }

    fn proc_scan(&mut self) {
        let path = crate::sf!("%s/devices", &self.get_param("proc.path"));
        let f = match File::open(&path) {
            Ok(f) => f,
            Err(_) => die!("Cannot open %s", &path),
        };
        let mut r = BufReader::new(f);
        let mut line = Vec::new();
        loop {
            line.clear();
            match r.read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => break,
                _ => {}
            }
            let b = &line[..];
            let i = self.alloc_dev();
            // "%x %x %x" + 14 × " %08llx" + "%n"
            let mut vals = [0u64; 17];
            let mut cnt = 0usize;
            let mut pos = 0usize;
            let mut offset = None;
            for k in 0..17 {
                let w = if k < 3 { 0 } else { 8 };
                match scan_hex(b, pos, w) {
                    Some((v, p)) => {
                        vals[k] = v;
                        pos = p;
                        cnt += 1;
                    }
                    None => break,
                }
                if k == 16 {
                    offset = Some(pos);
                }
            }
            if cnt != 9 && cnt != 10 && cnt != 17 {
                die!("proc: parse error (read only %d items)", cnt as i32);
            }
            let dfn = vals[0] as u32;
            let vend = vals[1] as u32;
            let mut known = 0;
            if !self.buscentric {
                known |= PCI_FILL_IDENT | PCI_FILL_IRQ | PCI_FILL_BASES;
                if cnt >= 10 {
                    known |= PCI_FILL_ROM_BASE;
                }
                if cnt >= 17 {
                    known |= PCI_FILL_SIZES;
                }
            }
            let d = &mut self.devs[i];
            d.irq = vals[2] as u32 as i32;
            for k in 0..6 {
                d.base_addr[k] = vals[3 + k];
                d.size[k] = vals[10 + k];
            }
            d.rom_base_addr = vals[9];
            d.rom_size = vals[16];
            d.bus = (dfn >> 8) as u8;
            d.dev = ((dfn & 0xff) >> 3) as u8;
            d.func = (dfn & 7) as u8;
            d.vendor_id = (vend >> 16) as u16;
            d.device_id = (vend & 0xffff) as u16;
            if cnt >= 17 {
                let mut o = offset.unwrap_or(b.len());
                while o < b.len() && (b[o] as char).is_ascii_whitespace() {
                    o += 1;
                }
                let s = o;
                while o < b.len() && !(b[o] as char).is_ascii_whitespace() {
                    o += 1;
                }
                if o > s {
                    let drv = String::from_utf8_lossy(&b[s..o]).into_owned();
                    d.set_prop(PCI_FILL_DRIVER, &drv);
                    known |= PCI_FILL_DRIVER;
                }
            }
            d.known_fields = known;
            d.linked = true;
        }
    }

    fn dump_init(&mut self) {
        let name = self.get_param("dump.name");
        let f = match File::open(&name) {
            Ok(f) => f,
            Err(e) => die!("dump: Cannot open %s: %s", &name, &strerror(errno_of(&e))),
        };
        let mut r = BufReader::new(f);
        let mut cur: Option<usize> = None;
        let mut raw = Vec::new();
        loop {
            raw.clear();
            // fgets(buf, 255, f)
            let mut got = 0;
            let mut nl = false;
            loop {
                let avail = match r.fill_buf() {
                    Ok(a) => a,
                    Err(_) => break,
                };
                if avail.is_empty() {
                    break;
                }
                let room = 254 - got;
                let take = avail.len().min(room);
                let mut used = take;
                for (k, &c) in avail[..take].iter().enumerate() {
                    if c == b'\n' {
                        used = k + 1;
                        nl = true;
                        break;
                    }
                }
                raw.extend_from_slice(&avail[..used]);
                r.consume(used);
                got += used;
                if nl || got >= 254 {
                    break;
                }
            }
            if got == 0 {
                break;
            }
            if !nl {
                die!("dump: line too long or unterminated");
            }
            raw.pop();
            if raw.last() == Some(&b'\r') {
                raw.pop();
            }
            let line = String::from_utf8_lossy(&raw).into_owned();
            let lb = line.as_bytes();
            let mut hdr = None;
            if dump_validate(lb, "##:##.# ") {
                let (n, v) = scan_bdf3(&line);
                if n == 3 {
                    hdr = Some((0u64, v[0], v[1], v[2]));
                }
            }
            if hdr.is_none() {
                for pat in ["####:##:##.# ", "#####:##:##.# ", "######:##:##.# "] {
                    if dump_validate(lb, pat) {
                        let (n, v) = scan_bdf4(&line);
                        if n == 4 {
                            hdr = Some((v[0], v[1], v[2], v[3]));
                            break;
                        }
                    }
                }
            }
            if let Some((mn, bn, dn, fn_)) = hdr {
                let i = self.get_dev(mn as i32, bn as u8, dn as u8, fn_ as u8);
                self.devs[i].dump = Some((vec![0xff; 256], 0));
                self.devs[i].linked = true;
                cur = Some(i);
                continue;
            }
            if raw.is_empty() {
                cur = None;
                continue;
            }
            let Some(ci) = cur else { continue };
            let pats = ["##: ", "###: ", "####: ", "#####: ", "######: ", "#######: ", "########: "];
            if !pats.iter().any(|p| dump_validate(lb, p)) {
                continue;
            }
            let Some((mut i, _)) = scan_hex(lb, 0, 0) else { continue };
            let sp = lb.iter().position(|&c| c == b' ').unwrap();
            let mut z = sp + 1;
            let isx = |k: usize| k < lb.len() && lb[k].is_ascii_hexdigit();
            while isx(z) && isx(z + 1) && (z + 2 >= lb.len() || lb[z + 2] == b' ') {
                let j = u64::from_str_radix(&line[z..z + 2], 16).unwrap();
                if i >= 4096 {
                    die!("dump: At most 4096 bytes of config space are supported");
                }
                let dd = self.devs[ci].dump.as_mut().unwrap();
                if i as usize >= dd.0.len() {
                    dd.0.resize(4096, 0xff);
                }
                dd.0[i as usize] = j as u8;
                i += 1;
                if i as usize > dd.1 {
                    dd.1 = i as usize;
                }
                z += 2;
                if z < lb.len() {
                    z += 1;
                }
            }
            if z < lb.len() {
                die!("dump: Malformed line");
            }
        }
    }

    // ---------- leitura do config space ----------
    fn setup_fd(&mut self, i: usize, vpd: bool) -> bool {
        let uid = self.devs[i].uid;
        if self.cached_dev != Some(uid) {
            self.fd = None;
            self.fd_vpd = None;
            self.fd_vpd_tried = false;
            self.cached_dev = Some(uid);
        }
        match self.method {
            PCI_ACCESS_SYS_BUS_PCI => {
                if vpd {
                    if self.fd_vpd.is_none() {
                        let n = self.sysfs_obj_name(i, "vpd");
                        self.fd_vpd = File::open(n).ok();
                    }
                    return self.fd_vpd.is_some();
                }
                if self.fd.is_none() {
                    let n = self.sysfs_obj_name(i, "config");
                    match File::open(&n) {
                        Ok(f) => self.fd = Some(f),
                        Err(_) => self.warning(&crate::sf!("Cannot open %s", &n)),
                    }
                }
                self.fd.is_some()
            }
            PCI_ACCESS_PROC_BUS_PCI => {
                if self.fd.is_none() {
                    let d = &self.devs[i];
                    let pp = self.get_param("proc.path");
                    let mut n = crate::sf!("%s/%02x/%02x.%d", &pp, d.bus, d.dev, d.func);
                    match File::open(&n) {
                        Ok(f) => self.fd = Some(f),
                        Err(_) => {
                            n = crate::sf!("%s/%04x:%02x/%02x.%d", &pp, d.domain, d.bus, d.dev, d.func);
                            match File::open(&n) {
                                Ok(f) => self.fd = Some(f),
                                Err(_) => self.warning(&crate::sf!("Cannot open %s", &n)),
                            }
                        }
                    }
                }
                self.fd.is_some()
            }
            _ => false,
        }
    }

    /// methods->read
    pub fn method_read(&mut self, i: usize, pos: u32, buf: &mut [u8]) -> bool {
        match self.method {
            PCI_ACCESS_DUMP => {
                let d = &self.devs[i];
                let dd = match &d.dump {
                    Some(x) => x,
                    None => {
                        let (dom, b, dv, f) = (d.domain, d.bus, d.dev, d.func);
                        match self.linked_rev().into_iter().find(|&k| {
                            let e = &self.devs[k];
                            e.domain == dom && e.bus == b && e.dev == dv && e.func == f
                        }) {
                            Some(k) => match &self.devs[k].dump {
                                Some(x) => x,
                                None => return false,
                            },
                            None => return false,
                        }
                    }
                };
                let p = pos as usize;
                if p + buf.len() > dd.1 {
                    return false;
                }
                buf.copy_from_slice(&dd.0[p..p + buf.len()]);
                true
            }
            PCI_ACCESS_SYS_BUS_PCI | PCI_ACCESS_PROC_BUS_PCI => {
                if !self.setup_fd(i, false) {
                    return false;
                }
                let r = self.fd.as_ref().unwrap().read_at(buf, pos as u64);
                match r {
                    Err(e) => {
                        let w = if self.method == PCI_ACCESS_SYS_BUS_PCI { "sysfs_read" } else { "proc_read" };
                        self.warning(&crate::sf!("%s: read failed: %s", w, &strerror(errno_of(&e))));
                        false
                    }
                    Ok(n) => n == buf.len(),
                }
            }
            _ => false,
        }
    }

    pub fn read_vpd(&mut self, i: usize, pos: u32, buf: &mut [u8]) -> bool {
        if self.method != PCI_ACCESS_SYS_BUS_PCI {
            return false;
        }
        if !self.setup_fd(i, true) {
            return false;
        }
        match self.fd_vpd.as_ref().unwrap().read_at(buf, pos as u64) {
            Err(e) => {
                self.warning(&crate::sf!("sysfs_read_vpd: read failed: %s", &strerror(errno_of(&e))));
                false
            }
            Ok(n) => n == buf.len(),
        }
    }

    fn read_data(&mut self, i: usize, pos: u32, buf: &mut [u8]) {
        if pos as usize & (buf.len() - 1) != 0 {
            die!("Unaligned read: pos=%02x, len=%d", pos, buf.len() as i32);
        }
        let d = &self.devs[i];
        if pos as usize + buf.len() <= d.cache_len {
            buf.copy_from_slice(&d.config[pos as usize..pos as usize + buf.len()]);
        } else if !self.method_read(i, pos, buf) {
            buf.fill(0xff);
        }
    }
    pub fn read_byte(&mut self, i: usize, pos: u32) -> u8 {
        let mut b = [0u8; 1];
        self.read_data(i, pos, &mut b);
        b[0]
    }
    pub fn read_word(&mut self, i: usize, pos: u32) -> u16 {
        let mut b = [0u8; 2];
        self.read_data(i, pos, &mut b);
        u16::from_le_bytes(b)
    }
    pub fn read_long(&mut self, i: usize, pos: u32) -> u32 {
        let mut b = [0u8; 4];
        self.read_data(i, pos, &mut b);
        u32::from_le_bytes(b)
    }

    // ---------- fill_info ----------
    fn want_fill(&mut self, i: usize, want: u32, try_: u32) -> bool {
        let d = &mut self.devs[i];
        let w = want & try_;
        if d.known_fields & w == w {
            false
        } else {
            d.known_fields |= try_;
            true
        }
    }
    fn clear_fill(&mut self, i: usize, f: u32) {
        self.devs[i].known_fields &= !f;
    }

    pub fn fill_info(&mut self, i: usize, flags: u32) -> u32 {
        let mut uflags = flags;
        if uflags & PCI_FILL_RESCAN != 0 {
            uflags &= !PCI_FILL_RESCAN;
            let d = &mut self.devs[i];
            d.known_fields = 0;
            d.phy_slot = None;
            d.module_alias = None;
            d.label = None;
            d.caps.clear();
            d.props.clear();
        }
        if uflags & !self.devs[i].known_fields != 0 {
            if self.method == PCI_ACCESS_SYS_BUS_PCI {
                self.sysfs_fill_info(i, uflags);
            } else {
                self.generic_fill_info(i, uflags);
            }
        }
        self.devs[i].known_fields
    }

    fn sysfs_get_string(&mut self, i: usize, object: &str, mandatory: bool) -> Option<String> {
        let name = self.sysfs_obj_name(i, object);
        let warn = |s: &L, m: String| {
            if mandatory {
                die!("%s", &m);
            } else {
                s.warning(&m);
            }
        };
        let mut f = match File::open(&name) {
            Ok(f) => f,
            Err(e) => {
                let en = errno_of(&e);
                if mandatory || en != 2 {
                    warn(self, crate::sf!("Cannot open %s: %s", &name, &strerror(en)));
                }
                return None;
            }
        };
        let mut buf = vec![0u8; 1024];
        let n = match f.read(&mut buf) {
            Ok(n) => n,
            Err(e) => {
                warn(self, crate::sf!("Error reading %s: %s", &name, &strerror(errno_of(&e))));
                return None;
            }
        };
        if n >= 1024 {
            warn(self, crate::sf!("Value in %s too long", &name));
            return None;
        }
        buf.truncate(n);
        // o C usa string terminada em NUL
        if let Some(z) = buf.iter().position(|&c| c == 0) {
            buf.truncate(z);
        }
        Some(String::from_utf8_lossy(&buf).into_owned())
    }

    fn sysfs_get_value(&mut self, i: usize, object: &str, mandatory: bool) -> i32 {
        match self.sysfs_get_string(i, object, mandatory) {
            Some(s) => strtol0(&s) as i32,
            None => -1,
        }
    }

    fn sysfs_deref_link(&self, i: usize, link: &str) -> Option<String> {
        let path = self.sysfs_obj_name(i, link);
        let rel = std::fs::read_link(&path).ok()?;
        let mut p = self.sysfs_obj_name(i, "");
        p.push_str(&rel.to_string_lossy());
        std::fs::canonicalize(p).ok().map(|x| x.to_string_lossy().into_owned())
    }

    fn sysfs_get_resources(&mut self, i: usize) {
        let name = self.sysfs_obj_name(i, "resource");
        let f = match File::open(&name) {
            Ok(f) => f,
            Err(e) => die!("Cannot open %s: %s", &name, &strerror(errno_of(&e))),
        };
        let mut r = BufReader::new(f);
        let mut lines = [(0u64, 0u64, 0u64); 10];
        let (mut have_bar, mut have_rom, mut have_bridge) = (false, false, false);
        let mut n = 0usize;
        let mut buf = Vec::new();
        while n < 7 + 6 + 4 + 1 {
            buf.clear();
            match r.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                _ => {}
            }
            let b = &buf[..];
            let mut p = 0;
            let mut v = [0u64; 3];
            let mut ok = true;
            for k in 0..3 {
                match scan_hex(b, p, 0) {
                    Some((x, q)) => {
                        v[k] = x;
                        p = q;
                    }
                    None => {
                        ok = false;
                        break;
                    }
                }
            }
            if !ok {
                die!("Syntax error in %s", &name);
            }
            let (start, end, mut flags) = (v[0], v[1], v[2]);
            let size = if end > start { end - start + 1 } else { 0 };
            let d = &mut self.devs[i];
            if n < 6 {
                d.flags[n] = flags;
                flags &= 0xf;
                d.base_addr[n] = start | flags;
                d.size[n] = size;
                have_bar = true;
            } else if n == 6 {
                d.rom_flags = flags;
                flags &= 0xf;
                d.rom_base_addr = start | flags;
                d.rom_size = size;
                have_rom = true;
            } else if n < 7 + 6 + 4 {
                lines[n - 7] = (flags, start, size);
            }
            n += 1;
        }
        if n == 7 + 4 || n == 7 + 6 + 4 {
            let off = if n == 7 + 6 + 4 { 6 } else { 0 };
            let d = &mut self.devs[i];
            for k in 0..4 {
                d.bridge_flags[k] = lines[off + k].0;
                d.bridge_base_addr[k] = lines[off + k].1;
                d.bridge_size[k] = lines[off + k].2;
            }
            have_bridge = true;
        }
        if !have_bar {
            self.clear_fill(i, PCI_FILL_BASES | PCI_FILL_SIZES | PCI_FILL_IO_FLAGS);
        }
        if !have_rom {
            self.clear_fill(i, PCI_FILL_ROM_BASE);
        }
        if !have_bridge {
            self.clear_fill(i, PCI_FILL_BRIDGE_BASES);
        }
    }

    fn sysfs_fill_slots(&mut self) {
        let dirname = crate::sf!("%s/slots", &self.get_param("sysfs.path"));
        let Ok(rd) = std::fs::read_dir(&dirname) else { return };
        for e in rd.flatten() {
            let ename = e.file_name().to_string_lossy().into_owned();
            if ename.starts_with('.') {
                continue;
            }
            let path = crate::sf!("%s/%s/%s", &dirname, &ename, "address");
            let Ok(f) = File::open(&path) else { continue };
            let mut r = BufReader::new(f);
            let mut buf = Vec::new();
            // fgets(buf, 16)
            let _ = r.by_ref().take(15).read_until(b'\n', &mut buf);
            let s = String::from_utf8_lossy(&buf).into_owned();
            let b = s.as_bytes();
            let mut v = [0u64; 3];
            let mut res = 0;
            let mut p = 0;
            for k in 0..3 {
                match scan_hex(b, p, 0) {
                    Some((x, q)) => {
                        v[k] = x;
                        res += 1;
                        p = q;
                        if k < 2 {
                            if p < b.len() && b[p] == b':' {
                                p += 1;
                            } else {
                                break;
                            }
                        }
                    }
                    None => break,
                }
            }
            if buf.is_empty() || res < 3 {
                if res != 2 {
                    self.warning(&crate::sf!("sysfs_fill_slots: Couldn't parse entry address %s", &s));
                }
            } else {
                for k in self.linked_rev() {
                    let d = &mut self.devs[k];
                    if v[0] as u32 == d.domain as u32 && v[1] as u8 == d.bus && v[1] < 256 && v[2] as u8 == d.dev && v[2] < 256 && d.phy_slot.is_none() {
                        d.phy_slot = Some(ename.clone());
                        d.set_prop(PCI_FILL_PHYS_SLOT, &ename);
                    }
                }
            }
        }
    }

    fn sysfs_fill_info(&mut self, i: usize, flags: u32) {
        if !self.buscentric {
            if self.want_fill(i, flags, PCI_FILL_IDENT) {
                let v = self.sysfs_get_value(i, "vendor", true);
                let d = self.sysfs_get_value(i, "device", true);
                self.devs[i].vendor_id = v as u16;
                self.devs[i].device_id = d as u16;
            }
            let want_class = self.want_fill(i, flags, PCI_FILL_CLASS);
            let want_class_ext = self.want_fill(i, flags, PCI_FILL_CLASS_EXT);
            if want_class || want_class_ext {
                let value = self.sysfs_get_value(i, "class", true);
                if want_class {
                    self.devs[i].device_class = (value >> 8) as u16;
                }
                if want_class_ext {
                    self.devs[i].prog_if = (value & 0xff) as u8;
                    let mut v = self.sysfs_get_value(i, "revision", false);
                    if v < 0 {
                        v = self.read_byte(i, PCI_REVISION_ID) as i32;
                    }
                    if v >= 0 {
                        self.devs[i].rev_id = v as u8;
                    }
                }
            }
            if self.want_fill(i, flags, PCI_FILL_SUBSYS) {
                let v = self.sysfs_get_value(i, "subsystem_vendor", false);
                if v >= 0 {
                    self.devs[i].subsys_vendor_id = v as u16;
                    let v2 = self.sysfs_get_value(i, "subsystem_device", false);
                    if v2 >= 0 {
                        self.devs[i].subsys_id = v2 as u16;
                    }
                } else {
                    self.clear_fill(i, PCI_FILL_SUBSYS);
                }
            }
            if self.want_fill(i, flags, PCI_FILL_IRQ) {
                self.devs[i].irq = self.sysfs_get_value(i, "irq", true);
            }
            if self.want_fill(i, flags, PCI_FILL_BASES | PCI_FILL_ROM_BASE | PCI_FILL_SIZES | PCI_FILL_IO_FLAGS | PCI_FILL_BRIDGE_BASES) {
                self.sysfs_get_resources(i);
            }
            if self.want_fill(i, flags, PCI_FILL_PARENT) {
                let rel = self.sysfs_obj_name(i, "..");
                let abs = std::fs::canonicalize(&rel).ok().map(|p| p.to_string_lossy().into_owned());
                let mut parent = None;
                if let Some(a) = &abs {
                    if let Some(k) = a.rfind('/') {
                        let name = &a[k + 1..];
                        let (n, v) = scan_bdf4(name);
                        if n == 4 && v[0] <= 0x7fffffff {
                            parent = self.linked_rev().into_iter().find(|&p| {
                                let e = &self.devs[p];
                                e.domain == v[0] as i32 && e.bus as u64 == v[1] && e.dev as u64 == v[2] && e.func as u64 == v[3]
                            });
                        }
                    }
                }
                if let Some(p) = parent {
                    let r = self.sysfs_obj_name(p, ".");
                    let canon = std::fs::canonicalize(&r).ok().map(|p| p.to_string_lossy().into_owned());
                    if canon.is_none() || canon != abs {
                        parent = None;
                    }
                }
                if parent.is_some() {
                    self.devs[i].parent = parent;
                } else {
                    self.clear_fill(i, PCI_FILL_PARENT);
                }
            }
        }
        if self.want_fill(i, flags, PCI_FILL_PHYS_SLOT) {
            self.sysfs_fill_slots();
            for k in self.linked_rev() {
                self.devs[k].known_fields |= PCI_FILL_PHYS_SLOT;
            }
        }
        if self.want_fill(i, flags, PCI_FILL_MODULE_ALIAS) {
            if let Some(s) = self.sysfs_get_string(i, "modalias", false) {
                self.devs[i].module_alias = Some(s.clone());
                self.devs[i].set_prop(PCI_FILL_MODULE_ALIAS, &s);
            }
        }
        if self.want_fill(i, flags, PCI_FILL_LABEL) {
            if let Some(s) = self.sysfs_get_string(i, "label", false) {
                self.devs[i].label = Some(s.clone());
                self.devs[i].set_prop(PCI_FILL_LABEL, &s);
            }
        }
        if self.want_fill(i, flags, PCI_FILL_NUMA_NODE) {
            self.devs[i].numa_node = self.sysfs_get_value(i, "numa_node", false);
        }
        if self.want_fill(i, flags, PCI_FILL_IOMMU_GROUP) {
            if let Some(g) = self.sysfs_deref_link(i, "iommu_group") {
                let base = basename(&g);
                self.devs[i].set_prop(PCI_FILL_IOMMU_GROUP, &base);
            }
        }
        if self.want_fill(i, flags, PCI_FILL_DT_NODE) {
            if let Some(n) = self.sysfs_deref_link(i, "of_node") {
                self.devs[i].set_prop(PCI_FILL_DT_NODE, &n);
            }
        }
        if self.want_fill(i, flags, PCI_FILL_DRIVER) {
            match self.sysfs_deref_link(i, "driver") {
                Some(p) => {
                    let drv = match p.rfind('/') {
                        Some(k) => p[k + 1..].to_string(),
                        None => p.clone(),
                    };
                    self.devs[i].set_prop(PCI_FILL_DRIVER, &drv);
                }
                None => self.clear_fill(i, PCI_FILL_DRIVER),
            }
        }
        if self.want_fill(i, flags, PCI_FILL_RCD_LNK) {
            if let Some(s) = self.sysfs_get_string(i, "rcd_link_cap", false) {
                self.devs[i].rcd_link_cap = strtoul16(&s) as u32;
            }
            if let Some(s) = self.sysfs_get_string(i, "rcd_link_ctrl", false) {
                self.devs[i].rcd_link_ctrl = strtoul16(&s) as u16;
            }
            if let Some(s) = self.sysfs_get_string(i, "rcd_link_status", false) {
                self.devs[i].rcd_link_status = strtoul16(&s) as u16;
            }
        }
        self.generic_fill_info(i, flags);
    }

    fn get_hdr_type(&mut self, i: usize) -> i32 {
        if self.devs[i].hdrtype < 0 {
            self.devs[i].hdrtype = (self.read_byte(i, PCI_HEADER_TYPE) & 0x7f) as i32;
        }
        self.devs[i].hdrtype
    }

    fn generic_fill_info(&mut self, i: usize, flags: u32) {
        if self.want_fill(i, flags, PCI_FILL_IDENT) {
            self.devs[i].vendor_id = self.read_word(i, PCI_VENDOR_ID);
            self.devs[i].device_id = self.read_word(i, PCI_DEVICE_ID);
        }
        if self.want_fill(i, flags, PCI_FILL_CLASS) {
            self.devs[i].device_class = self.read_word(i, PCI_CLASS_DEVICE);
        }
        if self.want_fill(i, flags, PCI_FILL_CLASS_EXT) {
            self.devs[i].prog_if = self.read_byte(i, PCI_CLASS_PROG);
            self.devs[i].rev_id = self.read_byte(i, PCI_REVISION_ID);
        }
        if self.want_fill(i, flags, PCI_FILL_SUBSYS) {
            match self.get_hdr_type(i) as u32 {
                PCI_HEADER_TYPE_NORMAL => {
                    self.devs[i].subsys_vendor_id = self.read_word(i, PCI_SUBSYSTEM_VENDOR_ID);
                    self.devs[i].subsys_id = self.read_word(i, PCI_SUBSYSTEM_ID);
                }
                PCI_HEADER_TYPE_BRIDGE => {
                    if let Some(c) = self.find_cap(i, PCI_CAP_ID_SSVID as u16, PCI_CAP_NORMAL) {
                        self.devs[i].subsys_vendor_id = self.read_word(i, c.addr + PCI_SSVID_VENDOR);
                        self.devs[i].subsys_id = self.read_word(i, c.addr + PCI_SSVID_DEVICE);
                    }
                }
                PCI_HEADER_TYPE_CARDBUS => {
                    self.devs[i].subsys_vendor_id = self.read_word(i, PCI_CB_SUBSYSTEM_VENDOR_ID);
                    self.devs[i].subsys_id = self.read_word(i, PCI_CB_SUBSYSTEM_ID);
                }
                _ => self.clear_fill(i, PCI_FILL_SUBSYS),
            }
        }
        if self.want_fill(i, flags, PCI_FILL_IRQ) {
            self.devs[i].irq = self.read_byte(i, PCI_INTERRUPT_LINE) as i32;
        }
        if self.want_fill(i, flags, PCI_FILL_BASES) {
            self.devs[i].base_addr = [0; 6];
            let cnt = match self.get_hdr_type(i) as u32 {
                PCI_HEADER_TYPE_NORMAL => 6,
                PCI_HEADER_TYPE_BRIDGE => 2,
                PCI_HEADER_TYPE_CARDBUS => 1,
                _ => 0,
            };
            let mut k = 0;
            while k < cnt {
                let x = self.read_long(i, PCI_BASE_ADDRESS_0 + k as u32 * 4);
                if x == 0 || x == !0 {
                    k += 1;
                    continue;
                }
                if x & PCI_BASE_ADDRESS_SPACE == PCI_BASE_ADDRESS_SPACE_IO {
                    self.devs[i].base_addr[k] = x as u64;
                } else if x & PCI_BASE_ADDRESS_MEM_TYPE_MASK != PCI_BASE_ADDRESS_MEM_TYPE_64 {
                    self.devs[i].base_addr[k] = x as u64;
                } else if k >= cnt - 1 {
                    let d = &self.devs[i];
                    self.warning(&crate::sf!("%04x:%02x:%02x.%d: Invalid 64-bit address seen for BAR %d.", d.domain, d.bus, d.dev, d.func, k as i32));
                } else {
                    k += 1;
                    let y = self.read_long(i, PCI_BASE_ADDRESS_0 + k as u32 * 4);
                    self.devs[i].base_addr[k - 1] = x as u64 | ((y as u64) << 32);
                }
                k += 1;
            }
        }
        if self.want_fill(i, flags, PCI_FILL_ROM_BASE) {
            self.devs[i].rom_base_addr = 0;
            let reg = match self.get_hdr_type(i) as u32 {
                PCI_HEADER_TYPE_NORMAL => PCI_ROM_ADDRESS,
                PCI_HEADER_TYPE_BRIDGE => PCI_ROM_ADDRESS1,
                _ => 0,
            };
            if reg != 0 {
                let u = self.read_long(i, reg);
                if u != 0xffffffff {
                    self.devs[i].rom_base_addr = u as u64;
                }
            }
        }
        self.scan_caps(i, flags);
    }

    // ---------- capabilities ----------
    fn scan_caps(&mut self, i: usize, mut want: u32) {
        if want & PCI_FILL_EXT_CAPS != 0 {
            want |= PCI_FILL_CAPS;
        }
        if self.want_fill(i, want, PCI_FILL_CAPS) {
            self.scan_trad_caps(i);
        }
        if self.want_fill(i, want, PCI_FILL_EXT_CAPS) {
            self.scan_ext_caps(i);
        }
    }

    fn add_cap(&mut self, i: usize, addr: u32, id: u16, typ: u16) {
        self.devs[i].caps.push(Cap { id, typ, addr });
        let d = &self.devs[i];
        self.debug(&crate::sf!("%04x:%02x:%02x.%d: Found capability %04x of type %d at %04x\n", d.domain, d.bus, d.dev, d.func, id, typ, addr));
    }

    fn scan_trad_caps(&mut self, i: usize) {
        let status = self.read_word(i, PCI_STATUS) as u32;
        if status & PCI_STATUS_CAP_LIST == 0 {
            return;
        }
        let mut been = [0u8; 256];
        let mut w = (self.read_byte(i, PCI_CAPABILITY_LIST) & !3) as u32;
        while w != 0 {
            let id = self.read_byte(i, w + PCI_CAP_LIST_ID);
            let next = (self.read_byte(i, w + PCI_CAP_LIST_NEXT) & !3) as u32;
            let seen = been[w as usize];
            been[w as usize] = been[w as usize].wrapping_add(1);
            if seen != 0 {
                break;
            }
            if id == 0xff {
                break;
            }
            self.add_cap(i, w, id as u16, PCI_CAP_NORMAL);
            w = next;
        }
    }

    fn scan_ext_caps(&mut self, i: usize) {
        if self.find_cap(i, PCI_CAP_ID_EXP as u16, PCI_CAP_NORMAL).is_none() {
            return;
        }
        let mut been = vec![0u8; 0x1000];
        let mut w: u32 = 0x100;
        loop {
            let header = self.read_long(i, w);
            if header == 0 || header == 0xffffffff {
                break;
            }
            let id = (header & 0xffff) as u16;
            let seen = been[w as usize];
            been[w as usize] = been[w as usize].wrapping_add(1);
            if seen != 0 {
                break;
            }
            self.add_cap(i, w, id, PCI_CAP_EXTENDED);
            w = (header >> 20) & !3;
            if w == 0 {
                break;
            }
        }
    }

    pub fn find_cap(&mut self, i: usize, id: u16, typ: u16) -> Option<Cap> {
        self.find_cap_nr(i, id, typ, None)
    }

    pub fn find_cap_nr(&mut self, i: usize, id: u16, typ: u16, cap_number: Option<&mut u32>) -> Option<Cap> {
        let target = cap_number.as_ref().map(|c| **c).unwrap_or(0);
        self.fill_info(i, if typ == PCI_CAP_NORMAL { PCI_FILL_CAPS } else { PCI_FILL_EXT_CAPS });
        let mut found = None;
        let mut index = 0;
        for c in &self.devs[i].caps {
            if c.typ == typ && c.id == id {
                if target == index {
                    found = Some(*c);
                }
                index += 1;
            }
        }
        if let Some(n) = cap_number {
            *n = index;
        }
        found
    }

    // ---------- filtros ----------
    pub fn filter_match(&mut self, f: &Filter, i: usize) -> bool {
        {
            let d = &self.devs[i];
            if (f.domain >= 0 && f.domain != d.domain)
                || (f.bus >= 0 && f.bus != d.bus as i32)
                || (f.slot >= 0 && f.slot != d.dev as i32)
                || (f.func >= 0 && f.func != d.func as i32)
            {
                return false;
            }
        }
        if f.device >= 0 || f.vendor >= 0 {
            self.fill_info(i, PCI_FILL_IDENT);
            let d = &self.devs[i];
            if (f.device >= 0 && f.device != d.device_id as i32) || (f.vendor >= 0 && f.vendor != d.vendor_id as i32) {
                return false;
            }
        }
        if f.device_class >= 0 {
            self.fill_info(i, PCI_FILL_CLASS);
            if ((f.device_class as u32) ^ self.devs[i].device_class as u32) & f.device_class_mask != 0 {
                return false;
            }
        }
        if f.prog_if >= 0 {
            self.fill_info(i, PCI_FILL_CLASS_EXT);
            if f.prog_if != self.devs[i].prog_if as i32 {
                return false;
            }
        }
        true
    }
}

pub fn basename(p: &str) -> String {
    let t = p.trim_end_matches('/');
    if t.is_empty() {
        return if p.is_empty() { ".".into() } else { "/".into() };
    }
    match t.rfind('/') {
        Some(k) => t[k + 1..].to_string(),
        None => t.to_string(),
    }
}

fn access_r(p: &str) -> bool {
    extern "C" {
        fn access(path: *const std::os::raw::c_char, mode: i32) -> i32;
    }
    let c = match std::ffi::CString::new(p) {
        Ok(c) => c,
        Err(_) => return false,
    };
    unsafe { access(c.as_ptr(), 4) == 0 }
}

fn dump_validate(s: &[u8], fmt: &str) -> bool {
    for (k, f) in fmt.bytes().enumerate() {
        let c = s.get(k).copied().unwrap_or(0);
        if f == b'#' {
            if !c.is_ascii_hexdigit() {
                return false;
            }
        } else if f != c {
            return false;
        }
    }
    true
}

/// sscanf(s, "%x:%x.%d")
fn scan_bdf3(s: &str) -> (usize, [u64; 3]) {
    let b = s.as_bytes();
    let mut r = [0u64; 3];
    let Some((v, mut i)) = scan_hex(b, 0, 0) else { return (0, r) };
    r[0] = v;
    if i >= b.len() || b[i] != b':' {
        return (1, r);
    }
    i += 1;
    let Some((v, j)) = scan_hex(b, i, 0) else { return (1, r) };
    r[1] = v;
    i = j;
    if i >= b.len() || b[i] != b'.' {
        return (2, r);
    }
    i += 1;
    match scan_dec(b, i) {
        Some((v, _)) => {
            r[2] = v as u64;
            (3, r)
        }
        None => (2, r),
    }
}

// ---------- parsing de filtros (lib/filter.c) ----------
fn field_defined(f: Option<&str>) -> bool {
    matches!(f, Some(s) if !s.is_empty() && s != "*")
}

fn parse_hex_field(s: Option<&str>, out: &mut i32, maskp: Option<&mut u32>, max: u32) -> bool {
    if !field_defined(s) {
        return true;
    }
    let mut st = s.unwrap().as_bytes();
    let has_mask = maskp.is_some();
    if !has_mask && st.len() >= 2 && st[0] == b'0' && (st[1] == b'x' || st[1] == b'X') {
        st = &st[2..];
    }
    let (mut o, mut mask, mut bound): (u32, u32, u32) = (0, !0, 0);
    for &c in st {
        if (c == b'x' || c == b'X') && has_mask {
            o <<= 4;
            bound = (bound << 4) | 1;
            mask <<= 4;
        } else {
            let d = match c {
                b'0'..=b'9' => c - b'0',
                b'A'..=b'F' => c - b'A' + 10,
                b'a'..=b'f' => c - b'a' + 10,
                _ => return false,
            } as u32;
            o = (o << 4) | d;
            bound = (bound << 4) | d;
            mask = (mask << 4) | 0xf;
        }
        if bound > max {
            return false;
        }
    }
    *out = o as i32;
    if let Some(m) = maskp {
        *m = mask;
    }
    true
}

fn split_to_fields(s: &str, sep: char, n: usize, limit: bool) -> Result<Vec<Option<&str>>, &'static str> {
    if limit && s.len() >= 64 {
        return Err("Expression too long");
    }
    let parts: Vec<&str> = s.split(sep).collect();
    if parts.len() > n {
        return Err("Too many fields");
    }
    let mut v: Vec<Option<&str>> = parts.into_iter().map(Some).collect();
    while v.len() < n {
        v.push(None);
    }
    Ok(v)
}

pub fn filter_parse_slot(f: &mut Filter, s: &str) -> Option<&'static str> {
    let fields = match split_to_fields(s, ':', 3, true) {
        Ok(v) => v,
        Err(e) => return Some(e),
    };
    let mut i = 0;
    if fields[2].is_some() {
        if !parse_hex_field(fields[0], &mut f.domain, None, 0x7fffffff) {
            return Some("Invalid domain number");
        }
        i += 1;
    }
    if fields[i + 1].is_some() {
        if !parse_hex_field(fields[i], &mut f.bus, None, 0xff) {
            return Some("Invalid bus number");
        }
        i += 1;
    }
    let fdev = fields[i];
    if field_defined(fdev) {
        let sf = match split_to_fields(fdev.unwrap(), '.', 2, false) {
            Ok(v) => v,
            Err(_) => return Some("Invalid slot/function number"),
        };
        if !parse_hex_field(sf[0], &mut f.slot, None, 0x1f) {
            return Some("Invalid slot number");
        }
        if !parse_hex_field(sf[1], &mut f.func, None, 7) {
            return Some("Invalid function number");
        }
    }
    None
}

pub fn filter_parse_id(f: &mut Filter, s: &str) -> Option<&'static str> {
    let fields = match split_to_fields(s, ':', 4, true) {
        Ok(v) => v,
        Err(e) => return Some(e),
    };
    if fields[1].is_none() {
        return Some("At least two fields must be given");
    }
    if !parse_hex_field(fields[0], &mut f.vendor, None, 0xffff) {
        return Some("Invalid vendor ID");
    }
    if !parse_hex_field(fields[1], &mut f.device, None, 0xffff) {
        return Some("Invalid device ID");
    }
    let mut m = f.device_class_mask;
    if !parse_hex_field(fields[2], &mut f.device_class, Some(&mut m), 0xffff) {
        return Some("Invalid class code");
    }
    f.device_class_mask = m;
    if !parse_hex_field(fields[3], &mut f.prog_if, None, 0xff) {
        return Some("Invalid programming interface code");
    }
    None
}

pub fn _unused() {
    let _ = pf!("");
}
