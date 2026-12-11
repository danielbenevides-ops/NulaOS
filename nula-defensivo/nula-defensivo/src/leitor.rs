//! Leitura de /proc sem custo escondido.
//!
//! `Fixo` abre o arquivo uma vez e relê com pread no mesmo buffer. Assim ler o
//! /proc/meminfo a cada 10 ms não abre arquivo, não resolve caminho e não aloca.

use std::fs::File;
use std::io;
use std::os::unix::fs::FileExt;

pub struct Fixo {
    arq: File,
    buf: Vec<u8>,
    tam: usize,
}

impl Fixo {
    pub fn abrir(caminho: &str, capacidade: usize) -> io::Result<Fixo> {
        Ok(Fixo { arq: File::open(caminho)?, buf: vec![0; capacidade], tam: 0 })
    }

    /// Relê o arquivo inteiro (até a capacidade) e devolve o texto.
    pub fn ler(&mut self) -> io::Result<&[u8]> {
        self.tam = self.arq.read_at(&mut self.buf, 0)?;
        Ok(&self.buf[..self.tam])
    }
}

/// Procura `chave` no começo de uma linha e devolve o primeiro número depois dela.
/// Feito pro formato do /proc/meminfo ("MemAvailable:   123456 kB").
pub fn campo(texto: &[u8], chave: &[u8]) -> Option<u64> {
    let mut i = 0;
    while i < texto.len() {
        let fim = texto[i..].iter().position(|&b| b == b'\n').map_or(texto.len(), |p| i + p);
        let l = &texto[i..fim];
        if l.starts_with(chave) {
            return numero(&l[chave.len()..]);
        }
        i = fim + 1;
    }
    None
}

/// Primeiro número decimal do pedaço (pula o que vier antes).
pub fn numero(s: &[u8]) -> Option<u64> {
    let ini = s.iter().position(|b| b.is_ascii_digit())?;
    let mut v: u64 = 0;
    for &b in &s[ini..] {
        if !b.is_ascii_digit() {
            break;
        }
        v = v.wrapping_mul(10).wrapping_add((b - b'0') as u64);
    }
    Some(v)
}

/// Memória do sistema em KiB.
#[derive(Debug, Default, Clone, Copy)]
pub struct Memoria {
    pub total: u64,
    pub disponivel: u64,
    pub swap_total: u64,
    pub swap_livre: u64,
}

pub fn memoria(meminfo: &[u8]) -> Memoria {
    Memoria {
        total: campo(meminfo, b"MemTotal:").unwrap_or(0),
        disponivel: campo(meminfo, b"MemAvailable:").unwrap_or(0),
        swap_total: campo(meminfo, b"SwapTotal:").unwrap_or(0),
        swap_livre: campo(meminfo, b"SwapFree:").unwrap_or(0),
    }
}

/// Lê um arquivo inteiro pra dentro de `buf` (reaproveitado). Pra arquivos por
/// processo, que mudam de pid a cada quadro.
pub fn ler_em(caminho: &str, buf: &mut Vec<u8>) -> io::Result<usize> {
    use std::io::Read;
    buf.clear();
    File::open(caminho)?.read_to_end(buf)
}
