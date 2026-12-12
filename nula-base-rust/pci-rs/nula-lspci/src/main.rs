//! nula-lspci: lspci (pciutils 3.14.0) reescrito em Rust pro NulaOS.
//! Mesma saída do original; strings de formato copiadas do C.
#![allow(clippy::too_many_arguments, non_upper_case_globals, dead_code)]

#[macro_use]
mod fmt;
mod caps;
mod ecaps;
mod header;
mod kernel;
mod map;
mod names;
mod pci;
mod tree;
mod vendor;
mod vpd;

use fmt::{flag, putchar};
use header::*;
use names::*;
use pci::*;

pub const PCIUTILS_VERSION: &str = "3.14.0";

impl L {
    // ---------- acesso ao config space do lspci ----------
    pub fn read_block(&mut self, d: usize, pos: u32, len: u32) -> bool {
        let mut buf = vec![0u8; len as usize];
        let ok = self.method_read(d, pos, &mut buf);
        if ok {
            let c = &mut self.devs[d].config;
            c[pos as usize..(pos + len) as usize].copy_from_slice(&buf);
        }
        ok
    }

    pub fn config_fetch(&mut self, d: usize, pos: u32, len: u32) -> bool {
        let end = pos + len;
        let (mut pos, mut len) = (pos, len);
        {
            let dv = &self.devs[d];
            while pos < dv.config_bufsize && len > 0 && dv.present[pos as usize] != 0 {
                pos += 1;
                len -= 1;
            }
            while pos + len <= dv.config_bufsize && len > 0 && dv.present[(pos + len - 1) as usize] != 0 {
                len -= 1;
            }
        }
        if len == 0 {
            return true;
        }
        if end > self.devs[d].config_bufsize {
            let dv = &mut self.devs[d];
            while end > dv.config_bufsize {
                dv.config_bufsize *= 2;
            }
            dv.config.resize(dv.config_bufsize as usize, 0);
            dv.present.resize(dv.config_bufsize as usize, 0);
        }
        let r = self.read_block(d, pos, len);
        if r {
            let dv = &mut self.devs[d];
            for b in &mut dv.present[pos as usize..(pos + len) as usize] {
                *b = 1;
            }
        }
        r
    }

    fn check_conf_range(&self, d: usize, pos: u32, len: u32) {
        let dv = &self.devs[d];
        for p in pos..pos + len {
            if dv.present.get(p as usize).copied().unwrap_or(0) == 0 {
                die!("Internal bug: Accessing non-read configuration byte at position %x", p);
            }
        }
    }
    pub fn get_conf_byte(&self, d: usize, pos: u32) -> u8 {
        self.check_conf_range(d, pos, 1);
        self.devs[d].config[pos as usize]
    }
    pub fn get_conf_word(&self, d: usize, pos: u32) -> u16 {
        self.check_conf_range(d, pos, 2);
        let c = &self.devs[d].config;
        c[pos as usize] as u16 | (c[pos as usize + 1] as u16) << 8
    }
    pub fn get_conf_long(&self, d: usize, pos: u32) -> u32 {
        self.check_conf_range(d, pos, 4);
        let c = &self.devs[d].config;
        let p = pos as usize;
        u32::from_le_bytes([c[p], c[p + 1], c[p + 2], c[p + 3]])
    }

    pub fn scan_device(&mut self, p: usize) -> bool {
        if self.devs[p].domain != 0 && self.opt_domains == 0 {
            self.opt_domains = 1;
        }
        let f = self.filter;
        if !self.filter_match(&f, p) && !self.need_topology {
            return false;
        }
        {
            let dv = &mut self.devs[p];
            dv.l_scanned = true;
            dv.l_no_config_access = dv.no_config_access;
            dv.config_cached = 64;
            dv.config_bufsize = 64;
            dv.config = vec![0; 64];
            dv.present = vec![1; 64];
        }
        if !self.devs[p].l_no_config_access && !self.read_block(p, 0, 64) {
            let dv = &mut self.devs[p];
            dv.l_no_config_access = true;
            dv.config_cached = 0;
            dv.config_bufsize = 0;
            dv.present.iter_mut().for_each(|b| *b = 0);
        }
        if !self.devs[p].l_no_config_access && (self.devs[p].config[PCI_HEADER_TYPE as usize] & 0x7f) as u32 == PCI_HEADER_TYPE_CARDBUS && self.config_fetch(p, 64, 64) {
            self.devs[p].config_cached += 64;
        }
        self.devs[p].cache_len = self.devs[p].config_cached as usize;
        let topo = if self.need_topology { PCI_FILL_PARENT } else { 0 };
        self.fill_info(p, PCI_FILL_IDENT | PCI_FILL_CLASS | PCI_FILL_CLASS_EXT | PCI_FILL_SUBSYS | topo);
        true
    }

    fn scan_devices(&mut self) {
        self.scan_bus();
        let mut list = Vec::new();
        for p in self.linked_rev() {
            if self.scan_device(p) {
                list.push(p);
            }
        }
        list.reverse();
        self.first = list;
    }

    fn sort_them(&mut self) {
        let devs = &self.devs;
        self.first.sort_by(|&a, &b| {
            let (x, y) = (&devs[a], &devs[b]);
            (x.domain, x.bus, x.dev, x.func).cmp(&(y.domain, y.bus, y.dev, y.func))
        });
    }

    // ---------- saída normal ----------
    fn show_slot_path(&self, d: usize) {
        let p = &self.devs[d];
        if self.opt_path != 0 {
            if let Some(bus) = p.parent_bus {
                if let Some(br) = self.buses[bus].parent_bridge {
                    if let Some(bd) = self.bridges[br].br_dev {
                        self.show_slot_path(bd);
                        if self.opt_path > 1 {
                            pf!("/%02x:%02x.%d", p.bus, p.dev, p.func);
                        } else {
                            pf!("/%02x.%d", p.dev, p.func);
                        }
                        return;
                    }
                }
            }
        }
        pf!("%02x:%02x.%d", p.bus, p.dev, p.func);
    }

    pub fn show_slot_name(&self, d: usize) {
        let p = &self.devs[d];
        let show = if self.opt_machine == 0 { self.opt_domains != 0 } else { p.domain != 0 || self.opt_domains >= 2 };
        if show {
            pf!("%04x:", p.domain);
        }
        self.show_slot_path(d);
    }

    fn show_terse(&mut self, d: usize) {
        self.show_slot_name(d);
        let (cls, ven, dev) = (self.devs[d].device_class as u32, self.devs[d].vendor_id as u32, self.devs[d].device_id as u32);
        let a = self.lookup_name(256, PCI_LOOKUP_CLASS, Q::Class(cls)).unwrap();
        let b = self.lookup_name(256, PCI_LOOKUP_VENDOR | PCI_LOOKUP_DEVICE, Q::VendorDevice(ven, dev)).unwrap();
        pf!(" %s: %s", &a, &b);
        let p = &self.devs[d];
        if p.known_fields & PCI_FILL_CLASS_EXT != 0 && p.rev_id != 0 {
            pf!(" (rev %02x)", p.rev_id);
        }
        if self.verbose != 0 {
            let c = if p.known_fields & PCI_FILL_CLASS_EXT != 0 { p.prog_if as u32 } else { 0 };
            let x = self.lookup_name(256, PCI_LOOKUP_PROGIF | PCI_LOOKUP_NO_NUMBERS, Q::ProgIf(cls, c));
            if c != 0 || x.is_some() {
                pf!(" (prog-if %02x", c);
                if let Some(x) = &x {
                    pf!(" [%s]", x);
                }
                putchar(b')');
            }
        }
        putchar(b'\n');
        if self.verbose != 0 || self.opt_kernel != 0 {
            self.fill_info(d, PCI_FILL_LABEL);
            if let Some(l) = &self.devs[d].label {
                pf!("\tDeviceName: %s", l);
            }
            let p = &self.devs[d];
            if p.known_fields & PCI_FILL_SUBSYS != 0 && p.subsys_vendor_id != 0 && p.subsys_vendor_id != 0xffff {
                let q = Q::SubVendorDevice(p.vendor_id as u32, p.device_id as u32, p.subsys_vendor_id as u32, p.subsys_id as u32);
                let s = self.lookup_name(256, PCI_LOOKUP_SUBSYSTEM | PCI_LOOKUP_VENDOR | PCI_LOOKUP_DEVICE, q).unwrap();
                pf!("\tSubsystem: %s\n", &s);
            }
        }
    }
}

fn show_size(mut x: u64) {
    const SUF: [&str; 5] = ["", "K", "M", "G", "T"];
    if x == 0 {
        return;
    }
    let mut i = 0;
    while i < SUF.len() - 1 {
        if x % 1024 != 0 {
            break;
        }
        x /= 1024;
        i += 1;
    }
    pf!(" [size=%u%s]", x as u32, SUF[i]);
}

impl L {
    fn show_range(&self, prefix: &str, base: u64, limit: u64, bits: i32, disabled: bool) {
        pf!("%s:", prefix);
        if base <= limit || self.verbose > 2 {
            pf!(" %0*llx-%0*llx", (bits + 3) / 4, base, (bits + 3) / 4, limit);
        }
        if !disabled && base <= limit {
            show_size(limit.wrapping_sub(base).wrapping_add(1));
        } else {
            pf!(" [disabled]");
        }
        if bits != 0 {
            pf!(" [%d-bit]", bits);
        }
        putchar(b'\n');
    }
}

fn ioflg_to_pciflg(ioflg: u64) -> u32 {
    if ioflg & PCI_IORESOURCE_IO as u64 != 0 {
        PCI_BASE_ADDRESS_SPACE_IO
    } else if ioflg & PCI_IORESOURCE_MEM as u64 == 0 {
        0
    } else {
        let mut f = PCI_BASE_ADDRESS_SPACE_MEMORY;
        if ioflg & PCI_IORESOURCE_MEM_64 as u64 != 0 {
            f |= PCI_BASE_ADDRESS_MEM_TYPE_64;
        } else {
            f |= PCI_BASE_ADDRESS_MEM_TYPE_32;
        }
        if ioflg & PCI_IORESOURCE_PREFETCH as u64 != 0 {
            f |= PCI_BASE_ADDRESS_MEM_PREFETCH;
        }
        f
    }
}

impl L {
    fn show_bases(&self, d: usize, cnt: usize, without: bool) {
        let p = &self.devs[d];
        let cmd = if without { (PCI_COMMAND_IO | PCI_COMMAND_MEMORY) as u16 } else { self.get_conf_word(d, PCI_COMMAND) } as u32;
        for i in 0..cnt {
            let pos = p.base_addr[i];
            let len = if p.known_fields & PCI_FILL_SIZES != 0 { p.size[i] } else { 0 };
            let ioflg = if p.known_fields & PCI_FILL_IO_FLAGS != 0 { p.flags[i] } else { 0 };
            let mut flg = if p.known_fields & PCI_FILL_IO_FLAGS != 0 {
                ioflg_to_pciflg(ioflg)
            } else if without {
                0
            } else {
                self.get_conf_long(d, PCI_BASE_ADDRESS_0 + 4 * i as u32)
            };
            let (mut hw_lower, mut hw_upper) = (0u32, 0u32);
            let (mut broken, mut virt) = (false, false);
            if flg == 0xffffffff {
                flg = 0;
            }
            if pos == 0 && flg == 0 && len == 0 {
                continue;
            }
            if self.verbose > 1 {
                pf!("\tRegion %d: ", i as i32);
            } else {
                putchar(b'\t');
            }
            if p.known_fields & PCI_FILL_IO_FLAGS != 0 && !without {
                hw_lower = self.get_conf_long(d, PCI_BASE_ADDRESS_0 + 4 * i as u32);
                if hw_lower & PCI_BASE_ADDRESS_SPACE == ioflg_to_pciflg(ioflg) & PCI_BASE_ADDRESS_SPACE {
                    if ioflg & PCI_IORESOURCE_TYPE_BITS as u64 == PCI_IORESOURCE_MEM as u64 && hw_lower & PCI_BASE_ADDRESS_MEM_TYPE_MASK == PCI_BASE_ADDRESS_MEM_TYPE_64 {
                        if i >= cnt - 1 {
                            broken = true;
                        } else {
                            // (sic) o original lê em +1, não +4
                            hw_upper = self.get_conf_long(d, PCI_BASE_ADDRESS_0 + 4 * i as u32 + 1);
                        }
                    }
                    if pos != 0 && hw_lower == 0 && hw_upper == 0 && ioflg & PCI_IORESOURCE_PCI_EA_BEI as u64 == 0 {
                        virt = true;
                    }
                }
            }
            if flg & PCI_BASE_ADDRESS_SPACE_IO != 0 {
                let a = pos & PCI_BASE_ADDRESS_IO_MASK as u64;
                pf!("I/O ports at ");
                if a != 0 || cmd & PCI_COMMAND_IO != 0 {
                    pf!("%04llx", a);
                } else if hw_lower != 0 {
                    pf!("<ignored>");
                } else {
                    pf!("<unassigned>");
                }
                if virt {
                    pf!(" [virtual]");
                } else if cmd & PCI_COMMAND_IO == 0 {
                    pf!(" [disabled]");
                }
            } else {
                let t = flg & PCI_BASE_ADDRESS_MEM_TYPE_MASK;
                let a = pos & PCI_ADDR_MEM_MASK;
                pf!("Memory at ");
                if broken {
                    pf!("<broken-64-bit-slot>");
                } else if a != 0 {
                    pf!("%08llx", a);
                } else if hw_lower != 0 || hw_upper != 0 {
                    pf!("<ignored>");
                } else {
                    pf!("<unassigned>");
                }
                let ts = if t == PCI_BASE_ADDRESS_MEM_TYPE_32 {
                    "32-bit"
                } else if t == PCI_BASE_ADDRESS_MEM_TYPE_64 {
                    "64-bit"
                } else if t == PCI_BASE_ADDRESS_MEM_TYPE_1M {
                    "low-1M"
                } else {
                    "type 3"
                };
                pf!(" (%s, %sprefetchable)", ts, if flg & PCI_BASE_ADDRESS_MEM_PREFETCH != 0 { "" } else { "non-" });
                if virt {
                    pf!(" [virtual]");
                } else if cmd & PCI_COMMAND_MEMORY == 0 {
                    pf!(" [disabled]");
                }
            }
            if ioflg & PCI_IORESOURCE_PCI_EA_BEI as u64 != 0 {
                pf!(" [enhanced]");
            }
            show_size(len);
            putchar(b'\n');
        }
    }

    fn show_rom(&self, d: usize, reg: i32) {
        let p = &self.devs[d];
        let rom = p.rom_base_addr;
        let len = if p.known_fields & PCI_FILL_SIZES != 0 { p.rom_size } else { 0 };
        let ioflg = if p.known_fields & PCI_FILL_IO_FLAGS != 0 { p.rom_flags } else { 0 };
        let mut flg: u64 = if reg >= 0 { self.get_conf_long(d, reg as u32) as u64 } else { ioflg_to_pciflg(ioflg) as u64 };
        let cmd = if reg >= 0 { self.get_conf_word(d, PCI_COMMAND) as u32 } else { PCI_COMMAND_MEMORY };
        let mut virt = false;
        if rom == 0 && flg == 0 && len == 0 {
            return;
        }
        if reg >= 0 && rom & PCI_ROM_ADDRESS_MASK != 0 && flg & PCI_ROM_ADDRESS_MASK == 0 && ioflg & PCI_IORESOURCE_PCI_EA_BEI as u64 == 0 {
            flg = rom;
            virt = true;
        }
        pf!("\tExpansion ROM at ");
        if rom & PCI_ROM_ADDRESS_MASK != 0 {
            pf!("%08llx", rom & PCI_ROM_ADDRESS_MASK);
        } else if flg & PCI_ROM_ADDRESS_MASK != 0 {
            pf!("<ignored>");
        } else {
            pf!("<unassigned>");
        }
        if virt {
            pf!(" [virtual]");
        }
        if flg & PCI_ROM_ADDRESS_ENABLE as u64 == 0 {
            pf!(" [disabled]");
        } else if !virt && cmd & PCI_COMMAND_MEMORY == 0 {
            pf!(" [disabled by cmd]");
        }
        if ioflg & PCI_IORESOURCE_PCI_EA_BEI as u64 != 0 {
            pf!(" [enhanced]");
        }
        show_size(len);
        putchar(b'\n');
    }

    fn show_htype0(&mut self, d: usize) {
        self.show_bases(d, 6, false);
        self.show_rom(d, PCI_ROM_ADDRESS as i32);
        self.show_caps(d, PCI_CAPABILITY_LIST);
    }

    fn show_htype1(&mut self, d: usize) {
        let p = &self.devs[d];
        let mut io_base = self.get_conf_byte(d, PCI_IO_BASE) as u32;
        let mut io_limit = self.get_conf_byte(d, PCI_IO_LIMIT) as u32;
        let mut io_type = io_base & PCI_IO_RANGE_TYPE_MASK;
        let mut mem_base = self.get_conf_word(d, PCI_MEMORY_BASE) as u32;
        let mut mem_limit = self.get_conf_word(d, PCI_MEMORY_LIMIT) as u32;
        let mem_type = mem_base & PCI_MEMORY_RANGE_TYPE_MASK;
        let pref_base = self.get_conf_word(d, PCI_PREF_MEMORY_BASE) as u32;
        let pref_limit = self.get_conf_word(d, PCI_PREF_MEMORY_LIMIT) as u32;
        let mut pref_type = pref_base & PCI_PREF_RANGE_TYPE_MASK;
        let sec_stat = self.get_conf_word(d, PCI_SEC_STATUS) as u32;
        let brc = self.get_conf_word(d, PCI_BRIDGE_CONTROL) as u32;
        let bb = p.known_fields & PCI_FILL_BRIDGE_BASES != 0;
        let io_disabled = bb && p.bridge_size[0] == 0;
        let mem_disabled = bb && p.bridge_size[1] == 0;
        let pref_disabled = bb && p.bridge_size[2] == 0;
        let (bba, bsz) = (p.bridge_base_addr, p.bridge_size);

        self.show_bases(d, 2, false);
        pf!(
            "\tBus: primary=%02x, secondary=%02x, subordinate=%02x, sec-latency=%d\n",
            self.get_conf_byte(d, PCI_PRIMARY_BUS),
            self.get_conf_byte(d, PCI_SECONDARY_BUS),
            self.get_conf_byte(d, PCI_SUBORDINATE_BUS),
            self.get_conf_byte(d, PCI_SEC_LATENCY_TIMER)
        );

        if bb && !io_disabled {
            io_base = (bba[0] & PCI_IO_RANGE_MASK as u64) as u32;
            io_limit = io_base.wrapping_add(bsz[0] as u32).wrapping_sub(1);
            io_type = (bba[0] & PCI_IO_RANGE_TYPE_MASK as u64) as u32;
            let bits = if io_type == PCI_IO_RANGE_TYPE_32 { 32 } else { 16 };
            self.show_range("\tI/O behind bridge", io_base as u64, io_limit as u64, bits, io_disabled);
        } else if io_type != (io_limit & PCI_IO_RANGE_TYPE_MASK) || (io_type != PCI_IO_RANGE_TYPE_16 && io_type != PCI_IO_RANGE_TYPE_32) {
            pf!("\t!!! Unknown I/O range types %x/%x\n", io_base, io_limit);
        } else {
            io_base = (io_base & PCI_IO_RANGE_MASK) << 8;
            io_limit = (io_limit & PCI_IO_RANGE_MASK) << 8;
            if io_type == PCI_IO_RANGE_TYPE_32 {
                io_base |= (self.get_conf_word(d, PCI_IO_BASE_UPPER16) as u32) << 16;
                io_limit |= (self.get_conf_word(d, PCI_IO_LIMIT_UPPER16) as u32) << 16;
            }
            if !(io_base == 0 && io_limit == 0 && io_disabled) {
                io_limit = io_limit.wrapping_add(0xfff);
                let bits = if io_type == PCI_IO_RANGE_TYPE_32 { 32 } else { 16 };
                self.show_range("\tI/O behind bridge", io_base as u64, io_limit as u64, bits, io_disabled);
            }
        }

        if bb && !mem_disabled {
            mem_base = (bba[1] & PCI_MEMORY_RANGE_MASK as u64) as u32;
            mem_limit = mem_base.wrapping_add(bsz[1] as u32).wrapping_sub(1);
            self.show_range("\tMemory behind bridge", mem_base as u64, mem_limit as u64, 32, mem_disabled);
        } else if mem_type != (mem_limit & PCI_MEMORY_RANGE_TYPE_MASK) || mem_type != 0 {
            pf!("\t!!! Unknown memory range types %x/%x\n", mem_base, mem_limit);
        } else {
            mem_base = (mem_base & PCI_MEMORY_RANGE_MASK) << 16;
            mem_limit = (mem_limit & PCI_MEMORY_RANGE_MASK) << 16;
            self.show_range("\tMemory behind bridge", mem_base as u64, mem_limit.wrapping_add(0xfffff) as u64, 32, mem_disabled);
        }

        if bb && !pref_disabled {
            let b64 = bba[2] & PCI_MEMORY_RANGE_MASK as u64;
            let l64 = b64.wrapping_add(bsz[2]).wrapping_sub(1);
            pref_type = (bba[2] & PCI_MEMORY_RANGE_TYPE_MASK as u64) as u32;
            let bits = if pref_type == PCI_PREF_RANGE_TYPE_64 { 64 } else { 32 };
            self.show_range("\tPrefetchable memory behind bridge", b64, l64, bits, pref_disabled);
        } else if pref_type != (pref_limit & PCI_PREF_RANGE_TYPE_MASK) || (pref_type != PCI_PREF_RANGE_TYPE_32 && pref_type != PCI_PREF_RANGE_TYPE_64) {
            pf!("\t!!! Unknown prefetchable memory range types %x/%x\n", pref_base, pref_limit);
        } else {
            let mut b64 = ((pref_base & PCI_PREF_RANGE_MASK) << 16) as u64;
            let mut l64 = ((pref_limit & PCI_PREF_RANGE_MASK) << 16) as u64;
            if pref_type == PCI_PREF_RANGE_TYPE_64 {
                b64 |= (self.get_conf_long(d, PCI_PREF_BASE_UPPER32) as u64) << 32;
                l64 |= (self.get_conf_long(d, PCI_PREF_LIMIT_UPPER32) as u64) << 32;
            }
            if !(b64 == 0 && l64 == 0 && pref_disabled) {
                l64 = l64.wrapping_add(0xfffff);
                let bits = if pref_type == PCI_PREF_RANGE_TYPE_64 { 64 } else { 32 };
                self.show_range("\tPrefetchable memory behind bridge", b64, l64, bits, pref_disabled);
            }
        }

        if self.verbose > 1 {
            pf!(
                "\tSecondary status: 66MHz%c FastB2B%c ParErr%c DEVSEL=%s >TAbort%c <TAbort%c <MAbort%c <SERR%c <PERR%c\n",
                flag(sec_stat, PCI_STATUS_66MHZ),
                flag(sec_stat, PCI_STATUS_FAST_BACK),
                flag(sec_stat, PCI_STATUS_PARITY),
                devsel(sec_stat),
                flag(sec_stat, PCI_STATUS_SIG_TARGET_ABORT),
                flag(sec_stat, PCI_STATUS_REC_TARGET_ABORT),
                flag(sec_stat, PCI_STATUS_REC_MASTER_ABORT),
                flag(sec_stat, PCI_STATUS_SIG_SYSTEM_ERROR),
                flag(sec_stat, PCI_STATUS_DETECTED_PARITY)
            );
        }
        self.show_rom(d, PCI_ROM_ADDRESS1 as i32);
        if self.verbose > 1 {
            pf!(
                "\tBridgeCtl: Parity%c SERR%c NoISA%c VGA%c VGA16%c MAbort%c >Reset%c FastB2B%c\n",
                flag(brc, PCI_BRIDGE_CTL_PARITY),
                flag(brc, PCI_BRIDGE_CTL_SERR),
                flag(brc, PCI_BRIDGE_CTL_NO_ISA),
                flag(brc, PCI_BRIDGE_CTL_VGA),
                flag(brc, PCI_BRIDGE_CTL_VGA_16BIT),
                flag(brc, PCI_BRIDGE_CTL_MASTER_ABORT),
                flag(brc, PCI_BRIDGE_CTL_BUS_RESET),
                flag(brc, PCI_BRIDGE_CTL_FAST_BACK)
            );
            pf!(
                "\t\tPriDiscTmr%c SecDiscTmr%c DiscTmrStat%c DiscTmrSERREn%c\n",
                flag(brc, PCI_BRIDGE_CTL_PRI_DISCARD_TIMER),
                flag(brc, PCI_BRIDGE_CTL_SEC_DISCARD_TIMER),
                flag(brc, PCI_BRIDGE_CTL_DISCARD_TIMER_STATUS),
                flag(brc, PCI_BRIDGE_CTL_DISCARD_TIMER_SERR_EN)
            );
        }
        self.show_caps(d, PCI_CAPABILITY_LIST);
    }

    fn show_htype2(&mut self, d: usize) {
        let cmd = self.get_conf_word(d, PCI_COMMAND) as u32;
        let brc = self.get_conf_word(d, PCI_CB_BRIDGE_CONTROL) as u32;
        let verb = self.verbose > 2;
        self.show_bases(d, 1, false);
        pf!(
            "\tBus: primary=%02x, secondary=%02x, subordinate=%02x, sec-latency=%d\n",
            self.get_conf_byte(d, PCI_CB_PRIMARY_BUS),
            self.get_conf_byte(d, PCI_CB_CARD_BUS),
            self.get_conf_byte(d, PCI_CB_SUBORDINATE_BUS),
            self.get_conf_byte(d, PCI_CB_LATENCY_TIMER)
        );
        for i in 0..2u32 {
            let p = 8 * i;
            let base = self.get_conf_long(d, PCI_CB_MEMORY_BASE_0 + p);
            let limit = self.get_conf_long(d, PCI_CB_MEMORY_LIMIT_0 + p).wrapping_add(0xfff);
            if base <= limit || verb {
                pf!(
                    "\tMemory window %d: %08x-%08x%s%s\n",
                    i,
                    base,
                    limit,
                    if cmd & PCI_COMMAND_MEMORY != 0 { "" } else { " [disabled]" },
                    if brc & (PCI_CB_BRIDGE_CTL_PREFETCH_MEM0 << i) != 0 { " (prefetchable)" } else { "" }
                );
            }
        }
        for i in 0..2u32 {
            let p = 8 * i;
            let mut base = self.get_conf_long(d, PCI_CB_IO_BASE_0 + p);
            let mut limit = self.get_conf_long(d, PCI_CB_IO_LIMIT_0 + p);
            if base & PCI_IO_RANGE_TYPE_32 == 0 {
                base &= 0xffff;
                limit &= 0xffff;
            }
            base &= PCI_CB_IO_RANGE_MASK;
            limit = (limit & PCI_CB_IO_RANGE_MASK).wrapping_add(3);
            if base <= limit || verb {
                pf!("\tI/O window %d: %08x-%08x%s\n", i, base, limit, if cmd & PCI_COMMAND_IO != 0 { "" } else { " [disabled]" });
            }
        }
        if self.get_conf_word(d, PCI_CB_SEC_STATUS) as u32 & PCI_STATUS_SIG_SYSTEM_ERROR != 0 {
            pf!("\tSecondary status: SERR\n");
        }
        if self.verbose > 1 {
            pf!(
                "\tBridgeCtl: Parity%c SERR%c ISA%c VGA%c MAbort%c >Reset%c 16bInt%c PostWrite%c\n",
                flag(brc, PCI_CB_BRIDGE_CTL_PARITY),
                flag(brc, PCI_CB_BRIDGE_CTL_SERR),
                flag(brc, PCI_CB_BRIDGE_CTL_ISA),
                flag(brc, PCI_CB_BRIDGE_CTL_VGA),
                flag(brc, PCI_CB_BRIDGE_CTL_MASTER_ABORT),
                flag(brc, PCI_CB_BRIDGE_CTL_CB_RESET),
                flag(brc, PCI_CB_BRIDGE_CTL_16BIT_INT),
                flag(brc, PCI_CB_BRIDGE_CTL_POST_WRITES)
            );
        }
        if self.devs[d].config_cached < 128 {
            pf!("\t<access denied to the rest>\n");
            return;
        }
        let exca = self.get_conf_word(d, PCI_CB_LEGACY_MODE_BASE);
        if exca != 0 {
            pf!("\t16-bit legacy interface ports at %04x\n", exca);
        }
        self.show_caps(d, PCI_CB_CAPABILITY_LIST);
    }

    fn show_htype_unknown(&mut self, d: usize) {
        if self.buscentric {
            return;
        }
        self.show_bases(d, 6, true);
        for i in 0..4 {
            let p = &self.devs[d];
            if p.bridge_base_addr[i] == 0 {
                continue;
            }
            let base = p.bridge_base_addr[i];
            let limit = base.wrapping_add(p.bridge_size[i]).wrapping_sub(1);
            let flags = p.bridge_flags[i];
            let (bits, s) = if flags & PCI_IORESOURCE_IO as u64 != 0 {
                (if flags & PCI_IORESOURCE_IO_16BIT_ADDR as u64 != 0 { 16 } else { 32 }, "\tI/O behind bridge")
            } else if flags & PCI_IORESOURCE_MEM as u64 != 0 {
                let b = if flags & PCI_IORESOURCE_MEM_64 as u64 != 0 { 64 } else { 32 };
                (b, if flags & PCI_IORESOURCE_PREFETCH as u64 != 0 { "\tPrefetchable memory behind bridge" } else { "\tMemory behind bridge" })
            } else {
                (0, "\tUnknown resource behind bridge")
            };
            self.show_range(s, base, limit, bits, false);
        }
        self.show_rom(d, -1);
    }

    fn show_verbose(&mut self, d: usize) {
        let class = self.devs[d].device_class as u32;
        let htype: u8 = if self.devs[d].l_no_config_access { 0xff } else { self.get_conf_byte(d, PCI_HEADER_TYPE) & 0x7f };
        let mut unknown = false;
        self.show_terse(d);
        self.fill_info(
            d,
            PCI_FILL_IRQ
                | PCI_FILL_BASES
                | PCI_FILL_ROM_BASE
                | PCI_FILL_SIZES
                | PCI_FILL_PHYS_SLOT
                | PCI_FILL_NUMA_NODE
                | PCI_FILL_DT_NODE
                | PCI_FILL_IOMMU_GROUP
                | PCI_FILL_BRIDGE_BASES
                | PCI_FILL_CLASS_EXT
                | PCI_FILL_SUBSYS
                | PCI_FILL_RCD_LNK,
        );
        let (bist, max_lat, min_gnt);
        match htype as u32 {
            PCI_HEADER_TYPE_NORMAL => {
                if class == PCI_CLASS_BRIDGE_PCI {
                    pf!("\t!!! Invalid class %04x for header type %02x\n", class, htype);
                }
                bist = self.get_conf_byte(d, PCI_BIST);
                max_lat = self.get_conf_byte(d, PCI_MAX_LAT);
                min_gnt = self.get_conf_byte(d, PCI_MIN_GNT);
            }
            PCI_HEADER_TYPE_BRIDGE | PCI_HEADER_TYPE_CARDBUS => {
                if class >> 8 != PCI_BASE_CLASS_BRIDGE {
                    pf!("\t!!! Invalid class %04x for header type %02x\n", class, htype);
                }
                bist = self.get_conf_byte(d, PCI_BIST);
                min_gnt = 0;
                max_lat = 0;
            }
            _ => {
                if !self.devs[d].l_no_config_access {
                    pf!("\t!!! Unknown header type %02x\n", htype);
                }
                bist = 0;
                min_gnt = 0;
                max_lat = 0;
                unknown = true;
            }
        }
        if let Some(s) = &self.devs[d].phy_slot {
            pf!("\tPhysical Slot: %s\n", s);
        }
        if let Some(s) = self.devs[d].get_prop(PCI_FILL_DT_NODE) {
            pf!("\tDevice tree node: %s\n", s);
        }
        if !unknown && self.verbose > 1 {
            let cmd = self.get_conf_word(d, PCI_COMMAND) as u32;
            let status = self.get_conf_word(d, PCI_STATUS) as u32;
            pf!(
                "\tControl: I/O%c Mem%c BusMaster%c SpecCycle%c MemWINV%c VGASnoop%c ParErr%c Stepping%c SERR%c FastB2B%c DisINTx%c\n",
                flag(cmd, PCI_COMMAND_IO),
                flag(cmd, PCI_COMMAND_MEMORY),
                flag(cmd, PCI_COMMAND_MASTER),
                flag(cmd, PCI_COMMAND_SPECIAL),
                flag(cmd, PCI_COMMAND_INVALIDATE),
                flag(cmd, PCI_COMMAND_VGA_PALETTE),
                flag(cmd, PCI_COMMAND_PARITY),
                flag(cmd, PCI_COMMAND_WAIT),
                flag(cmd, PCI_COMMAND_SERR),
                flag(cmd, PCI_COMMAND_FAST_BACK),
                flag(cmd, PCI_COMMAND_DISABLE_INTx)
            );
            pf!(
                "\tStatus: Cap%c 66MHz%c UDF%c FastB2B%c ParErr%c DEVSEL=%s >TAbort%c <TAbort%c <MAbort%c >SERR%c <PERR%c INTx%c\n",
                flag(status, PCI_STATUS_CAP_LIST),
                flag(status, PCI_STATUS_66MHZ),
                flag(status, PCI_STATUS_UDF),
                flag(status, PCI_STATUS_FAST_BACK),
                flag(status, PCI_STATUS_PARITY),
                devsel(status),
                flag(status, PCI_STATUS_SIG_TARGET_ABORT),
                flag(status, PCI_STATUS_REC_TARGET_ABORT),
                flag(status, PCI_STATUS_REC_MASTER_ABORT),
                flag(status, PCI_STATUS_SIG_SYSTEM_ERROR),
                flag(status, PCI_STATUS_DETECTED_PARITY),
                flag(status, PCI_STATUS_INTx)
            );
            if cmd & PCI_COMMAND_MASTER != 0 {
                let latency = self.get_conf_byte(d, PCI_LATENCY_TIMER);
                let cache_line = self.get_conf_byte(d, PCI_CACHE_LINE_SIZE);
                pf!("\tLatency: %d", latency);
                if min_gnt != 0 || max_lat != 0 {
                    pf!(" (");
                    if min_gnt != 0 {
                        pf!("%dns min", min_gnt as i32 * 250);
                    }
                    if min_gnt != 0 && max_lat != 0 {
                        pf!(", ");
                    }
                    if max_lat != 0 {
                        pf!("%dns max", max_lat as i32 * 250);
                    }
                    putchar(b')');
                }
                if cache_line != 0 {
                    pf!(", Cache Line Size: %d bytes", cache_line as i32 * 4);
                }
                putchar(b'\n');
            }
        }
        if self.verbose > 1 {
            let int_pin = if unknown { 0 } else { self.get_conf_byte(d, PCI_INTERRUPT_PIN) };
            let p = &self.devs[d];
            if int_pin != 0 || p.irq != 0 {
                let c = if int_pin != 0 { (b'A' as i32 + int_pin as i32 - 1) as u8 as char } else { '?' };
                pf!("\tInterrupt: pin %c routed to IRQ %d\n", c, p.irq);
            }
            if p.numa_node != -1 {
                pf!("\tNUMA node: %d\n", p.numa_node);
            }
            if let Some(g) = p.get_prop(PCI_FILL_IOMMU_GROUP) {
                pf!("\tIOMMU group: %s\n", g);
            }
        }
        if !unknown && self.verbose <= 1 {
            let cmd = self.get_conf_word(d, PCI_COMMAND) as u32;
            let status = self.get_conf_word(d, PCI_STATUS) as u32;
            let latency = self.get_conf_byte(d, PCI_LATENCY_TIMER);
            pf!("\tFlags: ");
            if cmd & PCI_COMMAND_MASTER != 0 {
                pf!("bus master, ");
            }
            if cmd & PCI_COMMAND_VGA_PALETTE != 0 {
                pf!("VGA palette snoop, ");
            }
            if cmd & PCI_COMMAND_WAIT != 0 {
                pf!("stepping, ");
            }
            if cmd & PCI_COMMAND_FAST_BACK != 0 {
                pf!("fast Back2Back, ");
            }
            if status & PCI_STATUS_66MHZ != 0 {
                pf!("66MHz, ");
            }
            if status & PCI_STATUS_UDF != 0 {
                pf!("user-definable features, ");
            }
            pf!("%s devsel", devsel(status));
            if cmd & PCI_COMMAND_MASTER != 0 {
                pf!(", latency %d", latency);
            }
            let p = &self.devs[d];
            if p.irq != 0 {
                pf!(", IRQ %d", p.irq);
            }
            if p.numa_node != -1 {
                pf!(", NUMA node %d", p.numa_node);
            }
            if let Some(g) = p.get_prop(PCI_FILL_IOMMU_GROUP) {
                pf!(", IOMMU group %s", g);
            }
            putchar(b'\n');
        }
        if bist as u32 & PCI_BIST_CAPABLE != 0 {
            if bist as u32 & PCI_BIST_START != 0 {
                pf!("\tBIST is running\n");
            } else {
                pf!("\tBIST result: %02x\n", bist as u32 & PCI_BIST_CODE_MASK);
            }
        }
        match htype as u32 {
            PCI_HEADER_TYPE_NORMAL => self.show_htype0(d),
            PCI_HEADER_TYPE_BRIDGE => self.show_htype1(d),
            PCI_HEADER_TYPE_CARDBUS => self.show_htype2(d),
            _ => self.show_htype_unknown(d),
        }
    }

    fn show_hex_dump(&mut self, d: usize) {
        if self.devs[d].l_no_config_access {
            pf!("WARNING: Cannot show hex-dump of the config space\n");
            return;
        }
        let mut cnt = self.devs[d].config_cached;
        if self.opt_hex >= 3 && self.config_fetch(d, cnt, 256 - cnt) {
            cnt = 256;
            if self.opt_hex >= 4 && self.config_fetch(d, 256, 4096 - 256) {
                cnt = 4096;
            }
        }
        let mut s = String::with_capacity(cnt as usize * 3 + cnt as usize / 4);
        for i in 0..cnt {
            if i & 15 == 0 {
                s.push_str(&sf!("%02x:", i));
            }
            s.push_str(&sf!(" %02x", self.get_conf_byte(d, i)));
            if i & 15 == 15 {
                s.push('\n');
            }
        }
        fmt::puts(&s);
    }

    fn show_machine(&mut self, d: usize) {
        let p = &self.devs[d];
        let (cls, ven, dev, sv, sd) = (p.device_class as u32, p.vendor_id as u32, p.device_id as u32, p.subsys_vendor_id as u32, p.subsys_id as u32);
        if self.verbose != 0 {
            self.fill_info(d, PCI_FILL_PHYS_SLOT | PCI_FILL_NUMA_NODE | PCI_FILL_DT_NODE | PCI_FILL_IOMMU_GROUP);
            pf!(if self.opt_machine >= 2 { "Slot:\t" } else { "Device:\t" });
            self.show_slot_name(d);
            putchar(b'\n');
            let c = self.lookup_name(256, PCI_LOOKUP_CLASS, Q::Class(cls)).unwrap();
            pf!("Class:\t%s\n", &c);
            let v = self.lookup_name(256, PCI_LOOKUP_VENDOR, Q::Vendor(ven)).unwrap();
            pf!("Vendor:\t%s\n", &v);
            let dv = self.lookup_name(256, PCI_LOOKUP_DEVICE, Q::Device(ven, dev)).unwrap();
            pf!("Device:\t%s\n", &dv);
            let p = &self.devs[d];
            if p.known_fields & PCI_FILL_SUBSYS != 0 && sv != 0 && sv != 0xffff {
                let a = self.lookup_name(256, PCI_LOOKUP_SUBSYSTEM | PCI_LOOKUP_VENDOR, Q::SubVendor(sv)).unwrap();
                pf!("SVendor:\t%s\n", &a);
                let b = self.lookup_name(256, PCI_LOOKUP_SUBSYSTEM | PCI_LOOKUP_DEVICE, Q::SubDevice(ven, dev, sv, sd)).unwrap();
                pf!("SDevice:\t%s\n", &b);
            }
            let p = &self.devs[d];
            if let Some(s) = &p.phy_slot {
                pf!("PhySlot:\t%s\n", s);
            }
            if p.known_fields & PCI_FILL_CLASS_EXT != 0 && p.rev_id != 0 {
                pf!("Rev:\t%02x\n", p.rev_id);
            }
            if p.known_fields & PCI_FILL_CLASS_EXT != 0 {
                pf!("ProgIf:\t%02x\n", p.prog_if);
            }
            if self.opt_kernel != 0 {
                self.show_kernel_machine(d);
            }
            let p = &self.devs[d];
            if p.numa_node != -1 {
                pf!("NUMANode:\t%d\n", p.numa_node);
            }
            if let Some(s) = p.get_prop(PCI_FILL_DT_NODE) {
                pf!("DTNode:\t%s\n", s);
            }
            if let Some(s) = p.get_prop(PCI_FILL_IOMMU_GROUP) {
                pf!("IOMMUGroup:\t%s\n", s);
            }
        } else {
            self.show_slot_name(d);
            let c = self.lookup_name(256, PCI_LOOKUP_CLASS, Q::Class(cls)).unwrap();
            print_shell_escaped(&c);
            let v = self.lookup_name(256, PCI_LOOKUP_VENDOR, Q::Vendor(ven)).unwrap();
            print_shell_escaped(&v);
            let dv = self.lookup_name(256, PCI_LOOKUP_DEVICE, Q::Device(ven, dev)).unwrap();
            print_shell_escaped(&dv);
            let p = &self.devs[d];
            if p.known_fields & PCI_FILL_CLASS_EXT != 0 && p.rev_id != 0 {
                pf!(" -r%02x", p.rev_id);
            }
            if p.known_fields & PCI_FILL_CLASS_EXT != 0 {
                pf!(" -p%02x", p.prog_if);
            }
            if p.known_fields & PCI_FILL_SUBSYS != 0 && sv != 0 && sv != 0xffff {
                let a = self.lookup_name(256, PCI_LOOKUP_SUBSYSTEM | PCI_LOOKUP_VENDOR, Q::SubVendor(sv)).unwrap();
                print_shell_escaped(&a);
                let b = self.lookup_name(256, PCI_LOOKUP_SUBSYSTEM | PCI_LOOKUP_DEVICE, Q::SubDevice(ven, dev, sv, sd)).unwrap();
                print_shell_escaped(&b);
            } else {
                pf!(" \"\" \"\"");
            }
            putchar(b'\n');
        }
    }

    pub fn show_device(&mut self, d: usize) {
        if self.opt_machine != 0 {
            self.show_machine(d);
        } else {
            if self.verbose != 0 {
                self.show_verbose(d);
            } else {
                self.show_terse(d);
            }
            if self.opt_kernel != 0 || self.verbose != 0 {
                self.show_kernel(d);
            }
        }
        if self.opt_hex != 0 {
            self.show_hex_dump(d);
        }
        if self.verbose != 0 || self.opt_hex != 0 {
            putchar(b'\n');
        }
    }

    fn show(&mut self) {
        let list = self.first.clone();
        let f = self.filter;
        for d in list {
            if self.filter_match(&f, d) {
                self.show_device(d);
            }
        }
    }
}

pub fn devsel(s: u32) -> &'static str {
    match s & PCI_STATUS_DEVSEL_MASK {
        PCI_STATUS_DEVSEL_SLOW => "slow",
        PCI_STATUS_DEVSEL_MEDIUM => "medium",
        PCI_STATUS_DEVSEL_FAST => "fast",
        _ => "??",
    }
}

fn print_shell_escaped(c: &str) {
    let mut s = String::with_capacity(c.len() + 4);
    s.push_str(" \"");
    for ch in c.chars() {
        if ch == '"' || ch == '\\' {
            s.push('\\');
        }
        s.push(ch);
    }
    s.push('"');
    fmt::puts(&s);
}

const HELP: &str = "Usage: lspci [<switches>]\n\
\n\
Basic display modes:\n\
-mm\t\tProduce machine-readable output (single -m for an obsolete format)\n\
-t\t\tShow bus tree\n\
\n\
Display options:\n\
-v\t\tBe verbose (-vv or -vvv for higher verbosity)\n\
-k\t\tShow kernel drivers handling each device\n\
-x\t\tShow hex-dump of the standard part of the config space\n\
-xxx\t\tShow hex-dump of the whole config space (dangerous; root only)\n\
-xxxx\t\tShow hex-dump of the 4096-byte extended config space (root only)\n\
-b\t\tBus-centric view (addresses and IRQ's as seen by the bus)\n\
-D\t\tAlways show domain numbers\n\
-P\t\tDisplay bridge path in addition to bus and device number\n\
-PP\t\tDisplay bus path in addition to bus and device number\n\
\n\
Resolving of device ID's to names:\n\
-n\t\tShow numeric ID's\n\
-nn\t\tShow both textual and numeric ID's (names & numbers)\n\
\n\
Selection of devices:\n\
-s [[[[<domain>]:]<bus>]:][<slot>][.[<func>]]\tShow only devices in selected slots\n\
-d [<vendor>]:[<device>][:<class>]\t\tShow only devices with specified ID's\n\
\n\
Other options:\n\
-i <file>\tUse specified ID database instead of %s\n\
-p <file>\tLook up kernel modules in a given file instead of default modules.pcimap\n\
-M\t\tEnable `bus mapping' mode (dangerous; root only)\n\
\n\
PCI access options:\n\
-A <method>\tUse the specified PCI access method (see `-A help' for a list)\n\
-O <par>=<val>\tSet PCI access parameter (see `-O help' for a list)\n\
-G\t\tEnable PCI access debugging\n\
-F <file>\tRead PCI configuration dump from a given file\n";

const OPTIONS: &str = "nvbxs:d:tPi:mgp:qkMDQA:GO:F:";

/// getopt do glibc (com permutação dos argumentos)
struct Getopt {
    args: Vec<String>,
    optind: usize,
    nextchar: usize,
    first_nonopt: usize,
    last_nonopt: usize,
    posix: bool,
}

impl Getopt {
    fn exchange(&mut self) {
        let (bottom, middle, top) = (self.first_nonopt, self.last_nonopt, self.optind);
        self.args[bottom..top].rotate_left(middle - bottom);
        self.first_nonopt += self.optind - self.last_nonopt;
        self.last_nonopt = self.optind;
    }

    fn next(&mut self) -> Option<(char, Option<String>)> {
        let argc = self.args.len();
        if self.nextchar == 0 {
            if self.last_nonopt > self.optind {
                self.last_nonopt = self.optind;
            }
            if self.first_nonopt > self.optind {
                self.first_nonopt = self.optind;
            }
            if !self.posix {
                if self.first_nonopt != self.last_nonopt && self.last_nonopt != self.optind {
                    self.exchange();
                } else if self.last_nonopt != self.optind {
                    self.first_nonopt = self.optind;
                }
                while self.optind < argc && !is_opt(&self.args[self.optind]) {
                    self.optind += 1;
                }
                self.last_nonopt = self.optind;
            }
            if self.optind != argc && self.args[self.optind] == "--" {
                self.optind += 1;
                if self.first_nonopt != self.last_nonopt && self.last_nonopt != self.optind {
                    self.exchange();
                } else if self.first_nonopt == self.last_nonopt {
                    self.first_nonopt = self.optind;
                }
                self.last_nonopt = argc;
                self.optind = argc;
            }
            if self.optind == argc {
                if self.first_nonopt != self.last_nonopt {
                    self.optind = self.first_nonopt;
                }
                return None;
            }
            if !is_opt(&self.args[self.optind]) {
                return None; // modo POSIX
            }
            self.nextchar = 1;
        }
        let arg = self.args[self.optind].clone();
        let b = arg.as_bytes();
        let c = b[self.nextchar];
        self.nextchar += 1;
        let at_end = self.nextchar >= b.len();
        if at_end {
            self.optind += 1;
            self.nextchar = 0;
        }
        let prog = self.args[0].clone();
        let ch = c as char;
        let pos = OPTIONS.bytes().position(|o| o == c);
        if pos.is_none() || c == b':' {
            epf!("%s: invalid option -- '%c'\n", &prog, ch);
            return Some(('?', None));
        }
        let pos = pos.unwrap();
        if OPTIONS.as_bytes().get(pos + 1) == Some(&b':') {
            if !at_end {
                let v = String::from_utf8_lossy(&b[self.nextchar..]).into_owned();
                self.optind += 1;
                self.nextchar = 0;
                return Some((ch, Some(v)));
            }
            if self.optind == argc {
                epf!("%s: option requires an argument -- '%c'\n", &prog, ch);
                return Some(('?', None));
            }
            let v = self.args[self.optind].clone();
            self.optind += 1;
            return Some((ch, Some(v)));
        }
        Some((ch, None))
    }
}

fn is_opt(s: &str) -> bool {
    s.len() > 1 && s.starts_with('-')
}

fn usage(l: &L) -> ! {
    epf!(HELP, &l.id_file_name);
    fmt::flush();
    std::process::exit(1)
}

fn main() {
    let args: Vec<String> = std::env::args_os().map(|a| a.to_string_lossy().into_owned()).collect();
    if args.len() == 2 && args[1] == "--version" {
        pf!("lspci version %s\n", PCIUTILS_VERSION);
        fmt::flush();
        return;
    }
    let mut l = L::new();
    let mut g = Getopt { args, optind: 1, nextchar: 0, first_nonopt: 1, last_nonopt: 1, posix: std::env::var_os("POSIXLY_CORRECT").is_some() };
    while let Some((c, arg)) = g.next() {
        let arg = arg.unwrap_or_default();
        match c {
            'n' => l.numeric_ids += 1,
            'v' => l.verbose += 1,
            'b' => l.buscentric = true,
            's' => {
                let mut f = l.filter;
                if let Some(m) = filter_parse_slot(&mut f, &arg) {
                    die!("-s: %s", m);
                }
                l.filter = f;
                l.opt_filter = true;
            }
            'd' => {
                let mut f = l.filter;
                if let Some(m) = filter_parse_id(&mut f, &arg) {
                    die!("-d: %s", m);
                }
                l.filter = f;
                l.opt_filter = true;
            }
            'x' => l.opt_hex += 1,
            'P' => {
                l.opt_path += 1;
                l.need_topology = true;
            }
            't' => {
                l.opt_tree += 1;
                l.need_topology = true;
            }
            'i' => l.id_file_name = arg,
            'm' => l.opt_machine += 1,
            'p' => l.opt_pcimap = Some(arg),
            'k' => l.opt_kernel += 1,
            'M' => l.opt_map_mode += 1,
            'D' => l.opt_domains = 2,
            'q' | 'Q' => die!("DNS queries are not available in this version"),
            'F' => {
                l.set_param("dump.name", &arg);
                l.method = PCI_ACCESS_DUMP;
            }
            'A' => {
                if arg == "help" {
                    pf!("Known PCI access methods:\n\n");
                    let mut i = 0;
                    while let Some(n) = L::get_method_name(i) {
                        if !n.is_empty() {
                            pf!("%s\n", n);
                        }
                        i += 1;
                    }
                    fmt::flush();
                    std::process::exit(0);
                }
                match L::lookup_method(&arg) {
                    Some(m) => l.method = m,
                    None => die!("No such PCI access method: %s (see `-A help' for a list)", &arg),
                }
            }
            'G' => l.debugging += 1,
            'O' => {
                if arg == "help" {
                    pf!("Known PCI access parameters:\n\n");
                    for p in &l.params {
                        pf!("%-20s %s (%s)\n", p.name, p.help, &p.value);
                    }
                    fmt::flush();
                    std::process::exit(0);
                }
                let Some(eq) = arg.find('=') else { die!("Invalid PCI access parameter syntax: %s", &arg) };
                let (k, v) = (&arg[..eq], &arg[eq + 1..]);
                if !l.set_param(k, v) {
                    die!("Unrecognized PCI access parameter: %s (see `-O help' for a list)", k);
                }
            }
            _ => usage(&l),
        }
    }
    if g.optind < g.args.len() {
        usage(&l);
    }
    l.init();
    if l.opt_map_mode != 0 {
        if l.need_topology {
            die!("Bus mapping mode does not recognize bus topology");
        }
        l.map_the_bus();
    } else {
        l.scan_devices();
        l.sort_them();
        if l.need_topology {
            l.grow_tree();
        }
        if l.opt_tree != 0 {
            let f = if l.opt_filter { Some(l.filter) } else { None };
            l.show_forest(f);
        } else {
            l.show();
        }
    }
    fmt::flush();
    std::process::exit(if l.seen_errors { 2 } else { 0 });
}

impl L {
    /// get_conf_* alargados pra u32 (usados pelo código das capabilities)
    #[inline]
    pub fn b(&self, d: usize, pos: u32) -> u32 {
        self.get_conf_byte(d, pos) as u32
    }
    #[inline]
    pub fn w(&self, d: usize, pos: u32) -> u32 {
        self.get_conf_word(d, pos) as u32
    }
    #[inline]
    pub fn l(&self, d: usize, pos: u32) -> u32 {
        self.get_conf_long(d, pos)
    }
}
