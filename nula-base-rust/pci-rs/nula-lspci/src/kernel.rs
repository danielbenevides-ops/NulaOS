//! -k: driver em uso e módulos que servem pro device (ls-kernel.c).
//! O original usa a libkmod; aqui lemos os índices de texto do depmod
//! (modules.alias e modules.builtin.alias) na mesma ordem que a libkmod devolve.

use crate::pci::{L, PCI_FILL_DRIVER, PCI_FILL_MODULE_ALIAS};
use crate::pf;

#[derive(Default)]
pub struct KState {
    inited: i32, // 0 = não tentou, 1 = ok, -1 = falhou
    aliases: Vec<(String, String)>,
    builtin: Vec<(String, String)>,
}

/// fnmatch(pattern, s, 0)
pub fn fnmatch(p: &[u8], s: &[u8]) -> bool {
    let (mut pi, mut si) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;
    loop {
        if pi < p.len() {
            match p[pi] {
                b'*' => {
                    while pi < p.len() && p[pi] == b'*' {
                        pi += 1;
                    }
                    star = Some((pi, si));
                    continue;
                }
                b'?' if si < s.len() => {
                    pi += 1;
                    si += 1;
                    continue;
                }
                b'[' if si < s.len() => {
                    if let Some((ok, np)) = bracket(p, pi, s[si]) {
                        if ok {
                            pi = np;
                            si += 1;
                            continue;
                        }
                    } else if s[si] == b'[' {
                        pi += 1;
                        si += 1;
                        continue;
                    }
                }
                b'\\' if pi + 1 < p.len() && si < s.len() && p[pi + 1] == s[si] => {
                    pi += 2;
                    si += 1;
                    continue;
                }
                c if c != b'*' && c != b'?' && c != b'[' && c != b'\\' && si < s.len() && c == s[si] => {
                    pi += 1;
                    si += 1;
                    continue;
                }
                _ => {}
            }
        } else if si == s.len() {
            return true;
        }
        match star {
            Some((sp, ss)) if ss < s.len() => {
                star = Some((sp, ss + 1));
                pi = sp;
                si = ss + 1;
            }
            _ => return false,
        }
    }
}

/// [..] — devolve (casou, posição depois do ']'), ou None se não fecha
fn bracket(p: &[u8], start: usize, c: u8) -> Option<(bool, usize)> {
    let mut i = start + 1;
    let neg = i < p.len() && (p[i] == b'!' || p[i] == b'^');
    if neg {
        i += 1;
    }
    let mut ok = false;
    let mut first = true;
    loop {
        if i >= p.len() {
            return None;
        }
        let mut lo = p[i];
        if lo == b']' && !first {
            i += 1;
            break;
        }
        first = false;
        if lo == b'\\' && i + 1 < p.len() {
            i += 1;
            lo = p[i];
        }
        i += 1;
        let mut hi = lo;
        if i + 1 < p.len() && p[i] == b'-' && p[i + 1] != b']' {
            hi = p[i + 1];
            if hi == b'\\' && i + 2 < p.len() {
                hi = p[i + 2];
                i += 1;
            }
            i += 2;
        }
        if lo <= c && c <= hi {
            ok = true;
        }
    }
    Some((ok != neg, i))
}

fn read_alias_file(path: &str, prefix: &str) -> Option<Vec<(String, String)>> {
    let data = std::fs::read(path).ok()?;
    let mut v = Vec::new();
    for line in data.split(|&c| c == b'\n') {
        let Some(rest) = line.strip_prefix(b"alias ") else { continue };
        if !rest.starts_with(prefix.as_bytes()) {
            continue;
        }
        let mut it = rest.split(|&c| c == b' ' || c == b'\t').filter(|x| !x.is_empty());
        let (Some(pat), Some(m)) = (it.next(), it.next()) else { continue };
        let m = String::from_utf8_lossy(m).replace('-', "_");
        v.push((String::from_utf8_lossy(pat).into_owned(), m));
    }
    Some(v)
}

fn kernel_release() -> String {
    std::fs::read_to_string("/proc/sys/kernel/osrelease").map(|s| s.trim_end().to_string()).unwrap_or_default()
}

impl L {
    fn show_kernel_init(&mut self) -> bool {
        if self.kernel.inited != 0 {
            return self.kernel.inited > 0;
        }
        let dir = format!("/lib/modules/{}", kernel_release());
        // a libkmod exige os índices do depmod; sem eles: -ENOENT
        let need = ["modules.dep.bin", "modules.alias.bin", "modules.symbols.bin", "modules.builtin.bin"];
        let ok = need.iter().all(|f| std::path::Path::new(&format!("{}/{}", dir, f)).exists());
        let aliases = if ok { read_alias_file(&format!("{}/modules.alias", dir), "pci:") } else { None };
        match aliases {
            Some(a) => {
                self.kernel.aliases = a;
                self.kernel.builtin = read_alias_file(&format!("{}/modules.builtin.alias", dir), "pci:").unwrap_or_default();
                self.kernel.inited = 1;
                true
            }
            None => {
                crate::epf!("lspci: Unable to load libkmod resources: error %d\n", -2);
                self.kernel.inited = -1;
                false
            }
        }
    }

    fn modules_for(&mut self, d: usize) -> Vec<String> {
        self.fill_info(d, PCI_FILL_MODULE_ALIAS);
        let Some(alias) = self.devs[d].module_alias.clone() else { return Vec::new() };
        // alias_normalize da libkmod: '-' vira '_'
        let key: Vec<u8> = alias.bytes().map(|c| if c == b'-' { b'_' } else { c }).collect();
        let mut v: Vec<String> = self.kernel.aliases.iter().filter(|(p, _)| fnmatch(p.as_bytes(), &key)).map(|(_, m)| m.clone()).collect();
        if v.is_empty() {
            v = self.kernel.builtin.iter().filter(|(p, _)| fnmatch(p.as_bytes(), &key)).map(|(_, m)| m.clone()).collect();
        }
        // tira repetidos seguidos (next_module_filtered)
        let mut out: Vec<String> = Vec::new();
        for m in v {
            let m: String = m.chars().take(255).collect();
            if out.last() != Some(&m) {
                out.push(m);
            }
        }
        out
    }

    pub fn show_kernel(&mut self, d: usize) {
        self.fill_info(d, PCI_FILL_DRIVER);
        if let Some(drv) = self.devs[d].get_prop(PCI_FILL_DRIVER).map(|s| s.to_string()) {
            pf!("\tKernel driver in use: %s\n", &drv);
        }
        if !self.show_kernel_init() {
            return;
        }
        let mods = self.modules_for(d);
        for (cnt, m) in mods.iter().enumerate() {
            pf!("%s %s", if cnt > 0 { "," } else { "\tKernel modules:" }, m);
        }
        if !mods.is_empty() {
            pf!("\n");
        }
    }

    pub fn show_kernel_machine(&mut self, d: usize) {
        self.fill_info(d, PCI_FILL_DRIVER);
        if let Some(drv) = self.devs[d].get_prop(PCI_FILL_DRIVER).map(|s| s.to_string()) {
            pf!("Driver:\t%s\n", &drv);
        }
        if !self.show_kernel_init() {
            return;
        }
        for m in self.modules_for(d) {
            pf!("Module:\t%s\n", &m);
        }
    }
}

#[cfg(test)]
mod t {
    use super::fnmatch;
    #[test]
    fn fm() {
        assert!(fnmatch(b"pci:v00001AF4d*sv*sd*bc*sc*i*", b"pci:v00001AF4d00001000sv00001AF4sd00000001bc02sc00i00\n"));
        assert!(!fnmatch(b"pci:v00008086d*", b"pci:v00001AF4d1"));
        assert!(fnmatch(b"a[0-9]c", b"a5c"));
        assert!(!fnmatch(b"a[!0-9]c", b"a5c"));
        assert!(fnmatch(b"a?c", b"abc"));
    }
}
