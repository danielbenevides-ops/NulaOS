//! process_madvise: manda as páginas de outro processo pro swap (MADV_PAGEOUT) ou pede pra
//! trazer de volta antes de precisar (MADV_WILLNEED). Funciona com ou sem cgroup.

use std::fs;

const SYS_PIDFD_OPEN: libc::c_long = 434;
const SYS_PROCESS_MADVISE: libc::c_long = 440;
pub const MADV_PAGEOUT: i32 = 21;
pub const MADV_WILLNEED: i32 = 3;
/// UIO_MAXIOV: máximo de pedaços por chamada.
const LOTE: usize = 1024;
/// Pedaço máximo: VMA grande é cortada pra dividir o trabalho entre as threads.
const PEDACO: u64 = 64 << 20;

pub fn pidfd_open(pid: i32) -> i32 {
    unsafe { libc::syscall(SYS_PIDFD_OPEN, pid, 0) as i32 }
}

/// Faixas de memória que valem a pena: tudo menos as especiais do kernel e mapeamentos de
/// dispositivo (/dev/dri da GPU: VM_PFNMAP, o kernel recusa).
pub fn faixas(pid: i32) -> Vec<(u64, u64)> {
    let s = fs::read_to_string(format!("{}/{}/maps", crate::sistema::proc_dir(), pid)).unwrap_or_default();
    let mut v = Vec::new();
    for l in s.lines() {
        let mut it = l.split_whitespace();
        let (Some(faixa), Some(perm)) = (it.next(), it.next()) else { continue };
        let caminho = it.nth(3).unwrap_or("");
        if perm.starts_with("---") || caminho.starts_with("/dev/") || caminho.starts_with("[v") {
            continue; // guarda de pilha, GPU, [vdso] [vvar] [vsyscall]
        }
        let Some((a, b)) = faixa.split_once('-') else { continue };
        let (Ok(a), Ok(b)) = (u64::from_str_radix(a, 16), u64::from_str_radix(b, 16)) else { continue };
        let mut i = a;
        while i < b {
            let n = (b - i).min(PEDACO);
            v.push((i, n));
            i += n;
        }
    }
    v
}

/// Aplica o conselho em todas as faixas, pulando as que o kernel recusar.
/// Devolve os bytes aceitos.
fn aplicar(pidfd: i32, faixas: &[(u64, u64)], conselho: i32) -> u64 {
    let mut total = 0u64;
    let mut i = 0;
    while i < faixas.len() {
        let fim = (i + LOTE).min(faixas.len());
        let iov: Vec<libc::iovec> = faixas[i..fim]
            .iter()
            .map(|&(a, n)| libc::iovec { iov_base: a as *mut _, iov_len: n as usize })
            .collect();
        let r = unsafe { libc::syscall(SYS_PROCESS_MADVISE, pidfd, iov.as_ptr(), iov.len(), conselho, 0) };
        if r < 0 {
            let e = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
            if e == libc::ESRCH || e == libc::EPERM || e == libc::ENOSYS || e == libc::EBADF {
                break; // processo sumiu ou não dá: desiste dele
            }
            i += 1; // primeira faixa recusada (EINVAL, ENOMEM): pula
            continue;
        }
        let mut r = r as u64;
        total += r;
        // parcial: acha a faixa onde parou e pula ela
        let mut j = i;
        while j < fim && r >= faixas[j].1 {
            r -= faixas[j].1;
            j += 1;
        }
        i = if j < fim { j + 1 } else { fim };
    }
    total
}

/// Pré-carga lendo 1 byte de cada página com process_vm_readv: o kernel traz a página do
/// zram como numa falta de página normal do jogo e já solta a cópia comprimida (o
/// MADV_WILLNEED deixa a cópia no zram, gastando RAM dobrado até o próximo aperto).
fn ler_paginas(pid: i32, faixas: &[(u64, u64)]) -> u64 {
    let mut buf = [0u8; LOTE];
    let local = libc::iovec { iov_base: buf.as_mut_ptr() as *mut _, iov_len: LOTE };
    let mut total = 0u64;
    let mut rem: Vec<libc::iovec> = Vec::with_capacity(LOTE);
    let mut enviar = |rem: &mut Vec<libc::iovec>| -> bool {
        let mut i = 0;
        while i < rem.len() {
            let r = unsafe { libc::process_vm_readv(pid, &local, 1, rem[i..].as_ptr(), (rem.len() - i) as u64, 0) };
            if r < 0 {
                let e = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
                if e == libc::ESRCH || e == libc::EPERM {
                    return false;
                }
                i += 1; // página que não dá pra ler: pula
                continue;
            }
            total += r as u64 * 4096;
            i += r as usize + 1; // cada pedaço tem 1 byte: parou no r-ésimo, pula ele
        }
        rem.clear();
        true
    };
    for &(a, n) in faixas {
        let mut p = a;
        while p < a + n {
            rem.push(libc::iovec { iov_base: p as *mut _, iov_len: 1 });
            p += 4096;
            if rem.len() == LOTE && !enviar(&mut rem) {
                return total;
            }
        }
    }
    enviar(&mut rem);
    total
}

/// Conselho especial (não é do kernel): ler as páginas pra trazer de volta.
pub const LER: i32 = -1;

/// Faz o conselho em vários processos, com `threads` em paralelo (o zram comprime na thread
/// que manda a página embora: mais threads, mais rápido). Devolve bytes aceitos.
pub fn em_paralelo(pids: &[i32], conselho: i32, threads: usize) -> u64 {
    let mut trabalho: Vec<(i32, (u64, u64))> = Vec::new();
    let mut fds = Vec::new();
    let mut pids_fd = Vec::new();
    for &p in pids {
        let fd = pidfd_open(p);
        if fd < 0 {
            continue;
        }
        fds.push(fd);
        pids_fd.push((fd, p));
        for f in faixas(p) {
            trabalho.push((fd, f));
        }
    }
    let threads = threads.max(1).min(trabalho.len().max(1));
    // distribui em rodízio: cada thread pega pedaços espalhados pela memória toda
    let mut partes: Vec<Vec<(i32, (u64, u64))>> = vec![Vec::new(); threads];
    for (k, t) in trabalho.into_iter().enumerate() {
        partes[k % threads].push(t);
    }
    let total: u64 = std::thread::scope(|s| {
        let hs: Vec<_> = partes
            .into_iter()
            .map(|parte| {
                let pids_fd = &pids_fd;
                s.spawn(move || {
                    let mut soma = 0;
                    let mut k = 0;
                    while k < parte.len() {
                        let fd = parte[k].0;
                        let mut f = Vec::new();
                        while k < parte.len() && parte[k].0 == fd {
                            f.push(parte[k].1);
                            k += 1;
                        }
                        soma += if conselho == LER { ler_paginas(pid_de(&pids_fd, fd), &f) } else { aplicar(fd, &f, conselho) };
                    }
                    soma
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap_or(0)).sum()
    });
    for fd in fds {
        unsafe { libc::close(fd) };
    }
    total
}

fn pid_de(v: &[(i32, i32)], fd: i32) -> i32 {
    v.iter().find(|x| x.0 == fd).map(|x| x.1).unwrap_or(-1)
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn faixas_do_proprio_processo() {
        let f = faixas(std::process::id() as i32);
        assert!(!f.is_empty());
        assert!(f.iter().all(|&(_, n)| n > 0 && n <= PEDACO));
    }
    #[test]
    fn ler_o_proprio() {
        let eu = std::process::id() as i32;
        assert!(em_paralelo(&[eu], LER, 2) > 0);
    }
}
