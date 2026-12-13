//! nula-procps: pgrep, pkill, pidwait, pidof, pmap, ps, vmstat, free, uptime, sysctl, pwdx e w num binário só (pelo nome com que é chamado), seguindo o procps-ng 4.0.6.

#![no_main]

mod cio;
mod free;
mod getopt;
mod pgrep;
mod pidof;
mod pmap;
mod ps;
mod pwdx;
mod sysctl;
mod proc;
mod uptime;
mod vmstat;
mod w;

// O desenrolador (unwinder) da libgcc entra estático (libgcc_eh.a) em vez da libgcc_s.so: com
// panic=abort ele quase não é usado, e carregar a libgcc_s custava ~0,1 ms em cada execução
// (o mesmo que o sysctl inteiro do C leva pra rodar). Com isso a libgcc_s some do `ldd`.
#[link(name = "gcc_eh", kind = "static", modifiers = "-bundle")]
extern "C" {}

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
    // pkill e pidwait caem no pgrep::main (o modo sai do nome exato, como no C)
    let rc = if base.contains("pidof") {
        pidof::main(args)
    } else if base.contains("pmap") {
        pmap::main(args)
    } else if base.contains("sysctl") {
        sysctl::main(args)
    } else if base == "ps" {
        ps::main(args)
    } else if base.contains("free") {
        free::main(args)
    } else if base.contains("vmstat") {
        vmstat::main(args)
    } else if base.contains("pwdx") {
        pwdx::main(args)
    } else if base == "w" {
        w::main(args)
    } else if base.contains("uptime") {
        uptime::main(args)
    } else {
        pgrep::main(args)
    };
    std::process::exit(rc);
}
