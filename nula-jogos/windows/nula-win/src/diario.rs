//! Diário de volta: antes de mexer em qualquer coisa, grava em disco o valor antigo de tudo que vai mudar.
//! Se o programa cair no meio, o diário já está lá e `desfazer` devolve tudo.
//! Formato texto, uma linha por valor, pra dar pra ler e consertar à mão:
//!   V <raiz>\t<chave>\t<nome>\t<existia 0|1>\t<tipo>\t<hex>
//!   P <guid do plano de energia antigo>
//!   T <tarefa agendada>\t<estava ligada 0|1>

use crate::registro::{Raiz, Valor};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const CABECALHO: &str = "NULA-WIN DIARIO 1";

#[derive(Clone, Debug, PartialEq)]
pub struct Antigo { pub raiz: Raiz, pub chave: String, pub nome: String, pub valor: Option<Valor> }

#[derive(Default, Debug)]
pub struct Diario { pub descricao: String, pub valores: Vec<Antigo>, pub plano: Option<String>, pub tarefas: Vec<(String, bool)> }

fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
fn de_hex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 { return None; }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

impl Diario {
    pub fn texto(&self) -> String {
        let mut s = format!("{CABECALHO}\n# {}\n", self.descricao.replace('\n', " "));
        for a in &self.valores {
            let (ex, tipo, h) = match &a.valor { Some(v) => (1, v.tipo, hex(&v.dados)), None => (0, 0, String::new()) };
            s += &format!("V {}\t{}\t{}\t{ex}\t{tipo}\t{h}\n", a.raiz.nome(), a.chave, a.nome);
        }
        if let Some(p) = &self.plano { s += &format!("P {p}\n"); }
        for (t, ligada) in &self.tarefas { s += &format!("T {t}\t{}\n", *ligada as u8); }
        s
    }
    pub fn ler_texto(t: &str) -> Result<Diario, String> {
        let mut l = t.lines();
        if l.next() != Some(CABECALHO) { return Err("arquivo não é um diário do nula-win".into()); }
        let mut d = Diario::default();
        for (i, linha) in l.enumerate() {
            if let Some(c) = linha.strip_prefix("# ") { d.descricao = c.to_string(); continue; }
            if let Some(p) = linha.strip_prefix("P ") { d.plano = Some(p.trim().to_string()); continue; }
            if let Some(t) = linha.strip_prefix("T ") {
                let (nome, l) = t.rsplit_once('\t').ok_or_else(|| format!("linha {} do diário estragada", i + 2))?;
                d.tarefas.push((nome.to_string(), l == "1"));
                continue;
            }
            let Some(r) = linha.strip_prefix("V ") else { continue };
            let p: Vec<&str> = r.split('\t').collect();
            let ruim = || format!("linha {} do diário estragada", i + 2);
            if p.len() != 6 { return Err(ruim()); }
            let raiz = Raiz::de(p[0]).ok_or_else(ruim)?;
            let valor = if p[3] == "1" {
                Some(Valor { tipo: p[4].parse().map_err(|_| ruim())?, dados: de_hex(p[5]).ok_or_else(ruim)? })
            } else { None };
            d.valores.push(Antigo { raiz, chave: p[1].into(), nome: p[2].into(), valor });
        }
        Ok(d)
    }
    /// Grava e força ir pro disco (sync) antes de devolver.
    pub fn gravar(&self, caminho: &Path) -> std::io::Result<()> {
        let tmp = caminho.with_extension("tmp");
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(self.texto().as_bytes())?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, caminho)
    }
}

pub fn pasta() -> PathBuf {
    let base = std::env::var_os("PROGRAMDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("NulaWin")
}

/// Diário ativo = o último que ainda não foi desfeito.
pub fn ativo(pasta: &Path) -> Option<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(pasta).ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().map(|e| e == "diario").unwrap_or(false))
        .collect();
    v.sort();
    v.pop()
}
