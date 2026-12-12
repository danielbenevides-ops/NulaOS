//! Núcleo do barulho: no jogo, o sistema e os programas de fundo do usuário ficam no último
//! núcleo físico (5,11 no Ryzen 5 4600G) e o jogo fica com o resto. Só liga sozinho quando tem
//! CPU de fundo de verdade (navegador, compilação, sincronização); sem barulho, o jogo fica com tudo.
//!
//! Prender só o barulho não basta (medido: o jogo solto ainda cai no núcleo do barulho e o quadro
//! espera por ele), então os dois lados ganham afinidade.
//!
//! Desfazer não precisa de lista: toda thread com a máscara exata do barulho (ou do jogo) volta pra
//! todas as CPUs. Assim os filhos criados no meio também voltam, e o `restaurar` funciona depois de um crash.

use crate::ajustes::r;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

/// /proc de verdade (o NULA_GAMER_PROC do teste é só pro fdinfo de GPU de mentira)
pub fn raiz_proc() -> PathBuf {
    "/proc".into()
}

/// "0-4,6-10" -> [0,1,2,3,4,6,...]
pub fn lista_cpus(s: &str) -> Vec<usize> {
    let mut v = vec![];
    for parte in s.trim().split(',').filter(|x| !x.is_empty()) {
        match parte.split_once('-') {
            Some((a, b)) => {
                if let (Ok(a), Ok(b)) = (a.trim().parse::<usize>(), b.trim().parse::<usize>()) {
                    v.extend(a..=b);
                }
            }
            None => {
                if let Ok(x) = parte.trim().parse() {
                    v.push(x);
                }
            }
        }
    }
    v.sort();
    v.dedup();
    v
}

pub fn texto_cpus(v: &[usize]) -> String {
    v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",")
}

/// máscara em hex como o /sys/devices/virtual/workqueue/cpumask quer (5,11 -> "820")
pub fn mascara_hex(v: &[usize]) -> String {
    let max = v.iter().copied().max().unwrap_or(0);
    let mut palavras = vec![0u32; max / 32 + 1];
    for &c in v {
        palavras[c / 32] |= 1 << (c % 32);
    }
    let mut s = format!("{:x}", palavras.last().unwrap());
    for p in palavras.iter().rev().skip(1) {
        s.push_str(&format!(",{:08x}", p));
    }
    s
}

fn conjunto(v: &[usize]) -> libc::cpu_set_t {
    unsafe {
        let mut c: libc::cpu_set_t = std::mem::zeroed();
        for &x in v {
            libc::CPU_SET(x, &mut c);
        }
        c
    }
}

fn afinidade(tid: i32) -> Option<Vec<usize>> {
    unsafe {
        let mut c: libc::cpu_set_t = std::mem::zeroed();
        if libc::sched_getaffinity(tid, std::mem::size_of::<libc::cpu_set_t>(), &mut c) != 0 {
            return None;
        }
        Some((0..libc::CPU_SETSIZE as usize).filter(|&i| libc::CPU_ISSET(i, &c)).collect())
    }
}

fn por_afinidade(tid: i32, v: &[usize]) -> bool {
    let c = conjunto(v);
    unsafe { libc::sched_setaffinity(tid, std::mem::size_of::<libc::cpu_set_t>(), &c) == 0 }
}

pub fn threads(pid: i32) -> Vec<i32> {
    fs::read_dir(raiz_proc().join(format!("{}/task", pid)))
        .map(|rd| rd.flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect())
        .unwrap_or_else(|_| vec![pid])
}

fn pids() -> Vec<i32> {
    fs::read_dir(raiz_proc())
        .map(|rd| rd.flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect())
        .unwrap_or_default()
}

/// (uid real, nome) do processo; None pra thread de kernel ou processo que já saiu
pub fn dono(pid: i32) -> Option<(u32, String)> {
    let st = fs::read_to_string(raiz_proc().join(format!("{}/status", pid))).ok()?;
    let mut uid = None;
    let mut nome = String::new();
    let mut kthread = false;
    for l in st.lines() {
        if let Some(x) = l.strip_prefix("Name:") {
            nome = x.trim().to_string();
        } else if let Some(x) = l.strip_prefix("Uid:") {
            uid = x.split_whitespace().next().and_then(|u| u.parse().ok());
        } else if let Some(x) = l.strip_prefix("Kthread:") {
            kthread = x.trim() == "1";
        }
    }
    if kthread || nome.starts_with("kworker") {
        return None;
    }
    // thread de kernel não tem cmdline
    if fs::metadata(raiz_proc().join(format!("{}/exe", pid))).is_err()
        && fs::read(raiz_proc().join(format!("{}/cmdline", pid))).map(|c| c.is_empty()).unwrap_or(true)
    {
        return None;
    }
    Some((uid?, nome))
}

/// uid a partir do qual o processo é "do usuário" (no teste dá pra baixar)
pub fn uid_min() -> u32 {
    std::env::var("NULA_GAMER_UID_MIN").ok().and_then(|s| s.parse().ok()).unwrap_or(1000)
}

/// soma de jiffies ocupados e totais de /proc/stat
fn cpu_total() -> Option<(u64, u64)> {
    let s = fs::read_to_string(raiz_proc().join("stat")).ok()?;
    let l = s.lines().next()?;
    let v: Vec<u64> = l.split_whitespace().skip(1).filter_map(|x| x.parse().ok()).collect();
    if v.len() < 5 {
        return None;
    }
    let total: u64 = v.iter().take(8).sum();
    let ocioso = v[3] + v[4];
    Some((total - ocioso, total))
}

/// utime+stime de um processo (todas as threads), em jiffies
pub fn cpu_proc(pid: i32) -> Option<u64> {
    let s = fs::read_to_string(raiz_proc().join(format!("{}/stat", pid))).ok()?;
    let depois = &s[s.rfind(')')? + 2..];
    let v: Vec<&str> = depois.split_whitespace().collect();
    Some(v.get(11)?.parse::<u64>().ok()? + v.get(12)?.parse::<u64>().ok()?)
}

pub struct Nucleos {
    pub todas: Vec<usize>,
    pub ruido: Vec<usize>,
    pub jogo: Vec<usize>,
    pub separado: bool,
    /// (ocupado, total, cpu dos jogos) na última amostra
    ultimo: Option<(u64, u64, u64)>,
    pub fundo_pct: f32,
    /// média móvel de ~5 s: um pico de meio segundo não reinicia a janela de juntar
    fundo_suave: f32,
    alto_desde: Option<Instant>,
    /// início da janela abaixo de `liga`, com soma e contagem das amostras
    baixo_desde: Option<(Instant, f32, u32)>,
}

impl Nucleos {
    pub fn achar() -> Nucleos {
        let todas = fs::read_to_string(r("/sys/devices/system/cpu/online")).map(|s| lista_cpus(&s)).unwrap_or_default();
        let ultima = todas.last().copied();
        let mut ruido = ultima
            .and_then(|c| fs::read_to_string(r(&format!("/sys/devices/system/cpu/cpu{}/topology/thread_siblings_list", c))).ok())
            .map(|s| lista_cpus(&s))
            .unwrap_or_else(|| ultima.into_iter().collect());
        ruido.retain(|c| todas.contains(c));
        let jogo: Vec<usize> = todas.iter().copied().filter(|c| !ruido.contains(c)).collect();
        Nucleos { todas, ruido, jogo, separado: false, ultimo: None, fundo_pct: 0.0, fundo_suave: 0.0, alto_desde: None, baixo_desde: None }
    }

    /// dá pra separar? (com menos de 4 CPUs, tirar uma pro barulho custa mais do que ganha)
    pub fn possivel(&self) -> bool {
        self.todas.len() >= 4 && !self.ruido.is_empty() && !self.jogo.is_empty()
    }

    pub fn descrever(&self) -> String {
        format!("nucleos: jogo={} barulho={}", texto_cpus(&self.jogo), texto_cpus(&self.ruido))
    }

    /// Mede a CPU de fundo (tudo menos os jogos, em % da CPU toda) e decide se separa.
    /// Liga depois de 5 s acima de `liga`; desliga depois de 30 s abaixo de `desliga`.
    pub fn decidir(&mut self, modo_cfg: &str, liga: f32, desliga: f32, jogos: &[i32]) -> bool {
        // a CPU do próprio nula-gamer não conta como barulho de fundo
        let eu = cpu_proc(std::process::id() as i32).unwrap_or(0);
        let cpu_jogos: u64 = jogos.iter().filter_map(|&p| cpu_proc(p)).sum::<u64>() + eu;
        if let Some((oc, tot)) = cpu_total() {
            if let Some((oc0, tot0, j0)) = self.ultimo {
                let dt = tot.saturating_sub(tot0).max(1) as f32;
                let fundo = oc.saturating_sub(oc0).saturating_sub(cpu_jogos.saturating_sub(j0));
                self.fundo_pct = 100.0 * fundo as f32 / dt;
                self.fundo_suave = 0.9 * self.fundo_suave + 0.1 * self.fundo_pct;
            }
            self.ultimo = Some((oc, tot, cpu_jogos));
        }
        let quer = match modo_cfg {
            "nao" => false,
            "sempre" => true,
            _ => {
                let agora = Instant::now();
                // separado: só uma carga que dura (média de ~5 s) cancela a janela de juntar
                let alto = if self.separado { self.fundo_suave >= liga } else { self.fundo_pct >= liga };
                if alto {
                    self.baixo_desde = None;
                    let d = *self.alto_desde.get_or_insert(agora);
                    self.separado || agora.duration_since(d).as_secs_f32() >= 5.0
                } else {
                    // abaixo de `liga`: junta quando a MÉDIA dos últimos 30 s ficar abaixo de `desliga`,
                    // assim um pico curto (abrir uma aba, um cron) não reinicia a contagem
                    self.alto_desde = None;
                    if !self.separado {
                        self.baixo_desde = None;
                        false
                    } else {
                        let (d, soma, n) = self.baixo_desde.get_or_insert((agora, 0.0, 0));
                        *soma += self.fundo_pct;
                        *n += 1;
                        if agora.duration_since(*d).as_secs_f32() < 30.0 {
                            true
                        } else if *soma / (*n as f32) < desliga {
                            self.baixo_desde = None;
                            false
                        } else {
                            // média ainda alta: começa outra janela
                            self.baixo_desde = Some((agora, 0.0, 0));
                            true
                        }
                    }
                }
            }
        };
        quer && self.possivel()
    }

    pub fn zerar_medida(&mut self) {
        self.ultimo = None;
        self.alto_desde = None;
        self.baixo_desde = None;
        self.fundo_pct = 0.0;
        self.fundo_suave = 0.0;
    }

    /// threads do jogo nas CPUs do jogo
    pub fn prender_jogo(&self, pid: i32) {
        for t in threads(pid) {
            por_afinidade(t, &self.jogo);
        }
    }

    /// manda um processo do usuário pro núcleo do barulho (só se ele estava solto em todas as CPUs)
    pub fn prender_fundo(&self, pid: i32, jogos: &[i32], isentos: &[String]) -> bool {
        if jogos.contains(&pid) || pid == std::process::id() as i32 {
            return false;
        }
        let Some((uid, nome)) = dono(pid) else { return false };
        if uid < uid_min() || nome.to_ascii_lowercase().ends_with(".exe") || nome.contains("wine") {
            return false;
        }
        if isentos.iter().any(|i| nome == *i || (i.len() >= 15 && nome.starts_with(&i[..15]))) {
            return false;
        }
        let mut mexeu = false;
        for t in threads(pid) {
            if afinidade(t).is_some_and(|a| a == self.todas) {
                mexeu |= por_afinidade(t, &self.ruido);
            }
        }
        mexeu
    }

    pub fn separar(&mut self, jogos: &[i32], isentos: &[String]) -> usize {
        self.separado = true;
        for &j in jogos {
            self.prender_jogo(j);
        }
        pids().into_iter().filter(|&p| self.prender_fundo(p, jogos, isentos)).count()
    }

    /// devolve todas as CPUs pra quem tem a máscara exata do barulho ou do jogo
    pub fn juntar(&mut self) -> usize {
        self.separado = false;
        soltar(&self.todas, &[&self.ruido, &self.jogo])
    }
}

fn soltar(todas: &[usize], mascaras: &[&Vec<usize>]) -> usize {
    let mut n = 0;
    for p in pids() {
        for t in threads(p) {
            if afinidade(t).is_some_and(|a| mascaras.iter().any(|m| **m == a)) && por_afinidade(t, todas) {
                n += 1;
            }
        }
    }
    n
}

/// Pro `nula-gamer restaurar` depois de um crash: solta quem ficou preso.
pub fn restaurar() -> usize {
    let n = Nucleos::achar();
    if !n.possivel() {
        return 0;
    }
    soltar(&n.todas, &[&n.ruido, &n.jogo])
}

/// Arquivos que a separação muda (com o diário do daemon): workqueues sem dono e IRQs de disco
/// vão pro núcleo do barulho. GPU e USB ficam onde estão, perto do jogo.
pub fn arquivos(n: &Nucleos) -> Vec<(PathBuf, String)> {
    let mut v = vec![];
    let wq = r("/sys/devices/virtual/workqueue/cpumask");
    if wq.exists() {
        v.push((wq, mascara_hex(&n.ruido)));
    }
    if let Ok(t) = fs::read_to_string(r("/proc/interrupts")) {
        for l in t.lines() {
            let baixo = l.to_ascii_lowercase();
            if !(baixo.contains("nvme") || baixo.contains("ahci")) {
                continue;
            }
            if let Some(irq) = l.split(':').next().and_then(|x| x.trim().parse::<u32>().ok()) {
                let p = r(&format!("/proc/irq/{}/smp_affinity_list", irq));
                if p.exists() {
                    v.push((p, texto_cpus(&n.ruido)));
                }
            }
        }
    }
    v
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn cpus() {
        assert_eq!(lista_cpus("0-4,6-10"), vec![0, 1, 2, 3, 4, 6, 7, 8, 9, 10]);
        assert_eq!(lista_cpus("5,11\n"), vec![5, 11]);
        assert_eq!(mascara_hex(&[5, 11]), "820");
        assert_eq!(mascara_hex(&[3]), "8");
        assert_eq!(mascara_hex(&[0, 40]), "100,00000001");
    }
}
