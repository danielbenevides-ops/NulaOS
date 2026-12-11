//! Leitura estática de templates do xbps-src.
//!
//! Nada aqui roda bash: só lê as atribuições `chave=valor` do topo do arquivo
//! (com aspas, várias linhas e `${var}` simples). Isso basta pra buscar,
//! comparar versões e achar dependências sem executar código de terceiros.

use std::collections::BTreeMap;

#[derive(Debug, Clone, Default)]
pub struct Template {
    pub vars: BTreeMap<String, String>,
    /// nomes das funções definidas (do_build, post_install...)
    pub funcoes: Vec<String>,
    pub texto: String,
}

impl Template {
    pub fn ler(texto: &str) -> Template {
        let mut t = Template { texto: texto.to_string(), ..Default::default() };
        let linhas: Vec<&str> = texto.lines().collect();
        let mut i = 0;
        let mut profundidade = 0i32;
        while i < linhas.len() {
            let l = linhas[i];
            let lt = l.trim();
            if profundidade > 0 {
                profundidade += conta_chaves(lt);
                i += 1;
                continue;
            }
            if lt.starts_with('#') || lt.is_empty() {
                i += 1;
                continue;
            }
            if let Some(nome) = nome_funcao(lt) {
                t.funcoes.push(nome);
                profundidade = conta_chaves(lt);
                i += 1;
                continue;
            }
            if let Some((k, resto)) = atribuicao(lt) {
                let (valor, usadas) = ler_valor(resto, &linhas[i + 1..]);
                i += 1 + usadas;
                let v = expandir(&valor, &t.vars);
                t.vars.insert(k.to_string(), v);
                continue;
            }
            i += 1;
        }
        t
    }

    pub fn get(&self, k: &str) -> &str {
        self.vars.get(k).map(|s| s.as_str()).unwrap_or("")
    }


    pub fn versao(&self) -> String {
        format!("{}_{}", self.get("version"), self.get("revision"))
    }

    /// Todas as dependências (de compilação e de execução), só os nomes.
    pub fn deps(&self) -> Vec<String> {
        let mut v = Vec::new();
        for k in ["depends", "makedepends", "hostmakedepends", "checkdepends"] {
            for d in self.get(k).split_whitespace() {
                let n = nome_dep(d);
                if !n.is_empty() && !v.contains(&n) {
                    v.push(n);
                }
            }
        }
        v
    }
}

/// `foo>=1.2`, `foo-1.0_1`, `virtual?foo` -> `foo`
pub fn nome_dep(d: &str) -> String {
    let d = d.rsplit('?').next().unwrap_or(d);
    let fim = d.find(|c| c == '<' || c == '>' || c == '=').unwrap_or(d.len());
    let d = &d[..fim];
    // forma pkgver (nome-versão_rev)
    if let Some(p) = d.rfind('-') {
        let v = &d[p + 1..];
        if v.contains('_') && v.chars().next().map_or(false, |c| c.is_ascii_digit()) {
            return d[..p].to_string();
        }
    }
    d.to_string()
}

fn conta_chaves(l: &str) -> i32 {
    // ignora o que estiver em comentário
    let l = match l.find(" #") { Some(p) => &l[..p], None => l };
    l.matches('{').count() as i32 - l.matches('}').count() as i32
}

fn nome_funcao(l: &str) -> Option<String> {
    let p = l.find("()")?;
    let nome = l[..p].trim();
    if nome.is_empty() || !nome.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return None;
    }
    Some(nome.to_string())
}

fn atribuicao(l: &str) -> Option<(&str, &str)> {
    let p = l.find('=')?;
    let k = &l[..p];
    let k = k.strip_suffix('+').unwrap_or(k);
    if k.is_empty() || !k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    if k.chars().next().unwrap().is_ascii_digit() {
        return None;
    }
    Some((k, &l[p + 1..]))
}

/// Lê um valor que pode ter aspas e continuar em outras linhas.
fn ler_valor(primeira: &str, seguintes: &[&str]) -> (String, usize) {
    let s = primeira.trim_end();
    let aspa = match s.chars().next() {
        Some(c @ ('"' | '\'')) => c,
        _ => {
            // sem aspas: até o primeiro espaço/comentário
            let v = s.split(|c: char| c.is_whitespace() || c == '#').next().unwrap_or("");
            return (v.to_string(), 0);
        }
    };
    let corpo = &s[1..];
    if let Some(p) = fecha(corpo, aspa) {
        return (corpo[..p].to_string(), 0);
    }
    let mut v = corpo.to_string();
    for (n, l) in seguintes.iter().enumerate() {
        v.push('\n');
        if let Some(p) = fecha(l, aspa) {
            v.push_str(&l[..p]);
            return (v, n + 1);
        }
        v.push_str(l);
    }
    (v, seguintes.len())
}

fn fecha(s: &str, aspa: char) -> Option<usize> {
    let mut esc = false;
    for (i, c) in s.char_indices() {
        if esc {
            esc = false;
            continue;
        }
        if c == '\\' && aspa == '"' {
            esc = true;
            continue;
        }
        if c == aspa {
            return Some(i);
        }
    }
    None
}

/// Expande `${var}`, `$var` e `${var%%x}` só com variáveis já lidas. O resto fica como está.
pub fn expandir(v: &str, vars: &BTreeMap<String, String>) -> String {
    let mut out = String::new();
    let b: Vec<char> = v.chars().collect();
    let mut i = 0;
    while i < b.len() {
        if b[i] == '$' && i + 1 < b.len() {
            if b[i + 1] == '{' {
                if let Some(f) = b[i + 2..].iter().position(|&c| c == '}') {
                    let dentro: String = b[i + 2..i + 2 + f].iter().collect();
                    let nome: String = dentro.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                    let op = &dentro[nome.len()..];
                    if let Some(val) = vars.get(&nome) {
                        out.push_str(&aplica_op(val, op));
                        i += f + 3;
                        continue;
                    }
                }
            } else {
                let nome: String = b[i + 1..].iter().take_while(|c| c.is_ascii_alphanumeric() || **c == '_').collect();
                if let Some(val) = vars.get(&nome) {
                    out.push_str(val);
                    i += 1 + nome.len();
                    continue;
                }
            }
        }
        out.push(b[i]);
        i += 1;
    }
    out
}

fn aplica_op(val: &str, op: &str) -> String {
    if op.is_empty() {
        return val.to_string();
    }
    if let Some(pad) = op.strip_prefix("%%") {
        let pad = pad.trim_end_matches('*');
        return match val.find(pad) { Some(p) if !pad.is_empty() => val[..p].to_string(), _ => val.to_string() };
    }
    if let Some(pad) = op.strip_prefix('%') {
        let pad = pad.trim_end_matches('*');
        return match val.rfind(pad) { Some(p) if !pad.is_empty() => val[..p].to_string(), _ => val.to_string() };
    }
    if let Some(r) = op.strip_prefix("//") {
        if let Some((a, b)) = r.split_once('/') {
            return val.replace(a, b);
        }
    }
    if let Some(r) = op.strip_prefix('/') {
        if let Some((a, b)) = r.split_once('/') {
            return val.replacen(a, b, 1);
        }
    }
    val.to_string()
}

/// Compara versões no estilo do xbps (`1.2.3_1`). Retorna -1, 0 ou 1.
pub fn cmpver(a: &str, b: &str) -> i32 {
    let (va, ra) = a.rsplit_once('_').unwrap_or((a, "0"));
    let (vb, rb) = b.rsplit_once('_').unwrap_or((b, "0"));
    let c = cmp_partes(va, vb);
    if c != 0 {
        return c;
    }
    cmp_partes(ra, rb)
}

fn partes(v: &str) -> Vec<(bool, String)> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut num = false;
    for c in v.chars() {
        if c.is_ascii_alphanumeric() {
            let n = c.is_ascii_digit();
            if !cur.is_empty() && n != num {
                out.push((num, std::mem::take(&mut cur)));
            }
            num = n;
            cur.push(c);
        } else if !cur.is_empty() {
            out.push((num, std::mem::take(&mut cur)));
        }
    }
    if !cur.is_empty() {
        out.push((num, cur));
    }
    out
}

fn cmp_partes(a: &str, b: &str) -> i32 {
    let (pa, pb) = (partes(a), partes(b));
    for i in 0..pa.len().max(pb.len()) {
        match (pa.get(i), pb.get(i)) {
            (Some((true, x)), Some((true, y))) => {
                let (x, y) = (x.trim_start_matches('0'), y.trim_start_matches('0'));
                let c = x.len().cmp(&y.len()).then(x.cmp(y));
                if c != std::cmp::Ordering::Equal {
                    return if c.is_lt() { -1 } else { 1 };
                }
            }
            (Some((_, x)), Some((_, y))) => {
                // letra perde pra número (1.0rc1 < 1.0.1)
                let (nx, ny) = (pa[i].0, pb[i].0);
                if nx != ny {
                    return if nx { 1 } else { -1 };
                }
                if x != y {
                    return if x < y { -1 } else { 1 };
                }
            }
            (Some((n, _)), None) => return if *n { 1 } else { -1 },
            (None, Some((n, _))) => return if *n { -1 } else { 1 },
            (None, None) => break,
        }
    }
    0
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_template_simples() {
        let t = Template::ler(
            "# Template file for 'foo'\npkgname=foo\nversion=1.2.3\nrevision=2\nbuild_style=cargo\nhostmakedepends=\"pkg-config\n cargo\"\nmakedepends=\"libX11-devel>=1.0\"\ndepends=\"bar-1.0_1 virtual?baz\"\nshort_desc=\"Faz coisas\"\ndistfiles=\"https://x/${pkgname}-${version}.tar.gz\"\n\ndo_install() {\n\tif [ x ]; then\n\t\tpkgname=errado\n\tfi\n}\n",
        );
        assert_eq!(t.get("pkgname"), "foo");
        assert_eq!(t.versao(), "1.2.3_2");
        assert_eq!(t.get("distfiles"), "https://x/foo-1.2.3.tar.gz");
        assert_eq!(t.deps(), vec!["bar", "baz", "libX11-devel", "pkg-config", "cargo"]);
        assert_eq!(t.funcoes, vec!["do_install"]);
    }

    #[test]
    fn versoes() {
        assert_eq!(cmpver("1.2.3_1", "1.2.3_2"), -1);
        assert_eq!(cmpver("1.10_1", "1.9_1"), 1);
        assert_eq!(cmpver("0.7.0_1", "0.7.0_1"), 0);
        assert_eq!(cmpver("1.0rc1_1", "1.0.1_1"), -1);
        assert_eq!(cmpver("2.0_1", "1.99.9_5"), 1);
    }

    #[test]
    fn expande_ops() {
        let mut v = BTreeMap::new();
        v.insert("version".into(), "1.2.3".into());
        assert_eq!(expandir("${version%%.*}-${version//./_}", &v), "1-1_2_3");
    }
}
