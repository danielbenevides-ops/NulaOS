//! nula-free: só o free do nula-procps num binário pequeno. Com o binário de tudo (~350 KB) o
//! código inteiro fica residente e o free gastava mais RAM que o do C; sozinho fica menor que o C.
//! Mesmo código-fonte do nula-procps (src/free.rs e o que ele usa).

#![no_main]
#![allow(dead_code)]

#[path = "../macros.rs"]
#[macro_use]
mod macros;
include!("../raiz.rs");

#[path = "../cio.rs"]
mod cio;
#[path = "../getopt.rs"]
mod getopt;
#[path = "../proc.rs"]
mod proc;
#[path = "../uptime.rs"]
mod uptime;
#[path = "../free.rs"]
mod free;

fn ferramenta(_base: &str, args: Vec<Vec<u8>>) -> i32 {
    free::main(args)
}
