//! nula-gamer (protótipo "leve"): o sistema decide sozinho entre
//! ausente < eco < ativo < jogo(nível 0..3), por comportamento, sem comando.
//!
//! Arquitetura defensiva igual à do nula-gamer: uma instância só (flock), memória travada
//! (mlockall), diário dos valores originais em /run, tudo que falha vira aviso.

mod ajustes;
mod config;
mod detecta;
mod estado;
mod gpuproc;
mod memoria;
mod netlink;
mod sinais;

use ajustes::{dir_run, Ajustes, Modo};
use config::Config;
use std::collections::BTreeMap;
use std::fs;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixDatagram;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::{Duration, Instant};

static SINAL: AtomicI32 = AtomicI32::new(0);

extern "C" fn ao_sinal(s: libc::c_int) {
    SINAL.store(s, Ordering::SeqCst);
}

fn log(m: &str) {
    eprintln!("nula-gamer: {}", m);
}

fn caminho_config() -> PathBuf {
    std::env::var_os("NULA_GAMER_CONFIG").map(PathBuf::from).unwrap_or_else(|| "/etc/nula-gamer.conf".into())
}

#[derive(Clone, Copy, PartialEq)]
enum Forcar {
    Auto,
    Jogo,
    Eco,
}

struct Jogo {
    motivo: String,
    chave: Option<String>,
    /// achado pela GPU (não por nome): sai se ficar sem usar GPU muito tempo
    por_comportamento: bool,
    parado_desde: Option<Instant>,
    /// pidfd: fica legível quando o processo termina (kernel 5.3+). -1 se não deu.
    pidfd: i32,
}

fn pidfd_abrir(pid: i32) -> i32 {
    unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) as i32 }
}

struct Daemon {
    cfg: Config,
    aj: Ajustes,
    modo: Modo,
    forcar: Forcar,
    jogos: BTreeMap<i32, Jogo>,
    saida_em: Option<Instant>,
    scx: Option<Child>,
    scx_cmd: String,
    maq: estado::Maquina,
    entrada: sinais::Entrada,
    gpuproc: gpuproc::GpuProc,
    mem: memoria::Memoria,
    gpu_media: f32,
    gpu_pico: f32,
    psi: f32,
    audio: bool,
    nivel_inicial: Option<u8>,
    inicio: Instant,
}

impl Daemon {
    fn entradas(&self) -> estado::Entradas {
        estado::Entradas {
            agora_s: self.inicio.elapsed().as_secs_f64(),
            ocioso_s: self.entrada.ocioso_s(),
            psi_cpu: self.psi,
            gpu: self.gpu_media,
            gpu_pico: self.gpu_pico,
            audio: self.audio,
            tem_jogo: !self.jogos.is_empty() || self.saida_em.is_some(),
            nivel_inicial: self.nivel_inicial,
        }
    }

    /// `rodar`: dá um passo na máquina de estados (só em amostra, toque ou jogo abrindo/fechando;
    /// um exec qualquer do sistema não conta como amostra, senão a histerese viraria bagunça).
    fn querido(&mut self, rodar: bool) -> Modo {
        let e = self.entradas();
        let auto = if rodar || e.tem_jogo != self.maq.modo.eh_jogo() { self.maq.passo(&e, &self.cfg.lim) } else { self.maq.modo };
        match self.forcar {
            Forcar::Jogo => Modo::Jogo(estado::NIVEL_MAX),
            Forcar::Eco => Modo::Eco,
            Forcar::Auto => auto,
        }
    }

    fn novo_jogo(&mut self, pid: i32, motivo: String, chave: Option<String>, por_comportamento: bool) {
        log(&format!("jogo: pid {} ({})", pid, motivo));
        if self.jogos.is_empty() && self.saida_em.is_none() {
            self.nivel_inicial = chave.as_deref().and_then(|k| self.mem.nivel(k));
        }
        let pidfd = pidfd_abrir(pid);
        self.jogos.insert(pid, Jogo { motivo, chave, por_comportamento, parado_desde: None, pidfd });
        self.saida_em = None;
        self.prioridade(pid);
    }

    fn olhar(&mut self, pid: i32) {
        if self.jogos.contains_key(&pid) {
            return;
        }
        if let Some(p) = detecta::ler(pid) {
            let chave = detecta::chave(&p);
            if let Some(motivo) = detecta::eh_jogo(&p, &self.cfg) {
                self.novo_jogo(pid, motivo, chave, false);
            } else if let Some(n) = chave.as_deref().and_then(|k| self.mem.nivel(k)) {
                // aprendido: já entra no exec, no nível que costuma usar
                self.novo_jogo(pid, format!("memória, nível {}", n), chave, false);
            }
        }
    }

    /// nice e ionice em todas as threads do jogo
    fn prioridade(&self, pid: i32) {
        let tasks: Vec<i32> = fs::read_dir(format!("/proc/{}/task", pid))
            .map(|rd| rd.flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect())
            .unwrap_or_else(|_| vec![pid]);
        for t in tasks {
            unsafe {
                if self.cfg.nice_jogo < 0 {
                    *libc::__errno_location() = 0;
                    let atual = libc::getpriority(libc::PRIO_PROCESS, t as u32);
                    if atual > self.cfg.nice_jogo {
                        libc::setpriority(libc::PRIO_PROCESS, t as u32, self.cfg.nice_jogo);
                    }
                }
                if self.cfg.ionice_jogo {
                    // IOPRIO_WHO_PROCESS=1, classe best-effort (2), nível 0
                    libc::syscall(libc::SYS_ioprio_set, 1, t, 2 << 13);
                }
            }
        }
    }

    fn varrer(&mut self) {
        let vivos: Vec<i32> = self.jogos.keys().copied().collect();
        for p in vivos {
            if !std::path::Path::new(&format!("/proc/{}", p)).exists() {
                self.saiu(p);
            } else {
                self.prioridade(p);
            }
        }
        for p in detecta::pids() {
            self.olhar(p);
        }
    }

    fn saiu(&mut self, pid: i32) {
        if let Some(j) = self.jogos.remove(&pid) {
            if j.pidfd >= 0 {
                unsafe { libc::close(j.pidfd) };
            }
            log(&format!("saiu: pid {} ({})", pid, j.motivo));
            if self.cfg.aprender {
                if let (Some(k), Some(n)) = (j.chave.as_deref(), self.maq.nivel_tipico()) {
                    self.mem.lembrar(k, n);
                    log(&format!("aprendi: {} usa nível {}", k, n));
                }
            }
            if self.jogos.is_empty() {
                self.saida_em = Some(Instant::now() + Duration::from_secs(self.cfg.espera_saida_s));
            }
        }
    }

    /// Lê os sinais (barato) e, se a GPU está ocupada sem jogo conhecido, procura quem é.
    fn amostrar(&mut self) {
        if self.modo != Modo::Ausente {
            self.entrada.sondar();
        }
        let g = sinais::gpu_ocupada(&self.aj.hw.gpus).unwrap_or(0.0);
        // média móvel curta: um quadro de carregamento não derruba nem sobe nível sozinho
        self.gpu_media = 0.5 * self.gpu_media + 0.5 * g;
        self.gpu_pico = g;
        self.psi = sinais::psi_cpu();
        self.audio = sinais::audio_tocando();

        if self.cfg.detectar_comportamento {
            if self.jogos.is_empty() && self.saida_em.is_none() && self.gpu_media >= self.cfg.comportamento_gatilho {
                let achados = self.gpuproc.varrer(self.cfg.comportamento_gpu, 2, &self.cfg.ignorar_gpu);
                for (pid, f, nome) in achados {
                    let chave = detecta::ler(pid).and_then(|p| detecta::chave(&p));
                    self.novo_jogo(pid, format!("comportamento: {} usa {:.0}% da GPU", nome, f), chave, true);
                }
            } else if self.jogos.is_empty() {
                self.gpuproc.esquecer();
            }
            // jogo achado pela GPU que parou de usar GPU por 2 min (era render/Blender, fechou a cena...)
            let cb: Vec<i32> = self.jogos.iter().filter(|(_, j)| j.por_comportamento).map(|(p, _)| *p).collect();
            for p in cb {
                let f = self.gpuproc.fatia(p).unwrap_or(0.0);
                let j = self.jogos.get_mut(&p).unwrap();
                if f < 5.0 {
                    let d = *j.parado_desde.get_or_insert(Instant::now());
                    if d.elapsed() >= Duration::from_secs(120) {
                        self.saiu(p);
                    }
                } else {
                    j.parado_desde = None;
                }
            }
        }
    }

    fn intervalo(&self) -> Duration {
        let s = match self.modo {
            Modo::Jogo(_) => self.cfg.amostra_s / 4.0,
            Modo::Ausente => self.cfg.amostra_s * 5.0,
            _ => self.cfg.amostra_s,
        };
        Duration::from_secs_f64(s)
    }

    fn trocar_scx(&mut self, cmd: &str) {
        let vivo = self.scx.as_mut().is_some_and(|c| c.try_wait().ok().flatten().is_none());
        if cmd == self.scx_cmd && (vivo || cmd.is_empty()) {
            return;
        }
        if let Some(mut c) = self.scx.take() {
            unsafe { libc::kill(c.id() as i32, libc::SIGINT) };
            let fim = Instant::now() + Duration::from_secs(3);
            while c.try_wait().ok().flatten().is_none() && Instant::now() < fim {
                std::thread::sleep(Duration::from_millis(50));
            }
            let _ = c.kill();
            let _ = c.wait();
        }
        self.scx_cmd = cmd.to_string();
        let mut partes = cmd.split_whitespace();
        if let Some(bin) = partes.next() {
            if !ajustes::r("/sys/kernel/sched_ext").exists() {
                log("kernel sem sched_ext, ficando no escalonador padrão");
                return;
            }
            match Command::new(bin).args(partes).spawn() {
                Ok(c) => self.scx = Some(c),
                Err(e) => log(&format!("não abriu {}: {}", bin, e)),
            }
        }
    }

    fn aplicar(&mut self, m: Modo) {
        for l in self.aj.aplicar(m, &self.cfg) {
            log(&l);
        }
        let cmd = if m.eh_jogo() { self.cfg.scx_jogo.clone() } else { self.cfg.scx_eco.clone() };
        self.trocar_scx(&cmd);
        self.modo = m;
        self.escrever_estado();
    }

    fn escrever_estado(&self) {
        let forcar = match self.forcar {
            Forcar::Auto => "auto",
            Forcar::Jogo => "jogo",
            Forcar::Eco => "eco",
        };
        let nivel = match self.modo {
            Modo::Jogo(n) => n.to_string(),
            _ => "-".into(),
        };
        let jogos: Vec<String> = self.jogos.iter().map(|(p, j)| format!("{} {}", p, j.motivo)).collect();
        let s = format!(
            "modo={}\nnivel={}\nforcado={}\ngpu={:.0}% psi_cpu={:.1}% audio={} ocioso={:.0}s entradas={}\n{}\njogos={}\naprendidos={}\n",
            self.modo.nome(),
            nivel,
            forcar,
            self.gpu_media,
            self.psi,
            if self.audio { "sim" } else { "nao" },
            self.entrada.ocioso_s(),
            self.entrada.quantos(),
            self.aj.hw.descrever(),
            jogos.join("; "),
            self.mem.len()
        );
        let tmp = dir_run().join("estado.tmp");
        if fs::write(&tmp, s).is_ok() {
            fs::rename(tmp, dir_run().join("estado")).ok();
        }
    }
}

fn travar_instancia() -> Option<fs::File> {
    let f = fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir_run().join("trava")).ok()?;
    if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return None;
    }
    Some(f)
}

fn daemon() -> i32 {
    fs::create_dir_all(dir_run()).ok();
    let Some(_trava) = travar_instancia() else {
        log("já tem um nula-gamer rodando");
        return 1;
    };
    let (cfg, avisos) = Config::carregar(&caminho_config());
    for a in avisos {
        log(&a);
    }
    if cfg.travar_memoria && unsafe { libc::mlockall(libc::MCL_CURRENT | libc::MCL_FUTURE) } != 0 {
        log("mlockall falhou (sem root?), seguindo sem travar memória");
    }
    unsafe {
        for s in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            libc::signal(s, ao_sinal as *const () as libc::sighandler_t);
        }
    }

    let mut aj = Ajustes::novo();
    if aj.carregar_diario() {
        log("achei diário de uma execução que caiu, restaurando antes de começar");
        for l in aj.restaurar() {
            log(&l);
        }
        aj = Ajustes::novo();
    }
    log(&aj.hw.descrever());

    let ctl_path = dir_run().join("ctl");
    let _ = fs::remove_file(&ctl_path);
    let ctl = UnixDatagram::bind(&ctl_path).ok();
    if let Some(c) = &ctl {
        c.set_nonblocking(true).ok();
    }

    let nl = match netlink::ProcConn::abrir() {
        Ok(n) => Some(n),
        Err(e) => {
            log(&format!("sem eventos do kernel ({}), varrendo /proc a cada 2 s", e));
            None
        }
    };
    let varredura = if nl.is_some() { Duration::from_secs(cfg.varredura_s) } else { Duration::from_secs(2) };

    let mut d = Daemon {
        cfg,
        aj,
        modo: Modo::Eco,
        forcar: Forcar::Auto,
        jogos: BTreeMap::new(),
        saida_em: None,
        scx: None,
        scx_cmd: "-".into(),
        maq: estado::Maquina::nova(),
        entrada: sinais::Entrada::nova(),
        gpuproc: Default::default(),
        mem: memoria::Memoria::carregar(),
        gpu_media: 0.0,
        gpu_pico: 0.0,
        psi: 0.0,
        audio: false,
        nivel_inicial: None,
        inicio: Instant::now(),
    };
    log(&format!("{} dispositivo(s) de entrada, {} jogo(s) aprendido(s)", d.entrada.quantos(), d.mem.len()));
    d.varrer();
    d.amostrar();
    let m = d.querido(true);
    d.aplicar(m);
    log(&format!("pronto, modo {}", d.modo.nome()));

    let mut prox_varredura = Instant::now() + varredura;
    let mut prox_amostra = Instant::now() + d.intervalo();
    let mut prox_lista_entrada = Instant::now() + Duration::from_secs(30);
    let mut eventos = vec![];
    loop {
        match SINAL.swap(0, Ordering::SeqCst) {
            0 => {}
            libc::SIGHUP => {
                let (c, av) = Config::carregar(&caminho_config());
                for a in av {
                    log(&a);
                }
                d.cfg = c;
                log("config recarregada");
                let m = d.querido(true);
                d.aplicar(m);
            }
            _ => break,
        }
        let agora = Instant::now();
        let mut prazo = prox_varredura.min(prox_amostra);
        if let Some(s) = d.saida_em {
            prazo = prazo.min(s);
        }
        let espera = prazo.saturating_duration_since(agora).as_millis().min(60_000) as i32;
        let mut fds = vec![];
        if let Some(n) = &nl {
            fds.push(libc::pollfd { fd: n.raw(), events: libc::POLLIN, revents: 0 });
        }
        if let Some(c) = &ctl {
            fds.push(libc::pollfd { fd: c.as_raw_fd(), events: libc::POLLIN, revents: 0 });
        }
        // fim de cada jogo pelo pidfd
        let n_jogos0 = fds.len();
        let pids_jogo: Vec<i32> = d.jogos.iter().filter(|(_, j)| j.pidfd >= 0).map(|(p, _)| *p).collect();
        for p in &pids_jogo {
            fds.push(libc::pollfd { fd: d.jogos[p].pidfd, events: libc::POLLIN, revents: 0 });
        }
        // ausente: teclado/mouse no poll principal, o primeiro toque acorda na hora
        let n_fixos = fds.len();
        if d.modo == Modo::Ausente {
            for fd in d.entrada.fds() {
                fds.push(libc::pollfd { fd, events: libc::POLLIN, revents: 0 });
            }
        }
        unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, espera.max(0)) };
        for (i, p) in pids_jogo.iter().enumerate() {
            if fds[n_jogos0 + i].revents != 0 {
                d.saiu(*p);
            }
        }
        let mut acordou = false;
        if fds[n_fixos..].iter().any(|p| p.revents != 0) {
            d.entrada.sondar();
            acordou = true;
        }

        if let Some(n) = &nl {
            let mut perdeu = false;
            n.ler(&mut eventos, &mut perdeu);
            for e in eventos.drain(..) {
                match e {
                    netlink::Evento::Olhar(p) => d.olhar(p),
                    netlink::Evento::Saiu(p) => d.saiu(p),
                }
            }
            if perdeu {
                prox_varredura = Instant::now();
            }
        }
        if let Some(c) = &ctl {
            let mut b = [0u8; 64];
            while let Ok(n) = c.recv(&mut b) {
                let cmd = String::from_utf8_lossy(&b[..n]).trim().to_string();
                d.forcar = match cmd.as_str() {
                    "jogo" => Forcar::Jogo,
                    "eco" => Forcar::Eco,
                    _ => Forcar::Auto,
                };
                log(&format!("pedido: {}", cmd));
                d.escrever_estado();
            }
        }
        if Instant::now() >= prox_varredura {
            d.varrer();
            prox_varredura = Instant::now() + varredura;
        }
        if d.saida_em.is_some_and(|s| Instant::now() >= s) {
            d.saida_em = None;
        }
        if Instant::now() >= prox_lista_entrada {
            d.entrada.atualizar_lista();
            prox_lista_entrada = Instant::now() + Duration::from_secs(30);
        }
        let amostrou = Instant::now() >= prox_amostra;
        if amostrou {
            d.amostrar();
        }
        let q = d.querido(amostrou || acordou);
        if amostrou || acordou {
            prox_amostra = Instant::now() + d.intervalo();
            if q == d.modo {
                d.escrever_estado();
            }
        }
        if q != d.modo {
            log(&format!("modo {:?} -> {:?}", d.modo, q));
            d.aplicar(q);
            prox_amostra = Instant::now() + d.intervalo();
        }
    }
    log("saindo, devolvendo tudo como estava");
    d.trocar_scx("");
    for l in d.aj.restaurar() {
        log(&l);
    }
    let _ = fs::remove_file(&ctl_path);
    let _ = fs::remove_file(dir_run().join("estado"));
    0
}

fn uso() -> i32 {
    eprintln!(
        "uso: nula-gamer <comando>\n  daemon      roda o serviço\n  estado      mostra o modo atual\n  jogo|eco    força um modo\n  auto        volta a detectar sozinho\n  restaurar   devolve os valores originais (se o daemon caiu)\n  checar      mostra o hardware ajustável e o que detecta como jogo agora"
    );
    2
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let cod = match a.get(1).map(|s| s.as_str()) {
        Some("daemon") => daemon(),
        Some("estado") => match fs::read_to_string(dir_run().join("estado")) {
            Ok(s) => {
                print!("{}", s);
                0
            }
            Err(_) => {
                eprintln!("nula-gamer não está rodando");
                1
            }
        },
        Some(c @ ("jogo" | "eco" | "auto")) => {
            let s = UnixDatagram::unbound().and_then(|s| s.send_to(c.as_bytes(), dir_run().join("ctl")));
            match s {
                Ok(_) => 0,
                Err(e) => {
                    eprintln!("não falei com o daemon: {}", e);
                    1
                }
            }
        }
        Some("restaurar") => {
            let mut aj = Ajustes::novo();
            if aj.carregar_diario() {
                for l in aj.restaurar() {
                    eprintln!("{}", l);
                }
                println!("restaurado");
            } else {
                println!("nada pra restaurar");
            }
            0
        }
        Some("checar") => {
            let (cfg, av) = Config::carregar(&caminho_config());
            for x in av {
                println!("aviso: {}", x);
            }
            let hw = ajustes::Hardware::achar();
            println!("{}", hw.descrever());
            for g in &hw.gpus {
                if let Ok(t) = fs::read_to_string(g.join("pp_power_profile_mode")) {
                    let (atual, m) = ajustes::perfis_gpu(&t);
                    println!("gpu {}: perfis {:?}, atual {:?}", g.display(), m.keys().collect::<Vec<_>>(), atual);
                }
            }
            let sim = |p: &str| if std::path::Path::new(p).exists() { "sim" } else { "não" };
            println!("ntsync: {}", sim("/dev/ntsync"));
            println!("sched_ext: {}", sim("/sys/kernel/sched_ext"));
            for p in detecta::pids() {
                if let Some(pr) = detecta::ler(p) {
                    if let Some(m) = detecta::eh_jogo(&pr, &cfg) {
                        println!("jogo agora: pid {} ({})", p, m);
                    }
                }
            }
            0
        }
        _ => uso(),
    };
    std::process::exit(cod);
}
