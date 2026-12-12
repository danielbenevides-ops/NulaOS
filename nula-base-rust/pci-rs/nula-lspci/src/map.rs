//! -M: modo de mapeamento de barramentos (ls-map.c)

use crate::fmt::putchar;
use crate::header::*;
use crate::pci::*;

#[derive(Clone, Copy, Default)]
struct BusBridge {
    this: u8,
    dev: u8,
    func: u8,
    first: u8,
    last: u8,
    bug: u8,
}

#[derive(Clone, Default)]
struct BusInfo {
    exists: bool,
    guestbook: bool,
    bridges: Vec<BusBridge>, // na ordem da lista do C (inseridos na frente)
    via: Option<(usize, usize)>,
}

impl L {
    fn map_bridge(&self, bi: &mut BusInfo, d: usize, np: u32, ns: u32, nl: u32) {
        let p = &self.devs[d];
        let mut b = BusBridge { this: self.get_conf_byte(d, np), dev: p.dev, func: p.func, first: self.get_conf_byte(d, ns), last: self.get_conf_byte(d, nl), bug: 0 };
        pf!("## %02x:%02x.%d is a bridge from %02x to %02x-%02x\n", p.bus, p.dev, p.func, b.this, b.first, b.last);
        if b.this != p.bus {
            pf!("!!! Bridge points to invalid primary bus.\n");
        }
        if b.first > b.last {
            pf!("!!! Bridge points to invalid bus range.\n");
            b.last = b.first;
        }
        bi.bridges.insert(0, b);
    }

    fn do_map_bus(&mut self, info: &mut [BusInfo], bus: i32) {
        let domain = if self.filter.domain >= 0 { self.filter.domain } else { 0 };
        let verbose = self.debugging;
        if verbose != 0 {
            pf!("Mapping bus %04x:%02x\n", domain, bus);
        }
        for dev in 0..32 {
            if !(self.filter.slot < 0 || self.filter.slot == dev) {
                continue;
            }
            let mut func_limit = 1;
            let mut func = 0;
            while func < func_limit {
                if self.filter.func < 0 || self.filter.func == func {
                    let p = self.get_dev(domain, bus as u8, dev as u8, func as u8);
                    let vendor = self.read_word(p, PCI_VENDOR_ID);
                    if vendor != 0 && vendor != 0xffff {
                        if func == 0 && self.read_byte(p, PCI_HEADER_TYPE) & 0x80 != 0 {
                            func_limit = 8;
                        }
                        if verbose != 0 {
                            pf!("Discovered device %04x:%02x:%02x.%d\n", domain, bus, dev, func);
                        }
                        info[bus as usize].exists = true;
                        if self.scan_device(p) {
                            self.show_device(p);
                            match (self.get_conf_byte(p, PCI_HEADER_TYPE) & 0x7f) as u32 {
                                PCI_HEADER_TYPE_BRIDGE => self.map_bridge(&mut info[bus as usize], p, PCI_PRIMARY_BUS, PCI_SECONDARY_BUS, PCI_SUBORDINATE_BUS),
                                PCI_HEADER_TYPE_CARDBUS => self.map_bridge(&mut info[bus as usize], p, PCI_CB_PRIMARY_BUS, PCI_CB_CARD_BUS, PCI_CB_SUBORDINATE_BUS),
                                _ => {}
                            }
                        } else if verbose != 0 {
                            pf!("But it was filtered out.\n");
                        }
                    }
                    self.free_dev(p);
                }
                func += 1;
            }
        }
    }

    pub fn map_the_bus(&mut self) {
        if matches!(self.method, PCI_ACCESS_PROC_BUS_PCI | PCI_ACCESS_SYS_BUS_PCI | PCI_ACCESS_DUMP) {
            pf!("WARNING: Bus mapping can be reliable only with direct hardware access enabled.\n\n");
        }
        let mut info = vec![BusInfo::default(); 256];
        if self.filter.bus >= 0 {
            let b = self.filter.bus;
            self.do_map_bus(&mut info, b);
        } else {
            for bus in 0..256 {
                self.do_map_bus(&mut info, bus);
            }
        }
        // map_bridges
        pf!("\nSummary of buses:\n\n");
        for i in 0..256 {
            if info[i].exists && !info[i].guestbook {
                do_map_bridges(&mut info, i, 0, 255);
            }
        }
        for i in 0..256 {
            let bi = &info[i];
            if bi.exists {
                pf!("%02x: ", i as i32);
                if let Some((bus, k)) = bi.via {
                    let b = &info[bus].bridges[k];
                    pf!("Entered via %02x:%02x.%d\n", b.this, b.dev, b.func);
                } else if i == 0 {
                    pf!("Primary host bus\n");
                } else {
                    pf!("Secondary host bus (?)\n");
                }
            }
            for b in &info[i].bridges {
                pf!("\t%02x.%d Bridge to %02x-%02x", b.dev, b.func, b.first, b.last);
                match b.bug {
                    1 => pf!(" <overlap bug>"),
                    2 => pf!(" <crossing bug>"),
                    _ => {}
                }
                putchar(b'\n');
            }
        }
    }
}

fn do_map_bridges(info: &mut [BusInfo], bus: usize, min: u8, max: u8) {
    info[bus].guestbook = true;
    for k in 0..info[bus].bridges.len() {
        let b = info[bus].bridges[k];
        if info[b.first as usize].guestbook {
            info[bus].bridges[k].bug = 1;
        } else if b.first < min || b.last > max {
            info[bus].bridges[k].bug = 2;
        } else {
            info[b.first as usize].via = Some((bus, k));
            do_map_bridges(info, b.first as usize, b.first, b.last);
        }
    }
}
