//! nula-e2fs: ferramentas pequenas e seguras do e2fsprogs num binário só, escolhidas pelo nome
//! com que ele é chamado (lsattr, chattr, filefrag). Também dá pra chamar
//! `nula-e2fs FERRAMENTA args...`. O que não é feito aqui (-V, tradução) vai pro C.

#![no_main]

mod comum;
mod e2label;
mod e2p;
mod gnu_getopt;
mod chattr;
mod filefrag;
mod lsattr;

use std::os::unix::ffi::OsStringExt;

const FERRAMENTAS: &[&str] = &["lsattr", "chattr", "filefrag", "e2label"];

/// Entrada sem o início padrão do Rust: o SIGPIPE fica como o C deixa (herdado) e um stdout
/// fechado continua fechado (o runtime do Rust abriria /dev/null no lugar).
#[no_mangle]
pub extern "C" fn main(_argc: libc::c_int, _argv: *const *const libc::c_char) -> libc::c_int {
    let mut args: Vec<Vec<u8>> = std::env::args_os().map(|a| a.into_vec()).collect();
    if args.is_empty() {
        args.push(b"nula-e2fs".to_vec());
    }
    let mut base = comum::short_name(&args[0]).to_vec();
    if base == b"nula-e2fs" && args.len() > 1 {
        args.remove(0);
        base = comum::short_name(&args[0]).to_vec();
    }
    let nome = String::from_utf8_lossy(&base).into_owned();
    if !FERRAMENTAS.contains(&nome.as_str()) {
        comum::eprint_bytes(format!("nula-e2fs: ferramentas: {}\n", FERRAMENTAS.join(" ")).as_bytes());
        unsafe { libc::_exit(1) };
    }
    if comum::traduziria() || (nome != "e2label" && comum::tem_opcao(&args, b'V')) {
        comum::repassa_c(&nome, &args);
    }
    let rc = match nome.as_str() {
        "lsattr" => lsattr::main(args),
        "chattr" => chattr::main(args),
        "filefrag" => filefrag::main(args),
        "e2label" => e2label::main(args),
        _ => 1,
    };
    unsafe { libc::_exit(rc) }
}
