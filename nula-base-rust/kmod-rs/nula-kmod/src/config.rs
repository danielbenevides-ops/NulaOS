//! Configuração do modprobe.d (libkmod-config.c): alias, blacklist, options, install, remove,
//! softdep, e as opções "modulo.param=valor" da linha de comando do kernel (/proc/cmdline).

use crate::base::*;
use crate::ctx::Ctx;

#[derive(Default)]
pub struct Config {
    pub aliases: Vec<(Vec<u8>, Vec<u8>)>, // (nome do alias, módulo)
    pub blacklists: Vec<Vec<u8>>,
    pub options: Vec<(Vec<u8>, Vec<u8>)>,
    pub install: Vec<(Vec<u8>, Vec<u8>)>,
    pub remove: Vec<(Vec<u8>, Vec<u8>)>,
    pub softdeps: Vec<SoftDep>,
    /// weakdep (kmod 33+): módulo e a lista de "dependências fracas"
    pub weakdeps: Vec<(Vec<u8>, Vec<Vec<u8>>)>,
}

pub struct SoftDep {
    pub name: Vec<u8>,
    pub pre: Vec<Vec<u8>>,
    pub post: Vec<Vec<u8>>,
    /// todos os nomes na ordem da linha (no C ficam juntos num só buffer) e a posição de cada
    /// pre/post nele: o texto do "modprobe -c" copia do primeiro ao último pre de uma vez.
    seq: Vec<Vec<u8>>,
    pre_i: Vec<usize>,
    post_i: Vec<usize>,
}

impl SoftDep {
    /// softdep_to_char()
    pub fn to_text(&self) -> Vec<u8> {
        let mut s = Vec::new();
        for (pref, idx) in [(&b"pre: "[..], &self.pre_i), (&b"post: "[..], &self.post_i)] {
            if let (Some(&a), Some(&b)) = (idx.first(), idx.last()) {
                let j = self.seq[a..=b].join(&b' ');
                if !j.is_empty() {
                    s.extend_from_slice(pref);
                    s.extend_from_slice(&j);
                }
            }
        }
        s
    }
}

fn isspace(c: u8) -> bool {
    is_space(c)
}

fn parse_softdep(modname: &[u8], line: &[u8]) -> SoftDep {
    #[derive(PartialEq)]
    enum M {
        None,
        Pre,
        Post,
    }
    let mut d = SoftDep { name: modname.to_vec(), pre: Vec::new(), post: Vec::new(), seq: Vec::new(), pre_i: Vec::new(), post_i: Vec::new() };
    let mut mode = M::None;
    let mut was_space = false;
    let mut p = 0usize;
    let mut s = 0usize;
    let at = |i: usize| -> u8 { line.get(i).copied().unwrap_or(0) };
    loop {
        let c = at(s);
        if c != 0 {
            if !isspace(c) {
                was_space = false;
                s += 1;
                continue;
            }
            if was_space {
                p = s + 1;
                s += 1;
                continue;
            }
            was_space = true;
            if p >= s {
                s += 1;
                continue;
            }
        }
        let plen = s.wrapping_sub(p);
        let tok = if p <= s && s <= line.len() { &line[p..s] } else { &b""[..] };
        if plen == 4 && tok == b"pre:" {
            mode = M::Pre;
        } else if plen == 5 && tok == b"post:" {
            mode = M::Post;
        } else if c != 0 || !was_space {
            if mode == M::Pre {
                d.pre.push(tok.to_vec());
                d.pre_i.push(d.seq.len());
                d.seq.push(tok.to_vec());
            } else if mode == M::Post {
                d.post.push(tok.to_vec());
                d.post_i.push(d.seq.len());
                d.seq.push(tok.to_vec());
            }
        }
        p = s + 1;
        if c == 0 {
            break;
        }
        s += 1;
    }
    d
}

/// kmod_config_add_weakdep(): o mesmo laço do C. Espaços no começo ficam grudados no primeiro
/// nome ("weakdep a  b" dá " b"), como no buffer do C.
fn parse_weakdep(line: &[u8]) -> Vec<Vec<u8>> {
    let mut v = Vec::new();
    let mut was_space = false;
    let mut p = 0usize;
    let mut s = 0usize;
    loop {
        let c = line.get(s).copied().unwrap_or(0);
        if c != 0 {
            if !isspace(c) {
                was_space = false;
                s += 1;
                continue;
            }
            if was_space {
                p = s + 1;
                s += 1;
                continue;
            }
            was_space = true;
            if p >= s {
                s += 1;
                continue;
            }
        }
        if c != 0 || !was_space {
            v.push(line[p.min(s)..s].to_vec());
        }
        p = s + 1;
        if c == 0 {
            break;
        }
        s += 1;
    }
    v
}

struct ConfFile {
    path: Vec<u8>,
    name: Vec<u8>,
    single: bool,
}

fn insert_sorted(list: &mut Vec<ConfFile>, path: &[u8], name: Option<&[u8]>) {
    let (name, single) = match name {
        Some(n) => (n.to_vec(), false),
        None => (basename(path).to_vec(), true),
    };
    let mut pos = list.len();
    for (i, cf) in list.iter().enumerate() {
        match name.as_slice().cmp(cf.name.as_slice()) {
            std::cmp::Ordering::Greater => continue,
            std::cmp::Ordering::Equal => return, // duplicado: ignora
            std::cmp::Ordering::Less => {
                pos = i;
                break;
            }
        }
    }
    list.insert(pos, ConfFile { path: path.to_vec(), name, single });
}

fn files_list(ctx: &Ctx, list: &mut Vec<ConfFile>, path: &[u8]) -> bool {
    let c = cs(path);
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe { libc::stat(c.as_ptr(), &mut st) } != 0 {
        return false;
    }
    if st.st_mode & libc::S_IFMT != libc::S_IFDIR {
        insert_sorted(list, path, None);
        return true;
    }
    let d = unsafe { libc::opendir(c.as_ptr()) };
    if d.is_null() {
        let e = errno();
        ctx.kerr("libkmod/libkmod-config.c", 868, "conf_files_list", &fmtb!("opendir(", path, "): ", strerror(e), "\n"));
        return false;
    }
    let dfd = unsafe { libc::dirfd(d) };
    loop {
        let ent = unsafe { libc::readdir(d) };
        if ent.is_null() {
            break;
        }
        let name = unsafe { std::ffi::CStr::from_ptr((*ent).d_name.as_ptr()) }.to_bytes().to_vec();
        // conf_files_filter_out()
        if name.first() == Some(&b'.') {
            continue;
        }
        let len = name.len();
        // kmod 33+: arquivos .alias não são mais lidos
        let alias_ok = !cfg!(feature = "kmod34") && name.ends_with(b".alias");
        if len < 6 || (!name.ends_with(b".conf") && !alias_ok) {
            continue;
        }
        let mut st2: libc::stat = unsafe { std::mem::zeroed() };
        let cn = cs(&name);
        // o C 31 ignora o retorno do fstatat (st fica com lixo se falhar); o 34 avisa e pula
        let r = unsafe { libc::fstatat(dfd, cn.as_ptr(), &mut st2, 0) };
        if r < 0 && cfg!(feature = "kmod34") {
            ctx.kerr("libkmod/libkmod-config.c", 900, "conf_files_filter_out", &fmtb!("Cannot stat directory entry: ", path, "/", &name, "\n"));
            continue;
        }
        if st2.st_mode & libc::S_IFMT == libc::S_IFDIR {
            ctx.kerr("libkmod/libkmod-config.c", 772, "conf_files_filter_out", &fmtb!("Directories inside directories are not supported: ", path, "/", &name, "\n"));
            continue;
        }
        insert_sorted(list, path, Some(&name));
    }
    unsafe { libc::closedir(d) };
    true
}

impl Config {
    pub fn new(ctx: &Ctx, paths: &[Vec<u8>]) -> Config {
        let mut list: Vec<ConfFile> = Vec::new();
        insert_sorted(&mut list, &ctx.dirname, Some(b"modules.softdep"));
        if cfg!(feature = "kmod34") {
            insert_sorted(&mut list, &ctx.dirname, Some(b"modules.weakdep"));
        }
        for p in paths {
            files_list(ctx, &mut list, p);
        }
        let mut cfg = Config::default();
        for cf in &list {
            let fname = if cf.single {
                cf.path.clone()
            } else {
                let f = fmtb!(&cf.path, "/", &cf.name);
                if f.len() >= PATH_MAX {
                    ctx.kerr("libkmod/libkmod-config.c", 936, "kmod_config_new", &fmtb!("Error parsing ", &cf.path, "/", &cf.name, ": path too long\n"));
                    continue;
                }
                f
            };
            if let Ok(data) = read_file(&fname) {
                cfg.parse(ctx, &data, &fname);
            }
        }
        cfg.parse_kcmdline(ctx);
        cfg
    }

    fn parse(&mut self, ctx: &Ctx, data: &[u8], filename: &[u8]) {
        let mut pos = 0usize;
        let mut linenum = 0u32;
        while let Some((line, n)) = freadline_wrapped(data, &mut pos) {
            linenum += n;
            if line.is_empty() || line[0] == b'#' {
                continue;
            }
            let mut sp = 0usize;
            let cmd = match strtok(&line, &mut sp, b"\t ") {
                Some(c) => c.to_vec(),
                None => continue,
            };
            let tok = |sp: &mut usize| strtok(&line, sp, b"\t ").map(|t| t.to_vec());
            let us = |v: Option<Vec<u8>>| -> Option<Vec<u8>> {
                let mut v = v?;
                underscores(&mut v).ok()?;
                Some(v)
            };
            let ok = match cmd.as_slice() {
                b"alias" => {
                    let a = tok(&mut sp);
                    let m = tok(&mut sp);
                    let a = us(a);
                    let m = if a.is_some() { us(m) } else { None };
                    match (a, m) {
                        (Some(a), Some(m)) => {
                            self.aliases.push((a, m));
                            true
                        }
                        // underscores(NULL) falha; mas se o alias é válido e o módulo falta, falha também
                        _ => false,
                    }
                }
                b"blacklist" => match us(tok(&mut sp)) {
                    Some(m) => {
                        self.blacklists.push(m);
                        true
                    }
                    _ => false,
                },
                b"weakdep" if cfg!(feature = "kmod34") => {
                    let m = us(tok(&mut sp));
                    let rest = strtok_rest(&line, &mut sp).map(|r| r.to_vec());
                    match (m, rest) {
                        (Some(m), Some(rest)) => {
                            self.weakdeps.push((m, parse_weakdep(&rest)));
                            true
                        }
                        _ => false,
                    }
                }
                b"options" | b"install" | b"remove" | b"softdep" => {
                    let m = us(tok(&mut sp));
                    let rest = strtok_rest(&line, &mut sp).map(|r| r.to_vec());
                    match (m, rest) {
                        (Some(m), Some(rest)) => {
                            match cmd.as_slice() {
                                b"options" => {
                                    let o: Vec<u8> = rest.iter().map(|&c| if c == b'\t' { b' ' } else { c }).collect();
                                    self.options.push((m, o));
                                }
                                b"install" => self.install.push((m, rest)),
                                b"remove" => self.remove.push((m, rest)),
                                _ => self.softdeps.push(parse_softdep(&m, &rest)),
                            }
                            true
                        }
                        _ => false,
                    }
                }
                b"include" | b"config" => {
                    ctx.kerr("libkmod/libkmod-config.c", 708, "kmod_config_parse", &fmtb!(filename, ": command ", &cmd, " is deprecated and not parsed anymore\n"));
                    true
                }
                _ => false,
            };
            if !ok {
                ctx.kerr("libkmod/libkmod-config.c", 712, "kmod_config_parse", &fmtb!(filename, " line ", linenum, ": ignoring bad line starting with '", &cmd, "'\n"));
            }
        }
    }

    fn kcmdline_result(&mut self, ctx: &Ctx, modname: &[u8], param: &[u8], value: Option<&[u8]>) {
        if modname == b"modprobe" && param.starts_with(b"blacklist=") {
            // strsep(&value, ","): value aponta depois do '='; se não houver valor, nada
            if let Some(v) = value {
                for t in v.split(|&c| c == b',') {
                    self.blacklists.push(t.to_vec());
                }
            }
        } else {
            let mut m = modname.to_vec();
            if underscores(&mut m).is_err() {
                ctx.kerr("libkmod/libkmod-config.c", 489, "kcmdline_parse_result", &fmtb!("Ignoring bad option on kernel command line while parsing module name: '", &m, "'\n"));
            } else {
                self.options.push((m, param.to_vec()));
            }
        }
    }

    fn parse_kcmdline(&mut self, ctx: &Ctx) {
        let fd = unsafe { libc::open(b"/proc/cmdline\0".as_ptr() as *const libc::c_char, libc::O_RDONLY | libc::O_CLOEXEC) };
        if fd < 0 {
            return;
        }
        let r = read_fd_str(fd, 4096);
        unsafe { libc::close(fd) };
        let mut buf = match r {
            Ok(b) => b,
            Err(e) => {
                ctx.kerr("libkmod/libkmod-config.c", 521, "kmod_config_parse_kcmdline", &fmtb!("could not read from '/proc/cmdline': ", strerror(e), "\n"));
                return;
            }
        };
        buf.push(0);
        #[derive(PartialEq, Clone, Copy)]
        enum S {
            Ignore,
            Modname,
            Param,
            Value,
            Complete,
        }
        let mut state = S::Modname;
        let mut quoted = false;
        let mut qstart: Option<usize> = None;
        let mut modname = 0usize;
        let mut param: Option<usize> = None;
        let mut value: Option<usize> = None;
        let mut p = 0usize;
        let mut iter = true;
        let cstr_at = |b: &Vec<u8>, i: usize| -> Vec<u8> {
            let s = &b[i..];
            s[..s.iter().position(|&c| c == 0).unwrap_or(s.len())].to_vec()
        };
        while iter {
            let c = buf[p];
            match c {
                b'"' => {
                    quoted = !quoted;
                    if quoted && state == S::Modname && p == modname {
                        qstart = Some(p);
                        modname = p + 1;
                    } else if state != S::Value {
                        state = S::Ignore;
                    }
                }
                0 | b' ' | b'\n' | b'\t' | 0x0b | 0x0c | b'\r' => {
                    if c == 0 {
                        iter = false;
                    }
                    if quoted && state == S::Value {
                    } else if quoted {
                        state = S::Ignore;
                    } else if state == S::Value || state == S::Param {
                        buf[p] = 0;
                        state = S::Complete;
                    } else {
                        modname = p + 1;
                        state = S::Modname;
                        qstart = None;
                    }
                }
                b'.' => {
                    if state == S::Modname {
                        buf[p] = 0;
                        param = Some(p + 1);
                        state = S::Param;
                    } else if state == S::Param {
                        state = S::Ignore;
                    }
                }
                b'=' => {
                    if state == S::Param {
                        value = Some(p + 1);
                        state = S::Value;
                    } else if state == S::Modname {
                        state = S::Ignore;
                    }
                }
                _ => {}
            }
            if state == S::Complete {
                let mut m = modname;
                let mut pa = param;
                let mut va = value;
                if let (Some(qs), Some(v)) = (qstart, value) {
                    if qs < modname && v > modname {
                        buf.copy_within(modname..v, qs);
                        va = Some(v - 1);
                        m = modname - 1;
                        pa = pa.map(|x| x - 1);
                        buf[v - 1] = b'"';
                    }
                }
                if let Some(pp) = pa {
                    let mn = cstr_at(&buf, m);
                    let pr = cstr_at(&buf, pp);
                    let vv = va.map(|x| cstr_at(&buf, x));
                    self.kcmdline_result(ctx, &mn, &pr, vv.as_deref());
                }
                modname = p + 1;
                state = S::Modname;
                qstart = None;
            }
            p += 1;
        }
    }
}
