//! acervo: ajudante do Acervo do NulaOS (o "AUR" do Nula), estilo yay/paru.
//!
//! O Acervo é um repositório git com `srcpkgs/<nome>/template` no formato do
//! xbps-src. O acervo baixa ele, busca, mostra o template (ou o diff desde a
//! última vez que você revisou), compila com o xbps-src do usuário (nunca
//! como root, com o perfil Nula se estiver ligado) e instala com xbps-install.

mod aur;
mod template;
mod verificar;

use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use template::Template;
use verificar::Nivel;

const AJUDA: &str = "acervo: pacotes de usuários do NulaOS (templates xbps-src), estilo yay

uso:
  acervo sincronizar            (-Sy)  baixa/atualiza o Acervo
  acervo buscar <termo...>      (-Ss)  procura por nome e descrição
  acervo info <pacote>          (-Si)  mostra versão, deps, quem mantém
  acervo ver <pacote>           (-G)   mostra o template inteiro
  acervo instalar <pacote...>   (-S)   revisa, compila e instala
  acervo atualizar              (-Syu) atualiza o que veio do Acervo
  acervo remover <pacote...>    (-R)   remove (xbps-remove -R)
  acervo verificar <pasta...>          revisão automática de templates
  acervo aur <nome|pasta>              converte um PKGBUILD do AUR em template
  acervo preparar                      prepara o void-packages pra compilar
  acervo lista                         o que você instalou pelo Acervo

opções: --sim (não pergunta na revisão; não pula a revisão automática),
        --so-compilar (compila e para antes de instalar),
        --saida <pasta> (aur), --sobrescrever (deixa um template do Acervo
        substituir um oficial do Void)

config: /etc/acervo.conf e ~/.config/acervo.conf (chave=valor)
";

struct Conf {
    repositorio: String,
    ramo: String,
    cache: PathBuf,
    estado: PathBuf,
    void_packages: PathBuf,
    void_packages_url: String,
    elevar: Vec<String>,
    raiz: Option<String>,
    volta: bool,
    perfil_nula: bool,
    patch_nula: PathBuf,
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"))
}

fn ler_conf() -> Conf {
    let mut kv = BTreeMap::new();
    let mut arquivos = vec![PathBuf::from("/etc/acervo.conf"), home().join(".config/acervo.conf")];
    if let Some(p) = std::env::var_os("ACERVO_CONF") {
        arquivos.push(PathBuf::from(p));
    }
    for p in arquivos {
        if let Ok(s) = std::fs::read_to_string(&p) {
            for l in s.lines() {
                let l = l.trim();
                if l.starts_with('#') {
                    continue;
                }
                if let Some((k, v)) = l.split_once('=') {
                    kv.insert(k.trim().to_string(), v.trim().trim_matches('"').to_string());
                }
            }
        }
    }
    let exp = |s: &str| -> PathBuf {
        match s.strip_prefix("~/") {
            Some(r) => home().join(r),
            None => PathBuf::from(s),
        }
    };
    let xdg = |var: &str, padrao: &str| std::env::var_os(var).map(PathBuf::from).unwrap_or_else(|| home().join(padrao));
    let cache = kv.get("cache").map(|s| exp(s)).unwrap_or_else(|| xdg("XDG_CACHE_HOME", ".cache").join("acervo"));
    let sim = |k: &str, padrao: bool| kv.get(k).map(|v| matches!(v.as_str(), "sim" | "yes" | "1" | "true")).unwrap_or(padrao);
    Conf {
        repositorio: kv.get("repositorio").cloned().unwrap_or_else(|| "https://github.com/danielbenevides-ops/nula-acervo".into()),
        ramo: kv.get("ramo").cloned().unwrap_or_else(|| "main".into()),
        void_packages: kv.get("void_packages").map(|s| exp(s)).unwrap_or_else(|| cache.join("void-packages")),
        void_packages_url: kv.get("void_packages_url").cloned().unwrap_or_else(|| "https://github.com/void-linux/void-packages".into()),
        estado: kv.get("estado").map(|s| exp(s)).unwrap_or_else(|| xdg("XDG_STATE_HOME", ".local/state").join("acervo")),
        elevar: match kv.get("elevar") {
            Some(s) => s.split_whitespace().map(String::from).collect(),
            None => vec![if existe_cmd("sudo") { "sudo".into() } else { "doas".into() }],
        },
        raiz: kv.get("raiz").cloned(),
        volta: sim("volta", true),
        perfil_nula: sim("perfil_nula", true),
        patch_nula: kv.get("patch_nula").map(|s| exp(s)).unwrap_or_else(|| PathBuf::from("/usr/share/nula-build/nula-perfil.patch")),
        cache,
    }
}

fn existe_cmd(c: &str) -> bool {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join(c).is_file()))
        .unwrap_or(false)
}

fn sh(cmd: &mut Command) -> Result<(), String> {
    let st = cmd.status().map_err(|e| format!("não consegui rodar {:?}: {e}", cmd.get_program()))?;
    if st.success() {
        Ok(())
    } else {
        Err(format!("{:?} falhou ({st})", cmd.get_program()))
    }
}

fn saida(cmd: &mut Command) -> Option<String> {
    let o = cmd.stderr(Stdio::null()).output().ok()?;
    if o.status.success() {
        Some(String::from_utf8_lossy(&o.stdout).trim().to_string())
    } else {
        None
    }
}

fn eh_root() -> bool {
    // sem libc: o /proc diz o uid efetivo
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("Uid:")).map(|l| l.split_whitespace().nth(2) == Some("0")))
        .unwrap_or(false)
}

// ------------------------------------------------------------------ repositório

struct Acervo {
    dir: PathBuf,
}

impl Acervo {
    fn abrir(c: &Conf) -> Result<Acervo, String> {
        let dir = c.cache.join("repo");
        if !dir.join("srcpkgs").is_dir() {
            return Err("o Acervo ainda não foi baixado: rode `acervo sincronizar`".into());
        }
        Ok(Acervo { dir })
    }

    fn pacotes(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(self.dir.join("srcpkgs"))
            .map(|r| {
                r.filter_map(|e| e.ok())
                    .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
                    .filter_map(|e| e.file_name().into_string().ok())
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }

    fn template(&self, nome: &str) -> Option<Template> {
        let p = self.dir.join("srcpkgs").join(nome);
        // subpacote = symlink pra pasta do pacote principal
        std::fs::read_to_string(p.join("template")).ok().map(|s| Template::ler(&s))
    }

    /// Commit do último git log que mexeu na pasta do pacote: é isso que você revisa.
    fn commit(&self, nome: &str) -> String {
        saida(Command::new("git").arg("-C").arg(&self.dir).args(["log", "-1", "--format=%H", "--", &format!("srcpkgs/{nome}")])).unwrap_or_default()
    }

    fn subpacotes(&self, nome: &str) -> Vec<String> {
        let mut v = Vec::new();
        if let Ok(r) = std::fs::read_dir(self.dir.join("srcpkgs")) {
            for e in r.flatten() {
                if let Ok(alvo) = std::fs::read_link(e.path()) {
                    if alvo.as_os_str() == nome {
                        v.push(e.file_name().to_string_lossy().to_string());
                    }
                }
            }
        }
        v
    }
}

fn sincronizar(c: &Conf) -> Result<(), String> {
    let dir = c.cache.join("repo");
    std::fs::create_dir_all(&c.cache).map_err(|e| e.to_string())?;
    if dir.join(".git").is_dir() {
        eprintln!(":: atualizando o Acervo");
        sh(Command::new("git").arg("-C").arg(&dir).args(["pull", "--ff-only", "-q", "origin", &c.ramo]))?;
    } else {
        eprintln!(":: baixando o Acervo de {}", c.repositorio);
        sh(Command::new("git").args(["clone", "-q", "--depth", "50", "-b", &c.ramo, &c.repositorio]).arg(&dir))?;
    }
    let a = Acervo { dir };
    eprintln!(":: {} pacotes no Acervo", a.pacotes().len());
    Ok(())
}

// ------------------------------------------------------------------ estado local

/// pacote -> commit revisado/instalado
fn ler_estado(c: &Conf) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    if let Ok(s) = std::fs::read_to_string(c.estado.join("instalados")) {
        for l in s.lines() {
            if let Some((a, b)) = l.split_once(' ') {
                m.insert(a.to_string(), b.to_string());
            }
        }
    }
    m
}

fn gravar_estado(c: &Conf, m: &BTreeMap<String, String>) -> Result<(), String> {
    std::fs::create_dir_all(&c.estado).map_err(|e| e.to_string())?;
    let s: String = m.iter().map(|(a, b)| format!("{a} {b}\n")).collect();
    let tmp = c.estado.join("instalados.novo");
    std::fs::write(&tmp, s).map_err(|e| e.to_string())?;
    std::fs::rename(tmp, c.estado.join("instalados")).map_err(|e| e.to_string())
}

fn versao_instalada(c: &Conf, nome: &str) -> Option<String> {
    let mut cmd = Command::new("xbps-query");
    if let Some(r) = &c.raiz {
        cmd.args(["-r", r]);
    }
    let pv = saida(cmd.args(["-p", "pkgver", nome]))?;
    if pv.is_empty() {
        return None;
    }
    pv.strip_prefix(&format!("{nome}-")).map(String::from)
}

/// Todos os pacotes instalados (nome -> versão) numa chamada só do xbps-query.
fn todos_instalados(c: &Conf) -> std::collections::HashMap<String, String> {
    let mut cmd = Command::new("xbps-query");
    if let Some(r) = &c.raiz {
        cmd.args(["-r", r]);
    }
    let mut m = std::collections::HashMap::new();
    for l in saida(cmd.arg("-l")).unwrap_or_default().lines() {
        let Some(pv) = l.split_whitespace().nth(1) else { continue };
        if let Some((n, v)) = pv.rsplit_once('-') {
            m.insert(n.to_string(), v.to_string());
        }
    }
    m
}

// ------------------------------------------------------------------ comandos

fn buscar(c: &Conf, termos: &[String]) -> Result<(), String> {
    let a = Acervo::abrir(c)?;
    let termos: Vec<String> = termos.iter().map(|t| t.to_lowercase()).collect();
    let mut achou = 0;
    let mut inst_cache: Option<std::collections::HashMap<String, String>> = None;
    for n in a.pacotes() {
        let Some(t) = a.template(&n) else { continue };
        let alvo = format!("{} {}", n, t.get("short_desc")).to_lowercase();
        if termos.iter().all(|x| alvo.contains(x.as_str())) {
            achou += 1;
            let inst = match inst_cache.get_or_insert_with(|| todos_instalados(c)).get(&n).cloned() {
                Some(v) if v == t.versao() => " \x1b[36m[instalado]\x1b[0m".to_string(),
                Some(v) => format!(" \x1b[33m[instalado: {v}]\x1b[0m"),
                None => String::new(),
            };
            println!("\x1b[35macervo/\x1b[0m\x1b[1m{n}\x1b[0m \x1b[32m{}\x1b[0m{inst}\n    {}", t.versao(), t.get("short_desc"));
        }
    }
    if achou == 0 {
        eprintln!("nada encontrado no Acervo");
    }
    Ok(())
}

fn info(c: &Conf, nome: &str) -> Result<(), String> {
    let a = Acervo::abrir(c)?;
    let t = a.template(nome).ok_or(format!("`{nome}` não está no Acervo"))?;
    let campos = [("Nome", "pkgname"), ("Descrição", "short_desc"), ("Licença", "license"), ("Site", "homepage"), ("Mantém", "maintainer"), ("Compilação", "build_style"), ("Depende de", "depends"), ("Para compilar", "hostmakedepends"), ("Bibliotecas", "makedepends")];
    for (rot, k) in campos {
        println!("{rot:<14}: {}", t.get(k).split_whitespace().collect::<Vec<_>>().join(" "));
    }
    println!("{:<14}: {}", "Versão", t.versao());
    let co = a.commit(nome);
    let data = saida(Command::new("git").arg("-C").arg(&a.dir).args(["log", "-1", "--format=%cs por %an", &co])).unwrap_or_default();
    println!("{:<14}: {}", "Última mudança", data);
    let est = ler_estado(c);
    println!("{:<14}: {}", "Revisado", match est.get(nome) {
        Some(x) if *x == co => "sim, nesta versão",
        Some(_) => "numa versão anterior",
        None => "nunca",
    });
    Ok(())
}

fn ver(c: &Conf, nome: &str) -> Result<(), String> {
    let a = Acervo::abrir(c)?;
    let p = a.dir.join("srcpkgs").join(nome);
    let s = std::fs::read_to_string(p.join("template")).map_err(|_| format!("`{nome}` não está no Acervo"))?;
    print!("{s}");
    Ok(())
}

/// Mostra o que mudou desde a última revisão (ou tudo, se nunca revisou) e pergunta.
fn revisar(c: &Conf, a: &Acervo, nome: &str, sim: bool) -> Result<bool, String> {
    let est = ler_estado(c);
    let atual = a.commit(nome);
    let pasta = format!("srcpkgs/{nome}");
    eprintln!("\n\x1b[1m:: revisão de {nome}\x1b[0m");
    match est.get(nome) {
        Some(antigo) if *antigo == atual => {
            eprintln!("   (você já revisou esta versão)");
            return Ok(true);
        }
        Some(antigo) if !antigo.is_empty() => {
            eprintln!("   mudanças desde a sua última revisão ({} -> {}):", &antigo[..antigo.len().min(8)], &atual[..atual.len().min(8)]);
            let _ = Command::new("git").arg("-C").arg(&a.dir).args(["--no-pager", "diff", "--stat", "-p", antigo, &atual, "--", &pasta]).status();
        }
        _ => {
            eprintln!("   primeira vez: leia o template inteiro");
            let _ = Command::new("git").arg("-C").arg(&a.dir).args(["--no-pager", "show", &format!("HEAD:{pasta}/template")]).status();
            for extra in ["INSTALL", "REMOVE"] {
                let p = a.dir.join(&pasta).join(extra);
                if p.exists() {
                    eprintln!("\n--- {extra} (roda como root) ---");
                    eprint!("{}", std::fs::read_to_string(p).unwrap_or_default());
                }
            }
            if let Ok(r) = std::fs::read_dir(a.dir.join(&pasta)) {
                let outros: Vec<String> = r.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n != "template").collect();
                if !outros.is_empty() {
                    eprintln!("   outros arquivos na pasta: {}", outros.join(", "));
                }
            }
        }
    }
    let (_, achados) = verificar::verificar_pasta(&a.dir.join(&pasta))?;
    if !achados.is_empty() {
        eprintln!("   revisão automática:");
        verificar::imprimir(&achados);
    }
    if achados.iter().any(|x| x.nivel == Nivel::Erro) {
        return Err(format!("{nome}: a revisão automática achou erro, não vou compilar"));
    }
    if sim {
        return Ok(true);
    }
    eprint!("\x1b[1m:: compilar e instalar {nome}? [s/N] \x1b[0m");
    let _ = std::io::stderr().flush();
    let mut r = String::new();
    std::io::stdin().lock().read_line(&mut r).ok();
    Ok(matches!(r.trim().to_lowercase().as_str(), "s" | "sim" | "y" | "yes"))
}

/// Pacotes do Acervo necessários pra compilar `nome` (ele incluso), sem os que o Void já tem.
fn fecho(a: &Acervo, vp: &Path, copiados: &[String], nome: &str, out: &mut Vec<String>) -> Result<(), String> {
    if out.iter().any(|x| x == nome) {
        return Ok(());
    }
    let t = a.template(nome).ok_or(format!("`{nome}` não está no Acervo"))?;
    out.push(nome.to_string());
    for d in t.deps() {
        let d = d.trim_end_matches("-devel").to_string();
        let no_void = vp.join("srcpkgs").join(&d).exists() && !copiados.contains(&d);
        if !no_void && a.template(&d).is_some() {
            fecho(a, vp, copiados, &d, out)?;
        }
    }
    Ok(())
}

fn copiar_pasta(de: &Path, para: &Path) -> Result<(), String> {
    std::fs::create_dir_all(para).map_err(|e| e.to_string())?;
    for e in std::fs::read_dir(de).map_err(|e| e.to_string())?.flatten() {
        let alvo = para.join(e.file_name());
        let ft = e.file_type().map_err(|e| e.to_string())?;
        if ft.is_dir() {
            copiar_pasta(&e.path(), &alvo)?;
        } else if ft.is_symlink() {
            let l = std::fs::read_link(e.path()).map_err(|e| e.to_string())?;
            let _ = std::fs::remove_file(&alvo);
            std::os::unix::fs::symlink(l, &alvo).map_err(|e| e.to_string())?;
        } else {
            std::fs::copy(e.path(), &alvo).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn preparar(c: &Conf) -> Result<(), String> {
    if eh_root() {
        return Err("rode como usuário normal: o xbps-src não compila como root".into());
    }
    let vp = &c.void_packages;
    if !vp.join("xbps-src").exists() {
        eprintln!(":: baixando o void-packages (só o último commit)");
        sh(Command::new("git").args(["clone", "-q", "--depth", "1", &c.void_packages_url]).arg(vp))?;
    }
    let conf = vp.join("etc/conf");
    let atual = std::fs::read_to_string(&conf).unwrap_or_default();
    if c.perfil_nula && c.patch_nula.exists() && !atual.contains("XBPS_NULA=") {
        eprintln!(":: ligando o perfil Nula ({})", c.patch_nula.display());
        sh(Command::new("git").arg("-C").arg(vp).arg("apply").arg(&c.patch_nula))?;
        let mut s = atual.clone();
        s.push_str("\n# acervo: perfil Nula\nXBPS_NULA=yes\nXBPS_NULA_NIVEL=x86-64-v3\nXBPS_NULA_PGO=yes\nXBPS_NULA_BOLT=yes\n");
        std::fs::write(&conf, s).map_err(|e| e.to_string())?;
    }
    if !vp.join("masterdir-x86_64").exists() && !vp.join("masterdir").exists() {
        eprintln!(":: montando o masterdir (binary-bootstrap)");
        sh(Command::new(vp.join("xbps-src")).current_dir(vp).arg("binary-bootstrap"))?;
    }
    eprintln!(":: void-packages pronto em {}", vp.display());
    Ok(())
}

fn lista_copiados(c: &Conf) -> Vec<String> {
    std::fs::read_to_string(c.void_packages.join(".acervo-copiados"))
        .map(|s| s.lines().map(String::from).collect())
        .unwrap_or_default()
}

fn compilar_e_instalar(c: &Conf, nomes: &[String], sim: bool, sobrescrever: bool, so_compilar: bool) -> Result<(), String> {
    if eh_root() {
        return Err("rode o acervo como usuário normal; ele só pede root (sudo/doas) na hora de instalar".into());
    }
    let a = Acervo::abrir(c)?;
    let vp = &c.void_packages;
    if !vp.join("xbps-src").exists() {
        preparar(c)?;
    }
    let mut copiados = lista_copiados(c);

    // 1. o que precisa vir do Acervo
    let mut todos = Vec::new();
    for n in nomes {
        if a.template(n).is_none() {
            if vp.join("srcpkgs").join(n).exists() {
                return Err(format!("`{n}` não está no Acervo, mas está no Void oficial: use `xbps-install {n}`"));
            }
            return Err(format!("`{n}` não está no Acervo (rode `acervo sincronizar`?)"));
        }
        fecho(&a, vp, &copiados, n, &mut todos)?;
    }
    for n in &todos {
        if vp.join("srcpkgs").join(n).exists() && !copiados.contains(n) && !sobrescrever {
            return Err(format!("`{n}` existe no Void oficial e no Acervo. Use o oficial, ou --sobrescrever se tiver certeza"));
        }
    }
    if todos.len() > nomes.len() {
        eprintln!(":: também vem do Acervo (dependência): {}", todos.iter().filter(|x| !nomes.contains(x)).cloned().collect::<Vec<_>>().join(" "));
    }

    // 2. revisão de cada um
    for n in &todos {
        if !revisar(c, &a, n, sim)? {
            return Err("cancelado".into());
        }
    }

    // 3. copia pro void-packages
    for n in &todos {
        let destino = vp.join("srcpkgs").join(n);
        let _ = std::fs::remove_dir_all(&destino);
        copiar_pasta(&a.dir.join("srcpkgs").join(n), &destino)?;
        if !copiados.contains(n) {
            copiados.push(n.clone());
        }
        for s in a.subpacotes(n) {
            let l = vp.join("srcpkgs").join(&s);
            let _ = std::fs::remove_file(&l);
            std::os::unix::fs::symlink(n, &l).map_err(|e| e.to_string())?;
            if !copiados.contains(&s) {
                copiados.push(s);
            }
        }
    }
    std::fs::write(vp.join(".acervo-copiados"), copiados.join("\n") + "\n").map_err(|e| e.to_string())?;

    // 4. compila (como usuário, no chroot do xbps-src); os pacotes vão pra hostdir/binpkgs/acervo
    for n in nomes {
        eprintln!("\n\x1b[1m:: compilando {n}\x1b[0m");
        sh(Command::new(vp.join("xbps-src")).current_dir(vp).args(["-r", "acervo", "pkg", n]))?;
    }

    // 5. ponto de volta + instala
    let repo = vp.join("hostdir/binpkgs/acervo");
    if so_compilar {
        eprintln!("\n:: compilado; pra instalar depois: xbps-install -R {} {}", repo.display(), nomes.join(" "));
        return Ok(());
    }
    let mut cmd = c.elevar.clone();
    if c.volta && existe_cmd("volta") {
        let mut v = cmd.clone();
        v.push("volta".into());
        if let Some(r) = &c.raiz {
            v.extend(["--raiz".into(), r.clone()]);
        }
        v.extend(["auto".into(), format!("acervo: {}", nomes.join(" "))]);
        if let Some((p, r)) = v.split_first() {
            if let Err(e) = sh(Command::new(p).args(r)) {
                eprintln!("aviso: não criei ponto de volta ({e})");
            }
        }
        cmd.extend(["env".into(), "NULA_VOLTA=0".into()]);
    }
    cmd.push("xbps-install".into());
    if let Some(r) = &c.raiz {
        cmd.extend(["-r".into(), r.clone()]);
    }
    cmd.extend(["-y".into(), "-R".into(), repo.display().to_string()]);
    if repo.join("nonfree").is_dir() {
        cmd.extend(["-R".into(), repo.join("nonfree").display().to_string()]);
    }
    cmd.extend(nomes.iter().cloned());
    eprintln!("\n\x1b[1m:: instalando: {}\x1b[0m", cmd.join(" "));
    let (p, r) = cmd.split_first().ok_or("sem comando")?;
    sh(Command::new(p).args(r))?;

    // 6. guarda o commit revisado/instalado
    let mut est = ler_estado(c);
    for n in &todos {
        est.insert(n.clone(), a.commit(n));
    }
    gravar_estado(c, &est)?;
    eprintln!(":: pronto");
    Ok(())
}

fn atualizar(c: &Conf, sim: bool) -> Result<(), String> {
    sincronizar(c)?;
    let a = Acervo::abrir(c)?;
    let est = ler_estado(c);
    let mut fila = Vec::new();
    for n in est.keys() {
        let Some(t) = a.template(n) else {
            eprintln!("aviso: {n} saiu do Acervo (continua instalado)");
            continue;
        };
        match versao_instalada(c, n) {
            Some(v) if template::cmpver(&t.versao(), &v) > 0 => {
                eprintln!("   {n}: {v} -> {}", t.versao());
                fila.push(n.clone());
            }
            Some(_) => {}
            None => eprintln!("   {n}: não está instalado (removido fora do acervo?)"),
        }
    }
    if fila.is_empty() {
        eprintln!(":: tudo em dia no Acervo");
        return Ok(());
    }
    compilar_e_instalar(c, &fila, sim, false, false)
}

fn remover(c: &Conf, nomes: &[String]) -> Result<(), String> {
    let mut cmd = c.elevar.clone();
    cmd.push("xbps-remove".into());
    if let Some(r) = &c.raiz {
        cmd.extend(["-r".into(), r.clone()]);
    }
    cmd.push("-Ry".into());
    cmd.extend(nomes.iter().cloned());
    let (p, r) = cmd.split_first().ok_or("sem comando")?;
    sh(Command::new(p).args(r))?;
    let mut est = ler_estado(c);
    for n in nomes {
        est.remove(n);
    }
    gravar_estado(c, &est)
}

fn cmd_verificar(pastas: &[String]) -> Result<bool, String> {
    let mut ok = true;
    for p in pastas {
        let p = Path::new(p);
        let p = if p.file_name().map_or(false, |n| n == "template") { p.parent().unwrap_or(p) } else { p };
        let (t, achados) = verificar::verificar_pasta(p)?;
        let erros = achados.iter().filter(|x| x.nivel == Nivel::Erro).count();
        let marca = if erros > 0 { "\x1b[31mREPROVADO\x1b[0m" } else { "\x1b[32mok\x1b[0m" };
        eprintln!("{} {}: {marca}", t.get("pkgname"), t.versao());
        verificar::imprimir(&achados);
        ok &= erros == 0;
    }
    Ok(ok)
}

fn cmd_aur(alvo: &str, saida_dir: Option<&str>, c: &Conf) -> Result<(), String> {
    let pasta = if Path::new(alvo).join("PKGBUILD").exists() {
        PathBuf::from(alvo)
    } else {
        if !alvo.chars().all(|ch| ch.is_ascii_alphanumeric() || "@._+-".contains(ch)) {
            return Err("nome de pacote do AUR inválido".into());
        }
        let d = c.cache.join("aur").join(alvo);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.parent().unwrap()).map_err(|e| e.to_string())?;
        eprintln!(":: baixando {alvo} do AUR (git, só leitura; nada do PKGBUILD é executado)");
        sh(Command::new("git").args(["clone", "-q", "--depth", "1", &format!("https://aur.archlinux.org/{alvo}.git")]).arg(&d))?;
        if !d.join("PKGBUILD").exists() {
            return Err(format!("`{alvo}` não existe no AUR"));
        }
        d
    };
    let mut conv = aur::converter(&pasta)?;
    if let Some(b) = &conv.bloqueio {
        return Err(format!("não dá pra converter: {b}"));
    }
    // com o void-packages baixado, confere se o pacote já existe e se as deps têm esse nome no Void
    let srcpkgs = c.void_packages.join("srcpkgs");
    if srcpkgs.is_dir() {
        // o Void às vezes usa maiúsculas (LACT, MangoHud): compara sem diferenciar
        let minusc = conv.nome.to_lowercase();
        let oficial = std::fs::read_dir(&srcpkgs)
            .ok()
            .and_then(|r| r.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).find(|n| n.to_lowercase() == minusc));
        if let Some(o) = oficial {
            eprintln!("\x1b[36mnota:\x1b[0m `{}` já existe no Void oficial como `{o}`: `xbps-install {o}` resolve sem compilar nada", conv.nome);
        }
        let t = Template::ler(&conv.template);
        let faltam: Vec<String> = t.deps().into_iter().filter(|d| srcpkgs.join(d).symlink_metadata().is_err()).collect();
        if !faltam.is_empty() {
            conv.revisar.push(format!("estes nomes não existem no void-packages: {} (nome diferente no Void, ou vai precisar entrar no Acervo também)", faltam.join(", ")));
        }
    } else {
        conv.revisar.push("sem void-packages baixado não conferi os nomes das dependências (rode `acervo preparar`)".into());
    }
    let base = PathBuf::from(saida_dir.unwrap_or(".")).join("srcpkgs").join(&conv.nome);
    std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    std::fs::write(base.join("template"), &conv.template).map_err(|e| e.to_string())?;
    for (rel, dados) in &conv.arquivos {
        let p = base.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&p, dados).map_err(|e| e.to_string())?;
        if rel.ends_with("/run") {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755));
        }
    }
    eprintln!(":: template em {}", base.display());
    for f in &conv.feito {
        eprintln!("   \x1b[32mfeito\x1b[0m {f}");
    }
    for r in &conv.revisar {
        eprintln!("   \x1b[33mREVISAR\x1b[0m {r}");
    }
    eprintln!(":: depois de revisar: `acervo verificar {}` e mande pro Acervo (veja ENVIAR.md)", base.display());
    Ok(())
}

fn lista(c: &Conf) {
    for (n, co) in ler_estado(c) {
        let v = versao_instalada(c, &n).unwrap_or_else(|| "?".into());
        println!("{n} {v} (revisado no commit {})", &co[..co.len().min(8)]);
    }
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let tira = |args: &mut Vec<String>, f: &str| -> bool {
        let tinha = args.iter().any(|a| a == f);
        args.retain(|a| a != f);
        tinha
    };
    let sim = tira(&mut args, "--sim") || tira(&mut args, "--noconfirm");
    let sobrescrever = tira(&mut args, "--sobrescrever");
    let so_compilar = tira(&mut args, "--so-compilar");
    let mut saida_dir = None;
    if let Some(i) = args.iter().position(|a| a == "--saida") {
        if i + 1 < args.len() {
            saida_dir = Some(args.remove(i + 1));
        }
        args.remove(i);
    }
    let c = ler_conf();
    if args.is_empty() {
        eprint!("{AJUDA}");
        return ExitCode::from(1);
    }
    let cmd = args.remove(0);
    let r: Result<(), String> = match cmd.as_str() {
        "sincronizar" | "-Sy" => sincronizar(&c),
        "buscar" | "-Ss" => buscar(&c, &args),
        "info" | "-Si" => args.first().ok_or("qual pacote?".to_string()).and_then(|n| info(&c, n)),
        "ver" | "-G" | "-Gp" => args.first().ok_or("qual pacote?".to_string()).and_then(|n| ver(&c, n)),
        "instalar" | "-S" => compilar_e_instalar(&c, &args, sim, sobrescrever, so_compilar),
        "-Sys" | "-Syi" => sincronizar(&c).and_then(|_| compilar_e_instalar(&c, &args, sim, sobrescrever, so_compilar)),
        "atualizar" | "-Syu" | "-Su" => atualizar(&c, sim),
        "remover" | "-R" | "-Rs" => remover(&c, &args),
        "verificar" => match cmd_verificar(&args) {
            Ok(true) => Ok(()),
            Ok(false) => return ExitCode::from(2),
            Err(e) => Err(e),
        },
        "aur" => args.first().ok_or("qual pacote do AUR?".to_string()).and_then(|n| cmd_aur(n, saida_dir.as_deref(), &c)),
        "preparar" => preparar(&c),
        "lista" | "-Qm" => {
            lista(&c);
            Ok(())
        }
        "ajuda" | "-h" | "--help" => {
            print!("{AJUDA}");
            Ok(())
        }
        "--versao" | "-V" => {
            println!("acervo {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        // estilo yay: `acervo nome` = buscar
        _ => buscar(&c, &std::iter::once(cmd.clone()).chain(args.iter().cloned()).collect::<Vec<_>>()),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("\x1b[31macervo:\x1b[0m {e}");
            ExitCode::from(1)
        }
    }
}
