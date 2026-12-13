//! findmnt(8) do util-linux (misc-utils/findmnt.c, licença GPL-2.0-or-later), em Rust.
//!
//! Faz: ler /proc/self/mountinfo, -F/--tab-file (mountinfo, fstab ou /proc/mounts), -s/--fstab,
//! -k/--kernel; saídas árvore, -l, -r, -P, -J, -n, -y, -a, -o/--output (com "+"), -t, -O, -i,
//! -S, -T, -M, argumentos <origem> [<alvo>], -d, -v, -c, -C, -u, -b, -A, --real, --pseudo,
//! --tree, -f (quando não é o modo "mount").
//! Colunas: SOURCE TARGET FSTYPE OPTIONS VFS-OPTIONS FS-OPTIONS OPT-FIELDS FSROOT ID PARENT
//! MAJ:MIN TID PROPAGATION FREQ PASSNO.
//!
//! O resto passa pro findmnt em C com os mesmos argumentos (antes de imprimir qualquer coisa):
//! saída num terminal, -h, -V, -m, -N, -p, -x, -D, -I, -e, -R, -U, -Q, -H, --verbose, --vfs-all,
//! --shadowed, --hyperlink, --id, --uniq-id, --output-all, --kernel=listmount, colunas que leem
//! o disco ou o sistema de arquivos (LABEL, UUID, SIZE, ...), etiquetas (LABEL=...), /dev/root,
//! qualquer erro de opção, e variáveis LIBMOUNT_*/LIBSMARTCOLS_* de depuração.
//!
//! Versões: segue o 2.41 (o do Void). Com NULA_UL_COMPAT=2.39 faz como o 2.39 (testes daqui).

use crate::comum::{fim, short_name, Out};
use crate::gnu_getopt::{Getopt, LongOpt, NO, OPT, REQ};
use crate::libmount::{self as lm, Cache, Fs, LerErro, BACK, FWD};
use crate::scols::{self, Col, Json, PrecisaC};

// colunas (as mesmas do C; as marcadas com `false` passam pro C)
#[derive(Clone, Copy, PartialEq, Eq)]
enum C {
    Action,
    Avail,
    Freq,
    Fsroot,
    Fstype,
    FsOptions,
    Id,
    InoAvail,
    InoTotal,
    InoUsed,
    InoUseperc,
    Label,
    Majmin,
    OldOptions,
    OldTarget,
    Options,
    OptFields,
    Parent,
    Partlabel,
    Partuuid,
    Passno,
    Propagation,
    Size,
    Source,
    Sources,
    Target,
    Tid,
    UniqId,
    Used,
    Useperc,
    Uuid,
    VfsOptions,
}

struct Info {
    c: C,
    name: &'static str,
    whint: f64,
    flags: u32,
    so241: bool,
    feito: bool,
}

const INFOS: &[Info] = &[
    Info { c: C::Action, name: "ACTION", whint: 10.0, flags: scols::FL_STRICTWIDTH, so241: false, feito: false },
    Info { c: C::Avail, name: "AVAIL", whint: 5.0, flags: scols::FL_RIGHT, so241: false, feito: false },
    Info { c: C::Freq, name: "FREQ", whint: 1.0, flags: scols::FL_RIGHT, so241: false, feito: true },
    Info { c: C::Fsroot, name: "FSROOT", whint: 0.25, flags: scols::FL_NOEXTREMES, so241: false, feito: true },
    Info { c: C::Fstype, name: "FSTYPE", whint: 0.10, flags: scols::FL_TRUNC, so241: false, feito: true },
    Info { c: C::FsOptions, name: "FS-OPTIONS", whint: 0.10, flags: scols::FL_TRUNC, so241: false, feito: true },
    Info { c: C::Id, name: "ID", whint: 2.0, flags: scols::FL_RIGHT, so241: false, feito: true },
    Info { c: C::InoAvail, name: "INO.AVAIL", whint: 5.0, flags: scols::FL_RIGHT, so241: true, feito: false },
    Info { c: C::InoTotal, name: "INO.TOTAL", whint: 5.0, flags: scols::FL_RIGHT, so241: true, feito: false },
    Info { c: C::InoUsed, name: "INO.USED", whint: 5.0, flags: scols::FL_RIGHT, so241: true, feito: false },
    Info { c: C::InoUseperc, name: "INO.USE%", whint: 3.0, flags: scols::FL_RIGHT, so241: true, feito: false },
    Info { c: C::Label, name: "LABEL", whint: 0.10, flags: 0, so241: false, feito: false },
    Info { c: C::Majmin, name: "MAJ:MIN", whint: 6.0, flags: 0, so241: false, feito: true },
    Info { c: C::OldOptions, name: "OLD-OPTIONS", whint: 0.10, flags: scols::FL_TRUNC, so241: false, feito: false },
    Info { c: C::OldTarget, name: "OLD-TARGET", whint: 0.30, flags: 0, so241: false, feito: false },
    Info { c: C::Options, name: "OPTIONS", whint: 0.10, flags: scols::FL_TRUNC, so241: false, feito: true },
    Info { c: C::OptFields, name: "OPT-FIELDS", whint: 0.10, flags: scols::FL_TRUNC, so241: false, feito: true },
    Info { c: C::Parent, name: "PARENT", whint: 2.0, flags: scols::FL_RIGHT, so241: false, feito: true },
    Info { c: C::Partlabel, name: "PARTLABEL", whint: 0.10, flags: 0, so241: false, feito: false },
    Info { c: C::Partuuid, name: "PARTUUID", whint: 36.0, flags: 0, so241: false, feito: false },
    Info { c: C::Passno, name: "PASSNO", whint: 1.0, flags: scols::FL_RIGHT, so241: false, feito: true },
    Info { c: C::Propagation, name: "PROPAGATION", whint: 0.10, flags: 0, so241: false, feito: true },
    Info { c: C::Size, name: "SIZE", whint: 5.0, flags: scols::FL_RIGHT, so241: false, feito: false },
    Info { c: C::Sources, name: "SOURCES", whint: 0.25, flags: scols::FL_WRAP, so241: false, feito: false },
    Info { c: C::Source, name: "SOURCE", whint: 0.25, flags: scols::FL_NOEXTREMES, so241: false, feito: true },
    Info { c: C::Target, name: "TARGET", whint: 0.30, flags: scols::FL_TREE | scols::FL_NOEXTREMES, so241: false, feito: true },
    Info { c: C::Tid, name: "TID", whint: 4.0, flags: scols::FL_RIGHT, so241: false, feito: true },
    Info { c: C::UniqId, name: "UNIQ-ID", whint: 10.0, flags: scols::FL_RIGHT, so241: true, feito: false },
    Info { c: C::Used, name: "USED", whint: 5.0, flags: scols::FL_RIGHT, so241: false, feito: false },
    Info { c: C::Useperc, name: "USE%", whint: 3.0, flags: scols::FL_RIGHT, so241: false, feito: false },
    Info { c: C::Uuid, name: "UUID", whint: 36.0, flags: 0, so241: false, feito: false },
    Info { c: C::VfsOptions, name: "VFS-OPTIONS", whint: 0.20, flags: scols::FL_TRUNC, so241: false, feito: true },
];

fn info(c: C) -> &'static Info {
    INFOS.iter().find(|i| i.c == c).unwrap()
}

// flags (as do findmnt.h que usamos)
const FL_EVALUATE: u32 = 1 << 1;
const FL_CANONICALIZE: u32 = 1 << 2;
const FL_FIRSTONLY: u32 = 1 << 3;
const FL_INVERT: u32 = 1 << 4;
const FL_NOSWAPMATCH: u32 = 1 << 6;
const FL_NOFSROOT: u32 = 1 << 7;
const FL_SUBMOUNTS: u32 = 1 << 8;
const FL_POLL: u32 = 1 << 9;
const FL_DF: u32 = 1 << 10;
const FL_ALL: u32 = 1 << 11;
const FL_UNIQ: u32 = 1 << 12;
const FL_BYTES: u32 = 1 << 13;
const FL_NOCACHE: u32 = 1 << 14;
const FL_STRICTTARGET: u32 = 1 << 15;
const FL_VERBOSE: u32 = 1 << 16;
const FL_PSEUDO: u32 = 1 << 17;
const FL_REAL: u32 = 1 << 18;
const FL_VFS_ALL: u32 = 1 << 19;
const FL_SHADOWED: u32 = 1 << 20;
const FL_TREE: u32 = 1 << 21;
const FL_RAW: u32 = 1 << 22;
const FL_ASCII: u32 = 1 << 23;
const FL_NOHEADINGS: u32 = 1 << 24;
const FL_EXPORT: u32 = 1 << 25;
const FL_JSON: u32 = 1 << 26;
const FL_SHELLVAR: u32 = 1 << 27;

#[derive(Clone, Copy, PartialEq, Eq)]
enum TabType {
    None,
    Fstab,
    Mtab,
    Kernel,
}

const O_VERBOSE: i32 = 256;
const O_TREE: i32 = 257;
const O_OUTPUT_ALL: i32 = 258;
const O_PSEUDO: i32 = 259;
const O_REAL: i32 = 260;
const O_VFS_ALL: i32 = 261;
const O_SHADOWED: i32 = 262;
const O_HYPERLINK: i32 = 263;
const O_ID: i32 = 264;
const O_UNIQ_ID: i32 = 265;
const O_KERNEL: i32 = 266;

fn longopts(v241: bool) -> Vec<LongOpt> {
    let mut v = vec![
        LongOpt::new("all", NO, b'A' as i32),
        LongOpt::new("ascii", NO, b'a' as i32),
        LongOpt::new("bytes", NO, b'b' as i32),
        LongOpt::new("canonicalize", NO, b'c' as i32),
        LongOpt::new("direction", REQ, b'd' as i32),
        LongOpt::new("df", NO, b'D' as i32),
    ];
    if v241 {
        v.push(LongOpt::new("dfi", NO, b'I' as i32));
    }
    v.extend([
        LongOpt::new("evaluate", NO, b'e' as i32),
        LongOpt::new("first-only", NO, b'f' as i32),
        LongOpt::new("fstab", NO, b's' as i32),
        LongOpt::new("help", NO, b'h' as i32),
        LongOpt::new("invert", NO, b'i' as i32),
        LongOpt::new("json", NO, b'J' as i32),
    ]);
    if v241 {
        v.push(LongOpt::new("kernel", OPT, O_KERNEL));
    } else {
        v.push(LongOpt::new("kernel", NO, b'k' as i32));
    }
    v.extend([
        LongOpt::new("list", NO, b'l' as i32),
        LongOpt::new("mountpoint", REQ, b'M' as i32),
        LongOpt::new("mtab", NO, b'm' as i32),
        LongOpt::new("noheadings", NO, b'n' as i32),
        LongOpt::new("notruncate", NO, b'u' as i32),
        LongOpt::new("options", REQ, b'O' as i32),
        LongOpt::new("output", REQ, b'o' as i32),
        LongOpt::new("output-all", NO, O_OUTPUT_ALL),
        LongOpt::new("poll", OPT, b'p' as i32),
        LongOpt::new("pairs", NO, b'P' as i32),
    ]);
    if v241 {
        v.push(LongOpt::new("filter", REQ, b'Q' as i32));
    }
    v.extend([
        LongOpt::new("raw", NO, b'r' as i32),
        LongOpt::new("types", REQ, b't' as i32),
        LongOpt::new("nocanonicalize", NO, b'C' as i32),
        LongOpt::new("nofsroot", NO, b'v' as i32),
        LongOpt::new("submounts", NO, b'R' as i32),
        LongOpt::new("source", REQ, b'S' as i32),
        LongOpt::new("tab-file", REQ, b'F' as i32),
        LongOpt::new("task", REQ, b'N' as i32),
        LongOpt::new("target", REQ, b'T' as i32),
        LongOpt::new("timeout", REQ, b'w' as i32),
        LongOpt::new("uniq", NO, b'U' as i32),
        LongOpt::new("verify", NO, b'x' as i32),
        LongOpt::new("version", NO, b'V' as i32),
        LongOpt::new("shell", NO, b'y' as i32),
        LongOpt::new("verbose", NO, O_VERBOSE),
        LongOpt::new("tree", NO, O_TREE),
        LongOpt::new("real", NO, O_REAL),
        LongOpt::new("pseudo", NO, O_PSEUDO),
        LongOpt::new("vfs-all", NO, O_VFS_ALL),
        LongOpt::new("shadowed", NO, O_SHADOWED),
    ]);
    if v241 {
        v.extend([
            LongOpt::new("hyperlink", OPT, O_HYPERLINK),
            LongOpt::new("id", REQ, O_ID),
            LongOpt::new("uniq-id", REQ, O_UNIQ_ID),
            LongOpt::new("list-columns", NO, b'H' as i32),
        ]);
    }
    v
}

/// grupos de opções que não podem vir juntas (o C dá erro; a gente passa pro C)
const EXCL: &[&[i32]] = &[
    &[b'C' as i32, b'c' as i32],
    &[b'C' as i32, b'e' as i32],
    &[b'J' as i32, b'P' as i32, b'r' as i32, b'x' as i32],
    &[b'M' as i32, b'T' as i32],
    &[b'N' as i32, b'k' as i32, b'm' as i32, b's' as i32],
    &[b'P' as i32, b'l' as i32, b'r' as i32, b'x' as i32],
    &[b'Q' as i32, b'p' as i32],
    &[b'p' as i32, b'x' as i32],
    &[b'm' as i32, b'p' as i32, b's' as i32],
    &[O_PSEUDO, O_REAL],
];

struct Find {
    flags: u32,
    v241: bool,
    cols: Vec<C>,
    m_source: Option<Vec<u8>>,
    m_target: Option<Vec<u8>>,
    m_fstype: Option<Vec<u8>>,
    m_options: Option<Vec<u8>>,
    m_majmin: Option<(u32, u32)>,
    cache: Option<Cache>,
    tb: lm::Table,
    out: scols::Table,
    /// linha da tabela de saída de cada entrada (has_line)
    has: Vec<bool>,
    line_of: Vec<Option<usize>>,
}

impl Find {
    fn listall(&self) -> bool {
        if (self.flags & (FL_DF | FL_REAL | FL_PSEUDO)) != 0 && self.flags & FL_ALL == 0 {
            return false;
        }
        self.m_source.is_none() && self.m_target.is_none() && self.m_fstype.is_none() && self.m_options.is_none() && self.m_majmin.is_none()
    }

    fn mount_compatible(&self) -> bool {
        self.m_source.is_some() && self.m_fstype.is_none() && self.m_options.is_none() && self.flags & FL_FIRSTONLY != 0
    }

    fn match_func(&mut self, k: usize) -> Result<bool, PrecisaC> {
        let rc = self.flags & FL_INVERT != 0;
        let fs = &self.tb.ents[k];
        if let Some(m) = &self.m_fstype {
            if !lm::match_fstype(fs.fstype.as_deref().unwrap_or(b""), m) {
                return Ok(rc);
            }
        }
        if let Some(m) = &self.m_options {
            if !lm::match_options(fs.optstr.as_deref(), m, self.v241) {
                return Ok(rc);
            }
        }
        if let Some((a, b)) = self.m_majmin {
            if fs.maj != a || fs.min != b {
                return Ok(rc);
            }
        }
        if let Some(m) = &self.m_target {
            if !lm::match_target(fs, m, self.cache.as_mut()) {
                return Ok(rc);
            }
        }
        if let Some(m) = &self.m_source {
            if !lm::match_source(fs, m, self.cache.as_mut())? {
                return Ok(rc);
            }
        }
        if self.flags & FL_REAL != 0 && fs.pseudo {
            return Ok(rc);
        }
        if self.flags & FL_PSEUDO != 0 && !fs.pseudo {
            return Ok(rc);
        }
        Ok(!rc)
    }

    fn get_data(&mut self, k: usize, c: C) -> Option<Vec<u8>> {
        let fl = self.flags;
        let fs: &Fs = &self.tb.ents[k];
        match c {
            C::Source => {
                let root = fs.root.clone();
                let mut spec: Option<Vec<u8>> = fs.srcpath().map(|s| s.to_vec());
                if let Some(s) = &spec {
                    if fl & FL_CANONICALIZE != 0 {
                        spec = lm::resolve_path(&s.clone(), self.cache.as_mut());
                    }
                }
                let fs: &Fs = &self.tb.ents[k];
                if spec.is_none() {
                    spec = fs.source.clone();
                }
                match (root, spec) {
                    (Some(r), Some(s)) if fl & FL_NOFSROOT == 0 && r != b"/" => {
                        let mut v = s;
                        v.push(b'[');
                        v.extend_from_slice(&r);
                        v.push(b']');
                        Some(v)
                    }
                    (_, s) => s,
                }
            }
            C::Target => fs.target.clone(),
            C::Fstype => fs.fstype.clone(),
            C::Options => fs.optstr.clone(),
            C::VfsOptions => fs.vfs_opts.clone(),
            C::FsOptions => fs.fs_opts.clone(),
            C::OptFields => fs.opt_fields.clone(),
            C::Majmin => {
                if !fs.devno_nonzero() {
                    None
                } else if fl & (FL_RAW | FL_EXPORT | FL_JSON) != 0 {
                    Some(format!("{}:{}", fs.maj, fs.min).into_bytes())
                } else {
                    Some(format!("{:3}:{:<3}", fs.maj, fs.min).into_bytes())
                }
            }
            C::Fsroot => fs.root.clone(),
            C::Tid => (fs.tid != 0).then(|| fs.tid.to_string().into_bytes()),
            C::Id => (fs.id != 0).then(|| fs.id.to_string().into_bytes()),
            C::Parent => (fs.parent != 0).then(|| fs.parent.to_string().into_bytes()),
            C::Propagation => {
                if !fs.kernel {
                    return None;
                }
                let mut shared = false;
                let mut slave = false;
                let mut unb = false;
                if let Some(o) = &fs.opt_fields {
                    let has = |p: &[u8]| o.windows(p.len()).any(|w| w == p);
                    shared = has(b"shared:");
                    slave = has(b"master:");
                    unb = has(b"unbindable");
                }
                let mut v = if shared { b"shared".to_vec() } else { b"private".to_vec() };
                if slave {
                    v.extend_from_slice(b",slave");
                }
                if unb {
                    v.extend_from_slice(b",unbindable");
                }
                Some(v)
            }
            C::Freq => (!fs.kernel).then(|| fs.freq.to_string().into_bytes()),
            C::Passno => (!fs.kernel).then(|| fs.passno.to_string().into_bytes()),
            _ => None,
        }
    }

    fn add_line(&mut self, k: usize, parent: Option<usize>) -> usize {
        let ln = self.out.add_line(parent);
        for ci in 0..self.cols.len() {
            let d = self.get_data(k, self.cols[ci]);
            if d.is_some() {
                self.out.set(ln, ci, d);
            }
        }
        self.has[k] = true;
        self.line_of[k] = Some(ln);
        ln
    }

    /// create_treenode. Devolve o rc do C (0 ou -1).
    fn create_treenode(&mut self, fs: Option<usize>, parent_line: Option<usize>) -> Result<i32, PrecisaC> {
        let (fs, parent_line, first) = match fs {
            None => match self.tb.root_fs()? {
                Some(r) => (r, None, true),
                None => return Ok(-1),
            },
            Some(f) => (f, parent_line, false),
        };
        let line;
        if self.match_func(fs)? {
            if self.v241 && self.has[fs] {
                return Ok(-1);
            }
            line = Some(self.add_line(fs, parent_line));
        } else {
            line = parent_line;
        }
        for ch in self.tb.children(fs)? {
            if self.create_treenode(Some(ch), line)? != 0 {
                return Ok(-1);
            }
        }
        if first && self.tb.ents.len() > self.out.lines.len() {
            for k in 0..self.tb.ents.len() {
                if !self.has[k] && self.match_func(k)? {
                    self.create_treenode(Some(k), None)?;
                }
            }
        }
        Ok(0)
    }

    /// get_next_fs + add_matching_lines (modo lista)
    fn add_matching_lines(&mut self, dir: bool) -> Result<i32, PrecisaC> {
        let mut ord = self.tb.order(dir);
        let mut pos = 0usize;
        let mut nlines = 0;
        let listall = self.listall();
        loop {
            let mut found = None;
            if listall {
                if pos < ord.len() {
                    found = Some(ord[pos]);
                    pos += 1;
                }
            } else {
                loop {
                    while pos < ord.len() {
                        let k = ord[pos];
                        pos += 1;
                        if self.match_func(k)? {
                            found = Some(k);
                            break;
                        }
                    }
                    if found.is_none() && self.flags & FL_NOSWAPMATCH == 0 && self.m_target.is_none() && self.m_source.is_some() {
                        self.m_target = self.m_source.take();
                        ord = self.tb.order(dir);
                        pos = 0;
                        continue;
                    }
                    break;
                }
            }
            let Some(k) = found else { break };
            self.add_line(k, None);
            nlines += 1;
            if self.flags & FL_FIRSTONLY != 0 {
                break;
            }
            self.flags |= FL_NOSWAPMATCH;
        }
        Ok(if nlines > 0 { 0 } else { -1 })
    }

    fn enable_extra_target_match(&mut self) {
        let t = self.m_target.clone().unwrap();
        let tgt = if self.flags & FL_NOCACHE != 0 {
            t
        } else {
            match lm::resolve_path(&t, self.cache.as_mut()) {
                Some(c) => c,
                None => return,
            }
        };
        let k = self.tb.find_mountpoint(&tgt, BACK, self.cache.as_mut());
        if let Some(k) = k {
            if let Some(m) = self.tb.ents[k].target.clone() {
                if m != tgt {
                    self.m_target = Some(m);
                }
            }
        }
    }
}

fn column_by_name(n: &[u8], v241: bool) -> Option<C> {
    INFOS.iter().find(|i| (v241 || !i.so241) && i.name.as_bytes().eq_ignore_ascii_case(n)).map(|i| i.c)
}

/// string_add_to_idarray. None = erro (o C sai com 1, às vezes com mensagem).
fn add_columns(list: &[u8], cols: &mut Vec<C>, max: usize, v241: bool) -> Option<()> {
    if list.is_empty() {
        return None;
    }
    let l = if list[0] == b'+' {
        &list[1..]
    } else {
        cols.clear();
        list
    };
    if l.is_empty() {
        return None;
    }
    let mut begin: Option<usize> = None;
    let mut p = 0;
    while p < l.len() {
        if cols.len() >= max {
            return None;
        }
        if begin.is_none() {
            begin = Some(p);
        }
        let mut end = None;
        if l[p] == b',' {
            end = Some(p);
        }
        if p + 1 == l.len() {
            end = Some(p + 1);
        }
        if let Some(e) = end {
            let b = begin.unwrap();
            if e <= b {
                return None;
            }
            cols.push(column_by_name(&l[b..e], v241)?);
            begin = None;
            if e == l.len() {
                break;
            }
        }
        p += 1;
    }
    Some(())
}

fn var_depuracao() -> bool {
    for (k, _) in std::env::vars_os() {
        let k = k.to_string_lossy();
        if (k.starts_with("LIBMOUNT_") && k != "LIBMOUNT_FSTAB") || k.starts_with("LIBSMARTCOLS_") || k.starts_with("LIBBLKID_") {
            return true;
        }
    }
    false
}

pub fn main(argv: Vec<Vec<u8>>) -> i32 {
    let orig = argv.clone();
    match run(argv) {
        Ok(rc) => rc,
        Err(PrecisaC) => crate::comum::repassa_c("findmnt", &orig),
    }
}

fn run(mut argv: Vec<Vec<u8>>) -> Result<i32, PrecisaC> {
    let prog = short_name(&argv[0]);
    let v241 = !scols::compat239();
    if var_depuracao() || unsafe { libc::isatty(1) } == 1 {
        return Err(PrecisaC);
    }
    let lo = longopts(v241);
    let optstring: &[u8] = if v241 { b"AabCcDd:ehIiJfF:o:O:p::PQ:klmM:nN:rst:uvRS:T:Uw:VxyH" } else { b"AabCcDd:ehiJfF:o:O:p::PklmM:nN:rst:uvRS:T:Uw:Vxy" };
    let mut g = Getopt::new();
    g.opterr = false;
    let mut li = 0;
    let mut flags: u32 = FL_TREE;
    let mut dir = FWD;
    let mut tabfiles: Vec<Vec<u8>> = Vec::new();
    let mut outarg: Option<Vec<u8>> = None;
    let mut tabtype = TabType::None;
    let mut force_tree = false;
    let mut m_fstype = None;
    let mut m_options = None;
    let mut m_source: Option<Vec<u8>> = None;
    let mut m_target: Option<Vec<u8>> = None;
    let mut m_majmin: Option<(u32, u32)> = None;
    let mut excl_seen: Vec<i32> = vec![0; EXCL.len()];

    let set_source = |d: &[u8], flags: &mut u32, ms: &mut Option<Vec<u8>>, mm: &mut Option<(u32, u32)>| {
        if let Some(x) = lm::scan_majmin_d(d) {
            *mm = Some(x);
            *flags |= FL_NOSWAPMATCH;
        } else {
            *ms = Some(d.to_vec());
        }
    };

    loop {
        let c = g.next(&mut argv, optstring, Some(&lo), &mut li, false);
        if c == -1 {
            break;
        }
        for (e, grp) in EXCL.iter().enumerate() {
            if grp.contains(&c) {
                if excl_seen[e] == 0 {
                    excl_seen[e] = c;
                } else if excl_seen[e] != c {
                    return Err(PrecisaC);
                }
            }
        }
        let arg = g.optarg.clone();
        match c {
            0x41 /* A */ => flags |= FL_ALL,
            0x61 /* a */ => flags |= FL_ASCII,
            0x62 /* b */ => flags |= FL_BYTES,
            0x43 /* C */ => flags |= FL_NOCACHE,
            0x63 /* c */ => flags |= FL_CANONICALIZE,
            0x64 /* d */ => {
                let a = arg.unwrap_or_default();
                if a == b"forward" {
                    dir = FWD;
                } else if a == b"backward" {
                    dir = BACK;
                } else {
                    return Err(PrecisaC);
                }
            }
            0x69 /* i */ => flags |= FL_INVERT,
            0x4a /* J */ => flags |= FL_JSON,
            0x66 /* f */ => flags |= FL_FIRSTONLY,
            0x46 /* F */ => tabfiles.push(arg.unwrap_or_default()),
            0x75 /* u */ => {}
            0x6f /* o */ => outarg = arg,
            0x4f /* O */ => m_options = arg,
            0x50 /* P */ => {
                flags |= FL_EXPORT;
                flags &= !FL_TREE;
            }
            0x73 /* s */ => {
                tabtype = TabType::Fstab;
                flags &= !FL_TREE;
            }
            0x6b /* k */ => tabtype = TabType::Kernel,
            O_KERNEL => match arg.as_deref() {
                None | Some(b"mountinfo") => tabtype = TabType::Kernel,
                _ => return Err(PrecisaC),
            },
            0x74 /* t */ => m_fstype = arg,
            0x72 /* r */ => {
                flags &= !FL_TREE;
                flags |= FL_RAW;
            }
            0x6c /* l */ => flags &= !FL_TREE,
            0x6e /* n */ => flags |= FL_NOHEADINGS,
            0x76 /* v */ => flags |= FL_NOFSROOT,
            0x53 /* S */ => {
                set_source(&arg.unwrap_or_default(), &mut flags, &mut m_source, &mut m_majmin);
                flags |= FL_NOSWAPMATCH;
            }
            0x4d /* M */ | 0x54 /* T */ => {
                if c == 0x4d {
                    flags |= FL_STRICTTARGET;
                }
                m_target = arg;
                flags |= FL_NOSWAPMATCH;
            }
            0x79 /* y */ => flags |= FL_SHELLVAR,
            O_TREE => force_tree = true,
            O_PSEUDO => flags |= FL_PSEUDO,
            O_REAL => flags |= FL_REAL,
            // o resto (ajuda, versão, -m, -N, -p, -x, -D, -I, -e, -R, -U, -Q, -H, -w, --verbose,
            // --vfs-all, --shadowed, --hyperlink, --id, --uniq-id, --output-all) e erros: C
            _ => return Err(PrecisaC),
        }
    }
    let _ = (FL_EVALUATE, FL_SUBMOUNTS, FL_POLL, FL_UNIQ, FL_VERBOSE, FL_VFS_ALL, FL_SHADOWED, FL_BYTES);

    let ninfos = INFOS.iter().filter(|i| v241 || !i.so241).count();
    let max = ninfos * 2;
    let mut cols: Vec<C> = vec![C::Target, C::Source, C::Fstype, C::Options];
    if let Some(o) = &outarg {
        add_columns(o, &mut cols, max, v241).ok_or(PrecisaC)?;
    }
    if cols.iter().any(|&c| !info(c).feito) {
        return Err(PrecisaC);
    }
    if tabtype == TabType::None {
        tabtype = TabType::Kernel;
    }
    let mut optind = g.optind;
    if optind < argv.len() && (m_source.is_some() || m_target.is_some()) {
        return Err(PrecisaC);
    }
    if optind < argv.len() {
        let a = argv[optind].clone();
        set_source(&a, &mut flags, &mut m_source, &mut m_majmin);
        optind += 1;
    }
    if optind < argv.len() {
        m_target = Some(argv[optind].clone());
    }
    let defined_any = m_source.is_some() || m_target.is_some() || m_fstype.is_some() || m_options.is_some() || m_majmin.is_some();
    let _ = defined_any;
    if flags & FL_FIRSTONLY != 0 || m_target.is_some() || m_source.is_some() || m_majmin.is_some() {
        flags &= !FL_TREE;
    }
    if flags & FL_NOSWAPMATCH == 0 && m_target.is_none() {
        if let Some(x) = &m_source {
            if x.starts_with(b"LABEL=") || x.starts_with(b"UUID=") || x.starts_with(b"PARTLABEL=") || x.starts_with(b"PARTUUID=") {
                flags |= FL_NOSWAPMATCH;
            }
        }
    }

    // leitura das tabelas
    let mut errs: Vec<u8> = Vec::new();
    let mut tb = lm::Table::new();
    let nfiles = tabfiles.len();
    let mut idx = 0;
    loop {
        let path: Vec<u8> = if nfiles > 0 {
            tabfiles[idx].clone()
        } else if tabtype == TabType::Fstab {
            std::env::var_os("LIBMOUNT_FSTAB").map(|v| {
                use std::os::unix::ffi::OsStringExt;
                v.into_vec()
            }).unwrap_or_else(|| b"/etc/fstab".to_vec())
        } else if unsafe { libc::access(b"/proc/self/mountinfo\0".as_ptr() as *const libc::c_char, libc::R_OK) } == 0 {
            b"/proc/self/mountinfo".to_vec()
        } else {
            b"/proc/mounts".to_vec()
        };
        idx += 1;
        let mut cb = |line: usize| {
            let mut m = prog.clone();
            m.extend_from_slice(b": ");
            m.extend_from_slice(&path);
            m.extend_from_slice(format!(": parse error at line {} -- ignored\n", line).as_bytes());
            errs.extend_from_slice(&m);
        };
        let r = if tabtype == TabType::Fstab {
            match lm::stat_ok(&path) {
                None => Err(LerErro::Errno(crate::comum::errno())),
                Some(st) => {
                    if st.st_mode & libc::S_IFMT != libc::S_IFREG {
                        return Err(PrecisaC);
                    }
                    tb.fmt = lm::Fmt::Fstab;
                    tb.parse_file(&path, v241, true, &mut cb)
                }
            }
        } else {
            tb.parse_file(&path, v241, true, &mut cb)
        };
        match r {
            Ok(()) => {}
            Err(LerErro::C) => return Err(PrecisaC),
            Err(LerErro::Errno(e)) => {
                crate::comum::eprint_bytes(&errs);
                let mut m = b"can't read ".to_vec();
                m.extend_from_slice(&path);
                crate::comum::warn(&prog, &m, e);
                let mut out = Out::new();
                fim(&mut out, &prog, 1, 1);
            }
        }
        if idx >= nfiles {
            break;
        }
    }

    if cols.iter().any(|&c| c == C::VfsOptions || c == C::FsOptions) && tb.fmt != lm::Fmt::Mountinfo && !tb.ents.is_empty() {
        // no formato fstab essas colunas vêm da tabela de opções do kernel (optmap): o C faz
        return Err(PrecisaC);
    }

    let istree = tb.ents.last().map(|f| f.kernel && f.root.is_some()).unwrap_or(false);
    if istree && force_tree {
        flags |= FL_TREE;
    }
    if flags & FL_TREE != 0 && (nfiles > 1 || !istree) {
        flags &= !FL_TREE;
    }
    if flags & FL_TREE != 0 {
        // ids repetidos ou zerados: o C pode entrar em laço ou mudar entre versões
        let mut ids: Vec<i32> = tb.ents.iter().map(|f| f.id).collect();
        ids.sort();
        if ids.windows(2).any(|w| w[0] == w[1]) {
            return Err(PrecisaC);
        }
    }

    let mut cache = None;
    if flags & FL_NOCACHE == 0 {
        let mut c = Cache::new();
        if tabtype == TabType::Fstab || tabtype == TabType::Mtab {
            let p: &[u8] = if unsafe { libc::access(b"/proc/self/mountinfo\0".as_ptr() as *const libc::c_char, libc::R_OK) } == 0 {
                b"/proc/self/mountinfo"
            } else {
                b"/proc/mounts"
            };
            let mut t2 = lm::Table::new();
            if t2.parse_file(p, v241, false, &mut |_| {}).is_ok() {
                c.mountinfo = Some(t2.ents);
            }
        }
        cache = Some(c);
    }

    // tabela de saída
    let mut out = scols::Table::new();
    out.fmt = if flags & FL_JSON != 0 {
        scols::Fmt::Json
    } else if flags & FL_EXPORT != 0 {
        scols::Fmt::Export
    } else if flags & FL_RAW != 0 {
        scols::Fmt::Raw
    } else {
        scols::Fmt::Human
    };
    // a ordem de prioridade no C: json > export > raw
    out.shellvar = flags & FL_SHELLVAR != 0;
    out.ascii = flags & FL_ASCII != 0;
    out.noheadings = flags & FL_NOHEADINGS != 0;
    if flags & FL_JSON != 0 {
        out.name = Some(b"filesystems".to_vec());
    }
    for &c in &cols {
        let inf = info(c);
        let mut fl = inf.flags;
        if flags & FL_TREE == 0 {
            fl &= !scols::FL_TREE;
        }
        let mut col = Col::new(Some(inf.name.as_bytes()), inf.whint, fl);
        if flags & FL_JSON != 0 {
            col.json = match c {
                C::Id | C::Parent | C::Freq | C::Passno | C::Tid => Json::Num,
                _ => Json::Str,
            };
        }
        out.add_col(col);
    }

    let n = tb.ents.len();
    let mut f = Find {
        flags,
        v241,
        cols: cols.clone(),
        m_source,
        m_target,
        m_fstype,
        m_options,
        m_majmin,
        cache,
        tb,
        out,
        has: vec![false; n],
        line_of: vec![None; n],
    };
    if f.mount_compatible() {
        return Err(PrecisaC);
    }

    let mut rc;
    if f.flags & FL_TREE != 0 {
        rc = f.create_treenode(None, None)?;
    } else {
        rc = f.add_matching_lines(dir)?;
        if rc != 0 && tabtype == TabType::Kernel && f.flags & FL_NOSWAPMATCH != 0 && f.flags & FL_STRICTTARGET == 0 && f.m_target.is_some() {
            f.enable_extra_target_match();
            rc = f.add_matching_lines(dir)?;
        }
    }
    let mut buf = Vec::new();
    if rc == 0 {
        f.out.print(&mut buf)?;
    }
    crate::comum::eprint_bytes(&errs);
    let mut o = Out::new();
    o.put(&buf);
    fim(&mut o, &prog, if rc != 0 { 1 } else { 0 }, 1)
}
