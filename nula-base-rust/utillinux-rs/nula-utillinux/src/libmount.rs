//! Um pedaço da libmount (util-linux, licença LGPL-2.1-or-later) em Rust: o bastante pro findmnt
//! ler tabelas (mountinfo, fstab, /proc/mounts) e achar entradas do mesmo jeito que o C.
//!
//! Tudo que precisaria da libblkid (LABEL=, UUID=, ...) ou de casos raros (/dev/root, formato
//! swaps, pasta de fstab) devolve `PrecisaC`: quem chama passa a vez pro findmnt em C.
//!
//! Diferenças entre versões (2.39 = Ubuntu daqui, 2.41 = Void): a lista de sistemas "pseudo"
//! ganhou fuse.portal e pidfs; e uma opção que começa com '=' virou erro no ul_optstr_next.
//! `v241 = false` faz como o 2.39.

use crate::scols::PrecisaC;

pub const FWD: bool = true; // MNT_ITER_FORWARD
pub const BACK: bool = false;

#[derive(Clone, Default)]
pub struct Fs {
    pub id: i32,
    pub parent: i32,
    pub maj: u32,
    pub min: u32,
    pub root: Option<Vec<u8>>,
    pub target: Option<Vec<u8>>,
    pub source: Option<Vec<u8>>,
    pub tag: bool,
    pub fstype: Option<Vec<u8>>,
    pub vfs_opts: Option<Vec<u8>>,
    pub fs_opts: Option<Vec<u8>>,
    pub optstr: Option<Vec<u8>>,
    pub opt_fields: Option<Vec<u8>>,
    pub freq: i32,
    pub passno: i32,
    pub tid: i32,
    pub kernel: bool,
    pub pseudo: bool,
    pub net: bool,
    pub swap: bool,
}

impl Fs {
    /// mnt_fs_get_srcpath: NULL quando a origem é uma etiqueta (LABEL=...)
    pub fn srcpath(&self) -> Option<&[u8]> {
        if self.tag {
            None
        } else {
            self.source.as_deref()
        }
    }
    pub fn devno_nonzero(&self) -> bool {
        self.maj != 0 || self.min != 0
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Fmt {
    Guess,
    Fstab,
    Mountinfo,
}

pub struct Table {
    pub ents: Vec<Fs>,
    pub fmt: Fmt,
}

// ---------------------------------------------------------------- funções de texto (C)

fn is_space(c: u8) -> bool {
    c == b' ' || (b'\t'..=b'\r').contains(&c)
}

/// strtol(s, &end, 10) como na glibc. Devolve (valor long, fim, erro de faixa). Se não houver
/// dígitos, fim = 0 (o próprio começo).
fn strtol(s: &[u8]) -> (i64, usize, bool) {
    let mut i = 0;
    while i < s.len() && is_space(s[i]) {
        i += 1;
    }
    let mut neg = false;
    if i < s.len() && (s[i] == b'+' || s[i] == b'-') {
        neg = s[i] == b'-';
        i += 1;
    }
    let d0 = i;
    let mut v: u128 = 0;
    while i < s.len() && s[i].is_ascii_digit() {
        if v < (1u128 << 70) {
            v = v * 10 + (s[i] - b'0') as u128;
        }
        i += 1;
    }
    if i == d0 {
        return (0, 0, false);
    }
    if neg {
        if v > (i64::MAX as u128) + 1 {
            (i64::MIN, i, true)
        } else {
            ((v as i128).wrapping_neg() as i64, i, false)
        }
    } else if v > i64::MAX as u128 {
        (i64::MAX, i, true)
    } else {
        (v as i64, i, false)
    }
}

/// strtoul (base 10) como na glibc, pro %u do scanf: devolve (valor, fim) ou None sem dígitos.
fn scan_u(s: &[u8]) -> Option<(u64, usize)> {
    let mut i = 0;
    while i < s.len() && is_space(s[i]) {
        i += 1;
    }
    let mut neg = false;
    if i < s.len() && (s[i] == b'+' || s[i] == b'-') {
        neg = s[i] == b'-';
        i += 1;
    }
    let d0 = i;
    let mut v: u128 = 0;
    while i < s.len() && s[i].is_ascii_digit() {
        if v < (1u128 << 70) {
            v = v * 10 + (s[i] - b'0') as u128;
        }
        i += 1;
    }
    if i == d0 {
        return None;
    }
    let r = if v > u64::MAX as u128 { u64::MAX } else if neg { (v as u64).wrapping_neg() } else { v as u64 };
    Some((r, i))
}

/// %d do scanf: (int) strtol
pub fn scan_d(s: &[u8]) -> Option<(i32, usize)> {
    let (v, e, _) = strtol(s);
    if e == 0 {
        return None;
    }
    Some((v as i32, e))
}

/// sscanf(s, "%u:%u")
fn scan_majmin(s: &[u8]) -> Option<(u32, u32)> {
    let (a, e) = scan_u(s)?;
    if s.get(e) != Some(&b':') {
        return None;
    }
    let (b, _) = scan_u(&s[e + 1..])?;
    Some((a as u32, b as u32))
}

/// sscanf(s, "%d:%d") == 2 (usado no -S / argumento MAJ:MIN)
pub fn scan_majmin_d(s: &[u8]) -> Option<(u32, u32)> {
    let (a, e) = scan_d(s)?;
    if s.get(e) != Some(&b':') {
        return None;
    }
    let (b, _) = scan_d(&s[e + 1..])?;
    Some((a as u32, b as u32))
}

fn skip_sep(s: &[u8], mut i: usize) -> usize {
    while i < s.len() && (s[i] == b' ' || s[i] == b'\t') {
        i += 1;
    }
    i
}

fn skip_nonsep(s: &[u8], mut i: usize) -> usize {
    while i < s.len() && !(s[i] == b' ' || s[i] == b'\t') {
        i += 1;
    }
    i
}

fn trunc_nul(mut v: Vec<u8>) -> Vec<u8> {
    if let Some(k) = v.iter().position(|&c| c == 0) {
        v.truncate(k);
    }
    v
}

/// unmangle(): pega o próximo campo (até espaço/tab) e troca \ooo pelo byte. None = campo vazio.
fn unmangle(s: &[u8], i: usize) -> (Option<Vec<u8>>, usize) {
    let e = skip_nonsep(s, i);
    if e == i {
        return (None, e);
    }
    let t = &s[i..e];
    let mut out = Vec::with_capacity(t.len());
    let mut k = 0;
    let oct = |c: u8| (b'0'..=b'7').contains(&c);
    while k < t.len() {
        if t[k] == b'\\' && k + 3 < t.len() && oct(t[k + 1]) && oct(t[k + 2]) && oct(t[k + 3]) {
            let v = 64u32 * (t[k + 1] & 7) as u32 + 8 * (t[k + 2] & 7) as u32 + (t[k + 3] & 7) as u32;
            out.push(v as u8);
            k += 4;
        } else {
            out.push(t[k]);
            k += 1;
        }
    }
    (Some(trunc_nul(out)), e)
}

/// next_s32: (valor, novo índice, ok)
fn next_s32(s: &[u8], i: usize) -> (i32, usize, bool) {
    if i >= s.len() {
        return (0, i, true); // "if (!s || !*s) return s" sem mexer em rc (rc continua 0)
    }
    let (v, e, range) = strtol(&s[i..]);
    if e == 0 {
        return (v as i32, i, false);
    }
    let end = i + e;
    let ok = !range && (end >= s.len() || s[end] == b' ' || s[end] == b'\t');
    (v as i32, end, ok)
}

// ---------------------------------------------------------------- etiquetas e tipos

/// blkid_parse_tag_string + mnt_valid_tagname
pub fn is_valid_tag(src: &[u8]) -> bool {
    let Some(k) = src.iter().position(|&c| c == b'=') else { return false };
    let name = &src[..k];
    let mut val = &src[k + 1..];
    if let Some(&q) = val.first() {
        if q == b'"' || q == b'\'' {
            val = &val[1..];
            match val.iter().rposition(|&c| c == q) {
                Some(e) => val = &val[..e],
                None => return false,
            }
        }
    }
    if val.is_empty() {
        return false;
    }
    matches!(name, b"ID" | b"UUID" | b"LABEL" | b"PARTUUID" | b"PARTLABEL")
}

const PSEUDOFS: &[&str] = &[
    "anon_inodefs", "apparmorfs", "autofs", "bdev", "binder", "binfmt_misc", "bpf", "cgroup", "cgroup2", "configfs", "cpuset",
    "debugfs", "devfs", "devpts", "devtmpfs", "dlmfs", "dmabuf", "drm", "efivarfs", "fuse", "fuse.archivemount", "fuse.avfsd",
    "fuse.dumpfs", "fuse.encfs", "fuse.gvfs-fuse-daemon", "fuse.gvfsd-fuse", "fuse.lxcfs", "fuse.portal", "fuse.rofiles-fuse",
    "fuse.vmware-vmblock", "fuse.xwmfs", "fusectl", "hugetlbfs", "ipathfs", "mqueue", "nfsd", "none", "nsfs", "overlay", "pidfs",
    "pipefs", "proc", "pstore", "ramfs", "resctrl", "rootfs", "rpc_pipefs", "securityfs", "selinuxfs", "smackfs", "sockfs",
    "spufs", "sysfs", "tmpfs", "tracefs", "vboxsf", "virtiofs",
];

fn is_pseudofs(t: &[u8], v241: bool) -> bool {
    if !v241 && (t == b"fuse.portal" || t == b"pidfs") {
        return false;
    }
    PSEUDOFS.iter().any(|p| p.as_bytes() == t)
}

fn is_netfs(t: &[u8]) -> bool {
    t == b"cifs" || t == b"smb3" || t == b"smbfs" || t.starts_with(b"nfs") || t == b"afs" || t == b"ncpfs" || t == b"glusterfs"
        || t == b"fuse.curlftpfs" || t == b"fuse.sshfs" || t.starts_with(b"9p")
}

fn set_fstype(fs: &mut Fs, t: Vec<u8>, v241: bool) {
    fs.pseudo = false;
    fs.net = false;
    fs.swap = false;
    if is_pseudofs(&t, v241) {
        fs.pseudo = true;
    } else if is_netfs(&t) {
        fs.net = true;
    } else if t == b"swap" {
        fs.swap = true;
    }
    fs.fstype = Some(t);
}

fn set_source(fs: &mut Fs, s: Vec<u8>) {
    fs.tag = is_valid_tag(&s);
    fs.source = Some(s);
}

// ---------------------------------------------------------------- opções (optstr.c)

pub enum Next {
    Opt { name: usize, namesz: usize, val: Option<(usize, usize)>, next: usize },
    End,
    Err,
}

/// ul_optstr_next a partir de `pos` (a string acaba no fim do slice)
pub fn optstr_next(s: &[u8], pos: usize, v241: bool) -> Next {
    let mut o0 = pos;
    while o0 < s.len() && s[o0] == b',' {
        o0 += 1;
    }
    let mut start: Option<usize> = None;
    let mut sep: Option<usize> = None;
    let mut open = false;
    let mut p = o0;
    while p < s.len() {
        let c = s[p];
        if start.is_none() && c == b'=' && v241 {
            return Next::Err;
        }
        if start.is_none() {
            start = Some(p);
        }
        let st = start.unwrap();
        if c == b'"' {
            open = !open;
        }
        if open {
            p += 1;
            continue;
        }
        if sep.is_none() && p > st && c == b'=' {
            sep = Some(p);
        }
        let stop = if c == b',' && (p == o0 || s[p - 1] != b'\\') {
            Some(p)
        } else if p + 1 == s.len() {
            Some(p + 1)
        } else {
            None
        };
        if let Some(stop) = stop {
            if stop <= st {
                return Next::Err;
            }
            let namesz = match sep {
                Some(x) => x - st,
                None => stop - st,
            };
            let next = if stop < s.len() { stop + 1 } else { stop };
            let val = sep.map(|x| (x + 1, stop - x - 1));
            return Next::Opt { name: st, namesz, val, next };
        }
        p += 1;
    }
    Next::End
}

pub enum Loc {
    Found { begin: usize, end: usize, val: Option<(usize, usize)> },
    NotFound,
    Err,
}

/// mnt_optstr_locate_option
pub fn locate(s: &[u8], name: &[u8], v241: bool) -> Loc {
    if v241 && name.is_empty() {
        return Loc::NotFound;
    }
    let mut pos = 0;
    loop {
        match optstr_next(s, pos, v241) {
            Next::Opt { name: n, namesz, val, next } => {
                if namesz == name.len() && &s[n..n + namesz] == name {
                    let end = if s[next - 1] == b',' { next - 1 } else { next };
                    return Loc::Found { begin: n, end, val };
                }
                pos = next;
            }
            Next::End => return Loc::NotFound,
            Next::Err => return Loc::Err,
        }
    }
}

/// mnt_optstr_remove_option: true se achou e tirou
fn remove_option(s: &mut Vec<u8>, name: &[u8], v241: bool) -> bool {
    let (begin, mut end) = match locate(s, name, v241) {
        Loc::Found { begin, end, .. } => (begin, end),
        _ => return false,
    };
    if (begin == 0 || s[begin - 1] == b',') && s.get(end) == Some(&b',') {
        end += 1;
    }
    s.drain(begin..end);
    if begin == s.len() && begin > 0 && s[begin - 1] == b',' {
        s.truncate(begin - 1);
    }
    true
}

/// merge_optstr (fs.c): junta opções VFS e do sistema de arquivos cuidando de ro/rw
fn merge_optstr(vfs: Option<&[u8]>, fs: Option<&[u8]>, v241: bool) -> Option<Vec<u8>> {
    match (vfs, fs) {
        (None, None) => None,
        (None, Some(f)) => Some(f.to_vec()),
        (Some(v), None) => Some(v.to_vec()),
        (Some(v), Some(f)) => {
            if v == f {
                return Some(v.to_vec());
            }
            let mut p = v.to_vec();
            p.push(b',');
            p.extend_from_slice(f);
            let mut rw = 0;
            let mut ro = 0;
            rw += remove_option(&mut p, b"rw", v241) as i32;
            rw += remove_option(&mut p, b"rw", v241) as i32;
            if rw != 2 {
                ro += remove_option(&mut p, b"ro", v241) as i32;
                if ro + rw < 2 {
                    ro += remove_option(&mut p, b"ro", v241) as i32;
                }
            }
            let mut r = Vec::with_capacity(p.len() + 3);
            if p.is_empty() {
                r.extend_from_slice(if ro != 0 { b"ro" } else { b"rw" });
            } else {
                r.extend_from_slice(if ro != 0 { b"ro," } else { b"rw," });
                r.extend_from_slice(&p);
            }
            Some(r)
        }
    }
}

/// mnt_match_options(optstr, pattern)
pub fn match_options(optstr: Option<&[u8]>, pat: &[u8], v241: bool) -> bool {
    if let Some(o) = optstr {
        if pat.is_empty() && o.is_empty() {
            return true;
        }
    }
    let mut m = true;
    let mut pos = 0;
    while m {
        let (mut ni, mut namesz, pv, next) = match optstr_next(pat, pos, v241) {
            Next::Opt { name, namesz, val, next } => (name, namesz, val, next),
            _ => break,
        };
        pos = next;
        let mut no = false;
        if pat[ni] == b'+' {
            ni += 1;
            namesz -= 1;
        } else if pat[ni..].starts_with(b"no") {
            no = true;
            ni += 2;
            namesz -= 2;
            let c = pat.get(ni).copied().unwrap_or(0);
            if c == 0 || c == b',' {
                m = false;
                break;
            }
        }
        let cur = pat.get(ni).copied().unwrap_or(0);
        // rc: 0 achou, 1 não achou, -1 erro
        let mut val: Option<(usize, usize)> = None;
        let mut rc = match optstr {
            Some(o) if !o.is_empty() && cur != 0 => match locate(o, &pat[ni..ni + namesz], v241) {
                Loc::Found { val: v, .. } => {
                    val = v;
                    0
                }
                Loc::NotFound => 1,
                Loc::Err => -1,
            },
            _ if cur == 0 => 0,
            _ => 1,
        };
        if rc == 0 {
            if let Some((ps, pl)) = pv {
                if pl > 0 {
                    let (vs, vl) = val.unwrap_or((0, 0));
                    let o = optstr.unwrap_or(b"");
                    if pl != vl || pat[ps..ps + pl] != o[vs..vs + vl] {
                        rc = 1;
                    }
                }
            }
        }
        m = match rc {
            0 => !no,
            1 => no,
            _ => false,
        };
    }
    m
}

/// match_fstype (lib/match.c)
pub fn match_fstype(t: &[u8], pattern: &[u8]) -> bool {
    let at = |i: usize| pattern.get(i).copied().unwrap_or(0);
    let ncase = |i: usize| -> bool {
        // strncasecmp(pattern+i, t, len) == 0
        if pattern.len() < i || pattern.len() - i < t.len() {
            return false;
        }
        pattern[i..i + t.len()].eq_ignore_ascii_case(t)
    };
    let mut p = 0;
    let mut no = false;
    if pattern.starts_with(b"no") {
        no = true;
        p = 2;
    }
    let len = t.len();
    loop {
        if pattern.len() >= p + 2 && &pattern[p..p + 2] == b"no" && ncase(p + 2) && (at(p + len + 2) == 0 || at(p + len + 2) == b',') {
            return false;
        }
        if ncase(p) && (at(p + len) == 0 || at(p + len) == b',') {
            return !no;
        }
        match pattern[p.min(pattern.len())..].iter().position(|&c| c == b',') {
            Some(k) => p = p + k + 1,
            None => break,
        }
    }
    no
}

// ---------------------------------------------------------------- caminhos

fn next_seg(s: &[u8], pos: usize) -> (Option<usize>, usize) {
    let mut st = pos;
    while st + 1 < s.len() && s[st] == b'/' && s[st + 1] == b'/' {
        st += 1;
    }
    if st >= s.len() {
        return (None, 0);
    }
    let mut sz = 1;
    let mut p = st + 1;
    while p < s.len() && s[p] != b'/' {
        sz += 1;
        p += 1;
    }
    (Some(st), sz)
}

/// streq_paths: compara caminhos ignorando barras repetidas e a barra do fim
pub fn streq_paths(a: Option<&[u8]>, b: Option<&[u8]>) -> bool {
    let (Some(a), Some(b)) = (a, b) else { return false };
    let (mut ai, mut bi) = (0, 0);
    loop {
        let (asg, asz) = next_seg(a, ai);
        let (bsg, bsz) = next_seg(b, bi);
        if asz + bsz == 0 {
            return true;
        }
        if asz + bsz == 1 && (asg.map(|k| a[k] == b'/').unwrap_or(false) || bsg.map(|k| b[k] == b'/').unwrap_or(false)) {
            return true;
        }
        let (Some(x), Some(y)) = (asg, bsg) else { return false };
        if asz != bsz || a[x..x + asz] != b[y..y + bsz] {
            return false;
        }
        ai = x + asz;
        bi = y + bsz;
    }
}

fn cpath(p: &[u8]) -> Vec<u8> {
    let mut v = p.to_vec();
    v.push(0);
    v
}

pub fn realpath(p: &[u8]) -> Option<Vec<u8>> {
    let c = cpath(p);
    let r = unsafe { libc::realpath(c.as_ptr() as *const libc::c_char, std::ptr::null_mut()) };
    if r.is_null() {
        return None;
    }
    let v = unsafe { std::ffi::CStr::from_ptr(r).to_bytes().to_vec() };
    unsafe { libc::free(r as *mut libc::c_void) };
    Some(v)
}

pub fn stat_ok(p: &[u8]) -> Option<libc::stat> {
    let c = cpath(p);
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe { libc::stat(c.as_ptr() as *const libc::c_char, &mut st) } == 0 {
        Some(st)
    } else {
        None
    }
}

/// canonicalize_path (lib/canonicalize.c), com o caso do device-mapper
pub fn canonicalize_path(p: &[u8]) -> Option<Vec<u8>> {
    if p.is_empty() {
        return None;
    }
    let Some(can) = realpath(p) else { return Some(p.to_vec()) };
    if let Some(k) = can.iter().rposition(|&c| c == b'/') {
        let base = &can[k..];
        if base.starts_with(b"/dm-") && base.get(4).map(|c| c.is_ascii_digit()).unwrap_or(false) {
            if let Some(st) = stat_ok(&can) {
                if st.st_mode & libc::S_IFMT == libc::S_IFBLK {
                    let name = &can[k + 1..];
                    let sys = format!("/sys/block/{}/dm/name", String::from_utf8_lossy(name));
                    if let Ok(d) = std::fs::read(&sys) {
                        // fgets de até 255 bytes, tira o último caractere
                        let line: Vec<u8> = match d.iter().position(|&c| c == b'\n') {
                            Some(e) => d[..=e].to_vec(),
                            None => d.clone(),
                        };
                        if line.len() > 1 && !line.contains(&0) {
                            let mut dm = b"/dev/mapper/".to_vec();
                            dm.extend_from_slice(&line[..line.len() - 1]);
                            if unsafe { libc::access(cpath(&dm).as_ptr() as *const libc::c_char, libc::F_OK) } == 0 {
                                return Some(dm);
                            }
                        }
                    }
                }
            }
        }
    }
    Some(can)
}

pub fn absolute_path(p: &[u8]) -> Option<Vec<u8>> {
    if p.first() == Some(&b'/') {
        return None;
    }
    let cwd = std::env::current_dir().ok()?;
    use std::os::unix::ffi::OsStrExt;
    let mut cwd = cwd.as_os_str().as_bytes().to_vec();
    let mut path = p;
    if path.starts_with(b"./") {
        path = &path[2..];
    } else if path == b"." {
        path = b"";
    }
    if path.is_empty() {
        return Some(cwd);
    }
    cwd.push(b'/');
    cwd.extend_from_slice(path);
    Some(cwd)
}

/// libmnt_cache: só a parte de caminhos (as etiquetas iriam pra libblkid)
pub struct Cache {
    ents: Vec<(Vec<u8>, Vec<u8>)>,
    pub mountinfo: Option<Vec<Fs>>,
}

impl Cache {
    pub fn new() -> Cache {
        Cache { ents: Vec::new(), mountinfo: None }
    }
    fn find(&self, p: &[u8]) -> Option<Vec<u8>> {
        self.ents.iter().find(|(k, _)| streq_paths(Some(p), Some(k))).map(|(_, v)| v.clone())
    }
}

fn canon_and_cache(p: &[u8], cache: Option<&mut Cache>) -> Option<Vec<u8>> {
    let r = canonicalize_path(p);
    if let (Some(v), Some(c)) = (&r, cache) {
        c.ents.push((p.to_vec(), v.clone()));
    }
    r
}

/// mnt_resolve_path
pub fn resolve_path(p: &[u8], cache: Option<&mut Cache>) -> Option<Vec<u8>> {
    match cache {
        Some(c) => {
            if let Some(v) = c.find(p) {
                return Some(v);
            }
            canon_and_cache(p, Some(c))
        }
        None => canon_and_cache(p, None),
    }
}

/// mnt_resolve_target
pub fn resolve_target(p: &[u8], cache: Option<&mut Cache>) -> Option<Vec<u8>> {
    let Some(c) = cache else { return resolve_path(p, None) };
    if c.mountinfo.is_none() {
        return resolve_path(p, Some(c));
    }
    if let Some(v) = c.find(p) {
        return Some(v);
    }
    let achou = c.mountinfo.as_ref().unwrap().iter().rev().any(|fs| fs.kernel && !fs.swap && streq_paths(fs.target.as_deref(), Some(p)));
    if achou {
        c.ents.push((p.to_vec(), p.to_vec()));
        return Some(p.to_vec());
    }
    canon_and_cache(p, Some(c))
}

/// mnt_resolve_spec: etiqueta precisaria da libblkid
pub fn resolve_spec(p: &[u8], cache: Option<&mut Cache>) -> Result<Option<Vec<u8>>, PrecisaC> {
    if is_valid_tag(p) {
        return Err(PrecisaC);
    }
    Ok(resolve_path(p, cache))
}

// ---------------------------------------------------------------- comparações de entradas

pub fn streq_srcpath(fs: &Fs, path: Option<&[u8]>) -> bool {
    let p = fs.srcpath();
    if !fs.pseudo {
        return streq_paths(p, path);
    }
    match (p, path) {
        (None, None) => true,
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// mnt_fs_match_target
pub fn match_target(fs: &Fs, target: &[u8], mut cache: Option<&mut Cache>) -> bool {
    let Some(t) = fs.target.as_deref() else { return false };
    let mut rc = streq_paths(Some(t), Some(target));
    if !rc {
        if let Some(c) = cache.as_deref_mut() {
            let cn = resolve_target(target, Some(c));
            rc = cn.is_some() && streq_paths(Some(t), cn.as_deref());
            if !rc && cn.is_some() && !fs.kernel && !fs.swap {
                let tcn = resolve_target(t, Some(c));
                rc = tcn.is_some() && tcn == cn;
            }
        }
    }
    rc
}

/// mnt_fs_match_source
pub fn match_source(fs: &Fs, source: &[u8], cache: Option<&mut Cache>) -> Result<bool, PrecisaC> {
    if streq_srcpath(fs, Some(source)) {
        return Ok(true);
    }
    let Some(fsrc) = fs.source.as_deref() else { return Ok(false) };
    if fs.tag && source == fsrc {
        return Ok(true);
    }
    let Some(c) = cache else { return Ok(false) };
    if fs.net || fs.pseudo {
        return Ok(false);
    }
    let Some(cn) = resolve_spec(source, Some(c))? else { return Ok(false) };
    let src = fs.srcpath();
    if src.is_some() && streq_srcpath(fs, Some(&cn)) {
        return Ok(true);
    }
    if let Some(s) = src {
        if let Some(r) = resolve_path(s, Some(c)) {
            if r == cn {
                return Ok(true);
            }
        }
        return Ok(false);
    }
    if !fs.tag {
        return Ok(false);
    }
    // a etiqueta do fs teria que ser lida do dispositivo (libblkid)
    Err(PrecisaC)
}

// ---------------------------------------------------------------- leitura das tabelas

pub enum LerErro {
    /// erro de leitura (errno), como o "can't read"
    Errno(i32),
    C,
}

impl From<PrecisaC> for LerErro {
    fn from(_: PrecisaC) -> Self {
        LerErro::C
    }
}

fn parse_table_line(fs: &mut Fs, s: &[u8], v241: bool) -> bool {
    fs.freq = 0;
    fs.passno = 0;
    let (p, mut i) = unmangle(s, 0);
    let Some(p) = p else { return false };
    set_source(fs, p);
    i = skip_sep(s, i);
    let (t, j) = unmangle(s, i);
    let Some(t) = t else { return false };
    fs.target = Some(t);
    i = skip_sep(s, j);
    let (ty, j) = unmangle(s, i);
    let Some(ty) = ty else { return false };
    set_fstype(fs, ty, v241);
    i = skip_sep(s, j);
    let (o, j) = unmangle(s, i);
    let Some(o) = o else { return true };
    fs.optstr = Some(o);
    i = skip_sep(s, j);
    if i >= s.len() {
        return true;
    }
    let (v, e, ok) = next_s32(s, i);
    fs.freq = v;
    if e < s.len() && !ok {
        return false;
    }
    i = skip_sep(s, e);
    if i >= s.len() {
        return true;
    }
    let (v, e, ok) = next_s32(s, i);
    fs.passno = v;
    if e < s.len() && !ok {
        return false;
    }
    true
}

fn parse_mountinfo_line(fs: &mut Fs, s: &[u8], v241: bool) -> bool {
    fs.kernel = true;
    let (v, i, ok) = next_s32(s, 0);
    fs.id = v;
    if i >= s.len() || !ok {
        return false;
    }
    let i = skip_sep(s, i);
    let (v, i, ok) = next_s32(s, i);
    fs.parent = v;
    if i >= s.len() || !ok {
        return false;
    }
    let i = skip_sep(s, i);
    let Some((a, b)) = scan_majmin(&s[i..]) else { return false };
    fs.maj = a;
    fs.min = b;
    let i = skip_nonsep(s, i);
    let i = skip_sep(s, i);
    let (r, i) = unmangle(s, i);
    let Some(r) = r else { return false };
    fs.root = Some(r);
    let i = skip_sep(s, i);
    let (t, i) = unmangle(s, i);
    let Some(t) = t else { return false };
    fs.target = Some(t);
    let i = skip_sep(s, i);
    let (vo, i) = unmangle(s, i);
    let Some(vo) = vo else { return false };
    fs.vfs_opts = Some(vo);
    // campos opcionais até " - "
    let sep = match s[i..].windows(3).position(|w| w == b" - ") {
        Some(k) => i + k,
        None => return false,
    };
    if sep > i + 1 {
        fs.opt_fields = Some(s[i + 1..sep].to_vec());
    }
    let i = skip_sep(s, sep + 3);
    let (ty, i) = unmangle(s, i);
    let Some(ty) = ty else { return false };
    set_fstype(fs, ty, v241);
    let mut i = i;
    if i >= s.len() {
        return false;
    } else if s[i] == b' ' && s.get(i + 1) == Some(&b' ') {
        set_source(fs, Vec::new());
    } else {
        i = skip_sep(s, i);
        let (p, j) = unmangle(s, i);
        let Some(p) = p else { return false };
        set_source(fs, p);
        i = j;
    }
    let i = skip_sep(s, i);
    let (fo, _) = unmangle(s, i);
    let Some(fo) = fo else { return false };
    fs.fs_opts = Some(fo);
    fs.optstr = merge_optstr(fs.vfs_opts.as_deref(), fs.fs_opts.as_deref(), v241);
    true
}

/// path_to_tid: /proc/<tid>/mountinfo -> tid
fn path_to_tid(f: &[u8]) -> i32 {
    let Some(p) = canonicalize_path(f) else { return 0 };
    let Some(k) = p.iter().rposition(|&c| c == b'/') else { return 0 };
    let d = &p[..k];
    let Some(j) = d.iter().rposition(|&c| c == b'/') else { return 0 };
    let n = &d[j + 1..];
    let (v, e, range) = strtol(n);
    if range || e == 0 || e != n.len() {
        return 0;
    }
    v as i32
}

fn ler_tudo(path: &[u8]) -> Result<Vec<u8>, i32> {
    let c = cpath(path);
    let fd = unsafe { libc::open(c.as_ptr() as *const libc::c_char, libc::O_RDONLY | libc::O_CLOEXEC) };
    if fd < 0 {
        return Err(crate::comum::errno());
    }
    let mut v = Vec::new();
    let mut buf = vec![0u8; 65536];
    loop {
        let r = unsafe { libc::read(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
        if r < 0 {
            let e = crate::comum::errno();
            if e == libc::EINTR {
                continue;
            }
            unsafe { libc::close(fd) };
            return Err(e);
        }
        if r == 0 {
            break;
        }
        v.extend_from_slice(&buf[..r as usize]);
    }
    unsafe { libc::close(fd) };
    Ok(v)
}

impl Table {
    pub fn new() -> Table {
        Table { ents: Vec::new(), fmt: Fmt::Guess }
    }

    /// mnt_table_parse_file (mnt_table_parse_stream). `errcb` recebe o número da linha ruim.
    /// `strict_root`: devolve PrecisaC se achar /dev/root (o C tentaria adivinhar o disco).
    pub fn parse_file(&mut self, path: &[u8], v241: bool, strict_root: bool, errcb: &mut dyn FnMut(usize)) -> Result<(), LerErro> {
        let data = ler_tudo(path).map_err(LerErro::Errno)?;
        let kflag = path == b"/proc/mounts";
        let mut tid: i32 = -1;
        let mut lineno = 0usize;
        let mut pos = 0usize;
        while pos < data.len() {
            // getline
            let (raw, nl) = match data[pos..].iter().position(|&c| c == b'\n') {
                Some(k) => (&data[pos..pos + k], true),
                None => (&data[pos..], false),
            };
            pos += raw.len() + nl as usize;
            lineno += 1;
            let mut l: &[u8] = raw;
            if let Some(z) = l.iter().position(|&c| c == 0) {
                if nl {
                    errcb(lineno);
                    continue;
                }
                l = &l[..z];
            }
            if l.last() == Some(&b'\r') {
                l = &l[..l.len() - 1];
            }
            let mut b = 0;
            while b < l.len() && (l[b] == b' ' || l[b] == b'\t') {
                b += 1;
            }
            let s = &l[b..];
            if s.is_empty() || s[0] == b'#' {
                continue;
            }
            if self.fmt == Fmt::Guess {
                // sscanf(line, "%u %u") == 2
                let mut g = false;
                if let Some((_, e)) = scan_u(s) {
                    if scan_u(&s[e..]).is_some() {
                        g = true;
                    }
                }
                if g {
                    self.fmt = Fmt::Mountinfo;
                } else if s.starts_with(b"Filename\t") {
                    return Err(LerErro::C); // formato swaps
                } else {
                    self.fmt = Fmt::Fstab;
                }
            }
            let mut fs = Fs::default();
            let ok = match self.fmt {
                Fmt::Mountinfo => parse_mountinfo_line(&mut fs, s, v241),
                _ => parse_table_line(&mut fs, s, v241),
            };
            if !ok {
                errcb(lineno);
                continue;
            }
            if kflag {
                fs.kernel = true;
            }
            if self.fmt == Fmt::Mountinfo {
                if tid == -1 {
                    tid = path_to_tid(path);
                }
                fs.tid = tid;
                if fs.srcpath() == Some(b"/dev/root") && strict_root {
                    return Err(LerErro::C);
                }
            }
            self.ents.push(fs);
        }
        Ok(())
    }

    /// iteração na direção pedida
    pub fn order(&self, dir: bool) -> Vec<usize> {
        if dir == FWD {
            (0..self.ents.len()).collect()
        } else {
            (0..self.ents.len()).rev().collect()
        }
    }

    pub fn is_mountinfo(&self) -> bool {
        self.ents.first().map(|f| f.kernel && f.root.is_some()).unwrap_or(false)
    }

    /// mnt_table_get_root_fs. Err = laço infinito no C (tabela com ciclo).
    pub fn root_fs(&self) -> Result<Option<usize>, PrecisaC> {
        if !self.is_mountinfo() {
            return Ok(None);
        }
        let mut root: Option<usize> = None;
        let mut root_id = 0;
        for (k, fs) in self.ents.iter().enumerate() {
            if root.is_none() || fs.parent < root_id {
                root = Some(k);
                root_id = fs.parent;
            }
        }
        let mut seen = vec![false; self.ents.len()];
        while let Some(r) = root {
            if seen[r] {
                return Err(PrecisaC);
            }
            seen[r] = true;
            let pid = self.ents[r].parent;
            let x = self.ents.iter().position(|f| f.id == pid);
            match x {
                None => break,
                Some(x) if x == r => break,
                Some(x) => root = Some(x),
            }
        }
        Ok(root)
    }

    /// filhos de `p` na ordem em que mnt_table_next_child_fs os devolve (para frente)
    pub fn children(&self, p: usize) -> Result<Vec<usize>, PrecisaC> {
        let pid = self.ents[p].id;
        let mut v: Vec<usize> = (0..self.ents.len()).filter(|&k| self.ents[k].parent == pid && self.ents[k].id != pid).collect();
        if v.iter().any(|&k| self.ents[k].id == 0) {
            return Err(PrecisaC);
        }
        v.sort_by_key(|&k| self.ents[k].id);
        // ids repetidos: o C pula os iguais (id > último)
        v.dedup_by_key(|k| self.ents[*k].id);
        Ok(v)
    }

    /// mnt_table_find_target
    pub fn find_target(&self, path: &[u8], dir: bool, mut cache: Option<&mut Cache>) -> Option<usize> {
        if path.is_empty() {
            return None;
        }
        let ord = self.order(dir);
        for &k in &ord {
            if streq_paths(self.ents[k].target.as_deref(), Some(path)) {
                return Some(k);
            }
        }
        if path[0] != b'/' {
            if let Some(cn) = absolute_path(path) {
                for &k in &ord {
                    if streq_paths(self.ents[k].target.as_deref(), Some(&cn)) {
                        return Some(k);
                    }
                }
            }
        }
        let c = cache.as_deref_mut()?;
        let cn = resolve_path(path, Some(c))?;
        for &k in &ord {
            if streq_paths(self.ents[k].target.as_deref(), Some(&cn)) {
                return Some(k);
            }
        }
        for &k in &ord {
            let fs = &self.ents[k];
            let Some(t) = fs.target.as_deref() else { continue };
            if fs.swap || fs.kernel || t == b"/" {
                continue;
            }
            if let Some(p) = resolve_target(t, cache.as_deref_mut()) {
                if p == cn {
                    return Some(k);
                }
            }
        }
        None
    }

    /// mnt_table_find_mountpoint
    pub fn find_mountpoint(&self, path: &[u8], dir: bool, mut cache: Option<&mut Cache>) -> Option<usize> {
        if path.is_empty() {
            return None;
        }
        stat_ok(path)?;
        let mut buf = path.to_vec();
        buf.push(0);
        let mut len = path.len();
        loop {
            if let Some(k) = self.find_target(&buf[..len], dir, cache.as_deref_mut()) {
                return Some(k);
            }
            match buf[..len].iter().rposition(|&c| c == b'/') {
                Some(k) => {
                    buf[k] = 0;
                    len = k;
                }
                None => break,
            }
            if buf[1] == 0 {
                break;
            }
        }
        self.find_target(b"/", dir, cache)
    }
}
