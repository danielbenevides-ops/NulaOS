//! taskset(1) do util-linux (schedutils/taskset.c + lib/cpuset.c). Licença GPL-2.0-only no
//! taskset.c ("version 2" sem "or later"); o lib/cpuset.c é domínio público. Aqui fica
//! GPL-2.0-only, como o original.
//!
//! Mostra ou muda a afinidade de CPU de um processo, ou roda um comando com a afinidade nova.
//! Entre 2.39 e 2.41 só mudou o texto da ajuda (-h e -V passam pro C).

use crate::comum::{eprint_bytes, errno, fim, short_name, warnx, Out};
use crate::gnu_getopt::{Getopt, LongOpt, NO};
use crate::setsid::{err_msg, exec_ou_morre};

const PF_NO_SETAFFINITY: u64 = 0x04000000;

/// cpu_set_t de tamanho variável (vetor de unsigned long, como o CPU_ALLOC da glibc)
struct Conj {
    w: Vec<u64>,
}

impl Conj {
    fn novo(ncpus: usize) -> Conj {
        Conj { w: vec![0; ncpus.div_ceil(64).max(1)] }
    }
    fn bytes(&self) -> usize {
        self.w.len() * 8
    }
    fn nbits(&self) -> usize {
        self.w.len() * 64
    }
    fn liga(&mut self, i: u64) {
        // CPU_SET_S ignora bit fora do tamanho
        if (i as u128) < self.nbits() as u128 {
            self.w[(i / 64) as usize] |= 1u64 << (i % 64);
        }
    }
    fn tem(&self, i: usize) -> bool {
        i < self.nbits() && self.w[i / 64] & (1u64 << (i % 64)) != 0
    }
    fn zera(&mut self) {
        self.w.iter_mut().for_each(|x| *x = 0);
    }
}

fn get_affinity(pid: i32, c: &mut Conj) -> i64 {
    c.zera();
    let r = unsafe { libc::syscall(libc::SYS_sched_getaffinity, pid, c.bytes(), c.w.as_mut_ptr()) };
    r
}

fn get_max_number_of_cpus() -> i64 {
    let mut cpus = 2048usize;
    loop {
        let mut c = Conj::novo(cpus);
        let n = get_affinity(0, &mut c);
        if n < 0 && errno() == libc::EINVAL && cpus < 1024 * 1024 {
            cpus *= 2;
            continue;
        }
        return n * 8;
    }
}

fn cpulist_create(c: &Conj) -> Vec<u8> {
    let max = c.nbits();
    let mut s = Vec::new();
    let mut i = 0;
    while i < max {
        if c.tem(i) {
            let mut run = 0;
            let mut j = i + 1;
            while j < max && c.tem(j) {
                run += 1;
                j += 1;
            }
            if run == 0 {
                s.extend_from_slice(format!("{},", i).as_bytes());
            } else if run == 1 {
                s.extend_from_slice(format!("{},{},", i, i + 1).as_bytes());
                i += 1;
            } else {
                s.extend_from_slice(format!("{}-{},", i, i + run).as_bytes());
                i += run;
            }
        }
        i += 1;
    }
    s.pop_if(|x| *x == b',');
    s
}

fn cpumask_create(c: &Conj) -> Vec<u8> {
    let mut s = Vec::new();
    let mut cpu = c.nbits() as i64 - 4;
    while cpu >= 0 {
        let u = cpu as usize;
        let v = (c.tem(u) as u8) | (c.tem(u + 1) as u8) << 1 | (c.tem(u + 2) as u8) << 2 | (c.tem(u + 3) as u8) << 3;
        if !s.is_empty() || v != 0 {
            s.push(if v < 10 { b'0' + v } else { b'a' + v - 10 });
        }
        cpu -= 4;
    }
    if s.is_empty() {
        s.push(b'0');
    }
    s
}

fn char_to_val(c: u8) -> i32 {
    match c {
        b'0'..=b'9' => (c - b'0') as i32,
        b'a'..=b'f' => (c - b'a' + 10) as i32,
        b'A'..=b'F' => (c - b'A' + 10) as i32,
        _ => -1,
    }
}

fn cpumask_parse(s: &[u8], c: &mut Conj) -> bool {
    let len = s.len() as i64;
    let mut ptr = len - 1;
    let mut ini = 0i64;
    if len > 1 && s[0] == b'0' && s[1] == b'x' {
        ini = 2;
    }
    c.zera();
    let mut cpu: u64 = 0;
    // antes do argumento, na memória do C, fica o \0 do argumento anterior: dá -1 (erro)
    let em = |p: i64| -> u8 { if p >= 0 { s[p as usize] } else { 0 } };
    while ptr >= ini {
        if em(ptr) == b',' {
            ptr -= 1;
        }
        let v = char_to_val(em(ptr));
        if v < 0 {
            return false;
        }
        for k in 0..4 {
            if v & (1 << k) != 0 {
                c.liga(cpu + k);
            }
        }
        ptr -= 1;
        cpu += 4;
    }
    true
}

/// nextnumber: Ok((valor truncado em unsigned int, fim)) ou Err
fn nextnumber(s: &[u8], p: usize) -> Result<(u32, usize), ()> {
    if p >= s.len() || !s[p].is_ascii_digit() {
        return Err(());
    }
    let mut i = p;
    let mut v: u64 = 0;
    let mut est = false;
    while i < s.len() && s[i].is_ascii_digit() {
        match v.checked_mul(10).and_then(|x| x.checked_add((s[i] - b'0') as u64)) {
            Some(x) => v = x,
            None => est = true,
        }
        i += 1;
    }
    if est {
        return Err(()); // ERANGE no strtoul
    }
    Ok((v as u32, i))
}

fn nexttoken(s: &[u8], q: Option<usize>, sep: u8) -> Option<usize> {
    let q = q?;
    s[q.min(s.len())..].iter().position(|&c| c == sep).map(|i| q + i + 1)
}

enum Lista {
    Ok,
    Erro,
    /// o laço do C nunca acaba (o número dá a volta no unsigned int)
    Trava,
}

fn cpulist_parse(s: &[u8], c: &mut Conj) -> Lista {
    c.zera();
    let mut q = Some(0usize);
    let mut end: Option<usize> = None;
    loop {
        let p = q;
        q = nexttoken(s, q, b',');
        let Some(p) = p else { break };
        let Ok((a, e)) = nextnumber(s, p) else { return Lista::Erro };
        end = Some(e);
        let mut b = a;
        let mut st = 1u32;
        let p = e;
        let c1 = nexttoken(s, Some(p), b'-');
        let c2 = nexttoken(s, Some(p), b',');
        if let Some(x) = c1 {
            if c2.is_none() || x < c2.unwrap() {
                let Ok((bb, e2)) = nextnumber(s, x) else { return Lista::Erro };
                b = bb;
                end = Some(e2);
                let c1b = if e2 < s.len() { nexttoken(s, Some(e2), b':') } else { None };
                if let Some(y) = c1b {
                    if c2.is_none() || y < c2.unwrap() {
                        let Ok((ss, e3)) = nextnumber(s, y) else { return Lista::Erro };
                        end = Some(e3);
                        if ss == 0 {
                            return Lista::Erro;
                        }
                        st = ss;
                    }
                }
            }
        }
        if a > b {
            return Lista::Erro;
        }
        // while (a <= b) { CPU_SET_S(a); a += s; } em unsigned int
        let ultimo = a as u64 + ((b - a) as u64 / st as u64) * st as u64;
        if ultimo + st as u64 > u32::MAX as u64 {
            // a += s dá a volta e o laço continua pra sempre
            return Lista::Trava;
        }
        let lim = (c.nbits() as u64).min(b as u64 + 1);
        let mut x = a as u64;
        while x < lim {
            c.liga(x);
            x += st as u64;
        }
    }
    if let Some(e) = end {
        if e < s.len() {
            return Lista::Erro;
        }
    }
    Lista::Ok
}

fn print_affinity(out: &mut Out, prog: &[u8], pid: i32, lista: bool, novo: bool, c: &Conj, buflen: usize) {
    let s = if lista { cpulist_create(c) } else { cpumask_create(c) };
    if lista && s.len() + 1 >= buflen {
        warnx(prog, b"internal error: conversion from cpuset to string failed");
        fim(out, prog, 1, 1);
    }
    let pid = if pid != 0 { pid } else { unsafe { libc::getpid() } };
    let qual = if novo { "new" } else { "current" };
    let tipo = if lista { "list" } else { "mask" };
    out.put(format!("pid {}'s {} affinity {}: ", pid, qual, tipo).as_bytes());
    out.put(&s);
    out.put(b"\n");
}

fn err_affinity(out: &mut Out, prog: &[u8], pid: i32, set: bool, e: i32) -> ! {
    let pid = if pid != 0 { pid } else { unsafe { libc::getpid() } };
    let m = format!("failed to {} pid {}'s affinity", if set { "set" } else { "get" }, pid);
    err_msg(prog, m.as_bytes(), e);
    fim(out, prog, 1, 1);
}

/// flags (campo 9) do /proc/PID/stat, como procfs_process_get_stat_nth()
fn flags_do_processo(pid: i32) -> Option<u64> {
    let d = std::fs::read(format!("/proc/{}/stat", pid)).ok()?;
    let d = &d[..d.len().min(8191)];
    let d = &d[..d.iter().position(|&c| c == 0).unwrap_or(d.len())];
    let fecha = d.iter().rposition(|&c| c == b')')?;
    let resto = d.get(fecha + 2..)?;
    let campo = resto.split(|&c| c == b' ').filter(|t| !t.is_empty()).nth(6)?;
    crate::numeros::ul_strtou64(campo, 10).ok()
}

struct Ts {
    pid: i32,
    set: Conj,
    lista: bool,
    so_ler: bool,
    buflen: usize,
}

fn do_taskset(out: &mut Out, prog: &[u8], ts: &mut Ts, novo: &Conj) {
    if ts.pid != 0 {
        if get_affinity(ts.pid, &mut ts.set) < 0 {
            err_affinity(out, prog, ts.pid, false, errno());
        }
        print_affinity(out, prog, ts.pid, ts.lista, false, &ts.set, ts.buflen);
    }
    if ts.so_ler {
        return;
    }
    let r = unsafe { libc::syscall(libc::SYS_sched_setaffinity, ts.pid, novo.bytes(), novo.w.as_ptr()) };
    if r < 0 {
        let mut e = errno();
        if e != libc::EPERM {
            // pid 0 = /proc/0, que não existe: o C também não acha e fica com o errno original
            if ts.pid > 0 {
                if let Some(f) = flags_do_processo(ts.pid) {
                    if f & PF_NO_SETAFFINITY != 0 {
                        warnx(prog, b"affinity cannot be set due to PF_NO_SETAFFINITY flag set");
                        e = libc::EINVAL;
                    }
                }
            }
        }
        err_affinity(out, prog, ts.pid, true, e);
    }
    if ts.pid != 0 {
        if get_affinity(ts.pid, &mut ts.set) < 0 {
            err_affinity(out, prog, ts.pid, false, errno());
        }
        print_affinity(out, prog, ts.pid, ts.lista, true, &ts.set, ts.buflen);
    }
}

pub fn main(mut argv: Vec<Vec<u8>>) -> i32 {
    let prog = short_name(&argv[0]);
    let orig = argv.clone();
    let mut out = Out::new();
    let longopts = [
        LongOpt::new("all-tasks", NO, b'a' as i32),
        LongOpt::new("pid", NO, b'p' as i32),
        LongOpt::new("cpu-list", NO, b'c' as i32),
        LongOpt::new("help", NO, b'h' as i32),
        LongOpt::new("version", NO, b'V' as i32),
    ];
    let mut g = Getopt::new();
    let mut li = 0;
    let mut pid: i32 = 0;
    let mut todas = false;
    let mut lista = false;
    let tryhelp = |out: &mut Out| -> ! {
        let mut m = b"Try '".to_vec();
        m.extend_from_slice(&prog);
        m.extend_from_slice(b" --help' for more information.\n");
        eprint_bytes(&m);
        fim(out, &prog, 1, 1);
    };
    loop {
        let c = g.next(&mut argv, b"+apchV", Some(&longopts), &mut li, false);
        if c == -1 {
            break;
        }
        match c as u8 {
            b'a' => todas = true,
            b'p' => {
                let ult = argv[argv.len() - 1].clone();
                pid = crate::numeros::str2num_or_err(&mut out, &prog, &ult, 10, b"invalid PID argument", i32::MIN as i64, i32::MAX as i64)
                    as i32;
            }
            b'c' => lista = true,
            b'V' | b'h' => crate::comum::repassa_c("taskset", &orig),
            _ => tryhelp(&mut out),
        }
    }
    let n = argv.len() - g.optind;
    if (pid == 0 && n < 2) || (pid != 0 && !(1..=2).contains(&n)) {
        warnx(&prog, b"bad usage");
        tryhelp(&mut out);
    }
    let ncpus = get_max_number_of_cpus();
    if ncpus <= 0 {
        warnx(&prog, b"cannot determine NR_CPUS; aborting");
        fim(&mut out, &prog, 1, 1);
    }
    let set = Conj::novo(ncpus as usize);
    let buflen = 7 * set.nbits();
    let mut novo = Conj::novo(ncpus as usize);
    let mut ts = Ts { pid: 0, set, lista, so_ler: false, buflen };
    let alvo = argv[g.optind].clone();
    if n == 1 {
        ts.so_ler = true;
    } else if lista {
        match cpulist_parse(&alvo, &mut novo) {
            Lista::Ok => {}
            Lista::Erro => {
                let mut m = b"failed to parse CPU list: ".to_vec();
                m.extend_from_slice(&alvo);
                warnx(&prog, &m);
                fim(&mut out, &prog, 1, 1);
            }
            Lista::Trava => crate::comum::repassa_c("taskset", &orig),
        }
    } else if !cpumask_parse(&alvo, &mut novo) {
        let mut m = b"failed to parse CPU mask: ".to_vec();
        m.extend_from_slice(&alvo);
        warnx(&prog, &m);
        fim(&mut out, &prog, 1, 1);
    }

    if todas && pid != 0 {
        // procfs_process_next_tid: /proc/PID/task na ordem do readdir
        if let Ok(rd) = std::fs::read_dir(format!("/proc/{}/task", pid as u32 as usize)) {
            for d in rd.flatten() {
                use std::os::unix::ffi::OsStrExt;
                let nome = d.file_name();
                let nb = nome.as_bytes();
                if nb.is_empty() || !nb.iter().all(|c| c.is_ascii_digit()) {
                    continue;
                }
                let Ok(t) = std::str::from_utf8(nb).unwrap().parse::<i32>() else { continue };
                ts.pid = t;
                do_taskset(&mut out, &prog, &mut ts, &novo);
            }
        }
    } else {
        ts.pid = pid;
        do_taskset(&mut out, &prog, &mut ts, &novo);
    }
    if pid == 0 {
        if out.flush() != 0 {
            // o exec perde o buffer do C de qualquer jeito; aqui só não deixa sobrar nada
        }
        exec_ou_morre(&mut out, &prog, &argv[g.optind + 1..]);
    }
    fim(&mut out, &prog, 0, 1)
}
