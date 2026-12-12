//! Porte de pciutils 3.14.0 ls-vpd.c (Vital Product Data), escrito à mão.
use crate::fmt::putchar;
use crate::header::*;
use crate::pci::*;

#[derive(Clone, Copy, PartialEq)]
enum Fmt {
    Binary,
    Text,
    Resvd,
    Rdwr,
}

struct Item {
    id1: u8,
    id2: u8,
    format: Fmt,
    name: &'static str,
}

const fn it(id1: u8, id2: u8, format: Fmt, name: &'static str) -> Item {
    Item { id1, id2, format, name }
}

static VPD_ITEMS: [Item; 17] = [
    it(b'C', b'P', Fmt::Binary, "Extended capability"),
    it(b'E', b'C', Fmt::Text, "Engineering changes"),
    it(b'M', b'N', Fmt::Text, "Manufacture ID"),
    it(b'P', b'N', Fmt::Text, "Part number"),
    it(b'R', b'V', Fmt::Resvd, "Reserved"),
    it(b'R', b'W', Fmt::Rdwr, "Read-write area"),
    it(b'S', b'N', Fmt::Text, "Serial number"),
    it(b'Y', b'A', Fmt::Text, "Asset tag"),
    it(b'V', 0, Fmt::Text, "Vendor specific"),
    it(b'Y', 0, Fmt::Text, "System specific"),
    // extensões fora do padrão
    it(b'C', b'C', Fmt::Text, "CCIN"),
    it(b'F', b'C', Fmt::Text, "Feature code"),
    it(b'F', b'N', Fmt::Text, "FRU"),
    it(b'N', b'A', Fmt::Text, "Network address"),
    it(b'R', b'M', Fmt::Text, "Firmware version"),
    it(b'Z', 0, Fmt::Text, "Product specific"),
    it(0, 0, Fmt::Binary, "Unknown"),
];

fn print_vpd_string(buf: &[u8]) {
    let mut len = buf.len();
    for &ch in buf {
        len -= 1;
        if ch == b'\\' {
            pf!("\\\\");
        } else if ch == 0 && len == 0 {
            // placas com string terminada em NUL
        } else if ch < 32 || ch == 127 {
            pf!("\\x%02x", ch as u32);
        } else {
            putchar(ch);
        }
    }
}

fn print_vpd_binary(buf: &[u8]) {
    for (i, b) in buf.iter().enumerate() {
        if i != 0 {
            putchar(b' ');
        }
        pf!("%02x", *b as u32);
    }
}

impl L {
    fn vpd_read(&mut self, d: usize, pos: u32, buf: &mut [u8], csum: &mut u8) -> bool {
        if !self.read_vpd(d, pos, buf) {
            return false;
        }
        for b in buf.iter() {
            *csum = csum.wrapping_add(*b);
        }
        true
    }

    pub fn cap_vpd(&mut self, d: usize) {
        let mask = PCI_VPD_ADDR_MASK as i32;
        let mut res_addr: i32 = 0;
        let mut buf = [0u8; 256];
        let mut csum: u8 = 0;

        pf!("Vital Product Data\n");
        if self.verbose < 2 {
            return;
        }

        while res_addr <= mask {
            let mut tagb = [0u8; 1];
            if !self.vpd_read(d, res_addr as u32, &mut tagb, &mut csum) {
                break;
            }
            let mut tag = tagb[0];
            let res_len: i32;
            if tag & 0x80 != 0 {
                if res_addr > mask + 1 - 3 {
                    break;
                }
                if !self.vpd_read(d, res_addr as u32 + 1, &mut buf[..2], &mut csum) {
                    break;
                }
                res_len = buf[0] as i32 + ((buf[1] as i32) << 8);
                res_addr += 3;
            } else {
                res_len = (tag & 7) as i32;
                tag >>= 3;
                res_addr += 1;
            }
            if res_len > mask + 1 - res_addr {
                break;
            }

            let mut part_pos: i32 = 0;
            match tag {
                0x0f => {
                    pf!("\t\tEnd\n");
                    return;
                }
                0x82 => {
                    pf!("\t\tProduct Name: ");
                    while part_pos < res_len {
                        let part_len = (res_len - part_pos).min(buf.len() as i32) as usize;
                        if !self.vpd_read(d, (res_addr + part_pos) as u32, &mut buf[..part_len], &mut csum) {
                            break;
                        }
                        print_vpd_string(&buf[..part_len]);
                        part_pos += part_len as i32;
                    }
                    pf!("\n");
                }
                0x90 | 0x91 => {
                    pf!("\t\t%s fields:\n", if tag == 0x90 { "Read-only" } else { "Read/write" });
                    while part_pos + 3 <= res_len {
                        if !self.vpd_read(d, (res_addr + part_pos) as u32, &mut buf[..3], &mut csum) {
                            break;
                        }
                        part_pos += 3;
                        let id = [buf[0], buf[1]];
                        let part_len = buf[2] as i32;
                        if part_len > res_len - part_pos {
                            break;
                        }
                        // item conhecido?
                        let item = VPD_ITEMS
                            .iter()
                            .find(|it| !((it.id1 != 0 && it.id1 != id[0]) || (it.id2 != 0 && it.id2 != id[1])))
                            .unwrap();
                        // só o 1º byte do RV entra no checksum
                        let read_len = if item.format == Fmt::Resvd { 1 } else { part_len as usize };
                        if !self.vpd_read(d, (res_addr + part_pos) as u32, &mut buf[..read_len], &mut csum) {
                            break;
                        }
                        pf!("\t\t\t[");
                        print_vpd_string(&id);
                        pf!("] %s: ", item.name);
                        match item.format {
                            Fmt::Text => {
                                print_vpd_string(&buf[..part_len as usize]);
                                pf!("\n");
                            }
                            Fmt::Binary => {
                                print_vpd_binary(&buf[..part_len as usize]);
                                pf!("\n");
                            }
                            Fmt::Resvd => {
                                pf!("checksum %s, %d byte(s) reserved\n", if csum != 0 { "bad" } else { "good" }, part_len - 1);
                            }
                            Fmt::Rdwr => {
                                pf!("%d byte(s) free\n", part_len);
                            }
                        }
                        part_pos += part_len;
                    }
                }
                _ => {
                    pf!(
                        "\t\tUnknown %s resource type %02x, will not decode more.\n",
                        if tag & 0x80 != 0 { "large" } else { "small" },
                        (tag & !0x80) as u32
                    );
                    return;
                }
            }
            res_addr += res_len;
        }

        if res_addr == 0 {
            pf!("\t\tNot readable\n");
        } else {
            pf!("\t\tNo end tag found\n");
        }
    }
}
