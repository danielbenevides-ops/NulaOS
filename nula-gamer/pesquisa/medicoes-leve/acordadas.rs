// Protótipo do "nula-gamer acordadas": lista quem mais acorda a CPU, lendo /proc/*/task/*/status
// (voluntary_ctxt_switches + nonvoluntary) em duas amostras. Mede o custo de uma varredura.
use std::{collections::HashMap, fs, time::{Duration, Instant}};
fn varre() -> HashMap<u32,(String,u64)> {
    let mut m = HashMap::new();
    for e in fs::read_dir("/proc").unwrap().flatten() {
        let Ok(pid) = e.file_name().to_string_lossy().parse::<u32>() else { continue };
        let Ok(tasks) = fs::read_dir(format!("/proc/{pid}/task")) else { continue };
        let mut tot = 0u64; let mut nome = String::new();
        for t in tasks.flatten() {
            let Ok(s) = fs::read_to_string(t.path().join("status")) else { continue };
            for l in s.lines() {
                if nome.is_empty() && l.starts_with("Name:") { nome = l[5..].trim().to_string(); }
                if l.starts_with("voluntary_ctxt_switches:") || l.starts_with("nonvoluntary_ctxt_switches:") {
                    tot += l.split_whitespace().nth(1).and_then(|x| x.parse().ok()).unwrap_or(0);
                }
            }
        }
        m.insert(pid, (nome, tot));
    }
    m
}
fn main() {
    let janela: u64 = std::env::args().nth(1).and_then(|x| x.parse().ok()).unwrap_or(10);
    let t = Instant::now(); let a = varre(); let custo = t.elapsed();
    std::thread::sleep(Duration::from_secs(janela));
    let b = varre();
    let mut v: Vec<_> = b.iter().filter_map(|(p,(n,x))| a.get(p).map(|(_,y)| (x.saturating_sub(*y) as f64 / janela as f64, *p, n.clone()))).collect();
    v.sort_by(|x,y| y.0.partial_cmp(&x.0).unwrap());
    println!("processos={} custo_de_uma_varredura={:.2} ms", a.len(), custo.as_secs_f64()*1e3);
    for (r,p,n) in v.iter().take(8) { println!("{r:8.1}/s  {p:>7}  {n}"); }
}
