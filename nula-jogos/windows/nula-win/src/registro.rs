//! Acesso ao registro. No Windows usa a API do advapi32 direto (sem crates).
//! Em teste usa um registro em memória, pra provar que aplicar e desfazer devolvem tudo igual.

use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Raiz { Hklm, Hkcu }

impl Raiz {
    pub fn nome(self) -> &'static str { match self { Raiz::Hklm => "HKLM", Raiz::Hkcu => "HKCU" } }
    pub fn de(s: &str) -> Option<Raiz> { match s { "HKLM" => Some(Raiz::Hklm), "HKCU" => Some(Raiz::Hkcu), _ => None } }
}

pub const REG_SZ: u32 = 1;
pub const REG_BINARY: u32 = 3;
pub const REG_DWORD: u32 = 4;

/// Um valor como o registro guarda: tipo + bytes crus. Assim a volta é exata, seja qual for o tipo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Valor { pub tipo: u32, pub dados: Vec<u8> }

impl Valor {
    pub fn dword(v: u32) -> Valor { Valor { tipo: REG_DWORD, dados: v.to_le_bytes().to_vec() } }
    pub fn sz(s: &str) -> Valor {
        let mut d = Vec::new();
        for u in s.encode_utf16().chain(std::iter::once(0)) { d.extend_from_slice(&u.to_le_bytes()); }
        Valor { tipo: REG_SZ, dados: d }
    }
    pub fn mostrar(&self) -> String {
        match self.tipo {
            REG_DWORD if self.dados.len() == 4 => {
                let v = u32::from_le_bytes([self.dados[0], self.dados[1], self.dados[2], self.dados[3]]);
                format!("{v} (0x{v:x})")
            }
            REG_SZ => {
                let u: Vec<u16> = self.dados.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
                format!("\"{}\"", String::from_utf16_lossy(&u))
            }
            REG_BINARY => format!("binário, {} bytes", self.dados.len()),
            t => format!("tipo {t}, {} bytes", self.dados.len()),
        }
    }
}

#[derive(Debug)]
pub enum Erro { SemPermissao, Outro(String) }

impl std::fmt::Display for Erro {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Erro::SemPermissao => write!(f, "sem permissão (abra o terminal como administrador)"),
            Erro::Outro(s) => write!(f, "{s}"),
        }
    }
}

pub trait Registro {
    fn ler(&self, raiz: Raiz, chave: &str, nome: &str) -> Option<Valor>;
    fn escrever(&mut self, raiz: Raiz, chave: &str, nome: &str, v: &Valor) -> Result<(), Erro>;
    /// Apagar um valor que não existe não é erro.
    fn apagar(&mut self, raiz: Raiz, chave: &str, nome: &str) -> Result<(), Erro>;
    fn subchaves(&self, raiz: Raiz, chave: &str) -> Vec<String>;
}

/// Registro em memória (testes e o modo de demonstração fora do Windows). Pode ser mandado falhar na N-ésima escrita.
#[allow(dead_code)]
#[derive(Default, Clone)]
pub struct Memoria {
    pub mapa: BTreeMap<(Raiz, String, String), Valor>,
    pub falhar_na_escrita: Option<usize>,
    pub escritas: usize,
}

impl Registro for Memoria {
    fn ler(&self, raiz: Raiz, chave: &str, nome: &str) -> Option<Valor> {
        self.mapa.get(&(raiz, chave.to_lowercase(), nome.to_lowercase())).cloned()
    }
    fn escrever(&mut self, raiz: Raiz, chave: &str, nome: &str, v: &Valor) -> Result<(), Erro> {
        self.escritas += 1;
        if Some(self.escritas) == self.falhar_na_escrita { return Err(Erro::Outro("falha simulada".into())); }
        self.mapa.insert((raiz, chave.to_lowercase(), nome.to_lowercase()), v.clone());
        Ok(())
    }
    fn apagar(&mut self, raiz: Raiz, chave: &str, nome: &str) -> Result<(), Erro> {
        self.mapa.remove(&(raiz, chave.to_lowercase(), nome.to_lowercase()));
        Ok(())
    }
    fn subchaves(&self, raiz: Raiz, chave: &str) -> Vec<String> {
        let pre = format!("{}\\", chave.to_lowercase());
        let mut v: Vec<String> = self.mapa.keys()
            .filter(|(r, c, _)| *r == raiz && c.starts_with(&pre))
            .map(|(_, c, _)| c[pre.len()..].split('\\').next().unwrap_or("").to_string())
            .collect();
        v.sort(); v.dedup(); v
    }
}

#[cfg(windows)]
pub use win::Windows;

#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::c_void;
    type Hkey = isize;
    const HKCU: Hkey = 0x8000_0001u32 as i32 as isize;
    const HKLM: Hkey = 0x8000_0002u32 as i32 as isize;
    const KEY_READ: u32 = 0x20019;
    const KEY_WRITE: u32 = 0x20006;
    const KEY_WOW64_64KEY: u32 = 0x0100;
    const ERROR_ACCESS_DENIED: i32 = 5;
    const ERROR_FILE_NOT_FOUND: i32 = 2;
    const ERROR_MORE_DATA: i32 = 234;

    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(h: Hkey, sub: *const u16, opt: u32, sam: u32, out: *mut Hkey) -> i32;
        fn RegCreateKeyExW(h: Hkey, sub: *const u16, res: u32, class: *const u16, opt: u32, sam: u32,
                           sec: *const c_void, out: *mut Hkey, disp: *mut u32) -> i32;
        fn RegQueryValueExW(h: Hkey, nome: *const u16, res: *mut u32, tipo: *mut u32, dados: *mut u8, tam: *mut u32) -> i32;
        fn RegSetValueExW(h: Hkey, nome: *const u16, res: u32, tipo: u32, dados: *const u8, tam: u32) -> i32;
        fn RegDeleteValueW(h: Hkey, nome: *const u16) -> i32;
        fn RegEnumKeyExW(h: Hkey, i: u32, nome: *mut u16, tam: *mut u32, res: *mut u32, class: *mut u16,
                         tclass: *mut u32, data: *mut c_void) -> i32;
        fn RegCloseKey(h: Hkey) -> i32;
    }

    fn w(s: &str) -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() }
    fn h(r: Raiz) -> Hkey { match r { Raiz::Hklm => HKLM, Raiz::Hkcu => HKCU } }
    fn erro(cod: i32, o_que: &str) -> Erro {
        if cod == ERROR_ACCESS_DENIED { Erro::SemPermissao } else { Erro::Outro(format!("{o_que}: código {cod}")) }
    }

    struct Chave(Hkey);
    impl Drop for Chave { fn drop(&mut self) { unsafe { RegCloseKey(self.0); } } }

    fn abrir(r: Raiz, chave: &str, sam: u32) -> Result<Chave, i32> {
        let mut k: Hkey = 0;
        let c = unsafe { RegOpenKeyExW(h(r), w(chave).as_ptr(), 0, sam | KEY_WOW64_64KEY, &mut k) };
        if c == 0 { Ok(Chave(k)) } else { Err(c) }
    }

    pub struct Windows;

    impl Registro for Windows {
        fn ler(&self, raiz: Raiz, chave: &str, nome: &str) -> Option<Valor> {
            let k = abrir(raiz, chave, KEY_READ).ok()?;
            let n = w(nome);
            let mut tam: u32 = 256;
            loop {
                let mut buf = vec![0u8; tam as usize];
                let mut tipo = 0u32;
                let c = unsafe { RegQueryValueExW(k.0, n.as_ptr(), std::ptr::null_mut(), &mut tipo, buf.as_mut_ptr(), &mut tam) };
                if c == ERROR_MORE_DATA { continue; }
                if c != 0 { return None; }
                buf.truncate(tam as usize);
                return Some(Valor { tipo, dados: buf });
            }
        }
        fn escrever(&mut self, raiz: Raiz, chave: &str, nome: &str, v: &Valor) -> Result<(), Erro> {
            let mut k: Hkey = 0;
            let c = unsafe { RegCreateKeyExW(h(raiz), w(chave).as_ptr(), 0, std::ptr::null(), 0, KEY_WRITE | KEY_WOW64_64KEY,
                                             std::ptr::null(), &mut k, std::ptr::null_mut()) };
            if c != 0 { return Err(erro(c, "abrir chave")); }
            let k = Chave(k);
            let c = unsafe { RegSetValueExW(k.0, w(nome).as_ptr(), 0, v.tipo, v.dados.as_ptr(), v.dados.len() as u32) };
            if c != 0 { return Err(erro(c, "gravar valor")); }
            Ok(())
        }
        fn apagar(&mut self, raiz: Raiz, chave: &str, nome: &str) -> Result<(), Erro> {
            let k = match abrir(raiz, chave, KEY_WRITE) { Ok(k) => k, Err(ERROR_FILE_NOT_FOUND) => return Ok(()), Err(c) => return Err(erro(c, "abrir chave")) };
            let c = unsafe { RegDeleteValueW(k.0, w(nome).as_ptr()) };
            if c == 0 || c == ERROR_FILE_NOT_FOUND { Ok(()) } else { Err(erro(c, "apagar valor")) }
        }
        fn subchaves(&self, raiz: Raiz, chave: &str) -> Vec<String> {
            let mut v = Vec::new();
            let Ok(k) = abrir(raiz, chave, KEY_READ) else { return v };
            for i in 0.. {
                let mut buf = [0u16; 256];
                let mut tam = buf.len() as u32;
                let c = unsafe { RegEnumKeyExW(k.0, i, buf.as_mut_ptr(), &mut tam, std::ptr::null_mut(), std::ptr::null_mut(),
                                               std::ptr::null_mut(), std::ptr::null_mut()) };
                if c != 0 { break; }
                v.push(String::from_utf16_lossy(&buf[..tam as usize]));
            }
            v
        }
    }
}
