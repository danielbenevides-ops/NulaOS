//! chrt(1) do util-linux (schedutils/chrt.c). Licença GPL-2.0-only ("version 2 of the
//! License", sem "or later"), igual ao original.
//!
//! Mostra ou muda a política de escalonamento (SCHED_*) e a prioridade de um processo.
//! Segue o 2.41 (o do Void). Com NULA_UL_COMPAT=2.39 faz como o 2.39:
//!   - 2.41 mostra "runtime parameter" (a fatia do EEVDF) em SCHED_OTHER/BATCH; o 2.39 não;
//!   - 2.41 aceita --sched-runtime em OTHER/BATCH (usa sched_setattr); o 2.39 só em DEADLINE,
//!     com outra mensagem de erro;
//!   - 2.41 pula um "--" logo antes do comando.
//! -h e -V passam pro C.

use crate::comum::{eprint_bytes, errno, fim, short_name, warnx, Out};
use crate::gnu_getopt::{Getopt, LongOpt, NO, REQ};
use crate::numeros::{str2num_or_err, str2unum_or_err};
use crate::setsid::{err_msg, exec_ou_morre};

const OTHER: i32 = 0;
const FIFO: i32 = 1;
const RR: i32 = 2;
const BATCH: i32 = 3;
const IDLE: i32 = 5;
const DEADLINE: i32 = 6;
const RESET_ON_FORK: i32 = 0x40000000;
const FLAG_RESET_ON_FORK: u64 = 1;

#[repr(C)]
#[derive(Default)]
struct SchedAttr {
    size: u32,
    policy: u32,
    flags: u64,
    nice: i32,
    priority: u32,
    runtime: u64,
    deadline: u64,
    period: u64,
    util_min: u32,
    util_max: u32,
}

struct Ctl {
    pid: i32,
    policy: i32,
    priority: i32,
    runtime: u64,
    deadline: u64,
    period: u64,
    todas: bool,
    reset: bool,
    alterado: bool,
    verboso: bool,
    c239: bool,
}

fn nome_politica(p: i32) -> &'static str {
    match p & !RESET_ON_FORK {
        OTHER => "SCHED_OTHER",
        FIFO => "SCHED_FIFO",
        IDLE => "SCHED_IDLE",
        RR => "SCHED_RR",
        BATCH => "SCHED_BATCH",
        DEADLINE => "SCHED_DEADLINE",
        _ => "unknown",
    }
}

fn fatia_propria(p: i32) -> bool {
    p == BATCH || p == OTHER
}

fn aceita_runtime(p: i32) -> bool {
    p == DEADLINE || fatia_propria(p)
}

fn morre_err(out: &mut Out, prog: &[u8], msg: &str, e: i32) -> ! {
    err_msg(prog, msg.as_bytes(), e);
    fim(out, prog, 1, 1);
}

fn mostra_pid(out: &mut Out, prog: &[u8], ctl: &Ctl, pid0: i32) {
    let pid = if pid0 == 0 { unsafe { libc::getpid() } } else { pid0 };
    let mut sa = SchedAttr::default();
    let (policy, prio, reset, runtime, deadline, period);
    let r = unsafe { libc::syscall(libc::SYS_sched_getattr, pid, &mut sa as *mut SchedAttr, 56u32, 0u32) };
    if r != 0 && errno() != libc::ENOSYS {
        morre_err(out, prog, &format!("failed to get pid {}'s policy", pid), errno());
    }
    if r == 0 {
        policy = sa.policy as i32;
        prio = sa.priority as i32;
        reset = sa.flags & FLAG_RESET_ON_FORK != 0;
        runtime = sa.runtime;
        deadline = sa.deadline;
        period = sa.period;
    } else {
        let p = unsafe { libc::sched_getscheduler(pid) };
        if p == -1 {
            morre_err(out, prog, &format!("failed to get pid {}'s policy", pid), errno());
        }
        let mut sp = libc::sched_param { sched_priority: 0 };
        if unsafe { libc::sched_getparam(pid, &mut sp) } != 0 {
            morre_err(out, prog, &format!("failed to get pid {}'s attributes", pid), errno());
        }
        policy = p;
        prio = sp.sched_priority;
        reset = p & RESET_ON_FORK != 0;
        runtime = 0;
        deadline = 0;
        period = 0;
    }
    let q = if ctl.alterado { "new" } else { "current" };
    let mut s = format!("pid {}'s {} scheduling policy: {}", pid, q, nome_politica(policy));
    if reset {
        s.push_str("|SCHED_RESET_ON_FORK");
    }
    s.push('\n');
    s.push_str(&format!("pid {}'s {} scheduling priority: {}\n", pid, q, prio));
    if !ctl.c239 && runtime != 0 && fatia_propria(policy) {
        s.push_str(&format!("pid {}'s {} runtime parameter: {}\n", pid, q, runtime));
    }
    if policy == DEADLINE {
        s.push_str(&format!(
            "pid {}'s {} runtime/deadline/period parameters: {}/{}/{}\n",
            pid, q, runtime, deadline, period
        ));
    }
    out.put(s.as_bytes());
}

/// tids de /proc/PID/task, na ordem do readdir; None se o diretório do processo não abre
fn tarefas(pid: i32) -> Option<Vec<i32>> {
    let base = format!("/proc/{}", pid as isize as usize);
    // ul_new_procfs_path: abre /proc/PID (se falhar, o C não tem "pc")
    if std::fs::metadata(&base).is_err() {
        return None;
    }
    let mut v = Vec::new();
    if let Ok(rd) = std::fs::read_dir(format!("{}/task", base)) {
        use std::os::unix::ffi::OsStrExt;
        for d in rd.flatten() {
            let n = d.file_name();
            let b = n.as_bytes();
            if !b.is_empty() && b.iter().all(|c| c.is_ascii_digit()) {
                if let Ok(t) = std::str::from_utf8(b).unwrap().parse::<i32>() {
                    v.push(t);
                }
            }
        }
    }
    Some(v)
}

fn mostra(out: &mut Out, prog: &[u8], ctl: &Ctl) {
    if ctl.todas {
        if let Some(ts) = tarefas(ctl.pid) {
            for t in ts {
                mostra_pid(out, prog, ctl, t);
            }
        }
    } else {
        mostra_pid(out, prog, ctl, ctl.pid);
    }
}

fn set_um(ctl: &Ctl, pid: i32) -> i64 {
    let usa_attr = if ctl.c239 { ctl.policy == DEADLINE } else { aceita_runtime(ctl.policy) };
    if !usa_attr {
        let sp = libc::sched_param { sched_priority: ctl.priority };
        let mut pol = ctl.policy;
        if ctl.reset {
            pol |= RESET_ON_FORK;
        }
        return unsafe { libc::syscall(libc::SYS_sched_setscheduler, pid, pol, &sp as *const libc::sched_param) };
    }
    let mut sa = SchedAttr { size: 56, ..Default::default() };
    sa.nice = unsafe { libc::getpriority(libc::PRIO_PROCESS, pid as libc::id_t) };
    sa.policy = ctl.policy as u32;
    sa.priority = ctl.priority as u32;
    sa.runtime = ctl.runtime;
    sa.period = ctl.period;
    sa.deadline = ctl.deadline;
    if ctl.reset {
        sa.flags |= FLAG_RESET_ON_FORK;
    }
    unsafe { libc::syscall(libc::SYS_sched_setattr, pid, &sa as *const SchedAttr, 0u32) }
}

fn set_sched(out: &mut Out, prog: &[u8], ctl: &mut Ctl) {
    if ctl.todas {
        let Some(ts) = tarefas(ctl.pid) else {
            morre_err(out, prog, "cannot obtain the list of tasks", libc::ENOENT);
        };
        for t in ts {
            if set_um(ctl, t) == -1 {
                morre_err(out, prog, &format!("failed to set tid {}'s policy", t), errno());
            }
        }
    } else if set_um(ctl, ctl.pid) == -1 {
        morre_err(out, prog, &format!("failed to set pid {}'s policy", ctl.pid), errno());
    }
    ctl.alterado = true;
}

fn mostra_min_max(out: &mut Out) {
    for p in [OTHER, FIFO, RR, BATCH, IDLE, DEADLINE] {
        let max = unsafe { libc::sched_get_priority_max(p) };
        let min = unsafe { libc::sched_get_priority_min(p) };
        if max >= 0 && min >= 0 {
            out.put(format!("{} min/max priority\t: {}/{}\n", nome_politica(p), min, max).as_bytes());
        } else {
            out.put(format!("{} not supported?\n", nome_politica(p)).as_bytes());
        }
    }
}

pub fn main(mut argv: Vec<Vec<u8>>) -> i32 {
    let prog = short_name(&argv[0]);
    let orig = argv.clone();
    let mut out = Out::new();
    let c239 = crate::scols::compat239();
    let longopts = [
        LongOpt::new("all-tasks", NO, b'a' as i32),
        LongOpt::new("batch", NO, b'b' as i32),
        LongOpt::new("deadline", NO, b'd' as i32),
        LongOpt::new("fifo", NO, b'f' as i32),
        LongOpt::new("idle", NO, b'i' as i32),
        LongOpt::new("pid", NO, b'p' as i32),
        LongOpt::new("help", NO, b'h' as i32),
        LongOpt::new("max", NO, b'm' as i32),
        LongOpt::new("other", NO, b'o' as i32),
        LongOpt::new("rr", NO, b'r' as i32),
        LongOpt::new("sched-runtime", REQ, b'T' as i32),
        LongOpt::new("sched-period", REQ, b'P' as i32),
        LongOpt::new("sched-deadline", REQ, b'D' as i32),
        LongOpt::new("reset-on-fork", NO, b'R' as i32),
        LongOpt::new("verbose", NO, b'v' as i32),
        LongOpt::new("version", NO, b'V' as i32),
    ];
    let mut ctl = Ctl {
        pid: -1,
        policy: RR,
        priority: 0,
        runtime: 0,
        deadline: 0,
        period: 0,
        todas: false,
        reset: false,
        alterado: false,
        verboso: false,
        c239,
    };
    let mut g = Getopt::new();
    let mut li = 0;
    let tryhelp = |out: &mut Out| -> ! {
        let mut m = b"Try '".to_vec();
        m.extend_from_slice(&prog);
        m.extend_from_slice(b" --help' for more information.\n");
        eprint_bytes(&m);
        fim(out, &prog, 1, 1);
    };
    loop {
        let c = g.next(&mut argv, b"+abdD:fiphmoP:T:rRvV", Some(&longopts), &mut li, false);
        if c == -1 {
            break;
        }
        let arg = g.optarg.clone().unwrap_or_default();
        match c as u8 {
            b'a' => ctl.todas = true,
            b'b' => ctl.policy = BATCH,
            b'd' => ctl.policy = DEADLINE,
            b'f' => ctl.policy = FIFO,
            b'R' => ctl.reset = true,
            b'i' => ctl.policy = IDLE,
            b'm' => {
                mostra_min_max(&mut out);
                fim(&mut out, &prog, 0, 1);
            }
            b'o' => ctl.policy = OTHER,
            b'p' => {
                let ult = argv[argv.len() - 1].clone();
                ctl.pid = str2num_or_err(&mut out, &prog, &ult, 10, b"invalid PID argument", i32::MIN as i64, i32::MAX as i64)
                    as i32;
            }
            b'r' => ctl.policy = RR,
            b'v' => ctl.verboso = true,
            b'T' => ctl.runtime = str2unum_or_err(&mut out, &prog, &arg, 10, b"invalid runtime argument", 0),
            b'P' => ctl.period = str2unum_or_err(&mut out, &prog, &arg, 10, b"invalid period argument", 0),
            b'D' => ctl.deadline = str2unum_or_err(&mut out, &prog, &arg, 10, b"invalid deadline argument", 0),
            b'V' | b'h' => crate::comum::repassa_c("chrt", &orig),
            _ => tryhelp(&mut out),
        }
    }
    let n = argv.len() - g.optind;
    if (ctl.pid > -1 && n < 1) || (ctl.pid == -1 && n < 2) {
        warnx(&prog, b"bad usage");
        tryhelp(&mut out);
    }
    if ctl.pid > -1 && (ctl.verboso || n == 1) {
        mostra(&mut out, &prog, &ctl);
        if n == 1 {
            fim(&mut out, &prog, 0, 1);
        }
    }
    let parg: Vec<u8> = argv.get(g.optind).cloned().unwrap_or_else(|| b"(null)".to_vec());
    if g.optind >= argv.len() {
        // strtos32_or_err(NULL): EINVAL com "(null)"
        warnx(&prog, b"invalid priority argument: '(null)'");
        fim(&mut out, &prog, 1, 1);
    }
    ctl.priority =
        str2num_or_err(&mut out, &prog, &parg, 10, b"invalid priority argument", i32::MIN as i64, i32::MAX as i64) as i32;
    if c239 {
        if (ctl.runtime != 0 || ctl.deadline != 0 || ctl.period != 0) && ctl.policy != DEADLINE {
            warnx(&prog, b"--sched-{runtime,deadline,period} options are supported for SCHED_DEADLINE only");
            fim(&mut out, &prog, 1, 1);
        }
    } else {
        if ctl.runtime != 0 && !aceita_runtime(ctl.policy) {
            warnx(&prog, b"--sched-runtime option is supported for SCHED_OTHER, SCHED_BATCH and SCHED_DEADLINE");
            fim(&mut out, &prog, 1, 1);
        }
        if (ctl.deadline != 0 || ctl.period != 0) && ctl.policy != DEADLINE {
            warnx(&prog, b"--sched-{deadline,period} options are supported for SCHED_DEADLINE only");
            fim(&mut out, &prog, 1, 1);
        }
    }
    if ctl.policy == DEADLINE {
        if ctl.deadline == 0 {
            ctl.deadline = ctl.period;
        }
        if ctl.runtime == 0 {
            ctl.runtime = ctl.deadline;
        }
    }
    if ctl.pid == -1 {
        ctl.pid = 0;
    }
    let (min, max) = unsafe { (libc::sched_get_priority_min(ctl.policy), libc::sched_get_priority_max(ctl.policy)) };
    if ctl.priority < min || max < ctl.priority {
        warnx(
            &prog,
            format!("unsupported priority value for the policy: {}: see --max for valid range", ctl.priority).as_bytes(),
        );
        fim(&mut out, &prog, 1, 1);
    }
    set_sched(&mut out, &prog, &mut ctl);
    if ctl.verboso {
        mostra(&mut out, &prog, &ctl);
    }
    if ctl.pid == 0 {
        let mut ini = g.optind + 1;
        if !c239 && argv.get(ini).map(|a| a.as_slice()) == Some(b"--") {
            ini += 1;
        }
        if ini >= argv.len() {
            // o C chama execvp(NULL) e cai; deixa o C fazer o mesmo
            crate::comum::repassa_c("chrt", &orig);
        }
        // o que o -v escreveu fica no buffer e some no exec, como no C (se não for terminal)
        exec_ou_morre(&mut out, &prog, &argv[ini..]);
    }
    fim(&mut out, &prog, 0, 1)
}
