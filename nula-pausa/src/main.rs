//! nula-pausa: pausa o jogo (ou qualquer programa) e devolve a RAM dele ao sistema.
//! Ao voltar, continua do mesmo quadro: as páginas voltam do zram.
//!
//! O trabalho pesado precisa de root, então tem um daemon pequeno (serviço) ouvindo em
//! /run/nula-pausa/ctl. A CLI só pede; o daemon confere quem pediu (SO_PEERCRED) e só mexe
//! em processo do mesmo usuário. Nada de setuid.

mod cg;
mod config;
mod madv;
mod pausa;
mod sistema;

use std::io::{Read, Write};
use std::os::unix::io::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::time::Duration;

const NOME: &str = "nula-pausa";

fn log(s: &str) {
    eprintln!("{NOME}: {s}");
}

fn socket() -> std::path::PathBuf {
    pausa::dir_run().join("ctl")
}

/// Executa um pedido (no daemon ou direto, se for root sem daemon).
/// Pedido: "comando [PID|-] [mesmo-assim]". Resposta: (ok, texto).
fn atender(cfg: &config::Config, linha: &str, quem: u32, quem_pid: i32) -> (bool, String) {
    let mut it = linha.split_whitespace();
    let cmd = it.next().unwrap_or("");
    let alvo = it.next().unwrap_or("-");
    let mesmo_assim = it.any(|x| x == "mesmo-assim");
    let pid_alvo = || -> Result<i32, String> {
        if let Ok(p) = alvo.parse::<i32>() {
            return Ok(p);
        }
        sistema::jogo_atual(&pausa::arquivo_jogos())
            .map(|j| j.0)
            .ok_or_else(|| "nenhum jogo aberto (diga o PID ou o nome: nula-pausa pausar PID)".to_string())
    };
    let r = match cmd {
        "pausar" => pid_alvo().and_then(|pid| pausa::pausar(cfg, &pausa::Pedido { pid, quem, quem_pid, mesmo_assim })),
        "voltar" if alvo == "tudo" => {
            if quem == 0 {
                Ok(pausa::voltar_tudo(cfg))
            } else {
                let v: Vec<String> = pausa::pausados()
                    .iter()
                    .filter(|r| r.uid == quem)
                    .map(|r| pausa::voltar(cfg, r.pid, quem).unwrap_or_else(|e| e))
                    .collect();
                Ok(if v.is_empty() { "nada pausado".into() } else { v.join("\n") })
            }
        }
        "voltar" => {
            let pid = match alvo.parse::<i32>() {
                Ok(p) => Ok(p),
                Err(_) => pausa::pausados()
                    .into_iter()
                    .find(|r| quem == 0 || r.uid == quem)
                    .map(|r| r.pid)
                    .ok_or_else(|| "nada pausado".to_string()),
            };
            pid.and_then(|p| pausa::voltar(cfg, p, quem))
        }
        "alternar" => match pausa::pausados().into_iter().find(|r| quem == 0 || r.uid == quem) {
            Some(r) => pausa::voltar(cfg, r.pid, quem),
            None => pid_alvo().and_then(|pid| pausa::pausar(cfg, &pausa::Pedido { pid, quem, quem_pid, mesmo_assim })),
        },
        "adotar" => match alvo.parse::<i32>() {
            Ok(pid) if quem == 0 || sistema::uids(pid).map(|u| u.0 == quem && u.1 == quem).unwrap_or(false) => {
                pausa::adotar(cfg, pid).map(|c| format!("{} no cgroup {}", pid, c.display()))
            }
            _ => Err("adotar: PID inválido ou não é seu".into()),
        },
        "estado" => Ok(pausa::estado(cfg)),
        _ => Err(format!("comando desconhecido: {cmd}")),
    };
    match r {
        Ok(s) => (true, s),
        Err(e) => (false, e),
    }
}

/// uid e pid de quem está do outro lado do socket.
fn credenciais(s: &UnixStream) -> Option<(u32, i32)> {
    let mut c: libc::ucred = unsafe { std::mem::zeroed() };
    let mut n = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let r = unsafe {
        libc::getsockopt(s.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, &mut c as *mut _ as *mut _, &mut n)
    };
    (r == 0).then_some((c.uid, c.pid))
}

fn daemon() -> i32 {
    if unsafe { libc::geteuid() } != 0 {
        log("o daemon precisa de root");
        return 1;
    }
    let run = pausa::dir_run();
    let _ = std::fs::create_dir_all(&run);
    // uma instância só
    let trava = match std::fs::OpenOptions::new().create(true).write(true).open(run.join("trava")) {
        Ok(f) => f,
        Err(e) => {
            log(&format!("{}: {e}", run.display()));
            return 1;
        }
    };
    if unsafe { libc::flock(trava.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        log("já tem um daemon rodando");
        return 1;
    }
    let mut cfg = config::ler();
    // se o daemon anterior caiu com algo congelado, solta agora
    let r = pausa::voltar_tudo(&cfg);
    if r != "nada pausado" {
        log(&format!("na partida: {}", r.replace('\n', " | ")));
    }
    // sinais viram leitura num fd (TERM/INT: solta tudo e sai; HUP: relê o config)
    let sinais = unsafe {
        let mut m: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut m);
        for s in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            libc::sigaddset(&mut m, s);
        }
        libc::sigprocmask(libc::SIG_BLOCK, &m, std::ptr::null_mut());
        libc::signalfd(-1, &m, libc::SFD_CLOEXEC)
    };
    let _ = std::fs::remove_file(socket());
    let l = match UnixListener::bind(socket()) {
        Ok(l) => l,
        Err(e) => {
            log(&format!("{}: {e}", socket().display()));
            return 1;
        }
    };
    unsafe {
        let c = std::ffi::CString::new(socket().to_string_lossy().as_bytes()).unwrap();
        libc::chmod(c.as_ptr(), 0o666);
    }
    // lista de jogos do nula-gamer: adota cada jogo novo no cgroup dele
    let ino = unsafe { libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK) };
    let jogos = pausa::arquivo_jogos();
    let dir_jogos = std::path::Path::new(&jogos).parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let mut vigiando = false;
    let mut adotados: Vec<i32> = Vec::new();
    let mut extra = 0u32;
    let adotar = |cfg: &config::Config, adotados: &mut Vec<i32>| {
        if !cfg.adotar || pausa::metodo(cfg).map(|r| !cg::tem_memory(&r)).unwrap_or(true) {
            return;
        }
        let s = std::fs::read_to_string(&jogos).unwrap_or_default();
        let atuais: Vec<i32> = s.lines().filter_map(|l| l.split(' ').next()?.parse().ok()).collect();
        for p in &atuais {
            if !adotados.contains(p) {
                match pausa::adotar(cfg, *p) {
                    Ok(c) => log(&format!("jogo {} ({}) no cgroup {}", p, sistema::nome(*p), c.display())),
                    Err(e) => log(&format!("não adotei {}: {}", p, e)),
                }
            }
        }
        *adotados = atuais;
        pausa::limpar_cgroups(cfg);
    };
    unsafe { libc::mlockall(libc::MCL_CURRENT | libc::MCL_FUTURE) };
    log(&format!("pronto ({})", pausa::estado(&cfg).lines().next().unwrap_or("")));
    loop {
        if !vigiando && ino >= 0 {
            let vigiar = |d: &std::path::Path, m: u32| {
                let c = std::ffi::CString::new(d.to_string_lossy().as_bytes()).unwrap();
                unsafe { libc::inotify_add_watch(ino, c.as_ptr(), m) >= 0 }
            };
            if dir_jogos.is_dir() {
                vigiando = vigiar(&dir_jogos, libc::IN_MOVED_TO | libc::IN_CLOSE_WRITE | libc::IN_DELETE);
                adotar(&cfg, &mut adotados);
            } else if let Some(mae) = dir_jogos.parent() {
                // /run/nula-gamer ainda não existe: avisa quando for criada
                vigiar(mae, libc::IN_CREATE | libc::IN_MOVED_TO);
            }
        }
        let mut fds = [
            libc::pollfd { fd: l.as_raw_fd(), events: libc::POLLIN, revents: 0 },
            libc::pollfd { fd: sinais, events: libc::POLLIN, revents: 0 },
            libc::pollfd { fd: ino, events: libc::POLLIN, revents: 0 },
        ];
        // depois de mudar a lista, confere de novo em 1 s (o jogo pode ainda estar saindo)
        let espera = if extra > 0 { extra -= 1; 1_000 } else if vigiando { 30_000 } else { 5_000 };
        let n = unsafe { libc::poll(fds.as_mut_ptr(), 3, espera) };
        if n == 0 {
            pausa::limpar_cgroups(&cfg);
            continue;
        }
        if fds[1].revents != 0 {
            let mut si: libc::signalfd_siginfo = unsafe { std::mem::zeroed() };
            unsafe { libc::read(sinais, &mut si as *mut _ as *mut _, std::mem::size_of_val(&si)) };
            if si.ssi_signo == libc::SIGHUP as u32 {
                cfg = config::ler();
                log("config relido");
            } else {
                log(&format!("saindo: {}", pausa::voltar_tudo(&cfg).replace('\n', " | ")));
                break;
            }
        }
        if fds[2].revents != 0 {
            let mut b = [0u8; 4096];
            while unsafe { libc::read(ino, b.as_mut_ptr() as *mut _, b.len()) } > 0 {}
            adotar(&cfg, &mut adotados);
            extra = 3;
        }
        if fds[0].revents != 0 {
            if let Ok((mut s, _)) = l.accept() {
                let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
                let _ = s.set_write_timeout(Some(Duration::from_secs(2)));
                let Some((uid, pid)) = credenciais(&s) else { continue };
                // lê até a quebra de linha ou o fim (o pedido pode chegar em pedaços)
                let mut v = Vec::new();
                let mut b = [0u8; 256];
                while v.len() < 1024 && !v.contains(&b'\n') {
                    match s.read(&mut b) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => v.extend_from_slice(&b[..n]),
                    }
                }
                let linha = String::from_utf8_lossy(&v).lines().next().unwrap_or("").to_string();
                let (ok, resp) = atender(&cfg, &linha, uid, pid);
                if linha.split_whitespace().next() != Some("estado") {
                    log(&format!("uid {} pediu '{}': {}", uid, linha, resp.replace('\n', " | ")));
                }
                let _ = write!(s, "{}\n{}\n", if ok { "ok" } else { "erro" }, resp);
            }
        }
    }
    let _ = std::fs::remove_file(socket());
    0
}

/// Manda o pedido pro daemon. None = não tem daemon.
fn pedir(linha: &str) -> Option<(bool, String)> {
    let mut s = UnixStream::connect(socket()).ok()?;
    // daqui pra frente o daemon recebeu o pedido: nunca cai pro modo direto (faria duas vezes)
    s.set_read_timeout(Some(Duration::from_secs(120))).ok();
    let falhou = |e: std::io::Error| (false, format!("conversa com o daemon falhou: {e}"));
    if let Err(e) = s.write_all(format!("{linha}\n").as_bytes()) {
        return Some(falhou(e));
    }
    let _ = s.shutdown(std::net::Shutdown::Write);
    let mut v = Vec::new();
    let mut b = [0u8; 4096];
    loop {
        match s.read(&mut b) {
            Ok(0) => break,
            Ok(n) => v.extend_from_slice(&b[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) if v.is_empty() => return Some(falhou(e)),
            Err(_) => break,
        }
    }
    let r = String::from_utf8_lossy(&v).to_string();
    let (cab, resto) = r.split_once('\n').unwrap_or((&r, ""));
    Some((cab == "ok", resto.trim_end().to_string()))
}

/// Sem PID: jogo atual do nula-gamer; senão, a janela em foco no niri (pid vem no JSON).
fn alvo_padrao() -> String {
    if let Some((p, _)) = sistema::jogo_atual(&pausa::arquivo_jogos()) {
        return p.to_string();
    }
    if std::env::var_os("NIRI_SOCKET").is_some() {
        if let Ok(o) = std::process::Command::new("niri").args(["msg", "--json", "focused-window"]).output() {
            let j = String::from_utf8_lossy(&o.stdout);
            if let Some(i) = j.find("\"pid\":") {
                let n: String = j[i + 6..].trim_start().chars().take_while(|c| c.is_ascii_digit()).collect();
                if !n.is_empty() {
                    return n;
                }
            }
        }
    }
    "-".into()
}

/// Nome → PID (primeiro processo seu com esse nome).
fn resolver(x: &str) -> String {
    if x.parse::<i32>().is_ok() || x == "tudo" {
        return x.into();
    }
    let eu = unsafe { libc::getuid() };
    sistema::pids()
        .into_iter()
        .find(|&p| config::nomes(p).iter().any(|n| n.eq_ignore_ascii_case(x)) && (eu == 0 || sistema::uids(p).map(|u| u.0) == Some(eu)))
        .map(|p| p.to_string())
        .unwrap_or_else(|| x.into())
}

fn avisar(titulo: &str, texto: &str) {
    if std::env::var_os("NULA_PAUSA_SEM_AVISO").is_some()
        || (std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_none())
    {
        return;
    }
    let primeira = texto.lines().next().unwrap_or("");
    let _ = std::process::Command::new("notify-send")
        .args(["-a", NOME, "-t", "4000", titulo, primeira])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

fn uso() -> i32 {
    eprintln!(
        "uso: nula-pausa pausar [PID|nome] [--mesmo-assim]   pausa e devolve a RAM (sem nada: o jogo aberto)\n\
         \x20      nula-pausa voltar [PID|nome|--tudo]           continua de onde parou\n\
         \x20      nula-pausa alternar                           pausa ou volta (pro atalho)\n\
         \x20      nula-pausa estado                             o que está pausado\n\
         \x20      nula-pausa rodar COMANDO...                   abre o programa já no cgroup dele\n\
         \x20      nula-pausa daemon                             o serviço (root)"
    );
    2
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mesmo_assim = a.iter().any(|x| x == "--mesmo-assim");
    let livres: Vec<&String> = a.iter().skip(1).filter(|x| !x.starts_with("--")).collect();
    let cmd = a.first().map(|s| s.as_str()).unwrap_or("");
    let linha = match cmd {
        "daemon" => std::process::exit(daemon()),
        "pausar" | "alternar" => {
            let alvo = livres.first().map(|x| resolver(x)).unwrap_or_else(alvo_padrao);
            format!("{cmd} {alvo}{}", if mesmo_assim { " mesmo-assim" } else { "" })
        }
        "voltar" => {
            let alvo = if a.iter().any(|x| x == "--tudo") { "tudo".into() } else { livres.first().map(|x| resolver(x)).unwrap_or("-".into()) };
            format!("voltar {alvo}")
        }
        "estado" => "estado".into(),
        "rodar" if a.len() > 1 => {
            let _ = pedir(&format!("adotar {}", std::process::id()));
            let e = std::os::unix::process::CommandExt::exec(std::process::Command::new(&a[1]).args(&a[2..]));
            eprintln!("{NOME}: {}: {e}", a[1]);
            std::process::exit(127);
        }
        _ => std::process::exit(uso()),
    };
    let (ok, resp) = match pedir(&linha) {
        Some(r) => r,
        // sem daemon: root faz direto (é o que o finish do serviço usa)
        None if unsafe { libc::geteuid() } == 0 => atender(&config::ler(), &linha, 0, std::process::id() as i32),
        None => (false, format!("o serviço {NOME} não está rodando (sv up {NOME})")),
    };
    if ok {
        println!("{resp}");
    } else {
        eprintln!("{NOME}: {resp}");
    }
    if cmd != "estado" {
        avisar(if ok { "Pausa" } else { "Pausa: não deu" }, &resp);
    }
    std::process::exit(if ok { 0 } else { 1 });
}
