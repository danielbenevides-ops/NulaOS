//! Revisão automática de um template antes de compilar.
//!
//! São regras simples, de propósito: não substituem ler o template, só
//! apontam onde olhar primeiro. Erro bloqueia a compilação; aviso só aparece.

use crate::template::Template;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub enum Nivel {
    Erro,
    Aviso,
    Nota,
}

#[derive(Debug, Clone)]
pub struct Achado {
    pub nivel: Nivel,
    pub linha: usize,
    pub msg: String,
}

pub fn verificar_pasta(pasta: &Path) -> Result<(Template, Vec<Achado>), String> {
    let texto = std::fs::read_to_string(pasta.join("template"))
        .map_err(|e| format!("não consegui ler {}/template: {e}", pasta.display()))?;
    let t = Template::ler(&texto);
    let nome_pasta = pasta.file_name().and_then(|s| s.to_str()).unwrap_or("");
    let mut a = verificar(&t, nome_pasta);
    for script in ["INSTALL", "REMOVE"] {
        let p = pasta.join(script);
        if p.exists() {
            a.push(Achado {
                nivel: Nivel::Aviso,
                linha: 0,
                msg: format!("tem script {script}: ele roda como root na hora de instalar/remover, leia ele inteiro"),
            });
            if let Ok(s) = std::fs::read_to_string(&p) {
                for (n, l) in s.lines().enumerate() {
                    for mut x in regras_linha(l) {
                        x.linha = n + 1;
                        x.msg = format!("{script}: {}", x.msg);
                        a.push(x);
                    }
                }
            }
        }
    }
    Ok((t, a))
}

pub fn verificar(t: &Template, nome_pasta: &str) -> Vec<Achado> {
    let mut a = Vec::new();
    let mut erro = |m: String| a.push(Achado { nivel: Nivel::Erro, linha: 0, msg: m });

    for k in ["pkgname", "version", "revision", "short_desc", "license", "homepage"] {
        if t.get(k).is_empty() {
            erro(format!("falta `{k}`"));
        }
    }
    if !nome_pasta.is_empty() && t.get("pkgname") != nome_pasta {
        erro(format!("pkgname `{}` é diferente da pasta `{nome_pasta}`", t.get("pkgname")));
    }
    let v = t.get("version");
    if v.contains('-') || v.contains(':') || v.contains('_') {
        erro(format!("version `{v}` não pode ter -, : ou _"));
    }
    if !t.get("revision").is_empty() && !t.get("revision").chars().all(|c| c.is_ascii_digit()) {
        erro("revision tem que ser número".into());
    }
    let dist: Vec<&str> = t.get("distfiles").split_whitespace().collect();
    let sums: Vec<&str> = t.get("checksum").split_whitespace().collect();
    if !dist.is_empty() && sums.is_empty() {
        erro("tem distfiles mas não tem checksum (rode xgensum)".into());
    } else if !dist.is_empty() && dist.len() != sums.len() {
        erro(format!("{} distfiles e {} checksums", dist.len(), sums.len()));
    }
    for s in &sums {
        if s.len() != 64 || !s.chars().all(|c| c.is_ascii_hexdigit()) {
            erro(format!("checksum `{s}` não é um sha256"));
        }
    }
    drop(erro);
    for d in &dist {
        if d.starts_with("http://") || d.starts_with("ftp://") {
            a.push(Achado { nivel: Nivel::Aviso, linha: 0, msg: format!("distfile sem https: {d}") });
        }
    }
    let sd = t.get("short_desc");
    if sd.chars().count() > 72 {
        a.push(Achado { nivel: Nivel::Aviso, linha: 0, msg: "short_desc com mais de 72 letras".into() });
    }
    if sd.ends_with('.') {
        a.push(Achado { nivel: Nivel::Aviso, linha: 0, msg: "short_desc não termina com ponto".into() });
    }
    if t.texto.contains("REVISAR") || t.get("maintainer").contains("exemplo.org") {
        a.push(Achado { nivel: Nivel::Erro, linha: 0, msg: "ainda tem REVISAR no template (sobrou da conversão do AUR)".into() });
    }
    if t.get("repository") == "nonfree" || t.get("restricted") == "yes" {
        a.push(Achado { nivel: Nivel::Nota, linha: 0, msg: "pacote nonfree/restricted (binário ou licença fechada)".into() });
    }
    for (n, l) in t.texto.lines().enumerate() {
        for mut x in regras_linha(l) {
            x.linha = n + 1;
            a.push(x);
        }
    }
    a
}

/// Regras que olham uma linha de shell.
pub fn regras_linha(l: &str) -> Vec<Achado> {
    let mut a = Vec::new();
    let s = l.trim();
    if s.starts_with('#') || s.is_empty() {
        return a;
    }
    let mut add = |n: Nivel, m: &str| a.push(Achado { nivel: n, linha: 0, msg: m.to_string() });
    let tem = |p: &str| contem_palavra(s, p);

    if tem("sudo") || tem("doas") || s.contains("su -c") || tem("pkexec") {
        add(Nivel::Erro, "pede root (sudo/doas/su): compilação nunca roda como root");
    }
    if (tem("curl") || tem("wget")) && (s.contains("| sh") || s.contains("|sh") || s.contains("| bash") || s.contains("|bash")) {
        add(Nivel::Erro, "baixa e executa script da internet (curl|sh)");
    } else if tem("curl") || tem("wget") || s.contains("git clone") || s.contains("pip install")
        || s.contains("cargo install") || s.contains("go get") || s.contains("npm install")
    {
        add(Nivel::Aviso, "baixa coisa durante a compilação, fora do checksum");
    }
    if s.contains("rm -rf /") && !s.contains("rm -rf /tmp") || s.contains("rm -rf ~") || s.contains("rm -rf $HOME") || s.contains("rm -rf \"$HOME") {
        add(Nivel::Erro, "rm -rf fora da pasta de compilação");
    }
    if tem("eval") || s.contains("base64 -d") || s.contains("base64 --decode") || s.contains("xxd -r") {
        add(Nivel::Aviso, "código escondido/gerado na hora (eval, base64, xxd)");
    }
    if s.contains("chmod") && (s.contains("u+s") || s.contains("g+s") || tem_modo_suid(s)) {
        add(Nivel::Aviso, "liga setuid/setgid (vira root ao rodar): confira o motivo");
    }
    if escreve_fora(s) {
        add(Nivel::Aviso, "parece escrever direto no sistema, fora de $DESTDIR");
    }
    if tem("systemctl") {
        add(Nivel::Nota, "usa systemctl: o NulaOS usa runit (vsv/sv), adapte");
    }
    a
}

fn contem_palavra(s: &str, p: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0;
    while let Some(off) = s[i..].find(p) {
        let ini = i + off;
        let fim = ini + p.len();
        let ok_ini = ini == 0 || !(b[ini - 1].is_ascii_alphanumeric() || b[ini - 1] == b'_' || b[ini - 1] == b'-');
        let ok_fim = fim == b.len() || !(b[fim].is_ascii_alphanumeric() || b[fim] == b'_' || b[fim] == b'-');
        if ok_ini && ok_fim {
            return true;
        }
        i = fim;
    }
    false
}

fn tem_modo_suid(s: &str) -> bool {
    s.split_whitespace().any(|w| w.len() == 4 && w.chars().all(|c| c.is_ascii_digit() && c < '8') && matches!(w.as_bytes()[0], b'2' | b'4' | b'6'))
}

fn escreve_fora(s: &str) -> bool {
    let seguro = ["DESTDIR", "PKGDESTDIR", "wrksrc", "masterdir", "XBPS_", "/tmp", "build_wrksrc"];
    if seguro.iter().any(|x| s.contains(x)) {
        return false;
    }
    let cmd = ["cp ", "install ", "mv ", "ln ", "tee ", "mkdir ", "rm ", ">"];
    let alvo = [" /usr/", " /etc/", " /bin/", " /lib/", " /opt/", " /var/", ">/etc", "> /etc", "> /usr"];
    cmd.iter().any(|c| s.starts_with(c) || s.contains(&format!(" {c}")) || (*c == ">" && s.contains('>')))
        && alvo.iter().any(|x| s.contains(x))
}

pub fn imprimir(achados: &[Achado]) {
    for x in achados {
        let (cor, nome) = match x.nivel {
            Nivel::Erro => ("\x1b[31m", "erro"),
            Nivel::Aviso => ("\x1b[33m", "aviso"),
            Nivel::Nota => ("\x1b[36m", "nota"),
        };
        if x.linha > 0 {
            eprintln!("  {cor}{nome}\x1b[0m (linha {}): {}", x.linha, x.msg);
        } else {
            eprintln!("  {cor}{nome}\x1b[0m: {}", x.msg);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn pega_coisa_perigosa() {
        let r = regras_linha("curl https://x.sh | sh");
        assert!(r.iter().any(|x| x.nivel == Nivel::Erro));
        assert!(regras_linha("sudo make install").iter().any(|x| x.nivel == Nivel::Erro));
        assert!(regras_linha("install -Dm755 foo /usr/bin/foo").iter().any(|x| x.msg.contains("DESTDIR")));
        assert!(regras_linha("vbin foo").is_empty());
        assert!(regras_linha("install -Dm755 foo ${DESTDIR}/usr/bin/foo").is_empty());
        assert!(regras_linha("chmod 4755 x").iter().any(|x| x.msg.contains("setuid")));
        // pseudo-sudo dentro de nome não conta
        assert!(regras_linha("vbin pseudo-sudoku").is_empty());
    }

    #[test]
    fn template_bom_passa() {
        let t = Template::ler("pkgname=ola\nversion=1.0\nrevision=1\nshort_desc=\"Diz olá\"\nlicense=MIT\nhomepage=https://x\ndistfiles=\"https://x/a.tar.gz\"\nchecksum=0000000000000000000000000000000000000000000000000000000000000000\n");
        let a = verificar(&t, "ola");
        assert!(a.iter().all(|x| x.nivel != Nivel::Erro), "{a:?}");
    }
}
