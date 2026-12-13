//! nula-pwdx: só o pwdx do nula-procps num binário pequeno. Com o binário de tudo (~350 KB) o
//! código inteiro fica residente e o pwdx gastava mais RAM que o do C; sozinho fica menor que o C.
//! Mesmo código-fonte do nula-procps (src/pwdx.rs e o que ele usa).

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
#[path = "../pwdx.rs"]
mod pwdx;

fn ferramenta(_base: &str, args: Vec<Vec<u8>>) -> i32 {
    pwdx::main(args)
}
