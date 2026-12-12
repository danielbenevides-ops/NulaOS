//! nula-auto-detector: protótipo do "olho" do modo automático do NulaOS.
//!
//! Ouve o kernel pelo proc connector (netlink) e imprime quando um jogo começa e termina.
//! Diferenças pro detector do nula-gamer 0.1:
//!   - pede ao kernel só EXEC, COMM e EXIT (filtro do kernel 6.6+ via `struct proc_input`):
//!     os FORK, que são a maioria, nem acordam o daemon;
//!   - um jogo só vale depois de ficar vivo `--confirmar` ms (instalador, launcher e
//!     crash na abertura não trocam o modo);
//!   - mede a latência de entrega de cada evento (timestamp do kernel x relógio na hora de ler);
//!   - `--medir N` imprime VmRSS e CPU do próprio processo a cada N s.
//!
//! Precisa de root (CAP_NET_ADMIN) pra ouvir o proc connector.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::mem::size_of;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

// ---------- proc connector (linux/connector.h, linux/cn_proc.h) ----------
const CN_IDX_PROC: u32 = 1;
const CN_VAL_PROC: u32 = 1;
const PROC_CN_MCAST_LISTEN: u32 = 1;
const PROC_EVENT_FORK: u32 = 0x0000_0001;
const PROC_EVENT_EXEC: u32 = 0x0000_0002;
const PROC_EVENT_COMM: u32 = 0x0000_0200;
const PROC_EVENT_EXIT: u32 = 0x8000_0000;
const NLMSG_HDR: usize = 16; // struct nlmsghdr
const CN_MSG: usize = 20; // struct cn_msg (id 8, seq 4, ack 4, len 2, flags 2)

static PARAR: AtomicBool = AtomicBool::new(false);
extern "C" fn ao_sinal(_: libc::c_int) {
    PARAR.store(true, Ordering::SeqCst);
}

enum Ev {
    Exec(i32),
    Comm(i32),
    Exit(i32),
    Outro,
}

struct Conector {
    fd: OwnedFd,
}

impl Conector {
    /// `filtro = Some(mask)` usa `struct proc_input` (kernel 6.6+). Kernel antigo lê só o
    /// primeiro campo e manda tudo, então nunca quebra.
    fn abrir(filtro: Option<u32>) -> io::Result<Conector> {
        unsafe {
            let fd = libc::socket(libc::AF_NETLINK, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, libc::NETLINK_CONNECTOR);
            if fd < 0 {
                return Err(io::Error::last_os_error());
            }
            let fd = OwnedFd::from_raw_fd(fd);
            let mut sa: libc::sockaddr_nl = std::mem::zeroed();
            sa.nl_family = libc::AF_NETLINK as u16;
            sa.nl_groups = CN_IDX_PROC;
            if libc::bind(fd.as_raw_fd(), &sa as *const _ as *const libc::sockaddr, size_of::<libc::sockaddr_nl>() as u32) < 0 {
                return Err(io::Error::last_os_error());
            }
            let tam: libc::c_int = 1 << 20; // rajada de exec (compilação) não estoura
            libc::setsockopt(fd.as_raw_fd(), libc::SOL_SOCKET, libc::SO_RCVBUF, &tam as *const _ as *const libc::c_void, 4);

            let dados: usize = if filtro.is_some() { 8 } else { 4 };
            let total = NLMSG_HDR + CN_MSG + dados;
            let mut b = vec![0u8; total];
            b[0..4].copy_from_slice(&(total as u32).to_ne_bytes());
            b[4..6].copy_from_slice(&(libc::NLMSG_DONE as u16).to_ne_bytes());
            b[12..16].copy_from_slice(&(libc::getpid() as u32).to_ne_bytes());
            let c = NLMSG_HDR;
            b[c..c + 4].copy_from_slice(&CN_IDX_PROC.to_ne_bytes());
            b[c + 4..c + 8].copy_from_slice(&CN_VAL_PROC.to_ne_bytes());
            b[c + 16..c + 18].copy_from_slice(&(dados as u16).to_ne_bytes());
            b[c + 20..c + 24].copy_from_slice(&PROC_CN_MCAST_LISTEN.to_ne_bytes());
            if let Some(m) = filtro {
                b[c + 24..c + 28].copy_from_slice(&m.to_ne_bytes());
            }
            let mut dst: libc::sockaddr_nl = std::mem::zeroed();
            dst.nl_family = libc::AF_NETLINK as u16;
            if libc::sendto(fd.as_raw_fd(), b.as_ptr() as *const _, b.len(), 0, &dst as *const _ as *const libc::sockaddr, size_of::<libc::sockaddr_nl>() as u32) < 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Conector { fd })
        }
    }

    /// Lê tudo que tiver sem bloquear. Devolve (eventos, perdeu_evento).
    fn ler(&self, saida: &mut Vec<Ev>, lat: &mut Latencia) -> bool {
        let mut buf = [0u8; 16384];
        let mut perdeu = false;
        loop {
            let n = unsafe { libc::recv(self.fd.as_raw_fd(), buf.as_mut_ptr() as *mut _, buf.len(), libc::MSG_DONTWAIT) };
            if n < 0 {
                if io::Error::last_os_error().raw_os_error() == Some(libc::ENOBUFS) {
                    perdeu = true;
                    continue;
                }
                return perdeu;
            }
            let agora = monotonic_ns();
            let n = n as usize;
            let mut off = 0;
            while off + NLMSG_HDR <= n {
                let len = u32::from_ne_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
                if len < NLMSG_HDR || off + len > n {
                    break;
                }
                let ev = off + NLMSG_HDR + CN_MSG; // struct proc_event
                if ev + 24 <= off + len {
                    let what = u32::from_ne_bytes(buf[ev..ev + 4].try_into().unwrap());
                    let ts = u64::from_ne_bytes(buf[ev + 8..ev + 16].try_into().unwrap());
                    let d = ev + 16;
                    let pid = i32::from_ne_bytes(buf[d..d + 4].try_into().unwrap());
                    let tgid = i32::from_ne_bytes(buf[d + 4..d + 8].try_into().unwrap());
                    if ts > 0 && agora >= ts {
                        lat.anotar(agora - ts);
                    }
                    saida.push(match what {
                        PROC_EVENT_EXEC => Ev::Exec(tgid),
                        PROC_EVENT_COMM => Ev::Comm(tgid),
                        PROC_EVENT_EXIT if pid == tgid => Ev::Exit(tgid),
                        _ => Ev::Outro, // FORK, saída de thread, ack...
                    });
                }
                off += (len + 3) & !3;
            }
        }
    }
}

fn monotonic_ns() -> u64 {
    let mut t: libc::timespec = unsafe { std::mem::zeroed() };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t) };
    t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64
}

#[derive(Default)]
struct Latencia {
    n: u64,
    soma: u64,
    max: u64,
}
impl Latencia {
    fn anotar(&mut self, ns: u64) {
        self.n += 1;
        self.soma += ns;
        self.max = self.max.max(ns);
    }
}

// ---------- quem é jogo ----------
struct Proc {
    comm: String,
    args: Vec<String>,
}

/// Só vale ler a cmdline (segundo arquivo, mais caro) se o nome curto deixar dúvida:
/// reaper, wine*, algo com ponto (".exe" cortado vira ".e"/".ex") ou nome com 15
/// letras (o kernel corta o comm em 15, então "NomeMuitoGrande.exe" some o ponto).
fn precisa_cmdline(comm: &str, extras: &[String]) -> bool {
    comm == "reaper" || comm.starts_with("wine") || comm.contains('.') || comm.len() >= 15
        || extras.iter().any(|e| e.len() >= 15 && e.starts_with(comm))
}

fn ler_proc(pid: i32) -> Option<Proc> {
    ler_proc_com(pid, &[], false)
}

fn ler_proc_com(pid: i32, extras: &[String], economico: bool) -> Option<Proc> {
    let comm = fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    let comm = comm.trim_end();
    if economico && !precisa_cmdline(comm, extras) {
        return Some(Proc { comm: comm.to_string(), args: vec![] });
    }
    let raw = fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
    let args = raw.split(|b| *b == 0).filter(|s| !s.is_empty()).map(|s| String::from_utf8_lossy(s).into_owned()).collect();
    Some(Proc { comm: comm.to_string(), args })
}

fn base(s: &str) -> &str {
    s.rsplit(['/', '\\']).next().unwrap_or(s)
}

/// Processos do Wine/Proton e launchers que terminam em .exe mas não são jogo.
const NAO_JOGO: &[&str] = &[
    "explorer.exe", "services.exe", "winedevice.exe", "plugplay.exe", "svchost.exe", "rpcss.exe",
    "tabtip.exe", "wineboot.exe", "winemenubuilder.exe", "conhost.exe", "start.exe", "cmd.exe",
    "rundll32.exe", "steam.exe", "steamwebhelper.exe", "steamerrorreporter.exe", "crashreportclient.exe",
    "unitycrashhandler64.exe", "unitycrashhandler32.exe", "easyanticheat_eos_setup.exe",
    "epicgameslauncher.exe", "galaxyclient.exe", "battle.net.exe", "eadesktop.exe", "upc.exe",
    "uninstall.exe", "setup.exe", "vc_redist.x64.exe", "vc_redist.x86.exe", "dxsetup.exe",
];

fn eh_jogo(p: &Proc, extras: &[String]) -> Option<String> {
    if extras.iter().any(|j| j == &p.comm) {
        return Some(format!("lista ({})", p.comm));
    }
    if p.comm == "gamescope" || p.comm == "gamescope-wl" {
        return Some("gamescope".into());
    }
    if p.comm == "reaper" && p.args.iter().any(|a| a == "SteamLaunch") {
        let app = p.args.iter().find(|a| a.starts_with("AppId=")).cloned().unwrap_or_default();
        return Some(format!("Steam {app}"));
    }
    let a0 = p.args.first().map(|s| base(s).to_ascii_lowercase()).unwrap_or_default();
    let cand = if a0.ends_with(".exe") {
        a0
    } else if p.comm.to_ascii_lowercase().ends_with(".exe") {
        p.comm.to_ascii_lowercase()
    } else {
        return None;
    };
    if NAO_JOGO.contains(&cand.as_str()) {
        return None;
    }
    Some(format!("Windows {cand}"))
}

// ---------- medição ----------
fn status(campo: &str) -> u64 {
    let s = fs::read_to_string("/proc/self/status").unwrap_or_default();
    s.lines()
        .find(|l| l.starts_with(campo))
        .and_then(|l| l.split_whitespace().nth(1)?.parse().ok())
        .unwrap_or(0)
}

fn ticks_cpu() -> u64 {
    let s = fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let resto = s.rsplit_once(')').map(|x| x.1).unwrap_or("");
    let f: Vec<&str> = resto.split_whitespace().collect();
    // depois do ')' : state(0) ... utime(11) stime(12)
    f.get(11).and_then(|x| x.parse::<u64>().ok()).unwrap_or(0) + f.get(12).and_then(|x| x.parse::<u64>().ok()).unwrap_or(0)
}

fn hora() -> String {
    let mut t: libc::timespec = unsafe { std::mem::zeroed() };
    unsafe { libc::clock_gettime(libc::CLOCK_REALTIME, &mut t) };
    let s = t.tv_sec % 86400;
    format!("{:02}:{:02}:{:02}.{:03}", s / 3600, s / 60 % 60, s % 60, t.tv_nsec / 1_000_000)
}

// ---------- estado ----------
struct Jogo {
    motivo: String,
    desde: Instant,
    confirmado: bool,
}

struct Opcoes {
    confirmar: Duration,
    espera: Duration,
    medir: Option<Duration>,
    filtro: bool,
    extras: Vec<String>,
}

fn opcoes() -> Opcoes {
    let mut o = Opcoes { confirmar: Duration::from_millis(2000), espera: Duration::from_secs(5), medir: None, filtro: true, extras: vec![] };
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < a.len() {
        let v = a.get(i + 1).cloned().unwrap_or_default();
        match a[i].as_str() {
            "--confirmar" => { o.confirmar = Duration::from_millis(v.parse().unwrap_or(2000)); i += 1; }
            "--espera" => { o.espera = Duration::from_secs(v.parse().unwrap_or(5)); i += 1; }
            "--medir" => { o.medir = Some(Duration::from_secs(v.parse().unwrap_or(10))); i += 1; }
            "--jogo" => { o.extras.push(v); i += 1; }
            "--sem-filtro" => o.filtro = false,
            "--bench-varredura" => {
                // custo de quem faz polling: ler comm+cmdline de todo /proc
                let n = v.parse().unwrap_or(100);
                let mut procs = 0;
                let t = Instant::now();
                for _ in 0..n {
                    procs = 0;
                    for e in fs::read_dir("/proc").into_iter().flatten().flatten() {
                        if let Some(p) = e.file_name().to_str().and_then(|s| s.parse::<i32>().ok()) {
                            procs += 1;
                            if let Some(pr) = ler_proc(p) {
                                std::hint::black_box(eh_jogo(&pr, &[]));
                            }
                        }
                    }
                }
                println!("varredura de /proc: {procs} processos, {} µs por varredura (média de {n})", t.elapsed().as_micros() / n as u128);
                std::process::exit(0);
            }
            _ => {
                eprintln!("uso: nula-auto-detector [--confirmar MS] [--espera S] [--medir S] [--jogo NOME]... [--sem-filtro]");
                std::process::exit(2);
            }
        }
        i += 1;
    }
    o
}

fn main() {
    let o = opcoes();
    unsafe {
        libc::signal(libc::SIGINT, ao_sinal as extern "C" fn(libc::c_int) as libc::sighandler_t);
        libc::signal(libc::SIGTERM, ao_sinal as extern "C" fn(libc::c_int) as libc::sighandler_t);
    }
    let filtro = if o.filtro { Some(PROC_EVENT_EXEC | PROC_EVENT_COMM | PROC_EVENT_EXIT) } else { None };
    let con = match Conector::abrir(filtro) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("não abriu o proc connector: {e} (precisa de root / CAP_NET_ADMIN)");
            std::process::exit(1);
        }
    };
    let _ = PROC_EVENT_FORK;
    println!("{} ouvindo (filtro do kernel: {}, confirmar {} ms, espera {} s)", hora(), if o.filtro { "EXEC|COMM|EXIT" } else { "nenhum" }, o.confirmar.as_millis(), o.espera.as_secs());

    let mut jogos: BTreeMap<i32, Jogo> = BTreeMap::new();
    let mut modo_jogo = false;
    let mut sair_em: Option<Instant> = None;
    let mut eventos: Vec<Ev> = Vec::with_capacity(256);
    let mut lat = Latencia::default();
    let (mut acordou, mut recebidos, mut uteis) = (0u64, 0u64, 0u64);
    let t0 = Instant::now();
    let cpu0 = ticks_cpu();
    let mut prox_medida = o.medir.map(|m| Instant::now() + m);

    let olhar = |pid: i32, jogos: &mut BTreeMap<i32, Jogo>| {
        if jogos.contains_key(&pid) {
            return;
        }
        if let Some(p) = ler_proc_com(pid, &o.extras, true) {
            if let Some(m) = eh_jogo(&p, &o.extras) {
                println!("{} candidato: pid {pid} {m}", hora());
                jogos.insert(pid, Jogo { motivo: m, desde: Instant::now(), confirmado: false });
            }
        }
    };

    // varredura inicial: jogo que já estava aberto antes do daemon
    let varrer = |jogos: &mut BTreeMap<i32, Jogo>| {
        jogos.retain(|p, _| std::path::Path::new(&format!("/proc/{p}")).exists());
        if let Ok(rd) = fs::read_dir("/proc") {
            for e in rd.flatten() {
                if let Some(p) = e.file_name().to_str().and_then(|s| s.parse().ok()) {
                    olhar(p, jogos);
                }
            }
        }
    };
    varrer(&mut jogos);

    while !PARAR.load(Ordering::SeqCst) {
        // dorme até: evento do kernel, confirmação pendente, fim da espera ou hora de medir
        let agora = Instant::now();
        let mut prazo: Option<Instant> = None;
        let mut junta = |t: Instant| prazo = Some(prazo.map_or(t, |p: Instant| p.min(t)));
        for j in jogos.values().filter(|j| !j.confirmado) {
            junta(j.desde + o.confirmar);
        }
        if let Some(t) = sair_em {
            junta(t);
        }
        if let Some(t) = prox_medida {
            junta(t);
        }
        let espera_ms = prazo.map_or(-1, |p| p.saturating_duration_since(agora).as_millis() as i32 + 1);
        let mut pfd = libc::pollfd { fd: con.fd.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        unsafe { libc::poll(&mut pfd, 1, espera_ms) };
        acordou += 1;

        if pfd.revents & libc::POLLIN != 0 {
            eventos.clear();
            if con.ler(&mut eventos, &mut lat) {
                println!("{} AVISO: kernel descartou eventos (ENOBUFS), varrendo /proc", hora());
                varrer(&mut jogos);
            }
            recebidos += eventos.len() as u64;
            for ev in eventos.drain(..) {
                match ev {
                    Ev::Exec(p) | Ev::Comm(p) => {
                        uteis += 1;
                        olhar(p, &mut jogos);
                    }
                    Ev::Exit(p) => {
                        uteis += 1;
                        if let Some(j) = jogos.remove(&p) {
                            let vida = j.desde.elapsed().as_millis();
                            if j.confirmado {
                                println!("{} JOGO TERMINOU: pid {p} {} (rodou {} ms)", hora(), j.motivo, vida);
                            } else {
                                println!("{} ignorado: pid {p} {} saiu com {} ms (falso positivo evitado)", hora(), j.motivo, vida);
                            }
                        }
                    }
                    Ev::Outro => {}
                }
            }
        }

        let agora = Instant::now();
        for (p, j) in jogos.iter_mut() {
            if !j.confirmado && agora >= j.desde + o.confirmar {
                j.confirmado = true;
                println!("{} JOGO COMEÇOU: pid {p} {}", hora(), j.motivo);
            }
        }
        let tem_jogo = jogos.values().any(|j| j.confirmado);
        if tem_jogo {
            sair_em = None;
            if !modo_jogo {
                modo_jogo = true;
                println!("{} MODO -> jogo", hora());
            }
        } else if modo_jogo {
            match sair_em {
                None => sair_em = Some(agora + o.espera),
                Some(t) if agora >= t => {
                    modo_jogo = false;
                    sair_em = None;
                    println!("{} MODO -> normal", hora());
                }
                _ => {}
            }
        }

        if let (Some(m), Some(t)) = (o.medir, prox_medida) {
            if agora >= t {
                prox_medida = Some(agora + m);
                let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as f64;
                let seg = t0.elapsed().as_secs_f64();
                let cpu = (ticks_cpu() - cpu0) as f64 / hz;
                println!(
                    "{} medida: VmRSS {} kB, VmHWM {} kB, CPU {:.3} s em {:.0} s ({:.4}%), acordou {}, eventos {} (úteis {}), latência média {} µs máx {} µs",
                    hora(), status("VmRSS:"), status("VmHWM:"), cpu, seg, cpu / seg * 100.0, acordou, recebidos, uteis,
                    if lat.n > 0 { lat.soma / lat.n / 1000 } else { 0 }, lat.max / 1000
                );
            }
        }
    }
    let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as f64;
    println!(
        "{} fim: {:.0} s, CPU {:.3} s, VmRSS {} kB, VmHWM {} kB, acordou {}, eventos {} (úteis {}), latência média {} µs máx {} µs",
        hora(), t0.elapsed().as_secs_f64(), (ticks_cpu() - cpu0) as f64 / hz, status("VmRSS:"), status("VmHWM:"),
        acordou, recebidos, uteis, if lat.n > 0 { lat.soma / lat.n / 1000 } else { 0 }, lat.max / 1000
    );
}

#[cfg(test)]
mod testes {
    use super::*;
    fn p(comm: &str, args: &[&str]) -> Proc {
        Proc { comm: comm.into(), args: args.iter().map(|s| s.to_string()).collect() }
    }
    #[test]
    fn regras() {
        let x: Vec<String> = vec![];
        assert!(eh_jogo(&p("eldenring.exe", &["Z:\\ER\\eldenring.exe"]), &x).is_some());
        assert!(eh_jogo(&p("explorer.exe", &["C:\\windows\\explorer.exe"]), &x).is_none());
        assert!(eh_jogo(&p("setup.exe", &["Z:\\dl\\setup.exe"]), &x).is_none());
        assert!(eh_jogo(&p("reaper", &["reaper", "SteamLaunch", "AppId=570"]), &x).is_some());
        assert!(eh_jogo(&p("reaper", &["reaper"]), &x).is_none());
        assert!(eh_jogo(&p("bash", &["bash"]), &x).is_none());
        assert!(eh_jogo(&p("java", &["java"]), &vec!["java".to_string()]).is_some());
        assert!(!precisa_cmdline("bash", &[]));
        assert!(!precisa_cmdline("true", &[]));
        assert!(precisa_cmdline("Cyberpunk2077.e", &[])); // comm cortado em 15
        assert!(precisa_cmdline("VeryLongGameNam", &[]));
        assert!(precisa_cmdline("reaper", &[]));
        assert!(precisa_cmdline("wine64-preload", &[]));
    }
}
