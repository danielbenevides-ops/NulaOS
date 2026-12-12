//! Leitura de /proc: árvore de processos, dono, RAM, swap.

use std::fs;

/// Raiz do /proc (os testes podem trocar com NULA_PAUSA_PROC).
pub fn proc_dir() -> String {
    std::env::var("NULA_PAUSA_PROC").unwrap_or_else(|_| "/proc".into())
}

/// Campo de /proc/meminfo em bytes (ex.: "MemAvailable").
pub fn meminfo(campo: &str) -> u64 {
    let s = fs::read_to_string(format!("{}/meminfo", proc_dir())).unwrap_or_default();
    for l in s.lines() {
        if let Some(r) = l.strip_prefix(campo) {
            if let Some(r) = r.strip_prefix(':') {
                let kb: u64 = r.split_whitespace().next().and_then(|x| x.parse().ok()).unwrap_or(0);
                return kb * 1024;
            }
        }
    }
    0
}

/// Swap livre em bytes (zram, zswap com swap em disco, ou partição).
pub fn swap_livre() -> u64 {
    meminfo("SwapFree")
}

/// RAM que os zram estão usando agora (3º campo do mm_stat: mem_used_total).
pub fn zram_ram() -> u64 {
    let mut t = 0;
    if let Ok(d) = fs::read_dir("/sys/block") {
        for e in d.flatten() {
            if e.file_name().to_string_lossy().starts_with("zram") {
                if let Ok(s) = fs::read_to_string(e.path().join("mm_stat")) {
                    t += s.split_whitespace().nth(2).and_then(|x| x.parse::<u64>().ok()).unwrap_or(0);
                }
            }
        }
    }
    t
}

/// Nome curto do processo (/proc/PID/comm).
pub fn nome(pid: i32) -> String {
    fs::read_to_string(format!("{}/{}/comm", proc_dir(), pid))
        .map(|s| s.trim_end().to_string())
        .unwrap_or_default()
}

/// PPID e estado (letra) a partir de /proc/PID/stat. O nome pode ter espaço e parêntese:
/// separa no último ')'.
pub fn stat(pid: i32) -> Option<(i32, char)> {
    let s = fs::read_to_string(format!("{}/{}/stat", proc_dir(), pid)).ok()?;
    let r = &s[s.rfind(')')? + 2..];
    let mut it = r.split_whitespace();
    let estado = it.next()?.chars().next()?;
    let ppid = it.next()?.parse().ok()?;
    Some((ppid, estado))
}

/// (uid real, uid efetivo) do processo.
pub fn uids(pid: i32) -> Option<(u32, u32)> {
    let s = fs::read_to_string(format!("{}/{}/status", proc_dir(), pid)).ok()?;
    let l = s.lines().find(|l| l.starts_with("Uid:"))?;
    let mut it = l[4..].split_whitespace().filter_map(|x| x.parse().ok());
    Some((it.next()?, it.next()?))
}

/// RSS em bytes (VmRSS). Thread de kernel não tem VmRSS: devolve None.
pub fn rss(pid: i32) -> Option<u64> {
    let s = fs::read_to_string(format!("{}/{}/status", proc_dir(), pid)).ok()?;
    let l = s.lines().find(|l| l.starts_with("VmRSS:"))?;
    let kb: u64 = l[6..].split_whitespace().next()?.parse().ok()?;
    Some(kb * 1024)
}

/// Todos os PIDs (só processos, não threads).
pub fn pids() -> Vec<i32> {
    let mut v = Vec::new();
    if let Ok(d) = fs::read_dir(proc_dir()) {
        for e in d.flatten() {
            if let Some(p) = e.file_name().to_str().and_then(|s| s.parse().ok()) {
                v.push(p);
            }
        }
    }
    v
}

/// O processo e todos os descendentes (ordem: pai antes dos filhos).
pub fn arvore(raiz: i32) -> Vec<i32> {
    let todos: Vec<(i32, i32)> = pids().into_iter().filter_map(|p| stat(p).map(|(pp, _)| (p, pp))).collect();
    let mut v = vec![raiz];
    let mut i = 0;
    while i < v.len() {
        let pai = v[i];
        for &(p, pp) in &todos {
            if pp == pai && !v.contains(&p) {
                v.push(p);
            }
        }
        i += 1;
    }
    v
}

/// Soma do RSS de uma lista de processos.
pub fn rss_total(pids: &[i32]) -> u64 {
    pids.iter().filter_map(|&p| rss(p)).sum()
}

/// "2,9 GB" / "640 MB" (vírgula decimal, como no Brasil).
pub fn tamanho(b: i64) -> String {
    let neg = if b < 0 { "-" } else { "" };
    let b = b.unsigned_abs() as f64;
    if b >= 1e9 {
        format!("{}{:.1} GB", neg, b / 1e9).replace('.', ",")
    } else {
        format!("{}{:.0} MB", neg, b / 1e6)
    }
}

/// Primeiro PID da lista de jogos do nula-gamer ("PID NOME" por linha). Com mais de um jogo,
/// fica com o que usa mais RAM.
pub fn jogo_atual(arquivo: &str) -> Option<(i32, String)> {
    let s = fs::read_to_string(arquivo).ok()?;
    s.lines()
        .filter_map(|l| {
            let (p, n) = l.split_once(' ').unwrap_or((l, ""));
            Some((p.trim().parse::<i32>().ok()?, n.to_string()))
        })
        .filter(|(p, _)| rss(*p).is_some())
        .max_by_key(|(p, _)| rss(*p).unwrap_or(0))
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn tamanho_br() {
        assert_eq!(tamanho(2_900_000_000), "2,9 GB");
        assert_eq!(tamanho(640_000_000), "640 MB");
        assert_eq!(tamanho(-1_500_000_000), "-1,5 GB");
    }
    #[test]
    fn arvore_do_proprio() {
        let eu = std::process::id() as i32;
        assert_eq!(arvore(eu)[0], eu);
        assert!(rss(eu).unwrap() > 0);
        assert_eq!(uids(eu).unwrap().0, unsafe { libc::getuid() });
    }
    #[test]
    fn lista_de_jogos() {
        let eu = std::process::id() as i32;
        let f = std::env::temp_dir().join(format!("jogos-teste-{eu}"));
        fs::write(&f, format!("999999999 sumiu\n{eu} meu jogo.exe\n")).unwrap();
        assert_eq!(jogo_atual(f.to_str().unwrap()), Some((eu, "meu jogo.exe".into())));
        fs::remove_file(f).ok();
    }
}
