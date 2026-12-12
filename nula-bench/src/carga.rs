//! Processos de carga usados pelo `pressao`. Cada um roda como um processo
//! filho separado (o próprio nula-bench com um subcomando escondido), pra que
//! o matador de OOM possa escolher entre eles como faria num sistema de verdade.
//!
//! - balão: trava RAM com mlock pra simular uma máquina com menos memória
//! - jogo: conjunto ativo tocado a cada quadro (60 por segundo); mede o intervalo entre quadros
//! - fundo: "apps abertos" com memória quase parada (toca um pedaço por segundo)
//! - comilão: vazamento que cresce a uma taxa fixa até alguém matar

use std::fs::OpenOptions;
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

pub const PAG: usize = 4096;
/// Espaço de quadros guardados na memória compartilhada do jogo (10 min a 60 fps).
pub const MAX_QUADROS: usize = 36_000;

/// Memória compartilhada entre o filho e o nula-bench (arquivo em /dev/shm).
pub struct Compartilhado {
    ptr: *mut u8,
    tam: usize,
}

unsafe impl Send for Compartilhado {}
unsafe impl Sync for Compartilhado {}

impl Compartilhado {
    pub fn abrir(caminho: &str, tam: usize) -> Compartilhado {
        let f = OpenOptions::new().read(true).write(true).create(true).open(caminho).expect("abrir memória compartilhada");
        f.set_len(tam as u64).unwrap();
        let ptr = unsafe {
            libc::mmap(std::ptr::null_mut(), tam, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, f.as_raw_fd(), 0)
        };
        assert!(ptr != libc::MAP_FAILED, "mmap compartilhado");
        Compartilhado { ptr: ptr as *mut u8, tam }
    }
    /// Contador atômico na posição i (em u64).
    pub fn contador(&self, i: usize) -> &AtomicU64 {
        assert!((i + 1) * 8 <= self.tam);
        unsafe { &*(self.ptr.add(i * 8) as *const AtomicU64) }
    }
    /// Intervalo do quadro n em µs (u32), depois dos 8 contadores iniciais.
    pub fn quadro(&self, n: usize) -> &std::sync::atomic::AtomicU32 {
        let off = 64 + n * 4;
        assert!(off + 4 <= self.tam);
        unsafe { &*(self.ptr.add(off) as *const std::sync::atomic::AtomicU32) }
    }
}

// contadores: 0 = pronto (1), 1 = MiB alocados, 2 = quadros gravados
pub const C_PRONTO: usize = 0;
pub const C_MIB: usize = 1;
pub const C_QUADROS: usize = 2;

pub fn tam_compartilhado() -> usize {
    64 + MAX_QUADROS * 4
}

/// Gerador xorshift (rápido, sem dependência).
pub struct Aleat(u64);
impl Aleat {
    pub fn novo(s: u64) -> Aleat {
        Aleat(s | 1)
    }
    pub fn prox(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
}

const TEXTO: &[u8] = b"struct { int id; char nome[32]; double x, y, z; } <div class=\"item\">conteudo da pagina</div> {\"chave\": \"valor\", \"n\": 12345} ";

/// Monta 64 páginas-modelo onde uma fração `aleat` de cada bloco de 64 bytes
/// é aleatória e o resto é texto repetido. Com aleat=0,3 o lz4/zstd comprime
/// por volta de 3x, perto do que se vê em memória de navegador e jogos.
pub fn modelos(aleat: f64, semente: u64) -> Vec<u8> {
    let mut r = Aleat::novo(semente);
    let mut v = vec![0u8; 64 * PAG];
    let n_aleat = ((64.0 * aleat).round() as usize).min(64);
    for (bi, bloco) in v.chunks_mut(64).enumerate() {
        for (i, b) in bloco.iter_mut().enumerate() {
            *b = if i < n_aleat { r.prox() as u8 } else { TEXTO[(bi * 7 + i) % TEXTO.len()] };
        }
    }
    v
}

/// Mapeia `mib` MiB anônimos e preenche página a página (10% de páginas
/// zeradas, o resto a partir dos modelos, cada página com 8 bytes únicos).
pub fn alocar_preencher(mib: usize, aleat: f64, semente: u64, contador_mib: Option<&AtomicU64>, taxa_mib_s: f64) -> (*mut u8, usize) {
    let tam = mib * 1048576;
    if tam == 0 {
        return (std::ptr::null_mut(), 0);
    }
    let p = unsafe {
        libc::mmap(std::ptr::null_mut(), tam, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_PRIVATE | libc::MAP_ANONYMOUS, -1, 0)
    };
    assert!(p != libc::MAP_FAILED, "mmap de {mib} MiB falhou");
    let p = p as *mut u8;
    unsafe { libc::madvise(p as *mut _, tam, libc::MADV_NOHUGEPAGE) };
    let m = modelos(aleat, semente);
    let mut r = Aleat::novo(semente ^ 0x9e3779b97f4a7c15);
    let inicio = Instant::now();
    let pags_mib = 1048576 / PAG;
    for mi in 0..mib {
        for j in 0..pags_mib {
            let pg = mi * pags_mib + j;
            let dst = unsafe { std::slice::from_raw_parts_mut(p.add(pg * PAG), PAG) };
            let x = r.prox();
            if x % 10 == 0 {
                dst[0] = 0; // página zerada (mas presente)
            } else {
                let k = (x >> 8) as usize % 64;
                dst.copy_from_slice(&m[k * PAG..(k + 1) * PAG]);
                dst[..8].copy_from_slice(&r.prox().to_le_bytes());
            }
        }
        if let Some(c) = contador_mib {
            c.store(mi as u64 + 1, Ordering::Relaxed);
        }
        if taxa_mib_s > 0.0 {
            let alvo = Duration::from_secs_f64((mi + 1) as f64 / taxa_mib_s);
            let dec = inicio.elapsed();
            if alvo > dec {
                std::thread::sleep(alvo - dec);
            }
        }
    }
    (p, tam)
}

fn oom_adj(v: i32) {
    let _ = std::fs::write("/proc/self/oom_score_adj", v.to_string());
}

fn dormir_pra_sempre() -> ! {
    loop {
        unsafe { libc::pause() };
    }
}

/// Toca uma página (lê e escreve um byte), forçando ela a voltar pra RAM.
#[inline]
fn tocar(p: *mut u8, pg: usize, v: u8) -> u8 {
    unsafe {
        let a = p.add(pg * PAG + 8 + (v as usize % 64));
        let x = std::ptr::read_volatile(a);
        std::ptr::write_volatile(a, x.wrapping_add(1));
        x
    }
}

pub fn balao(mib: usize, shm: &str) -> ! {
    oom_adj(-1000);
    let c = Compartilhado::abrir(shm, tam_compartilhado());
    let tam = mib * 1048576;
    let p = unsafe {
        libc::mmap(std::ptr::null_mut(), tam, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_PRIVATE | libc::MAP_ANONYMOUS, -1, 0)
    };
    assert!(p != libc::MAP_FAILED);
    if unsafe { libc::mlock(p, tam) } != 0 {
        eprintln!("balão: mlock falhou (precisa de root ou ulimit -l): {}", std::io::Error::last_os_error());
        std::process::exit(2);
    }
    c.contador(C_MIB).store(mib as u64, Ordering::Relaxed);
    c.contador(C_PRONTO).store(1, Ordering::Release);
    dormir_pra_sempre()
}

/// Jogo: `mib` de conjunto ativo; a cada quadro toca 1/`fatias` das páginas
/// (o conjunto inteiro passa a cada `fatias` quadros) e grava o intervalo.
pub fn jogo(mib: usize, fps: f64, fatias: usize, aleat: f64, shm: &str) -> ! {
    let c = Compartilhado::abrir(shm, tam_compartilhado());
    let (p, tam) = alocar_preencher(mib, aleat, 1, None, 0.0);
    let n_pag = tam / PAG;
    c.contador(C_PRONTO).store(1, Ordering::Release);
    let periodo = Duration::from_secs_f64(1.0 / fps);
    let mut prox = Instant::now();
    let mut ultimo = Instant::now();
    let mut q: usize = 0;
    let mut soma = 0u8;
    loop {
        let fatia = q % fatias;
        let mut pg = fatia;
        while pg < n_pag {
            soma = soma.wrapping_add(tocar(p, pg, soma));
            pg += fatias;
        }
        let agora = Instant::now();
        if q > 0 && q < MAX_QUADROS {
            let us = agora.duration_since(ultimo).as_micros().min(u32::MAX as u128) as u32;
            c.quadro(q - 1).store(us, Ordering::Relaxed);
            c.contador(C_QUADROS).store(q as u64, Ordering::Release);
        }
        ultimo = agora;
        q += 1;
        prox += periodo;
        let agora = Instant::now();
        if prox > agora {
            std::thread::sleep(prox - agora);
        } else {
            prox = agora; // atrasou: não tenta compensar (como um jogo com vsync)
        }
    }
}

/// App de fundo: memória quase parada; toca `toque_pct`% das páginas por segundo, ao acaso.
pub fn fundo(mib: usize, toque_pct: f64, aleat: f64, semente: u64, shm: &str) -> ! {
    let c = Compartilhado::abrir(shm, tam_compartilhado());
    let (p, tam) = alocar_preencher(mib, aleat, semente, None, 0.0);
    let n_pag = tam / PAG;
    c.contador(C_PRONTO).store(1, Ordering::Release);
    let mut r = Aleat::novo(semente * 31 + 7);
    let n = ((n_pag as f64) * toque_pct / 100.0).max(1.0) as usize;
    loop {
        let t = Instant::now();
        for _ in 0..n {
            let pg = r.prox() as usize % n_pag;
            tocar(p, pg, 3);
        }
        let d = t.elapsed();
        if d < Duration::from_secs(1) {
            std::thread::sleep(Duration::from_secs(1) - d);
        }
    }
}

/// Comilão: cresce `taxa` MiB/s até `max_mib` (0 = sem limite) e fica parado.
pub fn comilao(taxa: f64, max_mib: usize, aleat: f64, shm: &str) -> ! {
    let c = Compartilhado::abrir(shm, tam_compartilhado());
    c.contador(C_PRONTO).store(1, Ordering::Release);
    let max = if max_mib == 0 { 1 << 20 } else { max_mib }; // 1 TiB "sem limite"
    // aloca em pedaços de 64 MiB pra não reservar 1 TiB de uma vez
    let mut feito = 0usize;
    let inicio = Instant::now();
    while feito < max {
        let pedaço = 64.min(max - feito);
        let mapa = unsafe {
            libc::mmap(std::ptr::null_mut(), pedaço * 1048576, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_PRIVATE | libc::MAP_ANONYMOUS, -1, 0)
        };
        if mapa == libc::MAP_FAILED {
            break;
        }
        let m = modelos(aleat, 77 + feito as u64);
        let mut r = Aleat::novo(feito as u64 + 5);
        for mi in 0..pedaço {
            for j in 0..256 {
                let dst = unsafe { std::slice::from_raw_parts_mut((mapa as *mut u8).add((mi * 256 + j) * PAG), PAG) };
                let k = r.prox() as usize % 64;
                dst.copy_from_slice(&m[k * PAG..(k + 1) * PAG]);
                dst[..8].copy_from_slice(&r.prox().to_le_bytes());
            }
            feito += 1;
            c.contador(C_MIB).store(feito as u64, Ordering::Relaxed);
            let alvo = Duration::from_secs_f64(feito as f64 / taxa);
            let dec = inicio.elapsed();
            if alvo > dec {
                std::thread::sleep(alvo - dec);
            }
        }
    }
    dormir_pra_sempre()
}
