//! "Jogo falso" pros testes: aloca e escreve N MB com dados parecidos com os de um jogo
//! (zeros, malhas em float, texturas, texto/structs repetidos e um pedaço aleatório que não
//! comprime), e roda quadros de 16 ms. Cada quadro lê um pedaço que anda pela memória toda
//! (uma volta a cada VOLTA segundos) mais 64 MB "quentes", como um jogo de verdade.
//!
//! Uso: jogo_falso MB [VOLTA_S]   (SIGUSR1: confere os dados e sai)
//! Imprime "q N inicio_ms dur_ms" por quadro (relógio de parede, ms) e no fim
//! "dados intactos" ou "DADOS CORROMPIDOS".

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

static SAIR: AtomicBool = AtomicBool::new(false);
extern "C" fn ao_sinal(_: i32) {
    SAIR.store(true, Ordering::SeqCst);
}

fn agora_ms() -> f64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs_f64() * 1000.0
}

fn hash(d: &[u64]) -> u64 {
    d.iter().fold(0xcbf29ce484222325u64, |h, &x| (h ^ x).wrapping_mul(0x100000001b3))
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.get(1).map(|x| x.as_str()) == Some("agora") {
        println!("{:.0}", agora_ms()); // relógio em ms pros scripts (o date do busybox não tem %N)
        return;
    }
    let mb: usize = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(2048);
    let volta: f64 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(2.0);
    unsafe { libc::signal(libc::SIGUSR1, ao_sinal as extern "C" fn(i32) as usize) };
    let n = mb << 17; // u64 por MB
    let t = Instant::now();
    let mut d = vec![0u64; n];
    let mut x = 0x9e3779b97f4a7c15u64;
    for (b, bloco) in d.chunks_mut(1 << 17).enumerate() {
        match b % 8 {
            // buffers zerados com um valor aqui e ali
            0 | 1 => {
                for i in (0..bloco.len()).step_by(512) {
                    bloco[i] = (b * 1000 + i) as u64;
                }
            }
            // malha: floats que mudam devagar (x, y, z, u)
            2 | 3 => {
                for (i, v) in bloco.iter_mut().enumerate() {
                    let f = (i as f32 * 0.001 + b as f32).sin();
                    let g = ((i / 7) as f32 * 0.01).cos();
                    *v = (f.to_bits() as u64) << 32 | g.to_bits() as u64;
                }
            }
            // textura: gradiente suave + ruído nos bits de baixo
            4 | 5 => {
                for (i, v) in bloco.iter_mut().enumerate() {
                    x ^= x << 13;
                    x ^= x >> 7;
                    x ^= x << 17;
                    let base = ((i % 1024) / 4) as u64 * 0x0101010101010101;
                    *v = base.wrapping_add(x & 0x0303030303030303);
                }
            }
            // structs/texto repetidos (nomes, entidades, scripts)
            6 => {
                let s = b"entidade:goblin;vida=100;pos=(12,40);anim=andar;dono=mapa_03;";
                for (i, v) in bloco.iter_mut().enumerate() {
                    let o = (i * 8) % (s.len() - 8);
                    *v = u64::from_le_bytes(s[o..o + 8].try_into().unwrap()) ^ ((i / 64) as u64);
                }
            }
            // já comprimido (áudio, texturas BC): aleatório
            _ => {
                for v in bloco.iter_mut() {
                    x ^= x << 13;
                    x ^= x >> 7;
                    x ^= x << 17;
                    *v = x;
                }
            }
        }
    }
    let h0 = hash(&d);
    let paginas = n / 512; // u64 por página de 4 KB
    let quente = paginas.min(64 << 8); // 64 MB
    let por_quadro = ((paginas as f64) / (volta * 60.0)).ceil() as usize;
    println!("pronto: {} MB escritos em {:.1} s", mb, t.elapsed().as_secs_f64());
    let out = std::io::stdout();
    let mut out = out.lock();
    let mut cursor = 0usize;
    let mut soma = 0u64;
    let mut q: u64 = 0;
    let quadro = Duration::from_micros(16_667);
    let mut prazo = Instant::now();
    while !SAIR.load(Ordering::Relaxed) {
        let ini = Instant::now();
        let ini_ms = agora_ms();
        for p in 0..quente {
            soma = soma.wrapping_add(unsafe { std::ptr::read_volatile(&d[p * 512]) });
        }
        for _ in 0..por_quadro {
            soma = soma.wrapping_add(unsafe { std::ptr::read_volatile(&d[cursor * 512 + 1]) });
            cursor = (cursor + 1) % paginas;
        }
        q += 1;
        let _ = writeln!(out, "q {} {:.1} {:.2}", q, ini_ms, ini.elapsed().as_secs_f64() * 1000.0);
        let _ = out.flush();
        prazo += quadro;
        let agora = Instant::now();
        if prazo > agora {
            std::thread::sleep(prazo - agora);
        } else {
            prazo = agora; // atrasou: não acumula
        }
    }
    let ok = hash(&d) == h0;
    println!("{} (soma {})", if ok { "dados intactos" } else { "DADOS CORROMPIDOS" }, soma % 10);
}
