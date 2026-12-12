//! Pausar e voltar. Tudo que congela é anotado em /run/nula-pausa/pausados/<PID> ANTES de
//! congelar: se o daemon cair, quem subir depois (ou o finish do serviço) descongela.

use crate::config::{self, Config, Metodo, PreCarga};
use crate::{cg, madv, sistema};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

pub fn dir_run() -> PathBuf {
    std::env::var("NULA_PAUSA_RUN").unwrap_or_else(|_| "/run/nula-pausa".into()).into()
}
fn dir_pausados() -> PathBuf {
    dir_run().join("pausados")
}
pub fn arquivo_jogos() -> String {
    std::env::var("NULA_GAMER_JOGOS").unwrap_or_else(|_| "/run/nula-gamer/jogos".into())
}

/// Uma pausa, como fica no registro.
#[derive(Debug, Default)]
pub struct Registro {
    pub pid: i32,
    pub nome: String,
    pub uid: u32,
    pub metodo: String,
    pub cg: Option<PathBuf>,
    /// cgroup era nosso só pra pausa: na volta devolve cada processo pra origem
    pub devolver: bool,
    pub inicio: u64,
    pub liberou: i64,
    /// (pid, cgroup de origem ou "-")
    pub procs: Vec<(i32, String)>,
}

impl Registro {
    fn texto(&self) -> String {
        let mut s = format!(
            "nome {}\nuid {}\nmetodo {}\ncg {}\ndevolver {}\ninicio {}\nliberou {}\n",
            self.nome.replace('\n', "?"),
            self.uid,
            self.metodo,
            self.cg.as_ref().map(|c| c.display().to_string()).unwrap_or("-".into()),
            if self.devolver { "sim" } else { "nao" },
            self.inicio,
            self.liberou
        );
        for (p, o) in &self.procs {
            s.push_str(&format!("p {} {}\n", p, o));
        }
        s
    }
    fn gravar(&self) -> bool {
        let d = dir_pausados();
        let _ = fs::create_dir_all(&d);
        let tmp = d.join(format!(".{}", self.pid));
        // fsync não precisa: /run é tmpfs, o que importa é não ficar meio escrito (rename)
        fs::write(&tmp, self.texto()).is_ok() && fs::rename(&tmp, d.join(self.pid.to_string())).is_ok()
    }
    fn ler(pid: i32) -> Option<Registro> {
        let s = fs::read_to_string(dir_pausados().join(pid.to_string())).ok()?;
        let mut r = Registro { pid, ..Default::default() };
        for l in s.lines() {
            let (k, v) = l.split_once(' ').unwrap_or((l, ""));
            match k {
                "nome" => r.nome = v.into(),
                "uid" => r.uid = v.parse().unwrap_or(0),
                "metodo" => r.metodo = v.into(),
                "cg" if v != "-" => r.cg = Some(v.into()),
                "devolver" => r.devolver = v == "sim",
                "inicio" => r.inicio = v.parse().unwrap_or(0),
                "liberou" => r.liberou = v.parse().unwrap_or(0),
                "p" => {
                    let (p, o) = v.split_once(' ').unwrap_or((v, "-"));
                    if let Ok(p) = p.parse() {
                        r.procs.push((p, o.into()));
                    }
                }
                _ => {}
            }
        }
        Some(r)
    }
    fn apagar(&self) {
        let _ = fs::remove_file(dir_pausados().join(self.pid.to_string()));
    }
}

/// Todas as pausas registradas, a mais nova primeiro.
pub fn pausados() -> Vec<Registro> {
    let mut v: Vec<Registro> = fs::read_dir(dir_pausados())
        .map(|d| {
            d.flatten()
                .filter_map(|e| e.file_name().to_str().and_then(|s| s.parse().ok()))
                .filter_map(Registro::ler)
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|r| std::cmp::Reverse(r.inicio));
    v
}

fn agora() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Qual método vale agora. Some(raiz do cgroup2) = cgroup.
pub fn metodo(cfg: &Config) -> Option<PathBuf> {
    match cfg.metodo {
        Metodo::Sinal => None,
        _ => cg::montagem().filter(|r| r.join("cgroup.procs").exists()),
    }
}

/// Põe o jogo no cgroup dele assim que abre: a memória que ele alocar daqui pra frente fica
/// contada lá, e na pausa o memory.reclaim pega tudo de uma vez.
pub fn adotar(cfg: &Config, pid: i32) -> Result<PathBuf, String> {
    let raiz = metodo(cfg).ok_or("sem cgroup v2")?;
    if !cg::tem_memory(&raiz) {
        return Err("cgroup v2 sem o controlador memory".into());
    }
    if let Some(atual) = cg::do_processo(pid) {
        if atual.starts_with("/nula-pausa/") {
            return Ok(raiz.join(atual.trim_start_matches('/')));
        }
    }
    let c = cg::criar(&raiz, &pid.to_string()).map_err(|e| e.to_string())?;
    for p in sistema::arvore(pid) {
        cg::mover(&c, p);
    }
    Ok(c)
}

/// Apaga os cgroups de jogo que esvaziaram (jogo fechou) e não estão pausados.
pub fn limpar_cgroups(cfg: &Config) {
    let Some(raiz) = metodo(cfg) else { return };
    let Ok(d) = fs::read_dir(cg::base(&raiz)) else { return };
    let reg: Vec<i32> = pausados().iter().map(|r| r.pid).collect();
    for e in d.flatten() {
        let p = e.path();
        if p.is_dir() && cg::procs(&p).is_empty() {
            if let Some(n) = p.file_name().and_then(|n| n.to_str()).and_then(|n| n.parse::<i32>().ok()) {
                if !reg.contains(&n) {
                    cg::apagar(&p);
                }
            }
        }
    }
}

pub struct Pedido {
    pub pid: i32,
    /// uid de quem pediu (SO_PEERCRED); 0 = root
    pub quem: u32,
    /// pid de quem pediu: não deixa congelar a si mesmo
    pub quem_pid: i32,
    pub mesmo_assim: bool,
}

/// Confere se pode pausar. Devolve a árvore de processos.
fn conferir(cfg: &Config, p: &Pedido) -> Result<Vec<i32>, String> {
    if p.pid <= 1 || p.pid == std::process::id() as i32 {
        return Err(format!("não pauso o PID {}", p.pid));
    }
    let (ur, ue) = sistema::uids(p.pid).ok_or(format!("processo {} não existe", p.pid))?;
    if sistema::rss(p.pid).is_none() {
        return Err(format!("{} é thread do kernel", p.pid));
    }
    if p.quem != 0 && (ur != p.quem || ue != p.quem) {
        return Err(format!("o processo {} não é seu", p.pid));
    }
    if Registro::ler(p.pid).is_some() {
        return Err(format!("{} já está pausado", p.pid));
    }
    let arv = sistema::arvore(p.pid);
    if arv.contains(&p.quem_pid) {
        return Err("esse processo é pai de quem pediu (congelaria você mesmo)".into());
    }
    for &q in &arv {
        for n in config::nomes(q) {
            if config::bate(&cfg.nunca, &n) {
                return Err(format!("não pauso {} (lista 'nunca': congelaria a tela, o som ou o sistema)", n));
            }
            if config::bate(&cfg.online, &n) && !p.mesmo_assim {
                return Err(format!(
                    "{} está na lista de jogos online: pausar derruba a partida por tempo esgotado. \
                     Se quiser mesmo: nula-pausa pausar --mesmo-assim {}",
                    n, p.pid
                ));
            }
        }
    }
    if sistema::meminfo("SwapTotal") == 0 {
        return Err("sem swap nem zram: a RAM não teria pra onde ir. Ligue o zram (veja o README) e tente de novo".into());
    }
    if sistema::swap_livre() < cfg.swap_minimo {
        return Err(format!("swap quase cheio ({} livre): não pausei", sistema::tamanho(sistema::swap_livre() as i64)));
    }
    Ok(arv)
}

fn parar_sinal(pids: &[i32]) {
    for &q in pids {
        unsafe { libc::kill(q, libc::SIGSTOP) };
    }
    // espera todo mundo estar parado de verdade (estado T), no máximo 1 s
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(1) {
        if pids.iter().all(|&q| matches!(sistema::stat(q), Some((_, 'T')) | Some((_, 't')) | None)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Pausa o processo e os filhos, e manda a memória deles pro swap (zram).
pub fn pausar(cfg: &Config, p: &Pedido) -> Result<String, String> {
    let mut arv = conferir(cfg, p)?;
    let t0 = Instant::now();
    let ma0 = sistema::meminfo("MemAvailable") as i64;
    let z0 = sistema::zram_ram() as i64;
    let rss0 = sistema::rss_total(&arv);
    let mut r = Registro {
        pid: p.pid,
        nome: sistema::nome(p.pid),
        uid: sistema::uids(p.pid).map(|u| u.0).unwrap_or(0),
        inicio: agora(),
        ..Default::default()
    };
    let mut aviso = Vec::new();

    // 1. congela
    let mut congelou = false;
    if let Some(raiz) = metodo(cfg) {
        let atual = cg::do_processo(p.pid).unwrap_or_default();
        let (c, devolver) = if atual.starts_with("/nula-pausa/") {
            (raiz.join(atual.trim_start_matches('/')), false) // adotado na abertura
        } else {
            match cg::criar(&raiz, &p.pid.to_string()) {
                Ok(c) => (c, true),
                Err(e) => {
                    aviso.push(format!("não criei o cgroup ({}), usei sinal", e));
                    (PathBuf::new(), false)
                }
            }
        };
        if !c.as_os_str().is_empty() {
            r.metodo = "cgroup".into();
            r.cg = Some(c.clone());
            r.devolver = devolver;
            r.procs = arv.iter().map(|&q| (q, if devolver { cg::do_processo(q).unwrap_or("-".into()) } else { "-".into() })).collect();
            if !r.gravar() {
                return Err(format!("não consegui gravar o registro em {}", dir_pausados().display()));
            }
            for &q in &arv {
                cg::mover(&c, q);
            }
            // filho que nasceu no meio do caminho: pega de novo
            for q in sistema::arvore(p.pid) {
                if !arv.contains(&q) {
                    r.procs.push((q, cg::do_processo(q).unwrap_or("-".into())));
                    cg::mover(&c, q);
                    arv.push(q);
                }
            }
            r.gravar();
            congelou = cg::congelar(&c, true, Duration::from_secs(3));
            if !congelou {
                aviso.push("o cgroup não congelou em 3 s, usei sinal".into());
                cg::congelar(&c, false, Duration::from_millis(500));
                devolver_cgroups(&r);
            }
        }
    }
    if !congelou {
        r.metodo = "sinal".into();
        r.cg = None;
        r.devolver = false;
        r.procs = arv.iter().map(|&q| (q, "-".into())).collect();
        if !r.gravar() {
            return Err(format!("não consegui gravar o registro em {}", dir_pausados().display()));
        }
        parar_sinal(&arv);
        let novos: Vec<i32> = sistema::arvore(p.pid).into_iter().filter(|q| !arv.contains(q)).collect();
        if !novos.is_empty() {
            r.procs.extend(novos.iter().map(|&q| (q, "-".into())));
            r.gravar();
            parar_sinal(&novos);
            arv.extend(novos);
        }
    }
    let t_congela = t0.elapsed();
    let mut aviso_cg = None;

    // 2. manda a memória embora
    if let Some(c) = &r.cg {
        let m0 = cg::memoria(c);
        if r.devolver && m0 < rss0 / 10 {
            // cgroup v2 não leva a memória junto quando o processo muda de cgroup
            aviso_cg = Some("memória contada no cgroup de antes (jogo não foi adotado ao abrir): quem devolveu foi o process_madvise".into());
        } else if m0 > 0 {
            cg::recuperar(c, cfg.threads);
            aviso_cg = Some(format!("memory.current do cgroup {} → {}", sistema::tamanho(m0 as i64), sistema::tamanho(cg::memoria(c) as i64)));
        }
    }
    madv::em_paralelo(&arv, madv::MADV_PAGEOUT, cfg.threads);
    let t_total = t0.elapsed();
    let ma1 = sistema::meminfo("MemAvailable") as i64;
    let rss1 = sistema::rss_total(&arv);
    r.liberou = ma1 - ma0;
    let z1 = sistema::zram_ram() as i64;
    r.gravar();

    if rss1 > rss0 / 4 && rss1 > 64 << 20 {
        aviso.push(format!("ficaram {} na RAM (swap cheio, memória travada ou da GPU)", sistema::tamanho(rss1 as i64)));
    }
    let nomes: Vec<String> = arv.iter().flat_map(|&q| config::nomes(q)).collect();
    if !nomes.iter().any(|n| config::bate(&cfg.offline, n)) {
        aviso.push("se for jogo online, a partida pode cair por tempo esgotado".into());
    }
    let mut s = format!(
        "pausei {} (PID {}, {} processo(s)) por {}: liberou {}\n\
         RAM do jogo {} → {} (zram guardou em {}) | congelou em {} ms, tudo em {} s",
        r.nome,
        p.pid,
        arv.len(),
        r.metodo,
        sistema::tamanho(r.liberou),
        sistema::tamanho(rss0 as i64),
        sistema::tamanho(rss1 as i64),
        sistema::tamanho(z1 - z0),
        t_congela.as_millis(),
        format!("{:.1}", t_total.as_secs_f64()).replace('.', ",")
    );
    if let Some(a) = aviso_cg {
        s.push_str("\n");
        s.push_str(&a);
    }
    for a in aviso {
        s.push_str("\naviso: ");
        s.push_str(&a);
    }
    Ok(s)
}

/// Devolve cada processo pro cgroup de onde veio e apaga o nosso.
fn devolver_cgroups(r: &Registro) {
    let (Some(c), Some(raiz)) = (&r.cg, cg::montagem()) else { return };
    if !r.devolver {
        return;
    }
    for (q, o) in &r.procs {
        if o != "-" {
            cg::mover(&raiz.join(o.trim_start_matches('/')), *q);
        }
    }
    // quem não tinha origem anotada (nasceu depois) vai pra raiz
    for q in cg::procs(c) {
        cg::mover(&raiz, q);
    }
    cg::apagar(c);
}

/// Volta uma pausa. `quem` = uid de quem pediu.
pub fn voltar(cfg: &Config, pid: i32, quem: u32) -> Result<String, String> {
    let r = Registro::ler(pid).ok_or(format!("{} não está pausado", pid))?;
    if quem != 0 && r.uid != quem {
        return Err(format!("a pausa {} não é sua", pid));
    }
    let pids: Vec<i32> = match &r.cg {
        Some(c) => cg::procs(c),
        None => r.procs.iter().map(|x| x.0).collect(),
    };
    let t0 = Instant::now();
    let conselho = match cfg.pre_carga {
        PreCarga::Ler => Some(madv::LER),
        PreCarga::Willneed => Some(madv::MADV_WILLNEED),
        PreCarga::Nao => None,
    };
    let precarga = |p: &[i32]| {
        if let Some(c) = conselho {
            madv::em_paralelo(p, c, cfg.threads);
        }
    };
    if cfg.pre_carga_antes {
        precarga(&pids);
    }
    match &r.cg {
        Some(c) => {
            cg::congelar(c, false, Duration::from_secs(3));
        }
        None => {
            for (q, _) in &r.procs {
                unsafe { libc::kill(*q, libc::SIGCONT) };
            }
        }
    }
    let t_solto = t0.elapsed();
    if !cfg.pre_carga_antes {
        precarga(&pids);
    }
    let t_fim = t0.elapsed();
    devolver_cgroups(&r);
    r.apagar();
    let mut s = format!(
        "voltou {} (PID {}): rodando de novo em {} ms",
        r.nome,
        pid,
        t_solto.as_millis()
    );
    if conselho.is_some() && !cfg.pre_carga_antes {
        s.push_str(&format!(" (pré-carga junto terminou em {} s)", format!("{:.1}", t_fim.as_secs_f64()).replace('.', ",")));
    }
    Ok(s)
}

/// Volta tudo que estiver pausado (partida do daemon, finish do serviço, desligar).
/// Também descongela cgroup nosso que ficou congelado sem registro.
pub fn voltar_tudo(cfg: &Config) -> String {
    // aqui o que importa é soltar rápido: sem pré-carga
    let cfg = &Config { pre_carga: PreCarga::Nao, ..cfg.clone() };
    let mut s = String::new();
    for r in pausados() {
        match voltar(cfg, r.pid, 0) {
            Ok(m) => s.push_str(&m),
            Err(e) => s.push_str(&e),
        }
        s.push('\n');
    }
    if let Some(raiz) = cg::montagem() {
        if let Ok(d) = fs::read_dir(cg::base(&raiz)) {
            for e in d.flatten() {
                let p = e.path();
                if cg::congelado(&p) {
                    cg::congelar(&p, false, Duration::from_secs(1));
                    s.push_str(&format!("descongelei {} (sem registro)\n", p.display()));
                }
            }
        }
    }
    if s.is_empty() {
        s.push_str("nada pausado");
    }
    s.trim_end().to_string()
}

pub fn estado(cfg: &Config) -> String {
    let raiz = metodo(cfg);
    let mut s = format!(
        "método: {}\nswap livre: {} | RAM disponível: {}\n",
        match &raiz {
            Some(r) if cg::tem_memory(r) => format!("cgroup v2 com memory ({})", r.display()),
            Some(r) => format!("cgroup v2 sem memory ({}): congela pelo cgroup, devolve com process_madvise", r.display()),
            None => "sinal (SIGSTOP + process_madvise)".into(),
        },
        sistema::tamanho(sistema::swap_livre() as i64),
        sistema::tamanho(sistema::meminfo("MemAvailable") as i64)
    );
    let v = pausados();
    if v.is_empty() {
        s.push_str("nada pausado");
    }
    for r in v {
        s.push_str(&format!(
            "pausado: {} (PID {}, uid {}) por {} há {} s, liberou {}\n",
            r.nome,
            r.pid,
            r.uid,
            r.metodo,
            agora().saturating_sub(r.inicio),
            sistema::tamanho(r.liberou)
        ));
    }
    s.trim_end().to_string()
}
