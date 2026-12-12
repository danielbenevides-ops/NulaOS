//! -t: árvore de barramentos (ls-tree.c)

use crate::header::*;
use crate::names::*;
use crate::pci::*;

const LINE_BUF_SIZE: usize = 1024;

impl L {
    fn new_bridge(&mut self, domain: u32, primary: u32, secondary: u32, subordinate: u32, br_dev: Option<usize>) -> usize {
        self.bridges.push(Bridge { chain: None, next: None, prev: None, child: None, first_bus: None, last_bus: None, domain, primary, secondary, subordinate, br_dev });
        self.bridges.len() - 1
    }

    fn find_bus(&self, b: usize, domain: u32, n: u32) -> Option<usize> {
        let mut bus = self.bridges[b].first_bus;
        while let Some(x) = bus {
            if self.buses[x].domain == domain && self.buses[x].number == n {
                break;
            }
            bus = self.buses[x].sibling;
        }
        bus
    }

    fn find_device(&self, dd: Option<usize>) -> Option<usize> {
        let dd = dd?;
        if self.first.contains(&dd) {
            Some(dd)
        } else {
            None
        }
    }

    fn new_bus(&mut self, b: usize, domain: u32, n: u32) -> usize {
        self.buses.push(Bus { domain, number: n, sibling: None, parent_bridge: Some(b), first_dev: None, last_dev: None });
        let bus = self.buses.len() - 1;
        if let Some(lb) = self.bridges[b].last_bus {
            self.buses[lb].sibling = Some(bus);
        }
        self.bridges[b].last_bus = Some(bus);
        if self.bridges[b].first_bus.is_none() {
            self.bridges[b].first_bus = Some(bus);
        }
        bus
    }

    fn insert_dev(&mut self, d: usize, mut b: usize) {
        let mut parent = None;
        if self.devs[d].known_fields & PCI_FILL_PARENT != 0 {
            parent = self.find_device(self.devs[d].parent);
        }
        let (dom, busn) = (self.devs[d].domain as u32, self.devs[d].bus as u32);
        let mut bus = None;
        if let Some(pb) = parent.and_then(|p| self.devs[p].bridge) {
            bus = self.bridges[pb].first_bus;
            if bus.is_none() {
                bus = Some(self.new_bus(pb, dom, busn));
            }
        }
        if bus.is_none() && b == 0 {
            let mut c = self.bridges[0].child;
            while let Some(x) = c {
                if self.bridges[x].domain == dom {
                    break;
                }
                c = self.bridges[x].prev;
            }
            b = c.unwrap_or(0);
        }
        if bus.is_none() {
            bus = self.find_bus(b, dom, busn);
            if bus.is_none() {
                let mut c = self.bridges[b].child;
                while let Some(x) = c {
                    let br = &self.bridges[x];
                    if br.domain == dom && br.secondary <= busn && busn <= br.subordinate {
                        self.insert_dev(d, x);
                        return;
                    }
                    c = br.prev;
                }
                bus = Some(self.new_bus(b, dom, busn));
            }
        }
        let bus = bus.unwrap();
        match self.buses[bus].last_dev {
            Some(ld) => self.devs[ld].bus_next = Some(d),
            None => self.buses[bus].first_dev = Some(d),
        }
        self.buses[bus].last_dev = Some(d);
        self.devs[d].bus_next = None;
        self.devs[d].parent_bus = Some(bus);
    }

    pub fn grow_tree(&mut self) {
        self.bridges.clear();
        self.buses.clear();
        self.new_bridge(!0, !0, !0, !0, None); // host_bridge
        let mut chain: Vec<usize> = Vec::new();
        let first = self.first.clone();
        for &d in &first {
            let dom = self.devs[d].domain as u32;
            if chain.iter().any(|&b| self.bridges[b].domain == dom) {
                continue;
            }
            let b = self.new_bridge(dom, !0, 0, !0, None);
            chain.push(b);
            self.debug(&sf!("Tree: domain %04x\n", dom));
        }
        for &d in &first {
            let class = self.devs[d].device_class as u32;
            let ht: u8 = if self.devs[d].l_no_config_access { 0xff } else { self.get_conf_byte(d, PCI_HEADER_TYPE) & 0x7f };
            if class >> 8 == PCI_BASE_CLASS_BRIDGE && (ht as u32 == PCI_HEADER_TYPE_BRIDGE || ht as u32 == PCI_HEADER_TYPE_CARDBUS) {
                let (sec, sub) = if ht as u32 == PCI_HEADER_TYPE_BRIDGE {
                    (self.get_conf_byte(d, PCI_SECONDARY_BUS), self.get_conf_byte(d, PCI_SUBORDINATE_BUS))
                } else {
                    (self.get_conf_byte(d, PCI_CB_CARD_BUS), self.get_conf_byte(d, PCI_CB_SUBORDINATE_BUS))
                };
                let dd = &self.devs[d];
                let b = self.new_bridge(dd.domain as u32, dd.bus as u32, sec as u32, sub as u32, Some(d));
                chain.push(b);
                self.devs[d].bridge = Some(b);
                let dd = &self.devs[d];
                self.debug(&sf!("Tree: bridge %04x:%02x:%02x.%d: %02x -> %02x-%02x\n", dd.domain, dd.bus, dd.dev, dd.func, b_primary(dd.bus), sec, sub));
            }
        }
        for &d in &first {
            let mut parent = None;
            if self.devs[d].known_fields & PCI_FILL_PARENT != 0 {
                parent = self.find_device(self.devs[d].parent);
            }
            let Some(p) = parent else { continue };
            if self.devs[p].bridge.is_some() {
                continue;
            }
            let (pd, pb) = (self.devs[p].domain as u32, self.devs[p].bus as u32);
            let sec = self.devs[d].bus as u32;
            let b = self.new_bridge(pd, pb, sec, sec, Some(p));
            chain.push(b);
            self.devs[p].bridge = Some(b);
            let pp = &self.devs[p];
            self.debug(&sf!("Tree: bridge %04x:%02x:%02x.%d\n", pd, pp.bus, pp.dev, pp.func));
        }
        // encadeia: host_bridge.chain -> ...
        self.bridges[0].chain = chain.first().copied();
        for w in chain.windows(2) {
            self.bridges[w[0]].chain = Some(w[1]);
        }
        let all: Vec<usize> = std::iter::once(0).chain(chain.iter().copied()).collect();
        for &b in &chain {
            let mut best = None;
            if let Some(bd) = self.bridges[b].br_dev {
                if self.devs[bd].known_fields & PCI_FILL_PARENT != 0 {
                    if let Some(p) = self.find_device(self.devs[bd].parent) {
                        best = self.devs[p].bridge;
                    }
                }
            }
            if best.is_none() {
                for &c in &all {
                    let (bb, cc) = (&self.bridges[b], &self.bridges[c]);
                    if c != b
                        && (c == 0 || bb.domain == cc.domain)
                        && bb.primary >= cc.secondary
                        && bb.primary <= cc.subordinate
                        && (best.is_none() || best == Some(0) || {
                            let be = &self.bridges[best.unwrap()];
                            be.subordinate.wrapping_sub(be.primary) > cc.subordinate.wrapping_sub(cc.primary)
                        })
                    {
                        best = Some(c);
                    }
                }
            }
            if let Some(be) = best {
                self.bridges[b].prev = self.bridges[be].child;
                self.bridges[be].child = Some(b);
            }
        }
        for &b in &chain {
            let (dom, sec) = (self.bridges[b].domain, self.bridges[b].secondary);
            if self.bridges[b].br_dev.is_some() && self.find_bus(b, dom, sec).is_none() {
                self.new_bus(b, dom, sec);
            }
        }
        for &d in &first {
            self.insert_dev(d, 0);
        }
    }

    fn chain_list(&self) -> Vec<usize> {
        let mut v = Vec::new();
        let mut b = self.bridges[0].chain;
        while let Some(x) = b {
            v.push(x);
            b = self.bridges[x].chain;
        }
        v
    }

    fn check_dev_filter(&mut self, f: Option<&Filter>, d: usize) -> bool {
        let Some(f) = f else { return true };
        if self.filter_match(f, d) {
            return true;
        }
        for br in self.chain_list() {
            if self.bridges[br].br_dev == Some(d) {
                let mut b = self.bridges[br].first_bus;
                while let Some(x) = b {
                    if self.check_bus_filter(Some(f), x) {
                        return true;
                    }
                    b = self.buses[x].sibling;
                }
                break;
            }
        }
        false
    }

    fn check_bus_filter(&mut self, f: Option<&Filter>, b: usize) -> bool {
        if f.is_none() {
            return true;
        }
        let mut d = self.buses[b].first_dev;
        while let Some(x) = d {
            if self.check_dev_filter(f, x) {
                return true;
            }
            d = self.devs[x].bus_next;
        }
        false
    }

    fn child_filter(&mut self, f: Option<&Filter>, d: usize) -> Option<Filter> {
        let f = f?;
        if self.filter_match(f, d) {
            None
        } else {
            Some(*f)
        }
    }

    fn show_tree_dev(&mut self, f: Option<&Filter>, d: usize, t: &mut Line, p: usize) {
        let q = &self.devs[d];
        let mut p = t.printf(p, &sf!("%02x.%x", q.dev, q.func));
        for b in self.chain_list() {
            if self.bridges[b].br_dev == Some(d) {
                let br = &self.bridges[b];
                let s = if br.secondary == 0 {
                    "-".to_string()
                } else if br.secondary == br.subordinate {
                    sf!("-[%02x]-", br.secondary)
                } else {
                    sf!("-[%02x-%02x]-", br.secondary, br.subordinate)
                };
                p = t.printf(p, &s);
                self.show_tree_bridge(f, b, t, p);
                return;
            }
        }
        if self.verbose != 0 {
            let (v, dv) = (q.vendor_id as u32, q.device_id as u32);
            let n = self.lookup_name(256, PCI_LOOKUP_VENDOR | PCI_LOOKUP_DEVICE, Q::VendorDevice(v, dv)).unwrap();
            p = t.printf(p, &sf!("  %s", &n));
        }
        t.print_it(p);
    }

    fn show_tree_bus(&mut self, f: Option<&Filter>, b: usize, t: &mut Line, p: usize) {
        let Some(fd) = self.buses[b].first_dev else {
            t.print_it(p);
            return;
        };
        if self.devs[fd].bus_next.is_none() {
            if self.check_dev_filter(f, fd) {
                let p = t.printf(p, "--");
                let cf = self.child_filter(f, fd);
                self.show_tree_dev(cf.as_ref(), fd, t, p);
            } else {
                t.print_it(p);
            }
        } else {
            let mut list = Vec::new();
            let mut d = Some(fd);
            while let Some(x) = d {
                list.push(x);
                d = self.devs[x].bus_next;
            }
            let mut count = 0;
            for &x in &list {
                if self.check_dev_filter(f, x) {
                    count += 1;
                }
            }
            let mut i = 0;
            for &x in &list {
                if !self.check_dev_filter(f, x) {
                    continue;
                }
                let s = if count == 1 {
                    "--"
                } else if count == i + 1 {
                    "\\-"
                } else {
                    "+-"
                };
                let p2 = t.printf(p, s);
                let cf = self.child_filter(f, x);
                self.show_tree_dev(cf.as_ref(), x, t, p2);
                i += 1;
            }
            if count == 0 {
                t.print_it(p);
            }
        }
    }

    fn show_tree_bridge(&mut self, f: Option<&Filter>, b: usize, t: &mut Line, p: usize) {
        { let n = t.buf.len() - 2; t.buf[p.min(n)] = b'-'; }
        let p = p + 1;
        let fb = self.bridges[b].first_bus.unwrap();
        if self.buses[fb].sibling.is_none() {
            if self.check_bus_filter(f, fb) {
                let mut p = p;
                if self.bridges[b].br_dev.is_none() {
                    p = t.printf(p, &sf!("[%04x:%02x]-", self.buses[fb].domain, self.buses[fb].number));
                }
                self.show_tree_bus(f, fb, t, p);
            } else {
                t.print_it(p);
            }
        } else {
            let mut list = Vec::new();
            let mut u = Some(fb);
            while let Some(x) = u {
                list.push(x);
                u = self.buses[x].sibling;
            }
            let mut count = 0;
            for &x in &list {
                if self.check_bus_filter(f, x) {
                    count += 1;
                }
            }
            let mut i = 0;
            for &x in &list {
                if !self.check_bus_filter(f, x) {
                    continue;
                }
                let fmt_ = if count == 1 {
                    "[%04x:%02x]-"
                } else if count == i + 1 {
                    "\\-[%04x:%02x]-"
                } else {
                    "+-[%04x:%02x]-"
                };
                let k = t.printf(p, &sf!(fmt_, self.buses[x].domain, self.buses[x].number));
                self.show_tree_bus(f, x, t, k);
                i += 1;
            }
            if count == 0 {
                t.print_it(p);
            }
        }
    }

    pub fn show_forest(&mut self, f: Option<Filter>) {
        let mut t = Line { buf: vec![0u8; LINE_BUF_SIZE + 64] };
        if let Some(mut b) = self.bridges[0].child {
            while let Some(pv) = self.bridges[b].prev {
                self.bridges[pv].next = Some(b);
                b = pv;
            }
            let mut cur = Some(b);
            while let Some(x) = cur {
                self.show_tree_bridge(f.as_ref(), x, &mut t, 0);
                cur = self.bridges[x].next;
            }
        }
    }
}

fn b_primary(bus: u8) -> u32 {
    bus as u32
}

pub struct Line {
    buf: Vec<u8>,
}

impl Line {
    /// tree_printf
    fn printf(&mut self, p: usize, s: &str) -> usize {
        let space = (LINE_BUF_SIZE - 1) as isize - p as isize;
        if space <= 0 {
            return p;
        }
        let space = space as usize;
        let b = s.as_bytes();
        if b.len() >= space {
            self.buf[p..p + space - 1].copy_from_slice(&b[..space - 1]);
            self.buf[p + space - 1] = 0;
            p + space
        } else {
            self.buf[p..p + b.len()].copy_from_slice(b);
            self.buf[p + b.len()] = 0;
            p + b.len()
        }
    }

    fn print_it(&mut self, p: usize) {
        let p = p.min(self.buf.len() - 1);
        self.buf[p] = 0;
        let end = self.buf.iter().position(|&c| c == 0).unwrap();
        crate::fmt::out_bytes(&self.buf[..end]);
        if p >= LINE_BUF_SIZE - 1 {
            crate::fmt::puts("...");
        }
        crate::fmt::putchar(b'\n');
        for c in &mut self.buf[..end] {
            *c = if *c == b'+' || *c == b'|' { b'|' } else { b' ' };
        }
    }
}
