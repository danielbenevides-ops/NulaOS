//! namei(1) do util-linux 2.39 (misc-utils/namei.c), GPL-2.0-or-later.
//! A opção -Z (contexto SELinux) passa pro namei em C.

use crate::comum::{eprint_bytes, errno, fim, short_name, strerror, warnx, Out};
use crate::gnu_getopt::{Getopt, LongOpt, NO};
use std::ffi::CStr;

const NOLINKS: u32 = 1 << 1;
const MODES: u32 = 1 << 2;
const MNTS: u32 = 1 << 3;
const OWNERS: u32 = 1 << 4;
const VERTICAL: u32 = 1 << 5;
// MAXSYMLINKS vem do <sys/param.h> da glibc (20), não do 256 de reserva do namei.c
const MAXSYMLINKS: usize = 20;

struct Node {
    st: libc::stat,
    name: Vec<u8>,
    abslink: Vec<u8>,
    relstart: usize,
    level: i32,
    mountpoint: bool,
    noent: i32,
}

struct IdCache {
    ent: Vec<(u32, Vec<u8>)>,
    width: usize,
}

impl IdCache {
    fn get(&self, id: u32) -> &[u8] {
        self.ent.iter().find(|e| e.0 == id).map(|e| e.1.as_slice()).unwrap_or(b"")
    }
    fn add(&mut self, id: u32, name: Option<Vec<u8>>, utf8: bool) {
        let mut w: i64 = 0;
        if let Some(n) = &name {
            w = name_width(n, utf8);
        }
        let nm = if w > 0 { name.unwrap() } else { id.to_string().into_bytes() };
        if w <= 0 {
            w = nm.len() as i64;
        }
        self.ent.push((id, nm));
        if (self.width as i64) < w {
            self.width = w as usize;
        }
    }
    fn add_uid(&mut self, id: u32, utf8: bool) {
        if self.ent.iter().any(|e| e.0 == id) {
            return;
        }
        let p = unsafe { libc::getpwuid(id) };
        let n = if p.is_null() { None } else { Some(unsafe { CStr::from_ptr((*p).pw_name) }.to_bytes().to_vec()) };
        self.add(id, n, utf8);
    }
    fn add_gid(&mut self, id: u32, utf8: bool) {
        if self.ent.iter().any(|e| e.0 == id) {
            return;
        }
        let g = unsafe { libc::getgrgid(id) };
        let n = if g.is_null() { None } else { Some(unsafe { CStr::from_ptr((*g).gr_name) }.to_bytes().to_vec()) };
        self.add(id, n, utf8);
    }
}

/// mbstowcs + wcswidth como em lib/idcache.c (até LOGIN_NAME_MAX = 256 caracteres).
fn name_width(n: &[u8], utf8: bool) -> i64 {
    let mut wc: Vec<u32> = Vec::new();
    let mut i = 0;
    let mut ok = true;
    while i < n.len() {
        match crate::wide::decode(&n[i..], utf8) {
            crate::wide::Dec::Ok(c, k) => {
                wc.push(c);
                i += k;
            }
            _ => {
                ok = false;
                break;
            }
        }
    }
    if !ok || wc.is_empty() {
        return n.len() as i64;
    }
    wc.truncate(256);
    let mut w: i64 = 0;
    for &c in &wc {
        let x = if utf8 {
            crate::largura::wcwidth(c)
        } else if (0x20..0x7f).contains(&c) {
            1
        } else {
            -1
        };
        if x < 0 {
            return -1;
        }
        w += x as i64;
    }
    w
}

fn cpath(p: &[u8]) -> Vec<u8> {
    let mut v = p.to_vec();
    v.push(0);
    v
}

fn lstat(p: &[u8]) -> Result<libc::stat, i32> {
    let c = cpath(p);
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe { libc::lstat(c.as_ptr() as *const libc::c_char, &mut st) } != 0 {
        return Err(errno());
    }
    Ok(st)
}

fn stat(p: &[u8]) -> Result<libc::stat, i32> {
    let c = cpath(p);
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe { libc::stat(c.as_ptr() as *const libc::c_char, &mut st) } != 0 {
        return Err(errno());
    }
    Ok(st)
}

fn is(m: u32, t: u32) -> bool {
    m & libc::S_IFMT == t
}

struct Ctx {
    flags: u32,
    prog: Vec<u8>,
    out: Out,
    ucache: IdCache,
    gcache: IdCache,
    utf8: bool,
}

impl Ctx {
    fn die(&mut self, msg: &[u8], e: i32) -> ! {
        crate::comum::warn(&self.prog, msg, e);
        fim(&mut self.out, &self.prog, 1, 1)
    }

    fn readlink_to(&mut self, nm: &mut Node, path: &[u8]) {
        let c = cpath(path);
        let mut sym = vec![0u8; 4096];
        let sz = unsafe { libc::readlink(c.as_ptr() as *const libc::c_char, sym.as_mut_ptr() as *mut libc::c_char, 4096) };
        if sz < 1 {
            let e = errno();
            let mut m = b"failed to read symlink: ".to_vec();
            m.extend_from_slice(path);
            self.die(&m, e);
        }
        sym.truncate(sz as usize);
        if sym[0] != b'/' {
            if let Some(p) = path.iter().rposition(|&x| x == b'/') {
                let mut a = path[..p].to_vec();
                a.push(b'/');
                nm.relstart = p + 1;
                a.extend_from_slice(&sym);
                nm.abslink = a;
                return;
            }
        }
        nm.abslink = sym;
    }

    fn dotdot_stat(&mut self, dirname: &[u8]) -> libc::stat {
        let mut p = dirname.to_vec();
        p.extend_from_slice(b"/..");
        match stat(&p) {
            Ok(s) => s,
            Err(e) => {
                let mut m = b"stat of ".to_vec();
                m.extend_from_slice(&p);
                m.extend_from_slice(b" failed");
                self.die(&m, e)
            }
        }
    }

    fn new_node(&mut self, list: &[Node], parent: Option<usize>, path: &[u8], fname: &[u8], lev: i32) -> Node {
        let mut nm = Node { st: unsafe { std::mem::zeroed() }, name: fname.to_vec(), abslink: Vec::new(), relstart: 0, level: lev, mountpoint: false, noent: 0 };
        match lstat(path) {
            Err(e) => {
                nm.noent = e;
                return nm;
            }
            Ok(s) => nm.st = s,
        }
        if is(nm.st.st_mode, libc::S_IFLNK) {
            self.readlink_to(&mut nm, path);
        }
        if self.flags & OWNERS != 0 {
            let u = self.utf8;
            self.ucache.add_uid(nm.st.st_uid, u);
            self.gcache.add_gid(nm.st.st_gid, u);
        }
        if self.flags & MNTS != 0 && is(nm.st.st_mode, libc::S_IFDIR) {
            let par = parent.map(|k| &list[k]);
            let sb = match par {
                Some(p) if is(p.st.st_mode, libc::S_IFDIR) => Some(p.st),
                None => Some(self.dotdot_stat(path)),
                Some(p) if is(p.st.st_mode, libc::S_IFLNK) => Some(self.dotdot_stat(path)),
                _ => None,
            };
            if let Some(sb) = sb {
                if sb.st_dev != nm.st.st_dev || sb.st_ino == nm.st.st_ino {
                    nm.mountpoint = true;
                }
            }
        }
        nm
    }

    /// add_namei: devolve os nós novos (na ordem); `parent` é o índice do nó pai em `list`
    /// (o nó novo vira o "next" dele só pro teste de ponto de montagem).
    fn add_namei(&mut self, list: &[Node], parent: Option<&Node>, orgpath: &[u8], start: usize) -> Vec<Node> {
        let level = parent.map(|p| p.level + 1).unwrap_or(0);
        let mut nodes: Vec<Node> = Vec::new();
        // pai "virtual" pros testes: primeiro o parent de verdade, depois o último nó novo
        let par_st = parent.map(|p| p.st);
        let mut fname = start;
        let p = orgpath;
        let prev = |nodes: &Vec<Node>| -> Option<libc::stat> { nodes.last().map(|n| n.st).or(par_st) };
        if p.get(fname) == Some(&b'/') {
            while p.get(fname) == Some(&b'/') {
                fname += 1;
            }
            let pst = prev(&nodes);
            let n = self.new_with_parent(list, pst, b"/", b"/", level);
            nodes.push(n);
        }
        let mut have_end = true;
        while have_end {
            let end: Option<usize>;
            if fname < p.len() {
                end = p[fname..].iter().position(|&c| c == b'/').map(|k| fname + k);
                let stop = end.unwrap_or(p.len());
                let pst = prev(&nodes);
                let n = self.new_with_parent(list, pst, &p[..stop], &p[fname..stop], level);
                nodes.push(n);
            } else {
                end = None;
            }
            match end {
                Some(mut e) => {
                    e += 1;
                    while p.get(e) == Some(&b'/') {
                        e += 1;
                    }
                    fname = e;
                }
                None => have_end = false,
            }
        }
        nodes
    }

    fn new_with_parent(&mut self, list: &[Node], pst: Option<libc::stat>, path: &[u8], fname: &[u8], lev: i32) -> Node {
        // new_node só olha o st do pai
        let fake: Vec<Node>;
        let idx;
        match pst {
            Some(st) => {
                fake = vec![Node { st, name: Vec::new(), abslink: Vec::new(), relstart: 0, level: 0, mountpoint: false, noent: 0 }];
                idx = Some(0);
            }
            None => {
                fake = Vec::new();
                idx = None;
            }
        }
        let _ = list;
        self.new_node(&fake, idx, path, fname, lev)
    }

    fn follow_symlinks(&mut self, list: &mut Vec<Node>) -> bool {
        let mut symcount = 0;
        let mut i = 0;
        while i < list.len() {
            if list[i].noent != 0 || !is(list[i].st.st_mode, libc::S_IFLNK) {
                i += 1;
                continue;
            }
            symcount += 1;
            if symcount > MAXSYMLINKS {
                list.truncate(i + 1);
                return false;
            }
            let abs = list[i].abslink.clone();
            let rs = list[i].relstart;
            let new = {
                let parent = &list[i];
                let pcopy = Node { st: parent.st, name: Vec::new(), abslink: Vec::new(), relstart: 0, level: parent.level, mountpoint: false, noent: 0 };
                self.add_namei(&[], Some(&pcopy), &abs, rs)
            };
            let tail = list.split_off(i + 1);
            list.extend(new);
            list.extend(tail);
            i += 1;
        }
        true
    }

    fn print(&mut self, list: &[Node], path: &[u8]) -> bool {
        self.out.put(b"f: ");
        self.out.put(path);
        self.out.byte(b'\n');
        for nm in list {
            if nm.noent != 0 {
                let mut blanks = 1usize;
                if self.flags & MODES != 0 {
                    blanks += 9;
                }
                if self.flags & OWNERS != 0 {
                    blanks += self.ucache.width + self.gcache.width + 2;
                }
                if self.flags & VERTICAL == 0 {
                    blanks += 1;
                }
                blanks += 1; // sem -Z
                blanks += nm.level as usize * 2;
                for _ in 0..blanks + 1 {
                    self.out.byte(b' ');
                }
                self.out.put(&nm.name);
                self.out.put(b" - ");
                self.out.put(strerror(nm.noent).as_bytes());
                self.out.byte(b'\n');
                return false;
            }
            let mut md = mode_str(nm.st.st_mode);
            if nm.mountpoint {
                md[0] = b'D';
            }
            if self.flags & VERTICAL == 0 {
                for _ in 0..nm.level {
                    self.out.put(b"  ");
                }
                self.out.byte(b' ');
            }
            if self.flags & MODES != 0 {
                self.out.put(&md);
            } else {
                self.out.byte(md[0]);
            }
            if self.flags & OWNERS != 0 {
                let u = self.ucache.get(nm.st.st_uid).to_vec();
                let g = self.gcache.get(nm.st.st_gid).to_vec();
                self.out.byte(b' ');
                pad(&mut self.out, &u, self.ucache.width);
                self.out.byte(b' ');
                pad(&mut self.out, &g, self.gcache.width);
            }
            if self.flags & VERTICAL != 0 {
                for _ in 0..nm.level {
                    self.out.put(b"  ");
                }
            }
            self.out.byte(b' ');
            self.out.put(&nm.name);
            if is(nm.st.st_mode, libc::S_IFLNK) {
                self.out.put(b" -> ");
                self.out.put(&nm.abslink[nm.relstart..]);
            }
            self.out.byte(b'\n');
        }
        true
    }
}

/// printf("%-*s"): completa com espaços até a largura (em bytes, como o printf).
fn pad(out: &mut Out, s: &[u8], w: usize) {
    out.put(s);
    for _ in s.len()..w {
        out.byte(b' ');
    }
}

/// xstrmode (lib/strutils.c); devolve só o que o C escreve antes do '\0'.
fn mode_str(m: u32) -> Vec<u8> {
    let mut s = Vec::with_capacity(10);
    let t = m & libc::S_IFMT;
    let c = match t {
        libc::S_IFDIR => Some(b'd'),
        libc::S_IFLNK => Some(b'l'),
        libc::S_IFCHR => Some(b'c'),
        libc::S_IFBLK => Some(b'b'),
        libc::S_IFSOCK => Some(b's'),
        libc::S_IFIFO => Some(b'p'),
        libc::S_IFREG => Some(b'-'),
        _ => None,
    };
    if let Some(c) = c {
        s.push(c);
    }
    let b = |bit: u32, ch: u8| if m & bit != 0 { ch } else { b'-' };
    s.push(b(libc::S_IRUSR, b'r'));
    s.push(b(libc::S_IWUSR, b'w'));
    s.push(if m & libc::S_ISUID != 0 { if m & libc::S_IXUSR != 0 { b's' } else { b'S' } } else { b(libc::S_IXUSR, b'x') });
    s.push(b(libc::S_IRGRP, b'r'));
    s.push(b(libc::S_IWGRP, b'w'));
    s.push(if m & libc::S_ISGID != 0 { if m & libc::S_IXGRP != 0 { b's' } else { b'S' } } else { b(libc::S_IXGRP, b'x') });
    s.push(b(libc::S_IROTH, b'r'));
    s.push(b(libc::S_IWOTH, b'w'));
    s.push(if m & libc::S_ISVTX != 0 { if m & libc::S_IXOTH != 0 { b't' } else { b'T' } } else { b(libc::S_IXOTH, b'x') });
    s
}

const USAGE: &str = "\nUsage:\n %1 [options] <pathname>...\n\nFollow a pathname until a terminal point is found.\n\nOptions:\n -x, --mountpoints   show mount point directories with a 'D'\n -m, --modes         show the mode bits of each file\n -o, --owners        show owner and group name of each file\n -l, --long          use a long listing format (-m -o -v) \n -n, --nosymlinks    don't follow symlinks\n -v, --vertical      vertical align of modes and owners\n -Z, --context       print any security context of each file \n -h, --help          display this help\n -V, --version       display version\n\nFor more details see namei(1).\n";

pub fn main(mut argv: Vec<Vec<u8>>) -> i32 {
    let orig = argv.clone();
    let prog = short_name(&argv[0]);
    let mut ctx = Ctx { flags: 0, prog: prog.clone(), out: Out::new(), ucache: IdCache { ent: Vec::new(), width: 0 }, gcache: IdCache { ent: Vec::new(), width: 0 }, utf8: crate::wide::locale_utf8() };
    let longopts = [
        LongOpt::new("help", NO, b'h' as i32),
        LongOpt::new("version", NO, b'V' as i32),
        LongOpt::new("mountpoints", NO, b'x' as i32),
        LongOpt::new("modes", NO, b'm' as i32),
        LongOpt::new("owners", NO, b'o' as i32),
        LongOpt::new("long", NO, b'l' as i32),
        LongOpt::new("nolinks", NO, b'n' as i32),
        LongOpt::new("vertical", NO, b'v' as i32),
        LongOpt::new("context", NO, b'Z' as i32),
    ];
    let mut g = Getopt::new();
    let mut li = 0;
    loop {
        let c = g.next(&mut argv, b"ZhVlmnovx", Some(&longopts), &mut li, false);
        if c == -1 {
            break;
        }
        match c as u8 {
            b'l' => ctx.flags |= OWNERS | MODES | VERTICAL,
            b'm' => ctx.flags |= MODES,
            b'n' => ctx.flags |= NOLINKS,
            b'o' => ctx.flags |= OWNERS,
            b'x' => ctx.flags |= MNTS,
            b'v' => ctx.flags |= VERTICAL,
            // contexto SELinux: o C faz (precisa da libselinux)
            b'Z' => crate::comum::repassa_c("namei", &orig),
            b'h' => {
                let p = if prog.is_empty() { "namei".to_string() } else { String::from_utf8_lossy(&prog).into_owned() };
                ctx.out.put(USAGE.replace("%1", &p).as_bytes());
                fim(&mut ctx.out, &prog, 0, 1);
            }
            b'V' => {
                ctx.out.put(&prog);
                ctx.out.put(b" from util-linux 2.39.3 (nula-utillinux 0.1.0)\n");
                fim(&mut ctx.out, &prog, 0, 1);
            }
            _ => try_help(&mut ctx),
        }
    }
    if g.optind == argv.len() {
        warnx(&prog, b"pathname argument is missing");
        try_help(&mut ctx);
    }
    let mut rc = 0;
    for path in argv[g.optind..].to_vec() {
        if stat(&path).is_err() {
            rc = 1;
        }
        let mut list = ctx.add_namei(&[], None, &path, 0);
        if list.is_empty() {
            continue;
        }
        let mut sml = true;
        if ctx.flags & NOLINKS == 0 {
            sml = ctx.follow_symlinks(&mut list);
        }
        if !ctx.print(&list, &path) {
            rc = 1;
            continue;
        }
        if !sml {
            rc = 1;
            let mut m = path.clone();
            m.extend_from_slice(b": exceeded limit of symlinks");
            warnx(&prog, &m);
            continue;
        }
    }
    fim(&mut ctx.out, &prog, rc, 1)
}

fn try_help(ctx: &mut Ctx) -> ! {
    let mut m = b"Try '".to_vec();
    m.extend_from_slice(&ctx.prog);
    m.extend_from_slice(b" --help' for more information.\n");
    eprint_bytes(&m);
    let p = ctx.prog.clone();
    fim(&mut ctx.out, &p, 1, 1)
}
