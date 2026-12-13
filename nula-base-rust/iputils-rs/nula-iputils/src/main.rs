//! nula-iputils: tracepath, arping e clockdiff do iputils 20250605 em Rust, num binário só.
//! A ferramenta sai do nome com que o binário é chamado (link simbólico) ou do primeiro
//! argumento (`nula-iputils tracepath -n 127.0.0.1`).
//!
//! O main é o do C (#![no_main]): a std não mexe nos fds 0/1/2 nem no SIGPIPE, e a saída passa
//! pelo stdio da glibc (ver c.rs), então erros de escrita e fds fechados saem iguais ao C.

#![no_main]

mod arping;
mod c;
mod clockdiff;
mod tracepath;

use libc::{c_char, c_int};
use std::ffi::CStr;

fn ferramenta(nome: &[u8]) -> Option<fn(c_int, *mut *mut c_char) -> c_int> {
    let base = match nome.iter().rposition(|&b| b == b'/') {
        Some(i) => &nome[i + 1..],
        None => nome,
    };
    if base.starts_with(b"tracepath") {
        Some(tracepath::main)
    } else if base == b"arping" {
        Some(arping::main)
    } else if base == b"clockdiff" {
        Some(clockdiff::main)
    } else {
        None
    }
}

#[no_mangle]
pub extern "C" fn main(argc: c_int, argv: *mut *mut c_char) -> c_int {
    if argc < 1 || argv.is_null() || unsafe { (*argv).is_null() } {
        return 1;
    }
    let a0 = unsafe { CStr::from_ptr(*argv) }.to_bytes();
    if let Some(f) = ferramenta(a0) {
        return f(argc, argv);
    }
    if argc >= 2 {
        let a1p = unsafe { *argv.add(1) };
        let a1 = unsafe { CStr::from_ptr(a1p) }.to_bytes();
        if !a1.contains(&b'/') {
            if let Some(f) = ferramenta(a1) {
                // como se tivesse sido chamado pelo nome da ferramenta
                unsafe {
                    c::program_invocation_name = a1p;
                    c::program_invocation_short_name = a1p;
                }
                return f(argc - 1, unsafe { argv.add(1) });
            }
        }
    }
    eprintf!(cs!("uso: nula-iputils {tracepath|arping|clockdiff} [opções]\n"));
    1
}
