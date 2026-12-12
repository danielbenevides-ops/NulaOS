//! volta: pontos de volta do NulaOS.
//!
//! Antes de cada instalação/atualização tira um snapshot btrfs (só leitura)
//! da raiz. Se algo quebrar, `volta voltar N` troca a raiz pelo ponto N e,
//! depois de reiniciar, o sistema está como estava. Não fica rodando: só
//! existe enquanto o comando roda, então gasta 0 de RAM parado.
//!
//! Layout esperado (o mesmo do instalador do Void com btrfs, mais um subvolume):
//!   topo do btrfs (subvolid=5)
//!   ├── @            raiz (o nome vem do /proc/self/mountinfo)
//!   └── @volta       pontos: @volta/<N>/raiz (snapshot só leitura) + @volta/<N>/info

mod btrfs;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

const AJUDA: &str = "volta: pontos de volta do NulaOS (snapshots btrfs)

uso:
  volta criar [descrição]     tira um ponto agora (manual, nunca é apagado sozinho)
  volta auto [descrição]      igual, mas automático: entra na limpeza (o gancho do xbps usa este)
  volta listar                mostra os pontos
  volta ultimo                o último ponto, numa linha só pra script: N<tab>data<tab>tipo<tab>descrição
  volta mudou <N>             pacotes que mudaram desde o ponto N
  volta voltar <N>            troca a raiz pelo ponto N (vale depois de reiniciar)
  volta apagar <N>            apaga um ponto
  volta limpar                apaga os automáticos além do limite e as raízes antigas

opções: --raiz <ponto de montagem> (padrão /), --dispositivo <dev> e
        --subvol <nome> (pra usar de um pendrive/ISO), --sim (não pergunta)
config: /etc/nula/volta.conf  (manter=8, volta_subvol=@volta)
";

struct Ctx {
    dispositivo: String,
    raiz_subvol: String,
    volta_subvol: String,
    manter: usize,
    raiz_montada: PathBuf,
}

fn agora() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn ler_conf() -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    let p = std::env::var("VOLTA_CONF").unwrap_or_else(|_| "/etc/nula/volta.conf".into());
    if let Ok(s) = std::fs::read_to_string(p) {
        for l in s.lines() {
            if let Some((k, v)) = l.split_once('=') {
                if !k.trim().starts_with('#') {
                    m.insert(k.trim().to_string(), v.trim().to_string());
                }
            }
        }
    }
    m
}

/// (dispositivo, subvolume) de um ponto de montagem btrfs, pelo /proc/self/mountinfo
fn achar_montagem(ponto: &Path) -> Option<(String, String)> {
    let s = std::fs::read_to_string("/proc/self/mountinfo").ok()?;
    let alvo = ponto.to_string_lossy();
    let mut achou = None;
    for l in s.lines() {
        let (a, b) = l.split_once(" - ")?;
        let f: Vec<&str> = a.split(' ').collect();
        let g: Vec<&str> = b.split(' ').collect();
        if f.len() > 4 && f[4] == alvo && g.first() == Some(&"btrfs") {
            // a última montagem no mesmo lugar é a que vale
            achou = Some((g.get(1)?.to_string(), f[3].trim_start_matches('/').to_string()));
        }
    }
    achou
}

fn contexto(op: &Opcoes) -> Result<Ctx, String> {
    let conf = ler_conf();
    let raiz = PathBuf::from(op.raiz.clone().unwrap_or_else(|| "/".into()));
    let (disp, sub) = match (&op.dispositivo, &op.subvol) {
        (Some(d), Some(s)) => (d.clone(), s.clone()),
        _ => {
            if !btrfs::eh_btrfs(&raiz) {
                return Err(format!("{} não está em btrfs", raiz.display()));
            }
            achar_montagem(&raiz).ok_or_else(|| format!("não achei {} no /proc/self/mountinfo", raiz.display()))?
        }
    };
    if sub.is_empty() {
        return Err("a raiz é o topo do btrfs, sem subvolume (tipo @). A volta precisa da raiz num subvolume".into());
    }
    Ok(Ctx {
        dispositivo: disp,
        raiz_subvol: sub,
        volta_subvol: conf.get("volta_subvol").cloned().unwrap_or_else(|| "@volta".into()),
        manter: conf.get("manter").and_then(|v| v.parse().ok()).unwrap_or(8),
        raiz_montada: raiz,
    })
}

/// Topo do btrfs montado num lugar temporário; desmonta ao sair.
struct Topo(PathBuf);

impl Topo {
    fn abrir(c: &Ctx) -> Result<Topo, String> {
        let p = PathBuf::from(format!("/run/volta-{}", std::process::id()));
        btrfs::montar_topo(&c.dispositivo, &p).map_err(|e| format!("não consegui montar o topo de {}: {e} (precisa de root)", c.dispositivo))?;
        let t = Topo(p);
        let v = t.0.join(&c.volta_subvol);
        if !v.exists() {
            btrfs::criar_subvolume(&t.0, &c.volta_subvol).map_err(|e| format!("não consegui criar {}: {e}", c.volta_subvol))?;
        }
        Ok(t)
    }
    fn pontos(&self, c: &Ctx) -> PathBuf {
        self.0.join(&c.volta_subvol)
    }
}

impl Drop for Topo {
    fn drop(&mut self) {
        btrfs::desmontar(&self.0);
    }
}

struct Ponto {
    n: u32,
    info: BTreeMap<String, String>,
}

fn ler_pontos(dir: &Path) -> Vec<Ponto> {
    let mut v: Vec<Ponto> = std::fs::read_dir(dir)
        .map(|r| {
            r.flatten()
                .filter_map(|e| {
                    let n: u32 = e.file_name().to_str()?.parse().ok()?;
                    let s = std::fs::read_to_string(e.path().join("info")).unwrap_or_default();
                    let info = s.lines().filter_map(|l| l.split_once('=')).map(|(a, b)| (a.to_string(), b.to_string())).collect();
                    Some(Ponto { n, info })
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|p| p.n);
    v
}

fn criar(c: &Ctx, desc: &str, tipo: &str) -> Result<u32, String> {
    let t = Topo::abrir(c)?;
    let dir = t.pontos(c);
    let n = ler_pontos(&dir).last().map(|p| p.n + 1).unwrap_or(1);
    let pd = dir.join(n.to_string());
    std::fs::create_dir(&pd).map_err(|e| e.to_string())?;
    let ini = std::time::Instant::now();
    btrfs::snapshot(&t.0.join(&c.raiz_subvol), &pd, "raiz", true).map_err(|e| {
        let _ = std::fs::remove_dir(&pd);
        format!("snapshot falhou: {e}")
    })?;
    let ms = ini.elapsed().as_secs_f64() * 1000.0;
    let pacotes = pkgvers(&pd.join("raiz")).len();
    let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    let mut desc = desc.replace('\n', " ");
    if desc.chars().count() > 160 {
        desc = desc.chars().take(157).collect::<String>() + "...";
    }
    let info = format!("data={}\ntipo={tipo}\ndesc={desc}\nkernel={}\npacotes={pacotes}\n", agora(), kernel.trim());
    std::fs::write(pd.join("info"), info).map_err(|e| e.to_string())?;
    eprintln!("volta: ponto {n} criado em {ms:.1} ms ({desc})");
    if tipo == "auto" {
        drop(t);
        limpar(c, false)?;
    }
    Ok(n)
}

/// Pra outros programas (o gancho do nula-guarda): o último ponto numa linha só.
fn ultimo(c: &Ctx) -> Result<(), String> {
    let t = Topo::abrir(c)?;
    let p = ler_pontos(&t.pontos(c)).pop().ok_or("nenhum ponto ainda")?;
    let g = |k: &str| p.info.get(k).cloned().unwrap_or_default();
    println!("{}\t{}\t{}\t{}", p.n, g("data"), g("tipo"), g("desc"));
    Ok(())
}

fn data(epoch: &str) -> String {
    std::process::Command::new("date")
        .args(["-d", &format!("@{epoch}"), "+%d/%m/%Y %H:%M"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| epoch.to_string())
}

fn listar(c: &Ctx) -> Result<(), String> {
    let t = Topo::abrir(c)?;
    let ps = ler_pontos(&t.pontos(c));
    if ps.is_empty() {
        println!("nenhum ponto ainda");
    }
    for p in ps {
        let g = |k: &str| p.info.get(k).cloned().unwrap_or_default();
        println!("{:>4}  {}  {:<6}  {:>5} pacotes  {}", p.n, data(&g("data")), g("tipo"), g("pacotes"), g("desc"));
    }
    let antigos = raizes_antigas(&t, c);
    if !antigos.is_empty() {
        println!("raízes guardadas de voltas anteriores: {}", antigos.join(", "));
    }
    Ok(())
}

/// nome -> versão, lido do pkgdb do xbps (plist), sem rodar nada
fn pkgvers(raiz: &Path) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    let db = raiz.join("var/db/xbps/pkgdb-0.38.plist");
    let Ok(s) = std::fs::read_to_string(db) else { return m };
    let mut resto = s.as_str();
    while let Some(p) = resto.find("<key>pkgver</key>") {
        resto = &resto[p + 17..];
        let Some(a) = resto.find("<string>") else { break };
        let Some(b) = resto[a..].find("</string>") else { break };
        let pv = &resto[a + 8..a + b];
        if let Some(i) = pv.rfind('-') {
            m.insert(pv[..i].to_string(), pv[i + 1..].to_string());
        }
        resto = &resto[a + b..];
    }
    m
}

fn mudou(c: &Ctx, n: u32) -> Result<(), String> {
    let t = Topo::abrir(c)?;
    let pr = t.pontos(c).join(n.to_string()).join("raiz");
    if !pr.exists() {
        return Err(format!("ponto {n} não existe"));
    }
    let antes = pkgvers(&pr);
    let agora = pkgvers(&c.raiz_montada);
    let mut nada = true;
    for (k, v) in &agora {
        match antes.get(k) {
            None => println!("+ {k} {v}"),
            Some(a) if a != v => println!("~ {k} {a} -> {v}"),
            _ => continue,
        }
        nada = false;
    }
    for (k, v) in &antes {
        if !agora.contains_key(k) {
            println!("- {k} {v}");
            nada = false;
        }
    }
    if nada {
        println!("nenhum pacote mudou desde o ponto {n}");
    }
    Ok(())
}

fn pergunta(msg: &str, sim: bool) -> bool {
    if sim {
        return true;
    }
    eprint!("{msg} [s/N] ");
    let mut r = String::new();
    let _ = std::io::stdin().read_line(&mut r);
    matches!(r.trim().to_lowercase().as_str(), "s" | "sim" | "y" | "yes")
}

fn voltar(c: &Ctx, n: u32, sim: bool) -> Result<(), String> {
    let t = Topo::abrir(c)?;
    let ponto = t.pontos(c).join(n.to_string()).join("raiz");
    if !ponto.exists() {
        return Err(format!("ponto {n} não existe"));
    }
    if !pergunta(&format!("trocar a raiz ({}) pelo ponto {n}? O sistema de agora fica guardado.", c.raiz_subvol), sim) {
        return Err("cancelado".into());
    }
    let atual = t.0.join(&c.raiz_subvol);
    let pai = atual.parent().unwrap().to_path_buf();
    let base = atual.file_name().unwrap().to_string_lossy().to_string();
    let guardado = format!("{base}.antes-{}", agora());
    std::fs::rename(&atual, pai.join(&guardado)).map_err(|e| format!("não consegui guardar a raiz atual: {e}"))?;
    if let Err(e) = btrfs::snapshot(&ponto, &pai, &base, false) {
        let _ = std::fs::rename(pai.join(&guardado), &atual);
        return Err(format!("não consegui trazer o ponto {n}: {e} (nada mudou)"));
    }
    println!("pronto: reinicie pra entrar no ponto {n}.");
    println!("o sistema de agora ficou guardado como {guardado}; `volta limpar` apaga quando não precisar mais.");
    Ok(())
}

fn apagar(c: &Ctx, n: u32) -> Result<(), String> {
    let t = Topo::abrir(c)?;
    apagar_em(&t.pontos(c), n)
}

fn apagar_em(dir: &Path, n: u32) -> Result<(), String> {
    let pd = dir.join(n.to_string());
    if pd.join("raiz").exists() {
        btrfs::apagar_subvolume(&pd, "raiz").map_err(|e| format!("não consegui apagar o ponto {n}: {e}"))?;
    }
    let _ = std::fs::remove_file(pd.join("info"));
    std::fs::remove_dir(&pd).map_err(|e| e.to_string())
}

fn raizes_antigas(t: &Topo, c: &Ctx) -> Vec<String> {
    let atual = t.0.join(&c.raiz_subvol);
    let pai = atual.parent().unwrap();
    let base = atual.file_name().unwrap().to_string_lossy().to_string();
    let pref = format!("{base}.antes-");
    let mut v: Vec<String> = std::fs::read_dir(pai)
        .map(|r| r.flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| n.starts_with(&pref)).collect())
        .unwrap_or_default();
    v.sort();
    v
}

fn limpar(c: &Ctx, antigas: bool) -> Result<(), String> {
    let t = Topo::abrir(c)?;
    let dir = t.pontos(c);
    let autos: Vec<u32> = ler_pontos(&dir).into_iter().filter(|p| p.info.get("tipo").map(|s| s == "auto").unwrap_or(false)).map(|p| p.n).collect();
    let sobra = autos.len().saturating_sub(c.manter);
    for n in &autos[..sobra] {
        apagar_em(&dir, *n)?;
        eprintln!("volta: ponto automático {n} apagado (limite: {})", c.manter);
    }
    if antigas {
        // a raiz que está montada agora nunca entra aqui (ela não tem .antes- no nome)
        let pai = t.0.join(&c.raiz_subvol).parent().unwrap().to_path_buf();
        for r in raizes_antigas(&t, c) {
            match btrfs::apagar_subvolume(&pai, &r) {
                Ok(()) => eprintln!("volta: raiz antiga {r} apagada"),
                Err(e) => eprintln!("volta: {r} ficou ({e}); se ela ainda for a raiz em uso, reinicie antes"),
            }
        }
    }
    Ok(())
}

#[derive(Default)]
struct Opcoes {
    raiz: Option<String>,
    dispositivo: Option<String>,
    subvol: Option<String>,
    sim: bool,
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut op = Opcoes::default();
    let mut i = 0;
    while i < args.len() {
        let v = |args: &Vec<String>| args.get(i + 1).cloned();
        match args[i].as_str() {
            "--raiz" => { op.raiz = v(&args); args.drain(i..i + 2); }
            "--dispositivo" => { op.dispositivo = v(&args); args.drain(i..i + 2); }
            "--subvol" => { op.subvol = v(&args); args.drain(i..i + 2); }
            "--sim" | "-y" => { op.sim = true; args.remove(i); }
            _ => i += 1,
        }
    }
    let Some(cmd) = args.first().cloned() else {
        eprint!("{AJUDA}");
        return ExitCode::from(1);
    };
    if matches!(cmd.as_str(), "ajuda" | "-h" | "--help") {
        print!("{AJUDA}");
        return ExitCode::SUCCESS;
    }
    let resto = args[1..].join(" ");
    let num = || resto.trim().parse::<u32>().map_err(|_| "qual ponto? (número do `volta listar`)".to_string());
    // o gancho chama `volta auto`: em raiz que não é btrfs, sai quieto e não atrapalha a instalação
    if cmd == "auto" && (std::env::var("NULA_VOLTA").as_deref() == Ok("0") || !btrfs::eh_btrfs(Path::new(op.raiz.as_deref().unwrap_or("/")))) {
        return ExitCode::SUCCESS;
    }
    let r = contexto(&op).and_then(|c| match cmd.as_str() {
        "criar" => criar(&c, if resto.is_empty() { "manual" } else { &resto }, "manual").map(|_| ()),
        "auto" => criar(&c, if resto.is_empty() { "automático" } else { &resto }, "auto").map(|_| ()),
        "listar" | "lista" => listar(&c),
        "ultimo" | "último" => ultimo(&c),
        "mudou" => num().and_then(|n| mudou(&c, n)),
        "voltar" => num().and_then(|n| voltar(&c, n, op.sim)),
        "apagar" => num().and_then(|n| apagar(&c, n)),
        "limpar" => limpar(&c, true),
        _ => Err(format!("comando desconhecido: {cmd}")),
    });
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("volta: {e}");
            // `auto` nunca derruba a instalação
            if cmd == "auto" { ExitCode::SUCCESS } else { ExitCode::from(1) }
        }
    }
}
