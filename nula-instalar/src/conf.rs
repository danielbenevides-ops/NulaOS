//! Respostas do instalador: vêm das perguntas no terminal ou do arquivo --auto
//! (KEY=valor, o mesmo formato que o serviço nula-auto lê com `.`).

use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub enum Relogio {
    Local,
    Utc,
}

#[derive(Debug, Clone)]
pub struct Conf {
    pub disco: String,
    pub maquina: String,
    pub usuario: String,
    pub senha: String,
    pub nome: String,
    pub fuso: String,
    pub teclado: String,
    pub xkb: String,
    pub idioma: String,
    pub entrar_sozinho: bool,
    pub relogio: Relogio,
    pub teste: bool,
    /// tira o ponto de volta 1 ("instalação limpa") no fim
    pub ponto_volta: bool,
    /// initramfs só com o que este PC usa (dracut --hostonly): instala mais
    /// rápido e boota mais rápido, mas o disco não sobe fácil em outro PC.
    /// Volta pro genérico com `nula-instalar --initramfs generico`.
    pub so_este_pc: bool,
    /// a pessoa confirmou apagar um disco que tem partição NTFS (Windows)
    pub apagar_ntfs: bool,
}

impl Default for Conf {
    fn default() -> Self {
        Conf {
            disco: String::new(),
            maquina: "nula".into(),
            usuario: String::new(),
            senha: String::new(),
            nome: String::new(),
            fuso: "America/Fortaleza".into(),
            teclado: "br-abnt2".into(),
            xkb: "br".into(),
            idioma: "pt_BR.UTF-8".into(),
            entrar_sozinho: false,
            relogio: Relogio::Local,
            teste: false,
            ponto_volta: true,
            so_este_pc: true,
            apagar_ntfs: false,
        }
    }
}

/// Tira aspas simples ou duplas de um valor de shell simples. Não roda nada:
/// `$(...)` e afins ficam como texto e acabam recusados na validação.
fn sem_aspas(v: &str) -> String {
    let v = v.trim();
    // comentário no fim da linha, fora de aspas
    let v = if !v.starts_with('"') && !v.starts_with('\'') {
        v.split(" #").next().unwrap_or("").trim()
    } else {
        v
    };
    if v.len() >= 2 && ((v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\''))) {
        v[1..v.len() - 1].to_string()
    } else {
        v.to_string()
    }
}

pub fn ler_pares(texto: &str) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    for l in texto.lines() {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let l = l.strip_prefix("export ").unwrap_or(l);
        if let Some((k, v)) = l.split_once('=') {
            let k = k.trim();
            if !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                m.insert(k.to_string(), sem_aspas(v));
            }
        }
    }
    m
}

fn sim(v: &str) -> bool {
    matches!(v.trim().to_lowercase().as_str(), "1" | "s" | "sim" | "y" | "yes" | "true")
}

impl Conf {
    pub fn de_texto(texto: &str) -> Conf {
        let m = ler_pares(texto);
        let mut c = Conf::default();
        let pega = |k: &str, campo: &mut String| {
            if let Some(v) = m.get(k) {
                *campo = v.clone();
            }
        };
        pega("DISCO", &mut c.disco);
        pega("MAQUINA", &mut c.maquina);
        pega("USUARIO", &mut c.usuario);
        pega("SENHA", &mut c.senha);
        pega("NOME", &mut c.nome);
        pega("FUSO", &mut c.fuso);
        pega("TECLADO", &mut c.teclado);
        pega("XKB", &mut c.xkb);
        pega("IDIOMA", &mut c.idioma);
        if let Some(v) = m.get("ENTRAR_SOZINHO") {
            c.entrar_sozinho = sim(v);
        }
        if let Some(v) = m.get("RELOGIO") {
            c.relogio = if v.eq_ignore_ascii_case("utc") { Relogio::Utc } else { Relogio::Local };
        }
        if let Some(v) = m.get("TESTE") {
            c.teste = sim(v);
        }
        if let Some(v) = m.get("PONTO_VOLTA") {
            c.ponto_volta = sim(v);
        }
        if let Some(v) = m.get("APAGAR_NTFS") {
            c.apagar_ntfs = sim(v);
        }
        if let Some(v) = m.get("INITRAMFS") {
            c.so_este_pc = !matches!(v.trim().to_lowercase().as_str(), "generico" | "genérico" | "todos");
        }
        c
    }

    pub fn de_arquivo(p: &Path) -> Result<Conf, String> {
        let t = std::fs::read_to_string(p).map_err(|e| format!("não li {}: {e}", p.display()))?;
        Ok(Conf::de_texto(&t))
    }

    /// Checa tudo que não depende do disco existir. `zoneinfo` é a pasta dos fusos.
    pub fn validar(&self, zoneinfo: &Path) -> Result<(), String> {
        if self.disco.is_empty() {
            return Err("falta o disco (DISCO=/dev/...)".into());
        }
        if !self.disco.starts_with("/dev/") || self.disco.contains("..") {
            return Err(format!("disco estranho: '{}'", self.disco));
        }
        usuario_valido(&self.usuario)?;
        maquina_valida(&self.maquina)?;
        if self.senha.is_empty() {
            return Err("falta a senha".into());
        }
        if self.senha.contains('\n') || self.senha.contains(':') {
            return Err("a senha não pode ter ':' nem quebra de linha".into());
        }
        fuso_valido(&self.fuso, zoneinfo)?;
        for (nome, v) in [("teclado", &self.teclado), ("xkb", &self.xkb), ("idioma", &self.idioma)] {
            if v.is_empty() || !v.chars().all(|c| c.is_ascii_alphanumeric() || "-_.@".contains(c)) {
                return Err(format!("{nome} inválido: '{v}'"));
            }
        }
        if self.nome.contains(':') || self.nome.contains('\n') {
            return Err("o nome não pode ter ':'".into());
        }
        Ok(())
    }
}

pub fn usuario_valido(u: &str) -> Result<(), String> {
    let ok = !u.is_empty()
        && u.len() <= 32
        && u != "root"
        && u.chars().next().is_some_and(|c| c.is_ascii_lowercase() || c == '_')
        && u.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
    if ok { Ok(()) } else { Err(format!("nome de usuário inválido: '{u}' (minúsculas, números, - e _; começa com letra)")) }
}

pub fn maquina_valida(m: &str) -> Result<(), String> {
    let ok = !m.is_empty()
        && m.len() <= 63
        && !m.starts_with('-')
        && !m.ends_with('-')
        && m.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if ok { Ok(()) } else { Err(format!("nome do computador inválido: '{m}' (letras, números e -)")) }
}

pub fn fuso_valido(f: &str, zoneinfo: &Path) -> Result<(), String> {
    let seguro = !f.is_empty()
        && !f.starts_with('/')
        && !f.split('/').any(|p| p == ".." || p.is_empty())
        && f.chars().all(|c| c.is_ascii_alphanumeric() || "/_-+".contains(c));
    if seguro && zoneinfo.join(f).is_file() {
        Ok(())
    } else {
        Err(format!("fuso desconhecido: '{f}' (ex.: America/Fortaleza)"))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_o_formato_do_nula_auto() {
        let c = Conf::de_texto(
            "# respostas\nDISCO=/dev/vdb\nMAQUINA=nulateste\nUSUARIO=dani\nSENHA=teste123\nNOME=\"Teste da Silva\"\nTESTE=1\nENTRAR_SOZINHO=0\nRELOGIO=utc\nDEPOIS=desligar\n",
        );
        assert_eq!(c.disco, "/dev/vdb");
        assert_eq!(c.maquina, "nulateste");
        assert_eq!(c.nome, "Teste da Silva");
        assert!(c.teste);
        assert!(!c.entrar_sozinho);
        assert_eq!(c.relogio, Relogio::Utc);
        assert!(c.ponto_volta);
        assert!(c.so_este_pc);
        assert_eq!(c.fuso, "America/Fortaleza");
        assert!(!Conf::de_texto("INITRAMFS=generico\n").so_este_pc);
        assert!(Conf::de_texto("INITRAMFS=pc\n").so_este_pc);
    }

    #[test]
    fn aspas_simples_export_e_comentario() {
        let m = ler_pares("export A='x y'\nB=z # nota\nC=\"q # r\"\nmal formado\n9X=1\n");
        assert_eq!(m["A"], "x y");
        assert_eq!(m["B"], "z");
        assert_eq!(m["C"], "q # r");
        assert_eq!(m.get("9X").map(String::as_str), Some("1"));
    }

    #[test]
    fn nomes() {
        assert!(usuario_valido("dani").is_ok());
        assert!(usuario_valido("dani_2-b").is_ok());
        for u in ["", "root", "Dani", "2dani", "da ni", "dani;rm", "$(x)"] {
            assert!(usuario_valido(u).is_err(), "{u}");
        }
        assert!(maquina_valida("nula-pc").is_ok());
        assert!(maquina_valida("-nula").is_err());
        assert!(maquina_valida("nu la").is_err());
    }

    #[test]
    fn fuso() {
        let d = std::env::temp_dir().join(format!("zi-{}", std::process::id()));
        std::fs::create_dir_all(d.join("America")).unwrap();
        std::fs::write(d.join("America/Fortaleza"), b"TZif").unwrap();
        assert!(fuso_valido("America/Fortaleza", &d).is_ok());
        assert!(fuso_valido("America/Nada", &d).is_err());
        assert!(fuso_valido("../etc/passwd", &d).is_err());
        assert!(fuso_valido("America", &d).is_err());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn validar_pega_senha_com_dois_pontos() {
        let d = std::env::temp_dir().join(format!("zi2-{}", std::process::id()));
        std::fs::create_dir_all(d.join("America")).unwrap();
        std::fs::write(d.join("America/Fortaleza"), b"TZif").unwrap();
        let mut c = Conf::de_texto("DISCO=/dev/vdb\nUSUARIO=dani\nSENHA=a:b\n");
        assert!(c.validar(&d).is_err());
        c.senha = "boa".into();
        assert!(c.validar(&d).is_ok());
        c.disco = "/etc/../dev/sda".into();
        assert!(c.validar(&d).is_err());
        std::fs::remove_dir_all(d).unwrap();
    }
}
