//! Histórico dos engasgos: um arquivo de texto, uma linha por engasgo
//! (campos separados por TAB), fácil de ler com cut/awk.
//!
//! epoch  jogo  quadro_ms  mediana_ms  tipo  chave  culpado  serviço  explica_ms  frase

use crate::culpa::{Tipo, Veredito};
use crate::sistema::hora_local;
use std::collections::HashMap;
use std::fs;
use std::io::Write;

#[derive(Debug, Clone, PartialEq)]
pub struct Registro {
    pub epoch: i64,
    pub jogo: String,
    pub quadro_ms: f64,
    pub mediana_ms: f64,
    pub tipo: Tipo,
    /// chave pra contar repetições (vazia se não tem culpado de fora)
    pub chave: String,
    pub culpado: String,
    pub servico: String,
    pub explica_ms: f64,
    pub frase: String,
}

fn limpo(s: &str) -> String {
    s.replace(['\t', '\n'], " ")
}

impl Registro {
    pub fn novo(epoch: i64, jogo: &str, quadro_ms: f64, mediana_ms: f64, v: &Veredito) -> Registro {
        let (chave, culpado, servico) = match &v.culpado {
            Some(p) if !p.jogo => (p.chave(), p.mostrar(), p.servico.clone().unwrap_or_default()),
            Some(p) => (String::new(), p.mostrar(), String::new()),
            None => (String::new(), String::new(), String::new()),
        };
        Registro { epoch, jogo: jogo.into(), quadro_ms, mediana_ms, tipo: v.tipo, chave, culpado, servico, explica_ms: v.explica_ms, frase: v.frase.clone() }
    }

    pub fn linha(&self) -> String {
        format!(
            "{}\t{}\t{:.1}\t{:.1}\t{}\t{}\t{}\t{}\t{:.1}\t{}\n",
            self.epoch,
            limpo(&self.jogo),
            self.quadro_ms,
            self.mediana_ms,
            self.tipo.nome(),
            limpo(&self.chave),
            limpo(&self.culpado),
            limpo(&self.servico),
            self.explica_ms,
            limpo(&self.frase)
        )
    }

    pub fn parse(l: &str) -> Option<Registro> {
        let c: Vec<&str> = l.trim_end_matches('\n').split('\t').collect();
        if c.len() < 10 {
            return None;
        }
        Some(Registro {
            epoch: c[0].parse().ok()?,
            jogo: c[1].into(),
            quadro_ms: c[2].parse().ok()?,
            mediana_ms: c[3].parse().ok()?,
            tipo: Tipo::de(c[4]),
            chave: c[5].into(),
            culpado: c[6].into(),
            servico: c[7].into(),
            explica_ms: c[8].parse().ok()?,
            frase: c[9].into(),
        })
    }

    /// "às 21:03:12 o Cyberpunk2077.exe travou 48 ms; culpado: ..."
    pub fn humano(&self, com_data: bool) -> String {
        let h = hora_local(self.epoch, com_data);
        let quem = match self.tipo {
            Tipo::Nenhum => self.frase.clone(),
            _ => format!("culpado: {}", self.frase),
        };
        format!("{h}  {} travou {:.0} ms (normal {:.0} ms); {quem}", self.jogo, self.quadro_ms, self.mediana_ms)
    }

    /// linha curtinha pro overlay do MangoHud
    pub fn curta(&self) -> String {
        let h = hora_local(self.epoch, false);
        let h = &h[..5.min(h.len())];
        let quem = if self.culpado.is_empty() { "?".to_string() } else { self.culpado.clone() };
        let quem: String = quem.chars().take(28).collect();
        format!("{h} {:.0}ms <- {quem} ({})", self.quadro_ms, self.tipo.nome())
    }
}

pub fn anotar(caminho: &str, r: &Registro) -> std::io::Result<()> {
    if let Some(d) = std::path::Path::new(caminho).parent() {
        fs::create_dir_all(d)?;
    }
    let mut f = fs::OpenOptions::new().create(true).append(true).open(caminho)?;
    f.write_all(r.linha().as_bytes())?;
    if f.metadata().map(|m| m.len() > MAX_BYTES).unwrap_or(false) {
        aparar(caminho)?;
    }
    Ok(())
}

/// o histórico não cresce pra sempre: passou de ~2 MB (uns 12 mil engasgos), fica a metade mais nova
const MAX_BYTES: u64 = 2 << 20;

fn aparar(caminho: &str) -> std::io::Result<()> {
    let t = fs::read_to_string(caminho)?;
    let corte = t.len() - (MAX_BYTES / 2) as usize;
    let ini = t[corte..].find('\n').map(|i| corte + i + 1).unwrap_or(t.len());
    let tmp = format!("{caminho}.tmp");
    fs::write(&tmp, &t[ini..])?;
    fs::rename(&tmp, caminho)
}

pub fn ler(caminho: &str) -> Vec<Registro> {
    fs::read_to_string(caminho).map(|t| t.lines().filter_map(Registro::parse).collect()).unwrap_or_default()
}

/// culpados (de fora do jogo) que apareceram pelo menos `n` vezes: (chave, nome, serviço, vezes)
pub fn repetidos(regs: &[Registro], n: usize) -> Vec<(String, String, String, usize)> {
    let mut conta: HashMap<&str, (usize, &Registro)> = HashMap::new();
    for r in regs.iter().filter(|r| !r.chave.is_empty()) {
        let e = conta.entry(&r.chave).or_insert((0, r));
        e.0 += 1;
        e.1 = r;
    }
    let mut v: Vec<_> = conta.into_iter().filter(|(_, (c, _))| *c >= n).map(|(k, (c, r))| (k.to_string(), r.culpado.clone(), r.servico.clone(), c)).collect();
    v.sort_by(|a, b| b.3.cmp(&a.3).then(a.0.cmp(&b.0)));
    v
}

/// sugestão pra um culpado repetido (só sugere; nunca muda a config do nula-gamer)
pub fn sugestao(chave: &str, nome: &str, servico: &str, vezes: usize, ja_pausados: &[String]) -> String {
    if chave.starts_with("kernel:") {
        return format!("{nome} apareceu {vezes}x. É do kernel, não dá pra pausar; veja `nula-engasgo historico` pra saber o tipo (disco? memória?).");
    }
    if !servico.is_empty() {
        if ja_pausados.iter().any(|s| s == servico) {
            return format!("{nome} apareceu {vezes}x, e o serviço {servico} já está em pausar_servicos do nula-gamer: confira se o modo jogo está entrando.");
        }
        return format!("{nome} apareceu {vezes}x. Sugestão: pausar no modo jogo pondo `{servico}` em pausar_servicos no /etc/nula-gamer.conf.");
    }
    format!("{nome} apareceu {vezes}x. Não é um serviço runit: feche antes de jogar, ou rode com `nice -n 19`.")
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::culpa::Proc;

    fn v(nome: &str, serv: Option<&str>) -> Veredito {
        Veredito {
            tipo: Tipo::Cpu,
            culpado: Some(Proc { tgid: 1, nome: nome.into(), kernel: false, jogo: false, servico: serv.map(|s| s.into()) }),
            explica_ms: 40.0,
            frase: format!("{nome} usando a CPU do jogo (40 ms)"),
        }
    }

    #[test]
    fn historico_grande_e_aparado() {
        let p = std::env::temp_dir().join(format!("engasgo-hist-{}", std::process::id()));
        let p = p.to_str().unwrap();
        let _ = fs::remove_file(p);
        let r = Registro::novo(1, "jogo", 50.0, 17.0, &v("indexador", None));
        let n = MAX_BYTES as usize / r.linha().len() + 10;
        for _ in 0..n {
            anotar(p, &r).unwrap();
        }
        let tam = fs::metadata(p).unwrap().len();
        assert!(tam <= MAX_BYTES && tam >= MAX_BYTES / 2 - 200, "{tam}");
        assert!(ler(p).iter().all(|x| x == &r));
        let _ = fs::remove_file(p);
    }

    #[test]
    fn ida_e_volta_e_repetidos() {
        let mut regs = Vec::new();
        for i in 0..3 {
            let r = Registro::novo(1_700_000_000 + i, "jogo.exe", 48.0, 16.0, &v("tracker-miner-f", Some("tracker")));
            let l = r.linha();
            assert_eq!(Registro::parse(&l).unwrap(), r);
            regs.push(r);
        }
        regs.push(Registro::novo(1, "jogo.exe", 30.0, 16.0, &v("firefox", None)));
        let rep = repetidos(&regs, 3);
        assert_eq!(rep.len(), 1);
        assert_eq!(rep[0].0, "tracker");
        assert_eq!(rep[0].3, 3);
        let s = sugestao(&rep[0].0, &rep[0].1, &rep[0].2, rep[0].3, &[]);
        assert!(s.contains("pausar_servicos") && s.contains("`tracker`"), "{s}");
        let s = sugestao("tracker", "x", "tracker", 3, &["tracker".into()]);
        assert!(s.contains("já está"));
    }

    #[test]
    fn sem_culpado_nao_conta() {
        let sem = Veredito { tipo: Tipo::Nenhum, culpado: None, explica_ms: 0.0, frase: "sem culpado de fora".into() };
        let regs: Vec<_> = (0..5).map(|i| Registro::novo(i, "j", 40.0, 16.0, &sem)).collect();
        assert!(repetidos(&regs, 3).is_empty());
    }
}
