//! lsmem(1) do util-linux (sys-utils/lsmem.c, GPL-2.0-or-later), em Rust.
//!
//! Segue o 2.41.4 (resumo com 32 colunas, procura o nó em todos os blocos); NULA_UL_COMPAT=2.39
//! faz como o 2.39 (23 colunas, nó só do primeiro bloco). A tabela usa o scols.rs.
//! Vai pro C, com os mesmos argumentos: -h, -V, locale traduzido, saída num terminal (largura da
//! tela), LIBSMARTCOLS_*/ULPATH_DEBUG, --sysroot muito comprido, e os erros de leitura cuja
//! mensagem depende de um errno que sobrou (nenhum bloco, block_size_bytes vazio ou ilegível).
//! Nesses casos nada foi escrito ainda: o lsmem só imprime depois de ler tudo.

use crate::comum::{eprint_bytes, errno, fim, short_name, warn, warnx, Out};
use crate::gnu_getopt::{Getopt, LongOpt, NO, OPT, REQ};
use crate::scols::{self, Col, Json};

const ONLINE: i32 = 0;
const OFFLINE: i32 = 1;
const GOING: i32 = 2;
const UNKNOWN: i32 = 3;

const ZONAS: [&[u8]; 8] = [b"DMA", b"DMA32", b"Normal", b"Highmem", b"Movable", b"Device", b"None", b"Unknown"];
const ZONE_UNKNOWN: usize = 7;
const MAX_ZONAS: usize = 8;

const COL_RANGE: usize = 0;
const COL_SIZE: usize = 1;
const COL_STATE: usize = 2;
const COL_REMOVABLE: usize = 3;
const COL_BLOCK: usize = 4;
const COL_NODE: usize = 5;
const COL_ZONES: usize = 6;
const COLS: [(&[u8], f64, u32); 7] = [
    (b"RANGE", 0.0, 0),
    (b"SIZE", 5.0, scols::FL_RIGHT),
    (b"STATE", 0.0, scols::FL_RIGHT),
    (b"REMOVABLE", 0.0, scols::FL_RIGHT),
    (b"BLOCK", 0.0, scols::FL_RIGHT),
    (b"NODE", 0.0, scols::FL_RIGHT),
    (b"ZONES", 0.0, scols::FL_RIGHT),
];

#[derive(Clone)]
struct Bloco {
    index: u64,
    count: u64,
    state: i32,
    node: i32,
    zones: Vec<usize>,
    removable: bool,
}

struct Lsmem {
    prog: Vec<u8>,
    out: Out,
    dirfd: i32,
    absdir: Vec<u8>,
    dirs: Vec<Vec<u8>>,
    blocos: Vec<Bloco>,
    block_size: u64,
    mem_online: u64,
    mem_offline: u64,
    have_nodes: bool,
    have_zones: bool,
    list_all: bool,
    bytes: bool,
    split_state: bool,
    split_node: bool,
    split_removable: bool,
    split_zones: bool,
    c239: bool,
}

struct Repassa;

fn cstr(b: &[u8]) -> Vec<u8> {
    let mut v = b.to_vec();
    v.push(0);
    v
}

/// strverscmp() da glibc
fn strverscmp(a: &[u8], b: &[u8]) -> std::cmp::Ordering {
    const S_N: usize = 0;
    const S_I: usize = 3;
    const S_F: usize = 6;
    const S_Z: usize = 9;
    const CMP: i32 = 2;
    const LEN: i32 = 3;
    const NEXT: [usize; 12] = [S_N, S_I, S_Z, S_N, S_I, S_I, S_N, S_F, S_F, S_N, S_F, S_Z];
    const RES: [i32; 36] = [
        CMP, CMP, CMP, CMP, LEN, CMP, CMP, CMP, CMP, //
        CMP, -1, -1, 1, LEN, LEN, 1, LEN, LEN, //
        CMP, CMP, CMP, CMP, CMP, CMP, CMP, CMP, CMP, //
        CMP, 1, 1, -1, CMP, CMP, -1, CMP, CMP,
    ];
    let at = |s: &[u8], i: usize| s.get(i).copied().unwrap_or(0);
    let classe = |c: u8| (c == b'0') as usize + c.is_ascii_digit() as usize;
    let (mut i1, mut i2) = (0usize, 0usize);
    let mut c1 = at(a, i1);
    let mut c2 = at(b, i2);
    i1 += 1;
    i2 += 1;
    let mut state = S_N + classe(c1);
    let mut diff: i32;
    loop {
        diff = c1 as i32 - c2 as i32;
        if diff != 0 {
            break;
        }
        if c1 == 0 {
            return std::cmp::Ordering::Equal;
        }
        state = NEXT[state];
        c1 = at(a, i1);
        c2 = at(b, i2);
        i1 += 1;
        i2 += 1;
        state += classe(c1);
    }
    let r = RES[state * 3 + classe(c2)];
    let v = match r {
        CMP => diff,
        LEN => {
            loop {
                let d1 = at(a, i1).is_ascii_digit();
                i1 += 1;
                if !d1 {
                    break;
                }
                let d2 = at(b, i2).is_ascii_digit();
                i2 += 1;
                if !d2 {
                    return std::cmp::Ordering::Greater;
                }
            }
            if at(b, i2).is_ascii_digit() {
                -1
            } else {
                diff
            }
        }
        x => x,
    };
    v.cmp(&0)
}

fn so_digitos(s: &[u8]) -> bool {
    !s.is_empty() && s.iter().all(|c| c.is_ascii_digit())
}

/// size_to_human_string(SIZE_SUFFIX_1LETTER, bytes)
pub fn tamanho_humano(bytes: u64) -> Vec<u8> {
    let mut exp = 0u32;
    let mut sh = 10;
    while sh <= 60 {
        if bytes < (1u64 << sh) {
            break;
        }
        sh += 10;
    }
    if sh > 10 {
        exp = sh - 10;
    }
    let letra = b"BKMGTPE"[if exp > 0 { (exp / 10) as usize } else { 0 }];
    let mut dec: i32 = if exp > 0 { (bytes / (1u64 << exp)) as i32 } else { bytes as i32 };
    let mut frac: u64 = if exp > 0 { bytes % (1u64 << exp) } else { 0 };
    if frac != 0 {
        if frac >= u64::MAX / 1000 {
            frac = ((frac / 1024) * 1000) / (1u64 << (exp - 10));
        } else {
            frac = (frac * 1000) / (1u64 << exp);
        }
        frac = ((frac + 50) / 100) * 10;
        if frac == 100 {
            dec += 1;
            frac = 0;
        }
    }
    let mut s = if frac != 0 {
        let mut t = format!("{}.{:02}", dec, frac).into_bytes();
        if t.last() == Some(&b'0') {
            t.pop();
        }
        t
    } else {
        dec.to_string().into_bytes()
    };
    s.push(letra);
    s
}

impl Lsmem {
    fn openat(&self, rel: &[u8], flags: i32) -> i32 {
        if self.dirfd < 0 {
            return -1;
        }
        let r = if rel.first() == Some(&b'/') { &rel[1..] } else { rel };
        let c = cstr(r);
        unsafe { libc::openat(self.dirfd, c.as_ptr() as *const libc::c_char, flags | libc::O_CLOEXEC) }
    }

    /// ul_path_read_buffer: até bufsz-1 bytes, tira um '\n' do fim. Err(()) = erro.
    fn read_buffer(&self, rel: &[u8], bufsz: usize) -> Result<Vec<u8>, ()> {
        self.read_buffer_rc(rel, bufsz).map(|x| x.0)
    }

    /// o mesmo, com o rc do C (bytes lidos; menos 1 se tirou o '\n')
    fn read_buffer_rc(&self, rel: &[u8], bufsz: usize) -> Result<(Vec<u8>, usize, bool), ()> {
        let fd = self.openat(rel, libc::O_RDONLY);
        if fd < 0 {
            return Err(());
        }
        let mut buf = vec![0u8; bufsz - 1];
        let mut n = 0usize;
        let mut erro = false;
        // read_all: repete em EINTR/EAGAIN, para no fim
        while n < buf.len() {
            let r = unsafe { libc::read(fd, buf[n..].as_mut_ptr() as *mut libc::c_void, buf.len() - n) };
            if r < 0 {
                let e = errno();
                if e == libc::EINTR || e == libc::EAGAIN {
                    continue;
                }
                erro = n == 0;
                break;
            }
            if r == 0 {
                break;
            }
            n += r as usize;
        }
        unsafe { libc::close(fd) };
        if erro {
            return Err(());
        }
        buf.truncate(n);
        let nl = buf.last() == Some(&b'\n');
        if nl {
            buf.pop();
        }
        let rc = buf.len();
        Ok((buf, rc, nl))
    }

    /// ul_path_read_string: o strdup corta no primeiro NUL; Some só com rc > 0
    fn read_string(&self, rel: &[u8]) -> Option<Vec<u8>> {
        let b = self.read_buffer(rel, 8192).ok()?;
        if b.is_empty() {
            return None;
        }
        let k = b.iter().position(|&c| c == 0).unwrap_or(b.len());
        Some(b[..k].to_vec())
    }

    /// ul_path_read_s32: fscanf("%d")
    fn read_s32(&self, rel: &[u8]) -> Option<i32> {
        let fd = self.openat(rel, libc::O_RDONLY);
        if fd < 0 {
            return None;
        }
        let mut dados = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            let r = unsafe { libc::read(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
            if r <= 0 {
                break;
            }
            dados.extend_from_slice(&buf[..r as usize]);
            if dados.len() > 1 << 16 {
                break;
            }
        }
        unsafe { libc::close(fd) };
        let mut i = 0;
        while i < dados.len() && matches!(dados[i], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
            i += 1;
        }
        let mut neg = false;
        if i < dados.len() && (dados[i] == b'+' || dados[i] == b'-') {
            neg = dados[i] == b'-';
            i += 1;
        }
        let ini = i;
        let mut v: i128 = 0;
        while i < dados.len() && dados[i].is_ascii_digit() {
            if v < (1i128 << 80) {
                v = v * 10 + (dados[i] - b'0') as i128;
            }
            i += 1;
        }
        if i == ini {
            return None;
        }
        if neg {
            v = -v;
        }
        let l = v.clamp(i64::MIN as i128, i64::MAX as i128) as i64;
        Some(l as i32)
    }

    fn get_node(&self, name: &[u8]) -> Result<i32, i32> {
        let fd = self.openat(name, libc::O_RDONLY);
        if fd < 0 {
            return Err(errno());
        }
        let d = unsafe { libc::fdopendir(fd) };
        if d.is_null() {
            let e = errno();
            unsafe { libc::close(fd) };
            return Err(e);
        }
        let mut node = -1;
        loop {
            let de = unsafe { libc::readdir(d) };
            if de.is_null() {
                break;
            }
            let nome = unsafe { std::ffi::CStr::from_ptr((*de).d_name.as_ptr()) }.to_bytes();
            if !nome.starts_with(b"node") || !so_digitos(&nome[4..]) {
                continue;
            }
            // strtol: estouro do long = ERANGE (continua); depois vira int
            let mut v: u128 = 0;
            let mut estouro = false;
            for &c in &nome[4..] {
                v = v * 10 + (c - b'0') as u128;
                if v > i64::MAX as u128 {
                    estouro = true;
                    break;
                }
            }
            if estouro {
                continue;
            }
            node = v as i64 as i32;
            break;
        }
        unsafe { libc::closedir(d) };
        Ok(node)
    }

    fn falha_abrir(&mut self, name: &[u8], e: i32) -> ! {
        warn(&self.prog, &[b"Failed to open ".as_slice(), name].concat(), e);
        let p = self.prog.clone();
        fim(&mut self.out, &p, 1, 1)
    }

    fn read_attrs(&mut self, name: &[u8]) -> Bloco {
        let mut b = Bloco { index: 0, count: 1, state: UNKNOWN, node: 0, zones: Vec::new(), removable: false };
        let (v, est, _) = crate::numeros::strtoumax(&name[6..], 10);
        b.index = if est { u64::MAX } else { v };
        let mut p = name.to_vec();
        p.extend_from_slice(b"/removable");
        if let Some(x) = self.read_s32(&p) {
            b.removable = x == 1;
        }
        let mut p = name.to_vec();
        p.extend_from_slice(b"/state");
        if let Some(l) = self.read_string(&p) {
            b.state = match l.as_slice() {
                b"offline" => OFFLINE,
                b"online" => ONLINE,
                b"going-offline" => GOING,
                _ => UNKNOWN,
            };
        }
        if self.have_nodes {
            match self.get_node(name) {
                Ok(n) => b.node = n,
                Err(e) => self.falha_abrir(name, e),
            }
        }
        if self.have_zones {
            let mut p = name.to_vec();
            p.extend_from_slice(b"/valid_zones");
            if let Some(l) = self.read_string(&p) {
                for tok in l.split(|&c| c == b' ').filter(|t| !t.is_empty()).take(MAX_ZONAS) {
                    let id = ZONAS.iter().position(|z| z.eq_ignore_ascii_case(tok)).unwrap_or(ZONE_UNKNOWN);
                    b.zones.push(id);
                }
            }
        }
        b
    }

    fn mergeable(&self, b: &Bloco) -> bool {
        let Some(cur) = self.blocos.last() else { return false };
        if self.list_all {
            return false;
        }
        if cur.index.wrapping_add(cur.count) != b.index {
            return false;
        }
        if self.split_state && cur.state != b.state {
            return false;
        }
        if self.split_removable && cur.removable != b.removable {
            return false;
        }
        if self.split_node && self.have_nodes && cur.node != b.node {
            return false;
        }
        if self.split_zones && self.have_zones {
            if cur.zones.len() != b.zones.len() {
                return false;
            }
            for i in 0..cur.zones.len() {
                if cur.zones[i] == ZONE_UNKNOWN || cur.zones[i] != b.zones[i] {
                    return false;
                }
            }
        }
        true
    }

    fn read_basic_info(&mut self) -> Result<(), Repassa> {
        let acesso = |s: &Self, rel: &[u8]| -> bool {
            if s.dirfd < 0 {
                return false;
            }
            let c = cstr(rel);
            unsafe { libc::faccessat(s.dirfd, c.as_ptr() as *const libc::c_char, libc::F_OK, 0) == 0 }
        };
        if !acesso(self, b"block_size_bytes") {
            warnx(&self.prog, b"This system does not support memory blocks");
            let p = self.prog.clone();
            fim(&mut self.out, &p, 1, 1);
        }
        let c = cstr(&self.absdir);
        let d = unsafe { libc::opendir(c.as_ptr() as *const libc::c_char) };
        if d.is_null() {
            return Err(Repassa);
        }
        let mut nomes = Vec::new();
        loop {
            let de = unsafe { libc::readdir(d) };
            if de.is_null() {
                break;
            }
            let nome = unsafe { std::ffi::CStr::from_ptr((*de).d_name.as_ptr()) }.to_bytes();
            if nome.starts_with(b"memory") && so_digitos(&nome[6..]) {
                nomes.push(nome.to_vec());
            }
        }
        unsafe { libc::closedir(d) };
        if nomes.is_empty() {
            return Err(Repassa);
        }
        nomes.sort_by(|a, b| strverscmp(a, b));
        self.dirs = nomes;
        if self.c239 {
            let n0 = self.dirs[0].clone();
            match self.get_node(&n0) {
                Ok(n) => self.have_nodes = n != -1,
                Err(e) => self.falha_abrir(&n0, e),
            }
        } else {
            for k in 0..self.dirs.len() {
                let n = self.dirs[k].clone();
                match self.get_node(&n) {
                    Ok(-1) => {}
                    Ok(_) => {
                        self.have_nodes = true;
                        break;
                    }
                    Err(e) => self.falha_abrir(&n, e),
                }
            }
        }
        self.have_zones = acesso(self, b"memory0/valid_zones");
        Ok(())
    }

    fn read_info(&mut self) -> Result<(), Repassa> {
        // ul_path_read_buffer devolve quantos bytes leu (menos o '\n' tirado); <= 0 = erro
        let (mut buf, _, nl) = match self.read_buffer_rc(b"block_size_bytes", 128) {
            Ok(x) if x.1 > 0 => x,
            _ => return Err(Repassa),
        };
        // 2.39: sem '\n' no fim, o ul_path_read_buffer apagava o último caractere
        if self.c239 && !nl {
            buf.pop();
        }
        let buf: Vec<u8> = buf.split(|&c| c == 0).next().unwrap_or(&[]).to_vec();
        let (v, est, _) = crate::numeros::strtoumax(&buf, 16);
        if est {
            warn(&self.prog, b"failed to read memory block size", libc::ERANGE);
            let p = self.prog.clone();
            fim(&mut self.out, &p, 1, 1);
        }
        self.block_size = v;
        for k in 0..self.dirs.len() {
            let n = self.dirs[k].clone();
            let b = self.read_attrs(&n);
            if b.state == ONLINE {
                self.mem_online = self.mem_online.wrapping_add(self.block_size);
            } else {
                self.mem_offline = self.mem_offline.wrapping_add(self.block_size);
            }
            if self.mergeable(&b) {
                if let Some(l) = self.blocos.last_mut() {
                    l.count = l.count.wrapping_add(1);
                }
                continue;
            }
            self.blocos.push(b);
        }
        Ok(())
    }

    fn summary(&mut self) {
        let w = if self.c239 { 23 } else { 32 };
        let linhas: [(&str, u64); 3] = [
            ("Memory block size:", self.block_size),
            ("Total online memory:", self.mem_online),
            ("Total offline memory:", self.mem_offline),
        ];
        for (rot, v) in linhas {
            let s = if self.bytes {
                format!("{:<w$} {:>15}\n", rot, v as i64, w = w)
            } else {
                let h = tamanho_humano(v);
                format!("{:<w$} {:>5}\n", rot, String::from_utf8_lossy(&h), w = w)
            };
            self.out.put(s.as_bytes());
        }
    }
}

fn col_id(nome: &[u8], prog: &[u8], resto: &[u8]) -> Option<usize> {
    for (i, (n, _, _)) in COLS.iter().enumerate() {
        if n.eq_ignore_ascii_case(nome) {
            return Some(i);
        }
    }
    warnx(prog, &[b"unknown column: ".as_slice(), resto].concat());
    None
}

/// string_add_to_idarray(): Err(()) = falhou (sai com 1, sem mais mensagem)
fn add_idarray(lista: &[u8], ary: &mut Vec<usize>, cap: usize, prog: &[u8]) -> Result<(), ()> {
    if lista.is_empty() || ary.len() > cap {
        return Err(());
    }
    let l = if lista[0] == b'+' {
        &lista[1..]
    } else {
        ary.clear();
        lista
    };
    let arysz = cap - ary.len();
    if l.is_empty() || arysz == 0 {
        return Err(());
    }
    let mut n = 0;
    let mut begin: Option<usize> = None;
    let mut p = 0;
    while p < l.len() {
        if n >= arysz {
            return Err(());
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
        let (Some(b), Some(e)) = (begin, end) else {
            p += 1;
            continue;
        };
        if e <= b {
            return Err(());
        }
        let id = col_id(&l[b..e], prog, &l[b..]).ok_or(())?;
        ary.push(id);
        n += 1;
        begin = None;
        if e == l.len() {
            break;
        }
        p += 1;
    }
    Ok(())
}

pub fn main(mut argv: Vec<Vec<u8>>) -> i32 {
    let orig = argv.clone();
    let prog = short_name(&argv[0]);
    for (k, _) in std::env::vars_os() {
        let k = k.to_string_lossy();
        if k.starts_with("LIBSMARTCOLS_") || k == "ULPATH_DEBUG" {
            crate::comum::repassa_c("lsmem", &orig);
        }
    }
    let c239 = std::env::var("NULA_UL_COMPAT").map(|v| v == "2.39").unwrap_or(false);
    let mut out = Out::new();
    let lo = [
        LongOpt::new("all", NO, b'a' as i32),
        LongOpt::new("bytes", NO, b'b' as i32),
        LongOpt::new("help", NO, b'h' as i32),
        LongOpt::new("json", NO, b'J' as i32),
        LongOpt::new("noheadings", NO, b'n' as i32),
        LongOpt::new("output", REQ, b'o' as i32),
        LongOpt::new("output-all", NO, 129),
        LongOpt::new("pairs", NO, b'P' as i32),
        LongOpt::new("raw", NO, b'r' as i32),
        LongOpt::new("sysroot", REQ, b's' as i32),
        LongOpt::new("split", REQ, b'S' as i32),
        LongOpt::new("version", NO, b'V' as i32),
        LongOpt::new("summary", OPT, 128),
    ];
    let excl: [&[u8]; 2] = [b"JPr", b"Sa"];
    let longo = |c: u8| -> &'static [u8] {
        match c {
            b'J' => b"json",
            b'P' => b"pairs",
            b'r' => b"raw",
            b'S' => b"split",
            _ => b"all",
        }
    };
    let mut st = [0u8; 2];
    let (mut list_all, mut bytes, mut json, mut noheadings, mut export, mut raw) = (false, false, false, false, false, false);
    let (mut want_table, mut want_summary) = (true, true);
    let mut outarg: Option<Vec<u8>> = None;
    let mut splitarg: Option<Vec<u8>> = None;
    let mut prefix: Option<Vec<u8>> = None;
    let mut columns: Vec<usize> = Vec::new();
    let mut g = Getopt::new();
    let mut li = 0;
    loop {
        let c = g.next(&mut argv, b"abhJno:PrS:s:V", Some(&lo), &mut li, false);
        if c == -1 {
            break;
        }
        if (0..128).contains(&c) {
            let cc = c as u8;
            for (e, grupo) in excl.iter().enumerate() {
                if grupo[0] > cc {
                    break;
                }
                for &op in grupo.iter() {
                    if op > cc {
                        break;
                    }
                    if op != cc {
                        continue;
                    }
                    if st[e] == 0 {
                        st[e] = cc;
                    } else if st[e] != cc {
                        let mut m = prog.clone();
                        m.extend_from_slice(b": mutually exclusive arguments:");
                        for &o in grupo.iter() {
                            m.extend_from_slice(b" --");
                            m.extend_from_slice(longo(o));
                        }
                        m.push(b'\n');
                        eprint_bytes(&m);
                        fim(&mut out, &prog, 1, 1);
                    }
                }
            }
        }
        let arg = g.optarg.clone();
        match c {
            c if c == b'a' as i32 => list_all = true,
            c if c == b'b' as i32 => bytes = true,
            c if c == b'J' as i32 => {
                json = true;
                want_summary = false;
            }
            c if c == b'n' as i32 => noheadings = true,
            c if c == b'o' as i32 => outarg = arg,
            129 => columns = (0..COLS.len()).collect(),
            c if c == b'P' as i32 => {
                export = true;
                want_summary = false;
            }
            c if c == b'r' as i32 => {
                raw = true;
                want_summary = false;
            }
            c if c == b's' as i32 => prefix = arg,
            c if c == b'S' as i32 => splitarg = arg,
            128 => match arg.as_deref() {
                Some(b"never") => want_summary = false,
                Some(b"only") => want_table = false,
                Some(b"always") => want_summary = true,
                Some(_) => {
                    warnx(&prog, b"unsupported --summary argument");
                    fim(&mut out, &prog, 1, 1);
                }
                None => want_table = false,
            },
            c if c == b'h' as i32 || c == b'V' as i32 => crate::comum::repassa_c("lsmem", &orig),
            _ => {
                eprint_bytes(&[b"Try '".as_slice(), &prog, b" --help' for more information.\n"].concat());
                fim(&mut out, &prog, 1, 1);
            }
        }
    }
    if argv.len() != g.optind {
        warnx(&prog, b"bad usage");
        eprint_bytes(&[b"Try '".as_slice(), &prog, b" --help' for more information.\n"].concat());
        fim(&mut out, &prog, 1, 1);
    }
    if !want_table && !want_summary {
        warnx(&prog, b"options --{raw,json,pairs} and --summary=only are mutually exclusive");
        fim(&mut out, &prog, 1, 1);
    }
    // a largura do terminal fica com o C
    if want_table && unsafe { libc::isatty(1) } == 1 {
        crate::comum::repassa_c("lsmem", &orig);
    }
    const DIR: &[u8] = b"/sys/devices/system/memory";
    let absdir = match &prefix {
        Some(p) => {
            if p.len() > 3000 {
                crate::comum::repassa_c("lsmem", &orig);
            }
            let p = p.split(|&c| c == 0).next().unwrap_or(&[]);
            [p, b"/", &DIR[1..]].concat()
        }
        None => DIR.to_vec(),
    };
    let ca = cstr(&absdir);
    if unsafe { libc::access(ca.as_ptr() as *const libc::c_char, libc::F_OK) } != 0 {
        let e = errno();
        warn(&prog, b"cannot open /sys/devices/system/memory", e);
        fim(&mut out, &prog, 1, 1);
    }
    let dirfd = unsafe { libc::open(ca.as_ptr() as *const libc::c_char, libc::O_RDONLY | libc::O_CLOEXEC) };
    // o buffer do stdout é escolhido no 1º printf do C (fstat do fd 1), depois de abrir a pasta:
    // com o stdout fechado, a pasta vira o fd 1
    let out = Out::new();
    let mut l = Lsmem {
        prog: prog.clone(),
        out,
        dirfd,
        absdir,
        dirs: Vec::new(),
        blocos: Vec::new(),
        block_size: 0,
        mem_online: 0,
        mem_offline: 0,
        have_nodes: false,
        have_zones: false,
        list_all,
        bytes,
        split_state: false,
        split_node: false,
        split_removable: false,
        split_zones: false,
        c239,
    };
    if !want_table && want_summary {
        if l.read_basic_info().is_err() || l.read_info().is_err() {
            crate::comum::repassa_c("lsmem", &orig);
        }
        l.summary();
        fim(&mut l.out, &prog, 0, 1);
    }
    if columns.is_empty() {
        columns = vec![COL_RANGE, COL_SIZE, COL_STATE, COL_REMOVABLE, COL_BLOCK];
    }
    if let Some(o) = &outarg {
        if add_idarray(o, &mut columns, COLS.len() * 2, &prog).is_err() {
            fim(&mut l.out, &prog, 1, 1);
        }
    }
    let mut tb = scols::Table::new();
    tb.fmt = if json {
        scols::Fmt::Json
    } else if export {
        scols::Fmt::Export
    } else if raw {
        scols::Fmt::Raw
    } else {
        scols::Fmt::Human
    };
    tb.noheadings = noheadings;
    if json {
        tb.name = Some(b"memory".to_vec());
    }
    for &id in &columns {
        let (n, w, f) = COLS[id];
        let mut col = Col::new(Some(n), w, f);
        if json {
            col.json = match id {
                COL_SIZE if bytes => Json::Num,
                COL_NODE => Json::Num,
                COL_REMOVABLE => Json::Bool,
                _ => Json::Str,
            };
        }
        tb.add_col(col);
    }
    let split: Vec<usize> = match &splitarg {
        Some(s) => {
            let mut v = Vec::new();
            if !s.eq_ignore_ascii_case(b"none") && add_idarray(s, &mut v, COLS.len(), &prog).is_err() {
                fim(&mut l.out, &prog, 1, 1);
            }
            v
        }
        None => columns.clone(),
    };
    for id in split {
        match id {
            COL_STATE => l.split_state = true,
            COL_NODE => l.split_node = true,
            COL_REMOVABLE => l.split_removable = true,
            COL_ZONES => l.split_zones = true,
            _ => {}
        }
    }
    if l.read_basic_info().is_err() || l.read_info().is_err() {
        crate::comum::repassa_c("lsmem", &orig);
    }
    if want_table {
        let bs = l.block_size;
        for b in l.blocos.clone() {
            let ln = tb.add_line(None);
            for (i, &id) in columns.iter().enumerate() {
                let start = b.index.wrapping_mul(bs);
                let size = b.count.wrapping_mul(bs);
                let s: Option<Vec<u8>> = match id {
                    COL_RANGE => Some(format!("0x{:016x}-0x{:016x}", start, start.wrapping_add(size).wrapping_sub(1)).into_bytes()),
                    COL_SIZE => Some(if bytes { (size as i64).to_string().into_bytes() } else { tamanho_humano(size) }),
                    COL_STATE => Some(
                        match b.state {
                            ONLINE => &b"online"[..],
                            OFFLINE => b"offline",
                            GOING => b"on->off",
                            _ => b"?",
                        }
                        .to_vec(),
                    ),
                    COL_REMOVABLE => {
                        if b.state == ONLINE {
                            Some(if b.removable { b"yes".to_vec() } else { b"no".to_vec() })
                        } else {
                            None
                        }
                    }
                    COL_BLOCK => Some(if b.count == 1 {
                        (b.index as i64).to_string().into_bytes()
                    } else {
                        format!("{}-{}", b.index as i64, b.index.wrapping_add(b.count).wrapping_sub(1) as i64).into_bytes()
                    }),
                    COL_NODE => {
                        if l.have_nodes {
                            Some(b.node.to_string().into_bytes())
                        } else {
                            None
                        }
                    }
                    _ => {
                        if l.have_zones {
                            let nomes: Vec<&[u8]> = b.zones.iter().map(|&z| ZONAS[z]).collect();
                            Some(nomes.join(&b'/'))
                        } else {
                            None
                        }
                    }
                };
                tb.set(ln, i, s);
            }
        }
        let mut buf = Vec::new();
        if tb.print(&mut buf).is_err() {
            crate::comum::repassa_c("lsmem", &orig);
        }
        l.out.put(&buf);
        if want_summary {
            l.out.put(b"\n");
        }
    }
    if want_summary {
        l.summary();
    }
    fim(&mut l.out, &prog, 0, 1)
}
