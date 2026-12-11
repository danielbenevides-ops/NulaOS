//! nula-gamer: modo economia por padrão, modo jogo quando um jogo abre.
//!
//! Arquitetura defensiva: uma instância só (flock), memória travada (mlockall),
//! diário dos valores originais em /run (restaura até depois de crash), tudo que
//! falha vira aviso e o resto segue.

mod ajustes;
mod config;
mod detecta;
mod netlink;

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

struct Daemon {
    cfg: Config,
    aj: Ajustes,
    modo: Modo,
    forcar: Forcar,
    jogos: BTreeMap<i32, String>,
    saida_em: Option<Instant>,
    scx: Option<Child>,
    scx_cmd: String,
}

impl Daemon {
    fn querido(&self) -> Modo {
        match self.forcar {
            Forcar::Jogo => Modo::Jogo,
            Forcar::Eco => Modo::Eco,
            Forcar::Auto => {
                if !self.jogos.is_empty() || self.saida_em.is_some() {
                    Modo::Jogo
                } else {
                    Modo::Eco
                }
            }
        }
    }

    fn olhar(&mut self, pid: i32) {
        if self.jogos.contains_key(&pid) {
            return;
        }
        if let Some(p) = detecta::ler(pid) {
            if let Some(motivo) = detecta::eh_jogo(&p, &self.cfg) {
                log(&format!("jogo: pid {} ({})", pid, motivo));
                self.jogos.insert(pid, motivo);
                self.saida_em = None;
                self.prioridade(pid);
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
        if let Some(m) = self.jogos.remove(&pid) {
            log(&format!("saiu: pid {} ({})", pid, m));
            if self.jogos.is_empty() {
                self.saida_em = Some(Instant::now() + Duration::from_secs(self.cfg.espera_saida_s));
            }
        }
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
        let cmd = if m == Modo::Jogo { self.cfg.scx_jogo.clone() } else { self.cfg.scx_eco.clone() };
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
        let jogos: Vec<String> = self.jogos.iter().map(|(p, m)| format!("{} {}", p, m)).collect();
        let s = format!(
            "modo={}\nforcado={}\n{}\njogos={}\n",
            self.modo.nome(),
            forcar,
            self.aj.hw.descrever(),
            jogos.join("; ")
        );
        fs::write(dir_run().join("estado"), s).ok();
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
    };
    d.varrer();
    let m = d.querido();
    d.aplicar(m);
    log(&format!("pronto, modo {}", d.modo.nome()));

    let mut prox_varredura = Instant::now() + varredura;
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
                let m = d.querido();
                d.aplicar(m);
            }
            _ => break,
        }
        let agora = Instant::now();
        let mut prazo = prox_varredura;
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
        unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, espera.max(0)) };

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
        let q = d.querido();
        if q != d.modo {
            log(&format!("modo {} -> {}", d.modo.nome(), q.nome()));
            d.aplicar(q);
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
