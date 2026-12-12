// Medidor do teste de boot: espera os N serviços + agetty existirem, imprime os tempos de partida
// (starttime de /proc/PID/stat, igual pra qualquer init), espera 3 s, mede RAM e desliga.
use std::fs;
fn ticks() -> f64 { unsafe { libc::sysconf(libc::_SC_CLK_TCK) as f64 } }
fn stat(pid: &str) -> Option<(String, i64, u64)> {
    let s = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let a = s.find('(')?; let b = s.rfind(')')?;
    let comm = s[a + 1..b].to_string();
    let f: Vec<&str> = s[b + 2..].split(' ').collect();
    Some((comm, f[1].parse().ok()?, f[19].parse().ok()?))
}
fn pids() -> Vec<String> {
    fs::read_dir("/proc").map(|d| d.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.bytes().all(|b| b.is_ascii_digit())).collect()).unwrap_or_default()
}
fn kb(campo: &str, arq: &str) -> u64 {
    fs::read_to_string(arq).ok().and_then(|t| t.lines().find(|l| l.starts_with(campo))
        .and_then(|l| l.split_whitespace().nth(1)?.parse().ok())).unwrap_or(0)
}
fn uptime_ms() -> u64 {
    let t = fs::read_to_string("/proc/uptime").unwrap_or_default();
    (t.split_whitespace().next().unwrap_or("0").parse::<f64>().unwrap_or(0.0) * 1000.0) as u64
}
fn main() {
    let n: usize = std::env::args().nth(1).and_then(|x| x.parse().ok()).unwrap_or(20);
    let sem_getty = std::env::args().nth(2).as_deref() == Some("semgetty");
    let tk = ticks();
    let ms = |t: u64| (t as f64 * 1000.0 / tk) as u64;
    let (mut getty, mut todos);
    let inicio = uptime_ms();
    loop {
        let mut vistos = vec![0u64; n + 1];
        getty = 0; todos = 0;
        for p in pids() {
            if let Some((comm, _, st)) = stat(&p) {
                if comm == "agetty" { getty = ms(st); }
                if let Some(k) = comm.strip_prefix("servico").and_then(|k| k.parse::<usize>().ok()) {
                    if k >= 1 && k <= n { vistos[k] = ms(st); }
                }
            }
        }
        if sem_getty && getty == 0 { getty = 1; }
        if getty > 0 && vistos[1..].iter().all(|&v| v > 0) {
            todos = *vistos[1..].iter().max().unwrap();
            todos = todos.max(getty);
            break;
        }
        if uptime_ms() - inicio > 120_000 { println!("NULIT-MED erro=timeout getty={getty}"); break; }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let env1 = fs::read("/proc/1/environ").unwrap_or_default();
    let pid1: u64 = String::from_utf8_lossy(&env1).split('\0').find_map(|e| e.strip_prefix("T0_MS=").and_then(|v| v.parse().ok())).unwrap_or(0);
    std::thread::sleep(std::time::Duration::from_secs(3));
    // RAM: usada no sistema e PSS de tudo que não é carga de teste nem thread do kernel
    let usada = kb("MemTotal:", "/proc/meminfo") - kb("MemAvailable:", "/proc/meminfo");
    let eu = std::process::id().to_string();
    let (mut pss_init, mut nproc, mut nomes) = (0u64, 0u32, Vec::new());
    for p in pids() {
        if p == eu { continue; }
        if let Some((comm, ppid, _)) = stat(&p) {
            if p == "2" || ppid == 2 { continue; }
            nproc += 1;
            if comm == "agetty" || comm.starts_with("servico") { continue; }
            let pss = kb("Pss:", &format!("/proc/{p}/smaps_rollup"));
            pss_init += pss;
            nomes.push(format!("{comm}:{pss}"));
        }
    }
    let rss1 = kb("VmRSS:", "/proc/1/status");
    println!("NULIT-MED pid1_ms={pid1} getty_ms={getty} todos_ms={todos} ram_usada_kb={usada} pss_init_kb={pss_init} pid1_rss_kb={rss1} procs={nproc} detalhe={}", nomes.join(","));
    if sem_getty {
        let _ = fs::write("/medidor.txt", format!("NULIT-MED pid1_ms={pid1} todos_ms={todos} ram_usada_kb={usada} pss_init_kb={pss_init} pid1_rss_kb={rss1}\n"));
    }
    unsafe { libc::sync(); libc::reboot(libc::RB_POWER_OFF); }
}
