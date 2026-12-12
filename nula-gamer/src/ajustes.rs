//! O que muda no sistema em cada modo, e o diário que guarda os valores originais
//! pra devolver tudo do jeito que estava (inclusive depois de um crash).

use crate::config::Config;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Modo {
    /// ninguém no PC: economia funda
    Ausente,
    Eco,
    /// usuário usando e a CPU/GPU com fila: resposta rápida
    Ativo,
    /// jogo aberto; o número é o nível de potência da GPU (0 leve .. 3 cheio)
    Jogo(u8),
}

impl Modo {
    pub fn nome(self) -> &'static str {
        match self {
            Modo::Ausente => "ausente",
            Modo::Eco => "eco",
            Modo::Ativo => "ativo",
            Modo::Jogo(_) => "jogo",
        }
    }
    pub fn eh_jogo(self) -> bool {
        matches!(self, Modo::Jogo(_))
    }
}

const NIVEL: &str = "power_dpm_force_performance_level";
const PERFIL: &str = "pp_power_profile_mode";

/// Raiz do /sys e /proc/sys (troca no teste pra um sysfs de mentira).
pub fn raiz() -> PathBuf {
    std::env::var_os("NULA_GAMER_RAIZ").map(PathBuf::from).unwrap_or_else(|| "/".into())
}

pub fn dir_run() -> PathBuf {
    std::env::var_os("NULA_GAMER_RUN").map(PathBuf::from).unwrap_or_else(|| "/run/nula-gamer".into())
}

fn sv() -> String {
    std::env::var("NULA_GAMER_SV").unwrap_or_else(|_| "sv".into())
}

pub fn r(p: &str) -> PathBuf {
    raiz().join(p.trim_start_matches('/'))
}

fn ler(p: &Path) -> Option<String> {
    fs::read_to_string(p).ok().map(|s| s.trim().to_string())
}

fn glob_dirs(base: &Path, prefixo: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(base)
        .map(|rd| {
            rd.flatten()
                .filter(|e| {
                    let n = e.file_name();
                    let n = n.to_string_lossy();
                    n.starts_with(prefixo)
                        && n[prefixo.len()..].chars().next().is_some_and(|c| c.is_ascii_digit())
                        && !n.contains('-')
                })
                .map(|e| e.path())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// O que achou de hardware ajustável.
#[derive(Debug, Default)]
pub struct Hardware {
    pub driver_cpu: String,
    pub cpufreq: Vec<PathBuf>,
    pub boost: Vec<PathBuf>,
    pub gpus: Vec<PathBuf>,
    pub limites: Vec<PathBuf>, // hwmon com power1_cap
}

impl Hardware {
    pub fn achar() -> Hardware {
        let mut h = Hardware::default();
        let cpu = r("/sys/devices/system/cpu");
        for d in glob_dirs(&cpu, "cpu") {
            let f = d.join("cpufreq");
            if f.join("scaling_governor").exists() || f.join("energy_performance_preference").exists() {
                h.cpufreq.push(f);
            }
        }
        if let Some(f) = h.cpufreq.first() {
            h.driver_cpu = ler(&f.join("scaling_driver")).unwrap_or_default();
        }
        let global = cpu.join("cpufreq/boost");
        if global.exists() {
            h.boost.push(global);
        } else {
            for p in glob_dirs(&cpu.join("cpufreq"), "policy") {
                if p.join("boost").exists() {
                    h.boost.push(p.join("boost"));
                }
            }
        }
        for card in glob_dirs(&r("/sys/class/drm"), "card") {
            let dev = card.join("device");
            if dev.join(NIVEL).exists() {
                for hw in glob_dirs(&dev.join("hwmon"), "hwmon") {
                    if hw.join("power1_cap").exists() {
                        h.limites.push(hw);
                    }
                }
                h.gpus.push(dev);
            }
        }
        h
    }

    pub fn descrever(&self) -> String {
        format!(
            "cpu: driver={} nucleos={} boost={} | gpu: {} placa(s), {} com limite de energia",
            if self.driver_cpu.is_empty() { "?" } else { &self.driver_cpu },
            self.cpufreq.len(),
            self.boost.len(),
            self.gpus.len(),
            self.limites.len()
        )
    }
}

/// Lê a tabela do pp_power_profile_mode: (índice atual, nome -> índice).
pub fn perfis_gpu(texto: &str) -> (Option<String>, BTreeMap<String, String>) {
    let mut atual = None;
    let mut m = BTreeMap::new();
    for l in texto.lines() {
        let mut t = l.split_whitespace();
        let (Some(i), Some(nome)) = (t.next(), t.next()) else { continue };
        if !i.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let tem_estrela = l.contains('*');
        let nome = nome.trim_end_matches(':').trim_end_matches('*').trim_end_matches(':').to_string();
        if tem_estrela {
            atual = Some(i.to_string());
        }
        m.insert(nome.to_ascii_uppercase(), i.to_string());
    }
    (atual, m)
}

#[derive(Debug, Clone)]
enum Passo {
    Escrever(PathBuf, String),
    /// precisa do nível em "manual" antes de escrever o perfil
    Perfil { nivel: PathBuf, perfil: PathBuf, idx: String },
}

pub struct Ajustes {
    pub hw: Hardware,
    /// caminho -> valor original (antes do daemon mexer)
    originais: BTreeMap<PathBuf, String>,
    servicos: Vec<String>,
    erros_vistos: std::collections::HashSet<PathBuf>,
    /// núcleo do barulho: arquivos que mudam quando o jogo e o sistema ficam separados
    pub separacao: Vec<(PathBuf, String)>,
    pub separado: bool,
}

fn arq_diario() -> PathBuf {
    dir_run().join("originais")
}

impl Ajustes {
    pub fn novo() -> Ajustes {
        Ajustes {
            hw: Hardware::achar(),
            originais: BTreeMap::new(),
            servicos: vec![],
            erros_vistos: Default::default(),
            separacao: vec![],
            separado: false,
        }
    }

    fn salvar(&self) {
        let mut s = String::new();
        for (p, v) in &self.originais {
            s.push_str(&format!("A\t{}\t{}\n", p.display(), v));
        }
        for sv in &self.servicos {
            s.push_str(&format!("S\t{}\n", sv));
        }
        let tmp = dir_run().join("originais.tmp");
        if fs::write(&tmp, s).is_ok() {
            fs::rename(&tmp, arq_diario()).ok();
        }
    }

    /// Se sobrou diário de uma execução que morreu, carrega pra restaurar.
    pub fn carregar_diario(&mut self) -> bool {
        let Ok(t) = fs::read_to_string(arq_diario()) else { return false };
        for l in t.lines() {
            let c: Vec<&str> = l.splitn(3, '\t').collect();
            match c.as_slice() {
                ["A", p, v] => {
                    self.originais.insert(PathBuf::from(p), v.to_string());
                }
                ["S", n] => self.servicos.push(n.to_string()),
                _ => {}
            }
        }
        true
    }

    fn lembrar(&mut self, p: &Path) {
        if self.originais.contains_key(p) {
            return;
        }
        let v = if p.file_name().is_some_and(|n| n == PERFIL) {
            fs::read_to_string(p).ok().and_then(|t| perfis_gpu(&t).0)
        } else {
            ler(p)
        };
        if let Some(v) = v {
            self.originais.insert(p.to_path_buf(), v);
            self.salvar();
        }
    }

    fn escrever(&mut self, p: &Path, v: &str, log: &mut Vec<String>) -> bool {
        self.lembrar(p);
        if ler(p).as_deref() == Some(v) && p.file_name().is_none_or(|n| n != PERFIL) {
            return true;
        }
        match fs::write(p, v) {
            Ok(_) => {
                self.erros_vistos.remove(p);
                true
            }
            Err(e) => {
                if self.erros_vistos.insert(p.to_path_buf()) {
                    log.push(format!("não deu pra escrever {} em {}: {}", v, p.display(), e));
                }
                false
            }
        }
    }

    /// valor desejado ou, se a config deixou vazio, o original guardado
    fn alvo(&self, p: &Path, quero: &str) -> Option<String> {
        if !quero.is_empty() {
            Some(quero.to_string())
        } else {
            self.originais.get(p).cloned()
        }
    }

    fn plano(&self, m: Modo, c: &Config) -> Vec<Passo> {
        let mut v = vec![];
        let jogo = m.eh_jogo();
        let pf = c.perfil(m);
        // CPU: com amd-pstate ativo mexe no EPP; senão no governor
        for f in &self.hw.cpufreq {
            let epp = f.join("energy_performance_preference");
            if epp.exists() {
                if let Some(x) = self.alvo(&epp, pf.epp) {
                    v.push(Passo::Escrever(epp, x));
                }
            } else {
                let g = f.join("scaling_governor");
                let q = pf.governor;
                let disp = ler(&f.join("scaling_available_governors")).unwrap_or_default();
                let q = if q.is_empty() || disp.split_whitespace().any(|x| x == q) { q } else { "" };
                if let Some(x) = self.alvo(&g, q) {
                    v.push(Passo::Escrever(g, x));
                }
            }
        }
        for b in &self.hw.boost {
            let q = pf.boost.map(|x| if x { "1" } else { "0" }).unwrap_or("");
            if let Some(x) = self.alvo(b, q) {
                v.push(Passo::Escrever(b.clone(), x));
            }
        }
        // GPU
        for g in &self.hw.gpus {
            let nivel = g.join(NIVEL);
            let perfil = g.join(PERFIL);
            let qp = pf.gpu_perfil;
            if perfil.exists() {
                let idx = if qp.is_empty() {
                    self.originais.get(&perfil).cloned()
                } else {
                    let tab = fs::read_to_string(&perfil).unwrap_or_default();
                    perfis_gpu(&tab).1.get(&qp.to_ascii_uppercase()).cloned()
                };
                if let Some(idx) = idx {
                    v.push(Passo::Perfil { nivel: nivel.clone(), perfil, idx });
                }
            }
            let qn = pf.gpu_nivel;
            if let Some(x) = self.alvo(&nivel, qn) {
                v.push(Passo::Escrever(nivel, x));
            }
        }
        for hw in &self.hw.limites {
            let cap = hw.join("power1_cap");
            let pct = pf.gpu_limite;
            let q = if pct == 0 {
                String::new()
            } else {
                let base = ler(&hw.join("power1_cap_default"))
                    .or_else(|| ler(&hw.join("power1_cap_max")))
                    .and_then(|s| s.parse::<u64>().ok());
                let min = ler(&hw.join("power1_cap_min")).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
                base.map(|b| (b * pct as u64 / 100).max(min).to_string()).unwrap_or_default()
            };
            if let Some(x) = self.alvo(&cap, &q) {
                v.push(Passo::Escrever(cap, x));
            }
        }
        // sysctl e arquivos extras: no jogo aplica, no eco volta o original
        let mut extra: Vec<(PathBuf, String)> = c
            .sysctl_jogo
            .iter()
            .map(|(k, x)| (r(&format!("/proc/sys/{}", k.replace('.', "/"))), x.clone()))
            .collect();
        extra.extend(c.arquivos_jogo.iter().map(|(p, x)| (r(p), x.clone())));
        let sep = jogo && self.separado;
        for (p, x) in extra
            .into_iter()
            .map(|(p, x)| (p, x, jogo))
            .chain(self.separacao.iter().map(|(p, x)| (p.clone(), x.clone(), sep)))
            .map(|(p, x, liga)| (p, if liga { x } else { String::new() }))
        {
            if !p.exists() {
                continue;
            }
            let q = x;
            if let Some(x) = self.alvo(&p, &q) {
                v.push(Passo::Escrever(p, x));
            }
        }
        v
    }

    pub fn aplicar(&mut self, m: Modo, c: &Config) -> Vec<String> {
        let mut log = vec![];
        for passo in self.plano(m, c) {
            match passo {
                Passo::Escrever(p, x) => {
                    self.escrever(&p, &x, &mut log);
                }
                Passo::Perfil { nivel, perfil, idx } => {
                    self.lembrar(&perfil);
                    let atual = fs::read_to_string(&perfil).ok().and_then(|t| perfis_gpu(&t).0);
                    if atual.as_deref() != Some(idx.as_str()) {
                        self.escrever(&nivel, "manual", &mut log);
                        self.escrever(&perfil, &idx, &mut log);
                    }
                }
            }
        }
        // serviços de fundo
        if m.eh_jogo() {
            for s in c.pausar_servicos.clone() {
                if self.servicos.contains(&s) {
                    continue;
                }
                let st = Command::new(sv()).args(["status", &s]).output();
                if st.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).starts_with("run:")) {
                    if Command::new(sv()).args(["down", &s]).status().is_ok_and(|x| x.success()) {
                        self.servicos.push(s);
                        self.salvar();
                    }
                }
            }
        } else {
            self.voltar_servicos(&mut log);
        }
        log
    }

    fn voltar_servicos(&mut self, log: &mut Vec<String>) {
        for s in std::mem::take(&mut self.servicos) {
            if !Command::new(sv()).args(["up", &s]).status().is_ok_and(|x| x.success()) {
                log.push(format!("não consegui religar o serviço {}", s));
            }
        }
        self.salvar();
    }

    /// Devolve tudo pros valores de antes e apaga o diário.
    pub fn restaurar(&mut self) -> Vec<String> {
        let mut log = vec![];
        let orig = std::mem::take(&mut self.originais);
        // perfis da GPU primeiro (com o nível em manual), o nível volta depois
        for (p, v) in orig.iter().filter(|(p, _)| p.file_name().is_some_and(|n| n == PERFIL)) {
            let nivel = p.with_file_name(NIVEL);
            let _ = fs::write(&nivel, "manual");
            if let Err(e) = fs::write(p, v) {
                log.push(format!("restaurar {}: {}", p.display(), e));
            }
        }
        for (p, v) in orig.iter().filter(|(p, _)| p.file_name().is_none_or(|n| n != PERFIL)) {
            if ler(p).as_deref() != Some(v.as_str()) {
                if let Err(e) = fs::write(p, v) {
                    log.push(format!("restaurar {}: {}", p.display(), e));
                }
            }
        }
        self.voltar_servicos(&mut log);
        fs::remove_file(arq_diario()).ok();
        log
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn tabela_polaris() {
        // formato do smu7 (Polaris) no kernel
        let t = "NUM        MODE_NAME     SCLK_UP_HYST   SCLK_DOWN_HYST SCLK_ACTIVE_LEVEL     MCLK_UP_HYST   MCLK_DOWN_HYST MCLK_ACTIVE_LEVEL\n  0   BOOTUP_DEFAULT:        -                -                -                -                -                -\n  1   3D_FULL_SCREEN *:        0              100               30                0              100               10\n  2     POWER_SAVING:       10                0               30                -                -                -\n  3            VIDEO:        -                -                -               10               16               31\n  4               VR:        0               11               50                0              100               10\n  5          COMPUTE:        0                5               30                -                -                -\n  6           CUSTOM:        -                -                -                -                -                -\n";
        let (a, m) = perfis_gpu(t);
        assert_eq!(a.as_deref(), Some("1"));
        assert_eq!(m.get("POWER_SAVING").map(|s| s.as_str()), Some("2"));
        assert_eq!(m.get("3D_FULL_SCREEN").map(|s| s.as_str()), Some("1"));
        assert_eq!(m.len(), 7);
    }
}
