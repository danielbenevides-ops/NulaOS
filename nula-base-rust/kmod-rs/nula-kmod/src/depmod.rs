//! depmod (tools/depmod.c do kmod 31): procura os módulos, resolve os símbolos e escreve
//! modules.dep, .alias, .symbols, .softdep, .devname e os índices .bin.
//! A ordem das linhas segue a tabela hash do kmod (base::KHash) e o qsort estável da glibc,
//! então a saída sai byte a byte igual à do C.
//! Com -vv ou mais o C imprime ponteiros (mensagens de depuração): isso fica com o C.

use crate::base::*;
use crate::ctx::{Ctx, ModId};
use crate::elf::{Elf, ModVersion, SYM_WEAK};
use crate::getopt::{Ev, Getopt, Has, LongOpt};

const DEFAULT_VERBOSE: i32 = LOG_WARNING;
const CFG_PATHS: [&str; 5] = ["/etc/depmod.d", "/run/depmod.d", "/usr/local/lib/depmod.d", "/usr/lib/depmod.d", "/lib/depmod.d"];

// códigos das opções longas obsoletas (o C mostra o nome longo quando foi usada a forma longa)
const L_UNRES: i32 = 1004;
const L_QUIET: i32 = 1005;
const L_ROOT: i32 = 1006;
const L_MAP: i32 = 1015;

#[cfg(feature = "kmod34")]
const LONG: &[LongOpt] = &[
    LongOpt { name: "all", has: Has::No, val: b'a' as i32 },
    LongOpt { name: "quick", has: Has::No, val: b'A' as i32 },
    LongOpt { name: "basedir", has: Has::Req, val: b'b' as i32 },
    LongOpt { name: "moduledir", has: Has::Req, val: b'm' as i32 },
    LongOpt { name: "outdir", has: Has::Req, val: b'o' as i32 },
    LongOpt { name: "config", has: Has::Req, val: b'C' as i32 },
    LongOpt { name: "symvers", has: Has::Req, val: b'E' as i32 },
    LongOpt { name: "filesyms", has: Has::Req, val: b'F' as i32 },
    LongOpt { name: "errsyms", has: Has::No, val: b'e' as i32 },
    LongOpt { name: "verbose", has: Has::No, val: b'v' as i32 },
    LongOpt { name: "show", has: Has::No, val: b'n' as i32 },
    LongOpt { name: "dry-run", has: Has::No, val: b'n' as i32 },
    LongOpt { name: "symbol-prefix", has: Has::Req, val: b'P' as i32 },
    LongOpt { name: "warn", has: Has::No, val: b'w' as i32 },
    LongOpt { name: "version", has: Has::No, val: b'V' as i32 },
    LongOpt { name: "help", has: Has::No, val: b'h' as i32 },
];
#[cfg(feature = "kmod34")]
const SHORT: &[u8] = b"aAb:m:o:C:E:F:evnP:wVh";
#[cfg(not(feature = "kmod34"))]
const SHORT: &[u8] = b"aAb:o:C:E:F:euqrvnP:wmVh";

#[cfg(not(feature = "kmod34"))]
const LONG: &[LongOpt] = &[
    LongOpt { name: "all", has: Has::No, val: b'a' as i32 },
    LongOpt { name: "quick", has: Has::No, val: b'A' as i32 },
    LongOpt { name: "basedir", has: Has::Req, val: b'b' as i32 },
    LongOpt { name: "outdir", has: Has::Req, val: b'o' as i32 },
    LongOpt { name: "config", has: Has::Req, val: b'C' as i32 },
    LongOpt { name: "symvers", has: Has::Req, val: b'E' as i32 },
    LongOpt { name: "filesyms", has: Has::Req, val: b'F' as i32 },
    LongOpt { name: "errsyms", has: Has::No, val: b'e' as i32 },
    LongOpt { name: "unresolved-error", has: Has::No, val: L_UNRES },
    LongOpt { name: "quiet", has: Has::No, val: L_QUIET },
    LongOpt { name: "root", has: Has::No, val: L_ROOT },
    LongOpt { name: "verbose", has: Has::No, val: b'v' as i32 },
    LongOpt { name: "show", has: Has::No, val: b'n' as i32 },
    LongOpt { name: "dry-run", has: Has::No, val: b'n' as i32 },
    LongOpt { name: "symbol-prefix", has: Has::Req, val: b'P' as i32 },
    LongOpt { name: "warn", has: Has::No, val: b'w' as i32 },
    LongOpt { name: "map", has: Has::No, val: L_MAP },
    LongOpt { name: "version", has: Has::No, val: b'V' as i32 },
    LongOpt { name: "help", has: Has::No, val: b'h' as i32 },
];

fn help() {
    let p = prog();
    let bo: &[u8] = if cfg!(feature = "kmod34") {
        b"\t-b, --basedir=DIR    Root path (default: /).\n\t-m, --moduledir=DIR  Module directory (default: /lib/modules).\n\t-o, --outdir=DIR     Output root path (default: same as <basedir>).\n"
    } else {
        b"\t-b, --basedir=DIR    Use an image of a module tree.\n\t-o, --outdir=DIR     Output directory for generated files.\n"
    };
    out(&fmtb!(
        "Usage:\n\t",
        &p,
        " -[aA] [options] [forced_version]\n\nIf no arguments (except options) are given, \"depmod -a\" is assumed\n\n\
depmod will output a dependency list suitable for the modprobe utility.\n\n\
Options:\n\
\t-a, --all            Probe all modules\n\
\t-A, --quick          Only does the work if there's a new module\n\
\t-e, --errsyms        Report not supplied symbols\n\
\t-n, --show           Write the dependency file on stdout only\n\
\t-P, --symbol-prefix  Architecture symbol prefix\n\
\t-C, --config=PATH    Read configuration from PATH\n\
\t-v, --verbose        Enable verbose mode\n\
\t-w, --warn           Warn on duplicates\n\
\t-V, --version        show version\n\
\t-h, --help           show this help\n\
\nThe following options are useful for people managing distributions:\n",
        bo,
        "\t-F, --filesyms=FILE  Use the file instead of the\n\
\t                     current kernel symbols.\n\
\t-E, --symvers=FILE   Use Module.symvers file to check\n\
\t                     symbol versions.\n"
    ));
}

// ------------------------------------------------------------------ índice em memória (.bin)

const INDEX_VERSION: u32 = 0x0002_0001;
const NODE_PREFIX: u32 = 0x8000_0000;
const NODE_VALUES: u32 = 0x4000_0000;
const NODE_CHILDS: u32 = 0x2000_0000;

struct INode {
    prefix: Vec<u8>,
    /// (prioridade, valor), na ordem do C (o novo entra antes dos de mesma prioridade)
    values: Vec<(u32, Vec<u8>)>,
    /// filhos ordenados pelo caractere (o C usa um vetor de 128 ponteiros por nó)
    kids: Vec<(u8, u32)>,
}

/// Árvore de prefixos do depmod (index_insert/index_write do C).
struct ITree {
    nodes: Vec<INode>,
}

impl ITree {
    fn new() -> ITree {
        ITree { nodes: vec![INode { prefix: Vec::new(), values: Vec::new(), kids: Vec::new() }] }
    }

    fn add_value(values: &mut Vec<(u32, Vec<u8>)>, value: &[u8], prio: u32) -> bool {
        let dup = values.iter().any(|v| v.1 == value);
        let pos = values.iter().position(|v| v.0 >= prio).unwrap_or(values.len());
        values.insert(pos, (prio, value.to_vec()));
        dup
    }

    fn child(&self, n: usize, ch: u8) -> Option<usize> {
        let k = &self.nodes[n].kids;
        k.binary_search_by(|e| e.0.cmp(&ch)).ok().map(|i| k[i].1 as usize)
    }

    /// devolve true se o valor já existia na chave (para o -w)
    fn insert(&mut self, key: &[u8], value: &[u8], prio: u32) -> bool {
        let mut n = 0usize;
        let mut i = 0usize;
        loop {
            let plen = self.nodes[n].prefix.len();
            let mut j = 0;
            while j < plen {
                let ch = self.nodes[n].prefix[j];
                if key.get(i + j) != Some(&ch) {
                    // divide o nó: o filho novo fica com prefix[j+1..] e todo o conteúdo antigo
                    let old = &mut self.nodes[n];
                    let rest = old.prefix[j + 1..].to_vec();
                    old.prefix.truncate(j);
                    let values = std::mem::take(&mut old.values);
                    let kids = std::mem::take(&mut old.kids);
                    let m = self.nodes.len() as u32;
                    self.nodes.push(INode { prefix: rest, values, kids });
                    self.nodes[n].kids.push((ch, m));
                    break;
                }
                j += 1;
            }
            i += j;
            if i >= key.len() {
                return Self::add_value(&mut self.nodes[n].values, value, prio);
            }
            let ch = key[i];
            match self.child(n, ch) {
                None => {
                    let c = self.nodes.len() as u32;
                    self.nodes.push(INode { prefix: key[i + 1..].to_vec(), values: vec![(prio, value.to_vec())], kids: Vec::new() });
                    let k = &mut self.nodes[n].kids;
                    let pos = k.binary_search_by(|e| e.0.cmp(&ch)).unwrap_err();
                    k.insert(pos, (ch, c));
                    return false;
                }
                Some(c) => {
                    n = c;
                    i += 1;
                }
            }
        }
    }

    /// pós-ordem: primeiro os filhos, depois o nó (como index_write__node)
    #[cfg(not(feature = "kmod34"))]
    fn write_node(&self, n: usize, out: &mut Vec<u8>) -> u32 {
        let node = &self.nodes[n];
        let mut offs: Vec<u32> = Vec::new();
        if !node.kids.is_empty() {
            let first = node.kids[0].0;
            let last = node.kids[node.kids.len() - 1].0;
            let mut it = node.kids.iter().peekable();
            for c in first..=last {
                match it.peek() {
                    Some(&&(kc, k)) if kc == c => {
                        it.next();
                        offs.push(self.write_node(k as usize, out));
                    }
                    _ => offs.push(0),
                }
            }
        }
        let mut offset = out.len() as u32;
        if !node.prefix.is_empty() {
            out.extend_from_slice(&node.prefix);
            out.push(0);
            offset |= NODE_PREFIX;
        }
        if !offs.is_empty() {
            out.push(node.kids[0].0);
            out.push(node.kids[node.kids.len() - 1].0);
            for o in &offs {
                out.extend_from_slice(&o.to_be_bytes());
            }
            offset |= NODE_CHILDS;
        }
        if !node.values.is_empty() {
            out.extend_from_slice(&(node.values.len() as u32).to_be_bytes());
            for (p, v) in &node.values {
                out.extend_from_slice(&p.to_be_bytes());
                out.extend_from_slice(v);
                out.push(0);
            }
            offset |= NODE_VALUES;
        }
        offset
    }

    #[cfg(not(feature = "kmod34"))]
    fn write(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&crate::index::INDEX_MAGIC.to_be_bytes());
        out.extend_from_slice(&INDEX_VERSION.to_be_bytes());
        let pos = out.len();
        out.extend_from_slice(&[0, 0, 0, 0]);
        let root = self.write_node(0, out);
        out[pos..pos + 4].copy_from_slice(&root.to_be_bytes());
    }

    /// máscara do nó (index_get_mask)
    #[cfg(feature = "kmod34")]
    fn mask(&self, n: usize) -> u32 {
        let node = &self.nodes[n];
        let mut m = 0;
        if !node.kids.is_empty() {
            m |= NODE_CHILDS;
        }
        if !node.prefix.is_empty() {
            m |= NODE_PREFIX;
        }
        if !node.values.is_empty() {
            m |= NODE_VALUES;
        }
        m
    }

    /// index_calculate_size(): tamanho do nó e total com os filhos
    #[cfg(feature = "kmod34")]
    fn calc_size(&self, n: usize, size: &mut [u32], total: &mut [u32]) -> u32 {
        let node = &self.nodes[n];
        let mut sz = 0u32;
        let mut tot = 0u32;
        if !node.kids.is_empty() {
            let first = node.kids[0].0 as u32;
            let last = node.kids[node.kids.len() - 1].0 as u32;
            sz += 2 + (last - first + 1) * 4;
            for &(_, k) in &node.kids {
                tot = tot.wrapping_add(self.calc_size(k as usize, size, total));
            }
        }
        if !node.prefix.is_empty() {
            sz += node.prefix.len() as u32 + 1;
        }
        if !node.values.is_empty() {
            sz += 4;
            for (_, v) in &node.values {
                sz += 4 + v.len() as u32 + 1;
            }
        }
        size[n] = sz;
        total[n] = tot.wrapping_add(sz);
        total[n]
    }

    /// kmod 34: o nó vem antes dos filhos (pré-ordem), como index_write__node()
    #[cfg(feature = "kmod34")]
    fn write_pre(&self, n: usize, mut offset: u32, size: &[u32], total: &[u32], out: &mut Vec<u8>) {
        let node = &self.nodes[n];
        let mut offs: Vec<u32> = Vec::new();
        if !node.kids.is_empty() {
            let first = node.kids[0].0;
            let last = node.kids[node.kids.len() - 1].0;
            let mut sizes = 0u32;
            let mut it = node.kids.iter().peekable();
            for c in first..=last {
                match it.peek() {
                    Some(&&(kc, k)) if kc == c => {
                        it.next();
                        offs.push(offset.wrapping_add(size[n]).wrapping_add(sizes) | self.mask(k as usize));
                        sizes = sizes.wrapping_add(total[k as usize]);
                    }
                    _ => offs.push(0),
                }
            }
        }
        if !node.prefix.is_empty() {
            out.extend_from_slice(&node.prefix);
            out.push(0);
        }
        if !offs.is_empty() {
            out.push(node.kids[0].0);
            out.push(node.kids[node.kids.len() - 1].0);
            for o in &offs {
                out.extend_from_slice(&o.to_be_bytes());
            }
        }
        if !node.values.is_empty() {
            out.extend_from_slice(&(node.values.len() as u32).to_be_bytes());
            for (p, v) in &node.values {
                out.extend_from_slice(&p.to_be_bytes());
                out.extend_from_slice(v);
                out.push(0);
            }
        }
        if !node.kids.is_empty() {
            offset = offset.wrapping_add(size[n]);
            for &(_, k) in &node.kids {
                self.write_pre(k as usize, offset, size, total, out);
                offset = offset.wrapping_add(total[k as usize]);
            }
        }
    }

    #[cfg(feature = "kmod34")]
    fn write(&self, out: &mut Vec<u8>) {
        let first_off = 12u32;
        let mut size = vec![0u32; self.nodes.len()];
        let mut total = vec![0u32; self.nodes.len()];
        self.calc_size(0, &mut size, &mut total);
        out.reserve(total[0] as usize + 12);
        out.extend_from_slice(&crate::index::INDEX_MAGIC.to_be_bytes());
        out.extend_from_slice(&INDEX_VERSION.to_be_bytes());
        out.extend_from_slice(&(first_off | self.mask(0)).to_be_bytes());
        self.write_pre(0, first_off, &size, &total, out);
    }
}

// ------------------------------------------------------------------ configuração (depmod.d)

enum SearchType {
    Path(Vec<u8>),
    Builtin,
    External,
}

#[derive(Default)]
struct Cfg {
    kversion: Vec<u8>,
    dirname: Vec<u8>,
    outdirname: Vec<u8>,
    sym_prefix: u8,
    check_symvers: bool,
    print_unknown: bool,
    warn_dups: bool,
    // as listas do C são encadeadas com inserção no começo: aqui já ficam nessa ordem
    overrides: Vec<Vec<u8>>,
    searches: Vec<SearchType>,
    externals: Vec<Vec<u8>>,
    excludes: Vec<Vec<u8>>,
}

fn search_add(cfg: &mut Cfg, path: &[u8]) {
    let t = match path {
        b"built-in" => SearchType::Builtin,
        b"external" => SearchType::External,
        _ => SearchType::Path(path.to_vec()),
    };
    cfg.searches.insert(0, t);
}

/// regcomp/regexec (REG_EXTENDED|REG_NOSUB) da glibc, como no C
fn kernel_matches(kversion: &[u8], pattern: &[u8]) -> bool {
    if pattern == b"*" {
        return true;
    }
    unsafe {
        let mut re: libc::regex_t = std::mem::zeroed();
        let p = cs(pattern);
        if libc::regcomp(&mut re, p.as_ptr(), libc::REG_EXTENDED | libc::REG_NOSUB) != 0 {
            return false;
        }
        let k = cs(kversion);
        let st = libc::regexec(&re, k.as_ptr(), 0, std::ptr::null_mut(), 0);
        libc::regfree(&mut re);
        st == 0
    }
}

fn cfg_file_parse(cfg: &mut Cfg, filename: &[u8]) {
    let data = match read_file(filename) {
        Ok(d) => d,
        Err(e) => {
            terr!("file parse ", filename, ": ", strerror(e.raw_os_error().unwrap_or(0)), "\n");
            return;
        }
    };
    let mut pos = 0;
    let mut linenum: u32 = 0;
    while let Some((line, n)) = freadline_wrapped(&data, &mut pos) {
        linenum += n;
        if line.is_empty() || line[0] == b'#' {
            continue;
        }
        let mut sp = 0;
        let cmd = match strtok(&line, &mut sp, b"\t ") {
            Some(c) => c.to_vec(),
            None => continue,
        };
        let mut syntax_error = false;
        match cmd.as_slice() {
            b"search" => {
                while let Some(s) = strtok(&line, &mut sp, b"\t ") {
                    search_add(cfg, s);
                }
            }
            b"override" => {
                let modname = strtok(&line, &mut sp, b"\t ");
                let version = strtok(&line, &mut sp, b"\t ");
                let subdir = strtok(&line, &mut sp, b"\t ");
                match (modname, version, subdir) {
                    (Some(m), Some(v), Some(s)) => {
                        if !kernel_matches(&cfg.kversion, v) {
                            tinf!(filename, ":", linenum, ": override kernel did not match ", v, "\n");
                        } else {
                            cfg.overrides.insert(0, fmtb!(s, "/", m));
                        }
                    }
                    _ => syntax_error = true,
                }
            }
            b"external" => {
                let version = strtok(&line, &mut sp, b"\t ");
                let dir = strtok(&line, &mut sp, b"\t ");
                match (version, dir) {
                    (Some(v), Some(d)) => {
                        if !kernel_matches(&cfg.kversion, v) {
                            tinf!(filename, ":", linenum, ": external directory did not match ", v, "\n");
                        } else {
                            cfg.externals.insert(0, d.to_vec());
                        }
                    }
                    _ => syntax_error = true,
                }
            }
            b"exclude" => {
                while let Some(s) = strtok(&line, &mut sp, b"\t ") {
                    cfg.excludes.insert(0, s.to_vec());
                }
            }
            b"include" | b"make_map_files" => {
                tinf!(filename, ":", linenum, ": command ", &cmd, " not implemented yet\n");
            }
            _ => syntax_error = true,
        }
        if syntax_error {
            terr!(filename, ":", linenum, ": ignoring bad line starting with '", &cmd, "'\n");
        }
    }
}

struct CfgFile {
    path: Vec<u8>,
    name: Vec<u8>,
}

fn cfg_insert_sorted(files: &mut Vec<CfgFile>, dir: &[u8], name: Option<&[u8]>) {
    let (path, name) = match name {
        Some(n) => (fmtb!(dir, "/", n), n.to_vec()),
        None => (dir.to_vec(), basename(dir).to_vec()),
    };
    let mut pos = files.len();
    for (i, f) in files.iter().enumerate() {
        match name.as_slice().cmp(f.name.as_slice()) {
            std::cmp::Ordering::Equal => return,
            std::cmp::Ordering::Less => {
                pos = i;
                break;
            }
            _ => {}
        }
    }
    files.insert(pos, CfgFile { path, name });
}

fn cfg_files_list(files: &mut Vec<CfgFile>, path: &[u8]) {
    let c = cs(path);
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe { libc::stat(c.as_ptr(), &mut st) } != 0 {
        return;
    }
    if st.st_mode & libc::S_IFMT != libc::S_IFDIR {
        cfg_insert_sorted(files, path, None);
        return;
    }
    let d = unsafe { libc::opendir(c.as_ptr()) };
    if d.is_null() {
        terr!("files list ", path, ": ", strerror(errno()), "\n");
        return;
    }
    let dfd = unsafe { libc::dirfd(d) };
    loop {
        let ent = unsafe { libc::readdir(d) };
        if ent.is_null() {
            break;
        }
        let name = unsafe { std::ffi::CStr::from_ptr((*ent).d_name.as_ptr()) }.to_bytes().to_vec();
        if name.first() == Some(&b'.') {
            continue;
        }
        if name.len() < 6 || !name.ends_with(b".conf") {
            tinf!("All cfg files need .conf: ", path, "/", &name, "\n");
            continue;
        }
        let mut st2: libc::stat = unsafe { std::mem::zeroed() };
        let cn = cs(&name);
        unsafe { libc::fstatat(dfd, cn.as_ptr(), &mut st2, 0) };
        if st2.st_mode & libc::S_IFMT == libc::S_IFDIR {
            terr!("Directories inside directories are not supported: ", path, "/", &name, "\n");
            continue;
        }
        cfg_insert_sorted(files, path, Some(&name));
    }
    unsafe { libc::closedir(d) };
}

fn cfg_load(cfg: &mut Cfg, paths: Option<&[Vec<u8>]>) {
    let defaults: Vec<Vec<u8>> = CFG_PATHS.iter().map(|s| s.as_bytes().to_vec()).collect();
    let paths = paths.unwrap_or(&defaults);
    let mut files = Vec::new();
    for p in paths {
        cfg_files_list(&mut files, p);
    }
    for f in &files {
        cfg_file_parse(cfg, &f.path);
    }
    if cfg.searches.is_empty() {
        search_add(cfg, b"updates");
    }
}

// ------------------------------------------------------------------ módulos e símbolos

struct Mod {
    kid: Option<ModId>,
    path: Vec<u8>,
    /// início do caminho relativo dentro de `path` (quando está dentro de dirname)
    relpath: Option<usize>,
    uncrelpath: Option<Vec<u8>>,
    info: Vec<(Vec<u8>, Vec<u8>)>,
    dep_syms: Vec<ModVersion>,
    deps: Vec<usize>,
    baselen: usize,
    modnamesz: usize,
    sort_idx: i32,
    dep_sort_idx: i32,
    idx: usize,
    users: u32,
    visited: bool,
    modname: Vec<u8>,
}

impl Mod {
    fn compressed_path(&self) -> &[u8] {
        match self.relpath {
            Some(r) => &self.path[r..],
            None => &self.path,
        }
    }
}

struct Sym {
    owner: Option<usize>,
    crc: u64,
}

struct Depmod {
    cfg: Cfg,
    ctx: Ctx,
    mods: Vec<Option<Mod>>,
    modules: Vec<usize>,
    by_uncrelpath: KHash<usize>,
    by_name: KHash<usize>,
    symbols: KHash<Sym>,
    show: bool,
    /// errno "que sobrou" (para o %m do aviso de versão inválida no Module.symvers)
    errno: i32,
}

/// fgets() com buffer de `size`: pedaços terminando em '\n' ou com size-1 bytes
fn fgets_chunks(data: &[u8], size: usize) -> Vec<&[u8]> {
    let mut v = Vec::new();
    let mut p = 0;
    while p < data.len() {
        let lim = (p + size - 1).min(data.len());
        let end = match data[p..lim].iter().position(|&c| c == b'\n') {
            Some(k) => p + k + 1,
            None => lim,
        };
        v.push(&data[p..end]);
        p = end;
    }
    v
}

fn read_all_fd(fd: i32) -> Vec<u8> {
    let mut v = Vec::new();
    let mut buf = vec![0u8; 65536];
    loop {
        let r = unsafe { libc::read(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
        if r <= 0 {
            if r < 0 && errno() == libc::EINTR {
                continue;
            }
            break;
        }
        v.extend_from_slice(&buf[..r as usize]);
    }
    v
}

/// dfdopen() do C: abre `filename` dentro de `dname`, com os mesmos avisos
fn dfd_read(dname: &[u8], filename: &str) -> Option<Vec<u8>> {
    let c = cs(dname);
    let dfd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY) };
    if dfd < 0 {
        twrn!("could not open directory ", dname, ": ", strerror(errno()), "\n");
        return None;
    }
    let f = cs(filename.as_bytes());
    let fd = unsafe { libc::openat(dfd, f.as_ptr(), libc::O_RDONLY) };
    let r = if fd < 0 {
        twrn!("could not open ", filename, " at ", dname, ": ", strerror(errno()), "\n");
        None
    } else {
        let v = read_all_fd(fd);
        unsafe { libc::close(fd) };
        Some(v)
    };
    unsafe { libc::close(dfd) };
    r
}

/// sscanf("%u") a partir de s[*i]: espaços, sinal, dígitos (strtoul e corte para 32 bits)
fn scan_u(s: &[u8], i: &mut usize) -> Option<u32> {
    let mut k = *i;
    while k < s.len() && is_space(s[k]) {
        k += 1;
    }
    let mut neg = false;
    if k < s.len() && (s[k] == b'+' || s[k] == b'-') {
        neg = s[k] == b'-';
        k += 1;
    }
    let st = k;
    let mut v: u64 = 0;
    let mut over = false;
    while k < s.len() && s[k].is_ascii_digit() {
        match v.checked_mul(10).and_then(|x| x.checked_add((s[k] - b'0') as u64)) {
            Some(x) => v = x,
            None => over = true,
        }
        k += 1;
    }
    if k == st {
        return None;
    }
    *i = k;
    let r = if over {
        u64::MAX
    } else if neg {
        v.wrapping_neg()
    } else {
        v
    };
    Some(r as u32)
}

/// sscanf(value, "PREFIX%u-%u") == 2
fn scan_major_minor(value: &[u8], prefix: &[u8]) -> Option<(u32, u32)> {
    if !value.starts_with(prefix) {
        return None;
    }
    let mut i = prefix.len();
    let a = scan_u(value, &mut i)?;
    if value.get(i) != Some(&b'-') {
        return None;
    }
    i += 1;
    let b = scan_u(value, &mut i)?;
    Some((a, b))
}

/// sscanf(version, "%u.%u") == 2
fn is_version_number(v: &[u8]) -> bool {
    let mut i = 0;
    if scan_u(v, &mut i).is_none() {
        return false;
    }
    if v.get(i) != Some(&b'.') {
        return false;
    }
    i += 1;
    scan_u(v, &mut i).is_some()
}

/// strtoull(s, &end, 16) exigindo *end == '\0'. `over` liga se houve estouro (errno = ERANGE).
fn strtoull16(s: &[u8], erange: &mut bool) -> Option<u64> {
    let mut i = 0;
    while i < s.len() && is_space(s[i]) {
        i += 1;
    }
    let mut neg = false;
    if i < s.len() && (s[i] == b'+' || s[i] == b'-') {
        neg = s[i] == b'-';
        i += 1;
    }
    if i + 1 < s.len() && s[i] == b'0' && (s[i + 1] | 0x20) == b'x' && s.get(i + 2).map_or(false, |c| c.is_ascii_hexdigit()) {
        i += 2;
    }
    let st = i;
    let mut v: u64 = 0;
    let mut over = false;
    while i < s.len() && s[i].is_ascii_hexdigit() {
        let d = (s[i] as char).to_digit(16).unwrap() as u64;
        match v.checked_mul(16).and_then(|x| x.checked_add(d)) {
            Some(x) => v = x,
            None => over = true,
        }
        i += 1;
    }
    if i == st {
        // sem conversão: end = s
        return if s.is_empty() { Some(0) } else { None };
    }
    if over {
        *erange = true;
    }
    if i != s.len() {
        return None;
    }
    Some(if over {
        u64::MAX
    } else if neg {
        v.wrapping_neg()
    } else {
        v
    })
}

impl Depmod {
    fn m(&self, i: usize) -> &Mod {
        self.mods[i].as_ref().unwrap()
    }
    fn mm(&mut self, i: usize) -> &mut Mod {
        self.mods[i].as_mut().unwrap()
    }

    fn module_add(&mut self, kid: ModId) -> Result<(), i32> {
        let modname = self.ctx.m(kid).name.clone();
        let path = self.ctx.m(kid).path.clone().unwrap_or_default();
        let lastslash = path.iter().rposition(|&c| c == b'/').unwrap_or(0);
        let dl = self.cfg.dirname.len();
        let relpath = if path.len() > dl && path.starts_with(&self.cfg.dirname) && path[dl] == b'/' { Some(dl + 1) } else { None };
        let modnamesz = modname.len() + 1;
        let uncrelpath = relpath.map(|r| {
            let len = lastslash - r + modnamesz + 3;
            let mut u: Vec<u8> = path[r..].iter().copied().take(len).collect();
            if let Some(z) = u.iter().position(|&c| c == 0) {
                u.truncate(z);
            }
            u
        });
        let id = self.mods.len();
        if !self.by_name.add_unique(modname.clone(), id) {
            terr!("hash_add_unique ", &modname, ": ", strerror(EEXIST), "\n");
            return Err(-EEXIST);
        }
        if let Some(u) = &uncrelpath {
            if !self.by_uncrelpath.add_unique(u.clone(), id) {
                terr!("hash_add_unique ", u, ": ", strerror(EEXIST), "\n");
                self.by_name.del(&modname);
                return Err(-EEXIST);
            }
        }
        self.mods.push(Some(Mod {
            kid: Some(kid),
            path,
            relpath,
            uncrelpath,
            info: Vec::new(),
            dep_syms: Vec::new(),
            deps: Vec::new(),
            baselen: lastslash,
            modnamesz,
            sort_idx: self.modules.len() as i32 + 1,
            dep_sort_idx: i32::MAX,
            idx: 0,
            users: 0,
            visited: false,
            modname,
        }));
        Ok(())
    }

    fn module_del(&mut self, i: usize) {
        let m = self.mods[i].take().unwrap();
        if let Some(u) = &m.uncrelpath {
            self.by_uncrelpath.del(u);
        }
        self.by_name.del(&m.modname);
        if let Some(k) = m.kid {
            self.ctx.unref(k);
        }
    }

    /// depmod_module_is_higher_priority(): o módulo que já existe ganha do novo?
    fn is_higher_priority(&self, mi: usize, baselen: usize, modnamelen: usize, newpath: &[u8]) -> bool {
        let cfg = &self.cfg;
        let m = self.m(mi);
        let newlen = baselen + modnamelen;
        let oldlen = m.baselen + m.modnamesz;
        let oldpath = &m.path;
        let dl = cfg.dirname.len();
        let (mut bprio, mut oldprio, mut newprio) = (-1i32, -1i32, -1i32);
        let relnew: Option<&[u8]> = if newpath.starts_with(&cfg.dirname) { Some(&newpath[(dl + 1).min(newpath.len())..]) } else { None };
        let relold: Option<&[u8]> = if oldpath.starts_with(&cfg.dirname) { Some(&oldpath[(dl + 1).min(oldpath.len())..]) } else { None };
        let relnewlen = if relnew.is_some() { newlen.wrapping_sub(dl + 1) } else { 0 };
        let reloldlen = if relold.is_some() { oldlen.wrapping_sub(dl + 1) } else { 0 };
        for ov in &cfg.overrides {
            if let Some(r) = relnew {
                if relnewlen == ov.len() && r.starts_with(ov) {
                    return false;
                }
            }
            if let Some(r) = relold {
                if reloldlen == ov.len() && r.starts_with(ov) {
                    return true;
                }
            }
        }
        let starts = |path: &[u8], plen: usize, pre: &[u8]| -> bool { plen > pre.len() && path.get(pre.len()) == Some(&b'/') && path.starts_with(pre) };
        let mut i = 0i32;
        for se in &cfg.searches {
            match se {
                SearchType::Builtin => bprio = i,
                SearchType::External => {
                    for ext in &cfg.externals {
                        if starts(newpath, newlen, ext) {
                            newprio = i;
                        }
                        if starts(oldpath, oldlen, ext) {
                            oldprio = i;
                        }
                        i += 1;
                    }
                }
                SearchType::Path(p) => {
                    let sl = p.len();
                    if relnew.map_or(false, |r| relnewlen > sl && r.get(sl) == Some(&b'/') && r.starts_with(p)) {
                        newprio = i;
                    } else if relold.map_or(false, |r| reloldlen > sl && r.get(sl) == Some(&b'/') && r.starts_with(p)) {
                        oldprio = i;
                    }
                }
            }
            i += 1;
        }
        if newprio < 0 {
            newprio = bprio;
        }
        if oldprio < 0 {
            oldprio = bprio;
        }
        newprio <= oldprio
    }

    fn search_file(&mut self, baselen: usize, path: &[u8]) -> Result<(), i32> {
        if !path_ends_with_kmod_ext(&path[baselen..]) {
            return Ok(());
        }
        let modname = match path_to_modname(path) {
            Some(m) => m,
            None => {
                terr!("could not get modname from path ", path, "\n");
                return Err(-EINVAL);
            }
        };
        if let Some(&mi) = self.by_name.find(&modname) {
            if self.is_higher_priority(mi, baselen, modname.len(), path) {
                return Ok(());
            }
            self.module_del(mi);
        }
        let kid = match self.ctx.new_from_path(path) {
            Ok(k) => k,
            Err(e) => {
                terr!("could not create module ", path, ": ", strerror(-e), "\n");
                return Err(e);
            }
        };
        if let Err(e) = self.module_add(kid) {
            terr!("could not add module ", path, ": ", strerror(-e), "\n");
            self.ctx.unref(kid);
            return Err(e);
        }
        Ok(())
    }

    fn should_exclude_dir(&self, name: &[u8]) -> bool {
        if name == b"." || name == b".." || name == b"build" || name == b"source" {
            return true;
        }
        self.cfg.excludes.iter().any(|e| e.as_slice() == name)
    }

    fn search_dir(&mut self, d: *mut libc::DIR, path: &mut Vec<u8>) -> i32 {
        let dfd = unsafe { libc::dirfd(d) };
        let baselen = path.len();
        let mut err = 0;
        loop {
            let de = unsafe { libc::readdir(d) };
            if de.is_null() {
                break;
            }
            let name = unsafe { std::ffi::CStr::from_ptr((*de).d_name.as_ptr()) }.to_bytes().to_vec();
            let dtype = unsafe { (*de).d_type };
            if self.should_exclude_dir(&name) {
                continue;
            }
            path.truncate(baselen);
            path.extend_from_slice(&name);
            let is_dir = if dtype == libc::DT_REG {
                false
            } else if dtype == libc::DT_DIR {
                true
            } else {
                let mut st: libc::stat = unsafe { std::mem::zeroed() };
                let cn = cs(&name);
                if unsafe { libc::fstatat(dfd, cn.as_ptr(), &mut st, 0) } < 0 {
                    terr!("fstatat(", dfd, ", ", &name, "): ", strerror(errno()), "\n");
                    continue;
                }
                match st.st_mode & libc::S_IFMT {
                    libc::S_IFREG => false,
                    libc::S_IFDIR => true,
                    t => {
                        terr!("unsupported file type ", &*path, ": ", format!("{:o}", t), "\n");
                        continue;
                    }
                }
            };
            if is_dir {
                let cn = cs(&name);
                let fd = unsafe { libc::openat(dfd, cn.as_ptr(), libc::O_RDONLY) };
                if fd < 0 {
                    terr!("openat(", dfd, ", ", &name, ", O_RDONLY): ", strerror(errno()), "\n");
                    continue;
                }
                let sub = unsafe { libc::fdopendir(fd) };
                if sub.is_null() {
                    terr!("fdopendir(", fd, "): ", strerror(errno()), "\n");
                    unsafe { libc::close(fd) };
                    continue;
                }
                path.push(b'/');
                err = self.search_dir(sub, path);
                unsafe { libc::closedir(sub) };
            } else {
                let p = path.clone();
                err = match self.search_file(baselen, &p) {
                    Ok(()) => 0,
                    Err(e) => e,
                };
            }
            if err < 0 {
                path.truncate(baselen + name.len());
                terr!("failed ", &*path, ": ", strerror(-err), "\n");
                err = 0;
            }
        }
        path.truncate(baselen);
        err
    }

    fn search_path(&mut self, path: &[u8]) -> i32 {
        let c = cs(path);
        let d = unsafe { libc::opendir(c.as_ptr()) };
        if d.is_null() {
            let e = errno();
            terr!("could not open directory ", path, ": ", strerror(e), "\n");
            return -e;
        }
        let mut p = fmtb!(path, "/");
        let err = self.search_dir(d, &mut p);
        unsafe { libc::closedir(d) };
        err
    }

    fn modules_search(&mut self) -> i32 {
        let dn = self.cfg.dirname.clone();
        let err = self.search_path(&dn);
        if err < 0 {
            return err;
        }
        for ext in self.cfg.externals.clone() {
            self.search_path(&ext);
        }
        0
    }

    fn build_array(&mut self) {
        let ids: Vec<usize> = self.by_name.iter().map(|(_, &v)| v).collect();
        for id in ids {
            let n = self.modules.len();
            self.mm(id).idx = n;
            self.modules.push(id);
        }
    }

    /// depmod_modules_sort(): ordem do modules.order (os que não estão nele vão pro fim)
    fn modules_sort(&mut self) {
        let data = match dfd_read(&self.cfg.dirname, "modules.order") {
            Some(d) => d,
            None => return,
        };
        let chunks = fgets_chunks(&data, PATH_MAX);
        let mut idx: u32 = 0;
        for ch in &chunks {
            let l = cstr(ch);
            idx += 1;
            if l.is_empty() {
                continue;
            }
            if l[l.len() - 1] != b'\n' {
                terr!(&self.cfg.dirname, "/modules.order:", idx, " corrupted line misses '\\n'\n");
                return;
            }
        }
        let total = idx + 1;
        idx = 0;
        for ch in &chunks {
            let l = cstr(ch);
            idx += 1;
            if l.is_empty() {
                continue;
            }
            let key = &l[..l.len() - 1];
            if let Some(&mi) = self.by_uncrelpath.find(key) {
                self.mm(mi).sort_idx = idx.wrapping_sub(total) as i32;
            }
        }
        // o qsort da glibc 2.39 é um mergesort estável
        let mut mods = std::mem::take(&mut self.modules);
        mods.sort_by_key(|&i| self.m(i).sort_idx);
        for (k, &i) in mods.iter().enumerate() {
            self.mm(i).idx = k;
        }
        self.modules = mods;
    }

    fn symbol_add(&mut self, name: &[u8], prefix_skipped: bool, crc: u64, owner: Option<usize>) {
        let mut n = name;
        if !prefix_skipped && !n.is_empty() && n[0] == self.cfg.sym_prefix {
            n = &n[1..];
        }
        self.symbols.add(n.to_vec(), Sym { owner, crc });
    }

    fn symbol_find(&self, name: &[u8]) -> Option<(&Vec<u8>, &Sym)> {
        let mut n = name;
        if n.first() == Some(&b'.') {
            n = &n[1..];
        }
        if !n.is_empty() && n[0] == self.cfg.sym_prefix {
            n = &n[1..];
        }
        self.symbols.find_kv(n)
    }

    /// kmod_module_get_symbols()/get_dependency_symbols(): lista ou -errno
    fn elf_list(&mut self, kid: ModId, f: impl Fn(&Elf) -> Result<Vec<ModVersion>, i32>) -> Result<Vec<ModVersion>, i32> {
        if let Err(e) = self.ctx.get_elf(kid) {
            // carga que falhou deixa errno = -EINVAL: o C devolve +22 e segue sem lista
            return if -e >= 0 { Ok(Vec::new()) } else { Err(-e) };
        }
        let elf = Elf::new(self.ctx.elf_data(kid)).unwrap();
        f(&elf).map_err(|e| -e)
    }

    fn load_modules(&mut self) {
        for k in 0..self.modules.len() {
            let mi = self.modules[k];
            let kid = self.m(mi).kid.unwrap();
            match self.elf_list(kid, |e| e.symbols()) {
                Err(e) => {
                    if e != -ENODATA {
                        let p = self.m(mi).path.clone();
                        terr!("failed to load symbols from ", &p, ": ", strerror(-e), "\n");
                    }
                }
                Ok(list) => {
                    for s in list {
                        self.symbol_add(&s.symbol, false, s.crc, Some(mi));
                    }
                }
            }
            // só "alias" e "softdep" são usados nas saídas: o resto (e a assinatura) nem é guardado,
            // para o pico de memória não passar o do C
            let mut info = crate::modinfo::get_info_x(&mut self.ctx, kid, false).unwrap_or_default();
            info.retain(|(k, _)| matches!(cstr(k), b"alias" | b"softdep") || (cfg!(feature = "kmod34") && cstr(k) == b"weakdep"));
            info.shrink_to_fit();
            let mut ds = self.elf_list(kid, |e| e.dependency_symbols()).unwrap_or_default();
            ds.shrink_to_fit();
            self.ctx.unref(kid);
            let m = self.mm(mi);
            m.info = info;
            m.dep_syms = ds;
            m.kid = None;
        }
    }

    fn load_dependencies(&mut self) {
        let (print_unknown, check_symvers) = (self.cfg.print_unknown, self.cfg.check_symvers);
        for k in 0..self.modules.len() {
            let mi = self.modules[k];
            let ds = std::mem::take(&mut self.mm(mi).dep_syms);
            for s in &ds {
                let is_weak = s.bind == SYM_WEAK;
                let (sname, owner, scrc) = match self.symbol_find(&s.symbol) {
                    None => {
                        if print_unknown && !is_weak {
                            twrn!(&self.m(mi).path, " needs unknown symbol ", &s.symbol, "\n");
                        }
                        continue;
                    }
                    Some((n, sym)) => (n.clone(), sym.owner, sym.crc),
                };
                if check_symvers && scrc != s.crc && !is_weak && print_unknown {
                    twrn!(&self.m(mi).path, " disagrees about version of symbol ", &s.symbol, "\n");
                }
                // mod_add_dependency()
                let Some(o) = owner else { continue };
                if self.m(mi).deps.contains(&o) {
                    continue;
                }
                self.mm(mi).deps.push(o);
                self.mm(o).users += 1;
                if self.show {
                    out(&fmtb!(&self.m(mi).path, " needs \"", &sname, "\": ", &self.m(o).path, "\n"));
                    flush();
                }
            }
        }
    }

    /// depmod_report_cycles(): mesmo percurso (e mesmas falhas) do C
    fn report_cycles(&mut self, users: &[u32]) {
        let n = self.modules.len();
        let mut roots: Vec<usize> = Vec::new();
        for i in 0..n {
            if users[i] == 0 {
                continue;
            }
            roots.push(self.modules[i]);
        }
        let stack_size = roots.len();
        let mut loop_set: KHash<()> = KHash::new(16);
        while !roots.is_empty() {
            let root = roots.remove(0);
            // vértices: (módulo, pai)
            let mut verts: Vec<(usize, Option<usize>)> = vec![(root, None)];
            let mut stack: Vec<usize> = vec![0];
            while let Some(v) = stack.pop() {
                let m = verts[v].0;
                if self.m(m).visited && m == root {
                    // depmod_report_one_cycle()
                    let mut chain = Vec::new();
                    let mut p = verts[v].1;
                    while let Some(pv) = p {
                        chain.push(verts[pv].0);
                        loop_set.add(self.m(verts[pv].0).modname.clone(), ());
                        p = verts[pv].1;
                    }
                    let mut buf = Vec::new();
                    for &cm in chain.iter().rev() {
                        buf.extend_from_slice(&self.m(cm).modname);
                        buf.extend_from_slice(b" -> ");
                        if let Some(k) = roots.iter().position(|&r| r == cm) {
                            roots.remove(k);
                        }
                    }
                    buf.extend_from_slice(&self.m(m).modname);
                    terr!("Cycle detected: ", &buf, "\n");
                    continue;
                }
                self.mm(m).visited = true;
                if self.m(m).deps.is_empty() {
                    if let Some(k) = roots.iter().position(|&r| r == m) {
                        roots.remove(k);
                    }
                    continue;
                }
                for d in self.m(m).deps.clone() {
                    let nv = verts.len();
                    verts.push((d, Some(v)));
                    if stack.len() >= stack_size {
                        flush();
                        assert_fail("../tools/depmod.c", 1856, "depmod_report_cycles_from_root", "is < stack_size");
                    }
                    stack.push(nv);
                }
            }
        }
        terr!("Found ", loop_set.count() as i32, " modules in dependency cycles!\n");
    }

    /// ordenação topológica (quem não tem usuários sai primeiro)
    fn calculate_dependencies(&mut self) -> i32 {
        let n = self.modules.len();
        let mut users: Vec<u32> = Vec::with_capacity(n);
        let mut roots: Vec<usize> = Vec::new();
        for i in 0..n {
            let u = self.m(self.modules[i]).users;
            users.push(u);
            if u == 0 {
                roots.push(i);
            }
        }
        let mut n_sorted = 0;
        while let Some(src_idx) = roots.pop() {
            let src = self.modules[src_idx];
            self.mm(src).dep_sort_idx = n_sorted;
            n_sorted += 1;
            for k in 0..self.m(src).deps.len() {
                let dst = self.m(src).deps[k];
                let di = self.m(dst).idx;
                users[di] -= 1;
                if users[di] == 0 {
                    roots.push(di);
                }
            }
        }
        if (n_sorted as usize) < n {
            self.report_cycles(&users);
            return -EINVAL;
        }
        for k in 0..n {
            let mi = self.modules[k];
            if self.m(mi).deps.len() > 1 {
                let mut d = std::mem::take(&mut self.mm(mi).deps);
                d.sort_by_key(|&x| self.m(x).dep_sort_idx);
                self.mm(mi).deps = d;
            }
        }
        0
    }

    /// mod_get_all_sorted_dependencies(): fecho transitivo ordenado por dep_sort_idx
    fn all_sorted_deps(&self, mi: usize, seen: &mut [bool]) -> Vec<usize> {
        let mut res = Vec::new();
        let mut stack: Vec<usize> = self.m(mi).deps.clone();
        while let Some(d) = stack.pop() {
            if seen[d] {
                continue;
            }
            seen[d] = true;
            res.push(d);
            for &x in &self.m(d).deps {
                if !seen[x] {
                    stack.push(x);
                }
            }
        }
        for &d in &res {
            seen[d] = false;
        }
        res.sort_by_key(|&x| self.m(x).dep_sort_idx);
        res
    }

    // ------------------------------------------------------------ saídas

    fn output_deps(&self, o: &mut Vec<u8>) {
        let mut seen = vec![false; self.mods.len()];
        for &mi in &self.modules {
            let m = self.m(mi);
            o.extend_from_slice(m.compressed_path());
            o.push(b':');
            if !m.deps.is_empty() {
                for d in self.all_sorted_deps(mi, &mut seen) {
                    o.push(b' ');
                    o.extend_from_slice(self.m(d).compressed_path());
                }
            }
            o.push(b'\n');
        }
    }

    fn output_deps_bin(&self, o: &mut Vec<u8>) {
        let mut idx = ITree::new();
        let mut seen = vec![false; self.mods.len()];
        let mut line = Vec::new();
        for &mi in &self.modules {
            let m = self.m(mi);
            line.clear();
            line.extend_from_slice(m.compressed_path());
            line.push(b':');
            for d in self.all_sorted_deps(mi, &mut seen) {
                line.push(b' ');
                line.extend_from_slice(self.m(d).compressed_path());
            }
            let dup = idx.insert(&m.modname, cstr(&line), m.idx as u32);
            if dup && self.cfg.warn_dups {
                twrn!("duplicate module deps:\n", cstr(&line), "\n");
            }
        }
        idx.write(o);
    }

    fn output_aliases(&self, o: &mut Vec<u8>) {
        o.extend_from_slice(b"# Aliases extracted from modules themselves.\n");
        for &mi in &self.modules {
            let m = self.m(mi);
            for (k, v) in &m.info {
                if cstr(k) == b"alias" {
                    o.extend_from_slice(&fmtb!("alias ", cstr(v), " ", &m.modname, "\n"));
                }
            }
        }
    }

    fn output_aliases_bin(&self, o: &mut Vec<u8>) {
        let mut idx = ITree::new();
        for &mi in &self.modules {
            let m = self.m(mi);
            for (k, v) in &m.info {
                if cstr(k) != b"alias" {
                    continue;
                }
                let v = cstr(v);
                let alias = match alias_normalize(v) {
                    Ok(a) => a,
                    Err(()) => {
                        twrn!("Unmatched bracket in ", v, "\n");
                        continue;
                    }
                };
                let dup = idx.insert(&alias, &m.modname, m.idx as u32);
                if dup && self.cfg.warn_dups {
                    twrn!("duplicate module alias:\n", &alias, " ", &m.modname, "\n");
                }
            }
        }
        idx.write(o);
    }

    /// kmod 33+: modules.weakdep
    fn output_weakdeps(&self, o: &mut Vec<u8>) {
        o.extend_from_slice(b"# Weak dependencies extracted from modules themselves.\n");
        for &mi in &self.modules {
            let m = self.m(mi);
            for (k, v) in &m.info {
                if cstr(k) == b"weakdep" {
                    o.extend_from_slice(&fmtb!("weakdep ", &m.modname, " ", cstr(v), "\n"));
                }
            }
        }
    }

    fn output_softdeps(&self, o: &mut Vec<u8>) {
        o.extend_from_slice(b"# Soft dependencies extracted from modules themselves.\n");
        for &mi in &self.modules {
            let m = self.m(mi);
            for (k, v) in &m.info {
                if cstr(k) == b"softdep" {
                    o.extend_from_slice(&fmtb!("softdep ", &m.modname, " ", cstr(v), "\n"));
                }
            }
        }
    }

    fn output_symbols(&self, o: &mut Vec<u8>) {
        o.extend_from_slice(b"# Aliases for symbols, used by symbol_request().\n");
        for (name, s) in self.symbols.iter() {
            if let Some(ow) = s.owner {
                o.extend_from_slice(&fmtb!("alias symbol:", name, " ", &self.m(ow).modname, "\n"));
            }
        }
    }

    fn output_symbols_bin(&self, o: &mut Vec<u8>) {
        let mut idx = ITree::new();
        let mut alias = b"symbol:".to_vec();
        for (name, s) in self.symbols.iter() {
            let Some(ow) = s.owner else { continue };
            alias.truncate(7);
            alias.extend_from_slice(name);
            let m = self.m(ow);
            let dup = idx.insert(&alias, &m.modname, m.idx as u32);
            if dup && self.cfg.warn_dups {
                twrn!("duplicate module syms:\n", &alias, " ", &m.modname, "\n");
            }
        }
        idx.write(o);
    }

    fn output_builtin_bin(&self, o: &mut Vec<u8>) {
        let data = match dfd_read(&self.cfg.dirname, "modules.builtin") {
            Some(d) => d,
            None => return,
        };
        let mut idx = ITree::new();
        let mut modname: Vec<u8> = Vec::new();
        for ch in fgets_chunks(&data, PATH_MAX) {
            let line = cstr(ch);
            if !line.first().map_or(false, |c| c.is_ascii_alphabetic()) {
                terr!("Invalid modules.builtin line: ", line, "\n");
                continue;
            }
            // path_to_modname() que falha deixa o buffer como estava
            if let Some(m) = path_to_modname(line) {
                modname = m;
            }
            idx.insert(&modname, b"", 0);
        }
        idx.write(o);
    }

    fn output_builtin_alias_bin(&self, o: &mut Vec<u8>) {
        let data = match dfd_read(&self.cfg.dirname, "modules.builtin.modinfo") {
            Some(d) => d,
            None => return,
        };
        let mut idx = ITree::new();
        // leitura como fgetc(): `p` anda, `eof` liga quando passa do fim
        let mut p = 0usize;
        let mut eof = false;
        let mut modname = Vec::new();
        let mut value = Vec::new();
        while !eof {
            let mut g = || {
                if p < data.len() {
                    p += 1;
                    Some(data[p - 1])
                } else {
                    eof = true;
                    None
                }
            };
            if flush_to(&mut g, b'.', &mut modname) == 0 {
                continue;
            }
            flush_to(&mut g, b'=', &mut value);
            if value != b"alias" {
                // flush_stream(in, '\0')
                while let Some(c) = g() {
                    if c == 0 {
                        break;
                    }
                }
                continue;
            }
            if flush_to(&mut g, 0, &mut value) == 0 {
                continue;
            }
            let alias = match alias_normalize(&value) {
                Ok(a) => a,
                Err(()) => {
                    twrn!("Unmatched bracket in ", &value, "\n");
                    continue;
                }
            };
            idx.insert(&alias, &modname, 0);
        }
        idx.write(o);
    }

    fn output_devname(&self, o: &mut Vec<u8>) {
        let mut empty = true;
        for &mi in &self.modules {
            let m = self.m(mi);
            let mut devname: Option<&[u8]> = None;
            let mut typ = 0u8;
            let (mut major, mut minor) = (0u32, 0u32);
            for (k, v) in &m.info {
                if cstr(k) != b"alias" {
                    continue;
                }
                let v = cstr(v);
                if v.starts_with(b"devname:") {
                    devname = Some(&v[8..]);
                } else if let Some((a, b)) = scan_major_minor(v, b"char-major-") {
                    typ = b'c';
                    major = a;
                    minor = b;
                } else if let Some((a, b)) = scan_major_minor(v, b"block-major-") {
                    typ = b'b';
                    major = a;
                    minor = b;
                }
                if typ != 0 && devname.is_some() {
                    break;
                }
            }
            if let Some(dn) = devname {
                if typ != 0 {
                    if empty {
                        o.extend_from_slice(b"# Device nodes to trigger on-demand module loading.\n");
                        empty = false;
                    }
                    o.extend_from_slice(&fmtb!(&m.modname, " ", dn, " ", typ, major, ":", minor, "\n"));
                } else {
                    terr!("Module '", &m.modname, "' has devname (", dn, ") but lacks major and minor information. Ignoring.\n");
                }
            }
        }
    }

    fn output(&self, to_stdout: bool) -> i32 {
        // (nome, qual saída); o kmod 34 tem modules.weakdep depois do softdep
        const NAMES: &[(&str, u8)] = &[
            ("modules.dep", 0),
            ("modules.dep.bin", 1),
            ("modules.alias", 2),
            ("modules.alias.bin", 3),
            ("modules.softdep", 4),
            #[cfg(feature = "kmod34")]
            ("modules.weakdep", 10),
            ("modules.symbols", 5),
            ("modules.symbols.bin", 6),
            ("modules.builtin.bin", 7),
            ("modules.builtin.alias.bin", 8),
            ("modules.devname", 9),
        ];
        let dname = &self.cfg.outdirname;
        let mut dfd = -1;
        if !to_stdout {
            use std::os::unix::fs::DirBuilderExt;
            if let Err(e) = std::fs::DirBuilder::new().recursive(true).mode(0o755).create(osp(dname)) {
                tcrit!("could not create directory ", dname, ": ", strerror(e.raw_os_error().unwrap_or(0)), "\n");
                return -1;
            }
            let c = cs(dname);
            dfd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY) };
            if dfd < 0 {
                tcrit!("could not open directory ", dname, ": ", strerror(errno()), "\n");
                return -1;
            }
        }
        let mut tv: libc::timeval = unsafe { std::mem::zeroed() };
        unsafe { libc::gettimeofday(&mut tv, std::ptr::null_mut()) };
        let pid = unsafe { libc::getpid() };
        let mut err = 0;
        let mut buf: Vec<u8> = Vec::with_capacity(1 << 20);
        for &(name, k) in NAMES.iter() {
            buf.clear();
            let tmp = format!("{}.{}.{}.{}", name, pid, tv.tv_usec, tv.tv_sec);
            let mut fd = -1;
            if !to_stdout {
                let ct = cs(tmp.as_bytes());
                let flags = libc::O_CREAT | libc::O_EXCL | libc::O_WRONLY;
                fd = unsafe { libc::openat(dfd, ct.as_ptr(), flags, 0o644) };
                if fd < 0 {
                    terr!("openat(", dname, ", ", tmp.as_str(), ", ", format!("{:o}", flags), ", ", format!("{:o}", 0o644), "): ", strerror(errno()), "\n");
                    continue;
                }
            }
            // no -n os índices .bin não são escritos
            let bin = matches!(k, 1 | 3 | 6 | 7 | 8);
            if !(to_stdout && bin) {
                match k {
                    0 => self.output_deps(&mut buf),
                    1 => self.output_deps_bin(&mut buf),
                    2 => self.output_aliases(&mut buf),
                    3 => self.output_aliases_bin(&mut buf),
                    4 => self.output_softdeps(&mut buf),
                    10 => self.output_weakdeps(&mut buf),
                    5 => self.output_symbols(&mut buf),
                    6 => self.output_symbols_bin(&mut buf),
                    7 => self.output_builtin_bin(&mut buf),
                    8 => self.output_builtin_alias_bin(&mut buf),
                    _ => self.output_devname(&mut buf),
                }
            }
            if to_stdout {
                out(&buf);
                continue;
            }
            let mut ferr = false;
            let mut w: &[u8] = &buf;
            while !w.is_empty() {
                let r = unsafe { libc::write(fd, w.as_ptr() as *const libc::c_void, w.len()) };
                if r < 0 {
                    if errno() == libc::EINTR {
                        continue;
                    }
                    ferr = true;
                    break;
                }
                w = &w[r as usize..];
            }
            if unsafe { libc::close(fd) } != 0 {
                ferr = true;
            }
            let ct = cs(tmp.as_bytes());
            let cn = cs(name.as_bytes());
            if unsafe { libc::renameat(dfd, ct.as_ptr(), dfd, cn.as_ptr()) } != 0 {
                tcrit!("renameat(", dname, ", ", tmp.as_str(), ", ", dname, ", ", name, "): ", strerror(errno()), "\n");
                err = -1;
                break;
            }
            if ferr {
                err = -libc::ENOSPC;
                terr!("Could not create index '", name, "'. Output is truncated: ", strerror(-err), "\n");
                break;
            }
        }
        if dfd >= 0 {
            unsafe { libc::close(dfd) };
        }
        err
    }

    fn add_fake_syms(&mut self) {
        self.symbol_add(b"__this_module", true, 0, None);
        self.symbol_add(b"_GLOBAL_OFFSET_TABLE_", true, 0, None);
        if self.symbol_find(b"TOC.").is_none() {
            self.symbol_add(b"TOC.", true, 0, None);
        }
    }

    fn load_symvers(&mut self, filename: &[u8]) -> Result<(), i32> {
        let data = read_file(filename).map_err(|e| -e.raw_os_error().unwrap_or(0))?;
        let mut linenum = 0u32;
        for ch in fgets_chunks(&data, 10240) {
            linenum += 1;
            let line = cstr(ch);
            let mut sp = 0;
            let ver = strtok(line, &mut sp, b" \t");
            let sym = strtok(line, &mut sp, b" \t");
            let wh = strtok(line, &mut sp, b" \t");
            let (Some(ver), Some(sym), Some(wh)) = (ver, sym, wh) else { continue };
            if wh != b"vmlinux" {
                continue;
            }
            let mut erange = false;
            let r = strtoull16(ver, &mut erange);
            if erange {
                self.errno = libc::ERANGE;
            }
            match r {
                Some(crc) => self.symbol_add(sym, false, crc, None),
                None => {
                    // o %m do C mostra o errno que sobrou de chamadas anteriores
                    terr!(filename, ":", linenum, " Invalid symbol version ", ver, ": ", strerror(self.errno), "\n");
                }
            }
        }
        self.add_fake_syms();
        Ok(())
    }

    fn load_system_map(&mut self, filename: &[u8]) -> Result<(), i32> {
        let data = read_file(filename).map_err(|e| -e.raw_os_error().unwrap_or(0))?;
        let mut linenum = 0u32;
        for ch in fgets_chunks(&data, 10240) {
            linenum += 1;
            let line = cstr(ch);
            let p1 = line.iter().position(|&c| c == b' ');
            let p2 = p1.and_then(|a| line[a + 1..].iter().position(|&c| c == b' ').map(|b| a + 1 + b + 1));
            let Some(mut p) = p2 else {
                terr!(filename, ":", linenum, ": invalid line: ", line, "\n");
                continue;
            };
            if p < line.len() && line[p] == self.cfg.sym_prefix {
                p += 1;
            }
            let rest = &line[p..];
            if !rest.starts_with(b"__ksymtab_") {
                continue;
            }
            let mut s = &rest[10..];
            if let Some(e) = s.iter().position(|&c| c == b'\n') {
                s = &s[..e];
            }
            let s = s.to_vec();
            self.symbol_add(&s, true, 0, None);
        }
        self.add_fake_syms();
        Ok(())
    }
}

/// flush_stream_to(): lê até `endchar`, '\0', EOF ou PATH_MAX bytes; devolve o tamanho
/// só se parou em `endchar` (senão 0 e `dst` vazio, como o "dst[0] = '\0'" do chamador)
fn flush_to(getc: &mut dyn FnMut() -> Option<u8>, endchar: u8, dst: &mut Vec<u8>) -> usize {
    dst.clear();
    let mut c;
    loop {
        c = getc();
        match c {
            Some(x) if x != endchar && x != 0 && dst.len() < PATH_MAX => dst.push(x),
            _ => break,
        }
    }
    let mut i = dst.len();
    if i == PATH_MAX {
        twrn!("Could not flush stream: ", libc::ENOSPC, ". Partial content: ", &*dst, "\n");
        i -= 1;
        dst.truncate(i);
    }
    if c == Some(endchar) {
        i
    } else {
        dst.clear();
        0
    }
}

// ------------------------------------------------------------------ -A (está atualizado?)

/// depfile_up_to_date_dir(): 1 atualizado, 0 desatualizado. `path` faz o papel do buffer do C
/// (inclusive com o "resto" que fica nele de entradas anteriores, que aparece em mensagens).
fn up_to_date_dir(d: *mut libc::DIR, mtime: i64, path: &mut Vec<u8>, baselen: usize) -> i32 {
    let dfd = unsafe { libc::dirfd(d) };
    let mut err = 1;
    loop {
        let de = unsafe { libc::readdir(d) };
        if de.is_null() {
            break;
        }
        let name = unsafe { std::ffi::CStr::from_ptr((*de).d_name.as_ptr()) }.to_bytes().to_vec();
        if name == b"." || name == b".." || name == b"build" || name == b"source" {
            continue;
        }
        let namelen = name.len();
        if baselen + namelen + 2 >= PATH_MAX {
            path.truncate(baselen);
            terr!("path is too long ", &*path, &name, "\n");
            continue;
        }
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        let cn = cs(&name);
        if unsafe { libc::fstatat(dfd, cn.as_ptr(), &mut st, 0) } < 0 {
            terr!("fstatat(", dfd, ", ", &name, "): ", strerror(errno()), "\n");
            continue;
        }
        match st.st_mode & libc::S_IFMT {
            libc::S_IFDIR => {
                path.truncate(baselen);
                path.extend_from_slice(&name);
                if baselen + namelen + 2 + 255 >= PATH_MAX {
                    terr!("directory path is too long ", &*path, "\n");
                    continue;
                }
                let fd = unsafe { libc::openat(dfd, cn.as_ptr(), libc::O_RDONLY) };
                if fd < 0 {
                    terr!("openat(", dfd, ", ", &name, ", O_RDONLY): ", strerror(errno()), "\n");
                    continue;
                }
                let sub = unsafe { libc::fdopendir(fd) };
                if sub.is_null() {
                    terr!("fdopendir(", fd, "): ", strerror(errno()), "\n");
                    unsafe { libc::close(fd) };
                    continue;
                }
                path.push(b'/');
                err = up_to_date_dir(sub, mtime, path, baselen + namelen + 1);
                unsafe { libc::closedir(sub) };
            }
            libc::S_IFREG => {
                if !path_ends_with_kmod_ext(&name) {
                    continue;
                }
                path.truncate(baselen);
                path.extend_from_slice(&name);
                err = (st.st_mtime <= mtime) as i32;
            }
            t => {
                terr!("unsupported file type ", &*path, ": ", format!("{:o}", t), "\n");
                continue;
            }
        }
        if err == 0 {
            break;
        }
    }
    err
}

fn up_to_date(dirname: &[u8]) -> i32 {
    let c = cs(dirname);
    let d = unsafe { libc::opendir(c.as_ptr()) };
    if d.is_null() {
        let e = errno();
        terr!("could not open directory ", dirname, ": ", strerror(e), "\n");
        return -e;
    }
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe { libc::fstatat(libc::dirfd(d), b"modules.dep\0".as_ptr() as *const libc::c_char, &mut st, 0) } != 0 {
        let e = errno();
        terr!("could not fstatat(", dirname, ", modules.dep): ", strerror(e), "\n");
        unsafe { libc::closedir(d) };
        return -e;
    }
    let mut path = fmtb!(dirname, "/");
    let bl = path.len();
    let r = up_to_date_dir(d, st.st_mtime, &mut path, bl);
    unsafe { libc::closedir(d) };
    r
}

// ------------------------------------------------------------------ main

pub fn main(args: &[&[u8]]) -> i32 {
    // -vv ou mais: o C mostra endereços de memória nas mensagens; isso fica com ele.
    // Primeira passada, sem imprimir nada, só para contar os -v.
    {
        let mut v = DEFAULT_VERBOSE;
        let mut g = Getopt::new(args, SHORT, LONG);
        g.quiet = true;
        while let Some(ev) = g.next() {
            match ev {
                Ev::Err => break,
                Ev::Opt(c, a) => {
                    if c == b'v' as i32 {
                        v += 1;
                    } else if c == b'h' as i32 || c == b'V' as i32 {
                        break;
                    } else if c == b'P' as i32 && a.as_ref().map_or(false, |a| cstr(a).len() > 1) {
                        break;
                    }
                }
            }
        }
        if v >= LOG_INFO {
            crate::passthrough(args);
        }
    }

    let mut cfg = Cfg::default();
    let mut verbose = DEFAULT_VERBOSE;
    let (mut all, mut maybe_all, mut to_stdout) = (false, false, false);
    let mut root: Option<Vec<u8>> = None;
    let mut out_root: Option<Vec<u8>> = None;
    let mut config_paths: Option<Vec<Vec<u8>>> = None;
    let mut system_map: Option<Vec<u8>> = None;
    let mut symvers: Option<Vec<u8>> = None;
    // kmod 34: -m/--moduledir (sempre relativo à raiz)
    let mut moddir: Vec<u8> = crate::ctx::MODULE_DIRECTORY.as_bytes().to_vec();
    let mut g = Getopt::new(args, SHORT, LONG);
    while let Some(ev) = g.next() {
        let (c, a) = match ev {
            Ev::Err => return 1,
            Ev::Opt(c, a) => (c, a.map(|x| cstr(&x).to_vec())),
        };
        match c {
            L_UNRES => twrn!("Ignored deprecated option --unresolved-error\n"),
            L_QUIET => twrn!("Ignored deprecated option --quiet\n"),
            L_ROOT => twrn!("Ignored deprecated option --root\n"),
            L_MAP => twrn!("Ignored deprecated option --map\n"),
            _ => match c as u8 {
                b'a' => all = true,
                b'A' => maybe_all = true,
                b'b' => {
                    let a = a.unwrap();
                    root = path_make_absolute_cwd(&a);
                    if root.is_none() && cfg!(feature = "kmod34") {
                        terr!("invalid image path ", &a, "\n");
                        return 1;
                    }
                }
                b'o' => {
                    let a = a.unwrap();
                    out_root = path_make_absolute_cwd(&a);
                    if out_root.is_none() && cfg!(feature = "kmod34") {
                        terr!("invalid output directory ", &a, "\n");
                        return 1;
                    }
                }
                b'm' if cfg!(feature = "kmod34") => moddir = a.unwrap(),
                b'C' => config_paths.get_or_insert_with(Vec::new).push(a.unwrap()),
                b'E' => {
                    symvers = a;
                    cfg.check_symvers = true;
                }
                b'F' => system_map = a,
                b'e' => cfg.print_unknown = true,
                b'v' => verbose += 1,
                b'n' => to_stdout = true,
                b'P' => {
                    let a = a.unwrap();
                    if a.len() > 1 {
                        tcrit!("-P only takes a single char\n");
                        return 1;
                    }
                    cfg.sym_prefix = a.first().copied().unwrap_or(0);
                }
                b'w' => cfg.warn_dups = true,
                b'u' | b'q' | b'r' | b'm' => twrn!("Ignored deprecated option -", c as u8, "\n"),
                b'h' => {
                    help();
                    return 0;
                }
                b'V' => {
                    crate::modinfo::print_version();
                    return 0;
                }
                _ => return 1,
            },
        }
    }
    let rest = g.rest();
    let mut optind = 0;
    if optind < rest.len() {
        let v = cstr(&rest[0]);
        if !is_version_number(v) {
            terr!("Bad version passed ", v, "\n");
            return 1;
        }
        cfg.kversion = v.to_vec();
        optind += 1;
    } else {
        let mut u: libc::utsname = unsafe { std::mem::zeroed() };
        unsafe { libc::uname(&mut u) };
        cfg.kversion = unsafe { std::ffi::CStr::from_ptr(u.release.as_ptr()) }.to_bytes().to_vec();
    }
    if cfg!(feature = "kmod34") {
        // "%s/%s/%s" com a pasta dos módulos sem as barras do começo; caminho longo demais é erro
        let md: &[u8] = {
            let k = moddir.iter().position(|&c| c != b'/').unwrap_or(moddir.len());
            &moddir[k..]
        };
        let r = root.as_deref().unwrap_or(b"");
        let dn = fmtb!(r, "/", md, "/", &cfg.kversion);
        if dn.len() >= PATH_MAX {
            terr!("Bad directory ", r, "/", md, "/", &cfg.kversion, ": path too long\n");
            return 1;
        }
        let o = out_root.as_deref().or(root.as_deref()).unwrap_or(b"");
        let odn = fmtb!(o, "/", md, "/", &cfg.kversion);
        if odn.len() >= PATH_MAX {
            terr!("Bad directory ", o, "/", md, "/", &cfg.kversion, ": path too long\n");
            return 1;
        }
        cfg.dirname = dn;
        cfg.outdirname = odn;
    } else {
        let mut dn = fmtb!(root.as_deref().unwrap_or(b""), crate::ctx::MODULE_DIRECTORY, "/", &cfg.kversion);
        dn.truncate(PATH_MAX - 1);
        cfg.dirname = dn;
        let mut odn = fmtb!(out_root.as_deref().or(root.as_deref()).unwrap_or(b""), crate::ctx::MODULE_DIRECTORY, "/", &cfg.kversion);
        odn.truncate(PATH_MAX - 1);
        cfg.outdirname = odn;
    }
    if optind == rest.len() {
        all = true;
    }
    if maybe_all {
        if to_stdout {
            return 0;
        }
        if up_to_date(&cfg.dirname) == 1 {
            return 0;
        }
        all = true;
    }
    let ctx = match Ctx::new(Some(&cfg.dirname), Some(&[])) {
        Some(c) => c,
        None => {
            tcrit!("kmod_new(\"", &cfg.dirname, "\", {NULL}) failed: ", strerror(errno()), "\n");
            return 1;
        }
    };
    let errno_now = errno();
    ctx.setup_tool_log(verbose);
    let mut dm = Depmod {
        errno: errno_now,
        cfg,
        ctx,
        mods: Vec::new(),
        modules: Vec::new(),
        by_uncrelpath: KHash::new(512),
        by_name: KHash::new(512),
        symbols: KHash::new(2048),
        show: verbose > DEFAULT_VERBOSE,
    };
    if let Some(f) = &symvers {
        if let Err(e) = dm.load_symvers(f) {
            tcrit!("could not load ", f, ": ", strerror(-e), "\n");
            return 1;
        }
    } else if let Some(f) = &system_map {
        if let Err(e) = dm.load_system_map(f) {
            tcrit!("could not load ", f, ": ", strerror(-e), "\n");
            return 1;
        }
    } else if dm.cfg.print_unknown {
        twrn!("-e needs -E or -F\n");
        dm.cfg.print_unknown = false;
    }
    if all {
        cfg_load(&mut dm.cfg, config_paths.as_deref());
        let err = dm.modules_search();
        if err < 0 {
            tcrit!("could not search modules: ", strerror(-err), "\n");
            return 1;
        }
    } else {
        for p in &rest[optind..] {
            let path = cstr(p);
            if path.first() != Some(&b'/') {
                tcrit!(path, ": not absolute path.\n");
                return 1;
            }
            let kid = match dm.ctx.new_from_path(path) {
                Ok(k) => k,
                Err(e) => {
                    tcrit!("could not create module ", path, ": ", strerror(-e), "\n");
                    return 1;
                }
            };
            if let Err(e) = dm.module_add(kid) {
                tcrit!("could not add module ", path, ": ", strerror(-e), "\n");
                return 1;
            }
        }
    }
    dm.build_array();
    dm.modules_sort();
    dm.load_modules();
    dm.load_dependencies();
    if dm.calculate_dependencies() < 0 {
        return 1;
    }
    if dm.output(to_stdout) >= 0 {
        0
    } else {
        1
    }
}
