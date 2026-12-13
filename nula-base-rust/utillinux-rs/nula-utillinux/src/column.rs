//! column(1) do util-linux (text-utils/column.c, licença BSD-4-Clause-UC; a parte de tabela usa a
//! libsmartcols, LGPL-2.1-or-later, imitada em scols.rs), em Rust.
//!
//! Faz: modo colunas (padrão), -x, modo simples, -t/--table com -N -d -J -n -l -L -s -o -m -c
//! -R -T -E -H -O -r/-i/-p, e -S (só 2.41).
//!
//! Passa pro column em C, antes de ler a entrada: -h, -V, -C, -W, -e, qualquer erro de opção ou de
//! combinação de opções, variáveis LIBSMARTCOLS_*. Depois de ler a entrada (o C recebe a mesma
//! entrada por um cano): tabela que precisa encolher pra caber na largura (o algoritmo de
//! encolher mudou do 2.39 pro 2.41), árvore com ciclo, -O repetido, -S 0 com tudo vazio (o C
//! divide por zero), números de coluna gigantes.
//!
//! Versões: segue o 2.41 (o do Void). Com NULA_UL_COMPAT=2.39 faz como o 2.39 (testes daqui):
//! largura sem entender ESC de cores/links, nome de coluna sem a forma "shellvar", sem -S.

use crate::comum::{fim, short_name, strerror, Out};
use crate::gnu_getopt::{Getopt, LongOpt, NO, REQ};
use crate::largura::wcwidth;
use crate::scols::{self, Col, Fmt, PrecisaC, FL_HIDDEN, FL_NOEXTREMES, FL_RIGHT, FL_TREE, FL_TRUNC};
use crate::wide::{decode, locale_utf8, Dec};

const TABCHAR_CELLS: usize = 8;

#[derive(PartialEq, Clone, Copy)]
enum Modo {
    FillCols,
    FillRows,
    Table,
    Simple,
}

/// Por que desistir: passar pro C antes de ler nada, ou depois de ler (com a entrada guardada).
enum Desiste {
    Antes,
    Depois,
}

impl From<PrecisaC> for Desiste {
    fn from(_: PrecisaC) -> Self {
        Desiste::Depois
    }
}

struct Ctl {
    modo: Modo,
    termwidth: Option<usize>, // None = não dado (-1 no C); Some(0) = ilimitado
    colnames: Option<Vec<Vec<u8>>>,
    tab_name: Option<Vec<u8>>,
    tab_order: Option<Vec<u8>>,
    colright: Option<Vec<u8>>,
    coltrunc: Option<Vec<u8>>,
    colnoextrem: Option<Vec<u8>>,
    colhide: Option<Vec<u8>>,
    tree: Option<Vec<u8>>,
    tree_id: Option<Vec<u8>>,
    tree_parent: Option<Vec<u8>>,
    insep: Vec<u32>,
    outsep: Vec<u8>,
    maxncols: usize,
    mincolsep: usize,
    greedy: bool,
    json: bool,
    hide_unnamed: bool,
    maxout: bool,
    keep_empty: bool,
    noheadings: bool,
    use_spaces: bool,
    utf8: bool,
    v241: bool,
}

pub fn main(argv: Vec<Vec<u8>>) -> i32 {
    let orig = argv.clone();
    let mut entrada: Option<Vec<u8>> = None;
    match run(argv, &mut entrada) {
        Ok(rc) => rc,
        Err(Desiste::Antes) => crate::comum::repassa_c("column", &orig),
        Err(Desiste::Depois) => crate::comum::repassa_c_entrada("column", &orig, entrada.as_deref()),
    }
}

fn longopts(v241: bool) -> Vec<LongOpt> {
    let mut v = vec![
        LongOpt::new("columns", REQ, b'c' as i32),
        LongOpt::new("fillrows", NO, b'x' as i32),
        LongOpt::new("help", NO, b'h' as i32),
        LongOpt::new("json", NO, b'J' as i32),
        LongOpt::new("keep-empty-lines", NO, b'L' as i32),
        LongOpt::new("output-separator", REQ, b'o' as i32),
        LongOpt::new("output-width", REQ, b'c' as i32),
        LongOpt::new("separator", REQ, b's' as i32),
        LongOpt::new("table", NO, b't' as i32),
        LongOpt::new("table-columns", REQ, b'N' as i32),
        LongOpt::new("table-column", REQ, b'C' as i32),
        LongOpt::new("table-columns-limit", REQ, b'l' as i32),
        LongOpt::new("table-hide", REQ, b'H' as i32),
        LongOpt::new("table-name", REQ, b'n' as i32),
        LongOpt::new("table-maxout", NO, b'm' as i32),
        LongOpt::new("table-noextreme", REQ, b'E' as i32),
        LongOpt::new("table-noheadings", NO, b'd' as i32),
        LongOpt::new("table-order", REQ, b'O' as i32),
        LongOpt::new("table-right", REQ, b'R' as i32),
        LongOpt::new("table-truncate", REQ, b'T' as i32),
        LongOpt::new("table-wrap", REQ, b'W' as i32),
        LongOpt::new("table-empty-lines", NO, b'L' as i32),
        LongOpt::new("table-header-repeat", NO, b'e' as i32),
        LongOpt::new("tree", REQ, b'r' as i32),
        LongOpt::new("tree-id", REQ, b'i' as i32),
        LongOpt::new("tree-parent", REQ, b'p' as i32),
    ];
    if v241 {
        v.push(LongOpt::new("use-spaces", REQ, b'S' as i32));
    }
    v.push(LongOpt::new("version", NO, b'V' as i32));
    v
}

/// strtou32_or_err só no caso fácil (só dígitos e cabe em 32 bits); o resto o C decide.
fn u32_simples(s: &[u8]) -> Option<u32> {
    if s.is_empty() || !s.iter().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let mut v: u64 = 0;
    for &c in s {
        v = v * 10 + (c - b'0') as u64;
        if v > u32::MAX as u64 {
            return None;
        }
    }
    Some(v as u32)
}

/// ul_strv_split(s, ","): pedaços não vazios
fn split_virgula(s: &[u8]) -> Vec<Vec<u8>> {
    s.split(|&c| c == b',').filter(|p| !p.is_empty()).map(|p| p.to_vec()).collect()
}

/// Decodifica uma string inteira como o mbstowcs; None se tiver sequência inválida.
fn mbs_to_wcs(s: &[u8], utf8: bool) -> Option<Vec<u32>> {
    let mut v = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        match decode(&s[i..], utf8) {
            Dec::Ok(c, n) => {
                v.push(c);
                i += n;
            }
            _ => return None,
        }
    }
    Some(v)
}

fn valido(s: &[u8], utf8: bool) -> bool {
    if !utf8 {
        return s.is_ascii();
    }
    let mut i = 0;
    while i < s.len() {
        if s[i] < 0x80 {
            i += 1;
            continue;
        }
        match decode(&s[i..], utf8) {
            Dec::Ok(_, n) => i += n,
            _ => return false,
        }
    }
    true
}

/// mbs_invalid_encode: byte inválido (e a "\" de um "\x") vira \xHH.
fn invalid_encode(s: &[u8], utf8: bool) -> Vec<u8> {
    const HX: &[u8; 16] = b"0123456789abcdef";
    let mut r = Vec::with_capacity(s.len() * 2);
    let mut i = 0;
    while i < s.len() {
        match decode(&s[i..], utf8) {
            Dec::Ok(_, n) => {
                if s[i] == b'\\' && i + 1 < s.len() && s[i + 1] == b'x' {
                    r.extend_from_slice(b"\\x5c");
                    i += 1;
                } else {
                    r.extend_from_slice(&s[i..i + n]);
                    i += n;
                }
            }
            _ => {
                // isprint() de um byte >= 0x80 é falso em C e C.UTF-8
                let c = s[i];
                r.extend_from_slice(&[b'\\', b'x', HX[(c >> 4) as usize], HX[(c & 15) as usize]]);
                i += 1;
            }
        }
    }
    r
}

// estados do ansi_esc_width (2.41)
const A_CHR: u8 = b'A';
const A_ESC: u8 = 0x1b;
const A_SGR: u8 = b'[';
const A_OSC: u8 = b']';
const A_LNK: u8 = b'8';
const A_LBL: u8 = 0x7;
const A_LSP: u8 = b';';
const A_LSG: u8 = b'M';
const A_END: u8 = b'\\';

fn ansi_esc_width(state: &mut u8, found: &mut usize, c: u32, chw: usize) -> usize {
    match *state {
        A_CHR => {
            if c == 0x1b {
                *state = A_ESC;
            }
            return 0;
        }
        A_ESC => {
            match c {
                0x5b => *state = A_SGR,
                0x5d => *state = A_OSC,
                0x5f | 0x50 | 0x5e => *state = A_END,
                _ => {
                    *state = A_CHR;
                    return 0;
                }
            }
            *found = 1;
            return 0;
        }
        A_SGR => {
            *found = found.wrapping_add(chw);
            if (0x30..=0x3f).contains(&c) {
                return 0;
            }
            // (no C: "*str <= '@' && *str >= '~'" nunca é verdade)
        }
        A_OSC => {
            *found = found.wrapping_add(chw);
            *state = if c == A_LNK as u32 { A_LNK } else { A_END };
            return 0;
        }
        A_LNK => {
            match c {
                0x7 => *state = A_LBL,
                0x1b => {
                    *found = found.wrapping_add(2);
                    *state = A_LBL;
                }
                _ => *found = found.wrapping_add(chw),
            }
            return 0;
        }
        A_LBL => {
            if c == 0x1b {
                *found = found.wrapping_add(chw);
                *state = A_LSP;
            }
            return 0;
        }
        A_LSP => {
            *found = found.wrapping_add(chw);
            *state = if c == b'[' as u32 { A_LSG } else { A_END };
            return 0;
        }
        A_LSG => {
            *found = found.wrapping_add(chw);
            if !(0x30..=0x3f).contains(&c) {
                *state = A_LBL;
            }
            return 0;
        }
        _ => {
            // A_END
            match c {
                0x1b => *found = found.wrapping_add(chw),
                0x7 | 0x9c => {}
                _ => {
                    *found = found.wrapping_add(chw);
                    return 0;
                }
            }
        }
    }
    let res = *found;
    *state = A_CHR;
    *found = 0;
    res
}

/// width() do column.c: soma do wcwidth dos imprimíveis (2.41: menos as sequências ESC).
fn largura(s: &[u8], ctl: &Ctl) -> usize {
    let mut count: usize = 0;
    let mut found: usize = 0;
    let mut state = A_CHR;
    let mut i = 0;
    while i < s.len() {
        let (c, n) = match decode(&s[i..], ctl.utf8) {
            Dec::Ok(c, n) => (c, n),
            _ => (s[i] as u32, 1), // não acontece: a entrada já foi validada
        };
        i += n;
        let x = wcwidth(c);
        let chw = if x > 0 { x as usize } else { 0 };
        if ctl.v241 {
            let nonpr = ansi_esc_width(&mut state, &mut found, c, chw);
            count = count.wrapping_add(chw.wrapping_sub(nonpr));
        } else {
            count += chw;
        }
    }
    count
}

fn term_width() -> usize {
    let mut ws: libc::winsize = unsafe { std::mem::zeroed() };
    let mut c: i64 = 0;
    if unsafe { libc::ioctl(1, libc::TIOCGWINSZ, &mut ws) } == 0 {
        c = ws.ws_col as i64;
    }
    if c <= 0 {
        if let Some(v) = std::env::var_os("COLUMNS") {
            use std::os::unix::ffi::OsStrExt;
            let b = v.as_bytes();
            if let Some(x) = strtol_inteiro(b) {
                if x > 0 && x <= i32::MAX as i64 {
                    c = x;
                }
            }
        }
    }
    if c > 0 {
        c as usize
    } else {
        80
    }
}

/// strtol(s, &end, 10) que tem que consumir tudo (como get_env_int)
fn strtol_inteiro(b: &[u8]) -> Option<i64> {
    let (v, n, err) = strtol(b);
    if err || n == 0 || n != b.len() {
        return None;
    }
    Some(v)
}

/// strtol base 10: (valor, bytes consumidos (0 = nada), estourou)
fn strtol(b: &[u8]) -> (i64, usize, bool) {
    let mut i = 0;
    while i < b.len() && matches!(b[i], b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r') {
        i += 1;
    }
    let mut neg = false;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        neg = b[i] == b'-';
        i += 1;
    }
    let ini = i;
    let mut v: i128 = 0;
    let mut over = false;
    while i < b.len() && b[i].is_ascii_digit() {
        v = v * 10 + (b[i] - b'0') as i128;
        if v > (i64::MAX as i128) + 1 {
            over = true;
            v = (i64::MAX as i128) + 1;
        }
        i += 1;
    }
    if i == ini {
        return (0, 0, false);
    }
    let v = if neg { -v } else { v };
    if v > i64::MAX as i128 {
        return (i64::MAX, i, true);
    }
    if v < i64::MIN as i128 {
        return (i64::MIN, i, true);
    }
    (v as i64, i, over && !(neg && v == i64::MIN as i128))
}

/// ul_parse_range(str, &low, &up, 0) — devolve Some((low, up)) quando dá 0
fn parse_range(s: &[u8]) -> Option<(i32, i32)> {
    if !s.is_empty() && s[0] == b':' {
        let r = &s[1..];
        let (v, n, e) = strtol(r);
        if e || n == 0 || n != r.len() {
            return None;
        }
        return Some((0, v as i32));
    }
    let (v, n, e) = strtol(s);
    if e || n == 0 {
        return None;
    }
    let low = v as i32;
    let mut up = low;
    let rest = &s[n..];
    if rest == b":" {
        up = 0;
    } else if !rest.is_empty() && (rest[0] == b'-' || rest[0] == b':') {
        let r = &rest[1..];
        let (v2, n2, e2) = strtol(r);
        if e2 || n2 == 0 || n2 != r.len() {
            return None;
        }
        up = v2 as i32;
    }
    Some((low, up))
}

/// Tabela + identidade de cada coluna (pra seguir as colunas quando o -O mexe na ordem)
struct Tab {
    t: scols::Table,
    ids: Vec<usize>,
}

enum Falha {
    Erro(Vec<u8>),
    C,
}

impl From<PrecisaC> for Falha {
    fn from(_: PrecisaC) -> Self {
        Falha::C
    }
}

impl Tab {
    fn ncols(&self) -> usize {
        self.t.cols.len()
    }
    fn get_last_visible(&self, mut n: usize) -> Option<usize> {
        for k in (0..self.ncols()).rev() {
            if self.t.cols[k].flags & FL_HIDDEN != 0 {
                continue;
            }
            if n == 0 {
                return Some(k);
            }
            n -= 1;
        }
        None
    }
    fn by_name(&self, name: &[u8], v241: bool) -> Option<usize> {
        for k in 0..self.ncols() {
            if self.t.cols[k].name.as_deref() == Some(name) {
                return Some(k);
            }
        }
        if v241 {
            for k in 0..self.ncols() {
                if let Some(n) = self.t.cols[k].name.as_deref() {
                    if n.is_empty() {
                        continue;
                    }
                    if scols::shellvar_name(n).as_deref() == Some(name) {
                        return Some(k);
                    }
                }
            }
        }
        None
    }
    /// string_to_column: posição atual da coluna
    fn string_to_column(&self, s: &[u8], v241: bool) -> Result<usize, Falha> {
        let cl = if !s.is_empty() && s.iter().all(|c| c.is_ascii_digit()) {
            let n = match u32_simples(s) {
                Some(n) => n,
                None => return Err(Falha::C),
            };
            let n = n.wrapping_sub(1) as usize;
            if n < self.ncols() {
                Some(n)
            } else {
                None
            }
        } else if s == b"-1" {
            self.get_last_visible(0)
        } else {
            self.by_name(s, v241)
        };
        match cl {
            Some(k) => Ok(k),
            None => {
                let mut m = b"undefined column name '".to_vec();
                m.extend_from_slice(s);
                m.push(b'\'');
                Err(Falha::Erro(m))
            }
        }
    }

    fn apply_flag(&mut self, list: &[u8], flag: u32, v241: bool) -> Result<(), Falha> {
        if list == b"0" {
            for c in &mut self.t.cols {
                c.flags |= flag;
            }
            return Ok(());
        }
        let mut unnamed = false;
        for one in split_virgula(list) {
            if one == b"-" {
                unnamed = true;
                continue;
            }
            if one.contains(&b'-') {
                if let Some((low, up)) = parse_range(&one) {
                    if (up as i64) - (low as i64) > 100_000 {
                        return Err(Falha::C);
                    }
                    let mut l = low as i64;
                    while l <= up as i64 {
                        let cl = if l < 0 {
                            self.get_last_visible((-l - 1) as usize)
                        } else if l == 0 {
                            None
                        } else if ((l - 1) as usize) < self.ncols() {
                            Some((l - 1) as usize)
                        } else {
                            None
                        };
                        if let Some(k) = cl {
                            self.t.cols[k].flags |= flag;
                        }
                        l += 1;
                    }
                    continue;
                }
            }
            let k = self.string_to_column(&one, v241)?;
            self.t.cols[k].flags |= flag;
        }
        if unnamed {
            for c in &mut self.t.cols {
                if c.name.is_none() {
                    c.flags |= flag;
                }
            }
        }
        Ok(())
    }

    fn is_anc(&self, ln: usize, cand: usize) -> bool {
        // scols_line_is_ancestor(ln, cand): cand está acima de ln?
        let mut p = self.t.lines[ln].parent;
        let mut guard = 0usize;
        while let Some(x) = p {
            if x == cand {
                return true;
            }
            p = self.t.lines[x].parent;
            guard += 1;
            if guard > self.t.lines.len() {
                break;
            }
        }
        false
    }

    fn create_tree(&mut self, tree: &[u8], parent: &[u8], id: &[u8], v241: bool) -> Result<(), Falha> {
        let cl_tree = self.string_to_column(tree, v241)?;
        let cl_p = self.string_to_column(parent, v241)?;
        let cl_i = self.string_to_column(id, v241)?;
        self.t.cols[cl_tree].flags |= FL_TREE;
        let n = self.t.lines.len();
        // índice: valor da coluna pai -> linhas (na ordem)
        let mut idx: std::collections::HashMap<Vec<u8>, Vec<usize>> = std::collections::HashMap::new();
        for ln in 0..n {
            if let Some(p) = self.t.lines[ln].cells.get(cl_p).and_then(|c| c.as_ref()) {
                idx.entry(p.clone()).or_default().push(ln);
            }
        }
        for ln_i in 0..n {
            let id = match self.t.lines[ln_i].cells.get(cl_i).and_then(|c| c.clone()) {
                Some(x) => x,
                None => continue,
            };
            let filhos = match idx.get(&id) {
                Some(v) => v.clone(),
                None => continue,
            };
            for ln in filhos {
                if self.is_anc(ln, ln_i) {
                    continue;
                }
                if ln == ln_i || self.is_anc(ln_i, ln) {
                    // ciclo: o C entra em laço; deixa com ele
                    return Err(Falha::C);
                }
                self.t.add_child(ln_i, ln);
            }
        }
        Ok(())
    }

    fn reorder(&mut self, order: &[u8], v241: bool) -> Result<(), Falha> {
        let mut wanted: Vec<usize> = Vec::new();
        for one in split_virgula(order) {
            let k = self.string_to_column(&one, v241)?;
            wanted.push(self.ids[k]);
        }
        if wanted.len() > self.ncols() {
            return Err(Falha::C);
        }
        for (i, w) in wanted.iter().enumerate() {
            if wanted[..i].contains(w) {
                return Err(Falha::C);
            }
        }
        let mut last: Option<usize> = None;
        for &w in &wanted {
            let cl = self.ids.iter().position(|&x| x == w).unwrap();
            let pre = last.map(|l| self.ids.iter().position(|&x| x == l).unwrap());
            self.t.move_col(pre, cl);
            // mesma conta no vetor de identidades
            let skip = match pre {
                Some(p) => p + 1 == cl,
                None => cl == 0,
            };
            if !skip {
                let id = self.ids.remove(cl);
                let dest = match pre {
                    Some(p) => {
                        if p < cl {
                            p + 1
                        } else {
                            p
                        }
                    }
                    None => 0,
                };
                self.ids.insert(dest, id);
            }
            last = Some(w);
        }
        Ok(())
    }
}

fn run(mut argv: Vec<Vec<u8>>, entrada: &mut Option<Vec<u8>>) -> Result<i32, Desiste> {
    let prog = short_name(&argv[0]);
    let v241 = !scols::compat239();
    if std::env::vars_os().any(|(k, _)| k.to_string_lossy().starts_with("LIBSMARTCOLS_")) {
        return Err(Desiste::Antes);
    }
    let utf8 = locale_utf8();
    let lo = longopts(v241);
    let optstring: &[u8] = if v241 { b"C:c:dE:eH:hi:Jl:LN:n:mO:o:p:R:r:S:s:T:tVW:x" } else { b"C:c:dE:eH:hi:Jl:LN:n:mO:o:p:R:r:s:T:tVW:x" };
    let mut g = Getopt::new();
    g.opterr = false;
    let mut li = 0;
    let mut ctl = Ctl {
        modo: Modo::FillCols,
        termwidth: None,
        colnames: None,
        tab_name: None,
        tab_order: None,
        colright: None,
        coltrunc: None,
        colnoextrem: None,
        colhide: None,
        tree: None,
        tree_id: None,
        tree_parent: None,
        insep: vec![b'\t' as u32, b' ' as u32],
        outsep: b"  ".to_vec(),
        maxncols: 0,
        mincolsep: 0,
        greedy: true,
        json: false,
        hide_unnamed: false,
        maxout: false,
        keep_empty: false,
        noheadings: false,
        use_spaces: false,
        utf8,
        v241,
    };
    // grupos exclusivos: {C,N}, {J,x}, {t,x}
    const EXCL: [[i32; 2]; 3] = [[b'C' as i32, b'N' as i32], [b'J' as i32, b'x' as i32], [b't' as i32, b'x' as i32]];
    let mut excl_seen = [0i32; 3];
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
                    return Err(Desiste::Antes);
                }
            }
        }
        let arg = g.optarg.clone().unwrap_or_default();
        match c as u8 {
            b'c' => {
                if arg == b"unlimited" {
                    ctl.termwidth = Some(0);
                } else {
                    match u32_simples(&arg) {
                        Some(n) => ctl.termwidth = Some(n as usize),
                        None => return Err(Desiste::Antes),
                    }
                }
            }
            b'd' => ctl.noheadings = true,
            b'E' => ctl.colnoextrem = Some(arg),
            b'H' => {
                ctl.hide_unnamed = arg == b"-" || (arg.contains(&b',') && split_virgula(&arg).iter().any(|x| x == b"-"));
                ctl.colhide = Some(arg);
            }
            b'i' => ctl.tree_id = Some(arg),
            b'J' => {
                ctl.json = true;
                ctl.modo = Modo::Table;
            }
            b'L' => ctl.keep_empty = true,
            b'l' => match u32_simples(&arg) {
                Some(n) if n > 0 => ctl.maxncols = n as usize,
                _ => return Err(Desiste::Antes),
            },
            b'N' => ctl.colnames = Some(split_virgula(&arg)),
            b'n' => ctl.tab_name = Some(arg),
            b'm' => ctl.maxout = true,
            b'O' => ctl.tab_order = Some(arg),
            b'o' => {
                // o C guarda o ponteiro (string C): corta no NUL (não acontece em argv)
                ctl.outsep = arg;
            }
            b'p' => ctl.tree_parent = Some(arg),
            b'R' => ctl.colright = Some(arg),
            b'r' => ctl.tree = Some(arg),
            b'S' => {
                ctl.use_spaces = true;
                match u32_simples(&arg) {
                    Some(n) => ctl.mincolsep = n as usize,
                    None => return Err(Desiste::Antes),
                }
            }
            b's' => {
                match mbs_to_wcs(&arg, utf8) {
                    Some(w) => ctl.insep = w,
                    None => return Err(Desiste::Antes),
                }
                ctl.greedy = false;
            }
            b'T' => ctl.coltrunc = Some(arg),
            b't' => ctl.modo = Modo::Table,
            b'x' => ctl.modo = Modo::FillRows,
            // -C (propriedades de coluna), -W (quebra), -e (repetir cabeçalho), -h, -V e erros
            _ => return Err(Desiste::Antes),
        }
    }
    let args: Vec<Vec<u8>> = argv[g.optind..].to_vec();
    let termwidth = match ctl.termwidth {
        Some(w) => w,
        None => term_width(),
    };
    if ctl.tree.is_some() {
        ctl.modo = Modo::Table;
        if ctl.tree_parent.is_none() || ctl.tree_id.is_none() {
            return Err(Desiste::Antes);
        }
    }
    if ctl.modo != Modo::Table
        && (ctl.tab_order.is_some()
            || ctl.tab_name.is_some()
            || ctl.colhide.is_some()
            || ctl.coltrunc.is_some()
            || ctl.colnoextrem.is_some()
            || ctl.colright.is_some()
            || ctl.colnames.is_some())
    {
        return Err(Desiste::Antes);
    }
    if ctl.colnames.is_none() && ctl.json {
        return Err(Desiste::Antes);
    }

    // ---- leitura ----
    let mut err: Vec<u8> = Vec::new();
    let mut eval: u32 = 0;
    let mut ents: Vec<Vec<u8>> = Vec::new();
    let mut wids: Vec<usize> = Vec::new();
    let mut maxlength: usize = 0;
    let mut tab: Option<Tab> = None;
    let mut out = Out::new();

    let mut fontes: Vec<Option<Vec<u8>>> = Vec::new();
    if args.is_empty() {
        fontes.push(None);
    } else {
        for a in &args {
            fontes.push(Some(a.clone()));
        }
    }
    for f in fontes {
        let dados: Vec<u8> = match &f {
            None => {
                let mut v = Vec::new();
                let r = ler_tudo(0, &mut v);
                *entrada = Some(v.clone());
                if let Err(e) = r {
                    return Ok(morre(&mut out, &prog, &err, b"read failed", Some(e)));
                }
                v
            }
            Some(nome) => {
                use std::os::unix::ffi::OsStrExt;
                let c = std::ffi::CString::new(nome.clone()).unwrap_or_default();
                let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC) };
                if fd < 0 {
                    let e = crate::comum::errno();
                    let _ = std::ffi::OsStr::from_bytes(nome);
                    err.extend_from_slice(&prog);
                    err.extend_from_slice(b": ");
                    err.extend_from_slice(nome);
                    err.extend_from_slice(b": ");
                    err.extend_from_slice(strerror(e).as_bytes());
                    err.push(b'\n');
                    eval += 1;
                    continue;
                }
                let mut v = Vec::new();
                let r = ler_tudo(fd, &mut v);
                unsafe { libc::close(fd) };
                if let Err(e) = r {
                    // o getline pode ter lido linhas antes do erro; só o caso "nada lido"
                    // (diretório) é feito aqui
                    if !v.is_empty() {
                        return Err(Desiste::Depois);
                    }
                    return Ok(morre(&mut out, &prog, &err, b"read failed", Some(e)));
                }
                v
            }
        };
        // linhas como o getline
        let mut ini = 0;
        let n = dados.len();
        while ini < n {
            let fimln = match memchr(b'\n', &dados[ini..]) {
                Some(k) => ini + k,
                None => n,
            };
            let mut linha = &dados[ini..fimln];
            ini = fimln + 1;
            if let Some(z) = memchr(0, linha) {
                linha = &linha[..z];
            }
            let vazia = linha.iter().all(|&c| matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r'));
            if vazia {
                if ctl.keep_empty {
                    if ctl.modo == Modo::Table {
                        let t = tab.get_or_insert_with(|| init_table(&ctl, termwidth));
                        t.t.add_line(None);
                    } else {
                        ents.push(Vec::new());
                        wids.push(0);
                    }
                }
                continue;
            }
            let enc;
            let s: &[u8] = if valido(linha, utf8) {
                linha
            } else {
                enc = invalid_encode(linha, utf8);
                &enc
            };
            match ctl.modo {
                Modo::Table => {
                    let t = tab.get_or_insert_with(|| init_table(&ctl, termwidth));
                    if let Err(m) = add_line_to_table(&ctl, t, s) {
                        return Ok(morre(&mut out, &prog, &err, &m, None));
                    }
                }
                _ => {
                    let w = largura(s, &ctl);
                    if maxlength < w {
                        maxlength = w;
                    }
                    ents.push(s.to_vec());
                    wids.push(w);
                }
            }
        }
    }

    let mut modo = ctl.modo;
    if modo != Modo::Table {
        if ents.is_empty() {
            crate::comum::eprint_bytes(&err);
            fim(&mut out, &prog, (eval & 0xff) as i32, 1);
        }
        if maxlength >= termwidth {
            modo = Modo::Simple;
        }
    }
    let mut buf: Vec<u8> = Vec::new();
    match modo {
        Modo::Table => {
            if let Some(mut t) = tab {
                if !t.t.lines.is_empty() {
                    match modify_table(&ctl, &mut t, termwidth) {
                        Ok(()) => {}
                        Err(Falha::C) => return Err(Desiste::Depois),
                        Err(Falha::Erro(m)) => return Ok(morre(&mut out, &prog, &err, &m, None)),
                    }
                    if t.t.cols.is_empty() {
                        // scols_print_table: -EINVAL sem colunas
                        eval = 1;
                    } else {
                        t.t.print(&mut buf)?;
                        eval = 0;
                    }
                }
            }
        }
        Modo::FillCols | Modo::FillRows => {
            let ml0 = maxlength;
            let ml = if ctl.use_spaces { ml0 + ctl.mincolsep } else { (ml0 + TABCHAR_CELLS) & !(TABCHAR_CELLS - 1) };
            if ml == 0 {
                // o C divide por zero
                return Err(Desiste::Depois);
            }
            if modo == Modo::FillCols {
                fillcols(&ctl, &ents, &wids, ml, termwidth, &mut buf);
            } else {
                fillrows(&ctl, &ents, &wids, ml, termwidth, &mut buf);
            }
        }
        Modo::Simple => {
            for e in &ents {
                buf.extend_from_slice(e);
                buf.push(b'\n');
            }
        }
    }
    crate::comum::eprint_bytes(&err);
    out.put(&buf);
    fim(&mut out, &prog, if eval == 0 { 0 } else { 1 }, 1);
}

fn memchr(c: u8, s: &[u8]) -> Option<usize> {
    s.iter().position(|&x| x == c)
}

fn ler_tudo(fd: i32, v: &mut Vec<u8>) -> Result<(), i32> {
    let mut tmp = vec![0u8; 65536];
    loop {
        let r = unsafe { libc::read(fd, tmp.as_mut_ptr() as *mut libc::c_void, tmp.len()) };
        if r < 0 {
            let e = crate::comum::errno();
            if e == libc::EINTR {
                continue;
            }
            return Err(e);
        }
        if r == 0 {
            return Ok(());
        }
        v.extend_from_slice(&tmp[..r as usize]);
    }
}

/// errx/err no meio: imprime os avisos guardados e a mensagem, sai com 1
fn morre(out: &mut Out, prog: &[u8], err: &[u8], msg: &[u8], e: Option<i32>) -> i32 {
    let mut m = err.to_vec();
    m.extend_from_slice(prog);
    m.extend_from_slice(b": ");
    m.extend_from_slice(msg);
    if let Some(e) = e {
        m.extend_from_slice(b": ");
        m.extend_from_slice(strerror(e).as_bytes());
    }
    m.push(b'\n');
    crate::comum::eprint_bytes(&m);
    fim(out, prog, 1, 1);
}

fn init_table(ctl: &Ctl, termwidth: usize) -> Tab {
    let mut t = scols::Table::new();
    t.colsep = ctl.outsep.clone();
    if ctl.json {
        t.fmt = Fmt::Json;
        t.name = Some(ctl.tab_name.clone().unwrap_or_else(|| b"table".to_vec()));
    } else {
        t.noencoding = true;
    }
    t.maxout = ctl.maxout;
    let mut ids = Vec::new();
    if let Some(names) = &ctl.colnames {
        for n in names {
            ids.push(t.add_col(Col::new(Some(n), 0.0, 0)));
        }
        t.noheadings = ctl.noheadings;
    } else {
        t.noheadings = true;
    }
    // SCOLS_TERMFORCE_ALWAYS com a largura dada; sem largura (ilimitado) só se for terminal
    t.termwidth = if termwidth > 0 {
        Some(termwidth)
    } else if unsafe { libc::isatty(1) } == 1 {
        Some(term_width())
    } else {
        None
    };
    Tab { t, ids }
}

/// add_line_to_table: Err = mensagem do errx
fn add_line_to_table(ctl: &Ctl, tab: &mut Tab, s: &[u8]) -> Result<(), Vec<u8>> {
    // pedaços como (início, fim) em bytes
    let ascii_sep = ctl.insep.iter().all(|&c| c < 0x80);
    let is_sep_b = |c: u8| ctl.insep.contains(&(c as u32));
    let mut toks: Vec<(usize, usize)> = Vec::new();
    // posições de cada caractere (início em bytes) e se é separador
    let mut chars: Vec<(usize, bool)> = Vec::new();
    if ascii_sep {
        for (i, &c) in s.iter().enumerate() {
            chars.push((i, c < 0x80 && is_sep_b(c)));
        }
        // bytes de continuação não são caracteres, mas também não são separadores: tanto faz
    } else {
        let mut i = 0;
        while i < s.len() {
            let (c, n) = match decode(&s[i..], ctl.utf8) {
                Dec::Ok(c, n) => (c, n),
                _ => (s[i] as u32, 1),
            };
            chars.push((i, ctl.insep.contains(&c)));
            i += n;
        }
    }
    let len = s.len();
    let maxn = ctl.maxncols;
    if ctl.greedy {
        // wcstok
        let mut k = 0;
        let nc = chars.len();
        loop {
            while k < nc && chars[k].1 {
                k += 1;
            }
            if k >= nc {
                break;
            }
            let ini = chars[k].0;
            if maxn > 0 && toks.len() + 1 == maxn {
                toks.push((ini, len));
                break;
            }
            while k < nc && !chars[k].1 {
                k += 1;
            }
            let fimt = if k < nc { chars[k].0 } else { len };
            toks.push((ini, fimt));
            if k < nc {
                k += 1; // o wcstok põe o '\0' no separador e segue depois dele
            }
            if maxn > 0 && toks.len() == maxn {
                break;
            }
        }
    } else {
        // local_wcstok sem gula: cada separador corta
        let mut k = 0;
        let nc = chars.len();
        let mut ini = 0usize;
        loop {
            if maxn > 0 && toks.len() + 1 == maxn {
                toks.push((ini, len));
                break;
            }
            while k < nc && !chars[k].1 {
                k += 1;
            }
            if k >= nc {
                toks.push((ini, len));
                break;
            }
            toks.push((ini, chars[k].0));
            k += 1;
            ini = if k < nc { chars[k].0 } else { len };
            if maxn > 0 && toks.len() == maxn {
                break;
            }
        }
    }
    let mut ln: Option<usize> = None;
    for (n, &(a, b)) in toks.iter().enumerate() {
        if tab.ncols() < n + 1 {
            if tab.t.fmt == Fmt::Json && !ctl.hide_unnamed {
                return Err(format!("line {}: for JSON the name of the column {} is required", tab.t.lines.len() + 1, n + 1).into_bytes());
            }
            let id = tab.t.add_col(Col::new(None, 0.0, if ctl.hide_unnamed { FL_HIDDEN } else { 0 }));
            tab.ids.push(id);
        }
        let l = match ln {
            Some(l) => l,
            None => {
                let l = tab.t.add_line(None);
                ln = Some(l);
                l
            }
        };
        tab.t.set(l, n, Some(s[a..b].to_vec()));
    }
    Ok(())
}

fn modify_table(ctl: &Ctl, t: &mut Tab, _termwidth: usize) -> Result<(), Falha> {
    let v = ctl.v241;
    if let Some(l) = &ctl.colhide {
        t.apply_flag(l, FL_HIDDEN, v)?;
    }
    if let Some(l) = &ctl.colright {
        t.apply_flag(l, FL_RIGHT, v)?;
    }
    if let Some(l) = &ctl.coltrunc {
        t.apply_flag(l, FL_TRUNC, v)?;
    }
    if let Some(l) = &ctl.colnoextrem {
        t.apply_flag(l, FL_NOEXTREMES, v)?;
    }
    if ctl.colnoextrem.is_none() {
        if let Some(k) = t.get_last_visible(0) {
            t.t.cols[k].flags |= FL_NOEXTREMES;
        }
    }
    if let Some(tr) = &ctl.tree {
        t.create_tree(tr, ctl.tree_parent.as_deref().unwrap(), ctl.tree_id.as_deref().unwrap(), v)?;
    }
    if let Some(o) = &ctl.tab_order {
        t.reorder(o, v)?;
    }
    Ok(())
}

fn pad(ctl: &Ctl, chcnt: &mut usize, endcol: usize, buf: &mut Vec<u8>) {
    if ctl.use_spaces {
        while *chcnt < endcol {
            buf.push(b' ');
            *chcnt += 1;
        }
    } else {
        loop {
            let cnt = (*chcnt + TABCHAR_CELLS) & !(TABCHAR_CELLS - 1);
            if cnt > endcol {
                break;
            }
            buf.push(b'\t');
            *chcnt = cnt;
        }
    }
}

fn fillrows(ctl: &Ctl, ents: &[Vec<u8>], wids: &[usize], ml: usize, termwidth: usize, buf: &mut Vec<u8>) {
    let mut numcols = termwidth / ml;
    let remains = termwidth % ml;
    if ctl.use_spaces && remains + ctl.mincolsep >= ml {
        numcols += 1;
    }
    let mut endcol = ml;
    let mut chcnt: usize = 0;
    let mut col: usize = 0;
    let mut left = ents.len();
    let mut i = 0;
    loop {
        buf.extend_from_slice(&ents[i]);
        chcnt = chcnt.wrapping_add(wids[i]);
        i += 1;
        left -= 1;
        if left == 0 {
            break;
        }
        col += 1;
        if col == numcols {
            chcnt = 0;
            col = 0;
            endcol = ml;
            buf.push(b'\n');
        } else {
            pad(ctl, &mut chcnt, endcol, buf);
            endcol += ml;
        }
    }
    if chcnt != 0 {
        buf.push(b'\n');
    }
}

fn fillcols(ctl: &Ctl, ents: &[Vec<u8>], wids: &[usize], ml: usize, termwidth: usize, buf: &mut Vec<u8>) {
    let mut numcols = termwidth / ml;
    let remains = termwidth % ml;
    if numcols == 0 {
        numcols = 1;
    }
    if ctl.use_spaces && remains + ctl.mincolsep >= ml {
        numcols += 1;
    }
    let nents = ents.len();
    let mut numrows = nents / numcols;
    if nents % numcols != 0 {
        numrows += 1;
    }
    for row in 0..numrows {
        let mut endcol = ml;
        let mut base = row;
        let mut chcnt: usize = 0;
        for _col in 0..numcols {
            buf.extend_from_slice(&ents[base]);
            chcnt = chcnt.wrapping_add(wids[base]);
            base += numrows;
            if base >= nents {
                break;
            }
            pad(ctl, &mut chcnt, endcol, buf);
            endcol += ml;
        }
        buf.push(b'\n');
    }
}
