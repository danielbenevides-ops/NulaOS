//! Sinais baratos que dizem o que o PC está fazendo, sem perguntar nada ao usuário.
//! Cada leitura é um arquivo pequeno do kernel; nada aqui fica rodando sozinho.

use crate::ajustes::r;
use std::collections::BTreeMap;
use std::ffi::CString;
use std::fs;
use std::path::PathBuf;

/// Maior gpu_busy_percent entre as placas (o 4600G tem iGPU + RX 580).
pub fn gpu_ocupada(gpus: &[PathBuf]) -> Option<f32> {
    gpus.iter()
        .filter_map(|g| fs::read_to_string(g.join("gpu_busy_percent")).ok()?.trim().parse::<f32>().ok())
        .reduce(f32::max)
}

/// PSI da CPU: % do tempo em que alguma tarefa esperou CPU (média de 10 s).
pub fn psi_cpu() -> f32 {
    let t = fs::read_to_string(r("/proc/pressure/cpu")).unwrap_or_default();
    t.lines()
        .find(|l| l.starts_with("some"))
        .and_then(|l| l.split_whitespace().find_map(|x| x.strip_prefix("avg10=")))
        .and_then(|x| x.parse().ok())
        .unwrap_or(0.0)
}

/// Tem som tocando? (PipeWire fecha o dispositivo ALSA ~5 s depois do silêncio.)
pub fn audio_tocando() -> bool {
    let Ok(cards) = fs::read_dir(r("/proc/asound")) else { return false };
    for c in cards.flatten() {
        if !c.file_name().to_string_lossy().starts_with("card") {
            continue;
        }
        let Ok(pcms) = fs::read_dir(c.path()) else { continue };
        for p in pcms.flatten() {
            let n = p.file_name();
            let n = n.to_string_lossy();
            if !(n.starts_with("pcm") && n.ends_with('p')) {
                continue;
            }
            let Ok(subs) = fs::read_dir(p.path()) else { continue };
            for s in subs.flatten() {
                if fs::read_to_string(s.path().join("status")).is_ok_and(|t| t.contains("state: RUNNING")) {
                    return true;
                }
            }
        }
    }
    false
}

/// Presença do usuário pelos dispositivos de entrada SEM ler tecla nenhuma.
///
/// Truque: o evdev dá a cada `open` um buffer próprio. O daemon abre o dispositivo,
/// pergunta ao `poll` se chegou algo e, se chegou, fecha e abre de novo (buffer zerado).
/// Nunca chama `read()`: não sabe qual tecla foi, só que houve uma.
/// Custo: um `poll` com timeout 0 por amostra, não importa se o mouse manda 1000 eventos/s.
/// No modo ausente os fds entram no `poll` principal: o primeiro toque acorda na hora.
pub struct Entrada {
    fds: BTreeMap<String, i32>,
    pub ultimo: std::time::Instant,
    reabrir_lista: bool,
}

const EV_KEY: u64 = 1 << 1;
const EV_REL: u64 = 1 << 2;

fn conta_como_presenca(nome: &str) -> bool {
    // capabilities/ev é uma máscara em hex. Teclado, mouse, botão, controle: sim.
    // Sensor de movimento (acelerômetro do DualSense) e chave de tampa: não (mandam evento sozinhos).
    let t = fs::read_to_string(r(&format!("/sys/class/input/{}/device/capabilities/ev", nome))).unwrap_or_default();
    let m = u64::from_str_radix(t.split_whitespace().last().unwrap_or("0"), 16).unwrap_or(0);
    m & (EV_KEY | EV_REL) != 0
}

fn abrir(p: &str) -> Option<i32> {
    let c = CString::new(p).ok()?;
    let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY | libc::O_NONBLOCK | libc::O_CLOEXEC) };
    (fd >= 0).then_some(fd)
}

impl Entrada {
    pub fn nova() -> Entrada {
        let mut e = Entrada { fds: BTreeMap::new(), ultimo: std::time::Instant::now(), reabrir_lista: true };
        e.atualizar_lista();
        e
    }

    fn dir() -> PathBuf {
        r("/dev/input")
    }

    pub fn atualizar_lista(&mut self) {
        self.reabrir_lista = false;
        let Ok(rd) = fs::read_dir(Self::dir()) else { return };
        let mut vistos = vec![];
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if !n.starts_with("event") {
                continue;
            }
            vistos.push(n.clone());
            if self.fds.contains_key(&n) || !conta_como_presenca(&n) {
                continue;
            }
            if let Some(fd) = abrir(&e.path().to_string_lossy()) {
                self.fds.insert(n, fd);
            }
        }
        // dispositivo que sumiu (desplugou)
        let sumiu: Vec<String> = self.fds.keys().filter(|k| !vistos.contains(k)).cloned().collect();
        for k in sumiu {
            if let Some(fd) = self.fds.remove(&k) {
                unsafe { libc::close(fd) };
            }
        }
    }

    pub fn fds(&self) -> Vec<i32> {
        self.fds.values().copied().collect()
    }

    pub fn quantos(&self) -> usize {
        self.fds.len()
    }

    /// Houve entrada desde a última olhada? (poll com timeout 0, reabre quem teve)
    pub fn sondar(&mut self) -> bool {
        if self.reabrir_lista {
            self.atualizar_lista();
        }
        let nomes: Vec<String> = self.fds.keys().cloned().collect();
        let mut pf: Vec<libc::pollfd> =
            nomes.iter().map(|n| libc::pollfd { fd: self.fds[n], events: libc::POLLIN, revents: 0 }).collect();
        if pf.is_empty() {
            return false;
        }
        unsafe { libc::poll(pf.as_mut_ptr(), pf.len() as libc::nfds_t, 0) };
        let mut teve = false;
        for (n, p) in nomes.iter().zip(pf.iter()) {
            if p.revents == 0 {
                continue;
            }
            unsafe { libc::close(p.fd) };
            self.fds.remove(n);
            if p.revents & libc::POLLIN != 0 {
                teve = true;
                let caminho = Self::dir().join(n);
                if let Some(fd) = abrir(&caminho.to_string_lossy()) {
                    self.fds.insert(n.clone(), fd);
                }
            } else {
                // POLLHUP/POLLERR: desplugado, relista na próxima
                self.reabrir_lista = true;
            }
        }
        if teve {
            self.ultimo = std::time::Instant::now();
        }
        teve
    }

    pub fn ocioso_s(&self) -> f64 {
        self.ultimo.elapsed().as_secs_f64()
    }
}

impl Drop for Entrada {
    fn drop(&mut self) {
        for fd in self.fds.values() {
            unsafe { libc::close(*fd) };
        }
    }
}
