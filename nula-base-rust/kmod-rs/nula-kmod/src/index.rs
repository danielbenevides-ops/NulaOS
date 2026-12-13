//! Leitura dos índices .bin (libkmod-index.c). O arquivo inteiro é mapeado na memória.
//! O C tem duas leituras: a "de arquivo" (modinfo) e a "mmap" (modprobe, depois de
//! kmod_load_resources). Elas diferem num detalhe: a de arquivo inverte a ordem dos valores
//! de mesma prioridade dentro de um nó. O campo `mm` escolhe qual comportamento copiar.

use crate::base::*;

pub const INDEX_MAGIC: u32 = 0xB007F457;
pub const INDEX_VERSION_MAJOR: u32 = 0x0002;
const F_PREFIX: u32 = 0x80000000;
const F_VALUES: u32 = 0x40000000;
const F_CHILDS: u32 = 0x20000000;
const MASK: u32 = 0x0FFFFFFF;

pub struct Index {
    p: *const u8,
    n: usize,
    root: u32,
    pub mm: bool,
}

impl Drop for Index {
    fn drop(&mut self) {
        unsafe { libc::munmap(self.p as *mut libc::c_void, self.n) };
    }
}

#[derive(Clone)]
pub struct Value {
    pub prio: u32,
    pub value: Vec<u8>,
}

struct Node<'a> {
    prefix: &'a [u8],
    first: u8,
    last: u8,
    children: Vec<u32>,
    /// valores na ordem em que o C os guarda no nó
    values: Vec<(u32, &'a [u8])>,
}

/// add_value(): insere antes do primeiro com prioridade >= a nova.
pub fn add_value(list: &mut Vec<Value>, value: &[u8], prio: u32) {
    let pos = list.iter().position(|v| v.prio >= prio).unwrap_or(list.len());
    list.insert(pos, Value { prio, value: value.to_vec() });
}

pub enum OpenErr {
    /// open/fstat falhou (errno)
    Sys(i32),
    Magic(u32),
    Version(u32),
    /// arquivo menor que o cabeçalho
    Short,
}

impl Index {
    pub fn open(path: &[u8], mm: bool) -> Result<(Index, u64), OpenErr> {
        let c = cs(path);
        let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC) };
        if fd < 0 {
            return Err(OpenErr::Sys(errno()));
        }
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        if unsafe { libc::fstat(fd, &mut st) } < 0 || (st.st_size as usize) < 12 {
            unsafe { libc::close(fd) };
            return Err(OpenErr::Short);
        }
        let n = st.st_size as usize;
        let p = unsafe { libc::mmap(std::ptr::null_mut(), n, libc::PROT_READ, libc::MAP_PRIVATE, fd, 0) };
        unsafe { libc::close(fd) };
        if p == libc::MAP_FAILED {
            return Err(OpenErr::Sys(errno()));
        }
        let mut idx = Index { p: p as *const u8, n, root: 0, mm };
        let magic = idx.u32at(0);
        let version = idx.u32at(4);
        let root = idx.u32at(8);
        if magic != INDEX_MAGIC {
            return Err(OpenErr::Magic(magic));
        }
        if version >> 16 != INDEX_VERSION_MAJOR {
            return Err(OpenErr::Version(version >> 16));
        }
        let stamp = (st.st_mtime as u64).wrapping_mul(1_000_000).wrapping_add(st.st_mtime_nsec as u64 / 1000);
        idx.root = root;
        Ok((idx, stamp))
    }

    #[inline(always)]
    fn mem(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.p, self.n) }
    }

    #[inline(always)]
    fn u32at(&self, o: usize) -> u32 {
        match self.mem().get(o..o.wrapping_add(4)) {
            Some(b) => u32::from_be_bytes([b[0], b[1], b[2], b[3]]),
            None => 0,
        }
    }

    /// string terminada em NUL a partir de *o (memchr da libc, como o strlen do C)
    #[inline(always)]
    fn chars(&self, o: &mut usize) -> &[u8] {
        let m = self.mem();
        let st = (*o).min(m.len());
        let resto = m.len() - st;
        let z = unsafe { libc::memchr(m.as_ptr().add(st) as *const libc::c_void, 0, resto) };
        let k = if z.is_null() { resto } else { z as usize - (m.as_ptr() as usize + st) };
        *o = st + k + 1;
        &m[st..st + k]
    }

    fn read(&self, off: u32) -> Option<Node<'_>> {
        if off & MASK == 0 {
            return None;
        }
        let m = self.mem();
        let mut p = (off & MASK) as usize;
        let prefix: &[u8] = if off & F_PREFIX != 0 { self.chars(&mut p) } else { b"" };
        let (first, last, children) = if off & F_CHILDS != 0 {
            let first = *m.get(p).unwrap_or(&0);
            let last = *m.get(p + 1).unwrap_or(&0);
            p += 2;
            // o C usa char com sinal aqui; com nomes ASCII dá no mesmo
            let cnt = (last as i8 as i32) - (first as i8 as i32) + 1;
            let mut ch = Vec::with_capacity(cnt.max(0) as usize);
            for _ in 0..cnt.max(0) {
                ch.push(self.u32at(p));
                p += 4;
            }
            (first, last, ch)
        } else {
            (128u8, 0u8, Vec::new())
        };
        let mut values: Vec<(u32, &[u8])> = Vec::new();
        if off & F_VALUES != 0 {
            let cnt = self.u32at(p);
            p += 4;
            for _ in 0..cnt {
                let prio = self.u32at(p);
                p += 4;
                let v = self.chars(&mut p);
                if self.mm {
                    values.push((prio, v));
                } else {
                    let pos = values.iter().position(|x| x.0 >= prio).unwrap_or(values.len());
                    values.insert(pos, (prio, v));
                }
            }
        }
        Some(Node { prefix, first, last, children, values })
    }

    fn child(&self, n: &Node, ch: i32) -> Option<Node<'_>> {
        if (n.first as i32) <= ch && ch <= (n.last as i32) {
            let k = (ch - n.first as i32) as usize;
            return self.read(*n.children.get(k)?);
        }
        None
    }

    /// index_search(): valor do primeiro item da chave exata.
    pub fn search(&self, key: &[u8]) -> Option<Vec<u8>> {
        let mut node = self.read(self.root);
        let key = cstr(key);
        let kc = |i: usize| -> i32 { key.get(i).map_or(0, |&c| c as i8 as i32) };
        let mut i = 0usize;
        while let Some(n) = node {
            let mut j = 0;
            while j < n.prefix.len() {
                if n.prefix[j] as i8 as i32 != kc(i + j) {
                    return None;
                }
                j += 1;
            }
            i += j;
            if kc(i) == 0 {
                return n.values.first().map(|v| v.1.to_vec());
            }
            node = self.child(&n, kc(i));
            i += 1;
        }
        None
    }

    /// index_searchwild()
    pub fn searchwild(&self, key: &[u8]) -> Vec<Value> {
        let key = cstr(key);
        let mut out = Vec::new();
        let mut buf = Vec::new();
        let kc = |i: usize| -> i32 { key.get(i).map_or(0, |&c| c as i8 as i32) };
        let mut node = self.read(self.root);
        let mut i = 0usize;
        while let Some(n) = node {
            let mut j = 0;
            while j < n.prefix.len() {
                let ch = n.prefix[j];
                if ch == b'*' || ch == b'?' || ch == b'[' {
                    self.wild_all(&n, j, &mut buf, sub(key, i + j), &mut out);
                    return out;
                }
                if ch as i8 as i32 != kc(i + j) {
                    return out;
                }
                j += 1;
            }
            i += j;
            for w in [b'*', b'?', b'['] {
                if let Some(c) = self.child(&n, w as i32) {
                    buf.push(w);
                    self.wild_all(&c, 0, &mut buf, sub(key, i), &mut out);
                    buf.pop();
                }
            }
            if kc(i) == 0 {
                for v in &n.values {
                    add_value(&mut out, v.1, v.0);
                }
                return out;
            }
            node = self.child(&n, kc(i));
            i += 1;
        }
        out
    }

    fn wild_all(&self, n: &Node, j: usize, buf: &mut Vec<u8>, subkey: &[u8], out: &mut Vec<Value>) {
        let pushed = n.prefix.len().saturating_sub(j);
        if j < n.prefix.len() {
            buf.extend_from_slice(&n.prefix[j..]);
        }
        let mut ch = n.first as i32;
        while ch <= n.last as i32 {
            if let Some(c) = self.child(n, ch) {
                buf.push(ch as u8);
                self.wild_all(&c, 0, buf, subkey, out);
                buf.pop();
            }
            ch += 1;
        }
        if !n.values.is_empty() && fnmatch(buf, subkey) {
            for v in &n.values {
                add_value(out, v.1, v.0);
            }
        }
        let l = buf.len();
        buf.truncate(l - pushed);
    }

    /// index_dump(): "chave valor\n" para cada valor, em ordem de árvore.
    pub fn dump(&self, prefix: &[u8], w: &mut dyn FnMut(&[u8])) {
        if self.root & MASK == 0 {
            return;
        }
        let mut buf = prefix.to_vec();
        // As linhas vão se juntando aqui e saem em blocos (sem um Vec por linha nem por nó).
        let mut acc: Vec<u8> = Vec::with_capacity(DUMP_BLOCO + 4096);
        self.dump_at(self.root, &mut buf, &mut acc, w);
        if !acc.is_empty() {
            w(&acc);
        }
    }

    /// Mesmo percurso de read()/child(), lendo o nó direto da memória mapeada.
    fn dump_at(&self, off: u32, buf: &mut Vec<u8>, acc: &mut Vec<u8>, w: &mut dyn FnMut(&[u8])) {
        let m = self.mem();
        let mut p = (off & MASK) as usize;
        let pushed = if off & F_PREFIX != 0 {
            let pre = self.chars(&mut p);
            junta(buf, pre);
            pre.len()
        } else {
            0
        };
        let (first, last, cnt, cp) = if off & F_CHILDS != 0 {
            let first = *m.get(p).unwrap_or(&0);
            let last = *m.get(p + 1).unwrap_or(&0);
            p += 2;
            let cnt = ((last as i8 as i32) - (first as i8 as i32) + 1).max(0) as usize;
            let cp = p;
            p += 4 * cnt;
            (first as i32, last as i32, cnt, cp)
        } else {
            (128, 0, 0, 0)
        };
        if off & F_VALUES != 0 {
            let n = self.u32at(p);
            p += 4;
            if self.mm {
                for _ in 0..n {
                    p += 4;
                    let v = self.chars(&mut p);
                    linha(buf, v, acc, w);
                }
            } else {
                let mut values: Vec<(u32, &[u8])> = Vec::new();
                for _ in 0..n {
                    let prio = self.u32at(p);
                    p += 4;
                    let v = self.chars(&mut p);
                    let pos = values.iter().position(|x| x.0 >= prio).unwrap_or(values.len());
                    values.insert(pos, (prio, v));
                }
                for v in values {
                    linha(buf, v.1, acc, w);
                }
            }
        }
        let mut ch = first;
        while ch <= last {
            let k = (ch - first) as usize;
            if k < cnt {
                let c = self.u32at(cp + 4 * k);
                if c & MASK != 0 {
                    buf.push(ch as u8);
                    self.dump_at(c, buf, acc, w);
                    buf.pop();
                }
            }
            ch += 1;
        }
        let l = buf.len();
        buf.truncate(l - pushed);
    }
}

/// Tamanho dos blocos de saída do dump.
const DUMP_BLOCO: usize = 16 * 1024;

/// extend_from_slice sempre embutido. Com a std recompilada (perfil enxuto) o compilador deixava
/// o extend_from_slice do dump_at como chamada separada (+11% de instruções no modprobe -c).
/// Uma linha "chave valor" do despejo (era um closure; como função inline(always) fica embutida
/// também com a std recompilada).
#[inline(always)]
fn linha(buf: &[u8], v: &[u8], acc: &mut Vec<u8>, w: &mut dyn FnMut(&[u8])) {
    junta(acc, buf);
    acc.push(b' ');
    junta(acc, v);
    acc.push(b'\n');
    if acc.len() >= DUMP_BLOCO {
        w(acc);
        acc.clear();
    }
}

#[inline(always)]
fn junta(v: &mut Vec<u8>, s: &[u8]) {
    if v.capacity() - v.len() < s.len() {
        v.reserve(s.len()); // só aqui chama o reserve (com a std em "s" ele não fica embutido)
    }
    // SAFETY: o reserve garante espaço pra s.len() bytes depois de v.len(); s não aponta pra v
    unsafe {
        std::ptr::copy_nonoverlapping(s.as_ptr(), v.as_mut_ptr().add(v.len()), s.len());
        v.set_len(v.len() + s.len());
    }
}

fn sub(key: &[u8], i: usize) -> &[u8] {
    if i <= key.len() {
        &key[i..]
    } else {
        b""
    }
}
