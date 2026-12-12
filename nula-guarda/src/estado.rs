//! Arquivos do nula-guarda: configuração, histórico, pendente, recusados e eventos.
//! Tudo texto simples (chave=valor), pra dar pra ler com `cat` e consertar na mão.
//!
//!   /etc/nula-guarda.conf             limites e tempos
//!   /var/lib/nula-guarda/historico    uma medição por linha
//!   /var/lib/nula-guarda/pendente     atualização esperando ser julgada
//!   /var/lib/nula-guarda/recusados    pacote<TAB>data<TAB>motivo
//!   /var/lib/nula-guarda/eventos      data<TAB>o que aconteceu
//!   /var/lib/nula-guarda/aviso        recado pro usuário (o login e o desktop mostram)

use crate::decisao::{Limites, Medicao, Pendente, Registro, Tipo};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub struct Conf {
    pub ligado: bool,
    pub lim: Limites,
    pub espera_s: u64,
    pub espera_max_s: u64,
    pub estavel_s: u64,
    pub ocupado_cpu_pct: f64,
    pub ocupado_espera_max_s: u64,
    pub contar_sessao: bool,
    pub reiniciar_sozinho: bool,
    pub init: String,
    pub dir_servicos: String,
    pub volta: String,
    pub repeticoes: usize,
}

fn sim(v: &str) -> bool {
    matches!(v.trim().to_lowercase().as_str(), "sim" | "s" | "1" | "yes" | "true" | "ligado")
}

pub fn ler_kv(s: &str) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    for l in s.lines() {
        let l = l.split('#').next().unwrap_or("").trim();
        if let Some((k, v)) = l.split_once('=') {
            m.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    m
}

impl Conf {
    pub fn ler(caminho: &Path) -> Conf {
        let m = std::fs::read_to_string(caminho).map(|s| ler_kv(&s)).unwrap_or_default();
        let f = |k: &str, d: f64| m.get(k).and_then(|v| v.replace(',', ".").parse().ok()).unwrap_or(d);
        let u = |k: &str, d: u64| m.get(k).and_then(|v| v.parse().ok()).unwrap_or(d);
        let b = |k: &str, d: bool| m.get(k).map(|v| sim(v)).unwrap_or(d);
        let s = |k: &str, d: &str| m.get(k).cloned().unwrap_or_else(|| d.to_string());
        let pd = Limites::default();
        Conf {
            ligado: b("ligado", true),
            lim: Limites {
                ram_pct: f("ram_pct", pd.ram_pct),
                ram_min_kb: u("ram_min_mb", pd.ram_min_kb / 1024) * 1024,
                boot_pct: f("boot_pct", pd.boot_pct),
                boot_min_ms: u("boot_min_ms", pd.boot_min_ms),
                cpu_pct: f("cpu_pct", pd.cpu_pct),
                arq_pct: f("arquivos_pct", pd.arq_pct),
                proc_pct: f("processos_pct", pd.proc_pct),
                fator_grande: f("fator_grande", pd.fator_grande),
                remedir: b("remedir", pd.remedir),
                historico_minimo: u("historico_minimo", pd.historico_minimo as u64) as usize,
                janela: u("janela", pd.janela as u64) as usize,
                tentativas_boot: u("tentativas_boot", pd.tentativas_boot as u64) as u32,
            },
            espera_s: u("espera_s", 60),
            espera_max_s: u("espera_max_s", 300),
            estavel_s: u("estavel_s", 3),
            ocupado_cpu_pct: f("ocupado_cpu_pct", 30.0),
            ocupado_espera_max_s: u("ocupado_espera_max_s", 600),
            contar_sessao: b("contar_sessao", false),
            reiniciar_sozinho: b("reiniciar_sozinho", false),
            init: s("init", "auto"),
            dir_servicos: s("dir_servicos", "/var/service"),
            volta: s("volta", "volta"),
            repeticoes: u("repeticoes", 5).clamp(1, 50) as usize,
        }
    }
}

/// Onde ficam os arquivos (tudo relativo a uma raiz, pra dar pra testar fora do /).
#[derive(Clone)]
pub struct Lugar {
    pub raiz: PathBuf,
    pub dir: PathBuf,
}

impl Lugar {
    pub fn novo(raiz: &Path) -> Lugar {
        Lugar { raiz: raiz.to_path_buf(), dir: raiz.join("var/lib/nula-guarda") }
    }
    pub fn arq(&self, n: &str) -> PathBuf {
        self.dir.join(n)
    }
}

/// grava trocando de uma vez (nunca deixa arquivo pela metade se faltar luz)
pub fn gravar(p: &Path, conteudo: &str) -> std::io::Result<()> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = p.with_extension("novo");
    std::fs::write(&tmp, conteudo)?;
    if let Ok(f) = std::fs::File::open(&tmp) {
        let _ = f.sync_all();
    }
    std::fs::rename(&tmp, p)
}

pub fn acrescentar(p: &Path, linha: &str) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(p)?;
    writeln!(f, "{linha}")?;
    f.sync_all()
}

fn tipo_txt(t: Tipo) -> &'static str {
    match t {
        Tipo::Boa => "boa",
        Tipo::Pos => "pos",
        Tipo::Ruim => "ruim",
        Tipo::Ocupado => "ocupado",
    }
}

pub fn medicao_txt(m: &Medicao) -> String {
    let mut s = format!(
        "data={} boot_ms={} ram_kb={} sessao_kb={} cpu_us={} arq_us={} proc_us={}",
        m.data, m.boot_ms, m.ram_kb, m.sessao_kb, m.cpu_us, m.arq_us, m.proc_us
    );
    if !m.faltou.is_empty() {
        s += &format!(" faltou={}", m.faltou.join(","));
    }
    s
}

pub fn registro_txt(r: &Registro) -> String {
    let mut s = format!("tipo={} {}", tipo_txt(r.tipo), medicao_txt(&r.m));
    if let Some(p) = r.ponto {
        s += &format!(" ponto={p}");
    }
    if r.base {
        s += " base=1";
    }
    s
}

/// Lê "chave=valor chave=valor" (o formato do histórico e de NULA_GUARDA_MEDICAO).
pub fn medicao_de(campos: &BTreeMap<String, String>) -> Medicao {
    let u = |k: &str| campos.get(k).and_then(|v| v.parse().ok()).unwrap_or(0);
    Medicao {
        data: u("data"),
        boot_ms: u("boot_ms"),
        ram_kb: u("ram_kb"),
        sessao_kb: u("sessao_kb"),
        cpu_us: u("cpu_us"),
        arq_us: u("arq_us"),
        proc_us: u("proc_us"),
        faltou: campos.get("faltou").map(|v| v.split(',').filter(|s| !s.is_empty()).map(String::from).collect()).unwrap_or_default(),
    }
}

pub fn campos(linha: &str) -> BTreeMap<String, String> {
    linha.split_whitespace().filter_map(|c| c.split_once('=')).map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

pub fn ler_historico(l: &Lugar) -> Vec<Registro> {
    let s = std::fs::read_to_string(l.arq("historico")).unwrap_or_default();
    s.lines()
        .filter(|x| !x.trim().is_empty() && !x.starts_with('#'))
        .filter_map(|x| {
            let c = campos(x);
            let tipo = match c.get("tipo")?.as_str() {
                "boa" => Tipo::Boa,
                "pos" => Tipo::Pos,
                "ruim" => Tipo::Ruim,
                "ocupado" => Tipo::Ocupado,
                _ => return None,
            };
            Some(Registro { tipo, m: medicao_de(&c), ponto: c.get("ponto").and_then(|v| v.parse().ok()), base: c.get("base").map(|v| v == "1").unwrap_or(false) })
        })
        .collect()
}

/// guarda as últimas 200 medições (uns 30 KB); a base só usa as últimas 5
pub fn gravar_historico(l: &Lugar, h: &[Registro]) -> std::io::Result<()> {
    let ini = h.len().saturating_sub(200);
    let mut s = String::from("# nula-guarda: uma medição por boot (tipo: boa, pos = esperando confirmar, ruim = fez voltar, ocupado = não valeu)\n");
    for r in &h[ini..] {
        s += &registro_txt(r);
        s.push('\n');
    }
    gravar(&l.arq("historico"), &s)
}

pub fn ler_pendente(l: &Lugar) -> Option<Pendente> {
    let s = std::fs::read_to_string(l.arq("pendente")).ok()?;
    let m = ler_kv(&s);
    Some(Pendente {
        ponto: m.get("ponto").and_then(|v| v.parse().ok()),
        data: m.get("data").and_then(|v| v.parse().ok()).unwrap_or(0),
        pacotes: m.get("pacotes").cloned().unwrap_or_default(),
        tentativas: m.get("tentativas").and_then(|v| v.parse().ok()).unwrap_or(0),
        remedidas: m.get("remedidas").and_then(|v| v.parse().ok()).unwrap_or(0),
        aceitar: m.get("aceitar").map(|v| v == "1").unwrap_or(false),
        sem_ponto: m.get("sem_ponto").cloned().unwrap_or_default(),
        voltou: m.get("voltou").cloned().filter(|s| !s.is_empty()),
    })
}

pub fn gravar_pendente(l: &Lugar, p: &Pendente) -> std::io::Result<()> {
    let mut s = String::from("# nula-guarda: atualização esperando ser medida no próximo boot\n");
    if let Some(n) = p.ponto {
        s += &format!("ponto={n}\n");
    }
    s += &format!("data={}\npacotes={}\ntentativas={}\nremedidas={}\n", p.data, p.pacotes.replace('\n', " "), p.tentativas, p.remedidas);
    if p.aceitar {
        s += "aceitar=1\n";
    }
    if !p.sem_ponto.is_empty() {
        s += &format!("sem_ponto={}\n", p.sem_ponto.replace('\n', " "));
    }
    if let Some(v) = &p.voltou {
        s += &format!("voltou={v}\n");
    }
    gravar(&l.arq("pendente"), &s)
}

pub fn apagar_pendente(l: &Lugar) {
    let _ = std::fs::remove_file(l.arq("pendente"));
}

/// (pkgver, data, motivo)
pub fn ler_recusados(l: &Lugar) -> Vec<(String, u64, String)> {
    std::fs::read_to_string(l.arq("recusados"))
        .unwrap_or_default()
        .lines()
        .filter_map(|x| {
            let mut c = x.splitn(3, '\t');
            Some((c.next()?.to_string(), c.next()?.parse().ok()?, c.next().unwrap_or("").to_string()))
        })
        .collect()
}

pub fn gravar_recusados(l: &Lugar, v: &[(String, u64, String)]) -> std::io::Result<()> {
    let s: String = v.iter().map(|(a, b, c)| format!("{a}\t{b}\t{c}\n")).collect();
    gravar(&l.arq("recusados"), &s)
}

pub fn evento(l: &Lugar, agora: u64, msg: &str) {
    let _ = acrescentar(&l.arq("eventos"), &format!("{agora}\t{}", msg.replace('\n', " ")));
}

/// nome de um pkgver do xbps: "mesa-24.1.2_1" -> "mesa"
pub fn nome_pkg(pkgver: &str) -> &str {
    let p = pkgver.trim_start_matches('-');
    match p.rfind('-') {
        Some(i) if p[i + 1..].contains('_') => &p[..i],
        _ => p,
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ida_e_volta_do_historico() {
        let d = std::env::temp_dir().join(format!("guarda-hist-{}", std::process::id()));
        let l = Lugar::novo(&d);
        let r = Registro {
            tipo: Tipo::Pos,
            m: Medicao { data: 5, boot_ms: 8000, ram_kb: 600_000, sessao_kb: 12, cpu_us: 1, arq_us: 2, proc_us: 3, faltou: vec!["a".into(), "b".into()] },
            ponto: Some(7),
            base: true,
        };
        gravar_historico(&l, &[r.clone()]).unwrap();
        assert_eq!(ler_historico(&l), vec![r]);
        let p = Pendente { ponto: Some(3), data: 9, pacotes: "mesa-1_1 -foo-2_1".into(), tentativas: 1, remedidas: 1, aceitar: true, sem_ponto: String::new(), voltou: Some("@.antes-9".into()) };
        gravar_pendente(&l, &p).unwrap();
        assert_eq!(ler_pendente(&l), Some(p));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn nomes() {
        assert_eq!(nome_pkg("mesa-24.1.2_1"), "mesa");
        assert_eq!(nome_pkg("linux6.6-6.6.30_1"), "linux6.6");
        assert_eq!(nome_pkg("-xdg-utils-1.2_3"), "xdg-utils");
        assert_eq!(nome_pkg("sem-versao"), "sem-versao");
    }

    #[test]
    fn conf_com_comentarios_e_virgula() {
        let d = std::env::temp_dir().join(format!("guarda-conf-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("c");
        std::fs::write(&p, "# oi\nram_pct = 7,5   # comentário\nremedir=nao\nram_min_mb=10\n").unwrap();
        let c = Conf::ler(&p);
        assert_eq!(c.lim.ram_pct, 7.5);
        assert!(!c.lim.remedir);
        assert_eq!(c.lim.ram_min_kb, 10 * 1024);
        assert_eq!(c.espera_s, 60);
        let _ = std::fs::remove_dir_all(d);
    }
}
