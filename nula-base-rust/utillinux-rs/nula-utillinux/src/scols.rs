//! Um pedaço da libsmartcols (util-linux, licença LGPL-2.1-or-later) em Rust: o bastante pra
//! imprimir as tabelas do findmnt, do lsblk, do lsns, do lslocks e do `column -t`.
//!
//! Faz: saída normal (fora de terminal, ou "terminal" sem precisar encolher colunas), árvore,
//! -r (raw), -P (pares NOME="valor"), -J (JSON), nomes de shell (-y), alinhamento à direita,
//! colunas escondidas, separador de coluna próprio.
//! Não faz (quem chama passa pro C): encolher colunas pra caber no terminal, quebra de linha
//! (wrap), grupos, título, repetir cabeçalho, cores.
//!
//! Diferença entre versões: no 2.41 a largura do cabeçalho não conta quando ele não é impresso
//! (-n/--noheadings); no 2.39 conta. O padrão é o 2.41 (o do Void). Com NULA_UL_COMPAT=2.39 no
//! ambiente, faz como o 2.39 (só pra comparar com o C daqui nos testes).

use crate::largura::{iswprint, wcwidth};
use crate::wide::{decode, Dec};

pub const FL_TRUNC: u32 = 1 << 0;
pub const FL_TREE: u32 = 1 << 1;
pub const FL_RIGHT: u32 = 1 << 2;
pub const FL_STRICTWIDTH: u32 = 1 << 3;
pub const FL_NOEXTREMES: u32 = 1 << 4;
pub const FL_HIDDEN: u32 = 1 << 5;
pub const FL_WRAP: u32 = 1 << 6;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Json {
    Str,
    Num,
    Bool,
    BoolOpt,
    ArrStr,
    ArrNum,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Fmt {
    Human,
    Raw,
    Export,
    Json,
}

pub struct Col {
    pub name: Option<Vec<u8>>,
    pub whint: f64,
    pub flags: u32,
    pub json: Json,
    pub safechars: Option<Vec<u8>>,
    // calculado
    width: usize,
    wmin: usize,
    wmax: usize,
    avg: f64,
    dev: f64,
}

impl Col {
    pub fn new(name: Option<&[u8]>, whint: f64, flags: u32) -> Col {
        Col { name: name.map(|n| n.to_vec()), whint, flags, json: Json::Str, safechars: None, width: 0, wmin: 0, wmax: 0, avg: 0.0, dev: 0.0 }
    }
    fn hidden(&self) -> bool {
        self.flags & FL_HIDDEN != 0
    }
    fn is_tree(&self) -> bool {
        self.flags & FL_TREE != 0
    }
}

pub struct Line {
    pub cells: Vec<Option<Vec<u8>>>,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
}

/// Motivo pra desistir e deixar o C imprimir.
#[derive(Debug)]
pub struct PrecisaC;

pub struct Table {
    pub cols: Vec<Col>,
    pub lines: Vec<Line>,
    pub fmt: Fmt,
    pub ascii: bool,
    pub noheadings: bool,
    pub shellvar: bool,
    pub noencoding: bool,
    pub maxout: bool,
    pub name: Option<Vec<u8>>,
    pub colsep: Vec<u8>,
    pub linesep: Vec<u8>,
    /// Some(largura) = modo terminal (column -t sempre usa; findmnt/lsblk só se stdout for tty)
    pub termwidth: Option<usize>,
    pub utf8: bool,
    pub compat239: bool,
    // árvore
    last_root: Option<usize>,
}

fn utf8_locale() -> bool {
    crate::wide::locale_utf8()
}

pub fn compat239() -> bool {
    // NULA_UL_SCOLS=2.39: só a libsmartcols como a 2.39 (pra testar um C 2.41 ligado na libsmartcols 2.39)
    std::env::var("NULA_UL_COMPAT").map(|v| v == "2.39").unwrap_or(false)
        || std::env::var("NULA_UL_SCOLS").map(|v| v == "2.39").unwrap_or(false)
}

#[inline]
fn is_cntrl(c: u8) -> bool {
    c < 0x20 || c == 0x7f
}
#[inline]
fn is_print_ascii(c: u8) -> bool {
    (0x20..0x7f).contains(&c)
}

/// mbs_safe_encode_to_buffer + largura (mbs_safe_width), como no lib/mbsalign.c.
pub fn safe_encode(s: &[u8], safechars: Option<&[u8]>, utf8: bool, out: &mut Vec<u8>) -> usize {
    let mut w = 0usize;
    let mut i = 0;
    const HX: &[u8; 16] = b"0123456789abcdef";
    let hex = |out: &mut Vec<u8>, c: u8| {
        out.extend_from_slice(&[b'\\', b'x', HX[(c >> 4) as usize], HX[(c & 15) as usize]]);
    };
    while i < s.len() {
        let c = s[i];
        if c == 0 {
            break;
        }
        if let Some(sc) = safechars {
            if sc.contains(&c) {
                out.push(c);
                i += 1;
                continue;
            }
        }
        if (c == b'\\' && s.get(i + 1) == Some(&b'x')) || is_cntrl(c) {
            hex(out, c);
            w += 4;
            i += 1;
            continue;
        }
        match decode(&s[i..], utf8) {
            Dec::Ok(wc, len) => {
                if !iswprint(wc) || (!utf8 && wc >= 0x80) {
                    for k in 0..len {
                        hex(out, s[i + k]);
                        w += 4;
                    }
                } else {
                    out.extend_from_slice(&s[i..i + len]);
                    let x = wcwidth(wc);
                    if x > 0 {
                        w += x as usize;
                    } else if x < 0 {
                        // wcwidth -1 somado num size_t: o C dá a volta; não acontece com iswprint
                        w = w.wrapping_add(x as usize);
                    }
                }
                i += len;
            }
            _ => {
                // byte inválido: isprint() do byte (falso pra >= 0x80 nos locales C e C.UTF-8)
                if is_print_ascii(c) {
                    out.push(c);
                    w += 1;
                } else {
                    hex(out, c);
                    w += 4;
                }
                i += 1;
            }
        }
    }
    w
}

/// mbs_width (sem codificar): pula controles e "\e[...m", soma wcwidth dos imprimíveis.
pub fn mbs_width(s: &[u8], utf8: bool) -> usize {
    let mut w = 0usize;
    let mut i = 0;
    let n = s.iter().position(|&c| c == 0).unwrap_or(s.len());
    if n == 0 {
        return 0;
    }
    let last = n - 1;
    while i < n {
        let c = s[i];
        if is_cntrl(c) {
            i += 1;
            if i < n && s[i] == b'[' {
                let mut e = i;
                while e < n && e < last && s[e] != b'm' {
                    e += 1;
                }
                if e < n && s[e] == b'm' {
                    i = e + 1;
                }
            }
            continue;
        }
        match decode(&s[i..n], utf8) {
            Dec::Ok(wc, len) => {
                if iswprint(wc) && (utf8 || wc < 0x80) {
                    let x = wcwidth(wc);
                    if x > 0 {
                        w += x as usize;
                    }
                }
                i += len;
            }
            _ => i += 1,
        }
    }
    w
}

fn fputs_nonblank(s: &[u8], out: &mut Vec<u8>) {
    const HX: &[u8; 16] = b"0123456789abcdef";
    for &c in s {
        if c == 0 {
            break;
        }
        if c == b' ' || c == b'\t' || c == b'\\' || !is_print_ascii(c) {
            out.extend_from_slice(&[b'\\', b'x', HX[(c >> 4) as usize], HX[(c & 15) as usize]]);
        } else {
            out.push(c);
        }
    }
}

fn fputs_quoted(s: &[u8], out: &mut Vec<u8>) {
    const HX: &[u8; 16] = b"0123456789abcdef";
    out.push(b'"');
    for &c in s {
        if c == 0 {
            break;
        }
        if c == b'"' || c == b'\\' || c == b'`' || c == b'$' || !is_print_ascii(c) {
            out.extend_from_slice(&[b'\\', b'x', HX[(c >> 4) as usize], HX[(c & 15) as usize]]);
        } else {
            out.push(c);
        }
    }
    out.push(b'"');
}

/// fputs_quoted_case_json (dir: 0 = igual, -1 = minúsculas)
fn json_quoted(s: &[u8], lower: bool, out: &mut Vec<u8>) {
    out.push(b'"');
    for &c in s {
        if c == 0 {
            break;
        }
        if c == b'"' || c == b'\\' {
            out.push(b'\\');
            out.push(c);
            continue;
        }
        if c >= 0x20 {
            // tolower() de byte >= 0x80 no locale C/C.UTF-8 não muda nada
            out.push(if lower && c.is_ascii_uppercase() { c.to_ascii_lowercase() } else { c });
            continue;
        }
        match c {
            8 => out.extend_from_slice(b"\\b"),
            b'\t' => out.extend_from_slice(b"\\t"),
            b'\n' => out.extend_from_slice(b"\\n"),
            12 => out.extend_from_slice(b"\\f"),
            b'\r' => out.extend_from_slice(b"\\r"),
            _ => out.extend_from_slice(format!("\\u00{:02x}", c).as_bytes()),
        }
    }
    out.push(b'"');
}

/// escritor de JSON do lib/jsonwrt.c
struct JsonW {
    indent: usize,
    after_close: bool,
}

const J_OBJ: u8 = 0;
const J_ARR: u8 = 1;
const J_VAL: u8 = 2;

impl JsonW {
    fn ind(&self, out: &mut Vec<u8>) {
        for _ in 0..self.indent {
            out.extend_from_slice(b"   ");
        }
    }
    fn open(&mut self, name: Option<&[u8]>, t: u8, out: &mut Vec<u8>) {
        match name {
            Some(n) => {
                if self.after_close {
                    out.extend_from_slice(b",\n");
                }
                self.ind(out);
                json_quoted(n, true, out);
            }
            None => {
                if self.after_close {
                    out.push(b',');
                } else {
                    self.ind(out);
                }
            }
        }
        match t {
            J_OBJ => {
                out.extend_from_slice(if name.is_some() { b": {\n" } else { b"{\n" });
                self.indent += 1;
            }
            J_ARR => {
                out.extend_from_slice(if name.is_some() { b": [\n" } else { b"[\n" });
                self.indent += 1;
            }
            _ => out.extend_from_slice(if name.is_some() { b": " } else { b" " }),
        }
        self.after_close = false;
    }
    fn close(&mut self, t: u8, out: &mut Vec<u8>) {
        if self.indent == 1 {
            out.extend_from_slice(b"\n}\n");
            self.indent -= 1;
            self.after_close = true;
            return;
        }
        match t {
            J_OBJ => {
                self.indent -= 1;
                out.push(b'\n');
                self.ind(out);
                out.push(b'}');
            }
            J_ARR => {
                self.indent -= 1;
                out.push(b'\n');
                self.ind(out);
                out.push(b']');
            }
            _ => {}
        }
        self.after_close = true;
    }
    fn value_s(&mut self, name: Option<&[u8]>, data: &[u8], out: &mut Vec<u8>) {
        self.open(name, J_VAL, out);
        if !data.is_empty() {
            json_quoted(data, false, out);
        } else {
            out.extend_from_slice(b"null");
        }
        self.close(J_VAL, out);
    }
    fn value_raw(&mut self, name: Option<&[u8]>, data: &[u8], out: &mut Vec<u8>) {
        self.open(name, J_VAL, out);
        if !data.is_empty() {
            out.extend_from_slice(data);
        } else {
            out.extend_from_slice(b"null");
        }
        self.close(J_VAL, out);
    }
}

pub fn shellvar_name(name: &[u8]) -> Option<Vec<u8>> {
    if name.is_empty() {
        return None;
    }
    let mut p = Vec::with_capacity(name.len() + 4);
    if !name[0].is_ascii_alphabetic() {
        p.push(b'_');
    }
    for &c in name {
        p.push(if c.is_ascii_alphanumeric() { c } else { b'_' });
    }
    if *name.last().unwrap() == b'%' {
        p.extend_from_slice(b"PCT");
    }
    Some(p)
}

impl Table {
    pub fn new() -> Table {
        Table {
            cols: Vec::new(),
            lines: Vec::new(),
            fmt: Fmt::Human,
            ascii: false,
            noheadings: false,
            shellvar: false,
            noencoding: false,
            maxout: false,
            name: None,
            colsep: b" ".to_vec(),
            linesep: b"\n".to_vec(),
            termwidth: None,
            utf8: utf8_locale(),
            compat239: compat239(),
            last_root: None,
        }
    }

    pub fn add_col(&mut self, c: Col) -> usize {
        self.cols.push(c);
        for l in &mut self.lines {
            l.cells.push(None);
        }
        self.cols.len() - 1
    }

    pub fn add_line(&mut self, parent: Option<usize>) -> usize {
        let k = self.lines.len();
        self.lines.push(Line { cells: vec![None; self.cols.len()], parent, children: Vec::new() });
        if let Some(p) = parent {
            self.lines[p].children.push(k);
        }
        k
    }

    pub fn set(&mut self, line: usize, col: usize, data: Option<Vec<u8>>) {
        self.lines[line].cells[col] = data;
    }

    /// scols_line_add_child: move a linha pra baixo de `parent` (no fim da lista de filhos)
    pub fn add_child(&mut self, parent: usize, child: usize) {
        if let Some(old) = self.lines[child].parent {
            self.lines[old].children.retain(|&x| x != child);
        }
        self.lines[parent].children.push(child);
        self.lines[child].parent = Some(parent);
    }

    pub fn is_ancestor(&self, ln: usize, mut parent: Option<usize>) -> bool {
        while let Some(p) = parent {
            if p == ln {
                return true;
            }
            parent = self.lines[p].parent;
        }
        false
    }

    /// scols_table_move_column(pre, cl): põe a coluna `cl` logo depois de `pre` (None = no começo)
    pub fn move_col(&mut self, pre: Option<usize>, cl: usize) {
        if let Some(p) = pre {
            if p + 1 == cl {
                return;
            }
        } else if cl == 0 {
            return;
        }
        let c = self.cols.remove(cl);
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
        self.cols.insert(dest, c);
        for l in &mut self.lines {
            let v = l.cells.remove(cl);
            l.cells.insert(dest, v);
        }
    }

    fn is_tree(&self) -> bool {
        self.cols.iter().any(|c| c.is_tree())
    }

    fn is_last_col(&self, k: usize) -> bool {
        // última, ou todas as seguintes escondidas
        self.cols[k + 1..].iter().all(|c| c.hidden())
    }

    fn sym_branch(&self) -> &'static [u8] {
        if !self.ascii && self.utf8 {
            "\u{251c}\u{2500}".as_bytes()
        } else {
            b"|-"
        }
    }
    fn sym_vert(&self) -> &'static [u8] {
        if !self.ascii && self.utf8 {
            "\u{2502} ".as_bytes()
        } else {
            b"| "
        }
    }
    fn sym_right(&self) -> &'static [u8] {
        if !self.ascii && self.utf8 {
            "\u{2514}\u{2500}".as_bytes()
        } else {
            b"`-"
        }
    }

    fn is_last_child(&self, ln: usize) -> bool {
        match self.lines[ln].parent {
            Some(p) => self.lines[p].children.last() == Some(&ln),
            None => false,
        }
    }

    fn tree_art(&self, ln: usize, buf: &mut Vec<u8>) {
        if let Some(p) = self.lines[ln].parent {
            self.tree_art(p, buf);
            if self.is_last_child(ln) {
                buf.extend_from_slice(b"  ");
            } else {
                buf.extend_from_slice(self.sym_vert());
            }
        }
    }

    /// __cell_to_buffer
    fn cell_buf(&self, ln: usize, ci: usize, buf: &mut Vec<u8>) {
        buf.clear();
        let data = self.lines[ln].cells[ci].as_deref();
        if !self.cols[ci].is_tree() {
            if let Some(d) = data {
                buf.extend_from_slice(d);
            }
            return;
        }
        if let Some(p) = self.lines[ln].parent {
            if self.fmt != Fmt::Json {
                self.tree_art(p, buf);
                if self.is_last_child(ln) {
                    buf.extend_from_slice(self.sym_right());
                } else {
                    buf.extend_from_slice(self.sym_branch());
                }
            }
        }
        if let Some(d) = data {
            buf.extend_from_slice(d);
        }
    }

    fn width_of(&self, ci: usize, data: &[u8]) -> usize {
        if self.noencoding {
            mbs_width(data, self.utf8)
        } else {
            let mut tmp = Vec::new();
            safe_encode(data, None, self.utf8, &mut tmp)
        }
    }

    /// ordem da árvore (scols_walk_tree sem grupos)
    fn walk_order(&self) -> Vec<usize> {
        let mut v = Vec::with_capacity(self.lines.len());
        fn rec(t: &Table, ln: usize, v: &mut Vec<usize>) {
            v.push(ln);
            for &c in &t.lines[ln].children {
                rec(t, c, v);
            }
        }
        for k in 0..self.lines.len() {
            if self.lines[k].parent.is_none() {
                rec(self, k, &mut v);
            }
        }
        v
    }

    /// count_column_width + __scols_calculate. Err = precisa do C (encolher pro terminal).
    fn calculate(&mut self) -> Result<(), PrecisaC> {
        let colsepsz = if self.noencoding { mbs_width(&self.colsep, self.utf8) } else {
            let mut t = Vec::new();
            safe_encode(&self.colsep, None, self.utf8, &mut t)
        };
        let is_term = self.termwidth.is_some();
        let termwidth = self.termwidth.unwrap_or(0);
        let order: Vec<usize> = if self.is_tree() { self.walk_order() } else { (0..self.lines.len()).collect() };
        let mut width = 0usize;
        let mut width_min = 0usize;
        let mut buf = Vec::new();
        let ncols = self.cols.len();
        let mut cellw: Vec<Vec<usize>> = vec![Vec::new(); ncols];
        for ci in 0..ncols {
            if self.cols[ci].hidden() {
                continue;
            }
            let mut wmin = 0usize;
            if self.cols[ci].whint < 1.0 && self.maxout && is_term {
                wmin = (self.cols[ci].whint * termwidth as f64) as usize;
                if wmin > 0 && !self.is_last_col(ci) {
                    wmin -= 1;
                }
            }
            let mut no_header = false;
            let count_header = self.compat239 || !self.noheadings;
            match (&self.cols[ci].name, count_header) {
                (Some(n), true) => {
                    let n = n.clone();
                    let l = self.width_of(ci, &n);
                    wmin = wmin.max(l);
                }
                _ => no_header = true,
            }
            if wmin == 0 {
                wmin = 1;
            }
            let mut wmax = 0usize;
            let mut ws = Vec::with_capacity(order.len());
            for &ln in &order {
                self.cell_buf(ln, ci, &mut buf);
                let l = self.width_of(ci, &buf);
                ws.push(l);
                wmax = wmax.max(l);
            }
            cellw[ci] = ws;
            let c = &mut self.cols[ci];
            c.wmin = wmin;
            c.wmax = wmax;
            c.width = wmax;
            if c.width < wmin && c.flags & FL_STRICTWIDTH == 0 {
                c.width = wmin;
            } else if c.whint >= 1.0 && c.width < c.whint as usize && wmin < c.whint as usize {
                c.width = c.whint as usize;
            }
            if wmax == 0 && no_header && c.wmin == 1 && c.width <= 1 {
                c.width = 0;
                c.wmin = 0;
            }
            let last = self.is_last_col(ci);
            width += self.cols[ci].width + if last { 0 } else { colsepsz };
            width_min += self.cols[ci].wmin + if last { 0 } else { colsepsz };
        }
        if !is_term {
            return Ok(());
        }
        if width > termwidth && self.is_tree() {
            // encolher árvore: o C faz
            return Err(PrecisaC);
        }
        // "be paranoid": com maxout, tira 1 do mínimo de cada coluna (uma volta só)
        if width_min > termwidth && self.maxout {
            for ci in 0..ncols {
                if width_min <= termwidth {
                    break;
                }
                if self.cols[ci].hidden() {
                    continue;
                }
                width_min = width_min.wrapping_sub(1);
                self.cols[ci].wmin = self.cols[ci].wmin.wrapping_sub(1);
            }
        }
        // estatística (só pra saber quem é "extremo"; no alargamento só a ordem importa)
        let mut ignore_extremes = 0;
        for ci in 0..ncols {
            let ws = &cellw[ci];
            let n = ws.len();
            let c = &mut self.cols[ci];
            if n > 0 {
                let sum: usize = ws.iter().sum();
                c.avg = if self.compat239 { (sum / n) as f64 } else { sum as f64 / n as f64 };
            }
            if n > 1 {
                let mut sq = 0f64;
                for &w in ws {
                    let d = w as f64 - c.avg;
                    sq += d * d;
                }
                let var = sq / (n - 1) as f64;
                c.dev = sqrtroot(var);
            }
            if c.flags & FL_NOEXTREMES != 0 {
                ignore_extremes += 1;
            }
        }
        let last_cl = ncols - 1;
        // ordem em que o C percorre as colunas: natural, ou por desvio depois de ordenar
        let mut idx: Vec<usize> = (0..ncols).collect();
        let mut sorted = false;
        // encolher
        let mut stage = 0i32;
        while width > termwidth {
            let org = width;
            if !sorted {
                self.sort_dev(&mut idx);
                sorted = true;
            }
            let mut rc = 0;
            for (n, &ci) in idx.clone().iter().rev().enumerate() {
                if !(width > termwidth && rc == 0) {
                    break;
                }
                rc = self.reduce_column(ci, &mut width, termwidth, stage, n);
            }
            if rc != 0 {
                break;
            }
            if org == width {
                stage += 1;
                if stage > 7 {
                    // 2.39: laço sem fim no C
                    return Err(PrecisaC);
                }
            }
        }
        if self.cols.iter().any(|c| c.width > (1usize << 40)) {
            return Err(PrecisaC);
        }
        if width < termwidth {
            if ignore_extremes > 0 {
                // ordem por desvio (list_sort estável), percorrida de trás pra frente
                if !sorted {
                    self.sort_dev(&mut idx);
                }
                for &ci in idx.iter().rev() {
                    let c = &mut self.cols[ci];
                    if c.flags & FL_NOEXTREMES == 0 || c.hidden() {
                        continue;
                    }
                    if c.wmin == 0 && c.width == 0 {
                        continue;
                    }
                    if !self.compat239 && c.width >= c.wmax {
                        continue;
                    }
                    let mut add = termwidth - width;
                    if add > 0 && c.wmax > 0 && c.width + add > c.wmax {
                        add = c.wmax.wrapping_sub(c.width);
                    }
                    if add == 0 || add > termwidth {
                        // add "negativo" (largura já maior que o máximo) daria a volta no C:
                        // não acontece sem encolher, mas por garantia o C decide
                        if add > termwidth {
                            return Err(PrecisaC);
                        }
                        continue;
                    }
                    c.width += add;
                    width += add;
                    if width == termwidth {
                        break;
                    }
                }
            }
            if width < termwidth && self.maxout {
                while width < termwidth {
                    for &ci in idx.iter().rev() {
                        if self.cols[ci].hidden() {
                            continue;
                        }
                        self.cols[ci].width += 1;
                        width += 1;
                        if width == termwidth {
                            break;
                        }
                    }
                }
            } else if width < termwidth && self.cols[last_cl].flags & FL_RIGHT == 0 {
                self.cols[last_cl].width += termwidth - width;
            }
        }
        Ok(())
    }

    fn sort_dev(&self, idx: &mut [usize]) {
        idx.sort_by(|&a, &b| {
            let xa = self.cols[a].avg + 3.0 * self.cols[a].dev;
            let xb = self.cols[b].avg + 3.0 * self.cols[b].dev;
            xa.partial_cmp(&xb).unwrap_or(std::cmp::Ordering::Equal)
        });
    }

    fn reduce_to_68(&mut self, ci: usize, wanted: usize) {
        let v241 = !self.compat239;
        let c = &mut self.cols[ci];
        if c.dev < 1.0 {
            return;
        }
        let mut new = (c.avg + c.dev) as usize;
        if new < c.wmin {
            new = c.wmin;
        } else if v241 && new > c.wmax {
            new = c.wmax;
        }
        if v241 && new >= c.width {
            return;
        }
        if c.width.wrapping_sub(new) > wanted {
            c.width = c.width.wrapping_sub(wanted);
        } else {
            c.width = new;
        }
    }

    /// reduce_column do calculate.c: 0 = segue, 1/-1 = para
    fn reduce_column(&mut self, ci: usize, width: &mut usize, termwidth: usize, stage: i32, nth: usize) -> i32 {
        let v241 = !self.compat239;
        if v241 && stage > 6 {
            return -1;
        }
        if termwidth >= *width {
            return 1;
        }
        {
            let c = &self.cols[ci];
            if c.hidden() || c.width == c.wmin || c.width == 0 {
                return 0;
            }
        }
        let org = self.cols[ci].width;
        let wanted = *width - termwidth;
        let fl = self.cols[ci].flags;
        let is_trunc = fl & (FL_TRUNC | FL_WRAP) != 0;
        let noext = fl & FL_NOEXTREMES != 0;
        let (dev, avg) = (self.cols[ci].dev, self.cols[ci].avg);
        let whint = self.cols[ci].whint;
        let mut st = stage;
        loop {
            match st {
                0 => {
                    if (is_trunc || noext) && nth == 0 {
                        self.reduce_to_68(ci, wanted);
                    }
                }
                1 => {
                    if dev >= avg / 2.0 {
                        st = 2;
                        continue;
                    }
                }
                2 => {
                    if noext {
                        self.reduce_to_68(ci, wanted);
                    }
                }
                3 => {
                    if dev >= avg / 2.0 {
                        st = 4;
                        continue;
                    }
                }
                4 => {
                    if is_trunc && whint > 0.0 && whint < 1.0 && self.cols[ci].width >= (whint * termwidth as f64) as usize {
                        self.reduce_to_68(ci, wanted);
                    }
                }
                5 => {
                    if dev >= avg / 2.2 {
                        st = 6;
                        continue;
                    }
                }
                6 => {
                    if is_trunc || noext {
                        let mut reduce = if nth == 0 { 3usize } else { 1 };
                        let c = &mut self.cols[ci];
                        if v241 {
                            if c.width < reduce {
                                reduce = c.width;
                            }
                            if c.width - reduce > c.wmin {
                                c.width -= reduce;
                            } else {
                                c.width = c.wmin;
                            }
                        } else {
                            if c.width.wrapping_sub(reduce) < c.wmin {
                                reduce = c.width.wrapping_sub(c.wmin);
                            }
                            c.width = c.width.wrapping_sub(reduce);
                        }
                    }
                }
                _ => return -1,
            }
            break;
        }
        if self.cols[ci].width == 0 {
            self.cols[ci].flags |= FL_HIDDEN;
        }
        *width = width.wrapping_sub(org.wrapping_sub(self.cols[ci].width));
        0
    }

    /// print_data (modo humano/raw/export/json) de uma célula já no buffer
    fn print_data(&self, ci: usize, ln: Option<usize>, data: &[u8], js: &mut JsonW, out: &mut Vec<u8>) {
        let cl = &self.cols[ci];
        let name: Option<Vec<u8>> = if self.fmt != Fmt::Human {
            if self.shellvar {
                cl.name.as_deref().and_then(shellvar_name)
            } else {
                cl.name.clone()
            }
        } else {
            None
        };
        let mut is_last = self.is_last_col(ci);
        if let Some(l) = ln {
            if is_last && self.fmt == Fmt::Json && self.is_tree() && !self.lines[l].children.is_empty() {
                is_last = false;
            }
        }
        match self.fmt {
            Fmt::Raw => {
                fputs_nonblank(data, out);
                if !is_last {
                    out.extend_from_slice(&self.colsep);
                }
                return;
            }
            Fmt::Export => {
                if let Some(n) = &name {
                    out.extend_from_slice(n);
                }
                out.push(b'=');
                fputs_quoted(data, out);
                if !is_last {
                    out.extend_from_slice(&self.colsep);
                }
                return;
            }
            Fmt::Json => {
                let nm = Some(name.as_deref().unwrap_or(b""));
                let d = match data.iter().position(|&c| c == 0) {
                    Some(k) => &data[..k],
                    None => data,
                };
                match cl.json {
                    Json::Str => js.value_s(nm, d, out),
                    Json::Num => js.value_raw(nm, d, out),
                    Json::Bool | Json::BoolOpt => {
                        js.open(nm, J_VAL, out);
                        if cl.json == Json::BoolOpt && (d.is_empty() || d == b"-") {
                            out.extend_from_slice(b"null");
                        } else {
                            let v = !(d.is_empty() || d[0] == b'0' || d[0] == b'N' || d[0] == b'n');
                            out.extend_from_slice(if v { b"true" } else { b"false" });
                        }
                        js.close(J_VAL, out);
                    }
                    Json::ArrStr | Json::ArrNum => {
                        js.open(nm, J_ARR, out);
                        js.value_s(None, d, out);
                        js.close(J_ARR, out);
                    }
                }
                return;
            }
            Fmt::Human => {}
        }
        let mut enc = Vec::new();
        let mut len;
        let d: &[u8] = if self.noencoding {
            let n = data.iter().position(|&c| c == 0).unwrap_or(data.len());
            len = if n > 0 { mbs_width(&data[..n], self.utf8) } else { 0 };
            &data[..n]
        } else {
            len = safe_encode(data, cl.safechars.as_deref(), self.utf8, &mut enc);
            if len == 0 {
                enc.clear();
            }
            &enc
        };
        let mut width = cl.width;
        if is_last && len < width && !self.maxout && cl.flags & FL_RIGHT == 0 {
            width = len;
        }
        let mut trunc_buf;
        let mut d: &[u8] = d;
        if len > width && cl.flags & FL_TRUNC != 0 {
            match mbs_truncate(d, width, self.utf8) {
                Some((b, w)) => {
                    trunc_buf = b;
                    d = &trunc_buf;
                    len = w;
                }
                None => {
                    trunc_buf = Vec::new();
                    d = &trunc_buf;
                    len = 0;
                }
            }
        }
        if !d.is_empty() {
            if cl.flags & FL_RIGHT != 0 {
                for _ in len..width {
                    out.push(b' ');
                }
                len = width;
            }
            out.extend_from_slice(d);
        }
        if !self.maxout && is_last {
            return;
        }
        for _ in len..width {
            out.push(b' ');
        }
        if len > width && cl.flags & FL_TRUNC == 0 {
            // print_newline_padding: a próxima coluna começa na linha de baixo
            out.extend_from_slice(&self.linesep);
            for i in 0..=ci {
                // print_empty_cell (sem árvore: árvore que encolhe vai pro C)
                if !self.maxout && self.is_last_col(i) {
                    continue;
                }
                for _ in 0..self.cols[i].width {
                    out.push(b' ');
                }
                if !self.is_last_col(i) {
                    out.extend_from_slice(&self.colsep);
                }
            }
        } else if !is_last {
            out.extend_from_slice(&self.colsep);
        }
    }

    fn print_line(&self, ln: usize, buf: &mut Vec<u8>, js: &mut JsonW, out: &mut Vec<u8>) {
        for ci in 0..self.cols.len() {
            if self.cols[ci].hidden() {
                continue;
            }
            self.cell_buf(ln, ci, buf);
            let b = std::mem::take(buf);
            self.print_data(ci, Some(ln), &b, js, out);
            *buf = b;
        }
    }

    fn print_header(&self, js: &mut JsonW, out: &mut Vec<u8>) {
        if self.noheadings || self.fmt == Fmt::Export || self.fmt == Fmt::Json || self.lines.is_empty() {
            return;
        }
        for ci in 0..self.cols.len() {
            if self.cols[ci].hidden() {
                continue;
            }
            let name: Vec<u8> = if self.shellvar {
                self.cols[ci].name.as_deref().and_then(shellvar_name).unwrap_or_default()
            } else {
                self.cols[ci].name.clone().unwrap_or_default()
            };
            self.print_data(ci, None, &name, js, out);
        }
        out.extend_from_slice(&self.linesep);
    }

    fn walk_is_last(&self, ln: usize) -> bool {
        if !self.lines[ln].children.is_empty() {
            return false;
        }
        let l = &self.lines[ln];
        if l.parent.is_none() {
            return self.last_root == Some(ln);
        }
        if !self.is_last_child(ln) {
            return false;
        }
        let mut p = l.parent.unwrap();
        loop {
            if self.lines[p].parent.is_some() && !self.is_last_child(p) {
                return false;
            }
            match self.lines[p].parent {
                Some(pp) => p = pp,
                None => break,
            }
        }
        self.last_root == Some(p)
    }

    fn print_tree(&mut self, buf: &mut Vec<u8>, js: &mut JsonW, out: &mut Vec<u8>) {
        // walk_last_tree_root: a última linha sem pai (ou a primeira, se todas tiverem)
        let mut lr = None;
        for k in 0..self.lines.len() {
            if lr.is_none() {
                lr = Some(k);
            }
            if self.lines[k].parent.is_some() {
                continue;
            }
            lr = Some(k);
        }
        self.last_root = lr;
        let order = self.walk_order();
        for ln in order {
            if self.fmt == Fmt::Json {
                js.open(None, J_OBJ, out);
            }
            self.print_line(ln, buf, js, out);
            if !self.lines[ln].children.is_empty() {
                if self.fmt == Fmt::Json {
                    js.open(Some(b"children"), J_ARR, out);
                } else {
                    out.extend_from_slice(&self.linesep);
                }
            } else if self.fmt == Fmt::Json {
                let mut l = Some(ln);
                while let Some(x) = l {
                    let is_child = self.lines[x].parent.is_some();
                    let last = (is_child && self.is_last_child(x)) || (!is_child && self.last_root == Some(x));
                    js.close(J_OBJ, out);
                    if last && is_child {
                        js.close(J_ARR, out);
                    }
                    l = self.lines[x].parent;
                    if !last {
                        break;
                    }
                }
            } else if !self.walk_is_last(ln) {
                out.extend_from_slice(&self.linesep);
            }
        }
    }

    /// scols_print_table. Err = deixe o C fazer (nada foi escrito em `out`).
    pub fn print(&mut self, out: &mut Vec<u8>) -> Result<(), PrecisaC> {
        let mut js = JsonW { indent: 0, after_close: false };
        if self.cols.is_empty() {
            return Ok(());
        }
        let name = self.name.clone().unwrap_or_default();
        if self.lines.is_empty() {
            if self.fmt == Fmt::Json {
                js.open(None, J_OBJ, out);
                js.open(Some(&name), J_ARR, out);
                js.close(J_ARR, out);
                js.close(J_OBJ, out);
            }
            return Ok(());
        }
        if self.fmt == Fmt::Human {
            self.calculate()?;
        }
        if self.fmt == Fmt::Json {
            js.open(None, J_OBJ, out);
            js.open(Some(&name), J_ARR, out);
        }
        self.print_header(&mut js, out);
        let mut buf = Vec::new();
        if self.is_tree() {
            self.print_tree(&mut buf, &mut js, out);
        } else {
            let n = self.lines.len();
            for ln in 0..n {
                if self.fmt == Fmt::Json {
                    js.open(None, J_OBJ, out);
                }
                self.print_line(ln, &mut buf, &mut js, out);
                if self.fmt == Fmt::Json {
                    js.close(J_OBJ, out);
                } else if ln + 1 < n {
                    out.extend_from_slice(&self.linesep);
                }
            }
        }
        if self.fmt == Fmt::Json {
            js.close(J_ARR, out);
            js.close(J_OBJ, out);
        } else {
            out.push(b'\n');
        }
        Ok(())
    }
}

/// mbs_truncate: corta em `width` células (não imprimível vira U+FFFD de largura 1). None =
/// o wcstombs falhou (U+FFFD fora de UTF-8): o C não imprime nada.
fn mbs_truncate(s: &[u8], width: usize, utf8: bool) -> Option<(Vec<u8>, usize)> {
    let mut ws = Vec::new();
    let mut i = 0;
    while i < s.len() {
        match decode(&s[i..], utf8) {
            Dec::Ok(c, n) => {
                ws.push(c);
                i += n;
            }
            // mbstowcs falhou: devolve tudo, largura = a pedida
            _ => return Some((s.to_vec(), width)),
        }
    }
    let mut cells = 0usize;
    let mut out = Vec::new();
    for mut c in ws {
        let mut w = wcwidth(c);
        if w == -1 {
            c = 0xfffd;
            w = 1;
        }
        if cells + w as usize > width {
            break;
        }
        cells += w as usize;
        if c >= 0x80 && !utf8 {
            return None;
        }
        crate::wide::encode(c, utf8, &mut out);
    }
    Some((out, cells))
}

fn sqrtroot(num: f64) -> f64 {
    let mut tmp = 0f64;
    let mut sq = num / 2.0;
    let mut guard = 0;
    while sq != tmp && guard < 10000 {
        tmp = sq;
        sq = (num / tmp + tmp) / 2.0;
        guard += 1;
    }
    sq
}
