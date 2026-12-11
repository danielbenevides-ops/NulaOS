//! nula-sos: console de emergência do NulaOS.
//!
//! Feito pra funcionar quando o resto não funciona: memória acabando, CPU no
//! talo, limite de processos estourado (fork falhando). Todos os comandos rodam
//! dentro do próprio processo, sem fork/exec, com as páginas travadas na RAM e
//! prioridade reservada. O único comando que cria processo é `sh`.
//!
//! Ideia de uso no Nula: um serviço runit deixa o nula-sos esperando no tty12
//! (Ctrl+Alt+F12), já carregado e travado na RAM antes do aperto acontecer.

use nula_defensivo::leitor::{self, Fixo};
use nula_defensivo::prioridade::Perfil;
use nula_defensivo::unica::{self, Instancia};
use nula_defensivo::{blindar, falha, laco};
use std::fmt::Write as _;
use std::io::{self, BufRead, Write};

struct Proc {
    pid: i32,
    nome: String,
    estado: char,
    rss_kib: u64,
    ticks: u64,
}

struct Sos {
    meminfo: Fixo,
    pressao: Option<Fixo>,
    buf: Vec<u8>,
    caminho: String,
    pag_kib: u64,
    saida: String,
}

impl Sos {
    fn listar(&mut self) -> Vec<Proc> {
        let mut v = Vec::with_capacity(1024);
        let Ok(dir) = std::fs::read_dir("/proc") else { return v };
        for e in dir.flatten() {
            let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<i32>().ok()) else { continue };
            self.caminho.clear();
            let _ = write!(self.caminho, "/proc/{pid}/stat");
            if leitor::ler_em(&self.caminho, &mut self.buf).is_err() {
                continue;
            }
            let b = &self.buf;
            let (Some(a), Some(f)) = (b.iter().position(|&c| c == b'('), b.iter().rposition(|&c| c == b')')) else {
                continue;
            };
            let campos: Vec<&[u8]> = b[f + 2..].split(|&c| c == b' ').collect();
            if campos.len() < 22 {
                continue;
            }
            let n = |i: usize| leitor::numero(campos[i]).unwrap_or(0);
            v.push(Proc {
                pid,
                nome: String::from_utf8_lossy(&b[a + 1..f]).into_owned(),
                estado: campos[0][0] as char,
                rss_kib: n(21) * self.pag_kib,
                ticks: n(11) + n(12),
            });
        }
        v
    }

    fn cmd_ps(&mut self, por_cpu: bool) {
        let mut v = self.listar();
        if por_cpu {
            // CPU precisa de duas amostras: 300 ms de intervalo
            let antes: Vec<(i32, u64)> = v.iter().map(|p| (p.pid, p.ticks)).collect();
            std::thread::sleep(std::time::Duration::from_millis(300));
            v = self.listar();
            for p in v.iter_mut() {
                let a = antes.iter().find(|(q, _)| *q == p.pid).map_or(p.ticks, |x| x.1);
                p.ticks = p.ticks.saturating_sub(a);
            }
            v.sort_unstable_by(|a, b| b.ticks.cmp(&a.ticks));
        } else {
            v.sort_unstable_by(|a, b| b.rss_kib.cmp(&a.rss_kib));
        }
        let tck = unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as f64;
        let _ = writeln!(self.saida, "    PID S   MEM MiB  {}  COMANDO", if por_cpu { "CPU%" } else { "    " });
        for p in v.iter().take(15) {
            let cpu = if por_cpu { format!("{:5.0}", p.ticks as f64 * 100.0 / (tck * 0.3)) } else { "     ".into() };
            let _ = writeln!(self.saida, "{:>7} {} {:>9.1} {} {}", p.pid, p.estado, p.rss_kib as f64 / 1024.0, cpu, p.nome);
        }
        let _ = writeln!(self.saida, "({} processos)", v.len());
    }

    fn cmd_mem(&mut self) {
        let m = self.meminfo.ler().map(leitor::memoria).unwrap_or_default();
        let g = |k: u64| k as f64 / 1048576.0;
        let _ = writeln!(
            self.saida,
            "RAM: {:.2} GiB livres de {:.2} ({:.1}%)  swap: {:.2}/{:.2} GiB livres",
            g(m.disponivel),
            g(m.total),
            m.disponivel as f64 * 100.0 / m.total.max(1) as f64,
            g(m.swap_livre),
            g(m.swap_total)
        );
        if let Some(p) = self.pressao.as_mut().and_then(|p| p.ler().ok()) {
            let _ = write!(self.saida, "pressão de memória (PSI):\n{}", String::from_utf8_lossy(p));
        }
    }

    fn sinalizar(&mut self, pid: i32, sinal: i32) {
        let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) } as i32;
        if fd < 0 {
            let _ = writeln!(self.saida, "pid {pid}: {}", io::Error::last_os_error());
            return;
        }
        let r = unsafe { libc::syscall(libc::SYS_pidfd_send_signal, fd, sinal, std::ptr::null::<u8>(), 0) };
        if r == 0 && sinal == libc::SIGKILL {
            unsafe { libc::syscall(448, fd, 0) }; // process_mrelease: devolve a RAM já
        }
        unsafe { libc::close(fd) };
        let _ = writeln!(
            self.saida,
            "pid {pid}: {}",
            if r == 0 { format!("sinal {sinal} enviado") } else { io::Error::last_os_error().to_string() }
        );
    }

    fn cmd_matar(&mut self, alvo: &str, sinal: i32) {
        if let Ok(pid) = alvo.parse::<i32>() {
            return self.sinalizar(pid, sinal);
        }
        let alvos: Vec<i32> = self.listar().into_iter().filter(|p| p.nome == alvo).map(|p| p.pid).collect();
        if alvos.is_empty() {
            let _ = writeln!(self.saida, "nenhum processo chamado {alvo}");
        }
        for pid in alvos {
            self.sinalizar(pid, sinal);
        }
    }

    fn cmd_maior(&mut self) {
        let eu = std::process::id() as i32;
        let mut melhor = (0i32, 0u64, String::new());
        for p in self.listar() {
            if p.pid <= 1 || p.pid == eu {
                continue;
            }
            self.caminho.clear();
            let _ = write!(self.caminho, "/proc/{}/oom_score", p.pid);
            if leitor::ler_em(&self.caminho, &mut self.buf).is_ok() {
                let s = leitor::numero(&self.buf).unwrap_or(0);
                if s > melhor.1 {
                    melhor = (p.pid, s, p.nome);
                }
            }
        }
        if melhor.0 == 0 {
            let _ = writeln!(self.saida, "ninguém pra matar");
            return;
        }
        let _ = writeln!(self.saida, "maior oom_score: {} ({}), score {}", melhor.0, melhor.2, melhor.1);
        self.sinalizar(melhor.0, libc::SIGKILL);
    }

    fn escrever_sys(&mut self, arq: &str, valor: &str) {
        let r = std::fs::write(arq, valor);
        let _ = writeln!(self.saida, "{arq}: {}", r.map_or_else(|e| e.to_string(), |_| "ok".into()));
    }
}

const AJUDA: &str = "\
comandos (nenhum cria processo, menos `sh`):
  ps              15 maiores em memória
  top             15 que mais usam CPU (amostra de 300 ms)
  mem             RAM, swap e pressão de memória
  matar ALVO      SIGTERM (ALVO = pid ou nome exato)
  matar9 ALVO     SIGKILL e devolve a RAM na hora
  congelar ALVO   SIGSTOP    continuar ALVO   SIGCONT
  maior           SIGKILL no processo de maior oom_score
  cache           solta o cache de disco (drop_caches) e compacta a memória
  sync            grava o que estiver pendente no disco
  reiniciar       sync + reinicia (pede confirmação)
  desligar        sync + desliga (pede confirmação)
  sh              abre um /bin/sh (esse cria processo)
  sair
";

fn confirmar(entrada: &mut impl BufRead, out: &mut impl Write, pergunta: &str) -> bool {
    let _ = write!(out, "{pergunta} digite sim: ");
    let _ = out.flush();
    let mut l = String::new();
    entrada.read_line(&mut l).is_ok() && l.trim() == "sim"
}

fn main() {
    falha::instalar("nula-sos");
    let sem_defesa = std::env::args().any(|a| a == "--sem-defesa");
    let t0 = laco::agora_ns();
    if !sem_defesa {
        if let Ok(Instancia::JaExiste { .. }) = unica::garantir("sos", b"oi") {
            eprintln!("nula-sos já está aberto em outro terminal");
            std::process::exit(1);
        }
    }
    let mut rel = (!sem_defesa).then(|| blindar(&Perfil::RESGATE));
    let mut sos = Sos {
        meminfo: Fixo::abrir("/proc/meminfo", 8192).expect("/proc/meminfo"),
        pressao: Fixo::abrir("/proc/pressure/memory", 512).ok(),
        buf: Vec::with_capacity(4096),
        caminho: String::with_capacity(64),
        pag_kib: unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as u64 / 1024,
        saida: String::with_capacity(16 * 1024),
    };
    let stdin = io::stdin();
    let mut entrada = stdin.lock();
    let mut out = io::stdout().lock();
    let _ = writeln!(
        out,
        "nula-sos pronto em {:.1} ms. `ajuda` lista os comandos.",
        (laco::agora_ns() - t0) as f64 / 1e6
    );
    let mut linha = String::with_capacity(256);
    let mut primeira = true;
    loop {
        let _ = write!(out, "sos> ");
        let _ = out.flush();
        if primeira {
            // o prompt já saiu; agora a parte lenta da defesa (cgroup)
            if let Some(r) = rel.as_mut() {
                r.completar(&Perfil::RESGATE);
            }
            primeira = false;
        }
        linha.clear();
        match entrada.read_line(&mut linha) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let mut p = linha.split_whitespace();
        let cmd = p.next().unwrap_or("");
        let arg = p.next().unwrap_or("");
        sos.saida.clear();
        match cmd {
            "" => {}
            "ajuda" | "?" => sos.saida.push_str(AJUDA),
            "ps" => sos.cmd_ps(false),
            "top" => sos.cmd_ps(true),
            "mem" => sos.cmd_mem(),
            "matar" => sos.cmd_matar(arg, libc::SIGTERM),
            "matar9" => sos.cmd_matar(arg, libc::SIGKILL),
            "congelar" => sos.cmd_matar(arg, libc::SIGSTOP),
            "continuar" => sos.cmd_matar(arg, libc::SIGCONT),
            "maior" => sos.cmd_maior(),
            "cache" => {
                unsafe { libc::sync() };
                sos.escrever_sys("/proc/sys/vm/drop_caches", "3");
                sos.escrever_sys("/proc/sys/vm/compact_memory", "1");
            }
            "sync" => {
                unsafe { libc::sync() };
                sos.saida.push_str("sync feito\n");
            }
            "reiniciar" | "desligar" => {
                if confirmar(&mut entrada, &mut out, &format!("{cmd} agora?")) {
                    unsafe { libc::sync() };
                    let modo = if cmd == "reiniciar" { libc::RB_AUTOBOOT } else { libc::RB_POWER_OFF };
                    let r = unsafe { libc::reboot(modo) };
                    let _ = writeln!(sos.saida, "não deu: {} (precisa ser root)", io::Error::from_raw_os_error(r));
                } else {
                    sos.saida.push_str("cancelado\n");
                }
            }
            "sh" => {
                let r = std::process::Command::new("/bin/sh").status();
                if let Err(e) = r {
                    let _ = writeln!(sos.saida, "sh não abriu ({e}); os outros comandos seguem funcionando");
                }
            }
            "estado" => {
                let _ = writeln!(sos.saida, "defesa: {}", rel.as_ref().map_or("desligada".into(), |r| r.to_string()));
            }
            "sair" | "exit" => return,
            outro => {
                let _ = writeln!(sos.saida, "não conheço `{outro}`. `ajuda` lista os comandos.");
            }
        }
        let _ = out.write_all(sos.saida.as_bytes());
    }
}
