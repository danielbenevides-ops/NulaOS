//! ionice(1) do util-linux (schedutils/ionice.c). Licença GPL-2.0-only ("GNU General Public
//! License version 2"), igual ao original.
//!
//! Mostra ou muda a classe e a prioridade de E/S de processos, ou roda um comando com elas.
//! Entre 2.39 e 2.41: o nome da classe passou a ser comparado com c_strcasecmp (só ASCII), que
//! nos locales C e C.UTF-8 é o mesmo que o strcasecmp; aqui comparamos só no ASCII, como o 2.41.
//! -h e -V passam pro C.

use crate::comum::{eprint_bytes, errno, fim, short_name, warnx, Out};
use crate::gnu_getopt::{Getopt, LongOpt, NO, REQ};
use crate::numeros::str2num_or_err;
use crate::setsid::{err_msg, exec_ou_morre};

const CLASSES: [&[u8]; 4] = [b"none", b"realtime", b"best-effort", b"idle"];
const WHO_PROCESS: i32 = 1;
const WHO_PGRP: i32 = 2;
const WHO_USER: i32 = 3;

fn s32(out: &mut Out, prog: &[u8], s: &[u8], msg: &[u8]) -> i32 {
    str2num_or_err(out, prog, s, 10, msg, i32::MIN as i64, i32::MAX as i64) as i32
}

fn ioprio_print(out: &mut Out, prog: &[u8], pid: i32, who: i32) {
    let r = unsafe { libc::syscall(libc::SYS_ioprio_get, who, pid) } as i32;
    if r == -1 {
        err_msg(prog, b"ioprio_get failed", errno());
        fim(out, prog, 1, 1);
    }
    let classe = r >> 13;
    let nome: &[u8] = if (0..4).contains(&classe) { CLASSES[classe as usize] } else { b"unknown" };
    if classe != 3 {
        let dado = (r as i64 as u64) & ((1u64 << 13) - 1);
        out.put(nome);
        out.put(format!(": prio {}\n", dado).as_bytes());
    } else {
        out.put(nome);
        out.put(b"\n");
    }
}

fn ioprio_setid(out: &mut Out, prog: &[u8], which: i32, classe: i32, dado: i32, who: i32, tolerante: bool) {
    let v = ((classe as u32) << 13) as i32 | dado;
    let r = unsafe { libc::syscall(libc::SYS_ioprio_set, who, which, v) };
    if r == -1 && !tolerante {
        err_msg(prog, b"ioprio_set failed", errno());
        fim(out, prog, 1, 1);
    }
}

pub fn main(mut argv: Vec<Vec<u8>>) -> i32 {
    let prog = short_name(&argv[0]);
    let orig = argv.clone();
    let mut out = Out::new();
    let longopts = [
        LongOpt::new("classdata", REQ, b'n' as i32),
        LongOpt::new("class", REQ, b'c' as i32),
        LongOpt::new("help", NO, b'h' as i32),
        LongOpt::new("ignore", NO, b't' as i32),
        LongOpt::new("pid", REQ, b'p' as i32),
        LongOpt::new("pgid", REQ, b'P' as i32),
        LongOpt::new("uid", REQ, b'u' as i32),
        LongOpt::new("version", NO, b'V' as i32),
    ];
    let mut g = Getopt::new();
    let mut li = 0;
    let (mut dado, mut set, mut classe) = (4i32, 0, 2i32);
    let (mut which, mut who) = (0i32, 0i32);
    let mut tolerante = false;
    let mut msg_invalido: &[u8] = b"";
    let tryhelp = |out: &mut Out| -> ! {
        let mut m = b"Try '".to_vec();
        m.extend_from_slice(&prog);
        m.extend_from_slice(b" --help' for more information.\n");
        eprint_bytes(&m);
        fim(out, &prog, 1, 1);
    };
    let um_so = |out: &mut Out, who: i32| {
        if who != 0 {
            warnx(&prog, b"can handle only one of pid, pgid or uid at once");
            fim(out, &prog, 1, 1);
        }
    };
    loop {
        let c = g.next(&mut argv, b"+n:c:p:P:u:tVh", Some(&longopts), &mut li, false);
        if c == -1 {
            break;
        }
        let arg = g.optarg.clone().unwrap_or_default();
        match c as u8 {
            b'n' => {
                dado = s32(&mut out, &prog, &arg, b"invalid class data argument");
                set |= 1;
            }
            b'c' => {
                if arg.first().is_some_and(|c| c.is_ascii_digit()) {
                    classe = s32(&mut out, &prog, &arg, b"invalid class argument");
                } else {
                    match CLASSES.iter().position(|n| n.eq_ignore_ascii_case(&arg)) {
                        Some(i) => classe = i as i32,
                        None => {
                            let mut m = b"unknown scheduling class: '".to_vec();
                            m.extend_from_slice(&arg);
                            m.push(b'\'');
                            warnx(&prog, &m);
                            fim(&mut out, &prog, 1, 1);
                        }
                    }
                }
                set |= 2;
            }
            b'p' | b'P' | b'u' => {
                um_so(&mut out, who);
                let (m, w): (&[u8], i32) = match c as u8 {
                    b'p' => (b"invalid PID argument", WHO_PROCESS),
                    b'P' => (b"invalid PGID argument", WHO_PGRP),
                    _ => (b"invalid UID argument", WHO_USER),
                };
                msg_invalido = m;
                which = s32(&mut out, &prog, &arg, m);
                who = w;
            }
            b't' => tolerante = true,
            b'V' | b'h' => crate::comum::repassa_c("ionice", &orig),
            _ => tryhelp(&mut out),
        }
    }
    match classe {
        0 => {
            if set & 1 != 0 && !tolerante {
                warnx(&prog, b"ignoring given class data for none class");
            }
            dado = 0;
        }
        1 | 2 => {}
        3 => {
            if set & 1 != 0 && !tolerante {
                warnx(&prog, b"ignoring given class data for idle class");
            }
            dado = 7;
        }
        _ => {
            if !tolerante {
                warnx(&prog, format!("unknown prio class {}", classe).as_bytes());
            }
        }
    }
    let mut oi = g.optind;
    if set == 0 && which == 0 && oi == argv.len() {
        ioprio_print(&mut out, &prog, 0, WHO_PROCESS);
    } else if set == 0 && who != 0 {
        ioprio_print(&mut out, &prog, which, who);
        while oi < argv.len() {
            which = s32(&mut out, &prog, &argv[oi], msg_invalido);
            ioprio_print(&mut out, &prog, which, who);
            oi += 1;
        }
    } else if set != 0 && who != 0 {
        ioprio_setid(&mut out, &prog, which, classe, dado, who, tolerante);
        while oi < argv.len() {
            which = s32(&mut out, &prog, &argv[oi], msg_invalido);
            ioprio_setid(&mut out, &prog, which, classe, dado, who, tolerante);
            oi += 1;
        }
    } else if oi < argv.len() {
        ioprio_setid(&mut out, &prog, 0, classe, dado, WHO_PROCESS, tolerante);
        out.flush();
        exec_ou_morre(&mut out, &prog, &argv[oi..]);
    } else {
        warnx(&prog, b"bad usage");
        tryhelp(&mut out);
    }
    fim(&mut out, &prog, 0, 1)
}
