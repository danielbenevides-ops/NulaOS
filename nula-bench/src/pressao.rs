//! `nula-bench pressao`: latência e quem morre quando a memória aperta.
//!
//! Sobe um "jogo" (conjunto ativo tocado a 60 quadros/s), alguns "apps de
//! fundo" com memória quase parada e, se pedido, um "comilão" que vaza memória
//! até alguém matar. Enquanto isso mede o intervalo entre quadros do jogo, o
//! tempo de abrir um programa (/bin/true), a pressão de memória (PSI), a swap e
//! quem morreu. Opcionalmente trava RAM com um balão pra simular uma máquina menor.

use crate::carga::{self, Compartilhado, C_MIB, C_PRONTO, C_QUADROS};
use crate::sistema::{self as s, percentil, r1};
use serde::Serialize;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct Opcoes {
    pub ram_alvo: usize,
    pub jogo: usize,
    pub fundo: usize,
    pub apps: usize,
    pub toque_pct: f64,
    pub comilao_taxa: f64,
    pub comilao_max: usize,
    pub aquecer: f64,
    pub duracao: f64,
    pub limite: f64,
    pub aleat: f64,
    pub limiar_mem: f64,
    pub limiar_swap: f64,
    pub rotulo: String,
    pub saida: Option<String>,
    pub jogo_protegido: bool,
}

impl Default for Opcoes {
    fn default() -> Self {
        Opcoes {
            ram_alvo: 0,
            jogo: 1024,
            fundo: 2048,
            apps: 3,
            toque_pct: 2.0,
            comilao_taxa: 0.0,
            comilao_max: 0,
            aquecer: 5.0,
            duracao: 45.0,
            limite: 150.0,
            aleat: 0.3,
            limiar_mem: 10.0,
            limiar_swap: 10.0,
            rotulo: String::new(),
            saida: None,
            jogo_protegido: false,
        }
    }
}

#[derive(Serialize, Clone)]
struct Amostra {
    t_ms: f64,
    disp_mib: f64,
    swap_livre_mib: f64,
    swap_total_mib: f64,
    psi_full_us: u64,
    comilao_mib: u64,
}

#[derive(Serialize)]
struct Morte {
    quem: String,
    t_s: f64,
    como: String,
}

#[derive(Serialize)]
pub struct Resultado {
    rotulo: String,
    cenario: String,
    config: s::Config,
    ram_alvo_mib: usize,
    jogo_mib: usize,
    fundo_mib: usize,
    comilao_taxa_mib_s: f64,
    janela_s: f64,
    // jogo
    quadros: usize,
    quadro_p50_ms: f64,
    quadro_p99_ms: f64,
    quadro_max_ms: f64,
    quadros_engasgados_pct: f64,
    quadros_acima_100ms: usize,
    // abrir programa
    abrir_p50_ms: f64,
    abrir_p99_ms: f64,
    abrir_max_ms: f64,
    abrir_falhas: usize,
    // sistema
    psi_some_pct: f64,
    psi_full_pct: f64,
    psi_full_ms: f64,
    psi_full_avg10_max: f64,
    swap_entrou_mib: f64,
    swap_saiu_mib: f64,
    swap_max_usada_mib: f64,
    disp_min_mib: f64,
    maior_congelamento_ms: f64,
    oom_kernel: u64,
    compressao_pico: s::Compressao,
    taxa_compressao: f64,
    // vazamento
    comilao_pico_mib: u64,
    comilao_morreu_s: Option<f64>,
    reacao_ms: Option<f64>,
    jogo_morreu: bool,
    fundo_mortos: usize,
    travou: bool,
    /// alguém morreu enquanto as cargas ainda enchiam a memória
    morreu_ao_abrir: bool,
    mortes: Vec<Morte>,
}

impl Resultado {
    fn morreu_ao_abrir(o: &Opcoes, mortes: Vec<Morte>) -> Resultado {
        let mut config = s::config();
        if o.ram_alvo > 0 {
            config.mem_total_mib = o.ram_alvo as u64;
        }
        Resultado {
            rotulo: o.rotulo.clone(),
            cenario: if o.comilao_taxa > 0.0 { "vazamento".into() } else { "aperto".into() },
            config,
            ram_alvo_mib: o.ram_alvo,
            jogo_mib: o.jogo,
            fundo_mib: o.fundo,
            comilao_taxa_mib_s: o.comilao_taxa,
            janela_s: 0.0,
            quadros: 0,
            quadro_p50_ms: 0.0,
            quadro_p99_ms: 0.0,
            quadro_max_ms: 0.0,
            quadros_engasgados_pct: 0.0,
            quadros_acima_100ms: 0,
            abrir_p50_ms: 0.0,
            abrir_p99_ms: 0.0,
            abrir_max_ms: 0.0,
            abrir_falhas: 0,
            psi_some_pct: 0.0,
            psi_full_pct: 0.0,
            psi_full_ms: 0.0,
            psi_full_avg10_max: 0.0,
            swap_entrou_mib: 0.0,
            swap_saiu_mib: 0.0,
            swap_max_usada_mib: 0.0,
            disp_min_mib: 0.0,
            maior_congelamento_ms: 0.0,
            oom_kernel: 0,
            compressao_pico: s::Compressao::default(),
            taxa_compressao: 0.0,
            comilao_pico_mib: 0,
            comilao_morreu_s: None,
            reacao_ms: None,
            jogo_morreu: mortes.iter().any(|m| m.quem == "jogo"),
            fundo_mortos: mortes.iter().filter(|m| m.quem.starts_with("fundo")).count(),
            travou: false,
            morreu_ao_abrir: true,
            mortes,
        }
    }
}

struct Filho {
    nome: String,
    proc_: Child,
    shm: String,
    mem: Compartilhado,
    morto: bool,
}

fn subir(nome: &str, args: &[String], dir: &str) -> Filho {
    let shm = format!("{dir}/{nome}");
    let mem = Compartilhado::abrir(&shm, carga::tam_compartilhado());
    let exe = std::env::current_exe().unwrap();
    let mut a: Vec<String> = args.to_vec();
    a.push(shm.clone());
    let proc_ = Command::new(exe).args(&a).stdin(Stdio::null()).spawn().expect("subir filho");
    Filho { nome: nome.into(), proc_, shm, mem, morto: false }
}

fn esperar_pronto(fs: &mut [Filho], limite: Duration) -> bool {
    let t = Instant::now();
    loop {
        if fs.iter().all(|f| f.mem.contador(C_PRONTO).load(Ordering::Acquire) == 1) {
            return true;
        }
        for f in fs.iter_mut() {
            if let Ok(Some(st)) = f.proc_.try_wait() {
                eprintln!("nula-bench: {} saiu antes de ficar pronto ({st})", f.nome);
                return false;
            }
        }
        if t.elapsed() > limite {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn como_morreu(st: std::process::ExitStatus) -> String {
    use std::os::unix::process::ExitStatusExt;
    match st.signal() {
        Some(9) => "SIGKILL".into(),
        Some(15) => "SIGTERM".into(),
        Some(n) => format!("sinal {n}"),
        None => format!("saiu {}", st.code().unwrap_or(-1)),
    }
}

fn mib(kib: u64) -> f64 {
    kib as f64 / 1024.0
}

pub fn rodar(o: Opcoes) -> Resultado {
    let _ = std::fs::write("/proc/self/oom_score_adj", "-900");
    let dir = format!("/dev/shm/nula-bench-{}", std::process::id());
    std::fs::create_dir_all(&dir).unwrap();
    let mut filhos: Vec<Filho> = vec![];

    let total_mib = s::meminfo().get("MemTotal").copied().unwrap_or(0) / 1024;
    if o.ram_alvo > 0 && (o.ram_alvo as u64) < total_mib {
        let b = total_mib as usize - o.ram_alvo;
        eprintln!("nula-bench: balão de {b} MiB (simulando {} MiB de RAM)", o.ram_alvo);
        filhos.push(subir("balao", &["_balao".into(), b.to_string()], &dir));
        if !esperar_pronto(&mut filhos, Duration::from_secs(120)) {
            limpar(&mut filhos, &dir);
            panic!("balão não subiu");
        }
    }
    let ram_ef = if o.ram_alvo > 0 { o.ram_alvo as f64 } else { total_mib as f64 };

    let mut cargas = vec![];
    if o.jogo > 0 {
        cargas.push(subir("jogo", &["_jogo".into(), o.jogo.to_string(), "60".into(), "8".into(), o.aleat.to_string()], &dir));
    }
    let por_app = if o.apps > 0 { o.fundo / o.apps } else { 0 };
    for i in 0..o.apps {
        if por_app == 0 {
            break;
        }
        cargas.push(subir(
            &format!("fundo{}", i + 1),
            &["_fundo".into(), por_app.to_string(), o.toque_pct.to_string(), o.aleat.to_string(), (i + 10).to_string()],
            &dir,
        ));
    }
    let ok = esperar_pronto(&mut cargas, Duration::from_secs(300));
    filhos.extend(cargas);
    if !ok {
        // alguém morreu enquanto as cargas enchiam a memória: isso também é resultado
        let mut mortes = vec![];
        for f in filhos.iter_mut() {
            if let Ok(Some(st)) = f.proc_.try_wait() {
                f.morto = true;
                mortes.push(Morte { quem: f.nome.clone(), t_s: 0.0, como: como_morreu(st) });
            }
        }
        eprintln!("nula-bench: alguém morreu antes de começar a medir: {:?}", mortes.iter().map(|m| &m.quem).collect::<Vec<_>>());
        let r = Resultado::morreu_ao_abrir(&o, mortes);
        limpar(&mut filhos, &dir);
        std::thread::sleep(Duration::from_secs(2));
        return r;
    }
    if o.jogo_protegido {
        if let Some(j) = filhos.iter().find(|f| f.nome == "jogo") {
            let _ = std::fs::write(format!("/proc/{}/oom_score_adj", j.proc_.id()), "-500");
        }
    }
    std::thread::sleep(Duration::from_secs_f64(o.aquecer));

    // começo da janela medida
    let inicio = Instant::now();
    let q0 = filhos.iter().find(|f| f.nome == "jogo").map(|f| f.mem.contador(C_QUADROS).load(Ordering::Acquire)).unwrap_or(0);
    let psi0 = s::psi_mem();
    let (win0, wout0, oom0) = (s::vmstat("pswpin"), s::vmstat("pswpout"), s::vmstat("oom_kill"));

    // sonda: abre /bin/true a cada 250 ms
    let parar = Arc::new(AtomicBool::new(false));
    let abrir = Arc::new(Mutex::new((Vec::<f64>::new(), 0usize)));
    let sonda = {
        let parar = parar.clone();
        let abrir = abrir.clone();
        std::thread::spawn(move || {
            while !parar.load(Ordering::Relaxed) {
                let t = Instant::now();
                let r = Command::new("/bin/true").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
                let ms = t.elapsed().as_secs_f64() * 1000.0;
                let mut a = abrir.lock().unwrap();
                match r {
                    Ok(_) => a.0.push(ms),
                    Err(_) => a.1 += 1,
                }
                drop(a);
                let resto = Duration::from_millis(250).saturating_sub(t.elapsed());
                std::thread::sleep(resto);
            }
        })
    };

    let mut amostras: Vec<Amostra> = vec![];
    let mut mortes: Vec<Morte> = vec![];
    let mut comp_pico = s::Compressao::default();
    let mut congel = 0.0f64;
    let mut psi10_max = 0.0f64;
    let mut ultimo = Instant::now();
    let mut comilao_ini: Option<f64> = None;
    let mut fim_em: Option<f64> = None;
    let mut travou = false;
    let cenario = if o.comilao_taxa > 0.0 { "vazamento" } else { "aperto" };

    loop {
        let agora = s::agora_ms(inicio);
        let gap = ultimo.elapsed().as_secs_f64() * 1000.0 - 100.0;
        congel = congel.max(gap);
        ultimo = Instant::now();

        if o.comilao_taxa > 0.0 && comilao_ini.is_none() && agora >= 2000.0 {
            let mut c = subir(
                "comilao",
                &["_comilao".into(), o.comilao_taxa.to_string(), o.comilao_max.to_string(), o.aleat.to_string()],
                &dir,
            );
            let _ = esperar_pronto(std::slice::from_mut(&mut c), Duration::from_secs(10));
            filhos.push(c);
            comilao_ini = Some(s::agora_ms(inicio));
        }

        let m = s::meminfo();
        let comilao_mib = filhos.iter().find(|f| f.nome == "comilao").map(|f| f.mem.contador(C_MIB).load(Ordering::Relaxed)).unwrap_or(0);
        amostras.push(Amostra {
            t_ms: agora,
            disp_mib: mib(*m.get("MemAvailable").unwrap_or(&0)),
            swap_livre_mib: mib(*m.get("SwapFree").unwrap_or(&0)),
            swap_total_mib: mib(*m.get("SwapTotal").unwrap_or(&0)),
            psi_full_us: s::psi_mem().1,
            comilao_mib,
        });
        psi10_max = psi10_max.max(s::psi_full_avg10());
        let c = s::compressao();
        if c.zram_orig_mib + c.zswap_guardado_mib > comp_pico.zram_orig_mib + comp_pico.zswap_guardado_mib {
            comp_pico = c;
        } else {
            comp_pico.zswap_escritas_disco = c.zswap_escritas_disco;
        }

        for f in filhos.iter_mut() {
            if f.morto {
                continue;
            }
            if let Ok(Some(st)) = f.proc_.try_wait() {
                f.morto = true;
                mortes.push(Morte { quem: f.nome.clone(), t_s: r1(agora / 1000.0), como: como_morreu(st) });
                eprintln!("nula-bench: {} morreu em {:.1} s ({})", f.nome, agora / 1000.0, como_morreu(st));
            }
        }

        if cenario == "aperto" && agora >= o.duracao * 1000.0 {
            break;
        }
        if cenario == "vazamento" {
            let comilao_morto = filhos.iter().any(|f| f.nome == "comilao" && f.morto);
            if comilao_morto && fim_em.is_none() {
                fim_em = Some(agora + 5000.0);
            }
            if let Some(f) = fim_em {
                if agora >= f {
                    break;
                }
            }
            if o.comilao_max > 0 && !comilao_morto && comilao_mib as usize >= o.comilao_max && fim_em.is_none() {
                fim_em = Some(agora + 5000.0);
            }
            if agora >= o.limite * 1000.0 {
                travou = !comilao_morto;
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let janela_ms = s::agora_ms(inicio);
    parar.store(true, Ordering::Relaxed);
    let psi1 = s::psi_mem();
    let (win1, wout1, oom1) = (s::vmstat("pswpin"), s::vmstat("pswpout"), s::vmstat("oom_kill"));

    // quadros do jogo na janela
    let mut qs = vec![];
    if let Some(j) = filhos.iter().find(|f| f.nome == "jogo") {
        let q1 = j.mem.contador(C_QUADROS).load(Ordering::Acquire) as usize;
        for n in (q0 as usize)..q1.min(carga::MAX_QUADROS - 1) {
            qs.push(j.mem.quadro(n).load(Ordering::Relaxed) as f64 / 1000.0);
        }
    }
    let _ = sonda.join();
    let (ab, falhas) = abrir.lock().unwrap().clone();

    // reação do matador: primeira amostra abaixo dos dois limiares até a morte do comilão
    let morte_comilao = mortes.iter().find(|m| m.quem == "comilao").map(|m| m.t_s * 1000.0);
    let lim_mem = ram_ef * o.limiar_mem / 100.0;
    // tempo que o sistema passou com a RAM disponível abaixo do limiar até o vazamento morrer
    let _ = o.limiar_swap;
    let cruzou = amostras.iter().find(|a| a.disp_mib < lim_mem && a.comilao_mib > 0);
    let reacao = match (morte_comilao, cruzou) {
        (Some(m), Some(c)) if m >= c.t_ms => Some(r1(m - c.t_ms)),
        _ => None,
    };
    let swap_max = amostras.iter().map(|a| a.swap_total_mib - a.swap_livre_mib).fold(0.0, f64::max);
    let disp_min = amostras.iter().map(|a| a.disp_mib).fold(f64::MAX, f64::min);
    let comilao_pico = amostras.iter().map(|a| a.comilao_mib).max().unwrap_or(0);
    let guardado = comp_pico.zram_orig_mib.max(comp_pico.zswap_guardado_mib);
    let fisico = if comp_pico.zram_orig_mib > 0.0 { comp_pico.zram_usado_mib } else { comp_pico.zswap_pool_mib };
    let taxa = if fisico > 0.0 { r1(guardado / fisico * 10.0) / 10.0 } else { 0.0 };
    let n_q = qs.len().max(1) as f64;

    let mut config = s::config();
    if o.ram_alvo > 0 {
        config.mem_total_mib = o.ram_alvo as u64;
    }
    let res = Resultado {
        rotulo: o.rotulo.clone(),
        cenario: cenario.into(),
        config,
        ram_alvo_mib: o.ram_alvo,
        jogo_mib: o.jogo,
        fundo_mib: o.fundo,
        comilao_taxa_mib_s: o.comilao_taxa,
        janela_s: r1(janela_ms / 1000.0),
        quadros: qs.len(),
        quadro_p50_ms: r1(percentil(&qs, 50.0)),
        quadro_p99_ms: r1(percentil(&qs, 99.0)),
        quadro_max_ms: r1(qs.iter().cloned().fold(0.0, f64::max)),
        quadros_engasgados_pct: r1(qs.iter().filter(|&&x| x > 33.4).count() as f64 / n_q * 100.0),
        quadros_acima_100ms: qs.iter().filter(|&&x| x > 100.0).count(),
        abrir_p50_ms: r1(percentil(&ab, 50.0)),
        abrir_p99_ms: r1(percentil(&ab, 99.0)),
        abrir_max_ms: r1(ab.iter().cloned().fold(0.0, f64::max)),
        abrir_falhas: falhas,
        psi_some_pct: r1((psi1.0 - psi0.0) as f64 / 10.0 / janela_ms),
        psi_full_pct: r1((psi1.1 - psi0.1) as f64 / 10.0 / janela_ms),
        psi_full_ms: r1((psi1.1 - psi0.1) as f64 / 1000.0),
        psi_full_avg10_max: psi10_max,
        swap_entrou_mib: r1((win1 - win0) as f64 * 4.0 / 1024.0),
        swap_saiu_mib: r1((wout1 - wout0) as f64 * 4.0 / 1024.0),
        swap_max_usada_mib: r1(swap_max),
        disp_min_mib: r1(disp_min),
        maior_congelamento_ms: r1(congel.max(0.0)),
        oom_kernel: oom1 - oom0,
        compressao_pico: comp_pico,
        taxa_compressao: taxa,
        comilao_pico_mib: comilao_pico,
        comilao_morreu_s: morte_comilao.map(|m| r1((m - comilao_ini.unwrap_or(0.0)) / 1000.0)),
        reacao_ms: reacao,
        jogo_morreu: mortes.iter().any(|m| m.quem == "jogo"),
        fundo_mortos: mortes.iter().filter(|m| m.quem.starts_with("fundo")).count(),
        travou,
        morreu_ao_abrir: false,
        mortes,
    };
    limpar(&mut filhos, &dir);
    // dá tempo da memória voltar antes da próxima rodada
    std::thread::sleep(Duration::from_secs(2));
    res
}

fn limpar(filhos: &mut [Filho], dir: &str) {
    for f in filhos.iter_mut().rev() {
        if !f.morto {
            let _ = f.proc_.kill();
            let _ = f.proc_.wait();
        }
        let _ = std::fs::remove_file(&f.shm);
    }
    let _ = std::fs::remove_dir(dir);
}

pub fn salvar(r: &Resultado, saida: &Option<String>) {
    let linha = serde_json::to_string(r).unwrap();
    if let Some(arq) = saida {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(arq).expect("abrir saída");
        writeln!(f, "{linha}").unwrap();
    }
    println!("{}", serde_json::to_string_pretty(r).unwrap());
}
