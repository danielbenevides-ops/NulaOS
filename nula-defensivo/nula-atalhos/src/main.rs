//! nula-atalhos: atalhos globais do NulaOS lidos direto do teclado (evdev).
//!
//! Não passa pelo compositor: Ctrl+Alt+Delete pra abrir o nula-top ou o menu de
//! energia funciona mesmo com o niri travado. Não "pega" as teclas (o
//! compositor continua recebendo tudo); os atalhos do dia a dia ficam no
//! config do niri, e este daemon fica com os de emergência e os de mídia.
//!
//! Defesas: binário estático, instância única, RAM travada (o atalho não
//! espera página voltar do disco), SCHED_RR leve (filhos voltam ao normal),
//! acorda só quando tem tecla, comando simples roda sem shell (posix_spawn
//! direto), teclado plugado depois entra sozinho (inotify).
//!
//! Config (~/.config/nula/atalhos ou /etc/nula/atalhos), sintaxe do sxhkd:
//!     ctrl + alt + Delete
//!         nula-top
//! Uso: nula-atalhos [-c ARQUIVO] [--dispositivo CAMINHO]... [--usuario NOME] [--sem-defesa]

mod teclas;

use nula_defensivo::prioridade::Perfil;
use nula_defensivo::sinais::{self, Sinais};
use nula_defensivo::unica::{self, Instancia};
use nula_defensivo::{blindar, falha};
use std::ffi::CString;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};

const NOME: &str = "nula-atalhos";
const PERFIL: Perfil = Perfil {
    nice: -10,
    tempo_real: 1,
    io_tempo_real: true,
    oom_adj: -900,
    cgroup: Some("nula.reservado"),
    memoria_minima: 16 << 20,
};

struct Atalho {
    mods: u8,
    tecla: u16,
    /// argv pronto (sem shell) ou ["/bin/sh", "-c", cmd].
    argv: Vec<CString>,
}

struct Disp {
    fd: OwnedFd,
    caminho: String,
}

#[repr(C)]
struct Evento {
    seg: i64,
    useg: i64,
    tipo: u16,
    codigo: u16,
    valor: i32,
}

fn config_padrao() -> String {
    let casa = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .or_else(|| std::env::var("HOME").ok().map(|h| format!("{h}/.config")))
        .map(|d| format!("{d}/nula/atalhos"));
    match casa {
        Some(c) if std::path::Path::new(&c).exists() => c,
        _ => "/etc/nula/atalhos".into(),
    }
}

fn precisa_shell(c: &str) -> bool {
    c.bytes().any(|b| b"|&;<>()$`\\\"'*?[#~=%{}\n".contains(&b))
}

fn ler_config(caminho: &str) -> Vec<Atalho> {
    let Ok(t) = std::fs::read_to_string(caminho) else {
        eprintln!("{NOME}: não li {caminho}");
        return Vec::new();
    };
    let mut v = Vec::new();
    let mut atual: Option<(u8, u16)> = None;
    for (n, l) in t.lines().enumerate() {
        if l.trim().is_empty() || l.trim_start().starts_with('#') {
            continue;
        }
        if l.starts_with(' ') || l.starts_with('\t') {
            let Some((mods, tecla)) = atual.take() else { continue };
            let cmd = l.trim();
            let argv: Vec<CString> = if precisa_shell(cmd) {
                vec![c"/bin/sh".into(), c"-c".into(), CString::new(cmd).unwrap_or_default()]
            } else {
                cmd.split_whitespace().filter_map(|p| CString::new(p).ok()).collect()
            };
            v.push(Atalho { mods, tecla, argv });
            continue;
        }
        let mut mods = 0;
        let mut tecla = None;
        for p in l.split('+').map(|p| p.trim().to_ascii_lowercase()) {
            if let Some(m) = teclas::mod_por_nome(&p) {
                mods |= m;
            } else if let Some(c) = teclas::codigo(&p) {
                tecla = Some(c);
            } else {
                eprintln!("{NOME}: {caminho}:{}: tecla desconhecida '{p}'", n + 1);
            }
        }
        atual = tecla.map(|t| (mods, t));
    }
    v
}

const fn eviocgbit_key(tam: u32) -> u32 {
    (2u32 << 30) | (tam << 16) | ((b'E' as u32) << 8) | 0x21
}

/// É um teclado que tem alguma das teclas dos atalhos?
fn serve(fd: RawFd, atalhos: &[Atalho]) -> bool {
    let mut bits = [0u8; 96];
    if unsafe { libc::ioctl(fd, eviocgbit_key(96) as _, bits.as_mut_ptr()) } < 0 {
        return false;
    }
    let tem = |c: u16| bits[(c / 8) as usize] & (1 << (c % 8)) != 0;
    atalhos.iter().any(|a| tem(a.tecla))
}

fn abrir(caminho: &str) -> Option<OwnedFd> {
    let c = CString::new(caminho).ok()?;
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    unsafe { libc::stat(c.as_ptr(), &mut st) };
    // FIFO (teste): O_RDWR pra não receber "fim" quando o escritor some.
    let modo = if st.st_mode & libc::S_IFMT == libc::S_IFIFO { libc::O_RDWR } else { libc::O_RDONLY };
    let fd = unsafe { libc::open(c.as_ptr(), modo | libc::O_NONBLOCK | libc::O_CLOEXEC) };
    (fd >= 0).then(|| unsafe { OwnedFd::from_raw_fd(fd) })
}

fn varrer(disp: &mut Vec<Disp>, atalhos: &[Atalho]) {
    let Ok(d) = std::fs::read_dir("/dev/input") else { return };
    for e in d.flatten() {
        let nome = e.file_name().to_string_lossy().into_owned();
        if !nome.starts_with("event") {
            continue;
        }
        let caminho = format!("/dev/input/{nome}");
        if disp.iter().any(|d| d.caminho == caminho) {
            continue;
        }
        if let Some(fd) = abrir(&caminho) {
            if serve(fd.as_raw_fd(), atalhos) {
                disp.push(Disp { fd, caminho });
            }
        }
    }
}

struct Usuario {
    uid: u32,
    gid: u32,
    nome: CString,
}

fn rodar(a: &Atalho, usuario: Option<&Usuario>) {
    if a.argv.is_empty() {
        return;
    }
    let mut argv: Vec<*mut libc::c_char> = a.argv.iter().map(|s| s.as_ptr() as *mut _).collect();
    argv.push(std::ptr::null_mut());
    unsafe {
        if let Some(u) = usuario {
            // Daemon como root: o comando roda como o usuário da sessão.
            let pid = libc::fork();
            if pid == 0 {
                sinais::desbloquear_todos();
                libc::setsid();
                if libc::setgid(u.gid) != 0 || libc::initgroups(u.nome.as_ptr(), u.gid) != 0 || libc::setuid(u.uid) != 0 {
                    libc::_exit(126);
                }
                libc::execvp(argv[0], argv.as_ptr() as *const *const _);
                libc::_exit(127);
            }
            return;
        }
        let mut at: libc::posix_spawnattr_t = std::mem::zeroed();
        libc::posix_spawnattr_init(&mut at);
        let mut vazio: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut vazio);
        let mut todos: libc::sigset_t = std::mem::zeroed();
        libc::sigfillset(&mut todos);
        libc::posix_spawnattr_setsigmask(&mut at, &vazio);
        libc::posix_spawnattr_setsigdefault(&mut at, &todos);
        libc::posix_spawnattr_setflags(&mut at, (libc::POSIX_SPAWN_SETSIGMASK | libc::POSIX_SPAWN_SETSIGDEF | 0x80) as _); // 0x80 = SETSID
        let mut pid = 0;
        extern "C" {
            static environ: *const *mut libc::c_char;
        }
        let r = libc::posix_spawnp(&mut pid, argv[0], std::ptr::null(), &at, argv.as_ptr(), environ);
        libc::posix_spawnattr_destroy(&mut at);
        if r != 0 {
            eprintln!("{NOME}: não consegui rodar {:?} (erro {r})", a.argv[0]);
        }
    }
}

fn main() {
    falha::instalar(NOME);
    let mut config = None;
    let mut fixos: Vec<String> = Vec::new();
    let mut sem_defesa = false;
    let mut usuario = None;
    let v: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < v.len() {
        match v[i].as_str() {
            "-c" => {
                config = v.get(i + 1).cloned();
                i += 1;
            }
            "--dispositivo" => {
                fixos.extend(v.get(i + 1).cloned());
                i += 1;
            }
            "--usuario" => {
                usuario = v.get(i + 1).and_then(|n| {
                    let c = CString::new(n.as_str()).ok()?;
                    let pw = unsafe { libc::getpwnam(c.as_ptr()) };
                    (!pw.is_null()).then(|| unsafe { Usuario { uid: (*pw).pw_uid, gid: (*pw).pw_gid, nome: c } })
                });
                i += 1;
            }
            "--sem-defesa" => sem_defesa = true,
            _ => {
                println!("uso: nula-atalhos [-c ARQUIVO] [--dispositivo CAMINHO]... [--usuario NOME] [--sem-defesa]");
                return;
            }
        }
        i += 1;
    }
    let ouvinte = match unica::garantir("atalhos", b"recarregar") {
        Ok(Instancia::Primeira(l)) => Some(l),
        Ok(Instancia::JaExiste { entregue }) => {
            eprintln!("{NOME}: já estava rodando; {}", if entregue { "pedi pra recarregar o config" } else { "não respondeu" });
            return;
        }
        Err(_) => None,
    };
    let config = config.unwrap_or_else(config_padrao);
    let mut atalhos = ler_config(&config);
    let mut rel = blindar(if sem_defesa { &Perfil::NENHUM } else { &PERFIL });
    let sinais = Sinais::capturar(&[libc::SIGTERM, libc::SIGINT, libc::SIGHUP, libc::SIGCHLD]).ok();

    let mut disp = Vec::new();
    let inotify = if fixos.is_empty() {
        varrer(&mut disp, &atalhos);
        let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        if fd >= 0 {
            unsafe { libc::inotify_add_watch(fd, c"/dev/input".as_ptr(), libc::IN_CREATE | libc::IN_ATTRIB) };
            Some(unsafe { OwnedFd::from_raw_fd(fd) })
        } else {
            None
        }
    } else {
        for f in &fixos {
            match abrir(f) {
                Some(fd) => disp.push(Disp { fd, caminho: f.clone() }),
                None => eprintln!("{NOME}: não abri {f}"),
            }
        }
        None
    };
    if !sem_defesa {
        rel.completar(&PERFIL);
    }
    if std::env::var_os("NULA_ATALHOS_RELATORIO").is_some() {
        eprintln!("{NOME}: {} atalhos, {} teclados, defesa {rel}", atalhos.len(), disp.len());
    }

    let mut contagem = [0u8; 4]; // quantas teclas de cada modificador estão apertadas
    let mut evs: [Evento; 64] = unsafe { std::mem::zeroed() };
    let mut pfd: Vec<libc::pollfd> = Vec::with_capacity(16);
    loop {
        pfd.clear();
        for f in [sinais.as_ref().map(|s| s.as_raw_fd()), inotify.as_ref().map(|f| f.as_raw_fd()), ouvinte.as_ref().map(|o| o.as_raw_fd())] {
            pfd.push(libc::pollfd { fd: f.unwrap_or(-1), events: libc::POLLIN, revents: 0 });
        }
        for d in &disp {
            pfd.push(libc::pollfd { fd: d.fd.as_raw_fd(), events: libc::POLLIN, revents: 0 });
        }
        if unsafe { libc::poll(pfd.as_mut_ptr(), pfd.len() as _, -1) } < 0 {
            continue;
        }
        let mut sair = None;
        for (k, p) in pfd.iter().enumerate().skip(3) {
            if p.revents == 0 {
                continue;
            }
            let d = &disp[k - 3];
            let n = unsafe { libc::read(d.fd.as_raw_fd(), evs.as_mut_ptr() as *mut libc::c_void, std::mem::size_of_val(&evs)) };
            if n <= 0 {
                if n == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::ENODEV) {
                    sair = Some(k - 3);
                }
                continue;
            }
            for e in &evs[..n as usize / std::mem::size_of::<Evento>()] {
                if e.tipo != 1 {
                    continue; // só EV_KEY
                }
                let m = teclas::modificador(e.codigo);
                if m != 0 {
                    let b = m.trailing_zeros() as usize;
                    match e.valor {
                        1 => contagem[b] = contagem[b].saturating_add(1),
                        0 => contagem[b] = contagem[b].saturating_sub(1),
                        _ => {}
                    }
                    continue;
                }
                if e.valor != 1 {
                    continue; // soltar e repetição não disparam
                }
                let mods = (0..4).filter(|&b| contagem[b] > 0).fold(0u8, |a, b| a | (1 << b));
                if let Some(a) = atalhos.iter().find(|a| a.tecla == e.codigo && a.mods == mods) {
                    // O evdev vê as teclas mesmo com a tela travada. Com o
                    // nula-trava ativo, nenhum atalho roda (senão daria pra abrir
                    // um terminal por trás da tela de bloqueio).
                    let uid = usuario.as_ref().map(|u| u.uid).unwrap_or_else(|| unsafe { libc::getuid() });
                    if unica::existe("trava", uid) {
                        eprintln!("{NOME}: tela travada, atalho ignorado");
                    } else {
                        rodar(a, usuario.as_ref());
                    }
                }
            }
        }
        if let Some(k) = sair {
            disp.remove(k);
        }
        let mut recarregar = false;
        if pfd[0].revents != 0 {
            while let Some(s) = sinais.as_ref().and_then(|s| s.proximo()) {
                match s {
                    libc::SIGCHLD => while unsafe { libc::waitpid(-1, std::ptr::null_mut(), libc::WNOHANG) } > 0 {},
                    libc::SIGHUP => recarregar = true,
                    _ => std::process::exit(0),
                }
            }
        }
        if pfd[1].revents != 0 {
            let mut b = [0u8; 4096];
            while unsafe { libc::read(pfd[1].fd, b.as_mut_ptr() as *mut libc::c_void, b.len()) } > 0 {}
            varrer(&mut disp, &atalhos);
        }
        if pfd[2].revents != 0 {
            let mut b = [0u8; 64];
            if let Some(n) = ouvinte.as_ref().and_then(|o| unica::pedido_pendente(o, &mut b)) {
                recarregar |= &b[..n] == b"recarregar";
            }
        }
        if recarregar {
            atalhos = ler_config(&config);
            if fixos.is_empty() {
                disp.clear();
                varrer(&mut disp, &atalhos);
            }
            eprintln!("{NOME}: config recarregado ({} atalhos)", atalhos.len());
        }
    }
}
