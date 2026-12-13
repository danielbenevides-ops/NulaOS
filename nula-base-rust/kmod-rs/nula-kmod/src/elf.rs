//! Leitura de ELF (libkmod-elf.c): seções, .modinfo, __versions, símbolos.
//! Os assert() do C foram mantidos: num arquivo quebrado o C aborta com a mensagem da glibc,
//! e aqui também.

use crate::base::*;

const ELF_32: u32 = 1 << 1;
const ELF_MSB: u32 = 1 << 4;

pub struct Elf<'a> {
    pub mem: &'a [u8],
    class: u32,
    sec_off: u64,
    sec_count: u16,
    sec_entsize: u16,
    str_off: u64,
    str_size: u64,
    pub machine: u16,
}

#[derive(Clone)]
pub struct ModVersion {
    pub crc: u64,
    pub bind: u8,
    pub symbol: Vec<u8>,
}

pub const SYM_NONE: u8 = 0;
pub const SYM_LOCAL: u8 = b'L';
pub const SYM_GLOBAL: u8 = b'G';
pub const SYM_WEAK: u8 = b'W';
pub const SYM_UNDEF: u8 = b'U';

const F: &str = "../libkmod/libkmod-elf.c";

/// identifica o tipo; Err(errno positivo)
fn identify(m: &[u8]) -> Result<u32, i32> {
    if m.len() <= 16 || &m[..4] != b"\x7fELF" {
        return Err(ENOEXEC);
    }
    let mut class = match m[4] {
        1 => {
            if m.len() <= 52 {
                return Err(EINVAL);
            }
            ELF_32
        }
        2 => {
            if m.len() <= 64 {
                return Err(EINVAL);
            }
            1 << 2
        }
        _ => return Err(EINVAL),
    };
    match m[5] {
        1 => class |= 1 << 3,
        2 => class |= ELF_MSB,
        _ => return Err(EINVAL),
    }
    Ok(class)
}

fn cstr_from(m: &[u8], off: usize) -> &[u8] {
    let s = if off <= m.len() { &m[off..] } else { &b""[..] };
    cstr(s)
}

impl<'a> Elf<'a> {
    /// kmod_elf_new(); Err(errno)
    pub fn new(mem: &'a [u8]) -> Result<Elf<'a>, i32> {
        let class = identify(mem)?;
        let mut e = Elf { mem, class, sec_off: 0, sec_count: 0, sec_entsize: 0, str_off: 0, str_size: 0, machine: 0 };
        let shdr_size: u16;
        if class & ELF_32 != 0 {
            e.sec_off = e.uint(32, 4);
            e.sec_count = e.uint(48, 2) as u16;
            e.sec_entsize = e.uint(46, 2) as u16;
            let sidx = e.uint(50, 2) as u16;
            e.machine = e.uint(18, 2) as u16;
            shdr_size = 40;
            e.str_idx_load(sidx, shdr_size)?;
        } else {
            e.sec_off = e.uint(40, 8);
            e.sec_count = e.uint(60, 2) as u16;
            e.sec_entsize = e.uint(58, 2) as u16;
            let sidx = e.uint(62, 2) as u16;
            e.machine = e.uint(18, 2) as u16;
            shdr_size = 64;
            e.str_idx_load(sidx, shdr_size)?;
        }
        Ok(e)
    }

    fn str_idx_load(&mut self, sidx: u16, shdr_size: u16) -> Result<(), i32> {
        if self.sec_entsize != shdr_size {
            return Err(EINVAL);
        }
        let shdrs = shdr_size as u64 * self.sec_count as u64;
        match shdrs.checked_add(self.sec_off) {
            Some(x) if x <= self.mem.len() as u64 => {}
            _ => return Err(EINVAL),
        }
        match self.section_info(sidx) {
            Ok((off, size, _)) => {
                self.str_off = off;
                self.str_size = size;
                if size == 0 {
                    return Err(EINVAL);
                }
                let s = self.get_mem(off);
                if s[(size - 1) as usize] != 0 {
                    return Err(EINVAL);
                }
                Ok(())
            }
            Err(_) => Err(EINVAL),
        }
    }

    pub fn is32(&self) -> bool {
        self.class & ELF_32 != 0
    }

    /// elf_get_uint()
    #[inline(always)]
    pub fn uint(&self, off: u64, size: u16) -> u64 {
        if off.wrapping_add(size as u64) > self.mem.len() as u64 {
            assert_fail(F, 137, "elf_get_uint", "offset + size <= elf->size");
        }
        let o = off as usize;
        let msb = self.class & ELF_MSB != 0;
        // tamanhos comuns direto (le/be); o resto byte a byte, como o C
        macro_rules! le {
            ($t:ty, $n:expr) => {{
                let mut a = [0u8; $n];
                a.copy_from_slice(&self.mem[o..o + $n]);
                if msb { <$t>::from_be_bytes(a) as u64 } else { <$t>::from_le_bytes(a) as u64 }
            }};
        }
        match size {
            1 => self.mem[o] as u64,
            2 => le!(u16, 2),
            4 => le!(u32, 4),
            8 => le!(u64, 8),
            _ => {
                let p = &self.mem[o..o + size as usize];
                let mut r = 0u64;
                if msb {
                    for &b in p {
                        r = (r << 8) | b as u64;
                    }
                } else {
                    for &b in p.iter().rev() {
                        r = (r << 8) | b as u64;
                    }
                }
                r
            }
        }
    }

    pub fn get_mem(&self, off: u64) -> &'a [u8] {
        if off >= self.mem.len() as u64 {
            assert_fail(F, 202, "elf_get_mem", "offset < elf->size");
        }
        &self.mem[off as usize..]
    }

    #[inline(always)]
    fn section_info(&self, idx: u16) -> Result<(u64, u64, u32), ()> {
        if idx == 0 {
            assert_fail(F, 213, "elf_get_section_header", "idx != SHN_UNDEF");
        }
        if idx >= self.sec_count {
            assert_fail(F, 214, "elf_get_section_header", "idx < elf->header.section.count");
        }
        let hoff = self.sec_off + (idx as u32 * self.sec_entsize as u32) as u64;
        let _ = self.get_mem(hoff);
        let (size, offset, nameoff) = if self.is32() {
            (self.uint(hoff + 20, 4), self.uint(hoff + 16, 4), self.uint(hoff, 4) as u32)
        } else {
            (self.uint(hoff + 32, 8), self.uint(hoff + 24, 8), self.uint(hoff, 4) as u32)
        };
        match offset.checked_add(size) {
            Some(m) if m <= self.mem.len() as u64 => Ok((offset, size, nameoff)),
            _ => Err(()),
        }
    }

    fn strings_section(&self) -> &'a [u8] {
        self.get_mem(self.str_off)
    }

    /// kmod_elf_get_section(): (offset, tamanho)
    pub fn section(&self, name: &[u8]) -> Option<(u64, u64)> {
        let names = self.strings_section();
        for i in 1..self.sec_count {
            let (off, size, nameoff) = match self.section_info(i) {
                Ok(x) => x,
                Err(_) => continue,
            };
            if nameoff as u64 >= self.str_size {
                continue;
            }
            if cstr_from(names, nameoff as usize) != name {
                continue;
            }
            return Some((off, size));
        }
        None
    }

    fn section_bytes(&self, off: u64, size: u64) -> &'a [u8] {
        let m = self.get_mem(off);
        &m[..(size as usize).min(m.len())]
    }

    /// kmod_elf_get_strings(); Err(errno)
    pub fn strings(&self, sec: &[u8]) -> Result<Vec<Vec<u8>>, i32> {
        let (off, size) = self.section(sec).ok_or(ENODATA)?;
        if size == 0 {
            return Ok(Vec::new());
        }
        let mut s = self.section_bytes(off, size);
        while s[0] == 0 && s.len() > 1 {
            s = &s[1..];
        }
        if s.len() <= 1 {
            return Ok(Vec::new());
        }
        // conta como o C: cada sequência de NULs fecha uma string
        let size = s.len();
        let mut count = 0usize;
        let mut i = 0usize;
        while i < size {
            if s[i] != 0 {
                i += 1;
                continue;
            }
            while i < size && s[i] == 0 {
                i += 1;
            }
            count += 1;
        }
        if s[size - 1] != 0 {
            count += 1;
        }
        let mut v = Vec::with_capacity(count);
        let mut st = 0usize;
        let mut i = 0usize;
        while v.len() < count && i <= size {
            if i < size && s[i] != 0 {
                i += 1;
                continue;
            }
            v.push(s[st..i].to_vec());
            while i < size && s[i] == 0 {
                i += 1;
            }
            st = i;
            if i >= size {
                break;
            }
        }
        // se o C apontou para o fim (string vazia), completa
        while v.len() < count {
            v.push(Vec::new());
        }
        Ok(v)
    }

    /// kmod_elf_get_modversions()
    pub fn modversions(&self) -> Result<Vec<ModVersion>, i32> {
        let offcrc: u64 = if self.is32() { 4 } else { 8 };
        let (off0, size) = self.section(b"__versions").ok_or(ENODATA)?;
        if size == 0 {
            return Ok(Vec::new());
        }
        if size % 64 != 0 {
            return Err(EINVAL);
        }
        let count = size / 64;
        let mut v = Vec::with_capacity(count as usize);
        let mut off = off0;
        for _ in 0..count {
            let crc = self.uint(off, offcrc as u16);
            let mut sym = cstr(self.get_mem(off + offcrc));
            if sym.first() == Some(&b'.') {
                sym = &sym[1..];
            }
            v.push(ModVersion { crc, bind: SYM_UNDEF, symbol: sym.to_vec() });
            off += 64;
        }
        Ok(v)
    }

    fn symbols_symtab(&self) -> Result<Vec<ModVersion>, i32> {
        let (off, size) = self.section(b"__ksymtab_strings").ok_or(ENODATA)?;
        if size == 0 {
            return Ok(Vec::new());
        }
        let mut s = self.section_bytes(off, size);
        while s[0] == 0 && s.len() > 1 {
            s = &s[1..];
        }
        if s.len() <= 1 {
            return Ok(Vec::new());
        }
        let mut v = Vec::new();
        let mut last = 0usize;
        for i in 0..s.len() {
            if s[i] == 0 {
                if last == i {
                    last = i + 1;
                    continue;
                }
                v.push(ModVersion { crc: 0, bind: SYM_GLOBAL, symbol: s[last..i].to_vec() });
                last = i + 1;
            }
        }
        if s[s.len() - 1] != 0 {
            v.push(ModVersion { crc: 0, bind: SYM_GLOBAL, symbol: s[last..].to_vec() });
        }
        Ok(v)
    }

    fn resolve_crc(&self, crc: u64, shndx: u16) -> u64 {
        if shndx == 0xfff1 || shndx == 0 {
            return crc;
        }
        let (off, size, _) = match self.section_info(shndx) {
            Ok(x) => x,
            Err(_) => return u64::MAX,
        };
        if crc > size.wrapping_sub(4) {
            return u64::MAX;
        }
        self.uint(off + crc, 4)
    }

    #[inline(always)]
    fn sym_fields(&self, so: u64) -> (u32, u64, u8, u16) {
        if self.is32() {
            (self.uint(so, 4) as u32, self.uint(so + 4, 4), self.uint(so + 12, 1) as u8, self.uint(so + 14, 2) as u16)
        } else {
            (self.uint(so, 4) as u32, self.uint(so + 8, 8), self.uint(so + 4, 1) as u8, self.uint(so + 6, 2) as u16)
        }
    }

    /// kmod_elf_get_symbols()
    pub fn symbols(&self) -> Result<Vec<ModVersion>, i32> {
        let st = self.section(b".strtab");
        let sy = self.section(b".symtab");
        let ((stroff, strlen), (symoff, symlen_total)) = match (st, sy) {
            (Some(a), Some(b)) => (a, b),
            _ => return self.symbols_symtab(),
        };
        let symlen: u64 = if self.is32() { 16 } else { 24 };
        if symlen_total % symlen != 0 {
            return self.symbols_symtab();
        }
        let symcount = symlen_total / symlen;
        let mut count = 0;
        let mut so = symoff + symlen;
        for _ in 1..symcount {
            let name_off = self.uint(so, 4) as u32;
            if name_off as u64 >= strlen {
                return self.symbols_symtab();
            }
            // "__crc_" não tem NUL: testar o começo da memória crua dá o mesmo que testar a string
            if self.get_mem(stroff + name_off as u64).starts_with(b"__crc_") {
                count += 1;
            }
            so += symlen;
        }
        if count == 0 {
            return self.symbols_symtab();
        }
        let mut v = Vec::with_capacity(count);
        let mut so = symoff + symlen;
        for _ in 1..symcount {
            let (name_off, crc, info, shndx) = self.sym_fields(so);
            so += symlen;
            let name = cstr(self.get_mem(stroff + name_off as u64));
            if !name.starts_with(b"__crc_") {
                continue;
            }
            let bind = match info >> 4 {
                0 => SYM_LOCAL,
                1 => SYM_GLOBAL,
                2 => SYM_WEAK,
                _ => SYM_NONE,
            };
            v.push(ModVersion { crc: self.resolve_crc(crc, shndx), bind, symbol: name[6..].to_vec() });
        }
        Ok(v)
    }

    /// kmod_elf_get_dependency_symbols()
    pub fn dependency_symbols(&self) -> Result<Vec<ModVersion>, i32> {
        let (verlen, crclen): (u64, u64) = if self.is32() { (64, 4) } else { (64, 8) };
        let (versions, versionslen) = match self.section(b"__versions") {
            Some((o, l)) if l % verlen == 0 => (Some(o), l),
            _ => (None, 0),
        };
        let (stroff, strlen) = self.section(b".strtab").ok_or(EINVAL)?;
        let (symoff, symtablen) = self.section(b".symtab").ok_or(EINVAL)?;
        let symlen: u64 = if self.is32() { 16 } else { 24 };
        if symtablen % symlen != 0 {
            return Err(EINVAL);
        }
        let vercount = (versionslen / verlen) as usize;
        let mut visited = vec![false; vercount];
        let handle_register = self.machine == 2 || self.machine == 43;
        let symcount = symtablen / symlen;
        let mut out = Vec::new();
        let mut so = symoff + symlen;
        for _ in 1..symcount {
            let (name_off, _v, info, secidx) = self.sym_fields(so);
            so += symlen;
            if secidx != 0 {
                continue;
            }
            if handle_register && (info & 0xf) == 13 {
                continue;
            }
            if name_off as u64 >= strlen {
                return Err(EINVAL);
            }
            let name = cstr(self.get_mem(stroff + name_off as u64));
            if name.is_empty() {
                continue;
            }
            let mut crc = 0u64;
            if let Some(vo) = versions {
                let mut i = 0u64;
                while i < versionslen {
                    let sym = cstr(self.get_mem(vo + i + crclen));
                    if sym == name {
                        crc = self.uint(vo + i, crclen as u16);
                        visited[(i / verlen) as usize] = true;
                        break;
                    }
                    i += verlen;
                }
            }
            let bind = if info >> 4 == 2 { SYM_WEAK } else { SYM_UNDEF };
            out.push(ModVersion { crc, bind, symbol: name.to_vec() });
        }
        if let Some(vo) = versions {
            for i in 0..vercount {
                if visited[i] {
                    continue;
                }
                let o = vo + i as u64 * verlen;
                let name = cstr(self.get_mem(o + crclen));
                let crc = self.uint(o, crclen as u16);
                out.push(ModVersion { crc, bind: SYM_UNDEF, symbol: name.to_vec() });
            }
        }
        Ok(out)
    }
}
