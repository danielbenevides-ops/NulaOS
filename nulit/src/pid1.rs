// O PID 1: estágio 1 em syscalls, grafo pré-compilado, sobe tudo o que já pode subir de uma vez,
// supervisiona com epoll + signalfd, ativa serviços sob demanda por socket e desliga limpo.

use crate::kexec;
use crate::servico::{self, Grafo, Log, Pronto, Tipo};
use crate::sistema::{self, c, log};
use std::ffi::CString;
use std::os::unix::fs::MetadataExt;

pub const DIR: &str = "/etc/nulit/servicos";
pub const CONF: &str = "/etc/nulit/nulit.conf";
pub const GRAFO: &str = "/etc/nulit/grafo";
pub const CTL: &str = "/run/nulit/ctl";
pub const ESTADO: &str = "/run/nulit/estado";
pub const NOTIFY: &str = "/run/nulit/notify";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Estado {
    Esperando,  // dependências ainda não prontas
    Escutando,  // sob demanda: socket aberto, processo ainda não
    Rodando,    // processo vivo, ainda não avisou que está pronto
    Pronto,     // vivo e pronto
    Feito,      // único que terminou bem
    Falhou,     // único que falhou, ou longo que não deu pra subir
    Parado,     // parado a pedido
    Reinicio,   // morreu, volta em `prazo`
}

struct Vivo {
    estado: Estado,
    pid: i32,
    fd_pronto: i32,
    sock: i32,
    inicio_ms: u64,
    pronto_ms: u64,
    prazo: u64,
    espera: u64,
    satisfeito: bool, // já liberou quem depende dele (não volta atrás)
}

struct Init {
    g: Grafo,
    v: Vec<Vivo>,
    ep: i32,
    sfd: i32,
    ctl: i32,
    notify: i32,
    console: i32,
    nulo: i32,
    sujo: bool,
    desligando: Option<i32>,
    boot_ms: u64,
    anunciado: bool,
    kexec_prazo: Option<u64>, // depois de um boot por kexec: até quando esperar a GPU
}

const TAG_SINAL: u64 = u64::MAX;
const TAG_CTL: u64 = u64::MAX - 1;
const TAG_NOTIFY: u64 = u64::MAX - 2;
const TAG_PRONTO: u64 = 1 << 32; // | índice
const TAG_SOCK: u64 = 2 << 32; // | índice

fn ep_add(ep: i32, fd: i32, tag: u64) {
    let mut e = libc::epoll_event { events: libc::EPOLLIN as u32, u64: tag };
    unsafe { libc::epoll_ctl(ep, libc::EPOLL_CTL_ADD, fd, &mut e) };
}
fn ep_del(ep: i32, fd: i32) {
    unsafe { libc::epoll_ctl(ep, libc::EPOLL_CTL_DEL, fd, std::ptr::null_mut()) };
}

pub fn carregar() -> Result<(Grafo, &'static str), String> {
    let mtime_dir = std::fs::metadata(DIR).map(|m| m.mtime()).unwrap_or(-1);
    if let Ok(b) = std::fs::read(GRAFO) {
        match servico::desserializar(&b) {
            Ok((g, m)) if m == mtime_dir => return Ok((g, "grafo")),
            Ok(_) => log("grafo velho (mudaram /etc/nulit/servicos): lendo os textos; rode `nulit compilar`"),
            Err(e) => log(&format!("grafo inválido ({e}): lendo os textos")),
        }
    }
    servico::compilar(DIR, CONF).map(|g| (g, "texto"))
}

pub fn rodar() -> ! {
    let boot_ms = sistema::agora_ms();
    unsafe {
        libc::umask(0o022);
        libc::setsid();
    }
    // Precisamos do /proc pra ler a config? Não: o grafo vem antes do estágio 1 só se der.
    let (g, fonte) = match carregar() {
        Ok(x) => x,
        Err(e) => {
            sistema::estagio1(&Default::default());
            log(&format!("sem serviços ({e}); abrindo shell de emergência"));
            emergencia();
        }
    };
    sistema::estagio1(&g.config);
    log(&format!("{} serviços ({fonte}), PID 1 entrou em {} ms de boot", g.servicos.len(), boot_ms));
    let kexec_prazo = kexec::no_boot(sistema::monotonico_ms());

    let console = abrir("/dev/console", libc::O_WRONLY | libc::O_NOCTTY);
    let nulo = abrir("/dev/null", libc::O_RDWR);
    let ep = unsafe { libc::epoll_create1(libc::EPOLL_CLOEXEC) };
    let sfd = sinais();
    ep_add(ep, sfd, TAG_SINAL);
    let ctl = abrir_ctl();
    if ctl >= 0 {
        ep_add(ep, ctl, TAG_CTL);
    }
    let notify = if g.servicos.iter().any(|s| s.pronto == Pronto::Notify) { abrir_notify() } else { -1 };
    if notify >= 0 {
        ep_add(ep, notify, TAG_NOTIFY);
    }
    let v = g
        .servicos
        .iter()
        .map(|_| Vivo {
            estado: Estado::Esperando,
            pid: 0,
            fd_pronto: -1,
            sock: -1,
            inicio_ms: 0,
            pronto_ms: 0,
            prazo: 0,
            espera: 100,
            satisfeito: false,
        })
        .collect();
    let mut init = Init { g, v, ep, sfd, ctl, notify, console, nulo, sujo: true, desligando: None, boot_ms, anunciado: false, kexec_prazo };
    init.subir_o_que_der();
    init.laco()
}

fn abrir(p: &str, fl: i32) -> i32 {
    let cp = c(p);
    unsafe { libc::open(cp.as_ptr(), fl | libc::O_CLOEXEC) }
}

fn sinais() -> i32 {
    unsafe {
        let mut m: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut m);
        for s in [libc::SIGCHLD, libc::SIGINT, libc::SIGTERM, libc::SIGUSR1, libc::SIGUSR2, libc::SIGPWR, libc::SIGHUP] {
            libc::sigaddset(&mut m, s);
        }
        libc::sigprocmask(libc::SIG_BLOCK, &m, std::ptr::null_mut());
        libc::signalfd(-1, &m, libc::SFD_CLOEXEC | libc::SFD_NONBLOCK)
    }
}

fn abrir_ctl() -> i32 {
    let p = c(CTL);
    unsafe {
        libc::unlink(p.as_ptr());
        if libc::mkfifo(p.as_ptr(), 0o600) != 0 {
            return -1;
        }
        libc::open(p.as_ptr(), libc::O_RDWR | libc::O_NONBLOCK | libc::O_CLOEXEC)
    }
}

fn abrir_notify() -> i32 {
    unsafe {
        let fd = libc::socket(libc::AF_UNIX, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK, 0);
        let mut a: libc::sockaddr_un = std::mem::zeroed();
        a.sun_family = libc::AF_UNIX as _;
        for (i, b) in NOTIFY.bytes().enumerate() {
            a.sun_path[i] = b as libc::c_char;
        }
        let cp = c(NOTIFY);
        libc::unlink(cp.as_ptr());
        if libc::bind(fd, &a as *const _ as *const libc::sockaddr, std::mem::size_of::<libc::sockaddr_un>() as u32) != 0 {
            libc::close(fd);
            return -1;
        }
        let um: libc::c_int = 1;
        libc::setsockopt(fd, libc::SOL_SOCKET, libc::SO_PASSCRED, &um as *const _ as *const libc::c_void, 4);
        fd
    }
}

/// Lê um datagrama sd_notify e devolve (pid de quem mandou, texto).
fn ler_notify(fd: i32) -> Option<(i32, String)> {
    unsafe {
        let mut buf = [0u8; 1024];
        let mut iov = libc::iovec { iov_base: buf.as_mut_ptr() as *mut libc::c_void, iov_len: buf.len() };
        let mut cbuf = [0u64; 16];
        let mut msg: libc::msghdr = std::mem::zeroed();
        msg.msg_iov = &mut iov;
        msg.msg_iovlen = 1;
        msg.msg_control = cbuf.as_mut_ptr() as *mut libc::c_void;
        msg.msg_controllen = std::mem::size_of_val(&cbuf) as _;
        let n = libc::recvmsg(fd, &mut msg, libc::MSG_DONTWAIT);
        if n <= 0 {
            return None;
        }
        let mut pid = 0;
        let mut cm = libc::CMSG_FIRSTHDR(&msg);
        while !cm.is_null() {
            if (*cm).cmsg_level == libc::SOL_SOCKET && (*cm).cmsg_type == libc::SCM_CREDENTIALS {
                let cr = libc::CMSG_DATA(cm) as *const libc::ucred;
                pid = (*cr).pid;
            }
            cm = libc::CMSG_NXTHDR(&msg, cm);
        }
        Some((pid, String::from_utf8_lossy(&buf[..n as usize]).into_owned()))
    }
}

fn emergencia() -> ! {
    let sh = c("/bin/sh");
    let argv = [sh.as_ptr(), std::ptr::null()];
    unsafe {
        libc::execv(sh.as_ptr(), argv.as_ptr());
        loop {
            libc::pause();
        }
    }
}

fn abrir_socket(spec: &str) -> Result<i32, String> {
    unsafe {
        if let Some(p) = spec.strip_prefix("unix:") {
            let fd = libc::socket(libc::AF_UNIX, libc::SOCK_STREAM | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK, 0);
            let mut a: libc::sockaddr_un = std::mem::zeroed();
            a.sun_family = libc::AF_UNIX as _;
            if p.len() >= a.sun_path.len() {
                return Err("caminho do socket grande demais".into());
            }
            for (i, b) in p.bytes().enumerate() {
                a.sun_path[i] = b as libc::c_char;
            }
            let cp = c(p);
            libc::unlink(cp.as_ptr());
            if libc::bind(fd, &a as *const _ as *const libc::sockaddr, std::mem::size_of::<libc::sockaddr_un>() as u32) != 0 {
                return Err(format!("bind {p}: errno {}", sistema::errno()));
            }
            libc::listen(fd, 128);
            Ok(fd)
        } else if let Some(porta) = spec.strip_prefix("tcp:") {
            let porta: u16 = porta.parse().map_err(|_| format!("porta inválida: {porta}"))?;
            let fd = libc::socket(libc::AF_INET, libc::SOCK_STREAM | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK, 0);
            let um: libc::c_int = 1;
            libc::setsockopt(fd, libc::SOL_SOCKET, libc::SO_REUSEADDR, &um as *const _ as *const libc::c_void, 4);
            let mut a: libc::sockaddr_in = std::mem::zeroed();
            a.sin_family = libc::AF_INET as _;
            a.sin_port = porta.to_be();
            if libc::bind(fd, &a as *const _ as *const libc::sockaddr, std::mem::size_of::<libc::sockaddr_in>() as u32) != 0 {
                return Err(format!("bind tcp {porta}: errno {}", sistema::errno()));
            }
            libc::listen(fd, 128);
            Ok(fd)
        } else {
            Err(format!("socket desconhecido: {spec}"))
        }
    }
}

impl Init {
    fn deps_ok(&self, i: usize) -> bool {
        self.g.servicos[i].deps.iter().all(|&d| self.v[d as usize].satisfeito)
    }

    /// Passa pela ordem pré-calculada e sobe tudo que já tem as dependências prontas.
    fn subir_o_que_der(&mut self) {
        if self.desligando.is_some() {
            return;
        }
        let mut mudou = true;
        while mudou {
            mudou = false;
            for k in 0..self.g.ordem.len() {
                let i = self.g.ordem[k] as usize;
                if self.v[i].estado == Estado::Esperando && self.deps_ok(i) {
                    self.iniciar(i);
                    mudou |= self.v[i].satisfeito;
                }
            }
        }
        self.talvez_anunciar();
    }

    fn iniciar(&mut self, i: usize) {
        if let Some(spec) = self.g.servicos[i].socket.clone() {
            if self.v[i].sock < 0 {
                match abrir_socket(&spec) {
                    Ok(fd) => self.v[i].sock = fd,
                    Err(e) => {
                        log(&format!("{}: {e}", self.g.servicos[i].nome));
                        self.v[i].estado = Estado::Falhou;
                        self.sujo = true;
                        return;
                    }
                }
            }
            ep_add(self.ep, self.v[i].sock, TAG_SOCK | i as u64);
            self.v[i].estado = Estado::Escutando;
            if !self.v[i].satisfeito {
                self.v[i].satisfeito = true; // quem depende já pode conectar: o kernel enfileira
                self.v[i].pronto_ms = sistema::agora_ms();
            }
            self.sujo = true;
            return;
        }
        self.spawn(i);
    }

    fn spawn(&mut self, i: usize) {
        let s = &self.g.servicos[i];
        let argv_c: Vec<CString> = s.exec.iter().map(|a| c(a)).collect();
        let mut argv: Vec<*const libc::c_char> = argv_c.iter().map(|a| a.as_ptr()).collect();
        argv.push(std::ptr::null());
        let mut env_s = vec![
            "PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin".to_string(),
            "HOME=/".into(),
            "TERM=linux".into(),
        ];
        env_s.extend(s.ambiente.iter().cloned());
        let tem_sock = self.v[i].sock >= 0;
        if s.pronto == Pronto::Notify && self.notify >= 0 {
            env_s.push(format!("NOTIFY_SOCKET={NOTIFY}"));
        }
        if tem_sock {
            env_s.push("LISTEN_FDS=1".into());
            env_s.push("LISTEN_PID=0".into()); // trocado pelo pid certo no filho
        }
        let env_c: Vec<CString> = env_s.iter().map(|e| c(e)).collect();
        let mut envp: Vec<*const libc::c_char> = env_c.iter().map(|e| e.as_ptr()).collect();
        envp.push(std::ptr::null());
        let saida = match &s.log {
            Log::Console => self.console,
            Log::Nulo => self.nulo,
            Log::Arquivo(p) => {
                let fd = abrir(p, libc::O_WRONLY | libc::O_CREAT | libc::O_APPEND);
                if fd < 0 {
                    self.console
                } else {
                    fd
                }
            }
        };
        let mut pipe = [-1, -1];
        if let Pronto::Fd(_) = s.pronto {
            unsafe { libc::pipe2(pipe.as_mut_ptr(), libc::O_CLOEXEC) };
        }
        let dir_c = s.dir.as_deref().map(c);
        let uid = s.uid;
        let fd_alvo = if let Pronto::Fd(n) = s.pronto { n } else { -1 };
        let sock = self.v[i].sock;
        let listen_pid_idx = env_s.iter().position(|e| e == "LISTEN_PID=0");

        let pid = unsafe { libc::fork() };
        if pid == 0 {
            // filho: só syscalls daqui pra frente (o PID 1 é de uma thread só, então formatar é seguro)
            unsafe {
                let mut m: libc::sigset_t = std::mem::zeroed();
                libc::sigemptyset(&mut m);
                libc::sigprocmask(libc::SIG_SETMASK, &m, std::ptr::null_mut());
                libc::setsid();
                libc::dup2(self.nulo, 0);
                libc::dup2(saida, 1);
                libc::dup2(saida, 2);
                if sock >= 0 {
                    libc::dup2(sock, 3);
                    let fl = libc::fcntl(3, libc::F_GETFL);
                    libc::fcntl(3, libc::F_SETFL, fl & !libc::O_NONBLOCK);
                }
                if fd_alvo >= 0 && pipe[1] >= 0 {
                    libc::dup2(pipe[1], fd_alvo);
                }
                let mut envp = envp;
                let lp;
                if let Some(k) = listen_pid_idx {
                    lp = c(&format!("LISTEN_PID={}", libc::getpid()));
                    envp[k] = lp.as_ptr();
                }
                if let Some(d) = &dir_c {
                    libc::chdir(d.as_ptr());
                } else {
                    libc::chdir(b"/\0".as_ptr() as *const libc::c_char);
                }
                if let Some((u, g)) = uid {
                    if libc::setgroups(0, std::ptr::null()) != 0 || libc::setgid(g) != 0 || libc::setuid(u) != 0 {
                        libc::_exit(126);
                    }
                }
                libc::execve(argv[0], argv.as_ptr(), envp.as_ptr());
                libc::_exit(127);
            }
        }
        if saida != self.console && saida != self.nulo {
            unsafe { libc::close(saida) };
        }
        if pipe[1] >= 0 {
            unsafe { libc::close(pipe[1]) };
        }
        let nome = self.g.servicos[i].nome.clone();
        let pronto = self.g.servicos[i].pronto;
        let vv = &mut self.v[i];
        if pid < 0 {
            log(&format!("{nome}: fork falhou"));
            vv.estado = Estado::Falhou;
            return;
        }
        vv.pid = pid;
        vv.inicio_ms = sistema::agora_ms();
        vv.estado = Estado::Rodando;
        if tem_sock {
            ep_del(self.ep, sock);
        }
        match pronto {
            Pronto::Imediato => {
                vv.estado = Estado::Pronto;
                if !vv.satisfeito {
                    vv.satisfeito = true;
                    vv.pronto_ms = vv.inicio_ms;
                }
            }
            Pronto::Fd(_) => {
                vv.fd_pronto = pipe[0];
                ep_add(self.ep, pipe[0], TAG_PRONTO | i as u64);
            }
            Pronto::Sai => {}
            Pronto::Notify => {
                if self.notify < 0 {
                    // sem socket de notify: trata como imediato
                    vv.estado = Estado::Pronto;
                    vv.satisfeito = true;
                    vv.pronto_ms = vv.inicio_ms;
                }
            }
        }
        self.sujo = true;
    }

    /// Serviço dono de um pid: o próprio processo ou um descendente (até 8 níveis), pra daemons
    /// que avisam de um filho.
    fn dono_de(&self, mut pid: i32) -> Option<usize> {
        for _ in 0..8 {
            if pid <= 1 {
                return None;
            }
            if let Some(i) = self.v.iter().position(|v| v.pid == pid) {
                return Some(i);
            }
            let st = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
            let depois = &st[st.rfind(')')? + 2..];
            pid = depois.split(' ').nth(1)?.parse().ok()?;
        }
        None
    }

    fn ficou_pronto(&mut self, i: usize) {
        let vv = &mut self.v[i];
        if vv.fd_pronto >= 0 {
            ep_del(self.ep, vv.fd_pronto);
            unsafe { libc::close(vv.fd_pronto) };
            vv.fd_pronto = -1;
        }
        if vv.estado == Estado::Rodando {
            vv.estado = Estado::Pronto;
        }
        if !vv.satisfeito {
            vv.satisfeito = true;
            vv.pronto_ms = sistema::agora_ms();
        }
        self.sujo = true;
        self.subir_o_que_der();
    }

    fn talvez_anunciar(&mut self) {
        if self.anunciado {
            return;
        }
        let pendente = self.v.iter().any(|v| matches!(v.estado, Estado::Esperando | Estado::Rodando) && !v.satisfeito);
        if pendente {
            return;
        }
        self.anunciado = true;
        let fim = self.v.iter().map(|v| v.pronto_ms).max().unwrap_or(self.boot_ms);
        log(&format!(
            "tudo pronto: {} ms de boot ({} ms depois do PID 1 entrar)",
            fim,
            fim.saturating_sub(self.boot_ms)
        ));
        kexec::medir_reinicio();
        if self.kexec_prazo.is_none() {
            kexec::carregar_cedo_se_pedido();
        }
    }

    fn morreu(&mut self, pid: i32, status: i32) {
        let Some(i) = self.v.iter().position(|v| v.pid == pid && pid > 0) else { return };
        let s = &self.g.servicos[i];
        let ok = libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 0;
        let vv = &mut self.v[i];
        vv.pid = 0;
        if vv.fd_pronto >= 0 {
            ep_del(self.ep, vv.fd_pronto);
            unsafe { libc::close(vv.fd_pronto) };
            vv.fd_pronto = -1;
        }
        self.sujo = true;
        if self.desligando.is_some() || vv.estado == Estado::Parado {
            vv.estado = Estado::Parado;
            return;
        }
        if s.tipo == Tipo::Unico {
            if ok {
                vv.estado = Estado::Feito;
                if !vv.satisfeito {
                    vv.satisfeito = true;
                    vv.pronto_ms = sistema::agora_ms();
                }
                self.subir_o_que_der();
            } else {
                vv.estado = Estado::Falhou;
                log(&format!("{} falhou (status {status}); quem depende dele não sobe", s.nome));
                self.talvez_anunciar_falha();
            }
            return;
        }
        if s.socket.is_some() {
            // sob demanda: volta a escutar, sem espera
            vv.estado = Estado::Esperando;
            self.iniciar(i);
            return;
        }
        if !s.reiniciar {
            vv.estado = Estado::Parado;
            return;
        }
        let agora = sistema::monotonico_ms();
        // viveu mais de 10 s? zera a espera; senão dobra até 5 s
        if sistema::agora_ms().saturating_sub(vv.inicio_ms) > 10_000 {
            vv.espera = 100;
        } else {
            vv.espera = (vv.espera * 2).min(5000);
        }
        vv.prazo = agora + vv.espera;
        vv.estado = Estado::Reinicio;
    }

    fn talvez_anunciar_falha(&mut self) {
        // serviços que dependem de algo falho nunca sobem; marca pra o anúncio não ficar preso
        let mut mudou = true;
        while mudou {
            mudou = false;
            for i in 0..self.v.len() {
                if self.v[i].estado == Estado::Esperando
                    && self.g.servicos[i].deps.iter().any(|&d| self.v[d as usize].estado == Estado::Falhou)
                {
                    self.v[i].estado = Estado::Falhou;
                    mudou = true;
                }
            }
        }
        self.talvez_anunciar();
    }

    fn reiniciar_vencidos(&mut self) -> i32 {
        let agora = sistema::monotonico_ms();
        let mut prox: Option<u64> = None;
        for i in 0..self.v.len() {
            if self.v[i].estado == Estado::Reinicio {
                if self.v[i].prazo <= agora {
                    self.v[i].estado = Estado::Esperando;
                    self.iniciar(i);
                } else {
                    let p = self.v[i].prazo - agora;
                    prox = Some(prox.map_or(p, |x: u64| x.min(p)));
                }
            }
        }
        prox.map_or(-1, |p| p as i32)
    }

    fn escrever_estado(&mut self) {
        if !self.sujo {
            return;
        }
        self.sujo = false;
        let mut t = String::with_capacity(64 * self.v.len());
        for (i, s) in self.g.servicos.iter().enumerate() {
            let e = match self.v[i].estado {
                Estado::Esperando => "esperando",
                Estado::Escutando => "sob-demanda",
                Estado::Rodando => "subindo",
                Estado::Pronto => "pronto",
                Estado::Feito => "feito",
                Estado::Falhou => "falhou",
                Estado::Parado => "parado",
                Estado::Reinicio => "reiniciando",
            };
            t += &format!("{} {} {}\n", s.nome, e, self.v[i].pid);
        }
        let mut tt = format!("pid1 {}\n", self.boot_ms);
        for (i, s) in self.g.servicos.iter().enumerate() {
            tt += &format!("{} {} {}\n", s.nome, self.v[i].inicio_ms, self.v[i].pronto_ms);
        }
        let _ = std::fs::write("/run/nulit/tempos.novo", tt);
        let _ = std::fs::rename("/run/nulit/tempos.novo", "/run/nulit/tempos");
        let tmp = format!("{ESTADO}.novo");
        if std::fs::write(&tmp, t).is_ok() {
            let _ = std::fs::rename(tmp, ESTADO);
        }
    }

    fn comando(&mut self, linha: &str) {
        let mut p = linha.split_whitespace();
        let (Some(cmd), arg) = (p.next(), p.next()) else { return };
        let achar = |n: &str| self.g.servicos.iter().position(|s| s.nome == n);
        match (cmd, arg) {
            ("desligar", None) => self.desligar(libc::RB_POWER_OFF),
            ("reiniciar", None) => self.desligar(libc::RB_AUTOBOOT),
            ("parar", Some(n)) => {
                if let Some(i) = achar(n) {
                    self.v[i].estado = Estado::Parado;
                    if self.v[i].pid > 0 {
                        unsafe {
                            libc::kill(-self.v[i].pid, libc::SIGTERM);
                            libc::kill(-self.v[i].pid, libc::SIGCONT);
                        }
                    }
                    self.sujo = true;
                }
            }
            ("iniciar", Some(n)) => {
                if let Some(i) = achar(n) {
                    if self.v[i].pid == 0 && self.v[i].estado != Estado::Escutando {
                        self.v[i].estado = Estado::Esperando;
                        self.v[i].espera = 100;
                        self.subir_o_que_der();
                    }
                }
            }
            ("reiniciar", Some(n)) => {
                if let Some(i) = achar(n) {
                    if self.v[i].pid > 0 {
                        self.v[i].espera = 50;
                        unsafe { libc::kill(-self.v[i].pid, libc::SIGTERM) };
                    }
                }
            }
            _ => log(&format!("comando desconhecido: {linha}")),
        }
    }

    fn desligar(&mut self, como: i32) {
        if self.desligando.is_some() {
            return;
        }
        self.desligando = Some(como);
        // carrega o kernel do próximo boot agora, com /boot e /var ainda montados
        let por_kexec = como == libc::RB_AUTOBOOT && kexec::preparar();
        if como == libc::RB_AUTOBOOT {
            kexec::marcar_inicio_reboot(por_kexec);
        }
        log("desligando: mandando TERM pros serviços");
        for v in &self.v {
            if v.pid > 0 {
                unsafe {
                    libc::kill(-v.pid, libc::SIGTERM);
                    libc::kill(-v.pid, libc::SIGCONT);
                }
            }
        }
        let fim = sistema::monotonico_ms() + self.g.config.espera_desligar_ms as u64;
        while self.v.iter().any(|v| v.pid > 0) && sistema::monotonico_ms() < fim {
            self.colher();
            unsafe { libc::usleep(10_000) };
        }
        unsafe {
            libc::kill(-1, libc::SIGTERM);
            libc::kill(-1, libc::SIGCONT);
        }
        let fim = sistema::monotonico_ms() + 500;
        while sistema::monotonico_ms() < fim {
            let mut st = 0;
            let r = unsafe { libc::waitpid(-1, &mut st, libc::WNOHANG) };
            if r < 0 {
                break;
            }
            if r == 0 {
                unsafe { libc::usleep(10_000) };
            }
        }
        unsafe {
            libc::kill(-1, libc::SIGKILL);
            while libc::waitpid(-1, std::ptr::null_mut(), libc::WNOHANG) > 0 {}
            libc::sync();
        }
        sistema::desmontar_tudo();
        unsafe { libc::sync() };
        if por_kexec {
            kexec::pular(); // só volta se falhar
        }
        unsafe { libc::reboot(como) };
        // reboot só volta se falhar
        log("reboot(2) falhou");
    }

    fn colher(&mut self) {
        loop {
            let mut st = 0;
            let pid = unsafe { libc::waitpid(-1, &mut st, libc::WNOHANG) };
            if pid <= 0 {
                break;
            }
            self.morreu(pid, st);
        }
    }

    fn ler_sinais(&mut self) {
        let mut info: libc::signalfd_siginfo = unsafe { std::mem::zeroed() };
        let tam = std::mem::size_of::<libc::signalfd_siginfo>();
        loop {
            let n = unsafe { libc::read(self.sfd, &mut info as *mut _ as *mut libc::c_void, tam) };
            if n != tam as isize {
                break;
            }
            match info.ssi_signo as i32 {
                libc::SIGCHLD => self.colher(),
                libc::SIGINT | libc::SIGTERM => self.desligar(libc::RB_AUTOBOOT),
                libc::SIGUSR2 | libc::SIGPWR => self.desligar(libc::RB_POWER_OFF),
                libc::SIGUSR1 => self.desligar(libc::RB_HALT_SYSTEM),
                _ => {}
            }
        }
        self.colher();
        self.subir_o_que_der();
    }

    fn laco(&mut self) -> ! {
        let mut evs: [libc::epoll_event; 32] = unsafe { std::mem::zeroed() };
        let mut buf = [0u8; 512];
        loop {
            self.escrever_estado();
            let mut espera = self.reiniciar_vencidos();
            if let Some(prazo) = self.kexec_prazo {
                if self.desligando.is_none() {
                    match kexec::conferir(sistema::monotonico_ms(), prazo) {
                        kexec::Conferencia::Ok => {
                            self.kexec_prazo = None;
                            kexec::carregar_cedo_se_pedido();
                        }
                        kexec::Conferencia::Esperar => espera = if espera < 0 { 500 } else { espera.min(500) },
                        kexec::Conferencia::Falhou { reiniciar } => {
                            self.kexec_prazo = None;
                            if reiniciar {
                                // tela preta: volta pela placa (o kexec já ficou desligado)
                                self.desligar(libc::RB_AUTOBOOT);
                            }
                        }
                    }
                }
            }
            let n = unsafe { libc::epoll_wait(self.ep, evs.as_mut_ptr(), 32, espera) };
            for k in 0..n.max(0) as usize {
                let tag = evs[k].u64;
                if tag == TAG_SINAL {
                    self.ler_sinais();
                } else if tag == TAG_NOTIFY {
                    while let Some((pid, txt)) = ler_notify(self.notify) {
                        if txt.lines().any(|l| l == "READY=1") {
                            if let Some(i) = self.dono_de(pid) {
                                self.ficou_pronto(i);
                            }
                        }
                    }
                } else if tag == TAG_CTL {
                    let r = unsafe { libc::read(self.ctl, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
                    if r > 0 {
                        let t = String::from_utf8_lossy(&buf[..r as usize]).into_owned();
                        for l in t.lines() {
                            self.comando(l);
                        }
                    }
                } else if tag & !0xffff_ffff == TAG_PRONTO {
                    let i = (tag & 0xffff_ffff) as usize;
                    let fd = self.v[i].fd_pronto;
                    let r = unsafe { libc::read(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
                    if r > 0 && buf[..r as usize].contains(&b'\n') {
                        self.ficou_pronto(i);
                    } else if r == 0 {
                        ep_del(self.ep, fd);
                        unsafe { libc::close(fd) };
                        self.v[i].fd_pronto = -1;
                    }
                } else if tag & !0xffff_ffff == TAG_SOCK {
                    let i = (tag & 0xffff_ffff) as usize;
                    if self.v[i].pid == 0 && self.desligando.is_none() {
                        self.spawn(i);
                    }
                }
            }
        }
    }
}
