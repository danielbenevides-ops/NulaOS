//! modinfo (tools/modinfo.c): mostra o .modinfo de módulos (por nome, alias ou arquivo).

use crate::base::*;
use crate::ctx::{Ctx, ModId, MODULE_DIRECTORY};
use crate::getopt::{Ev, Getopt, Has, LongOpt};

struct St {
    sep: u8,
    field: Option<Vec<u8>>,
}

struct Param {
    name: Vec<u8>,
    param: Option<Vec<u8>>,
    ptype: Option<Vec<u8>>,
}

/// add_param(): lista em que o novo entra na frente (por isso sai em ordem inversa)
fn process_parm(key: &[u8], value: &[u8], params: &mut Vec<Param>) {
    let colon = match value.iter().position(|&c| c == b':') {
        Some(c) => c,
        None => {
            terr!("Found invalid \"", key, "=", value, "\": missing ':'\n");
            return;
        }
    };
    let name = &value[..colon];
    let rest = &value[colon + 1..];
    let it = match params.iter().position(|p| p.name == name) {
        Some(k) => k,
        None => {
            params.insert(0, Param { name: name.to_vec(), param: None, ptype: None });
            0
        }
    };
    if key == b"parm" {
        params[it].param = Some(rest.to_vec());
    } else {
        params[it].ptype = Some(rest.to_vec());
    }
}

/// kmod_module_get_info(): lista (chave, valor) ou erro (o C devolve int; +22 é "sucesso")
pub(crate) fn get_info(ctx: &mut Ctx, id: ModId) -> Result<Vec<(Vec<u8>, Vec<u8>)>, i32> {
    get_info_x(ctx, id, true)
}

/// get_info() sem as entradas da assinatura (o depmod não usa e são as maiores)
pub(crate) fn get_info_x(ctx: &mut Ctx, id: ModId, assinatura: bool) -> Result<Vec<(Vec<u8>, Vec<u8>)>, i32> {
    let strings: Vec<Vec<u8>>;
    if ctx.is_builtin(id) {
        let name = ctx.m(id).name.clone();
        strings = crate::builtin::get_modinfo(ctx, &name)?;
    } else {
        if let Err(e) = ctx.get_elf(id) {
            // -errno; quando a carga falhou, errno é -EINVAL e isto vira +22
            return if -e >= 0 { Ok(Vec::new()) } else { Err(-e) };
        }
        let data = ctx.elf_data(id);
        let elf = crate::elf::Elf::new(data).unwrap();
        strings = elf.strings(b".modinfo").map_err(|e| -e)?;
    }
    let mut list = Vec::with_capacity(strings.len() + 5);
    for s in strings {
        match s.iter().position(|&c| c == b'=') {
            // sem "=": o C usa a própria chave como valor, mas com tamanho 0 (valor vazio)
            None => list.push((s, Vec::new())),
            Some(k) => list.push((s[..k].to_vec(), s[k + 1..].to_vec())),
        }
    }
    if !assinatura {
        return Ok(list);
    }
    if let Some(f) = ctx.m(id).file.as_ref() {
        if let Some(d) = f.data() {
            if let Some(si) = crate::sig::info(d) {
                list.push((b"sig_id".to_vec(), si.id_type));
                // O C guarda como string C: tudo depois do primeiro NUL some na impressão.
                let mut sg = si.signer;
                if let Some(z) = sg.iter().position(|&c| c == 0) {
                    sg.truncate(z);
                }
                list.push((b"signer".to_vec(), sg));
                list.push((b"sig_key".to_vec(), hex(&si.key_id)));
                list.push((b"sig_hashalgo".to_vec(), si.hash_algo));
                list.push((b"signature".to_vec(), hex(&si.sig)));
            }
        }
    }
    Ok(list)
}

fn hex(b: &[u8]) -> Vec<u8> {
    const H: &[u8; 16] = b"0123456789ABCDEF";
    let mut s = Vec::with_capacity(b.len() * 3 + (b.len() / 20) * 3 + 4);
    for (i, x) in b.iter().enumerate() {
        s.push(H[(x >> 4) as usize]);
        s.push(H[(x & 15) as usize]);
        if i + 1 < b.len() {
            s.push(b':');
            if (i + 1) % 20 == 0 {
                s.extend_from_slice(b"\n\t\t");
            }
        }
    }
    s
}

fn print_params(st: &St, params: &[Param], with_prefix: bool) {
    for p in params {
        let mut l = Vec::new();
        if with_prefix {
            l.extend_from_slice(b"parm:           ");
        }
        l.extend_from_slice(&p.name);
        match (&p.param, &p.ptype) {
            (None, t) => {
                if with_prefix {
                    l.push(b':');
                } else {
                    l.extend_from_slice(b": (");
                }
                l.extend_from_slice(t.as_deref().unwrap_or(b""));
                if !with_prefix {
                    l.push(b')');
                }
            }
            (Some(pa), Some(t)) => {
                l.push(b':');
                l.extend_from_slice(pa);
                l.extend_from_slice(b" (");
                l.extend_from_slice(t);
                l.push(b')');
            }
            (Some(pa), None) => {
                l.push(b':');
                l.extend_from_slice(pa);
            }
        }
        l.push(st.sep);
        out(&l);
    }
}

fn modinfo_do(ctx: &mut Ctx, st: &St, id: ModId) -> i32 {
    let mut filename = ctx.get_path(id);
    let is_builtin = filename.is_none();
    let name = ctx.m(id).name.clone();
    let field = st.field.as_deref();
    if is_builtin {
        match field {
            None => out(&fmtb!("name:           ", &name, st.sep)),
            Some(b"name") => out(&fmtb!(&name, st.sep)),
            _ => {}
        }
        filename = Some(b"(builtin)".to_vec());
    }
    let filename = filename.unwrap();
    match field {
        Some(b"filename") => {
            out(&fmtb!(&filename, st.sep));
            return 0;
        }
        None => out(&fmtb!("filename:       ", &filename, st.sep)),
        _ => {}
    }
    let list = match get_info(ctx, id) {
        Ok(l) => l,
        Err(e) => {
            if is_builtin && e == -ENOENT {
                return 0;
            }
            terr!("could not get modinfo from '", &name, "': ", strerror(-e), "\n");
            return e;
        }
    };
    let mut params: Vec<Param> = Vec::new();
    if field == Some(b"parm") {
        for (k, v) in &list {
            if k == b"parm" || k == b"parmtype" {
                process_parm(k, v, &mut params);
            }
        }
        print_params(st, &params, false);
        return 0;
    }
    for (k, v) in &list {
        if let Some(f) = field {
            if f != k.as_slice() {
                continue;
            }
            out(&fmtb!(v, st.sep));
            continue;
        }
        if k == b"parm" || k == b"parmtype" {
            process_parm(k, v, &mut params);
            continue;
        }
        if st.sep == 0 {
            out(&fmtb!(k, "=", v, 0u8));
            continue;
        }
        let mut l = Vec::with_capacity(k.len() + v.len() + 18);
        l.extend_from_slice(k);
        l.push(b':');
        let pad = 15i64 - k.len() as i64;
        if pad > 0 {
            l.resize(l.len() + pad as usize, b' ');
        } else if pad < 0 && !cfg!(feature = "kmod34") {
            // kmod 31: printf("%-*s", 15 - keylen, "") com largura negativa vira largura positiva
            l.resize(l.len() + (-pad) as usize, b' ');
        }
        l.extend_from_slice(v);
        l.push(st.sep);
        out(&l);
    }
    if field.is_some() {
        return 0;
    }
    print_params(st, &params, true);
    0
}

fn is_module_filename(name: &[u8]) -> bool {
    let c = cs(name);
    let mut s: libc::stat = unsafe { std::mem::zeroed() };
    let ok = unsafe { libc::stat(c.as_ptr(), &mut s) } == 0;
    ok && (s.st_mode & libc::S_IFMT) == libc::S_IFREG && path_ends_with_kmod_ext(name)
}

const LONG: &[LongOpt] = &[
    LongOpt { name: "author", has: Has::No, val: b'a' as i32 },
    LongOpt { name: "description", has: Has::No, val: b'd' as i32 },
    LongOpt { name: "license", has: Has::No, val: b'l' as i32 },
    LongOpt { name: "parameters", has: Has::No, val: b'p' as i32 },
    LongOpt { name: "filename", has: Has::No, val: b'n' as i32 },
    LongOpt { name: "null", has: Has::No, val: b'0' as i32 },
    LongOpt { name: "modname", has: Has::No, val: b'm' as i32 },
    LongOpt { name: "field", has: Has::Req, val: b'F' as i32 },
    LongOpt { name: "set-version", has: Has::Req, val: b'k' as i32 },
    LongOpt { name: "basedir", has: Has::Req, val: b'b' as i32 },
    LongOpt { name: "version", has: Has::No, val: b'V' as i32 },
    LongOpt { name: "help", has: Has::No, val: b'h' as i32 },
];

fn help() {
    let p = prog();
    out(&fmtb!(
        "Usage:\n\t",
        &p,
        " [options] <modulename|filename> [args]\nOptions:\n",
        "\t-a, --author                Print only 'author'\n",
        "\t-d, --description           Print only 'description'\n",
        "\t-l, --license               Print only 'license'\n",
        "\t-p, --parameters            Print only 'parm'\n",
        "\t-n, --filename              Print only 'filename'\n",
        "\t-0, --null                  Use \\0 instead of \\n\n",
        "\t-m, --modname               Handle argument as module name instead of alias or filename\n",
        "\t-F, --field=FIELD           Print only provided FIELD\n",
        "\t-k, --set-version=VERSION   Use VERSION instead of `uname -r`\n",
        "\t-b, --basedir=DIR           Use DIR as filesystem root for ",
        MODULE_DIRECTORY,
        "\n",
        "\t-V, --version               Show version\n",
        "\t-h, --help                  Show this help\n"
    ));
}

pub fn print_version() {
    if cfg!(feature = "kmod34") {
        // como o kmod 34.2 do Void (-Dopenssl=disabled)
        out(b"kmod version 34.2\n+ZSTD +XZ +ZLIB -OPENSSL\n");
    } else {
        out(b"kmod version 31\n+ZSTD +XZ -ZLIB +LIBCRYPTO -EXPERIMENTAL\n");
    }
}

pub fn main(args: &[&[u8]]) -> i32 {
    let mut st = St { sep: b'\n', field: None };
    let mut kversion: Option<Vec<u8>> = None;
    let mut root: Option<Vec<u8>> = None;
    let mut by_name = false;
    let mut g = Getopt::new(args, b"adlpn0mF:k:b:Vh", LONG);
    while let Some(ev) = g.next() {
        match ev {
            Ev::Err => return 1,
            Ev::Opt(c, a) => match c as u8 {
                b'a' => st.field = Some(b"author".to_vec()),
                b'd' => st.field = Some(b"description".to_vec()),
                b'l' => st.field = Some(b"license".to_vec()),
                b'p' => st.field = Some(b"parm".to_vec()),
                b'n' => st.field = Some(b"filename".to_vec()),
                b'0' => st.sep = 0,
                b'm' => by_name = true,
                b'F' => st.field = a,
                b'k' => kversion = a,
                b'b' => root = a,
                b'h' => {
                    help();
                    return 0;
                }
                b'V' => {
                    print_version();
                    return 0;
                }
                _ => return 1,
            },
        }
    }
    let rest = g.rest();
    if rest.is_empty() {
        terr!("missing module or filename.\n");
        return 1;
    }
    let mut dirname: Option<Vec<u8>> = None;
    if root.is_some() || kversion.is_some() {
        let r = root.unwrap_or_default();
        let k = match kversion {
            Some(k) => k,
            None => {
                let mut u: libc::utsname = unsafe { std::mem::zeroed() };
                unsafe { libc::uname(&mut u) };
                unsafe { std::ffi::CStr::from_ptr(u.release.as_ptr()) }.to_bytes().to_vec()
            }
        };
        let mut d = fmtb!(&r, MODULE_DIRECTORY, "/", &k);
        d.truncate(PATH_MAX - 1);
        dirname = Some(d);
    }
    let mut ctx = match Ctx::new(dirname.as_deref(), Some(&[])) {
        Some(c) => c,
        None => {
            terr!("kmod_new() failed!\n");
            return 1;
        }
    };
    let mut errv = 0;
    for name in &rest {
        let name = cstr(name);
        let r = if by_name {
            match ctx.new_from_name_lookup(name) {
                Ok(Some(id)) => {
                    let r = modinfo_do(&mut ctx, &st, id);
                    ctx.unref(id);
                    r
                }
                Ok(None) => {
                    terr!("Module name ", name, " not found.\n");
                    -ENOENT
                }
                Err(e) => {
                    terr!("Module name ", name, " not found.\n");
                    e
                }
            }
        } else if is_module_filename(name) {
            match ctx.new_from_path(name) {
                Err(e) => {
                    terr!("Module file ", name, " not found.\n");
                    e
                }
                Ok(id) => {
                    let r = modinfo_do(&mut ctx, &st, id);
                    ctx.unref(id);
                    r
                }
            }
        } else {
            match ctx.new_from_lookup(name) {
                Err(e) => {
                    terr!("Module alias ", name, " not found.\n");
                    e
                }
                Ok(list) if list.is_empty() => {
                    terr!("Module ", name, " not found.\n");
                    -ENOENT
                }
                Ok(list) => {
                    let mut e = 0;
                    for &id in &list {
                        ctx.module_ref(id);
                        let r = modinfo_do(&mut ctx, &st, id);
                        ctx.unref(id);
                        if r < 0 {
                            e = r;
                        }
                    }
                    ctx.unref_list(list);
                    e
                }
            }
        };
        if r < 0 {
            errv = r;
        }
    }
    if errv >= 0 {
        0
    } else {
        1
    }
}
