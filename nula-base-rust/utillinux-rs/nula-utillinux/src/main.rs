//! nula-utillinux: ferramentas do util-linux num binário só, escolhidas pelo nome com que ele é
//! chamado (getopt, ...). Também dá pra chamar `nula-utillinux FERRAMENTA args...`.

#![no_main]

mod cal;
mod chrt;
mod column;
mod comum;
mod findmnt;
mod hexdump;
mod flock;
mod look;
mod mcookie;
mod md5;
mod ionice;
mod kill;
mod numeros;
mod rename;
mod renice;
mod taskset;
mod uuidgen;
mod uuidparse;
mod libmount;
mod logger;
mod lsmem;
mod scols;
mod getopt_cmd;
mod gnu_getopt;
mod largura;
mod namei;
mod rev;
mod setsid;
mod whereis;
mod wide;

use std::os::unix::ffi::OsStringExt;

/// Entrada sem o início padrão do Rust: assim o SIGPIPE fica como o C deixa (herdado) e um
/// stdout fechado continua fechado (o runtime do Rust abriria /dev/null no lugar).
#[no_mangle]
pub extern "C" fn main(_argc: libc::c_int, _argv: *const *const libc::c_char) -> libc::c_int {
    let mut args: Vec<Vec<u8>> = std::env::args_os().map(|a| a.into_vec()).collect();
    if args.is_empty() {
        args.push(b"nula-utillinux".to_vec());
    }
    let mut base = comum::short_name(&args[0]);
    if base == b"nula-utillinux" && args.len() > 1 {
        args.remove(0);
        base = comum::short_name(&args[0]);
    }
    let rc = match base.as_slice() {
        b"getopt" => {
            if comum::traduziria() {
                comum::repassa_c("getopt", &args);
            }
            getopt_cmd::main(args)
        }
        b"rev" => {
            if comum::traduziria() {
                comum::repassa_c("rev", &args);
            }
            rev::main(args)
        }
        b"namei" => {
            if comum::traduziria() {
                comum::repassa_c("namei", &args);
            }
            namei::main(args)
        }
        b"whereis" => {
            if comum::traduziria() {
                comum::repassa_c("whereis", &args);
            }
            whereis::main(args)
        }
        b"findmnt" => {
            if comum::traduziria() {
                comum::repassa_c("findmnt", &args);
            }
            findmnt::main(args)
        }
        b"column" => {
            if comum::traduziria() {
                comum::repassa_c("column", &args);
            }
            column::main(args)
        }
        b"setsid" => {
            if comum::traduziria() {
                comum::repassa_c("setsid", &args);
            }
            setsid::main(args)
        }
        b"flock" => {
            if comum::traduziria() {
                comum::repassa_c("flock", &args);
            }
            flock::main(args)
        }
        b"look" => {
            if comum::traduziria() {
                comum::repassa_c("look", &args);
            }
            look::main(args)
        }
        b"taskset" => {
            if comum::traduziria() {
                comum::repassa_c("taskset", &args);
            }
            taskset::main(args)
        }
        b"ionice" => {
            if comum::traduziria() {
                comum::repassa_c("ionice", &args);
            }
            ionice::main(args)
        }
        b"renice" => {
            if comum::traduziria() {
                comum::repassa_c("renice", &args);
            }
            renice::main(args)
        }
        b"chrt" => {
            if comum::traduziria() {
                comum::repassa_c("chrt", &args);
            }
            chrt::main(args)
        }
        b"uuidparse" => {
            if comum::traduziria() {
                comum::repassa_c("uuidparse", &args);
            }
            uuidparse::main(args)
        }
        b"mcookie" => {
            if comum::traduziria() {
                comum::repassa_c("mcookie", &args);
            }
            mcookie::main(args)
        }
        b"cal" => {
            if comum::traduziria() {
                comum::repassa_c("cal", &args);
            }
            cal::main(args)
        }
        // o Void não tem o kill do util-linux: não há C pra onde repassar
        b"kill" => kill::main(args),
        // hd é o mesmo programa (formato canônico); o C é sempre o hexdump
        b"hexdump" | b"hd" => hexdump::main(args),
        b"lsmem" => {
            if comum::traduziria() {
                comum::repassa_c("lsmem", &args);
            }
            lsmem::main(args)
        }
        b"logger" => {
            if comum::traduziria() {
                comum::repassa_c("logger", &args);
            }
            logger::main(args)
        }
        b"uuidgen" => {
            if comum::traduziria() {
                comum::repassa_c("uuidgen", &args);
            }
            uuidgen::main(args)
        }
        // o Ubuntu instala como rename.ul
        b"rename" | b"rename.ul" => {
            if comum::traduziria() {
                comum::repassa_c("rename", &args);
            }
            rename::main(args)
        }
        _ => {
            comum::eprint_bytes(b"nula-utillinux: ferramentas: getopt rev namei whereis findmnt column setsid flock look taskset ionice renice chrt uuidparse mcookie cal kill hexdump hd rename uuidgen logger lsmem\n");
            1
        }
    };
    unsafe { libc::_exit(rc) }
}
