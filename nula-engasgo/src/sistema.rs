//! Leituras do /proc e coisas pequenas do sistema (relógio, hora local).

use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::os::unix::fs::FileExt;

pub fn mono_ns() -> u64 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    ts.tv_sec as u64 * 1_000_000_000 + ts.tv_nsec as u64
}

pub fn agora_epoch() -> i64 {
    unsafe { libc::time(std::ptr::null_mut()) as i64 }
}

/// epoch -> "dd/mm HH:MM:SS" no fuso local
pub fn hora_local(epoch: i64, com_data: bool) -> String {
    let t = epoch as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&t, &mut tm) };
    if com_data {
        format!("{:02}/{:02} {:02}:{:02}:{:02}", tm.tm_mday, tm.tm_mon + 1, tm.tm_hour, tm.tm_min, tm.tm_sec)
    } else {
        format!("{:02}:{:02}:{:02}", tm.tm_hour, tm.tm_min, tm.tm_sec)
    }
}

/// campos do /proc/PID/stat depois do ")" (índice 0 = estado, campo 3 do man)
pub fn stat_campos(t: &str) -> Option<Vec<&str>> {
    let fim = t.rfind(')')?;
    Some(t[fim + 1..].split_whitespace().collect())
}

pub struct Stat {
    pub ppid: u32,
    pub flags: u64,
    pub majflt: u64,
}

pub fn parse_stat(t: &str) -> Option<Stat> {
    let c = stat_campos(t)?;
    // c[0]=estado(3) c[1]=ppid(4) ... c[6]=flags(9) c[9]=majflt(12)
    Some(Stat { ppid: c.get(1)?.parse().ok()?, flags: c.get(6)?.parse().ok()?, majflt: c.get(9)?.parse().ok()? })
}

pub fn stat(pid: u32) -> Option<Stat> {
    parse_stat(&fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)
}

pub fn comm(pid: u32) -> Option<String> {
    fs::read_to_string(format!("/proc/{pid}/comm")).ok().map(|s| s.trim_end().to_string())
}

const PF_KTHREAD: u64 = 0x0020_0000;

pub fn e_kernel(pid: u32) -> Option<bool> {
    stat(pid).map(|s| s.flags & PF_KTHREAD != 0)
}

/// sem /proc (o processo já morreu), adivinha pelo nome
pub fn parece_kernel(nome: &str) -> bool {
    const P: &[&str] = &["kworker/", "ksoftirqd/", "irq/", "kswapd", "kcompactd", "migration/", "rcu_", "khugepaged", "jbd2/", "kthreadd", "writeback", "kblockd", "watchdog/", "cpuhp/", "idle_inject/"];
    P.iter().any(|p| nome.starts_with(p))
}

/// "kworker/2:1H-events" -> "kworker"; "irq/45-amdgpu" -> "irq/amdgpu"
pub fn nome_kernel(nome: &str) -> String {
    if let Some(r) = nome.strip_prefix("irq/") {
        let sem_num = r.split_once('-').map(|x| x.1).unwrap_or(r);
        return format!("irq/{sem_num}");
    }
    nome.split('/').next().unwrap_or(nome).to_string()
}

pub fn threads(pid: u32) -> Vec<u32> {
    let Ok(d) = fs::read_dir(format!("/proc/{pid}/task")) else { return vec![] };
    d.filter_map(|e| e.ok()?.file_name().to_str()?.parse().ok()).collect()
}

pub fn pids() -> Vec<u32> {
    let Ok(d) = fs::read_dir("/proc") else { return vec![] };
    d.filter_map(|e| e.ok()?.file_name().to_str()?.parse().ok()).collect()
}

pub fn existe(pid: u32) -> bool {
    fs::metadata(format!("/proc/{pid}")).is_ok()
}

/// "some avg10=.. total=123" -> 123 (µs)
pub fn parse_psi_some(t: &str) -> Option<u64> {
    let l = t.lines().find(|l| l.starts_with("some"))?;
    l.split_whitespace().find_map(|p| p.strip_prefix("total=")?.parse().ok())
}

/// arquivo do /proc lido de novo a cada vez com pread (sem abrir/fechar)
pub struct Leitor {
    f: Option<fs::File>,
    buf: Vec<u8>,
}

impl Leitor {
    pub fn abrir(caminho: &str) -> Leitor {
        Leitor { f: fs::File::open(caminho).ok(), buf: vec![0; 512] }
    }
    pub fn ler(&mut self) -> Option<&str> {
        let f = self.f.as_ref()?;
        let n = f.read_at(&mut self.buf, 0).ok()?;
        std::str::from_utf8(&self.buf[..n]).ok()
    }
}

/// serviços runit rodando: pid -> nome
pub fn servicos_runit() -> HashMap<u32, String> {
    let mut m = HashMap::new();
    for base in ["/var/service", "/run/runit/service", "/etc/service"] {
        let Ok(d) = fs::read_dir(base) else { continue };
        for e in d.flatten() {
            let nome = e.file_name().to_string_lossy().into_owned();
            if let Ok(t) = fs::read_to_string(e.path().join("supervise/pid")) {
                if let Ok(p) = t.trim().parse::<u32>() {
                    m.entry(p).or_insert(nome);
                }
            }
        }
    }
    m
}

/// sobe a árvore de pais até achar um serviço runit
pub fn servico_de(pid: u32, servicos: &HashMap<u32, String>) -> Option<String> {
    let mut p = pid;
    for _ in 0..32 {
        if let Some(n) = servicos.get(&p) {
            return Some(n.clone());
        }
        if p <= 1 {
            return None;
        }
        p = stat(p)?.ppid;
    }
    None
}

/// dono e sessão gráfica do processo (pra mandar notify-send como o usuário)
pub struct Sessao {
    pub uid: u32,
    pub gid: u32,
    pub env: Vec<(String, String)>,
}

pub fn sessao_de(pid: u32) -> Option<Sessao> {
    let st = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let campo = |n: &str| -> Option<u32> { st.lines().find(|l| l.starts_with(n))?.split_whitespace().nth(1)?.parse().ok() };
    let uid = campo("Uid:")?;
    let gid = campo("Gid:")?;
    let mut env = Vec::new();
    let mut raw = Vec::new();
    fs::File::open(format!("/proc/{pid}/environ")).ok()?.read_to_end(&mut raw).ok()?;
    for kv in raw.split(|&b| b == 0) {
        let s = String::from_utf8_lossy(kv);
        if let Some((k, v)) = s.split_once('=') {
            if matches!(k, "DBUS_SESSION_BUS_ADDRESS" | "XDG_RUNTIME_DIR" | "DISPLAY" | "WAYLAND_DISPLAY" | "HOME" | "LANG") {
                env.push((k.to_string(), v.to_string()));
            }
        }
    }
    Some(Sessao { uid, gid, env })
}

pub fn no_path(prog: &str) -> Option<String> {
    let path = std::env::var("PATH").unwrap_or_else(|_| "/usr/local/bin:/usr/bin:/bin".into());
    path.split(':').map(|d| format!("{d}/{prog}")).find(|c| fs::metadata(c).is_ok())
}

/// grava de forma atômica (tmp + rename)
pub fn gravar(caminho: &str, texto: &str) -> std::io::Result<()> {
    let tmp = format!("{caminho}.tmp");
    fs::write(&tmp, texto)?;
    fs::rename(&tmp, caminho)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn stat_com_nome_esquisito() {
        let t = "1234 (meu jogo (x) 2) R 1 1234 1234 0 -1 4194560 100 0 7 0 50 10 0 0 20 0 30 0 1000 1000000 500";
        let s = parse_stat(t).unwrap();
        assert_eq!(s.ppid, 1);
        assert_eq!(s.flags, 4194560);
        assert_eq!(s.majflt, 7);
    }

    #[test]
    fn psi() {
        let t = "some avg10=0.14 avg60=0.28 avg300=0.54 total=3387067\nfull avg10=0.14 avg60=0.27 avg300=0.53 total=3348204\n";
        assert_eq!(parse_psi_some(t), Some(3387067));
    }

    #[test]
    fn nomes_do_kernel() {
        assert_eq!(nome_kernel("kworker/2:1H-events_highpri"), "kworker");
        assert_eq!(nome_kernel("irq/45-amdgpu"), "irq/amdgpu");
        assert!(parece_kernel("ksoftirqd/3"));
        assert!(!parece_kernel("tracker-miner-f"));
    }
}
