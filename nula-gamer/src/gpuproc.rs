//! Quanto da GPU cada processo usa, pelo fdinfo do DRM (o mesmo que o nvtop/gputop lê).
//!
//! Todo processo com a GPU aberta tem um fd apontando pra /dev/dri/renderD* ou card*.
//! Em /proc/<pid>/fdinfo/<fd> o amdgpu escreve `drm-engine-gfx: <ns>` (tempo ocupado
//! nesse motor). Duas leituras separadas por Δt dão a fatia: Δns / Δt.
//! Vídeo vai pro motor `dec`/`enc`, não pro `gfx`: navegador tocando vídeo não vira jogo.
//!
//! Isso é caro de varrer (readlink em todo fd de todo processo), então o daemon só
//! varre quando a GPU no geral está ocupada e ainda não tem jogo detectado.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

pub fn raiz_proc() -> PathBuf {
    std::env::var_os("NULA_GAMER_PROC").map(PathBuf::from).unwrap_or_else(|| "/proc".into())
}

/// Soma de ns em gfx+compute de todos os clientes DRM do processo (sem contar o mesmo cliente 2x).
pub fn uso_ns(pid: i32) -> Option<u64> {
    let base = raiz_proc().join(pid.to_string());
    let rd = fs::read_dir(base.join("fd")).ok()?;
    let mut clientes = HashSet::new();
    let mut total = 0u64;
    let mut achou = false;
    for e in rd.flatten() {
        let Ok(alvo) = fs::read_link(e.path()) else { continue };
        if !alvo.as_os_str().to_string_lossy().starts_with("/dev/dri/") {
            continue;
        }
        let Ok(info) = fs::read_to_string(base.join("fdinfo").join(e.file_name())) else { continue };
        let mut id = None;
        let mut ns = 0u64;
        for l in info.lines() {
            let Some((k, v)) = l.split_once(':') else { continue };
            let v = v.trim();
            match k {
                "drm-client-id" => id = v.parse::<u64>().ok(),
                "drm-engine-gfx" | "drm-engine-compute" => {
                    ns += v.trim_end_matches("ns").trim().parse::<u64>().unwrap_or(0)
                }
                _ => {}
            }
        }
        achou = true;
        if id.is_none_or(|i| clientes.insert(i)) {
            total += ns;
        }
    }
    achou.then_some(total)
}

pub fn comm(pid: i32) -> String {
    fs::read_to_string(raiz_proc().join(pid.to_string()).join("comm")).unwrap_or_default().trim().to_string()
}

fn pids() -> Vec<i32> {
    fs::read_dir(raiz_proc())
        .map(|rd| rd.flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect())
        .unwrap_or_default()
}

#[derive(Default)]
pub struct GpuProc {
    ant: HashMap<i32, (u64, Instant)>,
    quentes: HashMap<i32, u8>,
}

impl GpuProc {
    /// Fatia (%) de um pid desde a última leitura dele.
    pub fn fatia(&mut self, pid: i32) -> Option<f32> {
        let ns = uso_ns(pid)?;
        let agora = Instant::now();
        let r = self.ant.get(&pid).map(|(n0, t0)| {
            let dt = agora.duration_since(*t0).as_nanos().max(1) as f64;
            // o contador pode dar uma recuada (doc do DRM): trata como zero
            (ns.saturating_sub(*n0) as f64 / dt * 100.0) as f32
        });
        self.ant.insert(pid, (ns, agora));
        r
    }

    /// Varre todos os processos com GPU aberta; devolve (pid, fatia, nome) de quem passou
    /// do limiar em `precisa` varreduras seguidas.
    pub fn varrer(&mut self, limiar: f32, precisa: u8, ignorar: &[String]) -> Vec<(i32, f32, String)> {
        let mut achados = vec![];
        let mut vivos = HashSet::new();
        for pid in pids() {
            let Some(f) = self.fatia_ou_base(pid) else { continue };
            vivos.insert(pid);
            let Some(f) = f else { continue };
            if f >= limiar {
                let nome = comm(pid);
                if ignorar.iter().any(|i| i == &nome) {
                    continue;
                }
                let q = self.quentes.entry(pid).or_insert(0);
                *q += 1;
                if *q >= precisa {
                    achados.push((pid, f, nome));
                }
            } else {
                self.quentes.remove(&pid);
            }
        }
        self.ant.retain(|p, _| vivos.contains(p));
        self.quentes.retain(|p, _| vivos.contains(p));
        achados
    }

    /// None = não usa GPU; Some(None) = primeira leitura (sem Δ ainda); Some(Some(f)) = fatia
    fn fatia_ou_base(&mut self, pid: i32) -> Option<Option<f32>> {
        let tinha = self.ant.contains_key(&pid);
        let f = self.fatia(pid);
        if f.is_none() && !tinha && !self.ant.contains_key(&pid) {
            return None;
        }
        Some(f)
    }

    pub fn esquecer(&mut self) {
        self.ant.clear();
        self.quentes.clear();
    }
}
