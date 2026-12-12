//! Tradução de IDs pra nomes (lib/names*.c), lendo pci.ids ou pci.ids.gz.

use crate::pci::L;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::io::Read;

pub const ID_UNKNOWN: u8 = 0;
pub const ID_VENDOR: u8 = 1;
pub const ID_DEVICE: u8 = 2;
pub const ID_SUBSYSTEM: u8 = 3;
pub const ID_GEN_SUBSYSTEM: u8 = 4;
pub const ID_CLASS: u8 = 5;
pub const ID_SUBCLASS: u8 = 6;
pub const ID_PROGIF: u8 = 7;

pub const PCI_LOOKUP_VENDOR: u32 = 1;
pub const PCI_LOOKUP_DEVICE: u32 = 2;
pub const PCI_LOOKUP_CLASS: u32 = 4;
pub const PCI_LOOKUP_SUBSYSTEM: u32 = 8;
pub const PCI_LOOKUP_PROGIF: u32 = 16;
pub const PCI_LOOKUP_NUMERIC: u32 = 0x10000;
pub const PCI_LOOKUP_NO_NUMBERS: u32 = 0x20000;
pub const PCI_LOOKUP_MIXED: u32 = 0x40000;

#[derive(Default)]
pub struct FxHasher(u64);
impl Hasher for FxHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(b as u64);
        }
    }
    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.write_u64(i as u64)
    }
    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.write_u64(i as u64)
    }
}

pub struct Names {
    data: Vec<u8>,
    map: HashMap<(u8, u32, u32), (u32, u32), BuildHasherDefault<FxHasher>>,
}

impl Names {
    fn get(&self, cat: u8, id1: u32, id2: u32, id3: u32, id4: u32) -> Option<&str> {
        let k = (cat, (id1 << 16) | (id2 & 0xffff), (id3 << 16) | (id4 & 0xffff));
        let &(s, l) = self.map.get(&k)?;
        let b = &self.data[s as usize..(s + l) as usize];
        Some(std::str::from_utf8(b).unwrap_or("?"))
    }
}

fn id_hex(p: &[u8], cnt: usize) -> i32 {
    let mut x: i32 = 0;
    for k in 0..cnt {
        let c = p.get(k).copied().unwrap_or(0);
        x <<= 4;
        x += match c {
            b'0'..=b'9' => (c - b'0') as i32,
            b'a'..=b'f' => (c - b'a' + 10) as i32,
            b'A'..=b'F' => (c - b'A' + 10) as i32,
            _ => return -1,
        };
    }
    x
}

#[inline]
fn white(c: u8) -> bool {
    c == b' ' || c == b'\t'
}

/// Analisa o pci.ids inteiro. Erro: (mensagem, linha).
fn parse(data: Vec<u8>) -> (Names, Option<(&'static str, i32)>) {
    let mut n = Names { data: Vec::new(), map: HashMap::with_capacity_and_hasher(48 * 1024, Default::default()) };
    let mut map = std::mem::take(&mut n.map);
    let (mut id1, mut id2, mut id3, mut id4) = (0i32, 0i32, 0i32, 0i32);
    let mut cat: i32 = -1;
    let mut lino = 0;
    let mut pos = 0usize;
    let len = data.len();
    let pe = "Parse error";
    let mut err = None;
    'outer: while pos < len {
        // fgets(line, 1024): até 1023 bytes ou '\n'
        let lim = (pos + 1023).min(len);
        let mut e = pos;
        let mut had_nl = false;
        while e < lim {
            if data[e] == b'\n' {
                had_nl = true;
                break;
            }
            e += 1;
        }
        let chunk_end = if had_nl { e + 1 } else { e };
        lino += 1;
        let line_start = pos;
        pos = chunk_end;
        // procura fim lógico: NUL, \n ou \r
        let mut p = line_start;
        while p < e && data[p] != 0 && data[p] != b'\r' {
            p += 1;
        }
        let hit_term = p < e || had_nl;
        if !hit_term && pos < len {
            err = Some(("Line too long", lino));
            break;
        }
        let mut end = p;
        if end > line_start && white(data[end - 1]) {
            end -= 1;
        }
        let line = &data[line_start..end];
        let mut q = 0;
        while q < line.len() && white(line[q]) {
            q += 1;
        }
        if q >= line.len() || line[q] == b'#' {
            continue;
        }
        let mut q = 0;
        while q < line.len() && line[q] == b'\t' {
            q += 1;
        }
        let nest = q;
        let at = |k: usize| line.get(k).copied().unwrap_or(0);
        let mut p = q;
        if nest == 0 {
            if at(0) == b'C' && at(1) == b' ' {
                id1 = id_hex(&line[2..], 2);
                if id1 < 0 || !white(at(4)) {
                    err = Some((pe, lino));
                    break;
                }
                cat = ID_CLASS as i32;
                p = 5;
            } else if at(0) == b'S' && at(1) == b' ' {
                id1 = id_hex(&line[2..], 4);
                if id1 < 0 || at(6) != 0 {
                    err = Some((pe, lino));
                    break;
                }
                if !map.contains_key(&(ID_VENDOR, (id1 as u32) << 16, 0)) {
                    err = Some(("Vendor does not exist", lino));
                    break;
                }
                cat = ID_GEN_SUBSYSTEM as i32;
                continue;
            } else if at(0).is_ascii_uppercase() && at(1) == b' ' {
                cat = ID_UNKNOWN as i32;
                continue;
            } else {
                id1 = id_hex(line, 4);
                if id1 < 0 || !white(at(4)) {
                    err = Some((pe, lino));
                    break;
                }
                cat = ID_VENDOR as i32;
                p = 5;
            }
            id2 = 0;
            id3 = 0;
            id4 = 0;
        } else if cat == ID_UNKNOWN as i32 {
            continue;
        } else if nest == 1 {
            let c = cat as u8;
            match c {
                ID_VENDOR | ID_DEVICE | ID_SUBSYSTEM | ID_GEN_SUBSYSTEM => {
                    id2 = id_hex(&line[p..], 4);
                    if id2 < 0 || !white(at(p + 4)) {
                        err = Some((pe, lino));
                        break;
                    }
                    p += 5;
                    if c != ID_GEN_SUBSYSTEM {
                        cat = ID_DEVICE as i32;
                    }
                    id3 = 0;
                    id4 = 0;
                }
                ID_CLASS | ID_SUBCLASS | ID_PROGIF => {
                    id2 = id_hex(&line[p..], 2);
                    if id2 < 0 || !white(at(p + 2)) {
                        err = Some((pe, lino));
                        break;
                    }
                    p += 3;
                    cat = ID_SUBCLASS as i32;
                    id3 = 0;
                    id4 = 0;
                }
                _ => {
                    err = Some((pe, lino));
                    break;
                }
            }
        } else if nest == 2 {
            match cat as u8 {
                ID_DEVICE | ID_SUBSYSTEM => {
                    id3 = id_hex(&line[p..], 4);
                    id4 = if id3 >= 0 && white(at(p + 4)) { id_hex(line.get(p + 5..).unwrap_or(&[]), 4) } else { -1 };
                    if id3 < 0 || !white(at(p + 4)) || id4 < 0 || !white(at(p + 9)) {
                        err = Some((pe, lino));
                        break;
                    }
                    p += 10;
                    cat = ID_SUBSYSTEM as i32;
                }
                ID_CLASS | ID_SUBCLASS | ID_PROGIF => {
                    id3 = id_hex(&line[p..], 2);
                    if id3 < 0 || !white(at(p + 2)) {
                        err = Some((pe, lino));
                        break;
                    }
                    p += 3;
                    cat = ID_PROGIF as i32;
                    id4 = 0;
                }
                _ => {
                    err = Some((pe, lino));
                    break;
                }
            }
        } else {
            err = Some((pe, lino));
            break;
        }
        while p < line.len() && white(line[p]) {
            p += 1;
        }
        if p >= line.len() {
            err = Some((pe, lino));
            break;
        }
        let key = (cat as u8, ((id1 as u32) << 16) | (id2 as u32 & 0xffff), ((id3 as u32) << 16) | (id4 as u32 & 0xffff));
        let start = (line_start + p) as u32;
        let l = (line.len() - p) as u32;
        if map.contains_key(&key) {
            err = Some(("Duplicate entry", lino));
            break 'outer;
        }
        map.insert(key, (start, l));
    }
    n.map = map;
    n.data = data;
    (n, err)
}

fn open_ids(name: &str) -> Option<Vec<u8>> {
    let mut f = std::fs::File::open(name).ok()?;
    let mut raw = Vec::new();
    f.read_to_end(&mut raw).ok()?;
    if raw.len() >= 2 && raw[0] == 0x1f && raw[1] == 0x8b {
        let mut out = Vec::with_capacity(raw.len() * 4);
        let mut d = flate2::read::MultiGzDecoder::new(&raw[..]);
        // como o gzgets: o que der pra descomprimir é usado
        let _ = d.read_to_end(&mut out);
        Some(out)
    } else {
        Some(raw)
    }
}

/// format_name / format_name_pair: corta como o snprintf + "..." do C
fn fit(s: String, size: usize) -> String {
    if s.len() >= size {
        let mut b = s.into_bytes();
        b.truncate(size - 4);
        b.extend_from_slice(b"...");
        String::from_utf8_lossy(&b).into_owned()
    } else {
        s
    }
}

pub enum Q {
    Vendor(u32),
    Device(u32, u32),
    VendorDevice(u32, u32),
    SubVendor(u32),
    SubDevice(u32, u32, u32, u32),
    SubVendorDevice(u32, u32, u32, u32),
    Class(u32),
    ProgIf(u32, u32),
}

impl L {
    pub fn load_name_list(&mut self) {
        self.names = None;
        self.id_load_attempted = true;
        let mut data = open_ids(&self.id_file_name);
        if data.is_none() && self.id_file_name.len() >= 3 && self.id_file_name.ends_with(".gz") {
            let n = self.id_file_name[..self.id_file_name.len() - 3].to_string();
            self.id_file_name = n;
            data = open_ids(&self.id_file_name);
        }
        let Some(data) = data else { return };
        let (names, err) = parse(data);
        self.names = Some(names);
        if let Some((e, lino)) = err {
            crate::die!("%s at %s, line %d\n", e, &self.id_file_name, lino);
        }
    }

    fn id_lookup(&self, cat: u8, id1: u32, id2: u32, id3: u32, id4: u32) -> Option<&str> {
        let n = self.names.as_ref()?.get(cat, id1, id2, id3, id4)?;
        if n.is_empty() {
            None
        } else {
            Some(n)
        }
    }

    fn id_lookup_subsys(&self, iv: u32, id: u32, isv: u32, isd: u32) -> Option<&str> {
        let mut d = None;
        if iv > 0 && id > 0 {
            d = self.id_lookup(ID_SUBSYSTEM, iv, id, isv, isd);
        }
        if d.is_none() {
            d = self.id_lookup(ID_GEN_SUBSYSTEM, isv, isd, 0, 0);
        }
        if d.is_none() && iv == isv && id == isd {
            d = self.id_lookup(ID_DEVICE, iv, id, 0, 0);
        }
        d
    }

    /// pci_lookup_name. None só com PCI_LOOKUP_NO_NUMBERS.
    pub fn lookup_name(&mut self, size: usize, mut flags: u32, q: Q) -> Option<String> {
        flags |= self.id_lookup_mode;
        if flags & PCI_LOOKUP_NO_NUMBERS == 0 {
            if self.numeric_ids > 1 {
                flags |= PCI_LOOKUP_MIXED;
            } else if self.numeric_ids != 0 {
                flags |= PCI_LOOKUP_NUMERIC;
            }
        }
        if flags & PCI_LOOKUP_MIXED != 0 {
            flags &= !PCI_LOOKUP_NUMERIC;
        }
        if !self.id_load_attempted && flags & PCI_LOOKUP_NUMERIC == 0 {
            self.load_name_list();
        }
        let fmt1 = |flags: u32, name: Option<&str>, num: &str, unknown: &str| -> Option<String> {
            if flags & PCI_LOOKUP_NO_NUMBERS != 0 && name.is_none() {
                return None;
            }
            let s = if flags & PCI_LOOKUP_NUMERIC != 0 {
                num.to_string()
            } else if let Some(n) = name {
                if flags & PCI_LOOKUP_MIXED == 0 {
                    n.to_string()
                } else {
                    format!("{} [{}]", n, num)
                }
            } else if flags & PCI_LOOKUP_MIXED != 0 {
                format!("{} [{}]", unknown, num)
            } else {
                format!("{} {}", unknown, num)
            };
            Some(fit(s, size))
        };
        let fmt2 = |flags: u32, v: Option<&str>, d: Option<&str>, num: &str| -> Option<String> {
            if flags & PCI_LOOKUP_NO_NUMBERS != 0 && (v.is_none() || d.is_none()) {
                return None;
            }
            let s = if flags & PCI_LOOKUP_NUMERIC != 0 {
                num.to_string()
            } else if flags & PCI_LOOKUP_MIXED != 0 {
                match (v, d) {
                    (Some(v), Some(d)) => format!("{} {} [{}]", v, d, num),
                    (None, _) => format!("Device [{}]", num),
                    (Some(v), None) => format!("{} Device [{}]", v, num),
                }
            } else {
                match (v, d) {
                    (Some(v), Some(d)) => format!("{} {}", v, d),
                    (None, _) => format!("Device {}", num),
                    (Some(v), None) => format!("{} Device {}", v, &num[5..]),
                }
            };
            Some(fit(s, size))
        };
        match q {
            Q::Vendor(iv) => fmt1(flags, self.id_lookup(ID_VENDOR, iv, 0, 0, 0), &format!("{:04x}", iv), "Vendor"),
            Q::Device(iv, id) => fmt1(flags, self.id_lookup(ID_DEVICE, iv, id, 0, 0), &format!("{:04x}", id), "Device"),
            Q::VendorDevice(iv, id) => {
                let num = format!("{:04x}:{:04x}", iv, id);
                fmt2(flags, self.id_lookup(ID_VENDOR, iv, 0, 0, 0), self.id_lookup(ID_DEVICE, iv, id, 0, 0), &num)
            }
            Q::SubVendor(isv) => fmt1(flags, self.id_lookup(ID_VENDOR, isv, 0, 0, 0), &format!("{:04x}", isv), "Unknown vendor"),
            Q::SubDevice(iv, id, isv, isd) => fmt1(flags, self.id_lookup_subsys(iv, id, isv, isd), &format!("{:04x}", isd), "Device"),
            Q::SubVendorDevice(iv, id, isv, isd) => {
                let num = format!("{:04x}:{:04x}", isv, isd);
                fmt2(flags, self.id_lookup(ID_VENDOR, isv, 0, 0, 0), self.id_lookup_subsys(iv, id, isv, isd), &num)
            }
            Q::Class(icls) => {
                let num = format!("{:04x}", icls);
                let mut f = flags;
                let mut cls = self.id_lookup(ID_SUBCLASS, icls >> 8, icls & 0xff, 0, 0);
                if cls.is_none() {
                    cls = self.id_lookup(ID_CLASS, icls >> 8, 0, 0, 0);
                    if cls.is_some() && f & PCI_LOOKUP_NUMERIC == 0 {
                        f |= PCI_LOOKUP_MIXED;
                    }
                }
                fmt1(f, cls, &num, "Class")
            }
            Q::ProgIf(icls, ipif) => {
                let num = format!("{:02x}", ipif);
                let mut pif = self.id_lookup(ID_PROGIF, icls >> 8, icls & 0xff, ipif, 0).map(|s| s.to_string());
                if pif.is_none() && icls == 0x0101 && ipif & 0x70 == 0 {
                    let mut s = String::new();
                    for (bit, t) in [(0x80, " Master"), (0x08, " SecP"), (0x04, " SecO"), (0x02, " PriP"), (0x01, " PriO")] {
                        if ipif & bit != 0 {
                            s.push_str(t);
                        }
                    }
                    pif = Some(if s.is_empty() { s } else { s[1..].to_string() });
                }
                fmt1(flags, pif.as_deref(), &num, "ProgIf")
            }
        }
    }
}
