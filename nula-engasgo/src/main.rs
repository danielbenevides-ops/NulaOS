//! nula-engasgo: o dedo-duro do engasgo do NulaOS.
//!
//! Quando o jogo engasga, anota quem causou: "às 21:03 o jogo travou 48 ms;
//! culpado: indexador usando a CPU do jogo". Mostra na hora (notify-send e uma
//! linha pro MangoHud) e guarda histórico.

mod bpf;
mod config;
mod culpa;
mod historico;
mod quadros;
mod sistema;

use culpa::{Evidencia, Proc, Regras, Tipo};
use quadros::{Detector, Engasgo, Fonte, Quadro};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::time::Duration;

const AJUDA: &str = "\
nula-engasgo: aponta quem fez o jogo engasgar

uso:
  nula-engasgo [daemon] [opções]   roda o vigia (o serviço runit/Nulit usa isso)
  nula-engasgo historico [N]       últimos N engasgos (padrão 20) e culpados repetidos
  nula-engasgo estado              o que o vigia está fazendo agora
  nula-engasgo checar              testa se o eBPF carrega neste kernel

opções do daemon:
  --conf ARQ        config (padrão /etc/nula-engasgo.conf)
  --pid PID         vigia esse processo como jogo (pode repetir; ignora o nula-gamer)
  --nome NOME       vigia processos com esse nome
  --quadros ARQ|-   lê os tempos de quadro desse CSV (formato MangoHud) ou da entrada
  -o chave=valor    muda uma opção da config
  --sem-bpf         não usa eBPF (só disco/memória pelo PSI)
  --teste           imprime cada engasgo numa linha TAB pra scripts
";

struct Opcoes {
    comando: String,
    conf: String,
    pids: Vec<u32>,
    nomes: Vec<String>,
    quadros: Option<String>,
    extra: Vec<(String, String)>,
    sem_bpf: bool,
    teste: bool,
    resto: Vec<String>,
}

fn opcoes() -> Opcoes {
    let mut o = Opcoes { comando: "daemon".into(), conf: "/etc/nula-engasgo.conf".into(), pids: vec![], nomes: vec![], quadros: None, extra: vec![], sem_bpf: false, teste: false, resto: vec![] };
    let mut a = std::env::args().skip(1);
    let mut primeiro = true;
    while let Some(x) = a.next() {
        match x.as_str() {
            "--conf" => o.conf = a.next().unwrap_or_default(),
            "--pid" => o.pids.extend(a.next().unwrap_or_default().split(',').filter_map(|p| p.trim().parse::<u32>().ok())),
            "--nome" => o.nomes.push(a.next().unwrap_or_default()),
            "--quadros" => o.quadros = a.next(),
            "-o" => {
                if let Some((k, v)) = a.next().unwrap_or_default().split_once('=') {
                    o.extra.push((k.trim().into(), v.trim().into()));
                }
            }
            "--sem-bpf" => o.sem_bpf = true,
            "--teste" => o.teste = true,
            "-h" | "--help" | "ajuda" => o.comando = "ajuda".into(),
            c if primeiro && !c.starts_with('-') => o.comando = c.into(),
            c => o.resto.push(c.into()),
        }
        primeiro = false;
    }
    o
}

fn main() {
    let o = opcoes();
    let mut cfg = config::Config::ler(&o.conf);
    for (k, v) in &o.extra {
        if !cfg.aplicar(k, v) {
            eprintln!("nula-engasgo: opção desconhecida {k}={v}");
        }
    }
    match o.comando.as_str() {
        "daemon" => daemon(cfg, o),
        "historico" | "historia" | "engasgos" => mostrar_historico(&cfg, &o.resto),
        "estado" => {
            let p = format!("{}/estado", cfg.pasta_run);
            match fs::read_to_string(&p) {
                Ok(t) => print!("{t}"),
                Err(_) => println!("vigia parado (sem {p})"),
            }
        }
        "checar" => checar(),
        "ajuda" => print!("{AJUDA}"),
        c => {
            eprintln!("comando desconhecido: {c}\n");
            eprint!("{AJUDA}");
            std::process::exit(2);
        }
    }
}

fn checar() {
    match bpf::Engasgo::carregar() {
        Ok(mut e) => {
            println!("eBPF: carregou (verificador ok), disco por processo: {}", if e.disco_ok { "sim" } else { "não" });
            match e.ligar() {
                Ok(()) => println!("tracepoints: ligados"),
                Err(err) => println!("tracepoints: falhou ({err})"),
            }
            e.desligar();
        }
        Err(err) => println!("eBPF: não carregou ({err})\nsem eBPF o vigia só aponta disco/memória (pelo PSI)"),
    }
    for f in ["/proc/pressure/io", "/proc/pressure/memory"] {
        println!("{f}: {}", if fs::metadata(f).is_ok() { "ok" } else { "não existe (kernel sem PSI)" });
    }
    println!("notify-send: {}", sistema::no_path("notify-send").unwrap_or_else(|| "não instalado".into()));
}

fn mostrar_historico(cfg: &config::Config, resto: &[String]) {
    let n: usize = resto.first().and_then(|x| x.parse().ok()).unwrap_or(20);
    let regs = historico::ler(&cfg.historico);
    if regs.is_empty() {
        println!("nenhum engasgo anotado ainda ({})", cfg.historico);
        return;
    }
    let ini = regs.len().saturating_sub(n);
    for r in &regs[ini..] {
        println!("{}", r.humano(true));
    }
    let com = regs.iter().filter(|r| r.tipo != Tipo::Nenhum).count();
    println!("\n{} engasgos anotados, {} com culpado.", regs.len(), com);
    let rep = historico::repetidos(&regs, cfg.sugerir_apos.max(1));
    if !rep.is_empty() {
        let ja = config::pausados_no_gamer(&cfg.conf_gamer);
        println!("\nculpados repetidos:");
        for (chave, nome, serv, vezes) in rep {
            println!("  - {}", historico::sugestao(&chave, &nome, &serv, vezes, &ja));
        }
    }
}

// ------------------------------------------------------------------ daemon

#[derive(Clone, Copy)]
struct Amostra {
    t: u64,
    io: u64,
    mem: u64,
    majflt: u64,
}

struct Daemon {
    cfg: config::Config,
    o: Opcoes,
    bpf: Option<bpf::Engasgo>,
    bpf_msg: String,
    jogos: Vec<(u32, String)>,
    jogos_marca: (i64, i64, u64),
    tids_conhecidos: HashSet<u32>,
    fonte: Option<Fonte>,
    det: Detector,
    pend: Vec<Engasgo>,
    amostras: VecDeque<Amostra>,
    psi_io: sistema::Leitor,
    psi_mem: sistema::Leitor,
    stats: Vec<sistema::Leitor>,
    buf_k: Vec<u8>,
    buf_v: Vec<u8>,
    ultima_notif: u64,
    ultimo_lento: u64,
    total: u64,
    avisados: HashSet<String>,
}

fn daemon(cfg: config::Config, o: Opcoes) {
    let _ = fs::create_dir_all(&cfg.pasta_run);
    let trava = match fs::OpenOptions::new().create(true).truncate(false).write(true).open(format!("{}/trava", cfg.pasta_run)) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("nula-engasgo: não consegui criar {}/trava: {e}", cfg.pasta_run);
            std::process::exit(1);
        }
    };
    if unsafe { libc::flock(trava.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        eprintln!("nula-engasgo: já tem um vigia rodando ({})", cfg.pasta_run);
        std::process::exit(1);
    }
    if o.quadros.is_none() && cfg.pasta_mangohud.starts_with(&cfg.pasta_run) {
        // pasta onde o MangoHud do usuário grava (como /tmp: todo mundo escreve, só o dono apaga)
        if fs::create_dir_all(&cfg.pasta_mangohud).is_ok() {
            let _ = fs::set_permissions(&cfg.pasta_mangohud, fs::Permissions::from_mode(0o1777));
        }
    }
    if cfg.travar_memoria {
        // ONFAULT: trava só o que for usado (não as pilhas inteiras das threads)
        unsafe { libc::mlockall(libc::MCL_CURRENT | libc::MCL_FUTURE | libc::MCL_ONFAULT) };
    }
    // o vigia não pode virar culpado: prioridade baixa
    unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 10) };

    let (bpf, bpf_msg) = if o.sem_bpf {
        (None, "desligado (--sem-bpf)".to_string())
    } else {
        match bpf::Engasgo::carregar() {
            Ok(b) => (Some(b), "carregado".to_string()),
            Err(e) => {
                eprintln!("nula-engasgo: eBPF não carregou ({e}); sigo só com disco/memória");
                (None, format!("falhou: {}", e.to_string().lines().next().unwrap_or("")))
            }
        }
    };
    let fonte = o.quadros.as_ref().map(|q| Fonte::novo(q, true, 0));
    let mut d = Daemon {
        det: Detector::novo(cfg.janela_quadros, cfg.fator, cfg.minimo_ms),
        psi_io: sistema::Leitor::abrir("/proc/pressure/io"),
        psi_mem: sistema::Leitor::abrir("/proc/pressure/memory"),
        cfg,
        o,
        bpf,
        bpf_msg,
        jogos: vec![],
        jogos_marca: (0, 0, 0),
        tids_conhecidos: HashSet::new(),
        fonte,
        pend: vec![],
        amostras: VecDeque::with_capacity(512),
        stats: vec![],
        buf_k: vec![],
        buf_v: vec![],
        ultima_notif: 0,
        ultimo_lento: 0,
        total: 0,
        avisados: HashSet::new(),
    };
    eprintln!("nula-engasgo: vigia de pé (eBPF {})", d.bpf_msg);
    d.gravar_estado();
    d.laco();
}

impl Daemon {
    fn laco(&mut self) {
        let mut quadros = Vec::new();
        let mut proximo_lento = 0u64;
        loop {
            let agora = sistema::mono_ns();
            if agora >= proximo_lento {
                proximo_lento = agora + 1_000_000_000;
                self.cada_segundo();
            }
            let ativo = !self.jogos.is_empty() || self.o.quadros.is_some();
            if !ativo {
                std::thread::sleep(Duration::from_millis(1000));
                continue;
            }
            self.amostrar(agora);
            quadros.clear();
            if let Some(f) = self.fonte.as_mut() {
                f.ler(agora, &mut quadros);
            }
            for &q in &quadros {
                self.quadro(q);
            }
            let espera = (self.cfg.margem_ms + self.cfg.tique_ms) * 1_000_000;
            let mut i = 0;
            while i < self.pend.len() {
                if agora >= self.pend[i].fim + espera {
                    let e = self.pend.remove(i);
                    self.analisar(&e);
                } else {
                    i += 1;
                }
            }
            std::thread::sleep(Duration::from_millis(self.cfg.tique_ms.max(5)));
        }
    }

    fn quadro(&mut self, q: Quadro) {
        let Some(e) = self.det.ver(q) else { return };
        let margem = self.cfg.margem_ms * 1_000_000;
        if let Some(u) = self.pend.last_mut() {
            if e.inicio <= u.fim + margem {
                // dois engasgos colados viram um
                u.ms += e.ms;
                u.quadros += e.quadros;
                u.fim = u.fim.max(e.fim);
                return;
            }
        }
        self.pend.push(e);
    }

    fn cada_segundo(&mut self) {
        let mudou = self.atualizar_jogos();
        if mudou {
            self.trocar_jogos();
        }
        if !self.jogos.is_empty() {
            self.aprender_threads();
            if self.o.quadros.is_none() {
                self.achar_csv();
            }
        }
        let _ = self.ultimo_lento;
    }

    fn atualizar_jogos(&mut self) -> bool {
        let novos: Vec<(u32, String)> = if !self.o.pids.is_empty() {
            self.o.pids.iter().filter(|&&p| sistema::existe(p)).map(|&p| (p, sistema::comm(p).unwrap_or_default())).collect()
        } else if !self.o.nomes.is_empty() {
            sistema::pids().into_iter().filter_map(|p| sistema::comm(p).filter(|c| self.o.nomes.iter().any(|n| n == c)).map(|c| (p, c))).collect()
        } else {
            let md = fs::metadata(&self.cfg.arquivo_jogos);
            let marca = md.as_ref().map(|m| (m.mtime(), m.mtime_nsec(), m.ino())).unwrap_or((0, 0, 0));
            if marca == self.jogos_marca && self.jogos.iter().all(|(p, _)| sistema::existe(*p)) {
                return false;
            }
            self.jogos_marca = marca;
            fs::read_to_string(&self.cfg.arquivo_jogos)
                .unwrap_or_default()
                .lines()
                .filter_map(|l| {
                    let (p, n) = l.trim().split_once(char::is_whitespace).unwrap_or((l.trim(), ""));
                    let p: u32 = p.parse().ok()?;
                    sistema::existe(p).then(|| (p, n.trim().to_string()))
                })
                .collect()
        };
        let mut a: Vec<u32> = novos.iter().map(|x| x.0).collect();
        let mut b: Vec<u32> = self.jogos.iter().map(|x| x.0).collect();
        a.sort();
        b.sort();
        if a == b {
            return false;
        }
        self.jogos = novos;
        true
    }

    fn trocar_jogos(&mut self) {
        self.det.zerar();
        self.pend.clear();
        self.tids_conhecidos.clear();
        self.stats = self.jogos.iter().map(|(p, _)| sistema::Leitor::abrir(&format!("/proc/{p}/stat"))).collect();
        if self.o.quadros.is_none() {
            self.fonte = None;
        }
        let nomes: Vec<String> = self.jogos.iter().map(|(p, n)| format!("{n}({p})")).collect();
        if let Some(b) = self.bpf.as_mut() {
            b.desligar();
            b.mapas["jogo"].limpar();
            if !self.jogos.is_empty() {
                for (p, _) in &self.jogos {
                    let _ = b.mapas["jogo"].por(&p.to_ne_bytes(), &1u32.to_ne_bytes());
                }
                if let Err(e) = b.ligar() {
                    eprintln!("nula-engasgo: não liguei os tracepoints ({e}); sigo só com disco/memória");
                    self.bpf_msg = format!("falhou ao ligar: {e}");
                    self.bpf = None;
                } else {
                    self.bpf_msg = "ligado".into();
                }
            } else {
                self.bpf_msg = "carregado, desligado (sem jogo)".into();
            }
        }
        if self.jogos.is_empty() {
            eprintln!("nula-engasgo: sem jogo, vigia parado");
        } else {
            eprintln!("nula-engasgo: vigiando {}", nomes.join(", "));
        }
        self.gravar_estado();
    }

    /// põe as threads do jogo no mapa (o BPF também aprende sozinho quando elas rodam)
    fn aprender_threads(&mut self) {
        let Some(b) = self.bpf.as_ref() else { return };
        for (p, _) in &self.jogos {
            for t in sistema::threads(*p) {
                if self.tids_conhecidos.insert(t) {
                    let _ = b.mapas["tids"].por(&t.to_ne_bytes(), &p.to_ne_bytes());
                }
            }
        }
        if self.tids_conhecidos.len() > 50_000 {
            self.tids_conhecidos.clear();
        }
    }

    fn achar_csv(&mut self) {
        let Some(novo) = quadros::csv_mais_novo(&self.cfg.pasta_mangohud, 10) else { return };
        if self.fonte.as_ref().map(|f| f.caminho == novo).unwrap_or(false) {
            return;
        }
        // só encurta logs da nossa pasta (tmpfs); nunca os do usuário em outro lugar
        let encurtar = if self.cfg.pasta_mangohud.starts_with(&self.cfg.pasta_run) { self.cfg.encurtar_kb * 1024 } else { 0 };
        eprintln!("nula-engasgo: lendo quadros de {novo}");
        self.fonte = Some(Fonte::novo(&novo, false, encurtar));
        self.det.zerar();
        self.gravar_estado();
    }

    fn amostrar(&mut self, agora: u64) {
        let io = self.psi_io.ler().and_then(sistema::parse_psi_some).unwrap_or(0);
        let mem = self.psi_mem.ler().and_then(sistema::parse_psi_some).unwrap_or(0);
        let majflt = self.stats.iter_mut().filter_map(|l| l.ler().and_then(sistema::parse_stat).map(|s| s.majflt)).sum();
        if self.amostras.len() >= 512 {
            self.amostras.pop_front();
        }
        self.amostras.push_back(Amostra { t: agora, io, mem, majflt });
    }

    /// variação entre os instantes a e b (valores da amostra mais perto)
    fn delta(&self, a: u64, b: u64, f: impl Fn(&Amostra) -> u64) -> Option<f64> {
        let antes = self.amostras.iter().rev().find(|s| s.t <= a).or_else(|| self.amostras.front())?;
        let depois = self.amostras.iter().find(|s| s.t >= b).or_else(|| self.amostras.back())?;
        if depois.t <= antes.t {
            return None;
        }
        Some(f(depois).saturating_sub(f(antes)) as f64)
    }

    /// linha de base robusta: mediana da taxa entre amostras seguidas × duração da janela
    /// (um pico isolado na base não infla o "normal")
    fn base_mediana(&self, a: u64, b: u64, jan_ns: u64, f: impl Fn(&Amostra) -> u64) -> f64 {
        let s: Vec<&Amostra> = self.amostras.iter().filter(|s| s.t >= a && s.t <= b).collect();
        let mut taxas: Vec<f64> = s.windows(2).filter(|w| w[1].t > w[0].t).map(|w| f(w[1]).saturating_sub(f(w[0])) as f64 / (w[1].t - w[0].t) as f64).collect();
        if taxas.is_empty() {
            return 0.0;
        }
        taxas.sort_by(|x, y| x.partial_cmp(y).unwrap());
        taxas[taxas.len() / 2] * jan_ns as f64
    }

    fn analisar(&mut self, e: &Engasgo) {
        let margem = self.cfg.margem_ms * 1_000_000;
        let ini = e.inicio.saturating_sub(margem);
        let fim = e.fim + margem;
        let base_ini = ini.saturating_sub(5_000_000_000);
        let base_fim = ini.saturating_sub(300_000_000);

        let jogo_tg: HashSet<u32> = self.jogos.iter().map(|x| x.0).collect();
        let mut ev = Evidencia { quadro_ms: e.ms, mediana_ms: e.mediana * e.quadros as f64, bpf: self.bpf.is_some(), ..Default::default() };
        // quanto o quadro "devia" ter durado: mediana × nº de quadros lentos

        let us = |v: Option<f64>| v.unwrap_or(0.0) / 1000.0;
        let jan_ns = fim - ini;
        ev.psi_io_ms = us(self.delta(ini, fim, |s| s.io));
        ev.psi_io_base_ms = self.base_mediana(base_ini, base_fim, jan_ns, |s| s.io) / 1000.0;
        ev.psi_mem_ms = us(self.delta(ini, fim, |s| s.mem));
        ev.psi_mem_base_ms = self.base_mediana(base_ini, base_fim, jan_ns, |s| s.mem) / 1000.0;
        ev.majflt = self.delta(ini, fim, |s| s.majflt).unwrap_or(0.0);
        ev.majflt_base = self.base_mediana(base_ini, base_fim, jan_ns, |s| s.majflt);

        let mut nomes_bpf: HashMap<u32, String> = HashMap::new();
        if let Some(b) = self.bpf.as_ref() {
            let dentro = |balde: u32| {
                let t = bpf::balde_ns(balde);
                t + (1 << bpf::BALDE_SHIFT) > ini && t < fim
            };
            let na_base = |balde: u32| {
                let t = bpf::balde_ns(balde);
                t >= base_ini && t + (1 << bpf::BALDE_SHIFT) <= base_fim
            };
            let baldes_jan = (bpf::balde(fim - 1) - bpf::balde(ini) + 1) as f64;
            let baldes_base = ((base_fim - base_ini) >> bpf::BALDE_SHIFT).max(1) as usize;
            let mut cpu: HashMap<u32, f64> = HashMap::new();
            // sono D por thread do jogo: na janela e balde a balde na base
            let mut d_jan: HashMap<u32, f64> = HashMap::new();
            let mut d_base: HashMap<u32, Vec<f64>> = HashMap::new();
            let n = b.mapas["roubo"].ler_tudo(&mut self.buf_k, &mut self.buf_v);
            for i in 0..n {
                let (balde, tg, ns, comm) = registro(&self.buf_k, &self.buf_v, i);
                let ms = ns as f64 / 1e6;
                if tg == bpf::ESPERA_CPU {
                    if dentro(balde) {
                        ev.espera_cpu_ms += ms;
                    }
                } else if tg & bpf::BLOQUEIO != 0 {
                    let tid = tg & !bpf::BLOQUEIO;
                    if dentro(balde) {
                        *d_jan.entry(tid).or_default() += ms;
                    } else if na_base(balde) {
                        d_base.entry(tid).or_default().push(ms);
                    }
                } else if dentro(balde) {
                    *cpu.entry(tg).or_default() += ms;
                    nomes_bpf.entry(tg).or_insert(comm);
                }
            }
            // a thread que mais saiu do normal dela (mediana por balde × baldes da janela)
            for (tid, ms) in d_jan {
                let mut v = d_base.remove(&tid).unwrap_or_default();
                v.resize(baldes_base.max(v.len()), 0.0);
                v.sort_by(|a, b| a.partial_cmp(b).unwrap());
                let esperado = v[v.len() / 2] * baldes_jan;
                if ms - esperado > ev.bloqueio_ms - ev.bloqueio_base_ms {
                    ev.bloqueio_ms = ms;
                    ev.bloqueio_base_ms = esperado;
                }
            }
            let mut disco: HashMap<u32, u64> = HashMap::new();
            if b.disco_ok {
                let n = b.mapas["disco"].ler_tudo(&mut self.buf_k, &mut self.buf_v);
                for i in 0..n {
                    let (balde, tg, bytes, comm) = registro(&self.buf_k, &self.buf_v, i);
                    if dentro(balde) {
                        *disco.entry(tg).or_default() += bytes;
                        nomes_bpf.entry(tg).or_insert(comm);
                    }
                }
            }
            // páginas sujadas nos últimos 5 s: o kernel grava depois, em nome de quem sujou
            let n = b.mapas["sujo"].ler_tudo(&mut self.buf_k, &mut self.buf_v);
            for i in 0..n {
                let (balde, tg, bytes, comm) = registro(&self.buf_k, &self.buf_v, i);
                let t = bpf::balde_ns(balde);
                if t + (1 << bpf::BALDE_SHIFT) > base_ini && t < fim {
                    *disco.entry(tg).or_default() += bytes;
                    nomes_bpf.entry(tg).or_insert(comm);
                }
            }
            let servicos = sistema::servicos_runit();
            let proc_de = |tg: u32| -> Proc {
                let comm_bpf = nomes_bpf.get(&tg).cloned().unwrap_or_default();
                let vivo = sistema::comm(tg);
                let nome = vivo.clone().unwrap_or(comm_bpf);
                let kernel = sistema::e_kernel(tg).unwrap_or_else(|| sistema::parece_kernel(&nome));
                let jogo = jogo_tg.contains(&tg);
                let nome = if kernel { sistema::nome_kernel(&nome) } else { nome };
                let servico = if kernel || jogo || vivo.is_none() { None } else { sistema::servico_de(tg, &servicos) };
                Proc { tgid: tg, nome, kernel, jogo, servico }
            };
            let mut cpu: Vec<(u32, f64)> = cpu.into_iter().collect();
            cpu.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
            ev.cpu = cpu.into_iter().take(8).map(|(tg, ms)| (proc_de(tg), ms)).collect();
            let mut disco: Vec<(u32, u64)> = disco.into_iter().collect();
            disco.sort_by(|a, b| b.1.cmp(&a.1));
            ev.disco = disco.into_iter().take(8).map(|(tg, by)| (proc_de(tg), by)).collect();
        }

        let v = culpa::eleger(&ev, &Regras { minima_ms: self.cfg.culpa_minima_ms, fracao: self.cfg.culpa_fracao });
        let jogo = self.jogos.first().map(|x| x.1.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| "o jogo".into());
        let reg = historico::Registro::novo(sistema::agora_epoch() - ((sistema::mono_ns().saturating_sub(e.fim)) / 1_000_000_000) as i64, &jogo, e.ms, ev.mediana_ms, &v);
        self.total += 1;

        eprintln!("nula-engasgo: {}", reg.humano(false));
        if self.o.teste {
            let nome = v.culpado.as_ref().map(|p| p.nome.clone()).unwrap_or_else(|| "-".into());
            println!(
                "ENGASGO\t{}\t{}\t{:.1}\t{}\t{}\t{:.1}\tcpu_espera={:.1}\tbloq={:.1}/{:.1}\tpsi_io={:.1}/{:.1}\tpsi_mem={:.1}\tmajflt={:.0}\tcpu={}\tdisco={}",
                e.inicio, e.fim, e.ms, v.tipo.nome(), nome, v.explica_ms, ev.espera_cpu_ms, ev.bloqueio_ms, ev.bloqueio_base_ms, ev.psi_io_ms, ev.psi_io_base_ms, ev.psi_mem_ms, ev.majflt,
                ev.cpu.iter().take(3).map(|(p, ms)| format!("{}:{:.1}", p.nome, ms)).collect::<Vec<_>>().join(","),
                ev.disco.iter().take(3).map(|(p, b)| format!("{}:{}k", p.nome, b / 1024)).collect::<Vec<_>>().join(",")
            );
            use std::io::Write;
            let _ = std::io::stdout().flush();
        }
        if let Err(err) = historico::anotar(&self.cfg.historico, &reg) {
            eprintln!("nula-engasgo: não gravei o histórico: {err}");
        }
        let _ = sistema::gravar(&format!("{}/overlay", self.cfg.pasta_run), &format!("{}\n", reg.curta()));
        let _ = sistema::gravar(&format!("{}/ultimo", self.cfg.pasta_run), &format!("{}\n", reg.humano(false)));
        if v.tipo != Tipo::Nenhum {
            self.notificar(&format!("Engasgo de {:.0} ms", e.ms), &v.frase);
        }
        // mesmo culpado de novo? sugere pausar (uma vez por culpado em cada execução)
        if !reg.chave.is_empty() && !self.avisados.contains(&reg.chave) {
            let regs = historico::ler(&self.cfg.historico);
            let vezes = regs.iter().filter(|r| r.chave == reg.chave).count();
            if vezes >= self.cfg.sugerir_apos {
                let ja = config::pausados_no_gamer(&self.cfg.conf_gamer);
                let s = historico::sugestao(&reg.chave, &reg.culpado, &reg.servico, vezes, &ja);
                eprintln!("nula-engasgo: {s}");
                self.notificar("Culpado repetido", &s);
                self.avisados.insert(reg.chave.clone());
            }
        }
        self.gravar_estado();
    }

    fn notificar(&mut self, titulo: &str, texto: &str) {
        if !self.cfg.notificar {
            return;
        }
        let agora = sistema::mono_ns();
        if self.ultima_notif != 0 && agora - self.ultima_notif < self.cfg.notificar_intervalo_s * 1_000_000_000 {
            return;
        }
        let Some(ns) = sistema::no_path("notify-send") else { return };
        let Some(pid) = self.jogos.first().map(|x| x.0) else { return };
        let Some(s) = sistema::sessao_de(pid) else { return };
        if !s.env.iter().any(|(k, _)| k == "DBUS_SESSION_BUS_ADDRESS" || k == "XDG_RUNTIME_DIR") {
            return;
        }
        self.ultima_notif = agora;
        use std::os::unix::process::CommandExt;
        let mut c = std::process::Command::new(ns);
        c.args(["-a", "nula-engasgo", "-u", "low", "-t", "5000", titulo, texto]).env_clear().env("PATH", "/usr/bin:/bin").envs(s.env.iter().map(|(k, v)| (k, v)));
        if unsafe { libc::geteuid() } == 0 {
            c.uid(s.uid).gid(s.gid);
        }
        c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        if let Ok(mut filho) = c.spawn() {
            std::thread::spawn(move || {
                let _ = filho.wait();
            });
        }
    }

    fn gravar_estado(&self) {
        let jogos: Vec<String> = self.jogos.iter().map(|(p, n)| format!("{n} ({p})")).collect();
        let t = format!(
            "jogos: {}\nquadros: {}\nebpf: {}\nengasgos nesta execução: {}\n",
            if jogos.is_empty() { "nenhum".into() } else { jogos.join(", ") },
            self.fonte.as_ref().map(|f| f.caminho.clone()).unwrap_or_else(|| format!("esperando um CSV do MangoHud em {}", self.cfg.pasta_mangohud)),
            self.bpf_msg,
            self.total
        );
        let _ = sistema::gravar(&format!("{}/estado", self.cfg.pasta_run), &t);
    }
}

/// i-ésimo registro de um mapa roubo/disco: (balde, tgid, ns ou bytes, comm)
fn registro(k: &[u8], v: &[u8], i: usize) -> (u32, u32, u64, String) {
    let k = &k[i * 8..i * 8 + 8];
    let v = &v[i * 32..i * 32 + 32];
    let balde = u32::from_ne_bytes(k[0..4].try_into().unwrap());
    let tg = u32::from_ne_bytes(k[4..8].try_into().unwrap());
    let ns = u64::from_ne_bytes(v[0..8].try_into().unwrap());
    let c = &v[16..32];
    let fim = c.iter().position(|&b| b == 0).unwrap_or(16);
    (balde, tg, ns, String::from_utf8_lossy(&c[..fim]).into_owned())
}
