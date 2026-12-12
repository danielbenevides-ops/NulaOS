//! Leitura do estado do sistema: /proc/meminfo, /proc/vmstat, PSI, zram e zswap.

use serde::Serialize;
use std::fs;

pub fn ler(caminho: &str) -> String {
    fs::read_to_string(caminho).unwrap_or_default()
}

/// Campo de /proc/meminfo em KiB (0 se não existir).
pub fn meminfo() -> std::collections::HashMap<String, u64> {
    let mut m = std::collections::HashMap::new();
    for l in ler("/proc/meminfo").lines() {
        let mut p = l.split_whitespace();
        if let (Some(k), Some(v)) = (p.next(), p.next()) {
            if let Ok(v) = v.parse() {
                m.insert(k.trim_end_matches(':').to_string(), v);
            }
        }
    }
    m
}

pub fn vmstat(campo: &str) -> u64 {
    for l in ler("/proc/vmstat").lines() {
        let mut p = l.split_whitespace();
        if p.next() == Some(campo) {
            return p.next().and_then(|v| v.parse().ok()).unwrap_or(0);
        }
    }
    0
}

/// PSI de memória: (some total µs, full total µs).
pub fn psi_mem() -> (u64, u64) {
    let mut s = (0, 0);
    for l in ler("/proc/pressure/memory").lines() {
        let tot = l
            .split_whitespace()
            .find_map(|x| x.strip_prefix("total="))
            .and_then(|x| x.parse().ok())
            .unwrap_or(0);
        if l.starts_with("some") {
            s.0 = tot
        } else if l.starts_with("full") {
            s.1 = tot
        }
    }
    s
}

/// PSI de memória "full" avg10 (%): quanto do tempo, nos últimos 10 s, todo mundo ficou esperando memória.
pub fn psi_full_avg10() -> f64 {
    ler("/proc/pressure/memory")
        .lines()
        .find(|l| l.starts_with("full"))
        .and_then(|l| l.split_whitespace().find_map(|x| x.strip_prefix("avg10=")).and_then(|x| x.parse().ok()))
        .unwrap_or(0.0)
}

#[derive(Serialize, Default, Clone, Debug)]
pub struct Compressao {
    /// zram: dados originais e comprimidos (MiB)
    pub zram_orig_mib: f64,
    pub zram_compr_mib: f64,
    pub zram_usado_mib: f64,
    /// zswap: tamanho do pool e quanto ele guarda (MiB), do /proc/meminfo
    pub zswap_pool_mib: f64,
    pub zswap_guardado_mib: f64,
    /// páginas que o zswap mandou pro disco
    pub zswap_escritas_disco: u64,
}

pub fn compressao() -> Compressao {
    let mut c = Compressao::default();
    let mm = ler("/sys/block/zram0/mm_stat");
    let v: Vec<f64> = mm.split_whitespace().filter_map(|x| x.parse().ok()).collect();
    if v.len() >= 3 {
        c.zram_orig_mib = v[0] / 1048576.0;
        c.zram_compr_mib = v[1] / 1048576.0;
        c.zram_usado_mib = v[2] / 1048576.0;
    }
    let m = meminfo();
    c.zswap_pool_mib = *m.get("Zswap").unwrap_or(&0) as f64 / 1024.0;
    c.zswap_guardado_mib = *m.get("Zswapped").unwrap_or(&0) as f64 / 1024.0;
    c.zswap_escritas_disco = vmstat("zswpwb");
    c
}

/// Como a memória está configurada agora (pra anotar junto do resultado).
#[derive(Serialize, Default, Clone, Debug)]
pub struct Config {
    pub kernel: String,
    pub swaps: Vec<String>,
    pub zram_alg: String,
    pub zswap_ligado: String,
    pub zswap_compressor: String,
    pub zswap_pool_max_pct: String,
    pub zswap_shrinker: String,
    pub swappiness: String,
    pub page_cluster: String,
    pub mem_total_mib: u64,
    pub matador: String,
}

fn param(p: &str) -> String {
    ler(p).trim().to_string()
}

pub fn config() -> Config {
    let alg = param("/sys/block/zram0/comp_algorithm");
    let alg = alg
        .split_whitespace()
        .find(|x| x.starts_with('['))
        .map(|x| x.trim_matches(|c| c == '[' || c == ']').to_string())
        .unwrap_or(alg);
    Config {
        kernel: param("/proc/sys/kernel/osrelease"),
        swaps: ler("/proc/swaps")
            .lines()
            .skip(1)
            .map(|l| l.split_whitespace().take(5).collect::<Vec<_>>().join(" "))
            .collect(),
        zram_alg: alg,
        zswap_ligado: param("/sys/module/zswap/parameters/enabled"),
        zswap_compressor: param("/sys/module/zswap/parameters/compressor"),
        zswap_pool_max_pct: param("/sys/module/zswap/parameters/max_pool_percent"),
        zswap_shrinker: param("/sys/module/zswap/parameters/shrinker_enabled"),
        swappiness: param("/proc/sys/vm/swappiness"),
        page_cluster: param("/proc/sys/vm/page-cluster"),
        mem_total_mib: meminfo().get("MemTotal").copied().unwrap_or(0) / 1024,
        matador: matador(),
    }
}

/// Qual matador de OOM está rodando (pelo nome do processo).
pub fn matador() -> String {
    let mut achados = vec![];
    if let Ok(d) = fs::read_dir("/proc") {
        for e in d.flatten() {
            let n = e.file_name();
            let n = n.to_string_lossy();
            if !n.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            let c = param(&format!("/proc/{n}/comm"));
            if ["earlyoom", "nula-oom", "bustd", "nohang", "systemd-oomd"].contains(&c.as_str()) && !achados.contains(&c) {
                achados.push(c);
            }
        }
    }
    if achados.is_empty() {
        "nenhum (OOM do kernel)".into()
    } else {
        achados.join("+")
    }
}

/// PSS e RSS de um processo (KiB), de smaps_rollup.
pub fn pss_rss(pid: &str) -> Option<(u64, u64)> {
    let s = fs::read_to_string(format!("/proc/{pid}/smaps_rollup")).ok()?;
    let (mut pss, mut rss) = (0, 0);
    for l in s.lines() {
        let mut p = l.split_whitespace();
        match p.next() {
            Some("Pss:") => pss = p.next()?.parse().ok()?,
            Some("Rss:") => rss = p.next()?.parse().ok()?,
            _ => {}
        }
    }
    Some((pss, rss))
}

/// Tempo de CPU somado de /proc/stat: (ocupado, total) em ticks.
pub fn cpu_ticks() -> (u64, u64) {
    let s = ler("/proc/stat");
    let l = s.lines().next().unwrap_or("");
    let v: Vec<u64> = l.split_whitespace().skip(1).filter_map(|x| x.parse().ok()).collect();
    let total: u64 = v.iter().sum();
    let ocioso = v.get(3).copied().unwrap_or(0) + v.get(4).copied().unwrap_or(0);
    (total - ocioso, total)
}

pub fn agora_ms(inicio: std::time::Instant) -> f64 {
    inicio.elapsed().as_secs_f64() * 1000.0
}

pub fn percentil(v: &[f64], p: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let i = ((p / 100.0) * (s.len() - 1) as f64).round() as usize;
    s[i.min(s.len() - 1)]
}

pub fn r1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}
