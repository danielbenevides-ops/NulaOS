//! Trava as páginas do processo na RAM.
//!
//! Sem swap, o kernel ainda pode jogar fora páginas de código (elas voltam do
//! disco depois). Com a memória apertada isso vira "thrashing": cada tecla custa
//! leituras de disco. mlockall evita isso pro componente que precisa responder.

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub enum Trava {
    /// Tudo travado, inclusive o que for alocado depois.
    Total,
    /// Só o que já estava mapeado (o limite RLIMIT_MEMLOCK não deixou o resto).
    SoAtual,
    /// Parte das regiões (o resto bateu no limite de mlock).
    Parcial,
    #[default]
    Nenhuma,
}

pub fn travar_tudo() -> Trava {
    unsafe {
        if libc::mlockall(libc::MCL_CURRENT | libc::MCL_FUTURE) == 0 {
            return Trava::Total;
        }
        if libc::mlockall(libc::MCL_CURRENT) == 0 {
            return Trava::SoAtual;
        }
    }
    Trava::Nenhuma
}

/// Só o que já está mapeado (sem MCL_FUTURE). Pra quem vai mapear buffers
/// grandes depois (tela cheia = 8 MB por monitor): com MCL_FUTURE o mmap deles
/// falharia ao passar do RLIMIT_MEMLOCK de usuário comum.
pub fn travar_atual() -> Trava {
    if unsafe { libc::mlockall(libc::MCL_CURRENT) } == 0 {
        Trava::SoAtual
    } else {
        Trava::Nenhuma
    }
}

/// Trava tudo que está mapeado agora, menos as regiões cujo nome contém algum
/// de `pular` (ex.: o memfd do quadro de pixels, que é grande e é do compositor
/// também). Resolve o caso do usuário comum: limite de 8 MB de mlock, mas o
/// processo em si cabe com folga.
pub fn travar_exceto(pular: &[&str]) -> Trava {
    let Ok(m) = std::fs::read_to_string("/proc/self/maps") else { return Trava::Nenhuma };
    let (mut ok, mut falhou) = (0, 0);
    for l in m.lines() {
        if pular.iter().any(|p| l.contains(p)) || l.ends_with("[vvar]") || l.ends_with("[vsyscall]") || l.ends_with("[vvar_vclock]") {
            continue;
        }
        let Some((ini, fim)) = l.split_whitespace().next().and_then(|r| r.split_once('-')) else { continue };
        let (Ok(a), Ok(b)) = (usize::from_str_radix(ini, 16), usize::from_str_radix(fim, 16)) else { continue };
        if unsafe { libc::mlock(a as *const libc::c_void, b - a) } == 0 {
            ok += 1;
        } else {
            falhou += 1;
        }
    }
    match (ok, falhou) {
        (0, _) => Trava::Nenhuma,
        (_, 0) => Trava::SoAtual,
        _ => Trava::Parcial,
    }
}

/// Toca `bytes` de pilha agora, pra não ter page fault nela no pior momento.
#[inline(never)]
pub fn pre_tocar_pilha(bytes: usize) {
    fn tocar(restante: usize) {
        let mut bloco = [0u8; 16 * 1024];
        unsafe { std::ptr::write_volatile(bloco.as_mut_ptr(), 1) };
        if restante > bloco.len() {
            tocar(restante - bloco.len());
        }
        std::hint::black_box(&mut bloco);
    }
    tocar(bytes);
}

/// RSS e PSS atuais em KiB (de /proc/self/smaps_rollup), pra autoavaliação.
pub fn memoria_propria() -> Option<(u64, u64)> {
    let s = std::fs::read_to_string("/proc/self/smaps_rollup").ok()?;
    let campo = |n: &str| {
        s.lines()
            .find(|l| l.starts_with(n))
            .and_then(|l| l.split_whitespace().nth(1)?.parse().ok())
    };
    Some((campo("Rss:")?, campo("Pss:")?))
}
