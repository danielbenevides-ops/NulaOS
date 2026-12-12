//! Serviços de fundo gastando menos:
//! - folga de timer grande (10 ms) nos `servicos_fundo` fora do jogo: o kernel junta os despertares
//!   (medido: −28% de acordadas com 20 ms, −9% com 5 ms); no jogo volta ao padrão.
//! - memória fria: processo que não usou CPU nos últimos N minutos ganha MADV_COLD na memória anônima
//!   (vai pro fim da fila; nada sai da RAM até ela apertar, e aí sai ele e não o jogo).
//! - no ausente, MADV_PAGEOUT nos `servicos_fundo`: manda pro zram já (medido: +1,15 a 1,3 GB livres
//!   com 2 GiB parados), pago quando ninguém está usando o PC.
//!
//! Nunca toca no jogo, no compositor, no áudio nem no próprio daemon.

use crate::nucleos::{cpu_proc, dono, threads};
use std::collections::HashMap;
use std::fs;

pub const MADV_COLD: i32 = 20;
pub const MADV_PAGEOUT: i32 = 21;

fn pids() -> Vec<i32> {
    fs::read_dir("/proc")
        .map(|rd| rd.flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect())
        .unwrap_or_default()
}

fn casa(nome: &str, lista: &[String]) -> bool {
    lista.iter().any(|i| nome == i || (i.len() >= 15 && nome.starts_with(&i[..15])))
}

/// folga em todas as threads do processo (0 = volta ao padrão do processo).
/// O arquivo só existe em /proc/<id>/ (não em task/<tid>/), e /proc/<tid>/ funciona pra thread também.
pub fn folga(pid: i32, ns: u64) -> bool {
    let mut ok = false;
    for t in threads(pid) {
        ok |= fs::write(format!("/proc/{}/timerslack_ns", t), ns.to_string()).is_ok();
    }
    ok
}

/// processos cujo nome está na lista
pub fn achar(lista: &[String]) -> Vec<i32> {
    if lista.is_empty() {
        return vec![];
    }
    pids().into_iter().filter(|&p| dono(p).is_some_and(|(_, n)| casa(&n, lista))).collect()
}

/// regiões anônimas privadas graváveis (heap, stack, mmap anônimo) de /proc/PID/maps
fn regioes(pid: i32) -> Vec<(usize, usize)> {
    let Ok(t) = fs::read_to_string(format!("/proc/{}/maps", pid)) else { return vec![] };
    let mut v = vec![];
    for l in t.lines() {
        let c: Vec<&str> = l.split_whitespace().collect();
        if c.len() < 5 {
            continue;
        }
        let perm = c[1].as_bytes();
        if perm.len() < 4 || perm[1] != b'w' || perm[3] != b'p' {
            continue;
        }
        let nome = c.get(5).copied().unwrap_or("");
        if c[4] != "0" || (nome.starts_with('[') && nome != "[heap]" && nome != "[stack]") {
            continue;
        }
        if let Some((a, b)) = c[0].split_once('-') {
            if let (Ok(a), Ok(b)) = (usize::from_str_radix(a, 16), usize::from_str_radix(b, 16)) {
                v.push((a, b - a));
            }
        }
    }
    v
}

/// process_madvise na memória anônima do processo; devolve quantos bytes o kernel aceitou
pub fn aconselhar(pid: i32, conselho: i32) -> u64 {
    let pidfd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) } as i32;
    if pidfd < 0 {
        return 0;
    }
    let mut total = 0u64;
    // uma região por chamada: uma região travada (mlock) dá EINVAL e não pode derrubar as outras
    for (a, n) in regioes(pid) {
        let iov = libc::iovec { iov_base: a as *mut libc::c_void, iov_len: n };
        let r = unsafe { libc::syscall(libc::SYS_process_madvise, pidfd, &iov as *const libc::iovec, 1usize, conselho, 0u32) };
        if r > 0 {
            total += r as u64;
        }
    }
    unsafe { libc::close(pidfd) };
    total
}

/// memória anônima residente do processo, em bytes
pub fn rss_anon(pid: i32) -> u64 {
    fs::read_to_string(format!("/proc/{}/status", pid))
        .ok()
        .and_then(|t| t.lines().find(|l| l.starts_with("RssAnon:")).and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok()))
        .map(|kb| kb * 1024)
        .unwrap_or(0)
}

#[derive(Default)]
pub struct Fundo {
    /// pid -> (cpu da última passada, já está frio)
    vistos: HashMap<i32, (u64, bool)>,
}

impl Fundo {
    /// Uma passada (a cada `memoria_fria_min`): quem não gastou CPU desde a passada anterior fica frio.
    /// Devolve (processos, bytes).
    /// Só programas do usuário (uid >= NULA_GAMER_UID_MIN) e os `servicos_fundo`: daemons do sistema ficam quietos.
    /// Devolve quantos esfriou e quanto deles estava de fato na RAM (RssAnon).
    pub fn passada(&mut self, poupar: &[i32], isentos: &[String], servicos: &[String]) -> (usize, u64) {
        let uid_min = crate::nucleos::uid_min();
        let eu = std::process::id() as i32;
        let mut novos = HashMap::new();
        let (mut n, mut bytes) = (0, 0u64);
        for p in pids() {
            if p == eu || poupar.contains(&p) {
                continue;
            }
            let Some((uid, nome)) = dono(p) else { continue };
            if casa(&nome, isentos) || (uid < uid_min && !casa(&nome, servicos)) {
                continue;
            }
            let Some(cpu) = cpu_proc(p) else { continue };
            let (frio_antes, parado) = match self.vistos.get(&p) {
                Some(&(c0, f)) => (f, c0 == cpu),
                None => (false, false),
            };
            let frio = parado && {
                if !frio_antes {
                    if aconselhar(p, MADV_COLD) > 0 {
                        n += 1;
                        bytes += rss_anon(p);
                    }
                }
                true
            };
            novos.insert(p, (cpu, frio));
        }
        self.vistos = novos;
        (n, bytes)
    }
}
