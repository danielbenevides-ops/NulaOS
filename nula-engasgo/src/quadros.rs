//! Tempo de quadro: lê o CSV do MangoHud ao vivo e detecta engasgo.
//!
//! Formato real (MangoHud src/logging.cpp, conferido em 12/12/2026):
//!   [v1 / versão / "----SYSTEM INFO----"]       (só com log_versioning)
//!   os,cpu,gpu,ram,kernel,driver,cpuscheduler
//!   <valores>
//!   [----FRAME METRICS----]
//!   fps,frametime,cpu_load,...,cpu_mhz,elapsed
//!   <uma linha por quadro>   (log_interval=0, o padrão: toda apresentação de quadro)
//! frametime em ms (float); elapsed em ns desde o começo do log.
//! Cada linha é gravada com flush na hora; o arquivo é aberto com O_APPEND.

use std::collections::VecDeque;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quadro {
    pub ms: f64,
    /// fim do quadro no relógio monotonic (ns)
    pub fim: u64,
}

/// Parser incremental: recebe pedaços de bytes, devolve quadros.
#[derive(Default)]
pub struct LeitorCsv {
    resto: Vec<u8>,
    col_ft: Option<usize>,
    col_el: Option<usize>,
    /// menor (lido_em - elapsed) visto: melhor estimativa de quando o log começou
    origem: Option<i128>,
}

impl LeitorCsv {
    pub fn alimentar(&mut self, bytes: &[u8], lido_em: u64, out: &mut Vec<Quadro>) {
        self.resto.extend_from_slice(bytes);
        let mut ini = 0;
        let mut novos: Vec<(f64, Option<u64>)> = Vec::new();
        while let Some(p) = self.resto[ini..].iter().position(|&b| b == b'\n') {
            let linha = String::from_utf8_lossy(&self.resto[ini..ini + p]).trim().to_string();
            ini += p + 1;
            if let Some(q) = self.linha(&linha) {
                novos.push(q);
            }
        }
        self.resto.drain(..ini);
        if self.resto.len() > 4096 {
            self.resto.clear(); // lixo sem quebra de linha
        }
        // o elapsed dá o tempo exato de cada quadro; a leitura só dá um limite
        for &(_, el) in &novos {
            if let Some(el) = el {
                let o = lido_em as i128 - el as i128;
                self.origem = Some(self.origem.map_or(o, |x| x.min(o)));
            }
        }
        for (ms, el) in novos {
            let fim = match (el, self.origem) {
                (Some(el), Some(o)) => (o + el as i128).max(0) as u64,
                _ => lido_em,
            };
            out.push(Quadro { ms, fim });
        }
    }

    fn linha(&mut self, l: &str) -> Option<(f64, Option<u64>)> {
        if l.starts_with("fps,") || l.starts_with("frametime,") {
            let cols: Vec<&str> = l.split(',').map(|c| c.trim()).collect();
            self.col_ft = cols.iter().position(|&c| c == "frametime");
            self.col_el = cols.iter().position(|&c| c == "elapsed");
            self.origem = None;
            return None;
        }
        let ft = self.col_ft?;
        let cols: Vec<&str> = l.split(',').collect();
        let ms: f64 = cols.get(ft)?.trim().parse().ok()?;
        if !(ms > 0.0 && ms < 60_000.0) {
            return None;
        }
        let el = self.col_el.and_then(|i| cols.get(i)?.trim().parse::<u64>().ok());
        Some((ms, el))
    }
}

/// Segue um arquivo (tail -f) ou a entrada padrão.
pub struct Fonte {
    pub caminho: String,
    arquivo: Option<fs::File>,
    pos: u64,
    ino: u64,
    pub leitor: LeitorCsv,
    do_comeco: bool,
    /// encurta o arquivo quando passa disso (só nos logs da nossa pasta)
    pub encurtar: u64,
    buf: Vec<u8>,
}

impl Fonte {
    pub fn novo(caminho: &str, do_comeco: bool, encurtar: u64) -> Fonte {
        Fonte { caminho: caminho.into(), arquivo: None, pos: 0, ino: 0, leitor: LeitorCsv::default(), do_comeco, encurtar, buf: vec![0; 64 * 1024] }
    }

    fn abrir(&mut self) -> bool {
        if self.caminho == "-" {
            if self.arquivo.is_none() {
                unsafe {
                    let fl = libc::fcntl(0, libc::F_GETFL);
                    libc::fcntl(0, libc::F_SETFL, fl | libc::O_NONBLOCK);
                }
                use std::os::fd::FromRawFd;
                self.arquivo = Some(unsafe { fs::File::from_raw_fd(libc::dup(0)) });
            }
            return true;
        }
        let Ok(md) = fs::metadata(&self.caminho) else {
            self.arquivo = None;
            return false;
        };
        if self.arquivo.is_some() && md.ino() == self.ino {
            if md.len() < self.pos {
                self.pos = 0; // encurtado por alguém
            }
            return true;
        }
        let Ok(mut f) = fs::File::open(&self.caminho) else { return false };
        self.ino = md.ino();
        self.leitor = LeitorCsv::default();
        self.pos = 0;
        if !self.do_comeco && md.len() > 0 {
            // pega só o cabeçalho e pula pro fim: quadros velhos não têm mais dados de culpa
            let mut cab = vec![0u8; 8192.min(md.len() as usize)];
            let n = f.read(&mut cab).unwrap_or(0);
            let ate = cab[..n].iter().rposition(|&b| b == b'\n').map(|p| p + 1).unwrap_or(0);
            let mut lixo = Vec::new();
            self.leitor.alimentar(&cab[..ate], 0, &mut lixo);
            self.leitor.origem = None; // quadros velhos não servem pra acertar o relógio
            // fim da última linha completa
            let fim = md.len();
            self.pos = fim;
            if let Ok(mut f2) = fs::File::open(&self.caminho) {
                let volta = fim.min(4096);
                let mut b = vec![0u8; volta as usize];
                if f2.seek(SeekFrom::Start(fim - volta)).is_ok() && f2.read_exact(&mut b).is_ok() {
                    let ultima = b.iter().rposition(|&c| c == b'\n').map(|p| p + 1).unwrap_or(0);
                    self.pos = fim - volta + ultima as u64;
                }
            }
        }
        self.do_comeco = true; // se trocar de arquivo (novo inode), lê o novo inteiro
        self.arquivo = Some(f);
        true
    }

    /// lê o que chegou desde a última vez
    pub fn ler(&mut self, agora: u64, out: &mut Vec<Quadro>) {
        if !self.abrir() {
            return;
        }
        let Some(f) = self.arquivo.as_mut() else { return };
        if self.caminho != "-" && f.seek(SeekFrom::Start(self.pos)).is_err() {
            return;
        }
        loop {
            match f.read(&mut self.buf) {
                Ok(0) => break,
                Ok(n) => {
                    self.pos += n as u64;
                    let b = self.buf[..n].to_vec();
                    self.leitor.alimentar(&b, agora, out);
                }
                Err(_) => break,
            }
        }
        // o MangoHud grava um quadro por linha pra sempre: encurta o nosso (tmpfs)
        if self.encurtar > 0 && self.caminho != "-" && self.pos > self.encurtar && self.leitor.resto.is_empty() {
            if let Ok(w) = fs::OpenOptions::new().write(true).open(&self.caminho) {
                if w.metadata().map(|m| m.len() == self.pos).unwrap_or(false) && w.set_len(0).is_ok() {
                    self.pos = 0;
                }
            }
        }
    }
}

/// CSV mais novo (sem os _summary) na pasta do MangoHud, se foi mexido há pouco
pub fn csv_mais_novo(pasta: &str, max_idade_s: i64) -> Option<String> {
    let agora = crate::sistema::agora_epoch();
    let mut melhor: Option<(i64, String)> = None;
    for e in fs::read_dir(pasta).ok()?.flatten() {
        let nome = e.file_name().to_string_lossy().into_owned();
        if !nome.ends_with(".csv") || nome.ends_with("_summary.csv") {
            continue;
        }
        let Ok(md) = e.metadata() else { continue };
        let t = md.mtime();
        if agora - t > max_idade_s {
            continue;
        }
        if melhor.as_ref().map_or(true, |(mt, _)| t > *mt) {
            melhor = Some((t, e.path().to_string_lossy().into_owned()));
        }
    }
    melhor.map(|x| x.1)
}

/// Engasgo confirmado: 1 a `max_seguidos` quadros lentos seguidos e depois um normal.
#[derive(Debug, Clone, PartialEq)]
pub struct Engasgo {
    /// duração somada dos quadros lentos (ms)
    pub ms: f64,
    pub quadros: usize,
    pub mediana: f64,
    /// começo do primeiro quadro lento e fim do último (monotonic ns)
    pub inicio: u64,
    pub fim: u64,
}

/// Detector: quadro > fator × mediana móvel e > mínimo absoluto.
/// Uma sequência longa de quadros lentos é mudança de ritmo (cena pesada,
/// menu travado em 30 fps), não engasgo: é descartada.
pub struct Detector {
    janela: VecDeque<f64>,
    cap: usize,
    fator: f64,
    minimo: f64,
    pub max_seguidos: usize,
    ordenado: Vec<f64>,
    corrida: Vec<(Quadro, f64)>,
    descartando: bool,
}

pub const AQUECIMENTO: usize = 30;

impl Detector {
    pub fn novo(cap: usize, fator: f64, minimo: f64) -> Detector {
        Detector {
            janela: VecDeque::with_capacity(cap),
            cap: cap.max(AQUECIMENTO),
            fator,
            minimo,
            max_seguidos: 4,
            ordenado: Vec::with_capacity(cap),
            corrida: Vec::new(),
            descartando: false,
        }
    }

    pub fn mediana(&mut self) -> Option<f64> {
        if self.janela.len() < AQUECIMENTO {
            return None;
        }
        self.ordenado.clear();
        self.ordenado.extend(self.janela.iter().copied());
        self.ordenado.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let n = self.ordenado.len();
        Some(if n % 2 == 1 { self.ordenado[n / 2] } else { (self.ordenado[n / 2 - 1] + self.ordenado[n / 2]) / 2.0 })
    }

    /// devolve o engasgo quando ele termina (no primeiro quadro normal depois dele)
    pub fn ver(&mut self, q: Quadro) -> Option<Engasgo> {
        let lento = match self.mediana() {
            Some(m) if q.ms > self.fator * m && q.ms > self.minimo => Some(m),
            _ => None,
        };
        if self.janela.len() == self.cap {
            self.janela.pop_front();
        }
        self.janela.push_back(q.ms);
        match lento {
            Some(m) => {
                if !self.descartando {
                    self.corrida.push((q, m));
                    if self.corrida.len() > self.max_seguidos {
                        self.corrida.clear();
                        self.descartando = true;
                    }
                }
                None
            }
            None => {
                self.descartando = false;
                if self.corrida.is_empty() {
                    return None;
                }
                let c = std::mem::take(&mut self.corrida);
                let ms: f64 = c.iter().map(|(q, _)| q.ms).sum();
                let (q0, m0) = c[0];
                let ql = c[c.len() - 1].0;
                Some(Engasgo {
                    ms,
                    quadros: c.len(),
                    mediana: m0,
                    inicio: q0.fim.saturating_sub((q0.ms * 1e6) as u64),
                    fim: ql.fim,
                })
            }
        }
    }

    pub fn zerar(&mut self) {
        self.janela.clear();
        self.corrida.clear();
        self.descartando = false;
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const LOG: &str = "v1\n0.7.2\n---------------------SYSTEM INFO---------------------\n\
os,cpu,gpu,ram,kernel,driver,cpuscheduler\n\
Void Linux,AMD Ryzen 5 4600G with Radeon Graphics,AMD Radeon RX 580 Series (RADV POLARIS10),16 GB,6.12.5_1,Mesa 25.0.0,EEVDF\n\
--------------------FRAME METRICS--------------------\n\
fps,frametime,cpu_load,cpu_power,gpu_load,cpu_temp,gpu_temp,gpu_core_clock,gpu_mem_clock,gpu_vram_used,gpu_power,ram_used,swap_used,process_rss,cpu_mhz,elapsed\n\
60.1,16.64,23,0,88,55,70,1340,2000,3.2,120,6.1,0,2.3,3900,1000000000\n\
59.8,16.72,23,0,88,55,70,1340,2000,3.2,120,6.1,0,2.3,3900,1016720000\n\
20.8,48.0,23,0,88,55,70,1340,2000,3.2,120,6.1,0,2.3,3900,1064720000\n";

    #[test]
    fn csv_do_mangohud_com_versao() {
        let mut l = LeitorCsv::default();
        let mut q = Vec::new();
        l.alimentar(LOG.as_bytes(), 5_000_000_000, &mut q);
        assert_eq!(q.len(), 3);
        assert_eq!(q[0].ms, 16.64);
        assert_eq!(q[2].ms, 48.0);
        // origem = 5e9 - 1.06472e9 (a última linha é a mais perto da leitura)
        assert_eq!(q[2].fim, 5_000_000_000);
        assert_eq!(q[0].fim, 5_000_000_000 - 64_720_000);
    }

    #[test]
    fn csv_aos_pedacos_e_sem_elapsed() {
        let mut l = LeitorCsv::default();
        let mut q = Vec::new();
        let t = "os,cpu\nx,y\nfps,frametime,cpu_load\n60,16.6,1\n30,33";
        l.alimentar(&t.as_bytes()[..20], 10, &mut q);
        assert!(q.is_empty());
        l.alimentar(&t.as_bytes()[20..], 20, &mut q);
        assert_eq!(q, vec![Quadro { ms: 16.6, fim: 20 }]);
        l.alimentar(b".3,1\n", 30, &mut q);
        assert_eq!(q[1], Quadro { ms: 33.3, fim: 30 });
    }

    #[test]
    fn linhas_ruins_sao_ignoradas() {
        let mut l = LeitorCsv::default();
        let mut q = Vec::new();
        l.alimentar(b"60,16.6\nfps,frametime\nabc,def\n60,-1\n60,nan\n,\n60,16.6\n", 0, &mut q);
        assert_eq!(q.len(), 1);
    }

    fn q(ms: f64) -> Quadro {
        Quadro { ms, fim: 0 }
    }

    #[test]
    fn detector_acha_pico_e_ignora_ruido() {
        let mut d = Detector::novo(120, 2.0, 25.0);
        for i in 0..200 {
            let ms = 16.0 + (i % 5) as f64 * 0.5; // ruído normal
            assert!(d.ver(q(ms)).is_none());
        }
        assert!(d.ver(q(30.0)).is_none()); // 30 < 2 × 17
        assert!(d.ver(q(16.0)).is_none());
        assert!(d.ver(q(48.0)).is_none(), "só avisa quando o engasgo acaba");
        let e = d.ver(q(16.5)).expect("engasgo");
        assert_eq!((e.ms, e.quadros, e.mediana.round()), (48.0, 1, 17.0));
        // mínimo absoluto: num jogo a 300 fps, 8 ms não é engasgo
        let mut d = Detector::novo(120, 2.0, 25.0);
        for _ in 0..100 {
            d.ver(q(3.3));
        }
        assert!(d.ver(q(8.0)).is_none() && d.ver(q(3.3)).is_none());
        d.ver(q(26.0));
        assert!(d.ver(q(3.3)).is_some());
    }

    #[test]
    fn engasgo_de_varios_quadros_vira_um_so() {
        let mut d = Detector::novo(120, 2.0, 25.0);
        for i in 0..100 {
            d.ver(Quadro { ms: 16.0, fim: i * 16_000_000 });
        }
        d.ver(Quadro { ms: 40.0, fim: 2_000_000_000 });
        d.ver(Quadro { ms: 35.0, fim: 2_035_000_000 });
        let e = d.ver(Quadro { ms: 16.0, fim: 2_051_000_000 }).unwrap();
        assert_eq!((e.ms, e.quadros), (75.0, 2));
        assert_eq!((e.inicio, e.fim), (1_960_000_000, 2_035_000_000));
    }

    #[test]
    fn detector_aquece_e_ignora_mudanca_de_ritmo() {
        let mut d = Detector::novo(120, 2.0, 25.0);
        // começo do jogo (tela de carregamento) não acusa nada
        for _ in 0..AQUECIMENTO {
            assert!(d.ver(q(200.0)).is_none());
        }
        // jogo que caiu de 60 pra 25 fps numa cena pesada: não é engasgo
        let mut d = Detector::novo(120, 2.0, 25.0);
        for _ in 0..100 {
            d.ver(q(16.6));
        }
        let mut acusados = 0;
        for _ in 0..300 {
            if d.ver(q(40.0)).is_some() {
                acusados += 1;
            }
        }
        for _ in 0..10 {
            if d.ver(q(16.6)).is_some() {
                acusados += 1;
            }
        }
        assert_eq!(acusados, 0);
    }

}
