//! As medições: tempo de boot, RAM parada e 3 microtestes.
//!
//! Boot: o instante (desde o kernel) em que o último serviço ficou de pé.
//!  - runit: cada serviço tem `supervise/status` (20 bytes) com a hora TAI64N
//!    da última mudança de estado; o maior deles, convertido pra "segundos
//!    desde o boot", é o fim do boot. Precisão de ns, sem depender de quando o
//!    nula-guarda acordou.
//!  - Nulit: `/run/nulit/tempos` já tem `pronto_ms` de cada serviço em ms de boot.
//! RAM parada: MemTotal − MemAvailable, menos a RAM (PSS) dos processos de
//! usuários (uid ≥ 1000), pra não importar se você já tinha logado ou aberto
//! algo. Mediana de 3 leituras com 2 s entre elas.

use crate::decisao::{mediana_pub as mediana, Medicao};
use crate::estado::Conf;
use crate::sistema::{relogio_parede, uptime};
use std::path::Path;
use std::time::{Duration, Instant};

const NOME: &str = "nula-guarda";

#[derive(Debug, Clone)]
pub struct Servico {
    pub nome: String,
    /// de pé (ou terminou certo, no caso de oneshot do Nulit)
    pub ok: bool,
    /// ainda decidindo (subindo, esperando, reiniciando)
    pub pendente: bool,
    /// segundos desde o boot em que ficou de pé (0 = não sei)
    pub em: f64,
}

pub fn qual_init(conf: &Conf) -> &'static str {
    match conf.init.as_str() {
        "runit" => "runit",
        "nulit" => "nulit",
        _ => {
            if Path::new("/run/nulit/estado").exists() {
                "nulit"
            } else if Path::new(&conf.dir_servicos).is_dir() {
                "runit"
            } else {
                "nenhum"
            }
        }
    }
}

/// Lê o `supervise/status` do runit (o mesmo formato no runit do Void e no do busybox):
/// 0..8 segundos TAI64 (big-endian), 8..12 ns, 12..16 pid (little-endian),
/// 16 pausado, 17 want ('u'/'d'), 18 term, 19 estado (0 parado, 1 rodando, 2 finish).
pub fn ler_status_runit(b: &[u8]) -> Option<(f64, u32, u8)> {
    if b.len() < 20 {
        return None;
    }
    let s = u64::from_be_bytes(b[0..8].try_into().ok()?);
    let ns = u32::from_be_bytes(b[8..12].try_into().ok()?);
    let pid = u32::from_le_bytes(b[12..16].try_into().ok()?);
    // TAI64: 2^62 + 10 + segundos unix
    let unix = s.checked_sub(4_611_686_018_427_387_914)? as f64 + ns as f64 / 1e9;
    Some((unix, pid, b[19]))
}

pub fn servicos_runit(dir: &str) -> Vec<Servico> {
    let mut v = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else { return v };
    // converte "hora de parede" pra "segundos desde o boot" com uma leitura só dos dois relógios
    let (parede, up) = (relogio_parede(), uptime());
    for e in rd.flatten() {
        let nome = e.file_name().to_string_lossy().to_string();
        let p = e.path();
        if nome == NOME || nome.starts_with('.') || p.join("down").exists() || !p.join("run").exists() {
            continue;
        }
        match std::fs::read(p.join("supervise/status")).ok().as_deref().and_then(ler_status_runit) {
            Some((t, pid, st)) => {
                let em = up - (parede - t);
                let ok = st == 1 && pid != 0;
                v.push(Servico { nome, ok, pendente: !ok, em: if em > 0.0 && em <= up { em } else { 0.0 } });
            }
            None => v.push(Servico { nome, ok: false, pendente: true, em: 0.0 }),
        }
    }
    v
}

pub fn servicos_nulit() -> Vec<Servico> {
    let est = std::fs::read_to_string("/run/nulit/estado").unwrap_or_default();
    let tempos = std::fs::read_to_string("/run/nulit/tempos").unwrap_or_default();
    let pronto = |n: &str| -> f64 {
        tempos
            .lines()
            .find_map(|l| {
                let c: Vec<&str> = l.split_whitespace().collect();
                (c.len() == 3 && c[0] == n).then(|| c[2].parse::<f64>().unwrap_or(0.0) / 1000.0)
            })
            .unwrap_or(0.0)
    };
    est.lines()
        .filter_map(|l| {
            let c: Vec<&str> = l.split_whitespace().collect();
            let (n, e) = (*c.first()?, *c.get(1)?);
            if n == NOME {
                return None;
            }
            let (ok, pend) = match e {
                "pronto" | "feito" => (true, false),
                // sob demanda e parado de propósito não contam no boot
                "sob-demanda" | "parado" => return None,
                "falhou" => (false, false),
                _ => (false, true),
            };
            Some(Servico { nome: n.to_string(), ok, pendente: pend, em: if ok { pronto(n) } else { 0.0 } })
        })
        .collect()
}

pub fn servicos(conf: &Conf) -> Vec<Servico> {
    match qual_init(conf) {
        "runit" => servicos_runit(&conf.dir_servicos),
        "nulit" => servicos_nulit(),
        _ => vec![],
    }
}

/// Espera todos os serviços ficarem de pé e quietos por `estavel_s` (nenhum
/// reiniciou nesse tempo), até `espera_max_s` de uptime.
/// Devolve (boot_ms, serviços que não subiram, terminou dentro do prazo).
pub fn esperar_boot(conf: &Conf) -> (u64, Vec<String>, bool) {
    let mut ultimo_fim = 0.0f64;
    let mut desde = uptime();
    loop {
        let v = servicos(conf);
        let fim = v.iter().filter(|s| s.ok).map(|s| s.em).fold(0.0, f64::max);
        let todos = !v.is_empty() && v.iter().all(|s| !s.pendente);
        if fim != ultimo_fim {
            ultimo_fim = fim;
            desde = uptime();
        }
        let estavel = uptime() - desde >= conf.estavel_s as f64;
        let prazo = uptime() >= conf.espera_max_s as f64;
        if (todos && estavel) || prazo || v.is_empty() {
            let faltou: Vec<String> = v.iter().filter(|s| !s.ok).map(|s| s.nome.clone()).collect();
            // sem serviço nenhum (init desconhecido): o melhor que dá é a hora em que o nula-guarda chegou aqui
            let boot = if fim > 0.0 { fim } else { uptime() };
            // "no prazo" = todos de pé; com uptime já acima do prazo (serviço
            // reiniciado à mão, PC ligado há horas) isso ainda vale
            let terminou = (todos && estavel) || (v.is_empty() && !prazo);
            return ((boot * 1000.0) as u64, faltou, terminou);
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn meminfo() -> (u64, u64) {
    let s = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let campo = |k: &str| s.lines().find(|l| l.starts_with(k)).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse().ok()).unwrap_or(0u64);
    (campo("MemTotal:"), campo("MemAvailable:"))
}

/// PSS somado dos processos de usuário (uid 1000..60000) em KiB
pub fn ram_sessao() -> u64 {
    let mut tot = 0;
    let Ok(rd) = std::fs::read_dir("/proc") else { return 0 };
    for e in rd.flatten() {
        let n = e.file_name();
        let Some(n) = n.to_str() else { continue };
        if !n.bytes().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let st = std::fs::read_to_string(e.path().join("status")).unwrap_or_default();
        let uid: u64 = st.lines().find(|l| l.starts_with("Uid:")).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse().ok()).unwrap_or(0);
        if !(1000..60000).contains(&uid) {
            continue;
        }
        let sm = std::fs::read_to_string(e.path().join("smaps_rollup")).unwrap_or_default();
        tot += sm.lines().find(|l| l.starts_with("Pss:")).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    }
    tot
}

/// (RAM parada do sistema, RAM da sessão) em KiB, mediana de `n` leituras
pub fn ram(n: usize, intervalo: Duration, contar_sessao: bool) -> (u64, u64) {
    let mut sis = Vec::new();
    let mut ses = Vec::new();
    for i in 0..n {
        if i > 0 {
            std::thread::sleep(intervalo);
        }
        let (t, a) = meminfo();
        let s = ram_sessao();
        let usada = t.saturating_sub(a);
        sis.push(if contar_sessao { usada } else { usada.saturating_sub(s) });
        ses.push(s);
    }
    (mediana(sis), mediana(ses))
}

fn cpu_ocupada(janela: Duration) -> f64 {
    let ler = || -> (u64, u64) {
        let s = std::fs::read_to_string("/proc/stat").unwrap_or_default();
        let v: Vec<u64> = s.lines().next().unwrap_or("").split_whitespace().skip(1).filter_map(|x| x.parse().ok()).collect();
        let tot: u64 = v.iter().take(8).sum();
        let ocioso = v.get(3).copied().unwrap_or(0) + v.get(4).copied().unwrap_or(0);
        (tot, ocioso)
    };
    let (t0, o0) = ler();
    std::thread::sleep(janela);
    let (t1, o1) = ler();
    let dt = t1.saturating_sub(t0);
    if dt == 0 {
        return 0.0;
    }
    100.0 * (1.0 - o1.saturating_sub(o0) as f64 / dt as f64)
}

/// Espera o PC ficar quieto (CPU abaixo do limite em 3 s). false = continuou ocupado.
pub fn esperar_quieto(conf: &Conf) -> bool {
    let ini = Instant::now();
    loop {
        if cpu_ocupada(Duration::from_secs(3)) < conf.ocupado_cpu_pct {
            return true;
        }
        if ini.elapsed().as_secs() >= conf.ocupado_espera_max_s {
            return false;
        }
        std::thread::sleep(Duration::from_secs(27));
    }
}

// ---------- microtestes (cada um bem abaixo de 1 s num Ryzen) ----------

/// CPU: 64 milhões de passos de um hash fixo (estilo xorshift + multiplicação).
/// Sempre o mesmo trabalho; mede inteiro, multiplicação e desvio, sem memória.
pub fn teste_cpu() -> u64 {
    let ini = Instant::now();
    let mut h: u64 = 0x9E37_79B9_7F4A_7C15;
    for i in 0..64_000_000u64 {
        h ^= i;
        h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
        h ^= h >> 33;
        if h & 1 == 0 {
            h = h.rotate_left(7);
        }
    }
    std::hint::black_box(h);
    ini.elapsed().as_micros() as u64
}

/// Arquivos: cria 3000 arquivos de 4 KiB, lê todos, apaga todos (sem fsync:
/// mede o caminho do kernel e do sistema de arquivos, não o disco).
pub fn teste_arquivos(raiz: &Path) -> u64 {
    let d = raiz.join(format!("var/tmp/nula-guarda-teste-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    if std::fs::create_dir_all(&d).is_err() {
        return 0;
    }
    let bloco = vec![0x5au8; 4096];
    let ini = Instant::now();
    for i in 0..3000 {
        let _ = std::fs::write(d.join(i.to_string()), &bloco);
    }
    let mut soma = 0usize;
    for i in 0..3000 {
        soma += std::fs::read(d.join(i.to_string())).map(|v| v.len()).unwrap_or(0);
    }
    for i in 0..3000 {
        let _ = std::fs::remove_file(d.join(i.to_string()));
    }
    let us = ini.elapsed().as_micros() as u64;
    let _ = std::fs::remove_dir(&d);
    std::hint::black_box(soma);
    us
}

/// Processos: fork+exec de /bin/true 200 vezes, um de cada vez.
pub fn teste_processos() -> u64 {
    let prog = ["/bin/true", "/usr/bin/true"].into_iter().find(|p| Path::new(p).exists()).unwrap_or("/bin/true");
    let ini = Instant::now();
    for _ in 0..200 {
        let _ = std::process::Command::new(prog).status();
    }
    ini.elapsed().as_micros() as u64
}

/// Roda o teste `rep` vezes depois de um aquecimento e devolve a mediana.
fn repetir(rep: usize, f: &dyn Fn() -> u64) -> u64 {
    let _ = f();
    mediana((0..rep).map(|_| f()).collect())
}

pub fn microtestes(raiz: &Path, rep: usize) -> (u64, u64, u64) {
    (repetir(rep, &teste_cpu), repetir(rep, &|| teste_arquivos(raiz)), repetir(rep, &teste_processos))
}

/// Medição completa (sem a espera do boot).
pub fn medir(conf: &Conf, raiz: &Path, boot_ms: u64, faltou: Vec<String>) -> Medicao {
    let (ram_kb, sessao_kb) = ram(3, Duration::from_secs(2), conf.contar_sessao);
    let (cpu_us, arq_us, proc_us) = microtestes(raiz, conf.repeticoes);
    Medicao { data: crate::sistema::agora(), boot_ms, ram_kb, sessao_kb, cpu_us, arq_us, proc_us, faltou }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn status_do_runit() {
        // serviço rodando desde 1765500000,25 (unix), pid 1234
        let mut b = Vec::new();
        b.extend_from_slice(&(4_611_686_018_427_387_914u64 + 1_765_500_000).to_be_bytes());
        b.extend_from_slice(&250_000_000u32.to_be_bytes());
        b.extend_from_slice(&1234u32.to_le_bytes());
        b.extend_from_slice(&[0, b'u', 0, 1]);
        let (t, pid, st) = ler_status_runit(&b).unwrap();
        assert!((t - 1_765_500_000.25).abs() < 1e-6);
        assert_eq!((pid, st), (1234, 1));
        assert!(ler_status_runit(&b[..10]).is_none());
    }

    /// escreve um supervise/status como o runsv escreveria
    fn status(dir: &Path, nome: &str, ha_s: f64, estado: u8, pid: u32) {
        let d = dir.join(nome);
        std::fs::create_dir_all(d.join("supervise")).unwrap();
        std::fs::write(d.join("run"), "#!/bin/sh\n").unwrap();
        let t = relogio_parede() - ha_s;
        let mut b = Vec::new();
        b.extend_from_slice(&(4_611_686_018_427_387_914u64 + t as u64).to_be_bytes());
        b.extend_from_slice(&(((t - t.floor()) * 1e9) as u32).to_be_bytes());
        b.extend_from_slice(&pid.to_le_bytes());
        b.extend_from_slice(&[0, b'u', 0, estado]);
        std::fs::write(d.join("supervise/status"), b).unwrap();
    }

    #[test]
    fn boot_pelo_runit() {
        let dir = std::env::temp_dir().join(format!("guarda-sv-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        status(&dir, "udevd", 10.0, 1, 100);
        status(&dir, "sddm", 5.0, 1, 200);
        status(&dir, "nula-guarda", 0.5, 1, 300); // ele mesmo não conta
        status(&dir, "sshd", 1.0, 0, 0);
        std::fs::write(dir.join("sshd/down"), "").unwrap(); // desligado de propósito: não conta
        let mut conf = Conf::ler(Path::new("/nao/existe"));
        conf.init = "runit".into();
        conf.dir_servicos = dir.to_string_lossy().to_string();
        conf.estavel_s = 0;
        let v = servicos(&conf);
        assert_eq!(v.len(), 2, "{v:?}");
        let (boot_ms, faltou, no_prazo) = esperar_boot(&conf);
        let esperado = (uptime() - 5.0) * 1000.0;
        assert!((boot_ms as f64 - esperado).abs() < 300.0, "{boot_ms} vs {esperado}");
        assert!(faltou.is_empty() && no_prazo);
        // um serviço que não sobe: com o prazo vencido, sai na lista de quem faltou
        status(&dir, "dhcpcd", 2.0, 0, 0);
        conf.espera_max_s = 0;
        let (_, faltou, no_prazo) = esperar_boot(&conf);
        assert_eq!((faltou, no_prazo), (vec!["dhcpcd".to_string()], false));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
