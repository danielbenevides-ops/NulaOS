//! nula-procps: pgrep, pkill, pidwait, pidof, pmap, ps, vmstat, free, uptime, sysctl, pwdx e w num binário só (pelo nome com que é chamado), seguindo o procps-ng 4.0.6.

#![no_main]

#[macro_use]
mod macros;
include!("raiz.rs");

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

/// Escolhe a ferramenta pelo nome com que o binário foi chamado.
fn ferramenta(base: &str, args: Vec<Vec<u8>>) -> i32 {
    // pkill e pidwait caem no pgrep::main (o modo sai do nome exato, como no C)
    if base.contains("pidof") {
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
    }
}
