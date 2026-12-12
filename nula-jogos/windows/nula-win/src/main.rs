//! nula-win: o "pacote Nula pra Windows". Aplica e desfaz ajustes de jogo pra RX 580 (Polaris) com um comando.
//! Roda em modo usuário (só registro e powercfg). Não instala driver de kernel e não mexe em assinatura.

mod ajustes;
mod cpu;
mod diario;
mod dxvk;
mod memoria;
mod hash;
mod pacote;
mod registro;
mod tarefas;

use ajustes::{Nivel, Onde};
use diario::{Antigo, Diario};
use registro::{Raiz, Registro, Valor, REG_BINARY};
use std::path::{Path, PathBuf};
use tarefas::Tarefas;

const AMD: &str = "Advanced Micro Devices, Inc.";
const PPT: &str = "PP_PhmSoftPowerPlayTable";

#[derive(Debug, Clone)]
pub struct Placa { pub sub: String, pub desc: String, pub versao: String }

fn texto(v: Option<Valor>) -> String {
    v.map(|v| v.mostrar().trim_matches('"').to_string()).unwrap_or_default()
}

pub fn placas(reg: &dyn Registro) -> Vec<Placa> {
    reg.subchaves(Raiz::Hklm, ajustes::CLASSE_VIDEO).into_iter()
        .filter(|s| s.len() == 4 && s.chars().all(|c| c.is_ascii_digit()))
        .filter_map(|s| {
            let k = format!(r"{}\{}", ajustes::CLASSE_VIDEO, s);
            if texto(reg.ler(Raiz::Hklm, &k, "ProviderName")) != AMD { return None; }
            Some(Placa { desc: texto(reg.ler(Raiz::Hklm, &k, "DriverDesc")), versao: texto(reg.ler(Raiz::Hklm, &k, "DriverVersion")), sub: s })
        }).collect()
}

/// A placa dedicada: a AMD cujo nome não é o da integrada ("Radeon(TM) Graphics" / "Radeon Graphics").
pub fn escolher(ps: &[Placa], forcada: Option<&str>) -> Result<Placa, String> {
    if let Some(f) = forcada {
        return ps.iter().find(|p| p.sub == f).cloned().ok_or_else(|| format!("não achei placa AMD na subchave {f}"));
    }
    let dedicadas: Vec<&Placa> = ps.iter().filter(|p| {
        let d = p.desc.to_lowercase();
        !(d.contains("radeon(tm) graphics") || d == "amd radeon graphics" || d.contains("vega 8") || d.contains("vega 7"))
    }).collect();
    match dedicadas.as_slice() {
        [p] => Ok((*p).clone()),
        [] => Err("não achei a placa AMD dedicada (driver AMD instalado?)".into()),
        _ => Err("achei mais de uma placa AMD dedicada; diga qual com --placa 000N (veja `nula-win checar`)".into()),
    }
}

fn chave_placa(p: &Placa) -> String { format!(r"{}\{}", ajustes::CLASSE_VIDEO, p.sub) }

struct Alvo { raiz: Raiz, chave: String, nome: String, novo: Option<Valor>, explica: String }

fn alvos(nivel: Nivel, placa: &Placa) -> Vec<Alvo> {
    ajustes::do_nivel(nivel).map(|a| {
        let (raiz, chave) = match a.onde { Onde::Placa => (Raiz::Hklm, chave_placa(placa)), Onde::Fixo(r, c) => (r, c.to_string()) };
        Alvo { raiz, chave, nome: a.nome.into(), novo: Some(a.valor()), explica: a.explica.into() }
    }).collect()
}

fn novo_diario(pasta: &Path, tipo: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(pasta)?;
    // nome começa com o instante em nanossegundos (24 dígitos), então a ordem alfabética é a ordem de criação
    let mut ns = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    loop {
        let base = format!("{ns:024}");
        let ja = std::fs::read_dir(pasta)?.filter_map(|e| e.ok()).any(|e| e.file_name().to_string_lossy().starts_with(&base));
        if !ja { return Ok(pasta.join(format!("{base}-{tipo}.diario"))); }
        ns += 1;
    }
}

/// Núcleo comum: grava o diário com os valores antigos, depois aplica. Se algo falhar, volta sozinho.
fn mudar(reg: &mut dyn Registro, pasta: &Path, tipo: &str, descricao: String, alvos: &[Alvo],
         plano: Option<(&dyn Fn() -> Option<String>, &dyn Fn(&str) -> bool)>) -> Result<PathBuf, String> {
    let mut d = Diario { descricao, ..Default::default() };
    for a in alvos {
        d.valores.push(Antigo { raiz: a.raiz, chave: a.chave.clone(), nome: a.nome.clone(), valor: reg.ler(a.raiz, &a.chave, &a.nome) });
    }
    if let Some((atual, _)) = &plano { d.plano = atual(); }
    let arq = novo_diario(pasta, tipo).map_err(|e| format!("não consegui criar o diário em {}: {e}", pasta.display()))?;
    d.gravar(&arq).map_err(|e| format!("não consegui gravar o diário {}: {e}", arq.display()))?;
    for a in alvos {
        let r = match &a.novo { Some(v) => reg.escrever(a.raiz, &a.chave, &a.nome, v), None => reg.apagar(a.raiz, &a.chave, &a.nome) };
        if let Err(e) = r {
            let _ = desfazer_arquivo(reg, &mut tarefas::Memoria::default(), &arq, None);
            return Err(format!("falhou em {}\\{}\\{}: {e}. Desfiz o que já tinha mudado.", a.raiz.nome(), a.chave, a.nome));
        }
    }
    if let Some((_, mudar_plano)) = &plano {
        if !mudar_plano(ajustes::PLANO_ALTO) { eprintln!("aviso: não consegui trocar o plano de energia (o resto ficou aplicado)"); }
    }
    Ok(arq)
}

/// Devolve tudo que um diário registrou, na ordem contrária. Renomeia pra .desfeito se deu tudo certo.
pub fn desfazer_arquivo(reg: &mut dyn Registro, tar: &mut dyn Tarefas, arq: &Path, volta_plano: Option<&dyn Fn(&str) -> bool>) -> Result<usize, String> {
    let t = std::fs::read_to_string(arq).map_err(|e| format!("não li {}: {e}", arq.display()))?;
    let d = Diario::ler_texto(&t)?;
    let mut falhas = Vec::new();
    for a in d.valores.iter().rev() {
        let r = match &a.valor { Some(v) => reg.escrever(a.raiz, &a.chave, &a.nome, v), None => reg.apagar(a.raiz, &a.chave, &a.nome) };
        if let Err(e) = r { falhas.push(format!("{}\\{}\\{}: {e}", a.raiz.nome(), a.chave, a.nome)); }
    }
    if let (Some(p), Some(f)) = (&d.plano, volta_plano) { if !f(p) { falhas.push(format!("plano de energia {p}")); } }
    for (t, ligada) in d.tarefas.iter().rev() {
        if !tar.definir(t, *ligada) { falhas.push(format!("tarefa {t}")); }
    }
    if !falhas.is_empty() { return Err(format!("não voltei {} itens:\n  {}", falhas.len(), falhas.join("\n  "))); }
    let _ = std::fs::rename(arq, arq.with_extension("desfeito"));
    Ok(d.valores.len() + d.tarefas.len())
}

// ---------------- plano de energia (powercfg) ----------------
fn plano_atual() -> Option<String> {
    if !cfg!(windows) { return None; }
    let o = std::process::Command::new("powercfg").arg("/getactivescheme").output().ok()?;
    achar_guid(&String::from_utf8_lossy(&o.stdout))
}
fn plano_trocar(g: &str) -> bool {
    cfg!(windows) && std::process::Command::new("powercfg").args(["/setactive", g]).status().map(|s| s.success()).unwrap_or(false)
}
pub fn achar_guid(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let forma = [8, 4, 4, 4, 12];
    'fora: for i in 0..b.len() {
        let mut j = i;
        for (k, n) in forma.iter().enumerate() {
            for _ in 0..*n { if j >= b.len() || !b[j].is_ascii_hexdigit() { continue 'fora; } j += 1; }
            if k < 4 { if j >= b.len() || b[j] != b'-' { continue 'fora; } j += 1; }
        }
        return Some(s[i..j].to_lowercase());
    }
    None
}


// ---------------- ReBar (Resizable BAR) em placa "antiga" ----------------
pub const REBAR: [&str; 3] = ["KMD_EnableReBarForLegacyASIC", "KMD_RebarControlMode", "KMD_RebarControlSupport"];

fn alvos_rebar(p: &Placa) -> Vec<Alvo> {
    REBAR.iter().map(|n| Alvo { raiz: Raiz::Hklm, chave: chave_placa(p), nome: n.to_string(), novo: Some(Valor::dword(1)),
                                explica: "libera o Resizable BAR no driver pra Polaris".into() }).collect()
}

// ---------------- interrupções MSI e resolução do timer ----------------
const ENUM_PCI: &str = r"SYSTEM\CurrentControlSet\Enum\PCI";
const MSI_SUB: &str = r"Device Parameters\Interrupt Management\MessageSignaledInterruptProperties";
pub const KERNEL: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\kernel";

/// Chaves de MSI das funções de vídeo de uma placa (DEV_xxxx), uma por instância.
fn chaves_msi(reg: &dyn Registro, dev: &str) -> Vec<String> {
    let pre = format!("ven_1002&dev_{}", dev.to_lowercase());
    reg.subchaves(Raiz::Hklm, ENUM_PCI).into_iter().filter(|k| k.to_lowercase().starts_with(&pre))
        .flat_map(|k| reg.subchaves(Raiz::Hklm, &format!(r"{ENUM_PCI}\{k}")).into_iter().map(move |i| format!(r"{ENUM_PCI}\{k}\{i}\{MSI_SUB}")))
        .collect()
}

fn dev_da_placa(reg: &dyn Registro, p: &Placa) -> Option<String> {
    let id = texto(reg.ler(Raiz::Hklm, &chave_placa(p), "MatchingDeviceId")).to_uppercase();
    Some(id.split("DEV_").nth(1)?.get(0..4)?.to_string())
}

fn msi_estado(reg: &dyn Registro) -> String {
    let mut s = String::new();
    for p in placas(reg) {
        let Some(dev) = dev_da_placa(reg, &p) else { continue };
        for k in chaves_msi(reg, &dev) {
            let v = reg.ler(Raiz::Hklm, &k, "MSISupported").map(|v| v.mostrar()).unwrap_or("(não tem: o driver decide)".into());
            s += &format!("{} [{dev}]: MSISupported = {v}\n", p.desc);
        }
    }
    if s.is_empty() { "não achei as placas em Enum\\PCI".into() } else { s }
}

// ---------------- prioridade fixa por .exe (o próprio Windows aplica a cada abertura) ----------------
const IFEO: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options";

/// Valores de CpuPriorityClass em PerfOptions.
pub fn classe_ifeo(nome: &str) -> Result<Option<u32>, String> {
    Ok(match nome {
        "alta" => Some(3), "acima" => Some(6), "normal" => Some(2), "abaixo" => Some(5), "baixa" => Some(1), "tirar" => None,
        _ => return Err(format!("{nome}: use alta, acima, normal, abaixo, baixa ou tirar")),
    })
}

fn exe_valido(exe: &str) -> Result<String, String> {
    let e = exe.trim();
    if e.is_empty() || e.contains(['\\', '/', ':']) || !e.to_lowercase().ends_with(".exe") {
        return Err(format!("{exe}: diga só o nome do arquivo, tipo jogo.exe (sem pasta)"));
    }
    Ok(e.to_string())
}

fn windows_11(reg: &dyn Registro) -> bool {
    texto(reg.ler(Raiz::Hklm, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber")).trim().parse::<u32>().map(|b| b >= 22000).unwrap_or(false)
}

// ---------------- tarefas AMD em segundo plano ----------------
fn enxugar(tar: &mut dyn Tarefas, pasta: &Path, ensaio: bool) -> Result<String, String> {
    let alvo: Vec<(String, &str)> = tar.listar().into_iter().filter(|(_, l)| *l)
        .filter_map(|(n, _)| tarefas::motivo(&n).map(|m| (n, m))).collect();
    if alvo.is_empty() { return Ok("nenhuma tarefa AMD de fundo pra desligar (ou já estão desligadas).".into()); }
    for (n, m) in &alvo { println!("  desligar {n}   ({m})"); }
    if ensaio { return Ok("ensaio: nada foi mudado".into()); }
    let d = Diario { descricao: format!("enxugar: desliga {} tarefas AMD", alvo.len()),
                     tarefas: alvo.iter().map(|(n, _)| (n.clone(), true)).collect(), ..Default::default() };
    let arq = novo_diario(pasta, "enxugar").map_err(|e| format!("diário: {e}"))?;
    d.gravar(&arq).map_err(|e| format!("diário: {e}"))?;
    for (i, (n, _)) in alvo.iter().enumerate() {
        if !tar.definir(n, false) {
            for (v, _) in alvo[..i].iter() { tar.definir(v, true); }
            let _ = std::fs::rename(&arq, arq.with_extension("desfeito"));
            return Err(format!("não consegui desligar {n} (terminal de administrador?). Liguei de volta as que já tinha desligado."));
        }
    }
    Ok(format!("{} tarefas desligadas. Diário: {}. Pra voltar: nula-win desfazer", alvo.len(), arq.display()))
}

// ---------------- conferir o pacote de driver ----------------
fn assinatura(arq: &Path) -> String {
    if !cfg!(windows) { return "não conferida (só dá no Windows)".into(); }
    let cmd = format!("[Console]::OutputEncoding=[Text.Encoding]::UTF8; $s = Get-AuthenticodeSignature -LiteralPath '{}'; $s.Status.ToString() + '|' + $s.SignerCertificate.Subject",
                      arq.display().to_string().replace('\'', "''"));
    match std::process::Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", &cmd]).output() {
        Ok(o) => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        Err(e) => format!("não consegui rodar o PowerShell: {e}"),
    }
}

fn sete_zip() -> Option<PathBuf> {
    let mut c: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)"].iter()
        .filter_map(|v| std::env::var_os(v)).map(|p| PathBuf::from(p).join("7-Zip").join("7z.exe")).collect();
    c.push(PathBuf::from("7z"));
    c.into_iter().find(|p| std::process::Command::new(p).arg("i").stdout(std::process::Stdio::null()).status().map(|s| s.success()).unwrap_or(false))
}

/// IDs PCI das placas AMD do PC, como o Windows guardou (MatchingDeviceId).
fn ids_do_pc(reg: &dyn Registro) -> Vec<(String, String)> {
    placas(reg).into_iter().filter_map(|p| {
        let id = texto(reg.ler(Raiz::Hklm, &chave_placa(&p), "MatchingDeviceId")).to_uppercase();
        let dev = id.split("DEV_").nth(1)?.get(0..4)?.to_string();
        Some((p.desc, dev))
    }).collect()
}

fn driver_conferir(reg: &dyn Registro, caminho: &Path) -> Result<String, String> {
    let pasta = if caminho.is_file() {
        let a = assinatura(caminho);
        println!("instalador: {}\n  assinatura: {a}", caminho.display());
        if cfg!(windows) && !(a.starts_with("Valid|") && a.contains("Advanced Micro Devices")) {
            return Err("o instalador não tem assinatura válida da AMD. Não use: baixe de novo do site da AMD.".into());
        }
        let destino = caminho.with_extension("nula");
        let z = sete_zip().ok_or("preciso do 7-Zip pra abrir o instalador. Ou rode o instalador da AMD: ele extrai sozinho em C:\\AMD; aí aponte pra essa pasta.")?;
        println!("extraindo com 7-Zip em {} ...", destino.display());
        let ok = std::process::Command::new(z).arg("x").arg("-y").arg(format!("-o{}", destino.display())).arg(caminho)
            .stdout(std::process::Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
        if !ok { return Err("o 7-Zip não conseguiu extrair. Rode o instalador da AMD (ele extrai em C:\\AMD) e aponte pra essa pasta.".into()); }
        destino
    } else if caminho.is_dir() { caminho.to_path_buf() } else { return Err(format!("{} não existe", caminho.display())); };

    let mut infs = Vec::new();
    pacote::todos(&pasta, "inf", &mut infs);
    let pc = ids_do_pc(reg);
    let mut cobertos: Vec<String> = Vec::new();
    let mut quebrados = 0;
    let mut video = 0;
    println!("\nINF de vídeo da AMD:");
    for inf in &infs {
        let c = pacote::conferir_inf(inf);
        if !pacote::e_video_amd(&c.dados) { continue; }
        video += 1;
        let rel = inf.strip_prefix(&pasta).unwrap_or(inf).display();
        let meus: Vec<&str> = pacote::CONHECIDOS.iter().filter(|(d, _)| c.dados.dispositivos.iter().any(|x| x == d)).map(|(_, n)| *n).collect();
        println!("  {rel}  versão {}  ({} placas)", c.dados.versao, c.dados.dispositivos.len());
        if !meus.is_empty() { println!("    cobre: {}", meus.join(", ")); }
        for (desc, dev) in &pc { if c.dados.dispositivos.contains(dev) { cobertos.push(format!("{desc} (DEV_{dev}) -> {rel}")); } }
        match &c.catalogo {
            None => { println!("    catálogo: NÃO ACHEI. Pacote sem assinatura."); quebrados += 1; }
            Some(cat) => {
                println!("    catálogo {}: INF {}; {} arquivos batem{}", cat.file_name().unwrap().to_string_lossy(),
                         if c.inf_ok { "intacto" } else { "MEXIDO (fora do catálogo)" }, c.arquivos_ok,
                         if c.fora.is_empty() { String::new() } else { format!(", {} fora: {}", c.fora.len(), c.fora.iter().take(5).cloned().collect::<Vec<_>>().join(", ")) });
                if cfg!(windows) { println!("    assinatura do catálogo: {}", assinatura(cat)); }
                if !c.inf_ok { quebrados += 1; }
            }
        }
    }
    if video == 0 { return Err(format!("não achei INF de vídeo da AMD em {}", pasta.display())); }
    println!("\nteu PC:");
    if pc.is_empty() { println!("  (não li as placas: rode no PC com driver AMD instalado)"); }
    for x in &cobertos { println!("  ✓ {x}"); }
    for (desc, dev) in &pc { if !cobertos.iter().any(|c| c.contains(&format!("DEV_{dev}"))) { println!("  ✗ {desc} (DEV_{dev}) NÃO está em nenhum INF deste pacote"); } }
    let comps = pacote::componentes(&pasta);
    if !comps.is_empty() {
        println!("\ncomponentes do instalador:");
        for c in &comps { println!("  {c}{}", pacote::dispensavel(c).map(|m| format!("   <- {m}, dá pra cortar depois de instalar")).unwrap_or_default()); }
    }
    Ok(if quebrados > 0 {
        format!("ATENÇÃO: {quebrados} INF fora do catálogo. Esse pacote foi mexido: o Windows só instala com a checagem de assinatura desligada. Não recomendo.")
    } else {
        "pacote intacto: a assinatura vale. Pode instalar normal (Setup.exe, opção Mínima), depois rode `nula-win driver depois`.".into()
    })
}

// ---------------- comandos ----------------
fn ajuda() {
    println!("nula-win 0.1: ajustes de jogo pra RX 580 no Windows, com volta atrás.

  nula-win checar                         mostra placas, driver e o estado de cada ajuste
  nula-win aplicar [seguro|forte|extremo] aplica (padrão: seguro). Grava um diário antes.
          --ensaio                        só mostra o que mudaria, sem gravar nada
          --placa 000N                    escolhe a placa na mão
  nula-win desfazer                       volta o último diário
  nula-win desfazer tudo                  volta todos, do mais novo pro mais velho
  nula-win ppt salvar ARQ                 copia a tabela de energia da placa (a do MorePowerTool) pra um arquivo
  nula-win ppt voltar ARQ                 põe de volta uma tabela salva
  nula-win ppt fabrica                    apaga a tabela do registro: a placa volta pra da BIOS dela
  nula-win rebar                          libera o Resizable BAR pra RX 580 no driver (precisa ligar na BIOS também)
  nula-win driver conferir INSTALADOR|PASTA  confere o pacote AMD: assinatura, INF intacto, se cobre tuas placas
  nula-win driver enxugar                 desliga as tarefas AMD de fundo (telemetria, atualizador, Link, ReLive)
  nula-win driver depois [nível]          depois de instalar: enxugar + aplicar o nível (padrão: seguro)
  nula-win msi                            mostra se a placa usa interrupção MSI
  nula-win msi ligar                      liga MSI na RX 580 se o driver deixou desligado (vai pro diário)
  nula-win timer                          Windows 11: volta o timer global de 1 ms pra jogo que não pede sozinho (vai pro diário)
  nula-win memoria                        mostra os pentes de RAM: dois canais? velocidade de fábrica? (só lê)
  nula-win ccx                            mostra os grupos de núcleos (CCX) do processador
  nula-win fixar NOME.exe [--ccx N] [--prioridade alta|acima|normal|abaixo|baixa] [--esperar]
                                          prende um processo num CCX e/ou muda a prioridade, só enquanto ele roda
  nula-win prioridade NOME.exe alta|acima|normal|abaixo|baixa|tirar
                                          prioridade fixa: o Windows aplica toda vez que o programa abre (vai pro diário)
  nula-win dxvk por JOGO.exe PASTA_DXVK [--forcar]  põe o DXVK 2.6.x (que você baixou) na pasta de um jogo DX8 a DX11
  nula-win dxvk tirar PASTA_DO_JOGO       tira e devolve as DLLs originais

Precisa de terminal de administrador pra mudar. Reinicie o PC depois de aplicar ou desfazer:
os valores da placa só são lidos quando o driver sobe. Diários ficam em %ProgramData%\\NulaWin.");
}

fn checar(reg: &dyn Registro, pasta: &Path, forcada: Option<&str>) -> i32 {
    let ps = placas(reg);
    if ps.is_empty() { println!("nenhuma placa AMD no registro."); }
    for p in &ps { println!("placa {}  {}  driver {}", p.sub, p.desc, p.versao); }
    let placa = match escolher(&ps, forcada) { Ok(p) => p, Err(e) => { println!("{e}"); return 1; } };
    println!("\nusando {} ({})\n", placa.sub, placa.desc);
    for n in [Nivel::Seguro, Nivel::Forte, Nivel::Extremo] {
        println!("[{}]", n.nome());
        for a in alvos(n, &placa).iter().zip(ajustes::do_nivel(n)).filter(|(_, aj)| aj.nivel == n).map(|(a, _)| a) {
            let atual = reg.ler(a.raiz, &a.chave, &a.nome);
            let ok = atual.as_ref() == a.novo.as_ref();
            println!("  {} {:<26} agora: {:<14} quer: {}", if ok { "✓" } else { "·" }, a.nome,
                     atual.map(|v| v.mostrar()).unwrap_or("(não tem)".into()), a.novo.as_ref().unwrap().mostrar());
        }
    }
    match reg.ler(Raiz::Hklm, &chave_placa(&placa), PPT) {
        Some(v) => println!("\ntabela de energia no registro: SIM ({} bytes). Alguém (MorePowerTool?) mudou a energia da placa.", v.dados.len()),
        None => println!("\ntabela de energia no registro: não. A placa usa a da BIOS dela."),
    }
    match diario::ativo(pasta) { Some(d) => println!("diário ativo: {}", d.display()), None => println!("nenhum ajuste do nula-win aplicado.") }
    0
}

fn executar(reg: &mut dyn Registro, tar: &mut dyn Tarefas, pasta: &Path, args: &[String]) -> i32 {
    let mut forcada: Option<String> = None;
    let mut ensaio = false;
    let mut resto = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--placa" => { forcada = args.get(i + 1).cloned(); i += 1; }
            "--ensaio" => ensaio = true,
            s => resto.push(s.to_string()),
        }
        i += 1;
    }
    let r: Vec<&str> = resto.iter().map(|s| s.as_str()).collect();
    if r.first() == Some(&"fixar") {
        let mut nome = None; let mut ccx_n = None; let mut prio = None; let mut esperar = false;
        let mut k = 1;
        while k < r.len() {
            match r[k] {
                "--ccx" => { ccx_n = r.get(k + 1).and_then(|x| x.parse::<usize>().ok()); if ccx_n.is_none() { eprintln!("erro: --ccx quer um número"); return 2; } k += 1; }
                "--prioridade" => { prio = r.get(k + 1).copied(); k += 1; }
                "--esperar" => esperar = true,
                x if nome.is_none() => nome = Some(x),
                x => { eprintln!("erro: não entendi {x}"); return 2; }
            }
            k += 1;
        }
        let Some(nome) = nome else { ajuda(); return 2; };
        return match cpu::fixar(nome, ccx_n, prio, esperar) { Ok(m) => { println!("{m}"); 0 } Err(e) => { eprintln!("erro: {e}"); 1 } };
    }
    let forcar = r.contains(&"--forcar");
    let r: Vec<&str> = r.into_iter().filter(|x| *x != "--forcar").collect();
    let placa_r = escolher(&placas(reg), forcada.as_deref());
    let placa = || placa_r.clone();
    let res: Result<String, String> = match r.as_slice() {
        [] | ["ajuda"] | ["--help"] | ["-h"] => { ajuda(); return 0; }
        ["checar"] => return checar(reg, pasta, forcada.as_deref()),
        ["aplicar"] | ["aplicar", _] => (|| {
            let nivel = match r.get(1) { None => Nivel::Seguro, Some(s) => Nivel::de(s).ok_or(format!("nível {s} não existe (seguro, forte, extremo)"))? };
            let p = placa()?;
            let a = alvos(nivel, &p);
            if ensaio {
                for x in &a {
                    println!("{}\\...\\{}: {} -> {}   ({})", x.raiz.nome(), x.nome,
                             reg.ler(x.raiz, &x.chave, &x.nome).map(|v| v.mostrar()).unwrap_or("(não tem)".into()),
                             x.novo.as_ref().unwrap().mostrar(), x.explica);
                }
                if nivel >= Nivel::Forte { println!("plano de energia -> Alto desempenho"); }
                return Ok("ensaio: nada foi gravado".into());
            }
            if let Some(d) = diario::ativo(pasta) {
                eprintln!("aviso: já tem ajuste aplicado ({}). Vou empilhar: cada `desfazer` volta um.", d.display());
            }
            let atual = plano_atual; let trocar = plano_trocar;
            let plano: Option<(&dyn Fn() -> Option<String>, &dyn Fn(&str) -> bool)> = if nivel >= Nivel::Forte { Some((&atual, &trocar)) } else { None };
            let arq = mudar(reg, pasta, &format!("aplicar-{}", nivel.nome()),
                            format!("aplicar {} na placa {} ({})", nivel.nome(), p.sub, p.desc), &a, plano)?;
            Ok(format!("aplicado: {} ajustes do nível {}. Diário: {}\nReinicie o PC. Pra voltar: nula-win desfazer", a.len(), nivel.nome(), arq.display()))
        })(),
        ["desfazer"] | ["desfazer", "tudo"] => (|| {
            let tudo = r.len() == 2;
            let mut n = 0;
            while let Some(d) = diario::ativo(pasta) {
                let k = desfazer_arquivo(reg, tar, &d, Some(&plano_trocar))?;
                println!("desfeito: {} ({k} valores)", d.display());
                n += 1;
                if !tudo { break; }
            }
            if n == 0 { Ok("nada pra desfazer.".into()) } else { Ok("pronto. Reinicie o PC.".into()) }
        })(),
        ["ppt", "salvar", arq] => (|| {
            let p = placa()?;
            let v = reg.ler(Raiz::Hklm, &chave_placa(&p), PPT).ok_or("a placa não tem tabela no registro (está na de fábrica); nada pra salvar")?;
            std::fs::write(arq, &v.dados).map_err(|e| format!("{arq}: {e}"))?;
            Ok(format!("tabela salva em {arq} ({} bytes)", v.dados.len()))
        })(),
        ["ppt", "voltar", arq] => (|| {
            let p = placa()?;
            let dados = std::fs::read(arq).map_err(|e| format!("{arq}: {e}"))?;
            if dados.len() < 64 || dados.len() > 4096 { return Err(format!("{arq} não parece uma tabela de energia ({} bytes)", dados.len())); }
            let a = [Alvo { raiz: Raiz::Hklm, chave: chave_placa(&p), nome: PPT.into(), novo: Some(Valor { tipo: REG_BINARY, dados }), explica: String::new() }];
            let d = mudar(reg, pasta, "ppt-voltar", format!("ppt voltar {arq} na placa {}", p.sub), &a, None)?;
            Ok(format!("tabela posta de volta. Diário: {}. Reinicie o PC.", d.display()))
        })(),
        ["ppt", "fabrica"] => (|| {
            let p = placa()?;
            let a = [Alvo { raiz: Raiz::Hklm, chave: chave_placa(&p), nome: PPT.into(), novo: None, explica: String::new() }];
            let d = mudar(reg, pasta, "ppt-fabrica", format!("ppt fabrica na placa {}", p.sub), &a, None)?;
            Ok(format!("tabela apagada (a de antes está no diário {}). Reinicie o PC.", d.display()))
        })(),
        ["rebar"] | ["rebar", "ligar"] => (|| {
            let p = placa()?;
            let a = alvos_rebar(&p);
            if ensaio { for x in &a { println!("{} -> 1", x.nome); } return Ok("ensaio: nada foi gravado".into()); }
            let d = mudar(reg, pasta, "rebar", format!("rebar na placa {} ({})", p.sub, p.desc), &a, None)?;
            Ok(format!("ReBar liberado no driver. Diário: {}.\nNa BIOS: ligue Above 4G Decoding e Re-Size BAR, CSM desligado. Reinicie.\nConfira no GPU-Z (Resizable BAR: Enabled). Placa de 4 GB: se jogos quebrarem, `nula-win desfazer`.", d.display()))
        })(),
        ["driver", "conferir", c] => driver_conferir(reg, Path::new(c)),
        ["driver", "enxugar"] => enxugar(tar, pasta, ensaio),
        ["driver", "depois"] | ["driver", "depois", _] => (|| {
            let nivel = match r.get(2) { None => Nivel::Seguro, Some(s) => Nivel::de(s).ok_or(format!("nível {s} não existe (seguro, forte, extremo)"))? };
            let m1 = enxugar(tar, pasta, ensaio)?;
            println!("{m1}");
            let p = placa()?;
            let a = alvos(nivel, &p);
            if ensaio { return Ok(format!("ensaio: aplicaria {} ajustes do nível {}", a.len(), nivel.nome())); }
            let atual = plano_atual; let trocar = plano_trocar;
            let plano: Option<(&dyn Fn() -> Option<String>, &dyn Fn(&str) -> bool)> = if nivel >= Nivel::Forte { Some((&atual, &trocar)) } else { None };
            let arq = mudar(reg, pasta, &format!("aplicar-{}", nivel.nome()), format!("aplicar {} na placa {} ({})", nivel.nome(), p.sub, p.desc), &a, plano)?;
            Ok(format!("nível {} aplicado ({} ajustes). Diário: {}\nReinicie o PC. Pra voltar tudo: nula-win desfazer tudo", nivel.nome(), a.len(), arq.display()))
        })(),
        ["msi"] => Ok(msi_estado(reg)),
        ["msi", "ligar"] => (|| {
            let p = placa()?;
            let dev = dev_da_placa(reg, &p).ok_or("não achei o ID da placa (MatchingDeviceId)")?;
            let ks: Vec<String> = chaves_msi(reg, &dev).into_iter().filter(|k| reg.ler(Raiz::Hklm, k, "MSISupported") != Some(Valor::dword(1))).collect();
            if ks.is_empty() { return Ok(format!("{} já está em MSI (ou não achei a chave). Nada a fazer.\n{}", p.desc, msi_estado(reg))); }
            let a: Vec<Alvo> = ks.iter().map(|k| Alvo { raiz: Raiz::Hklm, chave: k.clone(), nome: "MSISupported".into(), novo: Some(Valor::dword(1)), explica: "interrupção MSI".into() }).collect();
            if ensaio { for k in &ks { println!("{k}\\MSISupported -> 1"); } return Ok("ensaio: nada foi gravado".into()); }
            let d = mudar(reg, pasta, "msi", format!("msi na placa {} ({})", p.sub, p.desc), &a, None)?;
            Ok(format!("MSI ligado na {}. Diário: {}. Reinicie.\nSe a tela não voltar: modo de segurança (Shift + Reiniciar) e `nula-win desfazer`.", p.desc, d.display()))
        })(),
        ["timer"] => (|| {
            if !windows_11(reg) { return Err("isso só existe no Windows 11 (build 22000 ou maior)".into()); }
            let a = [Alvo { raiz: Raiz::Hklm, chave: KERNEL.into(), nome: "GlobalTimerResolutionRequests".into(), novo: Some(Valor::dword(1)), explica: "timer global".into() }];
            if ensaio { return Ok("ensaio: GlobalTimerResolutionRequests -> 1".into()); }
            let d = mudar(reg, pasta, "timer", "timer global de 1 ms".into(), &a, None)?;
            Ok(format!("timer global ligado. Diário: {}. Reinicie. Gasta um pouco mais de energia parado.", d.display()))
        })(),
        ["memoria"] => Ok(memoria::do_pc()),
        ["ccx"] => {
            let g = cpu::ccx();
            Ok(g.iter().enumerate().map(|(i, m)| format!("CCX {i}: {}", cpu::mostrar_mascara(*m))).collect::<Vec<_>>().join("\n"))
        }
        ["prioridade", exe, nivel] => (|| {
            let exe = exe_valido(exe)?;
            let novo = classe_ifeo(nivel)?.map(Valor::dword);
            let chave = format!(r"{IFEO}\{exe}\PerfOptions");
            let atual = reg.ler(Raiz::Hklm, &chave, "CpuPriorityClass");
            if atual == novo { return Ok(format!("{exe} já está assim. Nada a fazer.")); }
            if ensaio { return Ok(format!("ensaio: {chave}\\CpuPriorityClass {} -> {}", atual.map(|v| v.mostrar()).unwrap_or("(não tem)".into()), novo.as_ref().map(|v| v.mostrar()).unwrap_or("(apaga)".into()))); }
            let a = [Alvo { raiz: Raiz::Hklm, chave, nome: "CpuPriorityClass".into(), novo, explica: "prioridade fixa".into() }];
            let d = mudar(reg, pasta, "prioridade", format!("prioridade {nivel} em {exe}"), &a, None)?;
            Ok(format!("{exe}: prioridade {nivel} a partir da próxima vez que abrir. Diário: {}. Jogo com anti-cheat pode ignorar.", d.display()))
        })(),
        ["dxvk", "por", exe, dx] => dxvk::por(Path::new(exe), Path::new(dx), forcar, ensaio),
        ["dxvk", "tirar", pasta_jogo] => dxvk::tirar(Path::new(pasta_jogo)),
        _ => { ajuda(); return 2; }
    };
    match res { Ok(m) => { println!("{m}"); 0 } Err(e) => { eprintln!("erro: {e}"); 1 } }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let pasta = std::env::var_os("NULA_WIN_DIARIOS").map(PathBuf::from).unwrap_or_else(diario::pasta);
    #[cfg(windows)]
    let code = executar(&mut registro::Windows, &mut tarefas::Windows, &pasta, &args);
    #[cfg(not(windows))]
    let code = {
        eprintln!("(fora do Windows: usando um registro de mentira com uma RX 580 e a integrada do 4600G)");
        executar(&mut testes_apoio::pc_falso(), &mut testes_apoio::tarefas_falsas(), &pasta, &args)
    };
    std::process::exit(code);
}

#[cfg(any(test, not(windows)))]
mod testes_apoio {
    use super::*;
    use registro::Memoria;
    pub fn pc_falso() -> Memoria {
        let mut m = Memoria::default();
        let c = ajustes::CLASSE_VIDEO;
        for (sub, desc) in [("0000", "AMD Radeon(TM) Graphics"), ("0001", "Radeon RX 580 Series")] {
            let k = format!(r"{c}\{sub}");
            m.escrever(Raiz::Hklm, &k, "ProviderName", &Valor::sz(AMD)).unwrap();
            m.escrever(Raiz::Hklm, &k, "DriverDesc", &Valor::sz(desc)).unwrap();
            m.escrever(Raiz::Hklm, &k, "DriverVersion", &Valor::sz("31.0.21921.1000")).unwrap();
            m.escrever(Raiz::Hklm, &k, "EnableUlps", &Valor::dword(1)).unwrap();
        }
        m.escrever(Raiz::Hklm, &format!(r"{c}\Properties"), "x", &Valor::dword(0)).unwrap();
        m.escrever(Raiz::Hklm, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile", "SystemResponsiveness", &Valor::dword(20)).unwrap();
        m.escrever(Raiz::Hklm, &format!(r"{c}\0000"), "MatchingDeviceId", &Valor::sz("pci\\ven_1002&dev_1636&rev_c9")).unwrap();
        m.escrever(Raiz::Hklm, &format!(r"{c}\0001"), "MatchingDeviceId", &Valor::sz("pci\\ven_1002&dev_67df&rev_e7")).unwrap();
        for (dev, inst) in [("67DF&SUBSYS_E3661DA2&REV_E7", "4&1a2b3c&0&0008"), ("1636&SUBSYS_D0001458&REV_C9", "4&9f8e7d&0&0041")] {
            let k = format!(r"{ENUM_PCI}\VEN_1002&DEV_{dev}\{inst}\{MSI_SUB}");
            m.escrever(Raiz::Hklm, &k, "MessageNumberLimit", &Valor::dword(1)).unwrap();
        }
        m.escrever(Raiz::Hklm, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber", &Valor::sz("26100")).unwrap();
        m.escritas = 0;
        m
    }
    pub fn tarefas_falsas() -> tarefas::Memoria {
        let t = ["\\AMD\\StartCN", "\\AMD\\StartDVR", "\\AMDLinkUpdate", "\\AMDInstallLauncher", "\\Microsoft\\Windows\\Defrag\\ScheduledDefrag", "\\AMD\\AUEPLauncher"];
        tarefas::Memoria { t: t.iter().map(|n| (n.to_string(), true)).collect(), falhar: None }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use registro::Memoria;
    use testes_apoio::{pc_falso, tarefas_falsas};

    fn pasta() -> PathBuf {
        let p = std::env::temp_dir().join(format!("nula-win-teste-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }
    fn a(v: &[&str]) -> Vec<String> { v.iter().map(|s| s.to_string()).collect() }

    #[test]
    fn escolhe_a_rx580_e_nao_a_integrada() {
        let m = pc_falso();
        let p = escolher(&placas(&m), None).unwrap();
        assert_eq!(p.sub, "0001");
        assert!(p.desc.contains("580"));
    }

    #[test]
    fn aplicar_e_desfazer_volta_igualzinho() {
        for nivel in ["seguro", "forte", "extremo"] {
            let mut m = pc_falso();
            let antes = m.mapa.clone();
            let d = pasta();
            assert_eq!(executar(&mut m, &mut tarefas_falsas(), &d, &a(&["aplicar", nivel])), 0);
            assert_ne!(m.mapa, antes);
            assert_eq!(m.ler(Raiz::Hklm, &format!(r"{}\0001", ajustes::CLASSE_VIDEO), "EnableUlps"),
                       Some(if nivel == "seguro" { Valor::dword(1) } else { Valor::dword(0) }));
            // a integrada não foi tocada
            assert_eq!(m.ler(Raiz::Hklm, &format!(r"{}\0000", ajustes::CLASSE_VIDEO), "EnableUlps"), Some(Valor::dword(1)));
            assert_eq!(executar(&mut m, &mut tarefas_falsas(), &d, &a(&["desfazer"])), 0);
            assert_eq!(m.mapa, antes, "nível {nivel}");
            assert!(diario::ativo(&d).is_none());
        }
    }

    #[test]
    fn falha_no_meio_desfaz_sozinho() {
        let mut m = pc_falso();
        let antes = m.mapa.clone();
        m.falhar_na_escrita = Some(5);
        let d = pasta();
        assert_eq!(executar(&mut m, &mut tarefas_falsas(), &d, &a(&["aplicar", "forte"])), 1);
        assert_eq!(m.mapa, antes);
    }

    #[test]
    fn queda_do_programa_e_desfeita_pelo_diario() {
        // simula o programa morrendo depois de gravar o diário e mudar só parte: o diário já está no disco.
        let mut m = pc_falso();
        let antes = m.mapa.clone();
        let d = pasta();
        let p = escolher(&placas(&m), None).unwrap();
        let al = alvos(Nivel::Extremo, &p);
        let mut di = Diario::default();
        for x in &al { di.valores.push(Antigo { raiz: x.raiz, chave: x.chave.clone(), nome: x.nome.clone(), valor: m.ler(x.raiz, &x.chave, &x.nome) }); }
        di.gravar(&d.join("000000000000000000000001-aplicar-extremo.diario")).unwrap();
        for x in al.iter().take(7) { m.escrever(x.raiz, &x.chave, &x.nome, x.novo.as_ref().unwrap()).unwrap(); }
        assert_ne!(m.mapa, antes);
        assert_eq!(executar(&mut m, &mut tarefas_falsas(), &d, &a(&["desfazer"])), 0);
        assert_eq!(m.mapa, antes);
    }

    #[test]
    fn empilha_e_desfaz_tudo() {
        let mut m = pc_falso();
        let antes = m.mapa.clone();
        let d = pasta();
        let ppt: Vec<u8> = (0..200u32).map(|i| i as u8).collect();
        let k = format!(r"{}\0001", ajustes::CLASSE_VIDEO);
        m.escrever(Raiz::Hklm, &k, PPT, &Valor { tipo: REG_BINARY, dados: ppt.clone() }).unwrap();
        let antes_com_ppt = m.mapa.clone();
        assert_eq!(executar(&mut m, &mut tarefas_falsas(), &d, &a(&["aplicar", "seguro"])), 0);
        std::thread::sleep(std::time::Duration::from_millis(5));
        assert_eq!(executar(&mut m, &mut tarefas_falsas(), &d, &a(&["ppt", "fabrica"])), 0);
        assert!(m.ler(Raiz::Hklm, &k, PPT).is_none());
        assert_eq!(executar(&mut m, &mut tarefas_falsas(), &d, &a(&["aplicar", "forte"])), 0);
        assert_eq!(executar(&mut m, &mut tarefas_falsas(), &d, &a(&["desfazer", "tudo"])), 0);
        assert_eq!(m.mapa, antes_com_ppt);
        assert_ne!(m.mapa, antes);
    }

    #[test]
    fn ppt_salvar_e_voltar() {
        let mut m = pc_falso();
        let d = pasta();
        let k = format!(r"{}\0001", ajustes::CLASSE_VIDEO);
        let ppt: Vec<u8> = (0..300u32).map(|i| (i * 7) as u8).collect();
        m.escrever(Raiz::Hklm, &k, PPT, &Valor { tipo: REG_BINARY, dados: ppt.clone() }).unwrap();
        let arq = d.join("minha.ppt");
        assert_eq!(executar(&mut m, &mut tarefas_falsas(), &d, &a(&["ppt", "salvar", arq.to_str().unwrap()])), 0);
        assert_eq!(executar(&mut m, &mut tarefas_falsas(), &d, &a(&["ppt", "fabrica"])), 0);
        assert_eq!(executar(&mut m, &mut tarefas_falsas(), &d, &a(&["ppt", "voltar", arq.to_str().unwrap()])), 0);
        assert_eq!(m.ler(Raiz::Hklm, &k, PPT).unwrap().dados, ppt);
        // arquivo bobo é recusado
        std::fs::write(d.join("ruim.ppt"), b"oi").unwrap();
        assert_eq!(executar(&mut m, &mut tarefas_falsas(), &d, &a(&["ppt", "voltar", d.join("ruim.ppt").to_str().unwrap()])), 1);
    }

    #[test]
    fn diario_texto_ida_e_volta() {
        let di = Diario { descricao: "x".into(), plano: Some("381b4222-f694-41f0-9685-ff5bb260df2e".into()), valores: vec![
            Antigo { raiz: Raiz::Hkcu, chave: r"A\B C".into(), nome: "GPU Priority".into(), valor: Some(Valor::sz("High")) },
            Antigo { raiz: Raiz::Hklm, chave: "K".into(), nome: "N".into(), valor: None }],
            tarefas: vec![(r"\AMD\Start DVR".into(), true), (r"\x".into(), false)] };
        let d2 = Diario::ler_texto(&di.texto()).unwrap();
        assert_eq!(d2.valores, di.valores);
        assert_eq!(d2.tarefas, di.tarefas);
        assert_eq!(d2.plano, di.plano);
    }

    #[test]
    fn acha_guid_em_portugues_e_ingles() {
        assert_eq!(achar_guid("GUID do Esquema de Energia: 381b4222-f694-41f0-9685-ff5bb260df2e  (Equilibrado)").as_deref(),
                   Some("381b4222-f694-41f0-9685-ff5bb260df2e"));
        assert_eq!(achar_guid("Power Scheme GUID: 8C5E7FDA-E8BF-4A96-9A85-A6E23A8C635C  (High performance)").as_deref(),
                   Some("8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c"));
        assert_eq!(achar_guid("nada"), None);
    }

    #[test]
    fn ensaio_nao_grava_nada() {
        let mut m = pc_falso();
        let antes = m.mapa.clone();
        let d = pasta();
        assert_eq!(executar(&mut m, &mut tarefas_falsas(), &d, &a(&["aplicar", "extremo", "--ensaio"])), 0);
        assert_eq!(m.mapa, antes);
        assert!(diario::ativo(&d).is_none());
        let _ = Memoria::default();
    }

    #[test]
    fn enxugar_desliga_so_as_de_fundo_e_desfaz() {
        let d = pasta();
        let mut m = pc_falso();
        let mut t = tarefas_falsas();
        assert_eq!(executar(&mut m, &mut t, &d, &a(&["driver", "enxugar"])), 0);
        let ligadas: Vec<String> = t.t.iter().filter(|(_, l)| *l).map(|(n, _)| n.clone()).collect();
        // StartCN (abre o Adrenalin) e a tarefa do Windows ficam; as 4 de fundo da AMD desligam
        assert_eq!(ligadas, vec![r"\AMD\StartCN".to_string(), r"\Microsoft\Windows\Defrag\ScheduledDefrag".to_string()]);
        assert_eq!(executar(&mut m, &mut t, &d, &a(&["desfazer"])), 0);
        assert!(t.t.iter().all(|(_, l)| *l));
    }

    #[test]
    fn enxugar_que_falha_no_meio_volta_tudo() {
        let d = pasta();
        let mut m = pc_falso();
        let mut t = tarefas_falsas();
        t.falhar = Some(r"\AMDInstallLauncher".into());
        assert_eq!(executar(&mut m, &mut t, &d, &a(&["driver", "enxugar"])), 1);
        assert!(t.t.iter().all(|(_, l)| *l));
        assert!(diario::ativo(&d).is_none());
    }

    #[test]
    fn rebar_e_depois_empilham_e_desfazem() {
        let d = pasta();
        let mut m = pc_falso();
        let mut t = tarefas_falsas();
        let k = format!(r"{}\0001", ajustes::CLASSE_VIDEO);
        assert_eq!(executar(&mut m, &mut t, &d, &a(&["rebar"])), 0);
        assert_eq!(m.ler(Raiz::Hklm, &k, REBAR[0]), Some(Valor::dword(1)));
        assert_eq!(m.ler(Raiz::Hklm, &format!(r"{}\0000", ajustes::CLASSE_VIDEO), REBAR[0]), None, "não mexe na integrada");
        assert_eq!(executar(&mut m, &mut t, &d, &a(&["driver", "depois", "forte"])), 0);
        assert_eq!(m.ler(Raiz::Hklm, &k, "EnableUlps"), Some(Valor::dword(0)));
        assert!(t.t.iter().any(|(_, l)| !*l));
        assert_eq!(executar(&mut m, &mut t, &d, &a(&["desfazer", "tudo"])), 0);
        assert_eq!(m.ler(Raiz::Hklm, &k, REBAR[0]), None);
        assert_eq!(m.ler(Raiz::Hklm, &k, "EnableUlps"), Some(Valor::dword(1)));
        assert!(t.t.iter().all(|(_, l)| *l));
    }

    #[test]
    fn conferir_pacote_acha_as_duas_placas() {
        let d = pasta().join("pkg").join("Packages").join("Drivers").join("Display").join("WT6A_INF");
        std::fs::create_dir_all(&d).unwrap();
        let inf = "[Version]\nClass=Display\nCatalogFile=u1.cat\nDriverVer=11/20/2026,31.0.23019.27006\n[M]\nx=y, PCI\\VEN_1002&DEV_67DF&REV_E7\nz=w, PCI\\VEN_1002&DEV_1636\n";
        let mut cat = vec![1u8; 10];
        cat.extend_from_slice(&hash::sha256(inf.as_bytes()));
        std::fs::write(d.join("u1.cat"), cat).unwrap();
        std::fs::write(d.join("u1.inf"), inf).unwrap();
        let raiz = d.ancestors().nth(4).unwrap().to_path_buf();
        let m = pc_falso();
        let r = driver_conferir(&m, &raiz).unwrap();
        assert!(r.starts_with("pacote intacto"), "{r}");
        std::fs::write(d.join("u1.inf"), inf.replace("REV_E7", "REV_E8")).unwrap();
        assert!(driver_conferir(&m, &raiz).unwrap().starts_with("ATENÇÃO"));
    }

    #[test]
    fn msi_e_timer_ligam_e_desfazem() {
        let d = pasta();
        let mut m = pc_falso();
        let mut t = tarefas_falsas();
        assert_eq!(executar(&mut m, &mut t, &d, &a(&["msi", "ligar"])), 0);
        let k580 = chaves_msi(&m, "67DF");
        assert_eq!(k580.len(), 1);
        assert_eq!(m.ler(Raiz::Hklm, &k580[0], "MSISupported"), Some(Valor::dword(1)));
        assert_eq!(m.ler(Raiz::Hklm, &chaves_msi(&m, "1636")[0], "MSISupported"), None, "não mexe na integrada");
        assert_eq!(executar(&mut m, &mut t, &d, &a(&["msi", "ligar"])), 0, "segunda vez: nada a fazer");
        assert_eq!(executar(&mut m, &mut t, &d, &a(&["timer"])), 0);
        assert_eq!(m.ler(Raiz::Hklm, KERNEL, "GlobalTimerResolutionRequests"), Some(Valor::dword(1)));
        assert_eq!(executar(&mut m, &mut t, &d, &a(&["desfazer", "tudo"])), 0);
        assert_eq!(m.ler(Raiz::Hklm, &k580[0], "MSISupported"), None);
        assert_eq!(m.ler(Raiz::Hklm, KERNEL, "GlobalTimerResolutionRequests"), None);
        m.escrever(Raiz::Hklm, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber", &Valor::sz("19045")).unwrap();
        assert_eq!(executar(&mut m, &mut t, &d, &a(&["timer"])), 1, "Windows 10 não tem");
    }

    #[test]
    fn prioridade_fixa_grava_e_desfaz() {
        let d = pasta();
        let mut m = pc_falso();
        let mut t = tarefas_falsas();
        let k = format!(r"{IFEO}\discord.exe\PerfOptions");
        assert_eq!(executar(&mut m, &mut t, &d, &a(&["prioridade", "discord.exe", "abaixo"])), 0);
        assert_eq!(m.ler(Raiz::Hklm, &k, "CpuPriorityClass"), Some(Valor::dword(5)));
        assert_eq!(executar(&mut m, &mut t, &d, &a(&["prioridade", "C:\\x\\discord.exe", "alta"])), 1, "só o nome");
        assert_eq!(executar(&mut m, &mut t, &d, &a(&["prioridade", "discord.exe", "tempo-real"])), 1);
        assert_eq!(executar(&mut m, &mut t, &d, &a(&["prioridade", "discord.exe", "tirar"])), 0);
        assert_eq!(m.ler(Raiz::Hklm, &k, "CpuPriorityClass"), None);
        assert_eq!(executar(&mut m, &mut t, &d, &a(&["desfazer", "tudo"])), 0);
        assert_eq!(m.ler(Raiz::Hklm, &k, "CpuPriorityClass"), None, "volta pro que era antes de tudo");
    }
}
