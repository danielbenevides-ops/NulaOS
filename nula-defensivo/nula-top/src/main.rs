//! nula-top: monitor de processos do NulaOS no estilo do Gerenciador de Tarefas.
//!
//! Defesas (de nula-defensivo): instância única, páginas travadas na RAM,
//! prioridade reservada, redesenho só do que mudou, laço por evento e caminho
//! de falha seguro. `--sem-defesa` desliga as três primeiras, pra comparar.
//!
//! Teclas: setas = seleciona, P = ordena por CPU, M = por memória,
//! k = SIGTERM no selecionado, 9 = SIGKILL, q = sair.

use nula_defensivo::laco::{self, Relogio};
use nula_defensivo::leitor::{self, Fixo};
use nula_defensivo::prioridade::Perfil;
use nula_defensivo::quadro::{self, ModoCru, Quadro};
use nula_defensivo::sinais::Sinais;
use nula_defensivo::unica::{self, Instancia};
use nula_defensivo::{blindar, falha};
use std::fmt::Write as _;
use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::os::unix::fs::MetadataExt;
use std::time::Duration;

#[derive(Clone, Copy, Default)]
struct Proc {
    pid: i32,
    uid: u32,
    estado: u8,
    ticks: u64,
    rss_kib: u64,
    cpu: f32,
    nome: [u8; 16],
    nome_len: u8,
}

#[derive(PartialEq, Clone, Copy)]
enum Ordem {
    Cpu,
    Mem,
}

struct Estado {
    procs: Vec<Proc>,
    anteriores: Vec<(i32, u64)>, // (pid, ticks) do quadro passado, ordenado por pid
    usuarios: Vec<(u32, String)>,
    ordem: Ordem,
    sel: usize,
    sel_pid: i32,
    ultimo_ns: u64,
    cpu_total: f32,
    stat_ant: (u64, u64), // (ocupado, total) do /proc/stat
    meminfo: Fixo,
    stat: Fixo,
    loadavg: Fixo,
    buf: Vec<u8>,
    defesa: String,
    msg: String,
    clk_tck: f32,
    pagina_kib: u64,
    buf_meminfo: Vec<u8>,
    buf_loadavg: Vec<u8>,
}

fn carregar_usuarios() -> Vec<(u32, String)> {
    let mut v = Vec::new();
    if let Ok(s) = std::fs::read_to_string("/etc/passwd") {
        for l in s.lines() {
            let c: Vec<&str> = l.split(':').collect();
            if c.len() > 2 {
                if let Ok(uid) = c[2].parse() {
                    v.push((uid, c[0].chars().take(8).collect()));
                }
            }
        }
    }
    v.sort();
    v
}

impl Estado {
    fn nome_usuario(&self, uid: u32) -> String {
        match self.usuarios.binary_search_by_key(&uid, |(u, _)| *u) {
            Ok(i) => self.usuarios[i].1.clone(),
            Err(_) => uid.to_string(),
        }
    }

    /// Lê /proc. Processo que some no meio do caminho é só ignorado (degrada).
    fn coletar(&mut self) {
        let agora = laco::agora_ns();
        let dt = (agora - self.ultimo_ns).max(1) as f32 / 1e9;
        self.ultimo_ns = agora;

        // CPU total
        if let Ok(s) = self.stat.ler() {
            let l = s.split(|&b| b == b'\n').next().unwrap_or(&[]);
            let nums: Vec<u64> = l
                .split(|&b| b == b' ')
                .filter_map(|p| if p.is_empty() { None } else { std::str::from_utf8(p).ok()?.parse().ok() })
                .collect();
            if nums.len() >= 5 {
                let total: u64 = nums.iter().sum();
                let ocioso = nums[3] + nums.get(4).copied().unwrap_or(0);
                let ocupado = total - ocioso;
                let (o0, t0) = self.stat_ant;
                if total > t0 {
                    self.cpu_total = (ocupado - o0) as f32 * 100.0 / (total - t0) as f32;
                }
                self.stat_ant = (ocupado, total);
            }
        }

        // guarda os ticks do quadro passado
        self.anteriores.clear();
        self.anteriores.extend(self.procs.iter().map(|p| (p.pid, p.ticks)));
        self.anteriores.sort_unstable();
        self.procs.clear();

        let Ok(dir) = std::fs::read_dir("/proc") else { return };
        let mut caminho = String::with_capacity(32);
        for e in dir.flatten() {
            let nome = e.file_name();
            let Some(pid) = nome.to_str().and_then(|s| s.parse::<i32>().ok()) else { continue };
            caminho.clear();
            let _ = write!(caminho, "/proc/{pid}/stat");
            if leitor::ler_em(&caminho, &mut self.buf).is_err() {
                continue; // morreu entre listar e ler
            }
            let Some(p) = parse_stat(pid, &self.buf, self.pagina_kib) else { continue };
            let mut p = p;
            p.uid = e.metadata().map(|m| m.uid()).unwrap_or(0);
            if let Ok(i) = self.anteriores.binary_search_by_key(&pid, |(q, _)| *q) {
                let d = p.ticks.saturating_sub(self.anteriores[i].1);
                p.cpu = d as f32 * 100.0 / (dt * self.clk_tck);
            }
            self.procs.push(p);
        }
        self.ordenar();
    }

    fn ordenar(&mut self) {
        match self.ordem {
            Ordem::Cpu => self.procs.sort_unstable_by(|a, b| {
                b.cpu.total_cmp(&a.cpu).then(b.rss_kib.cmp(&a.rss_kib))
            }),
            Ordem::Mem => self.procs.sort_unstable_by(|a, b| b.rss_kib.cmp(&a.rss_kib)),
        }
        // a seleção segue o processo, não a linha
        if let Some(i) = self.procs.iter().position(|p| p.pid == self.sel_pid) {
            self.sel = i;
        } else {
            self.sel = self.sel.min(self.procs.len().saturating_sub(1));
        }
        self.sel_pid = self.procs.get(self.sel).map_or(0, |p| p.pid);
    }

    fn montar(&self, q: &mut Quadro) {
        let mem = self.meminfo_atual();
        let gib = |k: u64| k as f64 / 1048576.0;
        let mut l = String::with_capacity(q.largura() + 32);
        let mut carga = String::new();
        if let Ok(s) = std::str::from_utf8(&self.buf_loadavg) {
            carga = s.split_whitespace().take(3).collect::<Vec<_>>().join(" ");
        }
        let _ = write!(
            l,
            "nula-top  cpu {:5.1}%  mem {:.1}/{:.1} GiB  carga {}  procs {}  ordem:{}",
            self.cpu_total,
            gib(mem.total - mem.disponivel),
            gib(mem.total),
            carga,
            self.procs.len(),
            if self.ordem == Ordem::Cpu { "cpu" } else { "mem" }
        );
        q.linha(0, &l);
        q.linha(1, &format!("defesa: {}", self.defesa));
        q.linha(2, &self.msg);
        q.linha_invertida(3, "    PID USUÁRIO   CPU%   MEM MiB S COMANDO");
        let mut y = 4;
        let ultimo = q.altura().saturating_sub(1);
        let topo = self.sel.saturating_sub(ultimo.saturating_sub(5));
        for (i, p) in self.procs.iter().enumerate().skip(topo) {
            if y >= ultimo {
                break;
            }
            l.clear();
            let nome = std::str::from_utf8(&p.nome[..p.nome_len as usize]).unwrap_or("?");
            let _ = write!(
                l,
                "{:>7} {:<8} {:>6.1} {:>9.1} {} {}",
                p.pid,
                self.nome_usuario(p.uid),
                p.cpu,
                p.rss_kib as f64 / 1024.0,
                p.estado as char,
                nome
            );
            if i == self.sel {
                q.linha_invertida(y, &l);
            } else {
                q.linha(y, &l);
            }
            y += 1;
        }
        while y < ultimo {
            q.linha(y, "");
            y += 1;
        }
        q.linha(ultimo, "setas: seleciona  P: cpu  M: mem  k: TERM  9: KILL  q: sair");
    }

    fn meminfo_atual(&self) -> leitor::Memoria {
        leitor::memoria(&self.buf_meminfo)
    }
}

fn parse_stat(pid: i32, s: &[u8], pagina_kib: u64) -> Option<Proc> {
    // formato: pid (comm) S ppid ... ; comm pode ter espaços e ')'
    let a = s.iter().position(|&b| b == b'(')?;
    let f = s.iter().rposition(|&b| b == b')')?;
    let comm = &s[a + 1..f];
    let resto = &s[f + 2..];
    let mut campos = resto.split(|&b| b == b' ');
    let estado = *campos.next()?.first()?;
    // depois do estado: ppid(1) pgrp sid tty tpgid flags minflt cminflt majflt cmajflt utime(11) stime(12)
    let mut c = campos;
    let utime = leitor::numero(c.nth(10)?)?;
    let stime = leitor::numero(c.next()?)?;
    // ... cutime cstime priority nice threads itreal starttime vsize rss(24ª do arquivo)
    let rss = leitor::numero(c.nth(8)?)?;
    let mut nome = [0u8; 16];
    let n = comm.len().min(16);
    nome[..n].copy_from_slice(&comm[..n]);
    Some(Proc {
        pid,
        uid: 0,
        estado,
        ticks: utime + stime,
        rss_kib: rss * pagina_kib,
        cpu: 0.0,
        nome,
        nome_len: n as u8,
    })
}

fn main() {
    falha::instalar("nula-top");
    let sem_defesa = std::env::args().any(|a| a == "--sem-defesa");
    let intervalo = std::env::args()
        .skip_while(|a| a != "-d")
        .nth(1)
        .and_then(|v| v.parse().ok())
        .unwrap_or(1000u64);

    // 1. instância única
    let ouvinte = if sem_defesa {
        None
    } else {
        match unica::garantir("top", b"mostrar") {
            Ok(Instancia::Primeira(l)) => Some(l),
            Ok(Instancia::JaExiste { entregue }) => {
                eprintln!(
                    "nula-top já está aberto{}",
                    if entregue { "; pedi pra ele piscar e redesenhar" } else { " (não respondeu)" }
                );
                return;
            }
            Err(_) => None, // sem socket: segue sem a trava, melhor que não abrir
        }
    };

    // 2. RAM travada + prioridade reservada
    let mut relatorio = (!sem_defesa).then(|| blindar(&Perfil::RESGATE));
    let defesa = match &relatorio {
        None => "desligada (--sem-defesa)".to_string(),
        Some(r) => r.to_string(),
    };

    let sinais = Sinais::capturar(&[libc::SIGINT, libc::SIGTERM, libc::SIGHUP, libc::SIGWINCH])
        .expect("signalfd");
    let relogio = Relogio::periodico(Duration::from_millis(intervalo)).expect("timerfd");
    let _cru = ModoCru::ligar();
    let (larg, alt) = quadro::tamanho_terminal();
    let mut q = Quadro::novo(larg, alt);
    let mut out = io::stdout().lock();

    let mut e = Estado {
        procs: Vec::with_capacity(4096),
        anteriores: Vec::with_capacity(4096),
        usuarios: carregar_usuarios(),
        ordem: Ordem::Cpu,
        sel: 0,
        sel_pid: 0,
        ultimo_ns: laco::agora_ns(),
        cpu_total: 0.0,
        stat_ant: (0, 0),
        meminfo: Fixo::abrir("/proc/meminfo", 8192).expect("meminfo"),
        stat: Fixo::abrir("/proc/stat", 16384).expect("stat"),
        loadavg: Fixo::abrir("/proc/loadavg", 256).expect("loadavg"),
        buf: Vec::with_capacity(1024),
        defesa,
        msg: String::new(),
        clk_tck: unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as f32,
        pagina_kib: unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as u64 / 1024,
        buf_meminfo: Vec::with_capacity(8192),
        buf_loadavg: Vec::with_capacity(256),
    };

    let atualizar = |e: &mut Estado| {
        // campos separados: copia sem alocar
        let Estado { meminfo, buf_meminfo, loadavg, buf_loadavg, .. } = e;
        if let Ok(b) = meminfo.ler() {
            buf_meminfo.clear();
            buf_meminfo.extend_from_slice(b);
        }
        if let Ok(b) = loadavg.ler() {
            buf_loadavg.clear();
            buf_loadavg.extend_from_slice(b);
        }
        e.coletar();
    };
    atualizar(&mut e);
    e.montar(&mut q);
    let _ = q.desenhar(&mut out);
    // primeira tela já saiu; agora a parte lenta da defesa
    if let Some(r) = relatorio.as_mut() {
        r.completar(&Perfil::RESGATE);
        e.defesa = r.to_string();
    }

    let ouv_fd = ouvinte.as_ref().map_or(-1, |l| l.as_raw_fd());
    let fds = [
        (0, libc::POLLIN),
        (sinais.as_raw_fd(), libc::POLLIN),
        (relogio.as_raw_fd(), libc::POLLIN),
        (ouv_fd, libc::POLLIN),
    ];
    let mut prontos = [false; 4];
    let mut teclas = [0u8; 64];
    let mut pedido = [0u8; 64];
    loop {
        if laco::esperar(&fds, &mut prontos, -1).is_err() {
            break;
        }
        let mut redesenhar = false;
        if prontos[1] {
            while let Some(s) = sinais.proximo() {
                if s == libc::SIGWINCH {
                    let (l, a) = quadro::tamanho_terminal();
                    q.redimensionar(l, a);
                    redesenhar = true;
                } else {
                    return;
                }
            }
        }
        if prontos[2] {
            relogio.consumir();
            atualizar(&mut e);
            redesenhar = true;
        }
        if prontos[3] {
            if let Some(l) = &ouvinte {
                while unica::pedido_pendente(l, &mut pedido).is_some() {
                    q.invalidar();
                    let _ = io::Write::write_all(&mut out, b"\x07");
                    e.msg = "outra chamada pediu pra mostrar: aqui estou".into();
                    redesenhar = true;
                }
            }
        }
        if prontos[0] {
            let n = io::stdin().lock().read(&mut teclas).unwrap_or(0);
            if n == 0 {
                return; // terminal fechou
            }
            let mut i = 0;
            while i < n {
                match teclas[i] {
                    b'q' => return,
                    b'P' | b'p' => {
                        e.ordem = Ordem::Cpu;
                        e.ordenar();
                    }
                    b'M' | b'm' => {
                        e.ordem = Ordem::Mem;
                        e.ordenar();
                    }
                    b'k' => e.msg = sinalizar(&e, libc::SIGTERM),
                    b'9' => e.msg = sinalizar(&e, libc::SIGKILL),
                    0x1b if i + 2 < n && teclas[i + 1] == b'[' => {
                        match teclas[i + 2] {
                            b'A' => e.sel = e.sel.saturating_sub(1),
                            b'B' => e.sel = (e.sel + 1).min(e.procs.len().saturating_sub(1)),
                            _ => {}
                        }
                        e.sel_pid = e.procs.get(e.sel).map_or(0, |p| p.pid);
                        i += 2;
                    }
                    _ => {}
                }
                i += 1;
            }
            redesenhar = true;
        }
        if redesenhar {
            e.montar(&mut q);
            if q.desenhar(&mut out).is_err() {
                return;
            }
        }
    }
}

/// Manda o sinal por pidfd: se o pid foi reaproveitado, não acerta outro processo.
fn sinalizar(e: &Estado, sinal: i32) -> String {
    let Some(p) = e.procs.get(e.sel) else { return String::new() };
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, p.pid, 0) } as i32;
    if fd < 0 {
        return format!("pid {} já não existe", p.pid);
    }
    let r = unsafe { libc::syscall(libc::SYS_pidfd_send_signal, fd, sinal, std::ptr::null::<u8>(), 0) };
    unsafe { libc::close(fd) };
    if r == 0 {
        format!("sinal {} enviado pro pid {}", sinal, p.pid)
    } else {
        format!("não deu pra sinalizar o pid {}: {}", p.pid, io::Error::last_os_error())
    }
}
