//! renice(1) do util-linux (sys-utils/renice.c). Licença BSD-4-Clause-UC (Universidade da
//! Califórnia), igual ao original.
//!
//! Muda a prioridade (nice) de processos, grupos ou usuários. Entre 2.39 e 2.41 só mudou o
//! texto da ajuda; -h/--help/-v/-V/--version (sozinhos) passam pro C.

use crate::comum::{eprint_bytes, errno, fim, short_name, warn, warnx, Out};

const IDTYPE: [&str; 3] = ["process ID", "process group ID", "user ID"];

fn espaco(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

/// (int) strtol(s, &end, 10): devolve o valor truncado em int e se sobrou algo depois do número
fn strtol_int(s: &[u8]) -> (i32, bool) {
    let mut i = 0;
    while i < s.len() && espaco(s[i]) {
        i += 1;
    }
    let mut neg = false;
    if i < s.len() && (s[i] == b'+' || s[i] == b'-') {
        neg = s[i] == b'-';
        i += 1;
    }
    let ini = i;
    let mut v: i128 = 0;
    while i < s.len() && s[i].is_ascii_digit() {
        v = (v * 10 + (s[i] - b'0') as i128).min(1i128 << 70);
        i += 1;
    }
    if i == ini {
        // nada convertido: end = começo da string
        return (0, !s.is_empty());
    }
    let mut x = if neg { -v } else { v };
    // estouro: strtol satura em LONG_MAX/LONG_MIN
    x = x.clamp(i64::MIN as i128, i64::MAX as i128);
    ((x as i64) as i32, i < s.len())
}

fn getprio(prog: &[u8], which: i32, who: i32) -> Result<i32, ()> {
    unsafe { *libc::__errno_location() = 0 };
    let p = unsafe { libc::getpriority(which as libc::__priority_which_t, who as libc::id_t) };
    if p == -1 && errno() != 0 {
        let e = errno();
        warn(prog, format!("failed to get priority for {} ({})", who, IDTYPE[which as usize]).as_bytes(), e);
        return Err(());
    }
    Ok(p)
}

fn donice(out: &mut Out, prog: &[u8], which: i32, who: i32, prio: i32, relativo: bool) -> i32 {
    let Ok(velha) = getprio(prog, which, who) else { return 1 };
    let nova = if relativo { velha.wrapping_add(prio) } else { prio };
    if unsafe { libc::setpriority(which as libc::__priority_which_t, who as libc::id_t, nova) } < 0 {
        let e = errno();
        warn(prog, format!("failed to set priority for {} ({})", who, IDTYPE[which as usize]).as_bytes(), e);
        return 1;
    }
    let Ok(nova) = getprio(prog, which, who) else { return 1 };
    out.put(format!("{} ({}) old priority {}, new priority {}\n", who, IDTYPE[which as usize], velha, nova).as_bytes());
    0
}

pub fn main(argv: Vec<Vec<u8>>) -> i32 {
    let prog = short_name(&argv[0]);
    let mut out = Out::new();
    let mut a: &[Vec<u8>] = &argv[1..];
    if a.len() == 1 {
        let x = a[0].as_slice();
        if matches!(x, b"-h" | b"--help" | b"-v" | b"-V" | b"--version") {
            crate::comum::repassa_c("renice", &argv);
        }
    }
    let mut relativo = false;
    if let Some(x) = a.first() {
        match x.as_slice() {
            b"-n" => {
                relativo = std::env::var_os("POSIXLY_CORRECT").is_some();
                a = &a[1..];
            }
            b"--relative" => {
                relativo = true;
                a = &a[1..];
            }
            b"--priority" => {
                relativo = false;
                a = &a[1..];
            }
            _ => {}
        }
    }
    let tryhelp = |out: &mut Out| -> ! {
        let mut m = b"Try '".to_vec();
        m.extend_from_slice(&prog);
        m.extend_from_slice(b" --help' for more information.\n");
        eprint_bytes(&m);
        fim(out, &prog, 1, 1);
    };
    if a.len() < 2 {
        warnx(&prog, b"not enough arguments");
        tryhelp(&mut out);
    }
    let (prio, sobra) = strtol_int(&a[0]);
    if sobra {
        let mut m = b"invalid priority '".to_vec();
        m.extend_from_slice(&a[0]);
        m.push(b'\'');
        warnx(&prog, &m);
        tryhelp(&mut out);
    }
    let mut which = libc::PRIO_PROCESS as i32;
    let mut errs = 0;
    // *endptr do último strtol do C (a prioridade passou, então começa "sem sobra")
    let mut ultima_sobra = false;
    for x in &a[1..] {
        match x.as_slice() {
            b"-g" | b"--pgrp" => {
                which = libc::PRIO_PGRP as i32;
                continue;
            }
            b"-u" | b"--user" => {
                which = libc::PRIO_USER as i32;
                continue;
            }
            b"-p" | b"--pid" => {
                which = libc::PRIO_PROCESS as i32;
                continue;
            }
            _ => {}
        }
        let who;
        if which == libc::PRIO_USER as i32 {
            let mut z = x.clone();
            z.push(0);
            let pw = unsafe { libc::getpwnam(z.as_ptr() as *const libc::c_char) };
            let (w, sobra) = if !pw.is_null() {
                // o C usa o endptr da última conversão (aqui: nenhuma ou a de antes)
                (unsafe { (*pw).pw_uid } as i32, ultima_sobra)
            } else {
                let r = strtol_int(x);
                ultima_sobra = r.1;
                r
            };
            if w < 0 || sobra {
                let mut m = b"unknown user ".to_vec();
                m.extend_from_slice(x);
                warnx(&prog, &m);
                errs = 1;
                continue;
            }
            who = w;
        } else {
            let (w, sobra) = strtol_int(x);
            ultima_sobra = sobra;
            if w < 0 || sobra {
                let mut m = format!("bad {} value: ", IDTYPE[which as usize]).into_bytes();
                m.extend_from_slice(x);
                warnx(&prog, &m);
                errs = 1;
                continue;
            }
            who = w;
        }
        errs |= donice(&mut out, &prog, which, who, prio, relativo);
    }
    fim(&mut out, &prog, if errs != 0 { 1 } else { 0 }, 1)
}
