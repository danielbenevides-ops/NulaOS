//! boot, repouso, abrir e comparar.

use crate::sistema::{self as s, percentil, r1};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

// ---------------------------------------------------------------- boot

#[derive(Serialize)]
pub struct Boot {
    /// do kernel começar até ele chamar o init (s)
    pub kernel_s: Option<f64>,
    /// do init até agora (s): rode no fim do boot ou no autostart da sessão
    pub espaco_usuario_s: Option<f64>,
    /// tempo desde o kernel começar (s), de /proc/uptime
    pub total_s: f64,
    /// firmware/UEFI não é visível sem systemd-boot; fica de fora
    pub marcador_kernel: String,
    pub kernel: String,
}

/// Lê /dev/kmsg sem bloquear e acha o instante em que o kernel chamou o init.
fn kernel_ate_init() -> Option<(f64, String)> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open("/dev/kmsg").ok()?;
    let mut buf = vec![0u8; 8192];
    let marcas = ["Run /sbin/init as init process", "Run /init as init process", "Run /usr/lib/systemd/systemd", "Freeing unused kernel image"];
    let mut achado: Option<(f64, String)> = None;
    for _ in 0..200_000 {
        match f.read(&mut buf) {
            Ok(n) if n > 0 => {
                let l = String::from_utf8_lossy(&buf[..n]);
                // formato: pri,seq,ts_us,flags;mensagem
                let (cab, msg) = match l.split_once(';') {
                    Some(x) => x,
                    None => continue,
                };
                let ts: f64 = cab.split(',').nth(2).and_then(|x| x.parse().ok()).unwrap_or(0.0);
                for (i, m) in marcas.iter().enumerate() {
                    if msg.contains(m) {
                        // "Run ... init" vale mais que "Freeing unused kernel image"
                        if achado.is_none() || i < 3 {
                            achado = Some((ts / 1e6, m.to_string()));
                        }
                    }
                }
            }
            _ => break,
        }
    }
    achado
}

pub fn boot(registrar: Option<&str>) {
    let up: f64 = s::ler("/proc/uptime").split_whitespace().next().and_then(|x| x.parse().ok()).unwrap_or(0.0);
    let k = kernel_ate_init();
    let b = Boot {
        kernel_s: k.as_ref().map(|x| r1(x.0 * 100.0) / 100.0),
        espaco_usuario_s: k.as_ref().map(|x| r1((up - x.0) * 100.0) / 100.0),
        total_s: r1(up * 100.0) / 100.0,
        marcador_kernel: k.map(|x| x.1).unwrap_or_else(|| "não achei no /dev/kmsg (rode como root logo depois do boot)".into()),
        kernel: s::config().kernel,
    };
    let linha = serde_json::to_string(&b).unwrap();
    if let Some(arq) = registrar {
        use std::io::Write;
        if let Some(d) = std::path::Path::new(arq).parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(arq).expect("abrir registro");
        writeln!(f, "{linha}").unwrap();
    }
    println!("{}", serde_json::to_string_pretty(&b).unwrap());
}

// ---------------------------------------------------------------- repouso

#[derive(Serialize)]
pub struct Processo {
    nome: String,
    pid: u32,
    pss_mib: f64,
}

#[derive(Serialize)]
pub struct Repouso {
    rotulo: String,
    janela_s: f64,
    /// MemTotal - MemAvailable (o que o "free" chama de usado, mais ou menos)
    usada_mib: f64,
    anonima_mib: f64,
    cache_mib: f64,
    pss_processos_mib: f64,
    swap_usada_mib: f64,
    processos: usize,
    cpu_pct: f64,
    psi_some_pct: f64,
    maiores: Vec<Processo>,
    config: s::Config,
}

fn processos() -> Vec<Processo> {
    let mut v = vec![];
    if let Ok(d) = std::fs::read_dir("/proc") {
        for e in d.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if !n.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            if let Some((pss, _)) = s::pss_rss(&n) {
                if pss == 0 {
                    continue; // thread do kernel
                }
                v.push(Processo { nome: s::ler(&format!("/proc/{n}/comm")).trim().into(), pid: n.parse().unwrap_or(0), pss_mib: r1(pss as f64 / 1024.0) });
            }
        }
    }
    v.sort_by(|a, b| b.pss_mib.partial_cmp(&a.pss_mib).unwrap());
    v
}

pub fn repouso(esperar: f64, janela: f64, rotulo: &str, saida: Option<&str>) {
    std::thread::sleep(Duration::from_secs_f64(esperar));
    let c0 = s::cpu_ticks();
    let p0 = s::psi_mem();
    let t0 = Instant::now();
    let (mut usada, mut anon, mut cache, mut swap, mut n) = (0.0, 0.0, 0.0, 0.0, 0.0);
    while t0.elapsed().as_secs_f64() < janela.max(0.5) {
        let m = s::meminfo();
        let g = |k: &str| *m.get(k).unwrap_or(&0) as f64 / 1024.0;
        usada += g("MemTotal") - g("MemAvailable");
        anon += g("AnonPages");
        cache += g("Cached");
        swap += g("SwapTotal") - g("SwapFree");
        n += 1.0;
        std::thread::sleep(Duration::from_millis(500));
    }
    let dt = t0.elapsed().as_secs_f64();
    let c1 = s::cpu_ticks();
    let p1 = s::psi_mem();
    let ps = processos();
    let r = Repouso {
        rotulo: rotulo.into(),
        janela_s: r1(dt),
        usada_mib: r1(usada / n),
        anonima_mib: r1(anon / n),
        cache_mib: r1(cache / n),
        pss_processos_mib: r1(ps.iter().map(|p| p.pss_mib).sum()),
        swap_usada_mib: r1(swap / n),
        processos: ps.len(),
        cpu_pct: r1((c1.0 - c0.0) as f64 / ((c1.1 - c0.1).max(1)) as f64 * 100.0),
        psi_some_pct: r1((p1.0 - p0.0) as f64 / 10.0 / (dt * 1000.0)),
        maiores: ps.into_iter().take(10).collect(),
        config: s::config(),
    };
    gravar(&r, saida);
}

// ---------------------------------------------------------------- abrir

#[derive(Serialize)]
pub struct Abrir {
    rotulo: String,
    comando: String,
    frio: bool,
    vezes: usize,
    min_ms: f64,
    p50_ms: f64,
    p95_ms: f64,
    max_ms: f64,
    falhas: usize,
}

/// Abre `cmd` n vezes. Sem `pronto`, mede até o programa sair. Com `pronto`,
/// mede até o comando `pronto` (rodado via sh a cada 10 ms) dar certo e
/// depois fecha o programa: ex. `--pronto 'niri msg -j windows | grep -q firefox'`.
pub fn abrir(cmd: &[String], n: usize, frio: bool, pronto: Option<&str>, limite: f64, rotulo: &str, saida: Option<&str>) {
    let mut ts = vec![];
    let mut falhas = 0;
    for _ in 0..n {
        if frio {
            unsafe { libc::sync() };
            if std::fs::write("/proc/sys/vm/drop_caches", "3").is_err() {
                eprintln!("nula-bench: --frio precisa de root (drop_caches)");
                std::process::exit(1);
            }
        }
        let t = Instant::now();
        let mut ch = match Command::new(&cmd[0]).args(&cmd[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
            Ok(c) => c,
            Err(e) => {
                eprintln!("nula-bench: não deu pra abrir {}: {e}", cmd[0]);
                std::process::exit(1);
            }
        };
        let ok = match pronto {
            None => loop {
                if let Ok(Some(st)) = ch.try_wait() {
                    break (st.success(), t.elapsed().as_secs_f64() * 1000.0);
                }
                if t.elapsed().as_secs_f64() > limite {
                    let _ = ch.kill();
                    let _ = ch.wait();
                    break (false, 0.0);
                }
                std::thread::sleep(Duration::from_micros(200));
            },
            Some(p) => {
                let r = loop {
                    if Command::new("sh").arg("-c").arg(p).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false) {
                        break true;
                    }
                    if t.elapsed().as_secs_f64() > limite {
                        break false;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                };
                let ms = t.elapsed().as_secs_f64() * 1000.0;
                let _ = ch.kill();
                let _ = ch.wait();
                std::thread::sleep(Duration::from_millis(300));
                (r, ms)
            }
        };
        let (ok, ms) = ok;
        if ok {
            ts.push(ms)
        } else {
            falhas += 1
        }
    }
    let r = Abrir {
        rotulo: rotulo.into(),
        comando: cmd.join(" "),
        frio,
        vezes: n,
        min_ms: r1(ts.iter().cloned().fold(f64::MAX, f64::min).min(1e9)),
        p50_ms: r1(percentil(&ts, 50.0)),
        p95_ms: r1(percentil(&ts, 95.0)),
        max_ms: r1(ts.iter().cloned().fold(0.0, f64::max)),
        falhas,
    };
    gravar(&r, saida);
}

pub fn gravar<T: Serialize>(r: &T, saida: Option<&str>) {
    if let Some(arq) = saida {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(arq).expect("abrir saída");
        writeln!(f, "{}", serde_json::to_string(r).unwrap()).unwrap();
    }
    println!("{}", serde_json::to_string_pretty(r).unwrap());
}

// ---------------------------------------------------------------- comparar

/// Junta resultados (um JSON por linha) por rótulo+cenário e mostra a mediana
/// das repetições numa tabela em markdown.
pub fn comparar(arquivos: &[String], campos: Option<&str>) {
    let padrao = "quadro_p99_ms,quadro_max_ms,quadros_engasgados_pct,abrir_p99_ms,abrir_max_ms,psi_full_pct,maior_congelamento_ms,comilao_pico_mib,reacao_ms,jogo_morreu,fundo_mortos,travou,morreu_ao_abrir";
    let campos: Vec<&str> = campos.unwrap_or(padrao).split(',').collect();
    let mut grupos: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for a in arquivos {
        for l in s::ler(a).lines() {
            if let Ok(v) = serde_json::from_str::<Value>(l) {
                let k = format!(
                    "{} | {}",
                    v.get("cenario").and_then(|x| x.as_str()).unwrap_or("-"),
                    v.get("rotulo").and_then(|x| x.as_str()).unwrap_or("-")
                );
                grupos.entry(k).or_default().push(v);
            }
        }
    }
    println!("| cenário | rótulo | n | {} |", campos.join(" | "));
    println!("|{}", "---|".repeat(campos.len() + 3));
    for (k, vs) in &grupos {
        let mut cols = vec![];
        for c in &campos {
            let nums: Vec<f64> = vs
                .iter()
                .filter_map(|v| match v.get(*c) {
                    Some(Value::Number(n)) => n.as_f64(),
                    Some(Value::Bool(b)) => Some(*b as u8 as f64),
                    _ => None,
                })
                .collect();
            let bools = vs.iter().any(|v| matches!(v.get(*c), Some(Value::Bool(_))));
            cols.push(if nums.is_empty() {
                "–".to_string()
            } else if bools {
                format!("{}/{}", nums.iter().filter(|&&x| x > 0.0).count(), nums.len())
            } else {
                let m = percentil(&nums, 50.0);
                if m.fract() == 0.0 { format!("{}", m as i64) } else { format!("{:.1}", m) }
            });
        }
        println!("| {} | {} | {} |", k, vs.len(), cols.join(" | "));
    }
}
