//! O "contexto" da libkmod (libkmod.c + libkmod-module.c): configuração, índices e o conjunto
//! de módulos. Cada módulo tem contagem de referências como no C, porque o C reaproveita o
//! mesmo objeto enquanto alguém ainda o usa (e isso muda, por exemplo, o caminho guardado).

use crate::base::*;
use crate::config::Config;
use crate::file::{self, KFile};
use crate::index::{Index, OpenErr};
use std::cell::Cell;
use std::collections::HashMap;

pub const MODULE_DIRECTORY: &str = "/lib/modules";

pub type ModId = usize;

#[derive(Clone, Copy, PartialEq)]
pub enum Builtin {
    Unknown,
    No,
    Yes,
}

pub struct Module {
    pub name: Vec<u8>,
    pub alias: Option<Vec<u8>>,
    pub hashkey: Vec<u8>,
    pub path: Option<Vec<u8>>,
    pub dep: Vec<ModId>,
    pub n_dep: i32,
    pub options: Option<Vec<u8>>,
    pub install_commands: Option<Vec<u8>>,
    pub remove_commands: Option<Vec<u8>>,
    pub init_dep: bool,
    pub init_options: bool,
    pub init_install: bool,
    pub init_remove: bool,
    pub builtin: Builtin,
    pub visited: bool,
    pub ignorecmd: bool,
    pub required: bool,
    pub file: Option<KFile>,
    pub refcount: i32,
}

pub const IDX_DEP: usize = 0;
pub const IDX_ALIAS: usize = 1;
pub const IDX_SYMBOL: usize = 2;
pub const IDX_BUILTIN_ALIAS: usize = 3;
pub const IDX_BUILTIN: usize = 4;
pub const INDEX_FILES: [(&str, &str); 5] = [
    ("modules.dep", ""),
    ("modules.alias", "alias "),
    ("modules.symbols", "alias "),
    ("modules.builtin.alias", ""),
    ("modules.builtin", ""),
];

pub struct Ctx {
    pub dirname: Vec<u8>,
    pub log_prio: Cell<i32>,
    /// true depois de log_setup_kmod_log() (formato das ferramentas)
    pub tool_log: Cell<bool>,
    pub config: Config,
    /// Cada módulo numa caixa: o slot de um módulo já liberado custa 8 bytes, não o Module inteiro
    /// (modinfo com 200 arquivos guardava 200 Module mortos no vetor).
    pub mods: Vec<Option<Box<Module>>>,
    pool: HashMap<Vec<u8>, ModId>,
    pub indexes: [Option<Index>; 5],
}

/// Uma lista de resultados ou um erro negativo, como os int do C.
pub type R<T> = Result<T, i32>;

impl Ctx {
    /// kmod_new(). `config_paths` None = caminhos padrão.
    pub fn new(dirname: Option<&[u8]>, config_paths: Option<&[Vec<u8>]>) -> Option<Ctx> {
        let dirname = match dirname {
            Some(d) => path_make_absolute_cwd(d)?,
            None => {
                let mut u: libc::utsname = unsafe { std::mem::zeroed() };
                if unsafe { libc::uname(&mut u) } < 0 {
                    return None;
                }
                let rel = unsafe { std::ffi::CStr::from_ptr(u.release.as_ptr()) }.to_bytes().to_vec();
                fmtb!(MODULE_DIRECTORY, "/", &rel)
            }
        };
        let mut ctx = Ctx {
            dirname,
            log_prio: Cell::new(LOG_ERR),
            tool_log: Cell::new(false),
            config: Config::default(),
            mods: Vec::new(),
            pool: HashMap::new(),
            indexes: [None, None, None, None, None],
        };
        ctx.kernel_compression();
        let defaults: Vec<Vec<u8>> = ["/etc/modprobe.d", "/run/modprobe.d", "/usr/local/lib/modprobe.d", "/usr/lib/modprobe.d", "/lib/modprobe.d"]
            .iter()
            .map(|s| s.as_bytes().to_vec())
            .collect();
        let paths = config_paths.unwrap_or(&defaults);
        ctx.config = Config::new(&ctx, paths);
        Some(ctx)
    }

    fn kernel_compression(&self) {
        let fd = unsafe { libc::open(b"/sys/module/compression\0".as_ptr() as *const libc::c_char, libc::O_RDONLY | libc::O_CLOEXEC) };
        if fd < 0 {
            return;
        }
        let r = read_fd_str(fd, 16);
        unsafe { libc::close(fd) };
        match r {
            Err(e) => self.kerr("libkmod/libkmod.c", 249, "get_kernel_compression", &fmtb!("could not read from '/sys/module/compression': ", strerror(e), "\n")),
            Ok(b) => {
                if b != b"zstd\n" && b != b"xz\n" && b != b"gzip\n" {
                    self.kerr("libkmod/libkmod.c", 261, "get_kernel_compression", &fmtb!("unknown kernel compression ", cstr(&b)));
                }
            }
        }
    }

    // ------------------------------------------------------------ log

    pub fn log(&self, prio: i32, file: &str, line: u32, func: &str, msg: &[u8]) {
        if self.log_prio.get() < prio {
            return;
        }
        let mut m: Vec<u8> = Vec::new();
        if self.tool_log.get() {
            m.extend_from_slice(&prog());
            m.extend_from_slice(b": ");
            m.extend_from_slice(&prio_name(prio));
            m.extend_from_slice(b": ");
            if cfg!(feature = "kmod31-debug") {
                m.extend_from_slice(&fmtb!("../", file, ":", line, " ", func, "() "));
            }
        } else if cfg!(feature = "kmod31-debug") {
            m.extend_from_slice(&fmtb!("libkmod: ", prio_filep(prio), " ../", file, ":", line, " ", func, ": "));
        } else if cfg!(feature = "kmod34") {
            // kmod 34: log_filep sempre põe a prioridade
            m.extend_from_slice(&fmtb!("libkmod: ", prio_filep(prio), ": ", func, ": "));
        } else {
            m.extend_from_slice(&fmtb!("libkmod: ", func, ": "));
        }
        m.extend_from_slice(msg);
        err(&m);
    }

    pub fn kerr(&self, file: &str, line: u32, func: &str, msg: &[u8]) {
        self.log(LOG_ERR, file, line, func, msg)
    }

    /// log_setup_kmod_log()
    pub fn setup_tool_log(&self, prio: i32) {
        set_tool_prio(prio);
        self.log_prio.set(prio);
        self.tool_log.set(true);
    }

    // ------------------------------------------------------------ módulos

    pub fn m(&self, id: ModId) -> &Module {
        self.mods[id].as_ref().unwrap()
    }
    pub fn mm(&mut self, id: ModId) -> &mut Module {
        self.mods[id].as_mut().unwrap()
    }

    pub fn module_ref(&mut self, id: ModId) -> ModId {
        self.mm(id).refcount += 1;
        id
    }

    pub fn unref(&mut self, id: ModId) {
        let m = self.mm(id);
        m.refcount -= 1;
        if m.refcount > 0 {
            return;
        }
        let m = self.mods[id].take().unwrap();
        if self.pool.get(&m.hashkey) == Some(&id) {
            self.pool.remove(&m.hashkey);
        }
        for d in m.dep {
            self.unref(d);
        }
    }

    pub fn unref_list(&mut self, l: Vec<ModId>) {
        for id in l {
            self.unref(id);
        }
    }

    fn module_new(&mut self, key: &[u8], name: &[u8], alias: Option<&[u8]>) -> ModId {
        if let Some(&id) = self.pool.get(key) {
            return self.module_ref(id);
        }
        let m = Module {
            name: name.to_vec(),
            alias: alias.map(|a| a.to_vec()),
            hashkey: key.to_vec(),
            path: None,
            dep: Vec::new(),
            n_dep: 0,
            options: None,
            install_commands: None,
            remove_commands: None,
            init_dep: false,
            init_options: false,
            init_install: false,
            init_remove: false,
            builtin: Builtin::Unknown,
            visited: false,
            ignorecmd: false,
            required: false,
            file: None,
            refcount: 1,
        };
        let id = self.mods.len();
        self.mods.push(Some(Box::new(m)));
        self.pool.insert(key.to_vec(), id);
        id
    }

    pub fn new_from_name(&mut self, name: &[u8]) -> ModId {
        let n = modname_normalize(name);
        self.module_new(&n.clone(), &n, None)
    }

    pub fn new_from_alias(&mut self, alias: &[u8], name: &[u8]) -> R<ModId> {
        let name = cstr(name);
        let alias = cstr(alias);
        if name.len() + alias.len() + 2 > PATH_MAX {
            return Err(-ENAMETOOLONG);
        }
        let key = fmtb!(name, "\\", alias);
        Ok(self.module_new(&key, name, Some(alias)))
    }

    pub fn new_from_path(&mut self, path: &[u8]) -> R<ModId> {
        let abspath = path_make_absolute_cwd(path).ok_or(-ENOMEM)?;
        let c = cs(&abspath);
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        if unsafe { libc::stat(c.as_ptr(), &mut st) } < 0 {
            return Err(-errno());
        }
        let name = path_to_modname(path).ok_or(-ENOENT)?;
        let id = if let Some(&id) = self.pool.get(&name) {
            let m = self.m(id);
            match &m.path {
                None => self.mm(id).path = Some(abspath),
                Some(p) if *p == abspath => {}
                Some(p) => {
                    let msg = fmtb!("kmod_module '", &name, "' already exists with different path: new-path='", &abspath, "' old-path='", p, "'\n");
                    self.kerr("libkmod/libkmod-module.c", 428, "kmod_module_new_from_path", &msg);
                    return Err(-EEXIST);
                }
            }
            self.module_ref(id)
        } else {
            let id = self.module_new(&name.clone(), &name, None);
            self.mm(id).path = Some(abspath);
            id
        };
        self.mm(id).builtin = Builtin::No;
        Ok(id)
    }

    // ------------------------------------------------------------ índices

    /// kmod_load_resources()
    pub fn load_resources(&mut self) -> i32 {
        for i in 0..5 {
            if self.indexes[i].is_some() {
                continue;
            }
            let path = fmtb!(&self.dirname, "/", INDEX_FILES[i].0, ".bin");
            let r = match Index::open(&path, true) {
                Ok((idx, _)) => {
                    self.indexes[i] = Some(idx);
                    0
                }
                Err(OpenErr::Sys(e)) => -e,
                Err(OpenErr::Short) => -EINVAL,
                Err(OpenErr::Magic(m)) => {
                    self.kerr("libkmod/libkmod-index.c", 790, "index_mm_open", &fmtb!("magic check fail: ", format!("{:x}", m), " instead of ", format!("{:x}", crate::index::INDEX_MAGIC), "\n"));
                    -EINVAL
                }
                Err(OpenErr::Version(v)) => {
                    self.kerr("libkmod/libkmod-index.c", 797, "index_mm_open", &fmtb!("major version check fail: ", v, " instead of 2\n"));
                    -EINVAL
                }
            };
            if r != 0 {
                if i != IDX_BUILTIN_ALIAS {
                    for x in self.indexes.iter_mut() {
                        *x = None;
                    }
                    return r;
                }
            }
        }
        0
    }

    fn with_index<T>(&self, i: usize, f: impl FnOnce(&Index) -> T) -> Option<T> {
        if let Some(idx) = &self.indexes[i] {
            return Some(f(idx));
        }
        let path = fmtb!(&self.dirname, "/", INDEX_FILES[i].0, ".bin");
        match Index::open(&path, false) {
            Ok((idx, _)) => Some(f(&idx)),
            Err(_) => None,
        }
    }

    pub fn search_moddep(&self, name: &[u8]) -> Option<Vec<u8>> {
        self.with_index(IDX_DEP, |i| i.search(name)).flatten()
    }

    fn lookup_builtin_file(&self, name: &[u8]) -> Option<Vec<u8>> {
        self.with_index(IDX_BUILTIN, |i| i.search(name)).flatten()
    }

    pub fn is_builtin_name(&self, name: &[u8]) -> bool {
        self.lookup_builtin_file(name).is_some()
    }

    pub fn dump_index(&self, i: usize, w: &mut dyn FnMut(&[u8])) -> i32 {
        match self.with_index(i, |idx| idx.dump(INDEX_FILES[i].1.as_bytes(), w)) {
            Some(_) => 0,
            None => -ENOSYS,
        }
    }

    // ------------------------------------------------------------ buscas (lookup)

    fn alias_from_alias_bin(&mut self, i: usize, name: &[u8], list: &mut Vec<ModId>) -> i32 {
        let vals = match self.with_index(i, |idx| idx.searchwild(name)) {
            Some(v) => v,
            None => return -ENOSYS,
        };
        let mut n = 0;
        for v in vals {
            match self.new_from_alias(name, &v.value) {
                Ok(id) => {
                    list.push(id);
                    n += 1;
                }
                Err(e) => {
                    self.kerr("libkmod/libkmod.c", 499, "kmod_lookup_alias_from_alias_bin", &fmtb!("Could not create module for alias=", name, " realname=", &v.value, ": ", strerror(-e), "\n"));
                    for _ in 0..n {
                        let id = list.pop().unwrap();
                        self.unref(id);
                    }
                    return e;
                }
            }
        }
        n
    }

    fn alias_from_config(&mut self, name: &[u8], list: &mut Vec<ModId>) -> i32 {
        let mut n = 0;
        let aliases = self.config.aliases.clone();
        for (aname, modname) in aliases {
            if fnmatch(&aname, name) {
                match self.new_from_alias(&aname, &modname) {
                    Ok(id) => {
                        list.push(id);
                        n += 1;
                    }
                    Err(e) => {
                        self.kerr("libkmod/libkmod.c", 709, "kmod_lookup_alias_from_config", &fmtb!("Could not create module for alias=", name, " modname=", &modname, ": ", strerror(-e), "\n"));
                        for _ in 0..n {
                            let id = list.pop().unwrap();
                            self.unref(id);
                        }
                        return e;
                    }
                }
            }
        }
        n
    }

    fn alias_from_moddep(&mut self, name: &[u8], list: &mut Vec<ModId>) -> i32 {
        if name.contains(&b':') {
            return 0;
        }
        if let Some(line) = self.search_moddep(name) {
            let id = self.new_from_name(name);
            list.push(id);
            self.parse_depline(id, &line);
        }
        0
    }

    fn alias_from_symbols(&mut self, name: &[u8], list: &mut Vec<ModId>) -> i32 {
        if !name.starts_with(b"symbol:") {
            return 0;
        }
        self.alias_from_alias_bin(IDX_SYMBOL, name, list)
    }

    fn alias_from_commands(&mut self, name: &[u8], list: &mut Vec<ModId>) -> i32 {
        let found = self.config.install.iter().find(|(m, _)| m.as_slice() == name).cloned();
        if let Some((m, cmd)) = found {
            let id = self.new_from_name(&m);
            list.push(id);
            let mm = self.mm(id);
            mm.init_install = true;
            mm.install_commands = Some(cmd);
            return 1;
        }
        let found = self.config.remove.iter().find(|(m, _)| m.as_slice() == name).cloned();
        if let Some((m, cmd)) = found {
            let id = self.new_from_name(&m);
            list.push(id);
            let mm = self.mm(id);
            mm.init_remove = true;
            mm.remove_commands = Some(cmd);
            return 1;
        }
        0
    }

    fn alias_from_builtin(&mut self, name: &[u8], list: &mut Vec<ModId>) -> i32 {
        if self.lookup_builtin_file(name).is_some() {
            let id = self.new_from_name(name);
            self.mm(id).builtin = Builtin::Yes;
            list.push(id);
        }
        0
    }

    fn alias_from_kernel_builtin(&mut self, name: &[u8], list: &mut Vec<ModId>) -> i32 {
        let r = self.alias_from_alias_bin(IDX_BUILTIN_ALIAS, name, list);
        for &id in list.iter() {
            self.mm(id).builtin = Builtin::Yes;
        }
        r
    }

    fn run_lookups(&mut self, steps: &[u8], s: &[u8], list: &mut Vec<ModId>) -> i32 {
        for &st in steps {
            let e = match st {
                0 => self.alias_from_config(s, list),
                1 => self.alias_from_moddep(s, list),
                2 => self.alias_from_symbols(s, list),
                3 => self.alias_from_commands(s, list),
                4 => self.alias_from_alias_bin(IDX_ALIAS, s, list),
                5 => self.alias_from_builtin(s, list),
                _ => self.alias_from_kernel_builtin(s, list),
            };
            if e < 0 && e != -ENOSYS {
                return e;
            } else if !list.is_empty() {
                return 0;
            }
        }
        0
    }

    /// kmod_module_new_from_lookup()
    pub fn new_from_lookup(&mut self, given: &[u8]) -> R<Vec<ModId>> {
        let alias = alias_normalize(cstr(given)).map_err(|_| -EINVAL)?;
        let mut list = Vec::new();
        let e = self.run_lookups(&[0, 1, 2, 3, 4, 5, 6], &alias, &mut list);
        if e < 0 {
            self.unref_list(list);
            return Err(e);
        }
        Ok(list)
    }

    /// kmod_module_new_from_name_lookup()
    pub fn new_from_name_lookup(&mut self, modname: &[u8]) -> R<Option<ModId>> {
        let n = modname_normalize(modname);
        let mut list = Vec::new();
        let e = self.run_lookups(&[1, 5, 6], &n, &mut list);
        let mut r = None;
        if e >= 0 && !list.is_empty() {
            r = Some(self.module_ref(list[0]));
        }
        self.unref_list(list);
        if e < 0 {
            return Err(e);
        }
        Ok(r)
    }

    /// kmod_module_parse_depline()
    pub fn parse_depline(&mut self, id: ModId, line: &[u8]) -> i32 {
        if self.m(id).init_dep {
            return self.m(id).n_dep;
        }
        self.mm(id).init_dep = true;
        let colon = match line.iter().position(|&c| c == b':') {
            Some(k) => k,
            None => return 0,
        };
        let dirname = self.dirname.clone();
        if dirname.len() + 2 >= PATH_MAX {
            return 0;
        }
        let prefixlen = dirname.len() + 1;
        let join = |p: &[u8]| -> Option<Vec<u8>> {
            if p.first() == Some(&b'/') {
                return Some(p.to_vec());
            }
            if prefixlen + p.len() + 1 >= PATH_MAX {
                return None;
            }
            Some(fmtb!(&dirname, "/", p))
        };
        let first = &line[..colon];
        if self.m(id).path.is_none() {
            match join(first) {
                Some(p) => self.mm(id).path = Some(p),
                None => return 0,
            }
        }
        let rest = &line[colon + 1..];
        let mut sp = 0usize;
        let mut list: Vec<ModId> = Vec::new();
        let mut n = 0;
        while let Some(tok) = strtok(rest, &mut sp, b" \t") {
            let path = match join(tok) {
                Some(p) => p,
                None => {
                    self.kerr("libkmod/libkmod-module.c", 184, "kmod_module_parse_depline", &fmtb!("could not join path '", &dirname, "' and '", tok, "'.\n"));
                    self.unref_list(list);
                    self.mm(id).init_dep = false;
                    return 0;
                }
            };
            match self.new_from_path(&path) {
                Ok(d) => {
                    list.insert(0, d);
                    n += 1;
                }
                Err(e) => {
                    self.kerr("libkmod/libkmod-module.c", 191, "kmod_module_parse_depline", &fmtb!("ctx=", format!("{:p}", self as *const Ctx), " path=", &path, " error=", strerror(-e), "\n"));
                    self.unref_list(list);
                    self.mm(id).init_dep = false;
                    return e;
                }
            }
        }
        let m = self.mm(id);
        m.dep = list;
        m.n_dep = n;
        n
    }

    pub fn is_builtin(&mut self, id: ModId) -> bool {
        if self.m(id).builtin == Builtin::Unknown {
            let b = self.is_builtin_name(&self.m(id).name.clone());
            self.mm(id).builtin = if b { Builtin::Yes } else { Builtin::No };
        }
        self.m(id).builtin == Builtin::Yes
    }

    /// kmod_module_get_path()
    pub fn get_path(&mut self, id: ModId) -> Option<Vec<u8>> {
        if let Some(p) = &self.m(id).path {
            return Some(p.clone());
        }
        if self.m(id).init_dep {
            return None;
        }
        let line = self.search_moddep(&self.m(id).name.clone())?;
        self.parse_depline(id, &line);
        self.m(id).path.clone()
    }

    fn deps_noref(&mut self, id: ModId) {
        if !self.m(id).init_dep {
            if let Some(line) = self.search_moddep(&self.m(id).name.clone()) {
                self.parse_depline(id, &line);
            }
        }
    }

    /// kmod_module_get_dependencies(): nova lista com referências
    pub fn get_dependencies(&mut self, id: ModId) -> Vec<ModId> {
        self.deps_noref(id);
        let d = self.m(id).dep.clone();
        for &x in &d {
            self.module_ref(x);
        }
        d
    }

    // ------------------------------------------------------------ arquivo e ELF

    /// Abre o arquivo do módulo se preciso e carrega o conteúdo. Ok(()) = há ELF válido.
    /// Err(errno positivo) como o "return NULL + errno" do C.
    pub fn get_elf(&mut self, id: ModId) -> Result<(), i32> {
        if self.m(id).file.is_none() {
            let path = match self.get_path(id) {
                Some(p) => p,
                None => return Err(ENOENT),
            };
            let f = file::open(&path)?;
            self.mm(id).file = Some(f);
        }
        if self.m(id).file.as_ref().unwrap().elf_ok {
            return Ok(());
        }
        let mut f = self.mm(id).file.take().unwrap();
        let lr = file::load_contents(self, &mut f);
        let r = match f.data() {
            // kmod 34: o erro da carga vira o errno
            None if cfg!(feature = "kmod34") => Err(lr.err().unwrap_or(EINVAL)),
            // kmod 31: kmod_elf_new(NULL) deixa errno = -EINVAL (sim, negativo)
            None => Err(-EINVAL),
            Some(d) => crate::elf::Elf::new(d).map(|_| ()),
        };
        if r.is_ok() {
            f.elf_ok = true;
        }
        self.mm(id).file = Some(f);
        r
    }

    pub fn elf_data(&self, id: ModId) -> &[u8] {
        self.m(id).file.as_ref().unwrap().data().unwrap()
    }

    // ------------------------------------------------------------ estado no kernel (/sys)

    /// kmod_module_get_initstate(): >=0 estado, <0 erro
    pub fn get_initstate(&mut self, id: ModId) -> i32 {
        if self.is_builtin(id) {
            return 0; // KMOD_MODULE_BUILTIN
        }
        let name = self.m(id).name.clone();
        let path = fmtb!("/sys/module/", &name, "/initstate");
        if path.len() >= PATH_MAX {
            return -ENAMETOOLONG;
        }
        let c = cs(&path);
        let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC) };
        if fd < 0 {
            let e = -errno();
            let dir = fmtb!("/sys/module/", &name);
            let cd = cs(&dir);
            let mut st: libc::stat = unsafe { std::mem::zeroed() };
            if path.len() > 10 && unsafe { libc::stat(cd.as_ptr(), &mut st) } == 0 && st.st_mode & libc::S_IFMT == libc::S_IFDIR {
                return 2; // COMING
            }
            return e;
        }
        let r = read_fd_str(fd, 32);
        unsafe { libc::close(fd) };
        let buf = match r {
            Err(e) => {
                self.kerr("libkmod/libkmod-module.c", 1876, "kmod_module_get_initstate", &fmtb!("could not read from '", &path, "': ", strerror(e), "\n"));
                return -e;
            }
            Ok(b) => b,
        };
        let b = cstr(&buf);
        match b {
            b"live\n" => 1,
            b"coming\n" => 2,
            b"going\n" => 3,
            _ => {
                self.kerr("libkmod/libkmod-module.c", 1888, "kmod_module_get_initstate", &fmtb!("unknown ", &path, ": '", b, "'\n"));
                -EINVAL
            }
        }
    }

    // ------------------------------------------------------------ opções, comandos, softdeps

    pub fn get_options(&mut self, id: ModId) -> Option<Vec<u8>> {
        if !self.m(id).init_options {
            let (name, alias) = (self.m(id).name.clone(), self.m(id).alias.clone());
            let mut opts: Option<Vec<u8>> = None;
            for (mn, o) in &self.config.options {
                if !(*mn == name || alias.as_ref().map_or(false, |a| a == mn)) {
                    continue;
                }
                if o.is_empty() {
                    continue;
                }
                let v = opts.get_or_insert_with(Vec::new);
                if !v.is_empty() {
                    v.push(b' ');
                }
                v.extend_from_slice(o);
            }
            let m = self.mm(id);
            m.init_options = true;
            m.options = opts;
        }
        self.m(id).options.clone()
    }

    pub fn get_install_commands(&mut self, id: ModId) -> Option<Vec<u8>> {
        if !self.m(id).init_install {
            let name = self.m(id).name.clone();
            let c = self.config.install.iter().find(|(m, _)| fnmatch(m, &name)).map(|x| x.1.clone());
            let m = self.mm(id);
            m.install_commands = c;
            m.init_install = true;
        }
        self.m(id).install_commands.clone()
    }

    /// kmod_module_get_remove_commands(): o primeiro "remove" cujo padrão casa com o nome
    pub fn get_remove_commands(&mut self, id: ModId) -> Option<Vec<u8>> {
        if !self.m(id).init_remove {
            let name = self.m(id).name.clone();
            let c = self.config.remove.iter().find(|(m, _)| fnmatch(m, &name)).map(|x| x.1.clone());
            let m = self.mm(id);
            m.remove_commands = c;
            m.init_remove = true;
        }
        self.m(id).remove_commands.clone()
    }

    fn lookup_softdep(&mut self, names: &[Vec<u8>]) -> Vec<ModId> {
        let mut ret = Vec::new();
        for d in names {
            match self.new_from_lookup(d) {
                Err(_) => {
                    self.kerr("libkmod/libkmod-module.c", 1604, "lookup_softdep", &fmtb!("failed to lookup soft dependency '", d, "', continuing anyway.\n"));
                }
                Ok(l) => ret.extend(l),
            }
        }
        ret
    }

    /// kmod_module_get_softdeps()
    pub fn get_softdeps(&mut self, id: ModId) -> (Vec<ModId>, Vec<ModId>) {
        let name = self.m(id).name.clone();
        let sd = self.config.softdeps.iter().find(|s| fnmatch(&s.name, &name)).map(|s| (s.pre.clone(), s.post.clone()));
        match sd {
            None => (Vec::new(), Vec::new()),
            Some((pre, post)) => {
                let a = self.lookup_softdep(&pre);
                let b = self.lookup_softdep(&post);
                (a, b)
            }
        }
    }

    pub fn is_blacklisted(&self, id: ModId) -> bool {
        let n = &self.m(id).name;
        self.config.blacklists.iter().any(|b| b == n)
    }

    pub fn is_inkernel(&mut self, id: ModId) -> bool {
        let s = self.get_initstate(id);
        s == 1 || s == 0
    }

    // ------------------------------------------------------------ lista de carga (probe)

    fn fill_softdep(&mut self, id: ModId, list: &mut Vec<ModId>) -> i32 {
        let (pre, post) = self.get_softdeps(id);
        let mut err = 0;
        for &m in &pre {
            err = self.probe_list_rec(m, false, false, list);
            if err < 0 {
                break;
            }
        }
        if err >= 0 {
            list.push(self.module_ref(id));
            let ic = !pre.is_empty() || !post.is_empty();
            self.mm(id).ignorecmd = ic;
            for &m in &post {
                err = self.probe_list_rec(m, false, false, list);
                if err < 0 {
                    break;
                }
            }
        }
        self.unref_list(pre);
        self.unref_list(post);
        err
    }

    fn probe_list_rec(&mut self, id: ModId, required: bool, ignorecmd: bool, list: &mut Vec<ModId>) -> i32 {
        if self.m(id).visited {
            return 0;
        }
        self.mm(id).visited = true;
        let dep = self.get_dependencies(id);
        if required {
            self.mm(id).required = true;
            for &d in &dep {
                self.mm(d).required = true;
            }
        }
        let mut err = 0;
        for &d in &dep {
            err = self.fill_softdep(d, list);
            if err < 0 {
                break;
            }
        }
        if err >= 0 {
            if ignorecmd {
                list.push(self.module_ref(id));
                self.mm(id).ignorecmd = true;
            } else {
                err = self.fill_softdep(id, list);
            }
        }
        self.unref_list(dep);
        err
    }

    pub fn get_probe_list(&mut self, id: ModId, ignorecmd: bool) -> R<Vec<ModId>> {
        for m in self.mods.iter_mut().flatten() {
            m.visited = false;
            m.required = false;
        }
        let mut list = Vec::new();
        let e = self.probe_list_rec(id, true, ignorecmd, &mut list);
        if e < 0 {
            self.unref_list(list);
            return Err(e);
        }
        Ok(list)
    }
}

/// Nome da prioridade no log padrão da libkmod (log_filep).
fn prio_filep(prio: i32) -> Vec<u8> {
    match prio {
        0 => b"EMERGENCY".to_vec(),
        1 => b"ALERT".to_vec(),
        2 => b"CRITICAL".to_vec(),
        3 => b"ERROR".to_vec(),
        4 => b"WARNING".to_vec(),
        5 => b"NOTICE".to_vec(),
        6 => b"INFO".to_vec(),
        7 => b"DEBUG".to_vec(),
        _ => fmtb!("L:", prio),
    }
}
