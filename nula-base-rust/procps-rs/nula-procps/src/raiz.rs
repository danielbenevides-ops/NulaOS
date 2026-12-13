// Raiz comum do nula-procps (incluída com include! pelo main.rs e pelos binários pequenos de
// src/so/): libgcc_eh estática e a entrada `main` sem o início padrão do Rust. As macros de
// saída ficam em macros.rs (macro_rules vinda de include! não pode tapar a da std).
// Quem inclui define `fn ferramenta(base: &str, args: Vec<Vec<u8>>) -> i32`.

// O desenrolador (unwinder) da libgcc entra estático (libgcc_eh.a) em vez da libgcc_s.so: com
// panic=abort ele quase não é usado, e carregar a libgcc_s custava ~0,1 ms em cada execução
// (o mesmo que o sysctl inteiro do C leva pra rodar). Com isso a libgcc_s some do `ldd`.
#[link(name = "gcc_eh", kind = "static", modifiers = "-bundle")]
extern "C" {}

use std::os::unix::ffi::OsStringExt;

/// Entrada sem o início padrão do Rust: o runtime do Rust reabre /dev/null em cima de um stdout
/// fechado (`ps >&-`), e aí não dá pra avisar "write error" como o C. O SIGPIPE continua ignorado,
/// como no início padrão do Rust.
#[no_mangle]
pub extern "C" fn main(_argc: libc::c_int, _argv: *const *const libc::c_char) -> libc::c_int {
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_IGN) };
    let args: Vec<Vec<u8>> = std::env::args_os().map(|a| a.into_vec()).collect();
    let a0 = String::from_utf8_lossy(&args[0]).into_owned();
    let base = a0.rsplit('/').next().unwrap_or(&a0).to_string();
    let rc = ferramenta(&base, args);
    std::process::exit(rc);
}

