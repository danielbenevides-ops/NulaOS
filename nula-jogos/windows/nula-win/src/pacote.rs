//! Confere um pacote de driver AMD (o instalador oficial que você baixou, já extraído, ou um driver da comunidade):
//! - acha os INF de vídeo da AMD e diz se cobrem a tua RX 580 e a Vega do 4600G;
//! - confere se cada arquivo ainda bate com o catálogo assinado (.cat). Se um INF foi mexido,
//!   o hash dele some do catálogo e o Windows não aceita mais o pacote como assinado;
//! - lista os componentes do instalador.
//! Não muda nada no pacote nem no PC.

use crate::hash;
use std::path::{Path, PathBuf};

/// IDs PCI (fabricante 1002 = AMD).
pub static CONHECIDOS: &[(&str, &str)] = &[
    ("67DF", "RX 470/480/570/580 (Ellesmere)"),
    ("6FDF", "RX 580 2048SP"),
    ("1636", "Vega do Ryzen 4000G (Renoir)"),
];

pub fn texto_inf(b: &[u8]) -> String {
    if b.starts_with(&[0xFF, 0xFE]) {
        let u: Vec<u16> = b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&u)
    } else {
        String::from_utf8_lossy(b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b)).into_owned()
    }
}

#[derive(Debug, Default, Clone)]
pub struct Inf { pub classe: String, pub catalogo: Option<String>, pub provedor: String, pub versao: String, pub dispositivos: Vec<String> }

/// Lê só o que interessa: [Version] e os IDs PCI\VEN_1002&DEV_xxxx.
pub fn ler_inf(t: &str) -> Inf {
    let mut inf = Inf::default();
    let mut secao = String::new();
    for linha in t.lines() {
        let l = linha.split(';').next().unwrap_or("").trim();
        if l.starts_with('[') { secao = l.trim_matches(|c| c == '[' || c == ']').to_lowercase(); continue; }
        if secao == "version" {
            if let Some((k, v)) = l.split_once('=') {
                let (k, v) = (k.trim().to_lowercase(), v.trim().trim_matches('"').to_string());
                match k.as_str() {
                    "class" => inf.classe = v,
                    "provider" => inf.provedor = v,
                    "driverver" => inf.versao = v,
                    // CatalogFile.NTamd64 ganha do CatalogFile genérico
                    k if k == "catalogfile.ntamd64" => inf.catalogo = Some(v),
                    "catalogfile" if inf.catalogo.is_none() => inf.catalogo = Some(v),
                    _ => {}
                }
            }
        }
    }
    let up = t.to_uppercase();
    let mut i = 0;
    while let Some(p) = up[i..].find("VEN_1002&DEV_") {
        let ini = i + p + 13;
        if let Some(d) = up.get(ini..ini + 4) {
            if d.chars().all(|c| c.is_ascii_hexdigit()) && !inf.dispositivos.iter().any(|x| x == d) { inf.dispositivos.push(d.to_string()); }
        }
        i = ini;
    }
    inf
}

fn contem(palheiro: &[u8], agulha: &[u8]) -> bool { palheiro.windows(agulha.len()).any(|w| w == agulha) }

/// O arquivo está no catálogo? Tenta o hash de PE (Authenticode) e o hash do arquivo inteiro, SHA-1 e SHA-256.
pub fn no_catalogo(cat: &[u8], dados: &[u8]) -> bool {
    if let (Some(a), Some(b)) = (hash::pe_sha1(dados), hash::pe_sha256(dados)) {
        if contem(cat, &a) || contem(cat, &b) { return true; }
    }
    contem(cat, &hash::sha1(dados)) || contem(cat, &hash::sha256(dados))
}

#[derive(Debug, Default)]
pub struct Conferencia {
    pub dados: Inf,
    pub catalogo: Option<PathBuf>,
    pub inf_ok: bool,
    pub arquivos_ok: usize,
    pub fora: Vec<String>,
}

fn achar(pasta: &Path, nome: &str) -> Option<PathBuf> {
    std::fs::read_dir(pasta).ok()?.filter_map(|e| e.ok()).map(|e| e.path())
        .find(|p| p.file_name().map(|f| f.to_string_lossy().eq_ignore_ascii_case(nome)).unwrap_or(false))
}

pub fn todos(pasta: &Path, ext: &str, saida: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(pasta) else { return };
    let mut v: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
    v.sort();
    for p in v {
        if p.is_dir() { todos(&p, ext, saida); }
        else if p.extension().map(|e| e.to_string_lossy().eq_ignore_ascii_case(ext)).unwrap_or(false) { saida.push(p); }
    }
}

/// Confere um INF: ele e os arquivos da mesma pasta contra o catálogo que ele declara.
pub fn conferir_inf(inf: &Path) -> Conferencia {
    let b = std::fs::read(inf).unwrap_or_default();
    let dados = ler_inf(&texto_inf(&b));
    let pasta = inf.parent().unwrap_or(Path::new("."));
    let mut c = Conferencia { dados: dados.clone(), ..Default::default() };
    let Some(cat_nome) = &dados.catalogo else { return c };
    let Some(cat) = achar(pasta, cat_nome) else { return c };
    let cb = std::fs::read(&cat).unwrap_or_default();
    c.catalogo = Some(cat.clone());
    c.inf_ok = no_catalogo(&cb, &b);
    if let Ok(rd) = std::fs::read_dir(pasta) {
        let mut v: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_file()).collect();
        v.sort();
        for p in v {
            if p == cat || p == inf { continue; }
            let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            if ext == "cat" || ext == "inf" { continue; } // outros INF têm o próprio catálogo
            let d = std::fs::read(&p).unwrap_or_default();
            if no_catalogo(&cb, &d) { c.arquivos_ok += 1; } else { c.fora.push(p.file_name().unwrap().to_string_lossy().into_owned()); }
        }
    }
    c
}

/// INF de vídeo da AMD (classe Display, fabricante 1002).
pub fn e_video_amd(i: &Inf) -> bool { i.classe.eq_ignore_ascii_case("display") && !i.dispositivos.is_empty() }

/// Componentes do instalador: pastas dentro de Packages (e de Packages\Apps, Packages\Drivers).
pub fn componentes(raiz: &Path) -> Vec<String> {
    let mut v = Vec::new();
    let mut pk = Vec::new();
    achar_pastas(raiz, "packages", &mut pk, 0);
    for p in pk {
        for sub in ["", "Apps", "Drivers"] {
            let base = if sub.is_empty() { p.clone() } else { match achar(&p, sub) { Some(x) => x, None => continue } };
            if let Ok(rd) = std::fs::read_dir(&base) {
                for e in rd.filter_map(|e| e.ok()) {
                    if e.path().is_dir() {
                        let n = e.file_name().to_string_lossy().into_owned();
                        if !["apps", "drivers"].contains(&n.to_lowercase().as_str()) || !sub.is_empty() {
                            v.push(if sub.is_empty() { n } else { format!("{sub}\\{n}") });
                        }
                    }
                }
            }
        }
    }
    v.sort();
    v.dedup();
    v
}

fn achar_pastas(p: &Path, nome: &str, saida: &mut Vec<PathBuf>, prof: usize) {
    if prof > 4 { return; }
    let Ok(rd) = std::fs::read_dir(p) else { return };
    for e in rd.filter_map(|e| e.ok()) {
        let q = e.path();
        if !q.is_dir() { continue; }
        if e.file_name().to_string_lossy().eq_ignore_ascii_case(nome) { saida.push(q); } else { achar_pastas(&q, nome, saida, prof + 1); }
    }
}

/// Componente que costuma não servir pra jogo (só como dica: o corte é feito depois de instalar).
pub fn dispensavel(nome: &str) -> Option<&'static str> {
    let n = nome.to_lowercase();
    [("uep", "telemetria"), ("experience", "telemetria"), ("privacy", "telemetria/privacidade"), ("bug", "relatório de erro"),
     ("report", "relatório de erro"), ("link", "AMD Link"), ("update", "atualizador"), ("ryzenmaster", "Ryzen Master (não precisa pra jogo)")]
        .iter().find(|(p, _)| n.contains(p)).map(|(_, m)| *m)
}

#[cfg(test)]
mod testes {
    use super::*;

    const INF: &str = "[Version]\r\nSignature=\"$Windows NT$\"\r\nClass=Display ; video\r\nProvider=%AMD%\r\nCatalogFile=u000.cat\r\nCatalogFile.NTamd64=u0001.cat\r\nDriverVer=11/20/2026, 31.0.23019.27006\r\n\r\n[ATI.Mfg.NTamd64]\r\n\"RX 580\" = ati2mtag_Polaris, PCI\\VEN_1002&DEV_67DF&REV_E7\r\n\"Renoir\" = ati2mtag_Renoir, PCI\\VEN_1002&DEV_1636&REV_C9\r\n\"x\" = a, PCI\\VEN_1002&DEV_67DF&REV_EF\r\n";

    #[test]
    fn le_o_inf() {
        let i = ler_inf(INF);
        assert_eq!(i.classe, "Display");
        assert_eq!(i.catalogo.as_deref(), Some("u0001.cat"));
        assert_eq!(i.dispositivos, vec!["67DF", "1636"]);
        assert!(e_video_amd(&i));
    }

    #[test]
    fn utf16_com_bom() {
        let mut b = vec![0xFF, 0xFE];
        for u in INF.encode_utf16() { b.extend_from_slice(&u.to_le_bytes()); }
        assert_eq!(ler_inf(&texto_inf(&b)).dispositivos, vec!["67DF", "1636"]);
    }

    #[test]
    fn inf_mexido_sai_do_catalogo() {
        let p = std::env::temp_dir().join(format!("nula-pacote-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        let inf = INF.as_bytes().to_vec();
        let sys = b"um driver qualquer".to_vec();
        // catálogo de mentira: lixo + o SHA-1 do INF + o SHA-256 do sys
        let mut cat = vec![0x30u8; 100];
        cat.extend_from_slice(&hash::sha1(&inf));
        cat.extend_from_slice(&[0u8; 50]);
        cat.extend_from_slice(&hash::sha256(&sys));
        std::fs::write(p.join("U0001.CAT"), &cat).unwrap();
        std::fs::write(p.join("u0001.inf"), &inf).unwrap();
        std::fs::write(p.join("amdkmd.sys"), &sys).unwrap();
        std::fs::write(p.join("sobra.dll"), b"nao assinado").unwrap();
        let c = conferir_inf(&p.join("u0001.inf"));
        assert!(c.inf_ok);
        assert_eq!(c.arquivos_ok, 1);
        assert_eq!(c.fora, vec!["sobra.dll"]);
        // muda UM caractere do INF (como faz um driver "modado") e o catálogo não reconhece mais
        let mexido = INF.replace("DEV_67DF&REV_EF", "DEV_67DF&REV_FF");
        std::fs::write(p.join("u0001.inf"), mexido).unwrap();
        assert!(!conferir_inf(&p.join("u0001.inf")).inf_ok);
        let _ = std::fs::remove_dir_all(&p);
    }

    /// Pacote de driver real e assinado (ex.: o ViGEmBus, assinado pela Microsoft). Roda só com
    /// NULA_PACOTE_REAL=pasta/do/arquivo.inf; sem a variável, passa direto.
    #[test]
    fn pacote_real_assinado() {
        let Some(inf) = std::env::var_os("NULA_PACOTE_REAL") else { return };
        let inf = PathBuf::from(inf);
        let c = conferir_inf(&inf);
        eprintln!("real: catálogo {:?} inf_ok {} arquivos_ok {} fora {:?}", c.catalogo, c.inf_ok, c.arquivos_ok, c.fora);
        let sys: Vec<PathBuf> = std::fs::read_dir(inf.parent().unwrap()).unwrap().filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().map(|e| e == "sys").unwrap_or(false)).collect();
        for s in &sys { eprintln!("pe sha256 {} = {}", s.display(), hash::hex(&hash::pe_sha256(&std::fs::read(s).unwrap()).unwrap())); }
        assert!(c.inf_ok);
        assert!(c.arquivos_ok >= 1);
    }
}
