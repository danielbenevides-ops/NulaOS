//! Conversão de PKGBUILD (AUR/Arch) pra template do xbps-src.
//!
//! Sem rodar bash: os metadados vêm do `.SRCINFO` (que é texto estático) e,
//! se ele não existir, das atribuições simples do PKGBUILD. As funções
//! build()/package() são traduzidas linha a linha e marcadas com REVISAR
//! sempre que a tradução não é garantida.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

pub struct Conversao {
    pub nome: String,
    pub template: String,
    /// (caminho relativo dentro de srcpkgs/<nome>/, conteúdo)
    pub arquivos: Vec<(String, Vec<u8>)>,
    pub revisar: Vec<String>,
    pub feito: Vec<String>,
    /// pacote que não dá pra converter (ex.: -git sem versão fixa)
    pub bloqueio: Option<String>,
}

type Campos = BTreeMap<String, Vec<String>>;

/// Lê .SRCINFO: devolve (campos do pkgbase + do primeiro pkgname, lista de pkgnames)
pub fn ler_srcinfo(texto: &str) -> (Campos, Vec<String>) {
    let mut base: Campos = BTreeMap::new();
    let mut nomes = Vec::new();
    let mut secao = 0; // 0 = pkgbase, 1 = primeiro pkgname, 2 = outros
    for l in texto.lines() {
        let l = l.trim();
        let Some((k, v)) = l.split_once(" = ") else { continue };
        let (k, v) = (k.trim(), v.trim());
        if k == "pkgname" {
            nomes.push(v.to_string());
            secao = if nomes.len() == 1 { 1 } else { 2 };
            continue;
        }
        if k == "pkgbase" {
            secao = 0;
        }
        if secao == 2 {
            continue;
        }
        if secao == 1 {
            // dentro do pacote, um campo substitui o do pkgbase
            if !base.contains_key(&format!("@{k}")) {
                base.insert(format!("@{k}"), vec![]);
                base.insert(k.to_string(), vec![]);
            }
        }
        base.entry(k.to_string()).or_default().push(v.to_string());
    }
    base.retain(|k, _| !k.starts_with('@'));
    (base, nomes)
}

/// Sem .SRCINFO: pega as atribuições simples do PKGBUILD (escalares e arrays).
pub fn ler_pkgbuild_campos(texto: &str) -> (Campos, Vec<String>) {
    let mut c: Campos = BTreeMap::new();
    let mut esc: BTreeMap<String, String> = BTreeMap::new();
    let linhas: Vec<&str> = texto.lines().collect();
    let mut i = 0;
    let mut prof = 0i32;
    while i < linhas.len() {
        let l = linhas[i].trim();
        i += 1;
        if prof > 0 || l.contains("() {") || l.ends_with("()") {
            prof += l.matches('{').count() as i32 - l.matches('}').count() as i32;
            continue;
        }
        if l.starts_with('#') {
            continue;
        }
        let Some((k, v)) = l.split_once('=') else { continue };
        let k = k.trim_end_matches('+');
        if !k.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_') || k.is_empty() {
            continue;
        }
        let mut v = v.to_string();
        if v.starts_with('(') {
            while !fecha_array(&v) && i < linhas.len() {
                v.push(' ');
                v.push_str(linhas[i].trim());
                i += 1;
            }
            let dentro = v.trim_start_matches('(');
            let dentro = &dentro[..dentro.rfind(')').unwrap_or(dentro.len())];
            let itens: Vec<String> = palavras(dentro).into_iter().map(|w| crate::template::expandir(&w, &esc)).collect();
            c.insert(k.to_string(), itens);
        } else {
            let w = palavras(&v).into_iter().next().unwrap_or_default();
            let w = crate::template::expandir(&w, &esc);
            esc.insert(k.to_string(), w.clone());
            c.insert(k.to_string(), vec![w]);
        }
    }
    let nomes = c.get("pkgname").cloned().unwrap_or_default();
    (c, nomes)
}

fn fecha_array(v: &str) -> bool {
    let mut aspa: Option<char> = None;
    for ch in v.chars().skip(1) {
        match (aspa, ch) {
            (None, '"' | '\'') => aspa = Some(ch),
            (Some(a), x) if a == x => aspa = None,
            (None, ')') => return true,
            _ => {}
        }
    }
    false
}

/// Separa palavras de shell com aspas simples/duplas; ignora comentários.
fn palavras(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut aspa: Option<char> = None;
    let mut tem = false;
    for ch in s.chars() {
        match aspa {
            Some(a) if ch == a => aspa = None,
            Some(_) => cur.push(ch),
            None => match ch {
                '"' | '\'' => {
                    aspa = Some(ch);
                    tem = true;
                }
                '#' if cur.is_empty() && !tem => break,
                c if c.is_whitespace() => {
                    if tem || !cur.is_empty() {
                        out.push(std::mem::take(&mut cur));
                        tem = false;
                    }
                }
                c => cur.push(c),
            },
        }
    }
    if tem || !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Corpo de uma função do PKGBUILD (sem a linha do nome nem a chave final).
pub fn corpo_funcao(texto: &str, nome: &str) -> Option<Vec<String>> {
    let linhas: Vec<&str> = texto.lines().collect();
    let ini = linhas.iter().position(|l| {
        let t = l.trim_start();
        t.starts_with(&format!("{nome}()")) || t.starts_with(&format!("{nome} ()"))
    })?;
    let mut prof = linhas[ini].matches('{').count() as i32 - linhas[ini].matches('}').count() as i32;
    let mut corpo = Vec::new();
    let mut i = ini + 1;
    if prof == 0 {
        // "build()" e "{" na linha de baixo
        if i < linhas.len() && linhas[i].trim() == "{" {
            prof = 1;
            i += 1;
        }
    }
    while i < linhas.len() {
        let l = linhas[i];
        prof += l.matches('{').count() as i32 - l.matches('}').count() as i32;
        if prof <= 0 {
            break;
        }
        corpo.push(l.to_string());
        i += 1;
    }
    Some(corpo)
}

// ---------------------------------------------------------------- dependências

/// (nome no Arch, nome no Void, é biblioteca?)
const MAPA: &[(&str, &str, bool)] = &[
    ("gtk3", "gtk+3", true), ("gtk2", "gtk+", true), ("gtk4", "gtk4", true), ("libadwaita", "libadwaita", true),
    ("glib2", "glib", true), ("qt5-base", "qt5", true), ("qt6-base", "qt6-base", true), ("qt5-tools", "qt5-tools", false),
    ("qt6-tools", "qt6-tools", false), ("qt6-declarative", "qt6-declarative", true), ("qt5-declarative", "qt5-declarative", true),
    ("sdl2", "SDL2", true), ("sdl3", "SDL3", true), ("sdl2_image", "SDL2_image", true), ("sdl2_mixer", "SDL2_mixer", true),
    ("libx11", "libX11", true), ("libxrandr", "libXrandr", true), ("libxcursor", "libXcursor", true), ("libxi", "libXi", true),
    ("libxext", "libXext", true), ("libxinerama", "libXinerama", true), ("libxcomposite", "libXcomposite", true),
    ("libxdamage", "libXdamage", true), ("libxfixes", "libXfixes", true), ("libxrender", "libXrender", true),
    ("libxtst", "libXtst", true), ("libxss", "libXScrnSaver", true), ("libxkbcommon", "libxkbcommon", true), ("libxcb", "libxcb", true),
    ("vulkan-icd-loader", "vulkan-loader", true), ("vulkan-headers", "Vulkan-Headers", false), ("mesa", "mesa", true),
    ("libglvnd", "libglvnd", true), ("libdrm", "libdrm", true), ("wayland", "wayland", true), ("wayland-protocols", "wayland-protocols", false),
    ("libpulse", "pulseaudio", true), ("alsa-lib", "alsa-lib", true), ("pipewire", "pipewire", true), ("ffmpeg", "ffmpeg", true),
    ("openssl", "openssl", true), ("zlib", "zlib", true), ("curl", "libcurl", true), ("dbus", "dbus", true), ("libusb", "libusb", true),
    ("hidapi", "hidapi", true), ("libinput", "libinput", true), ("systemd-libs", "libudev", true), ("libudev", "libudev", true),
    ("fontconfig", "fontconfig", true), ("freetype2", "freetype", true), ("harfbuzz", "harfbuzz", true), ("cairo", "cairo", true),
    ("pango", "pango", true), ("gdk-pixbuf2", "gdk-pixbuf", true), ("json-glib", "json-glib", true), ("libsoup3", "libsoup3", true),
    ("libnotify", "libnotify", true), ("libsecret", "libsecret", true), ("nss", "nss", true), ("at-spi2-core", "at-spi2-core", true),
    ("lua", "lua54", true), ("luajit", "LuaJIT", true), ("fmt", "fmt", true), ("spdlog", "spdlog", true), ("boost", "boost", false),
    ("boost-libs", "boost", true), ("libevdev", "libevdev", true), ("libarchive", "libarchive", true), ("libgee", "libgee", true),
    ("botan", "botan", true), ("polkit", "polkit", true), ("libcups", "cups", true), ("procps-ng", "procps-ng", false), ("which", "which", false), ("dbus-glib", "dbus-glib", true), ("xz", "liblzma", true), ("zstd", "libzstd", true),
    // ferramentas (vão pra hostmakedepends)
    ("cargo", "cargo", false), ("rust", "cargo", false), ("meson", "meson", false), ("ninja", "ninja", false), ("cmake", "cmake", false),
    ("pkgconf", "pkg-config", false), ("pkg-config", "pkg-config", false), ("go", "go", false), ("git", "git", false),
    ("python", "python3", false), ("python-build", "python3-build", false), ("python-installer", "python3-installer", false),
    ("python-wheel", "python3-wheel", false), ("python-setuptools", "python3-setuptools", false), ("nodejs", "nodejs", false),
    ("npm", "nodejs", false), ("yarn", "yarn", false), ("clang", "clang", false), ("llvm", "llvm", false), ("gettext", "gettext", false),
    ("scdoc", "scdoc", false), ("help2man", "help2man", false), ("vala", "vala", false), ("blueprint-compiler", "blueprint-compiler", false),
    ("desktop-file-utils", "desktop-file-utils", false), ("appstream", "AppStream", false), ("glslang", "glslang", false),
    ("nasm", "nasm", false), ("yasm", "yasm", false), ("gcc", "gcc", false), ("make", "make", false), ("hwdata", "hwids", false),
    ("xdg-utils", "xdg-utils", false), ("hicolor-icon-theme", "hicolor-icon-theme", false), ("gamemode", "gamemode", false),
    ("mangohud", "MangoHud", false), ("vulkan-tools", "Vulkan-Tools", false), ("mesa-utils", "glxinfo", false),
];

/// Dependências que o Void já garante ou que não existem nele.
const IGNORAR: &[&str] = &["gcc", "make", "binutils", "pkgconf-pkg-config", "glibc", "gcc-libs", "bash", "sh", "coreutils", "filesystem", "base-devel", "systemd", "awk", "grep", "sed", "findutils", "tar", "gzip"];

pub enum Dep {
    Ignorar,
    Ferramenta(String),
    Biblioteca(String),
    Outra(String),
}

pub fn mapear_dep(arch: &str) -> Dep {
    let nome = crate::template::nome_dep(arch);
    let nome = nome.trim_end_matches(">").to_string();
    if IGNORAR.contains(&nome.as_str()) {
        return Dep::Ignorar;
    }
    if let Some((_, v, lib)) = MAPA.iter().find(|(a, _, _)| *a == nome) {
        return if *lib { Dep::Biblioteca(v.to_string()) } else { Dep::Ferramenta(v.to_string()) };
    }
    if let Some(r) = nome.strip_prefix("python-") {
        return Dep::Outra(format!("python3-{r}"));
    }
    if nome.starts_with("lib") {
        return Dep::Biblioteca(nome);
    }
    Dep::Outra(nome)
}

fn licenca(l: &str) -> String {
    match l {
        "GPL" | "GPL2" => "GPL-2.0-or-later".into(),
        "GPL3" => "GPL-3.0-or-later".into(),
        "LGPL" | "LGPL2.1" => "LGPL-2.1-or-later".into(),
        "LGPL3" => "LGPL-3.0-or-later".into(),
        "AGPL3" => "AGPL-3.0-or-later".into(),
        "MPL2" => "MPL-2.0".into(),
        "APACHE" | "Apache" => "Apache-2.0".into(),
        "BSD" => "BSD-3-Clause".into(),
        "ZLIB" => "Zlib".into(),
        x if x.starts_with("custom:") => x.to_string(),
        x if x.starts_with("LicenseRef-") => format!("custom:{}", &x[11..]),
        "custom" => "custom:Proprietary".into(),
        x => x.to_string(),
    }
}

// ---------------------------------------------------------------- tradução de shell

fn traduz_vars(l: &str) -> String {
    let mut s = l.to_string();
    for (a, b) in [
        ("${pkgdir}", "${DESTDIR}"), ("$pkgdir", "${DESTDIR}"), ("${pkgver}", "${version}"), ("$pkgver", "${version}"),
        ("${pkgrel}", "${revision}"), ("$pkgrel", "${revision}"), ("${pkgbase}", "${pkgname}"), ("$pkgbase", "${pkgname}"),
        ("${CARCH}", "${XBPS_TARGET_MACHINE}"), ("$CARCH", "${XBPS_TARGET_MACHINE}"), ("$pkgname", "${pkgname}"),
    ] {
        s = s.replace(a, b);
    }
    s.replace("${${", "${")
}

/// Linha "cd" pra pasta do código (o xbps-src já começa dentro dela).
fn cd_pra_raiz(l: &str) -> bool {
    let t = l.trim();
    let Some(alvo) = t.strip_prefix("cd ") else { return false };
    let alvo = alvo.trim().trim_matches('"').trim_matches('\'');
    let alvo = alvo.trim_start_matches("${srcdir}").trim_start_matches("$srcdir").trim_start_matches('/');
    !alvo.is_empty() && !alvo.contains('/') && alvo != ".." && !alvo.starts_with("build")
}

/// Linhas que o build_style escolhido já faz sozinho.
fn linha_padrao(l: &str, estilo: &str) -> bool {
    let t = l.trim();
    if t.is_empty() || t.starts_with('#') || cd_pra_raiz(t) {
        return true;
    }
    if t.starts_with("export CARGO_HOME") || t.starts_with("export RUSTUP_TOOLCHAIN") || t.starts_with("export CARGO_TARGET_DIR") || t.starts_with("cargo fetch") {
        return true;
    }
    match estilo {
        "cargo" => {
            (t.starts_with("cargo build") || t.starts_with("cargo test"))
                && t.split_whitespace().skip(2).all(|a| matches!(a, "--release" | "--frozen" | "--locked" | "--all-features" | "--offline"))
        }
        "meson" => t.starts_with("arch-meson") || t.starts_with("meson setup") || t.starts_with("meson compile") || t.starts_with("meson install") || t.starts_with("meson test") || t.contains("ninja -C") || t.starts_with("meson ") && t.contains("build"),
        "cmake" => t.starts_with("cmake -B") || t.starts_with("cmake --build") || t.starts_with("cmake --install") || t.contains("cmake --install") || t.starts_with("-D") || t.starts_with("-S") || t.starts_with("-B") || t.starts_with("-G"),
        "gnu-configure" => t.starts_with("./configure") || t.starts_with("--") || t == "make" || t.contains("make DESTDIR") || t.starts_with("make check"),
        "gnu-makefile" => t == "make" || t.contains("make DESTDIR") || t.starts_with("make check"),
        "python3-pep517" => t.contains("python -m build") || t.contains("python -m installer") || t.contains("python -m pytest"),
        _ => false,
    }
}

fn traduz_linha(l: &str, estilo: &str, rev: &mut Vec<String>) -> Option<String> {
    let t = l.trim();
    if cd_pra_raiz(t) || t.starts_with("export CARGO_HOME") || t.starts_with("export RUSTUP_TOOLCHAIN") || t.starts_with("export CARGO_TARGET_DIR") || t.starts_with("cargo fetch") {
        return None;
    }
    if t.starts_with("pkgdesc+=") || t.starts_with("provides=") || t.starts_with("conflicts=") || t.starts_with("depends+=") || t.starts_with("replaces=") {
        return None;
    }
    // aplicar patch: o xbps-src aplica tudo que estiver em patches/
    if (t.starts_with("patch ") || t.contains("| patch ")) && (t.contains(".patch") || t.contains(".diff")) {
        return None;
    }
    if t.is_empty() {
        return Some(String::new());
    }
    let indent: String = l.chars().take_while(|c| c.is_whitespace()).collect();
    let indent = if indent.is_empty() { "\t".to_string() } else { indent.replace("  ", "\t") };
    if t.contains("/usr/share/licenses/") && t.starts_with("install") {
        if let Some(arq) = t.split_whitespace().skip(1).find(|w| !w.starts_with('-') && !w.contains("/usr/share/licenses")) {
            return Some(format!("{indent}vlicense {}", traduz_vars(arq)));
        }
    }
    if t.contains("systemd/system") || t.contains("systemd/user") {
        rev.push(format!("linha de serviço systemd removida: `{t}` (o NulaOS usa runit)"));
        return None;
    }
    let mut s = traduz_vars(t);
    if s.contains("$srcdir") || s.contains("${srcdir}") {
        s = s.replace("${srcdir}", "${wrksrc}").replace("$srcdir", "${wrksrc}");
        s.push_str(" # REVISAR: era $srcdir");
        rev.push(format!("$srcdir virou ${{wrksrc}} em `{t}`"));
    }
    if s.starts_with("arch-meson") {
        s = s.replacen("arch-meson", "meson setup --prefix=/usr --buildtype=plain", 1);
    }
    if s.starts_with("python -m") || s.contains(" python -m") {
        s = s.replace("python -m", "python3 -m");
    }
    if estilo == "cargo" || s.starts_with("cargo build") {
        if s.starts_with("cargo build") || s.starts_with("cargo test") {
            s = s.replace("--frozen", "--locked");
            if !s.contains("--target") {
                s = s.replacen("cargo build", "cargo build --target ${RUST_TARGET}", 1);
                s = s.replacen("cargo test", "cargo test --target ${RUST_TARGET}", 1);
            }
        }
        s = s.replace("target/release", "target/${RUST_TARGET}/release");
    }
    Some(format!("{indent}{s}"))
}

fn detecta_estilo(build: &str, mk: &[String]) -> &'static str {
    if build.contains("cargo build") || (build.is_empty() && mk.iter().any(|m| m == "cargo" || m == "rust")) {
        "cargo"
    } else if build.contains("meson") {
        "meson"
    } else if build.contains("cmake") {
        "cmake"
    } else if build.contains("./configure") {
        "gnu-configure"
    } else if build.contains("go build") {
        "go"
    } else if build.contains("python -m build") {
        "python3-pep517"
    } else if build.contains("make") {
        "gnu-makefile"
    } else {
        ""
    }
}

/// Serviço systemd simples -> pasta runit (run com exec).
pub fn servico_runit(service: &str) -> Option<String> {
    let mut exec = None;
    let mut user = None;
    for l in service.lines() {
        let l = l.trim();
        if let Some(v) = l.strip_prefix("ExecStart=") {
            exec = Some(v.trim_start_matches(['-', '@', '+', '!']).to_string());
        } else if let Some(v) = l.strip_prefix("User=") {
            user = Some(v.to_string());
        }
    }
    let exec = exec?;
    let cmd = match user {
        Some(u) => format!("exec chpst -u {u} {exec}"),
        None => format!("exec {exec}"),
    };
    Some(format!("#!/bin/sh\n# convertido do .service pelo acervo\nexec 2>&1\n{cmd}\n"))
}

// ---------------------------------------------------------------- conversão

pub fn converter(pasta: &Path) -> Result<Conversao, String> {
    let pkgbuild = std::fs::read_to_string(pasta.join("PKGBUILD")).map_err(|e| format!("sem PKGBUILD em {}: {e}", pasta.display()))?;
    let (c, nomes) = match std::fs::read_to_string(pasta.join(".SRCINFO")) {
        Ok(s) => ler_srcinfo(&s),
        Err(_) => ler_pkgbuild_campos(&pkgbuild),
    };
    let um = |k: &str| c.get(k).and_then(|v| v.first()).cloned().unwrap_or_default();
    let lista = |k: &str| -> Vec<String> {
        let mut v = c.get(k).cloned().unwrap_or_default();
        v.extend(c.get(&format!("{k}_x86_64")).cloned().unwrap_or_default());
        v
    };
    let nome = nomes.first().cloned().unwrap_or_else(|| um("pkgbase"));
    let mut rev = Vec::new();
    let mut feito = Vec::new();
    let mut arquivos = Vec::new();
    let mut bloqueio = None;

    if nomes.len() > 1 {
        rev.push(format!("PKGBUILD dividido em {} pacotes; converti só `{nome}`. Os outros ({}) podem virar subpacotes", nomes.len(), nomes[1..].join(", ")));
    }
    let versao = um("pkgver");
    if versao.is_empty() {
        return Err("PKGBUILD sem pkgver".into());
    }
    let mut versao_void = versao.replace(['-', ':'], ".");
    if versao_void.contains('_') {
        versao_void = versao_void.replace('_', ".");
        rev.push(format!("versão `{versao}` tinha _; virou `{versao_void}`"));
    }
    if um("epoch") != "" {
        rev.push("tinha epoch; o xbps não tem, foi ignorado".into());
    }

    // fontes
    let fontes = lista("source");
    let sums = lista("sha256sums");
    let mut distfiles = Vec::new();
    let mut checksums = Vec::new();
    let mut servicos = Vec::new();
    for (i, f) in fontes.iter().enumerate() {
        let (renome, url) = match f.split_once("::") {
            Some((a, b)) => (Some(a.to_string()), b.to_string()),
            None => (None, f.clone()),
        };
        let sum = sums.get(i).cloned().unwrap_or_default();
        if let Some(git) = url.strip_prefix("git+") {
            let (repo, frag) = git.split_once('#').unwrap_or((git, ""));
            let repo = repo.trim_end_matches(".git").trim_end_matches('/');
            let gh = repo.strip_prefix("https://github.com/");
            match (gh, frag.split_once('=')) {
                (Some(_), Some(("tag", tag))) => {
                    let tag = tag.replace(&versao, "${version}");
                    distfiles.push(format!("{repo}/archive/refs/tags/{tag}.tar.gz"));
                    checksums.push(String::new());
                    feito.push("fonte git com tag virou tarball do GitHub".into());
                }
                (Some(_), Some(("commit", co))) => {
                    distfiles.push(format!("{repo}/archive/{co}.tar.gz"));
                    checksums.push(String::new());
                    feito.push("fonte git com commit virou tarball do GitHub".into());
                }
                (_, None) | (_, Some(("branch", _))) => {
                    bloqueio = Some(format!("a fonte `{url}` é git sem versão fixa (pacote -git); o xbps-src precisa de versão e checksum fixos"));
                }
                _ => {
                    distfiles.push(format!("{url} # REVISAR: fonte git fora do GitHub"));
                    checksums.push(String::new());
                    rev.push(format!("fonte git fora do GitHub: `{url}`, troque por um tarball"));
                }
            }
            continue;
        }
        if url.contains("://") {
            let mut u = url.replace(&versao, "${version}");
            if let Some(r) = renome {
                u = format!("{u}>{}", r.replace(&versao, "${version}"));
            }
            distfiles.push(u);
            checksums.push(if sum.len() == 64 { sum } else { String::new() });
            continue;
        }
        // arquivo local do repositório AUR
        let p = pasta.join(&url);
        let Ok(dados) = std::fs::read(&p) else {
            rev.push(format!("arquivo local `{url}` não veio junto"));
            continue;
        };
        if url.ends_with(".patch") || url.ends_with(".diff") {
            arquivos.push((format!("patches/{url}"), dados));
            feito.push(format!("{url} foi pra patches/ (o xbps-src aplica sozinho)"));
        } else if url.ends_with(".service") {
            let svc = url.trim_end_matches(".service").to_string();
            match servico_runit(&String::from_utf8_lossy(&dados)) {
                Some(run) => {
                    arquivos.push((format!("files/{svc}/run"), run.into_bytes()));
                    servicos.push(svc.clone());
                    feito.push(format!("{url} (systemd) virou serviço runit files/{svc}/run"));
                }
                None => rev.push(format!("{url}: não achei ExecStart pra virar serviço runit")),
            }
        } else {
            arquivos.push((format!("files/{url}"), dados));
            rev.push(format!("arquivo local `{url}` foi pra files/; ajuste o caminho no do_install (${{FILESDIR}}/{url})"));
        }
    }
    if checksums.iter().any(|s| s.is_empty()) {
        rev.push("falta checksum de alguma fonte: rode `xgensum -i <pacote>` (ou baixe e rode sha256sum)".into());
    }
    if nome.ends_with("-bin") {
        rev.push("pacote -bin: baixa programa já compilado, então o perfil Nula (PGO/LTO) não se aplica".into());
    }

    // dependências
    let mut host = Vec::new();
    let mut mk = Vec::new();
    let mut deps = Vec::new();
    let mut libs_runtime = Vec::new();
    let empurra = |v: &mut Vec<String>, x: String| if !v.contains(&x) { v.push(x) };
    let makedeps = lista("makedepends");
    for d in &makedeps {
        match mapear_dep(d) {
            Dep::Ignorar => {}
            Dep::Ferramenta(x) | Dep::Outra(x) => empurra(&mut host, x),
            Dep::Biblioteca(x) => empurra(&mut mk, format!("{x}-devel")),
        }
    }
    for d in lista("depends") {
        match mapear_dep(&d) {
            Dep::Ignorar => {}
            Dep::Biblioteca(x) => {
                empurra(&mut mk, format!("{x}-devel"));
                if !libs_runtime.contains(&x) {
                    libs_runtime.push(x);
                }
            }
            Dep::Ferramenta(x) | Dep::Outra(x) => empurra(&mut deps, x),
        }
    }
    libs_runtime.dedup();
    if !libs_runtime.is_empty() {
        feito.push(format!("bibliotecas ({}) saíram de depends: o xbps-src acha elas sozinho pelos .so", libs_runtime.join(", ")));
    }
    for d in lista("optdepends") {
        rev.push(format!("dependência opcional não convertida: {d}"));
    }
    if lista("depends").iter().chain(makedeps.iter()).any(|d| d == "systemd" || d == "systemd-libs") {
        rev.push("depende de systemd; no NulaOS (runit + elogind) confira se ainda precisa".into());
    }

    // funções
    let build = corpo_funcao(&pkgbuild, "build").unwrap_or_default();
    let prepare = corpo_funcao(&pkgbuild, "prepare").unwrap_or_default();
    let package = corpo_funcao(&pkgbuild, &format!("package_{nome}"))
        .or_else(|| corpo_funcao(&pkgbuild, "package"))
        .unwrap_or_default();
    let estilo = detecta_estilo(&build.join("\n"), &makedeps);
    if estilo == "cargo" {
        empurra(&mut host, "cargo".into());
        empurra(&mut host, "pkg-config".into());
    }
    if estilo == "go" {
        rev.push("build_style=go precisa de go_import_path (ex.: github.com/dono/projeto)".into());
    }
    if build.join("\n").contains("npm") || build.join("\n").contains("electron") {
        rev.push("usa npm/electron: compila baixando pacotes da internet, costuma precisar de ajuste manual".into());
    }

    let mut funcoes = String::new();
    for (pk, corpo) in [("pre_configure", &prepare), ("do_build", &build), ("do_install", &package)] {
        if corpo.is_empty() {
            continue;
        }
        let so_padrao = !estilo.is_empty() && corpo.iter().all(|l| linha_padrao(l, estilo) || l.contains("/usr/share/licenses/"));
        let licencas: Vec<String> = corpo.iter().filter(|l| l.contains("/usr/share/licenses/")).filter_map(|l| traduz_linha(l, estilo, &mut rev)).collect();
        if so_padrao {
            if pk == "do_install" && !licencas.is_empty() {
                let _ = writeln!(funcoes, "\npost_install() {{\n{}\n}}", licencas.join("\n"));
            }
            feito.push(format!("{pk}: o build_style={estilo} já faz"));
            continue;
        }
        let linhas: Vec<String> = corpo.iter().filter_map(|l| traduz_linha(l, estilo, &mut rev)).collect();
        let linhas: Vec<String> = tira_vazias(linhas);
        if linhas.is_empty() {
            continue;
        }
        let _ = writeln!(funcoes, "\n{pk}() {{\n{}\n}}", linhas.join("\n"));
        rev.push(format!("{pk}() traduzido do PKGBUILD: leia antes de compilar"));
    }
    if !servicos.is_empty() {
        let vsv: Vec<String> = servicos.iter().map(|s| format!("\tvsv {s}")).collect();
        if funcoes.contains("post_install() {") {
            funcoes = funcoes.replacen("post_install() {\n", &format!("post_install() {{\n{}\n", vsv.join("\n")), 1);
        } else {
            let _ = writeln!(funcoes, "\npost_install() {{\n{}\n}}", vsv.join("\n"));
        }
    }
    if let Some(inst) = c.get("install").and_then(|v| v.first()) {
        let txt = std::fs::read_to_string(pasta.join(inst)).unwrap_or_default();
        rev.push(format!("tinha script de instalação `{inst}`: o Void usa INSTALL com outro formato, não converti{}", if txt.contains("systemctl") { " (ele chama systemctl)" } else { "" }));
    }

    let mut lic: Vec<String> = lista("license").iter().map(|l| licenca(l)).collect();
    lic.dedup();
    let mut desc = um("pkgdesc").trim().trim_end_matches('.').to_string();
    if desc.chars().count() > 72 {
        desc = desc.chars().take(72).collect();
        rev.push("short_desc cortada em 72 letras".into());
    }

    let mut t = String::new();
    let _ = writeln!(t, "# Template file for '{nome}'");
    let _ = writeln!(t, "# Convertido do AUR pelo acervo {}. Procure as linhas com REVISAR.", env!("CARGO_PKG_VERSION"));
    let _ = writeln!(t, "pkgname={nome}");
    let _ = writeln!(t, "version={versao_void}");
    let _ = writeln!(t, "revision=1");
    if !estilo.is_empty() {
        let _ = writeln!(t, "build_style={estilo}");
    }
    if !host.is_empty() {
        let _ = writeln!(t, "hostmakedepends=\"{}\"", host.join(" "));
    }
    if !mk.is_empty() {
        let _ = writeln!(t, "makedepends=\"{}\"", mk.join(" "));
    }
    if !deps.is_empty() {
        let _ = writeln!(t, "depends=\"{}\"", deps.join(" "));
    }
    let _ = writeln!(t, "short_desc=\"{desc}\"");
    let _ = writeln!(t, "maintainer=\"REVISAR <voce@exemplo.org>\"");
    let _ = writeln!(t, "license=\"{}\"", lic.join(", "));
    let _ = writeln!(t, "homepage=\"{}\"", um("url"));
    if !distfiles.is_empty() {
        if distfiles.len() == 1 {
            let _ = writeln!(t, "distfiles=\"{}\"", distfiles[0]);
        } else {
            let _ = writeln!(t, "distfiles=\"{}\"", distfiles.join("\n "));
        }
        let cs: Vec<String> = checksums.iter().map(|s| if s.is_empty() { "REVISAR_rode_xgensum".into() } else { s.clone() }).collect();
        if cs.len() == 1 {
            let _ = writeln!(t, "checksum={}", cs[0]);
        } else {
            let _ = writeln!(t, "checksum=\"{}\"", cs.join("\n "));
        }
    }
    if nome.ends_with("-bin") && lic.iter().any(|l| l.starts_with("custom")) {
        let _ = writeln!(t, "repository=nonfree\nrestricted=yes");
    }
    t.push_str(&funcoes);
    rev.push("troque o maintainer pelo seu nome e e-mail".into());

    Ok(Conversao { nome, template: t, arquivos, revisar: rev, feito, bloqueio })
}

fn tira_vazias(mut v: Vec<String>) -> Vec<String> {
    while v.first().map_or(false, |l| l.trim().is_empty()) {
        v.remove(0);
    }
    while v.last().map_or(false, |l| l.trim().is_empty()) {
        v.pop();
    }
    // não deixa duas linhas vazias seguidas
    let mut out: Vec<String> = Vec::new();
    for l in v {
        if l.trim().is_empty() && out.last().map_or(false, |x| x.trim().is_empty()) {
            continue;
        }
        out.push(l);
    }
    out
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn srcinfo_pega_o_primeiro_pacote() {
        let (c, n) = ler_srcinfo("pkgbase = a\n\tpkgver = 1\n\tdepends = x\npkgname = a\npkgname = a-extra\n\tdepends = y\n");
        assert_eq!(n, vec!["a", "a-extra"]);
        assert_eq!(c["depends"], vec!["x"]);
    }

    #[test]
    fn pkgbuild_sem_srcinfo() {
        let (c, n) = ler_pkgbuild_campos("pkgname=foo\npkgver=1.2\nsource=(\"https://x/$pkgname-$pkgver.tar.gz\"\n  'local.patch')\n# comentário\nbuild() {\n  pkgver=errado\n}\n");
        assert_eq!(n, vec!["foo"]);
        assert_eq!(c["pkgver"], vec!["1.2"]);
        assert_eq!(c["source"], vec!["https://x/foo-1.2.tar.gz", "local.patch"]);
    }

    #[test]
    fn deps() {
        assert!(matches!(mapear_dep("gtk3>=3.24"), Dep::Biblioteca(x) if x == "gtk+3"));
        assert!(matches!(mapear_dep("python-requests"), Dep::Outra(x) if x == "python3-requests"));
        assert!(matches!(mapear_dep("glibc"), Dep::Ignorar));
    }

    #[test]
    fn servico() {
        let r = servico_runit("[Service]\nExecStart=/usr/bin/lact daemon\nUser=nobody\n").unwrap();
        assert!(r.contains("exec chpst -u nobody /usr/bin/lact daemon"));
    }
}
