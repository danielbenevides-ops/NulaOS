//! nula-build: o perfil de compilação do NulaOS em volta do cargo.
//!
//! Camadas, cada uma opcional por cima da anterior:
//!   1. perfil fixo: opt-level 3, LTO fat, codegen-units 1, panic=abort, target-cpu (x86-64-v3)
//!   2. PGO: compila instrumentado, roda a carga de treino, junta o perfil, recompila com ele
//!   3. BOLT: reordena o binário final com dados de uma segunda rodada da carga (modo instrumentado,
//!      não precisa de perf)
//!   ou, no lugar de 2 e 3, o modo enxuto (--enxuto) pra binário frio: recompila a std junto
//!   (build-std), panic=immediate-abort (sem código de unwind nem mensagem), opt-level s e strip.
//!
//! Uso:
//!   nula-build [opções] -- <argumentos do `cargo build`>
//! Opções:
//!   --pgo "<comando>"   carga de treino; roda em `sh -c`, com $NULA_BIN apontando pra pasta dos binários
//!   --bolt              aplica BOLT depois (exige --pgo, usa a mesma carga)
//!   --bins a,b          quais binários otimizar com BOLT (padrão: todos os executáveis da pasta release)
//!   --nivel x86-64-v3   nível de CPU (padrão: $NULA_NIVEL ou x86-64-v3)
//!   --sem-perfil        não força o perfil fixo (usa o do Cargo.toml do projeto)
//!   --enxuto            binário frio: build-std + panic immediate-abort + opt-level s + strip.
//!                       Usa o rustc estável com RUSTC_BOOTSTRAP=1 (precisa do rust-src da mesma
//!                       versão); NULA_NIGHTLY=1 desliga o RUSTC_BOOTSTRAP (pra quem já usa nightly).
//!                       Não combina com --pgo: o que é quente vai de PGO, o que é frio vai enxuto.
//! Variáveis: NULA_CARGO (padrão "cargo"; no xbps-src vira "cargo auditable"),
//!   NULA_PROFDATA (llvm-profdata, tem que bater com o LLVM do rustc), NULA_BOLT (llvm-bolt),
//!   NULA_OPT (opt-level do modo enxuto; padrão "s").

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{exit, Command};

struct Opts {
    pgo: Option<String>,
    bolt: bool,
    bins: Vec<String>,
    nivel: String,
    perfil: bool,
    enxuto: bool,
    cargo_args: Vec<String>,
}

fn die(msg: &str) -> ! {
    eprintln!("nula-build: {msg}");
    exit(1)
}

fn info(msg: &str) {
    eprintln!("\x1b[1mnula-build:\x1b[0m {msg}");
}

fn parse() -> Opts {
    let mut o = Opts {
        pgo: None,
        bolt: false,
        bins: vec![],
        nivel: env::var("NULA_NIVEL").unwrap_or_else(|_| "x86-64-v3".into()),
        perfil: true,
        enxuto: false,
        cargo_args: vec![],
    };
    let mut it = env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--pgo" => o.pgo = Some(it.next().unwrap_or_else(|| die("--pgo precisa de um comando"))),
            "--bolt" => o.bolt = true,
            "--bins" => {
                o.bins = it
                    .next()
                    .unwrap_or_else(|| die("--bins precisa de uma lista"))
                    .split(',')
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .collect()
            }
            "--nivel" => o.nivel = it.next().unwrap_or_else(|| die("--nivel precisa de um valor")),
            "--sem-perfil" => o.perfil = false,
            "--enxuto" => o.enxuto = true,
            "-h" | "--help" => {
                println!("uso: nula-build [--pgo CMD] [--bolt] [--bins a,b] [--nivel N] [--sem-perfil] [--enxuto] -- <args do cargo build>");
                exit(0)
            }
            "--" => {
                o.cargo_args = it.collect();
                break;
            }
            other => die(&format!("opção desconhecida: {other} (os args do cargo vão depois de --)")),
        }
    }
    if o.bolt && o.pgo.is_none() {
        die("--bolt precisa de --pgo (a mesma carga de treino serve pros dois)");
    }
    if o.enxuto {
        if o.pgo.is_some() {
            die("--enxuto não combina com --pgo: binário quente vai de PGO, binário frio vai enxuto");
        }
        // build-std exige --target explícito; se não veio, usa o da máquina
        if cargo_opt(&o.cargo_args, "--target").is_none() && env::var("CARGO_BUILD_TARGET").is_err() {
            o.cargo_args.push("--target".into());
            o.cargo_args.push(host_triple());
        }
        checa_rust_src();
    }
    o
}

/// Triple da máquina, tirado do `rustc -vV`.
fn host_triple() -> String {
    let out = Command::new("rustc").arg("-vV").output().unwrap_or_else(|e| die(&format!("rustc -vV: {e}")));
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|l| l.strip_prefix("host: ").map(str::to_string))
        .unwrap_or_else(|| die("não achei o host no rustc -vV"))
}

/// O build-std recompila a std a partir do código-fonte dela (rust-src), que tem que ser da
/// mesma versão do rustc. Sem ele o cargo falha com uma mensagem confusa, então avisa antes.
fn checa_rust_src() {
    let Ok(out) = Command::new("rustc").args(["--print", "sysroot"]).output() else { return };
    let sysroot = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let lib = Path::new(&sysroot).join("lib/rustlib/src/rust/library/std");
    if !lib.exists() {
        die(&format!(
            "--enxuto precisa do código-fonte da std em {} (rustup: `rustup component add rust-src`; Void: pacote rust-src)",
            lib.display()
        ));
    }
}

/// Valor de uma opção do cargo, aceitando `--opt valor` e `--opt=valor`.
fn cargo_opt(args: &[String], name: &str) -> Option<String> {
    let pref = format!("{name}=");
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == name {
            return it.next().cloned();
        }
        if let Some(v) = a.strip_prefix(&pref) {
            return Some(v.to_string());
        }
    }
    None
}

fn release_dir(args: &[String]) -> PathBuf {
    let tdir = cargo_opt(args, "--target-dir")
        .or_else(|| env::var("CARGO_TARGET_DIR").ok())
        .unwrap_or_else(|| "target".into());
    let mut p = PathBuf::from(tdir);
    if let Some(t) = cargo_opt(args, "--target").or_else(|| env::var("CARGO_BUILD_TARGET").ok()) {
        p.push(t);
    }
    let prof = cargo_opt(args, "--profile").unwrap_or_else(|| "release".into());
    p.push(prof);
    p
}

fn run(cmd: &mut Command, what: &str) {
    info(what);
    let st = cmd.status().unwrap_or_else(|e| die(&format!("{what}: não deu pra rodar: {e}")));
    if !st.success() {
        die(&format!("{what}: falhou ({st})"));
    }
}

fn cargo(o: &Opts, extra_rustflags: &str, what: &str) {
    let spec = env::var("NULA_CARGO").unwrap_or_else(|_| "cargo".into());
    let mut parts = spec.split_whitespace();
    let mut c = Command::new(parts.next().unwrap_or("cargo"));
    c.args(parts).arg("build");
    if !o.cargo_args.iter().any(|a| a == "--release" || a.starts_with("--profile")) {
        c.arg("--release");
    }
    c.args(&o.cargo_args);

    let mut rf = env::var("RUSTFLAGS").unwrap_or_default();
    if o.enxuto {
        c.args(["-Z", "build-std=std,panic_abort", "-Z", "panic-immediate-abort"]);
        if env::var("NULA_NIGHTLY").map(|v| v != "1").unwrap_or(true) {
            // libera os -Z no rustc estável; é o mesmo mecanismo que o próprio Rust usa pra se compilar
            c.env("RUSTC_BOOTSTRAP", "1");
        }
        c.env("CARGO_PROFILE_RELEASE_OPT_LEVEL", env::var("NULA_OPT").unwrap_or_else(|_| "s".into()))
            .env("CARGO_PROFILE_RELEASE_LTO", "fat")
            .env("CARGO_PROFILE_RELEASE_CODEGEN_UNITS", "1")
            .env("CARGO_PROFILE_RELEASE_PANIC", "immediate-abort")
            .env("CARGO_PROFILE_RELEASE_STRIP", "true");
        rf.push_str(&format!(" -C target-cpu={}", o.nivel));
    } else if o.perfil {
        c.env("CARGO_PROFILE_RELEASE_OPT_LEVEL", "3")
            .env("CARGO_PROFILE_RELEASE_LTO", "fat")
            .env("CARGO_PROFILE_RELEASE_CODEGEN_UNITS", "1")
            .env("CARGO_PROFILE_RELEASE_PANIC", env::var("NULA_PANIC").unwrap_or_else(|_| "abort".into()));
        rf.push_str(&format!(" -C target-cpu={}", o.nivel));
    }
    rf.push(' ');
    rf.push_str(extra_rustflags);
    c.env("RUSTFLAGS", rf.trim());
    run(&mut c, what);
}

fn workload(cmd: &str, bindir: &Path, what: &str) {
    let mut c = Command::new("sh");
    c.arg("-c").arg(cmd).env("NULA_BIN", bindir);
    run(&mut c, what);
}

fn tool(var: &str, candidates: &[&str]) -> String {
    if let Ok(v) = env::var(var) {
        return v;
    }
    for c in candidates {
        if Command::new(c).arg("--version").output().map(|o| o.status.success()).unwrap_or(false) {
            return c.to_string();
        }
    }
    die(&format!("não achei {} (defina {var})", candidates[0]))
}

/// llvm-profdata do mesmo LLVM do rustc: primeiro o do componente llvm-tools do rustup.
fn profdata() -> String {
    if let Ok(v) = env::var("NULA_PROFDATA") {
        return v;
    }
    if let Ok(out) = Command::new("rustc").args(["--print", "sysroot"]).output() {
        let sysroot = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if let Ok(out) = Command::new("rustc").arg("-vV").output() {
            let txt = String::from_utf8_lossy(&out.stdout).to_string();
            if let Some(host) = txt.lines().find_map(|l| l.strip_prefix("host: ")) {
                let p = Path::new(&sysroot).join("lib/rustlib").join(host).join("bin/llvm-profdata");
                if p.exists() {
                    return p.to_string_lossy().into_owned();
                }
            }
        }
    }
    tool("NULA_PROFDATA", &["llvm-profdata"])
}

/// Avisa se o llvm-profdata é de outro LLVM que o do rustc (o formato .profraw muda entre versões).
fn checa_llvm(pd: &str) {
    let maior = |txt: &str| -> Option<String> {
        let i = txt.find("LLVM version")?;
        let resto = txt[i + 12..].trim_start_matches([' ', ':']);
        Some(resto.split('.').next()?.trim().to_string())
    };
    let r = Command::new("rustc").arg("-vV").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).to_string());
    let p = Command::new(pd).arg("--version").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).to_string());
    if let (Some(r), Some(p)) = (r.as_deref().and_then(maior), p.as_deref().and_then(maior)) {
        if r != p {
            info(&format!("aviso: rustc usa LLVM {r} e {pd} é LLVM {p}; se o merge falhar, aponte NULA_PROFDATA pro llvm-profdata {r}"));
        }
    }
}

fn is_exec_file(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    match fs::metadata(p) {
        Ok(m) => m.is_file() && m.permissions().mode() & 0o111 != 0 && p.extension().is_none(),
        Err(_) => false,
    }
}

fn main() {
    let o = parse();
    let rel = release_dir(&o.cargo_args);
    let abs = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());

    let Some(carga) = o.pgo.clone() else {
        let what = if o.enxuto { "compilando no modo enxuto (build-std + immediate-abort)" } else { "compilando com o perfil Nula" };
        cargo(&o, "", what);
        return;
    };

    // --- PGO ---
    let work = env::current_dir().unwrap().join(rel.parent().unwrap_or(Path::new("."))).join("nula-pgo");
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).unwrap();
    let raw = work.join("raw");
    let merged = work.join("merged.profdata");

    cargo(&o, &format!("-C profile-generate={}", raw.display()), "PGO 1/3: compilando instrumentado");
    workload(&carga, &abs(&rel), "PGO 2/3: rodando a carga de treino");
    let pd = profdata();
    checa_llvm(&pd);
    let mut m = Command::new(&pd);
    m.arg("merge").arg("-o").arg(&merged).arg(&raw);
    run(&mut m, "PGO: juntando o perfil");

    let mut final_flags = format!("-C profile-use={} -C llvm-args=-pgo-warn-missing-function", merged.display());
    if o.bolt {
        // BOLT precisa das relocações no binário final
        final_flags.push_str(" -C link-arg=-Wl,--emit-relocs");
    }
    cargo(&o, &final_flags, "PGO 3/3: recompilando com o perfil");

    if !o.bolt {
        info(&format!("pronto: {}", rel.display()));
        return;
    }

    // --- BOLT (modo instrumentado, sem perf) ---
    let bolt = tool("NULA_BOLT", &["llvm-bolt", "llvm-bolt-20", "llvm-bolt-19", "llvm-bolt-18"]);
    let bins: Vec<PathBuf> = if o.bins.is_empty() {
        fs::read_dir(&rel)
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| is_exec_file(p))
            .collect()
    } else {
        o.bins.iter().map(|b| rel.join(b)).collect()
    };
    if bins.is_empty() {
        die("nenhum binário pra passar no BOLT");
    }
    let fdata_dir = work.join("bolt");
    fs::create_dir_all(&fdata_dir).unwrap();
    for b in &bins {
        let name = b.file_name().unwrap().to_string_lossy().to_string();
        let orig = work.join(format!("{name}.pgo"));
        fs::copy(b, &orig).unwrap();
        let fdata = fdata_dir.join(format!("{name}.fdata"));
        let mut c = Command::new(&bolt);
        c.arg(&orig).arg("-instrument").arg("-o").arg(b)
            .arg(format!("--instrumentation-file={}", fdata.display()))
            .arg("--instrumentation-file-append-pid=false");
        run(&mut c, &format!("BOLT 1/3: instrumentando {name}"));
    }
    workload(&carga, &abs(&rel), "BOLT 2/3: rodando a carga de treino de novo");
    for b in &bins {
        let name = b.file_name().unwrap().to_string_lossy().to_string();
        let orig = work.join(format!("{name}.pgo"));
        let fdata = fdata_dir.join(format!("{name}.fdata"));
        if !fdata.exists() {
            info(&format!("{name}: a carga não executou esse binário, fica só com PGO"));
            fs::copy(&orig, b).unwrap();
            continue;
        }
        let mut c = Command::new(&bolt);
        c.arg(&orig).arg("-o").arg(b).arg(format!("-data={}", fdata.display()))
            .args(["-reorder-blocks=ext-tsp", "-reorder-functions=cdsort", "-split-functions",
                   "-split-all-cold", "-split-eh", "-icf=all", "-dyno-stats"]);
        run(&mut c, &format!("BOLT 3/3: otimizando {name}"));
    }
    info(&format!("pronto (PGO + BOLT): {}", rel.display()));
}
