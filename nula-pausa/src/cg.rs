//! cgroup v2: congelar (cgroup.freeze) e mandar a memória embora (memory.reclaim).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Onde o cgroup2 está montado (/sys/fs/cgroup no unificado, /sys/fs/cgroup/unified no
/// híbrido). NULA_PAUSA_CGROUP troca (testes).
pub fn montagem() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("NULA_PAUSA_CGROUP") {
        return Some(p.into());
    }
    let s = fs::read_to_string("/proc/self/mountinfo").ok()?;
    for l in s.lines() {
        // ... ponto_de_montagem ... - tipo origem opções
        let Some((a, b)) = l.split_once(" - ") else { continue };
        if b.split_whitespace().next() == Some("cgroup2") {
            return a.split_whitespace().nth(4).map(PathBuf::from);
        }
    }
    None
}

/// O controlador memory está no v2? (no híbrido ele fica no v1 e aqui vem falso)
pub fn tem_memory(raiz: &Path) -> bool {
    fs::read_to_string(raiz.join("cgroup.controllers"))
        .map(|s| s.split_whitespace().any(|c| c == "memory"))
        .unwrap_or(false)
}

pub fn base(raiz: &Path) -> PathBuf {
    raiz.join("nula-pausa")
}

/// Cria <raiz>/nula-pausa/<nome> com memory ligado (se der). Devolve o caminho.
pub fn criar(raiz: &Path, nome: &str) -> std::io::Result<PathBuf> {
    let b = base(raiz);
    if tem_memory(raiz) {
        // liga memory pros filhos da raiz e da nossa pasta (sem processo dentro: pode)
        let _ = fs::write(raiz.join("cgroup.subtree_control"), "+memory");
    }
    fs::create_dir_all(&b)?;
    if tem_memory(raiz) {
        let _ = fs::write(b.join("cgroup.subtree_control"), "+memory");
    }
    let c = b.join(nome);
    if !c.exists() {
        fs::create_dir(&c)?;
    }
    Ok(c)
}

/// cgroup v2 atual do processo, relativo à raiz ("/user/1000"). Linha "0::/caminho".
pub fn do_processo(pid: i32) -> Option<String> {
    let s = fs::read_to_string(format!("{}/{}/cgroup", crate::sistema::proc_dir(), pid)).ok()?;
    s.lines().find_map(|l| l.strip_prefix("0::").map(|x| x.to_string()))
}

/// Move o processo (com todas as threads) pro cgroup.
pub fn mover(cg: &Path, pid: i32) -> bool {
    fs::write(cg.join("cgroup.procs"), pid.to_string()).is_ok()
}

pub fn procs(cg: &Path) -> Vec<i32> {
    fs::read_to_string(cg.join("cgroup.procs"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.trim().parse().ok())
        .collect()
}

/// Congela (true) ou descongela e espera o kernel confirmar em cgroup.events.
pub fn congelar(cg: &Path, sim: bool, espera: Duration) -> bool {
    if fs::write(cg.join("cgroup.freeze"), if sim { "1" } else { "0" }).is_err() {
        return false;
    }
    let alvo = if sim { "frozen 1" } else { "frozen 0" };
    let t = Instant::now();
    loop {
        if fs::read_to_string(cg.join("cgroup.events")).map(|s| s.lines().any(|l| l == alvo)).unwrap_or(false) {
            return true;
        }
        if t.elapsed() > espera {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub fn congelado(cg: &Path) -> bool {
    fs::read_to_string(cg.join("cgroup.events")).map(|s| s.lines().any(|l| l == "frozen 1")).unwrap_or(false)
}

pub fn memoria(cg: &Path) -> u64 {
    fs::read_to_string(cg.join("memory.current")).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0)
}

/// memory.reclaim em `threads` escritores ao mesmo tempo, cada um pedindo um pedaço.
/// O kernel devolve EAGAIN quando não consegue tudo: normal, a gente mede depois.
pub fn recuperar(cg: &Path, threads: usize) {
    let atual = memoria(cg);
    if atual == 0 || !cg.join("memory.reclaim").exists() {
        return;
    }
    let n = threads.max(1);
    let parte = (atual / n as u64).max(1 << 20);
    std::thread::scope(|s| {
        for _ in 0..n {
            s.spawn(|| {
                let _ = fs::write(cg.join("memory.reclaim"), parte.to_string());
            });
        }
    });
}

/// Apaga um cgroup vazio (não faz nada se ainda tiver processo).
pub fn apagar(cg: &Path) {
    let _ = fs::remove_dir(cg);
}
