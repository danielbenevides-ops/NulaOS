//! nula-oom: matador de OOM do NulaOS (mesma ideia do earlyoom, com defesas).
//!
//! Quando a memória disponível cai abaixo de -m % (e a swap abaixo de -s %),
//! manda SIGTERM no processo de maior oom_score; abaixo da metade disso, SIGKILL.
//!
//! Defesas: instância única, RAM travada, nice -20 + SCHED_RR leve + E/S RT,
//! oom_score_adj -1000, cgroup reservado, /proc/meminfo lido por pread num fd
//! fixo, acorda por PSI (pressão de memória) além do relógio, mata por pidfd
//! (não erra o alvo se o pid for reaproveitado) e libera a memória da vítima na
//! hora com process_mrelease.
//!
//! Com zram, a RAM acaba antes da swap "encher" (o próprio zram ocupa RAM),
//! então esperar só pela swap livre deixa o sistema travar. Por isso, com a
//! RAM abaixo de -m %, também mata se a pressão de memória total (PSI "full")
//! ficar acima de -p % em cada segundo de uma janela de --psi-janela segundos,
//! mesmo com swap sobrando. A janela separa vazamento (pressão alta e
//! contínua) de abrir muita coisa de uma vez (pico curto de uns 6 s, medido
//! com o nula-bench). Depois de matar, espera a
//! vítima sair e a memória voltar antes de escolher outra (não mata dois por
//! um vazamento só).
//!
//! Uso: nula-oom [-m PCT] [-s PCT] [-p PCT] [--psi-janela S] [--evita nome1,nome2] [--sem-defesa] [-q]

use nula_defensivo::laco;
use nula_defensivo::leitor::{self, Fixo};
use nula_defensivo::prioridade::Perfil;
use nula_defensivo::unica::{self, Instancia};
use nula_defensivo::{blindar, falha};
use std::fmt::Write as _;
use std::io::Write as _;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

const SYS_PROCESS_MRELEASE: libc::c_long = 448;
/// Velocidade de enchimento assumida (MiB/s) pra calcular quanto dá pra dormir.
const ENCHIMENTO_MIB_S: u64 = 6000;
const SONO_MIN_MS: u64 = 5;
const SONO_MAX_MS: u64 = 1000;
/// Depois de matar: quanto esperar a vítima sair e a memória voltar.
const ESPERA_SAIDA_MS: u64 = 2000;
const ESPERA_VOLTA_MS: u64 = 1000;

struct Config {
    mem_pct: f64,
    swap_pct: f64,
    psi_full: f64,
    psi_janela: f64,
    evita: Vec<String>,
    sem_defesa: bool,
    quieto: bool,
}

fn args() -> Config {
    let mut c = Config {
        mem_pct: 10.0,
        swap_pct: 10.0,
        psi_full: 25.0,
        psi_janela: 10.0,
        evita: ["nula-sos", "nula-top", "nula-oom", "runit", "runsvdir", "runsv", "svlogd", "agetty", "Xorg", "niri"]
            .iter()
            .map(|s| s.to_string())
            .collect(),
        sem_defesa: false,
        quieto: false,
    };
    let v: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < v.len() {
        match v[i].as_str() {
            "-m" => c.mem_pct = v.get(i + 1).and_then(|x| x.parse().ok()).unwrap_or(c.mem_pct),
            "-s" => c.swap_pct = v.get(i + 1).and_then(|x| x.parse().ok()).unwrap_or(c.swap_pct),
            "--psi-janela" => c.psi_janela = v.get(i + 1).and_then(|x| x.parse().ok()).unwrap_or(c.psi_janela),
            "-p" => c.psi_full = v.get(i + 1).and_then(|x| x.parse().ok()).unwrap_or(c.psi_full),
            "--evita" => {
                if let Some(x) = v.get(i + 1) {
                    c.evita.extend(x.split(',').map(String::from))
                }
            }
            "--sem-defesa" => {
                c.sem_defesa = true;
                i += 1;
                continue;
            }
            "-q" => {
                c.quieto = true;
                i += 1;
                continue;
            }
            _ => {
                i += 1;
                continue;
            }
        }
        i += 2;
    }
    c
}

/// Registra um gatilho PSI: acorda quando tarefas ficarem travadas esperando
/// memória por 50 ms numa janela de 1 s. Sem PSI no kernel, devolve None.
fn gatilho_psi() -> Option<OwnedFd> {
    let fd = unsafe {
        libc::open(
            b"/proc/pressure/memory\0".as_ptr() as *const libc::c_char,
            libc::O_RDWR | libc::O_NONBLOCK | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        return None;
    }
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    let g = b"some 50000 1000000\0";
    let n = unsafe { libc::write(fd.as_raw_fd(), g.as_ptr() as *const libc::c_void, g.len()) };
    (n > 0).then_some(fd)
}

/// Pressão de memória "full" sustentada: conta há quantos segundos seguidos
/// a fração de tempo com todo mundo travado esperando memória está acima do limite.
struct Pressao {
    arq: Fixo,
    t: u64,
    total: u64,
    seguidos_s: f64,
}

impl Pressao {
    fn abrir() -> Option<Pressao> {
        let mut arq = Fixo::abrir("/proc/pressure/memory", 512).ok()?;
        let total = Self::total(&mut arq)?;
        Some(Pressao { arq, t: laco::agora_ns(), total, seguidos_s: 0.0 })
    }
    fn total(arq: &mut Fixo) -> Option<u64> {
        let b = arq.ler().ok()?;
        let i = b.windows(4).position(|w| w == b"full")?;
        let l = &b[i..];
        let j = l.windows(6).position(|w| w == b"total=")?;
        leitor::numero(&l[j + 6..])
    }
    /// Atualiza (a cada >= 1 s) e devolve há quantos segundos a pressão está acima de `pct`.
    fn sustentada(&mut self, pct: f64) -> f64 {
        let agora = laco::agora_ns();
        let dt = agora.saturating_sub(self.t);
        if dt >= 1_000_000_000 {
            if let Some(tot) = Self::total(&mut self.arq) {
                let frac = tot.saturating_sub(self.total) as f64 / (dt as f64 / 1000.0) * 100.0;
                if frac >= pct {
                    self.seguidos_s += dt as f64 / 1e9;
                } else {
                    self.seguidos_s = 0.0;
                }
                self.total = tot;
            }
            self.t = agora;
        }
        self.seguidos_s
    }
    fn zerar(&mut self) {
        self.seguidos_s = 0.0;
        self.t = laco::agora_ns();
        if let Some(t) = Self::total(&mut self.arq) {
            self.total = t;
        }
    }
}

struct Vitima {
    pid: i32,
    score: i64,
    rss_kib: u64,
    nome: String,
}

/// Escolhe a vítima: maior oom_score, pulando o próprio processo, o pid 1,
/// threads do kernel, quem tem oom_score_adj -1000 e a lista --evita.
fn escolher(c: &Config, buf: &mut Vec<u8>, caminho: &mut String) -> Option<Vitima> {
    let eu = std::process::id() as i32;
    let mut melhor: Option<Vitima> = None;
    for e in std::fs::read_dir("/proc").ok()?.flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<i32>().ok()) else { continue };
        if pid <= 1 || pid == eu {
            continue;
        }
        caminho.clear();
        let _ = write!(caminho, "/proc/{pid}/oom_score");
        if leitor::ler_em(caminho, buf).is_err() {
            continue;
        }
        let score = leitor::numero(buf).unwrap_or(0) as i64;
        if score <= 0 || melhor.as_ref().is_some_and(|m| m.score > score) {
            continue;
        }
        caminho.clear();
        let _ = write!(caminho, "/proc/{pid}/oom_score_adj");
        if leitor::ler_em(caminho, buf).is_ok() && buf.starts_with(b"-1000") {
            continue;
        }
        caminho.clear();
        let _ = write!(caminho, "/proc/{pid}/stat");
        if leitor::ler_em(caminho, buf).is_err() {
            continue;
        }
        let (Some(a), Some(f)) = (buf.iter().position(|&b| b == b'('), buf.iter().rposition(|&b| b == b')')) else {
            continue;
        };
        let nome = String::from_utf8_lossy(&buf[a + 1..f]).into_owned();
        let campos: Vec<&[u8]> = buf[f + 2..].split(|&b| b == b' ').collect();
        // flags é o 9º campo do arquivo = índice 6 aqui; PF_KTHREAD = 0x200000
        let flags = campos.get(6).and_then(|x| leitor::numero(x)).unwrap_or(0);
        if flags & 0x0020_0000 != 0 || c.evita.iter().any(|x| *x == nome) {
            continue;
        }
        let rss = campos.get(21).and_then(|x| leitor::numero(x)).unwrap_or(0) * 4;
        if melhor.as_ref().is_some_and(|m| m.score == score && m.rss_kib >= rss) {
            continue;
        }
        melhor = Some(Vitima { pid, score, rss_kib: rss, nome });
    }
    melhor
}

fn log(c: &Config, s: &str) {
    if !c.quieto {
        let mut e = std::io::stderr().lock();
        let _ = writeln!(e, "nula-oom: {s}");
    }
}

fn main() {
    falha::instalar("nula-oom");
    let c = args();
    let _ouvinte = if c.sem_defesa {
        None
    } else {
        match unica::garantir("oom", b"status") {
            Ok(Instancia::Primeira(l)) => Some(l),
            Ok(Instancia::JaExiste { .. }) => {
                eprintln!("nula-oom já está rodando");
                std::process::exit(1);
            }
            Err(_) => None,
        }
    };
    let rel = if c.sem_defesa {
        None
    } else {
        let mut r = blindar(&Perfil::VIGIA);
        r.completar(&Perfil::VIGIA);
        Some(r)
    };
    let mut meminfo = Fixo::abrir("/proc/meminfo", 8192).expect("/proc/meminfo");
    let psi = if c.sem_defesa { None } else { gatilho_psi() };
    let mut pressao = if c.psi_full > 0.0 { Pressao::abrir() } else { None };
    log(
        &c,
        &format!(
            "pronto: TERM abaixo de {}% de RAM livre e ({}% de swap livre ou pressão total >= {}% por {} s), KILL abaixo de {}%; psi={}; defesa: {}",
            c.mem_pct,
            c.swap_pct,
            c.psi_full,
            c.psi_janela,
            c.mem_pct / 2.0,
            psi.is_some(),
            rel.as_ref().map_or("desligada".into(), |r| r.to_string())
        ),
    );
    let mut buf = Vec::with_capacity(4096);
    let mut caminho = String::with_capacity(64);
    let psi_fd = psi.as_ref().map_or(-1, |f| f.as_raw_fd());
    let mut prontos = [false; 1];

    loop {
        let m = match meminfo.ler() {
            Ok(b) => leitor::memoria(b),
            Err(_) => {
                std::thread::sleep(std::time::Duration::from_millis(100));
                continue;
            }
        };
        let pct = m.disponivel as f64 * 100.0 / m.total.max(1) as f64;
        let swap_pct = if m.swap_total == 0 { 0.0 } else { m.swap_livre as f64 * 100.0 / m.swap_total as f64 };
        let limite_kib = (m.total as f64 * c.mem_pct / 100.0) as u64;

        let sustentada = pressao.as_mut().map_or(0.0, |p| p.sustentada(c.psi_full));
        let apertou = pct <= c.mem_pct && (swap_pct <= c.swap_pct || sustentada >= c.psi_janela);
        if apertou {
            let sinal = if pct <= c.mem_pct / 2.0 { libc::SIGKILL } else { libc::SIGTERM };
            match escolher(&c, &mut buf, &mut caminho) {
                Some(v) => {
                    matar(&c, &mut meminfo, v, sinal, pct);
                    if let Some(p) = pressao.as_mut() {
                        p.zerar();
                    }
                }
                None => {
                    log(&c, "memória baixa mas ninguém pra matar");
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            }
            continue;
        }

        // Quanto tempo dá pra dormir sem a memória acabar antes de olhar de novo.
        let folga_mib = m.disponivel.saturating_sub(limite_kib) / 1024;
        let sono = (folga_mib * 1000 / ENCHIMENTO_MIB_S).clamp(SONO_MIN_MS, SONO_MAX_MS);
        let _ = laco::esperar(&[(psi_fd, libc::POLLPRI)], &mut prontos, sono as i32);
    }
}

fn matar(c: &Config, meminfo: &mut Fixo, v: Vitima, sinal: i32, pct: f64) {
    let t0 = laco::agora_ns();
    let pfd = unsafe { libc::syscall(libc::SYS_pidfd_open, v.pid, 0) } as i32;
    if pfd < 0 {
        return; // já morreu
    }
    let pfd = unsafe { OwnedFd::from_raw_fd(pfd) };
    let mandar = |s: i32| unsafe {
        libc::syscall(libc::SYS_pidfd_send_signal, pfd.as_raw_fd(), s, std::ptr::null::<u8>(), 0) == 0
    };
    if !mandar(sinal) {
        return;
    }
    let mut final_ = sinal;
    // Se o sinal é fatal (SIGKILL, ou SIGTERM sem tratador), o kernel já marcou
    // o processo pra sair: process_mrelease devolve a memória dele agora, sem
    // esperar a saída normal (que leva ~25 ms por GiB). Se a vítima tratar o
    // SIGTERM, dá EINVAL e esperamos até 300 ms antes do SIGKILL.
    // O mrelease faz o trabalho pesado (devolver GiB de páginas) no NOSSO
    // contexto. Em SCHED_RR dentro de um cgroup com orçamento de tempo real
    // (100 ms/s), o kernel estrangula esse trabalho e ele leva 4x mais. Então:
    // tempo real só pra vigiar e decidir; pra liberar, volta a SCHED_OTHER
    // (com nice -20) e depois retoma o RR.
    let liberar = || {
        let rt = unsafe { libc::sched_getscheduler(0) } & !libc::SCHED_RESET_ON_FORK != libc::SCHED_OTHER;
        let mut prm: libc::sched_param = unsafe { std::mem::zeroed() };
        unsafe { libc::syscall(libc::SYS_sched_getparam, 0, &mut prm) };
        if rt {
            let zero: libc::sched_param = unsafe { std::mem::zeroed() };
            unsafe { libc::syscall(libc::SYS_sched_setscheduler, 0, libc::SCHED_OTHER, &zero) };
        }
        let ok = unsafe { libc::syscall(SYS_PROCESS_MRELEASE, pfd.as_raw_fd(), 0) == 0 };
        if rt {
            let pol = libc::SCHED_RR | libc::SCHED_RESET_ON_FORK;
            unsafe { libc::syscall(libc::SYS_sched_setscheduler, 0, pol, &prm) };
        }
        ok
    };
    let liberou = liberar();
    if !liberou && sinal == libc::SIGTERM {
        let mut prontos = [false; 1];
        let fim = t0 + 300_000_000;
        loop {
            if laco::esperar(&[(pfd.as_raw_fd(), libc::POLLIN)], &mut prontos, 10).unwrap_or(0) > 0 {
                break; // saiu
            }
            if liberar() {
                break; // passou a sair; memória devolvida
            }
            let m = meminfo.ler().map(leitor::memoria).unwrap_or_default();
            let p = m.disponivel as f64 * 100.0 / m.total.max(1) as f64;
            if p <= c.mem_pct / 2.0 || laco::agora_ns() > fim {
                mandar(libc::SIGKILL);
                liberar();
                final_ = libc::SIGKILL;
                break;
            }
        }
    }
    let dt = (laco::agora_ns() - t0) as f64 / 1e6;
    esperar_volta(c, meminfo, &pfd);
    log(
        c,
        &format!(
            "memória livre {pct:.1}%: {} no pid {} ({}), rss {} MiB, oom_score {} ({dt:.1} ms)",
            if final_ == libc::SIGKILL { "SIGKILL" } else { "SIGTERM" },
            v.pid,
            v.nome,
            v.rss_kib / 1024,
            v.score
        ),
    );
}

/// Depois de matar: espera a vítima sair de vez e a memória voltar a subir,
/// pra não escolher uma segunda vítima enquanto a primeira ainda devolve RAM
/// (a parte dela que estava na swap comprimida demora a ser liberada).
fn esperar_volta(c: &Config, meminfo: &mut Fixo, pfd: &OwnedFd) {
    let mut prontos = [false; 1];
    let _ = laco::esperar(&[(pfd.as_raw_fd(), libc::POLLIN)], &mut prontos, ESPERA_SAIDA_MS as i32);
    let fim = laco::agora_ns() + ESPERA_VOLTA_MS * 1_000_000;
    let mut antes = 0u64;
    let mut parado_desde = laco::agora_ns();
    while laco::agora_ns() < fim {
        let m = meminfo.ler().map(leitor::memoria).unwrap_or_default();
        if m.disponivel as f64 * 100.0 / m.total.max(1) as f64 > c.mem_pct {
            return;
        }
        if m.disponivel > antes {
            antes = m.disponivel;
            parado_desde = laco::agora_ns();
        } else if laco::agora_ns() - parado_desde > 200_000_000 {
            return; // parou de subir: o que tinha pra voltar voltou
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}
