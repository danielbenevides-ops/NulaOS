//! modules.builtin.modinfo (libkmod-builtin.c): o .modinfo dos módulos embutidos no kernel,
//! como uma sequência de "modulo.chave=valor\0".

use crate::base::*;
use crate::ctx::Ctx;

const F: &str = "libkmod/libkmod-builtin.c";

/// kmod_builtin_get_modinfo(): Ok(lista) ou Err(negativo)
pub fn get_modinfo(ctx: &Ctx, modname: &[u8]) -> Result<Vec<Vec<u8>>, i32> {
    let path = fmtb!(&ctx.dirname, "/modules.builtin.modinfo");
    if ctx.dirname.len() + 1 + 23 + 1 >= PATH_MAX {
        return Err(-ENAMETOOLONG);
    }
    let data = match read_file(&path) {
        Ok(d) => d,
        Err(e) => return Err(-e.raw_os_error().unwrap_or(ENOENT)),
    };
    // strings completas (terminadas em NUL); um pedaço final sem NUL conta como fim
    let mut strs: Vec<&[u8]> = Vec::new();
    let mut p = 0;
    while p < data.len() {
        match data[p..].iter().position(|&c| c == 0) {
            Some(k) => {
                strs.push(&data[p..p + k]);
                p += k + 1;
            }
            None => {
                strs.push(&data[p..]);
                break;
            }
        }
    }
    let mut i = 0;
    while i < strs.len() {
        // kmod_builtin_iter_next(): um bloco de strings com o mesmo prefixo
        let st = i;
        let mut prefix: Option<&[u8]> = None;
        let mut bad = false;
        while i < strs.len() {
            let s = strs[i];
            let dot = match s.iter().position(|&c| c == b'.') {
                Some(d) => d,
                None => {
                    ctx.kerr(F, 193, "kmod_builtin_iter_next", b"kmod_builtin_iter_next: unexpected string without modname prefix\n");
                    bad = true;
                    break;
                }
            };
            match prefix {
                None => prefix = Some(&s[..dot]),
                Some(pf) if pf != &s[..dot] => break,
                _ => {}
            }
            i += 1;
        }
        if bad {
            // o iterador pula para o fim; o bloco atual (se houver) ainda vale
            i = strs.len();
        }
        if st == i && !bad {
            break;
        }
        // kmod_builtin_iter_get_modname()
        let first = strs[st.min(strs.len() - 1)];
        let dot = match first.iter().position(|&c| c == b'.') {
            Some(d) => d,
            None => {
                ctx.kerr(F, 243, "kmod_builtin_iter_get_modname", b"kmod_builtin_iter_get_modname: unexpected string without modname prefix\n");
                return Err(-errno_or(0));
            }
        };
        if &first[..dot] != modname {
            continue;
        }
        let ml = modname.len() + 1;
        let v = strs[st..i].iter().map(|s| if s.len() >= ml { s[ml..].to_vec() } else { Vec::new() }).collect();
        return Ok(v);
    }
    Err(-ENOSYS)
}

fn errno_or(x: i32) -> i32 {
    x
}
