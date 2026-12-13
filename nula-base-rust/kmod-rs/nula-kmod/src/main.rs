//! nula-kmod: lsmod, modinfo, depmod e modprobe (só os modos que não carregam nada) em Rust.
//! Tudo o que carrega ou descarrega módulo (insmod, rmmod, modprobe de verdade) e as opções
//! que não foram portadas são repassados ao kmod em C, com os mesmos argumentos.

// Entrada sem o início padrão do Rust (#![no_main]): ele custa ~0,4 MB de pico de memória e
// mexe em sinais (SIGPIPE ignorado, pilha alternativa pro SIGSEGV). O kmod em C não mexe em nada
// disso, então assim o comportamento fica igual e o pico de memória cai.
#![no_main]

// O desenrolador (unwinder) da libgcc entra estático (libgcc_eh.a) em vez da libgcc_s.so: com
// panic=abort ele quase não é usado, e assim uma biblioteca a menos é carregada em cada execução.
#[link(name = "gcc_eh", kind = "static", modifiers = "-bundle")]
extern "C" {}

#[macro_use]
mod base;
mod builtin;
mod config;
mod ctx;
mod depmod;
#[allow(dead_code)]
mod dl;
mod elf;
mod file;
mod getopt;
mod index;
mod lsmod;
mod modinfo;
mod modprobe;
mod sig;


/// kmod em C, para onde vai tudo o que não é feito aqui. Só os testes mudam isso, na hora de
/// compilar (NULA_KMOD_C=/caminho/do/kmod cargo build), pra comparar com outra versão do C.
pub const KMOD_C: &str = match option_env!("NULA_KMOD_C") {
    Some(c) => c,
    None => "/usr/bin/kmod",
};

/// Troca este processo pelo kmod em C, mantendo argv[0] (o C escolhe a ferramenta pelo nome).
pub fn passthrough<A: AsRef<[u8]>>(args: &[A]) -> ! {
    base::flush();
    let prog = std::ffi::CString::new(KMOD_C).unwrap();
    let cargs: Vec<std::ffi::CString> = args.iter().map(|a| std::ffi::CString::new(base::cstr(a.as_ref())).unwrap()).collect();
    let mut ptrs: Vec<*const libc::c_char> = cargs.iter().map(|c| c.as_ptr()).collect();
    ptrs.push(std::ptr::null());
    unsafe { libc::execv(prog.as_ptr(), ptrs.as_ptr()) };
    let e = base::errno();
    base::err(&fmtb!(base::basename(args[0].as_ref()), ": nao consegui executar ", KMOD_C, ": ", base::strerror(e), "\n"));
    base::exit(127);
}

#[no_mangle]
pub extern "C" fn main(argc: libc::c_int, argv: *const *const libc::c_char) -> libc::c_int {
    real_main(argc, argv);
    0
}

fn real_main(argc: libc::c_int, argv: *const *const libc::c_char) {
    // argv do próprio processo, sem copiar (o C também não copia)
    let args: Vec<&'static [u8]> = (0..argc.max(0) as usize)
        .map(|i| unsafe { std::ffi::CStr::from_ptr(*argv.add(i)) }.to_bytes())
        .collect();
    if args.is_empty() {
        base::exit(1);
    }
    let name = base::basename(args[0].as_ref()).to_vec();
    base::set_prog(&name);
    // KMOD_LOG muda o nível de log da libkmod e mostra mensagens de depuração com ponteiros:
    // fica com o C.
    if std::env::var_os("KMOD_LOG").is_some() {
        passthrough(&args);
    }
    let code = match name.as_slice() {
        b"lsmod" => lsmod::main(&args),
        b"modinfo" => modinfo::main(&args),
        b"depmod" => depmod::main(&args),
        b"modprobe" => modprobe::main(&args),
        _ => passthrough(&args),
    };
    base::exit(code);
}
