//! nula-procps: pgrep, free, uptime, vmstat, pwdx e ps num binário só (escolhido pelo nome com que é chamado).

#![no_main]

mod free;
mod getopt;
mod pgrep;
mod ps;
mod pwdx;
mod proc;
mod uptime;
mod vmstat;

use std::io::Write;
use std::os::unix::ffi::OsStringExt;

/// close_stdout do procps: erro de escrita (menos EPIPE) vira "write error" e saída 1.
pub fn close_stdout() {
    let r = std::io::stdout().flush();
    if let Err(e) = r {
        if e.raw_os_error() != Some(libc::EPIPE) {
            let a0 = std::env::args_os().next().map(|a| a.to_string_lossy().into_owned()).unwrap_or_default();
            eprintln!("{}: write error: {}", a0, e);
            unsafe { libc::_exit(1) };
        }
    }
}

/// Entrada sem o início padrão do Rust: o runtime do Rust reabre /dev/null em cima de um stdout
/// fechado (`ps >&-`), e aí não dá pra avisar "write error" como o C. O SIGPIPE continua ignorado,
/// como no início padrão do Rust.
#[no_mangle]
pub extern "C" fn main(_argc: libc::c_int, _argv: *const *const libc::c_char) -> libc::c_int {
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_IGN) };
    real_main();
    0
}

fn real_main() {
    let args: Vec<Vec<u8>> = std::env::args_os().map(|a| a.into_vec()).collect();
    let a0 = String::from_utf8_lossy(&args[0]).into_owned();
    let base = a0.rsplit('/').next().unwrap_or(&a0).to_string();
    let rc = if base.contains("pkill") || base.contains("pidwait") {
        eprintln!("{}: não incluído no nula-procps (use o do procps-ng)", base);
        1
    } else if base == "ps" {
        ps::main(args)
    } else if base.contains("free") {
        free::main(args)
    } else if base.contains("vmstat") {
        vmstat::main(args)
    } else if base.contains("pwdx") {
        pwdx::main(args)
    } else if base.contains("uptime") {
        uptime::main(args)
    } else {
        pgrep::main(args)
    };
    std::process::exit(rc);
}
