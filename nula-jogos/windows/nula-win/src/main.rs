//! nula-win: o "pacote Nula pra Windows". Aplica e desfaz ajustes de jogo pra RX 580 (Polaris) com um comando.
//! Roda em modo usuário (só registro e powercfg). Não instala driver de kernel e não mexe em assinatura.

mod ajustes;
mod diario;
mod registro;

use ajustes::{Nivel, Onde};
use diario::{Antigo, Diario};
use registro::{Raiz, Registro, Valor, REG_BINARY};
use std::path::{Path, PathBuf};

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
            let _ = desfazer_arquivo(reg, &arq, None);
            return Err(format!("falhou em {}\\{}\\{}: {e}. Desfiz o que já tinha mudado.", a.raiz.nome(), a.chave, a.nome));
        }
    }
    if let Some((_, mudar_plano)) = &plano {
        if !mudar_plano(ajustes::PLANO_ALTO) { eprintln!("aviso: não consegui trocar o plano de energia (o resto ficou aplicado)"); }
    }
    Ok(arq)
}

/// Devolve tudo que um diário registrou, na ordem contrária. Renomeia pra .desfeito se deu tudo certo.
pub fn desfazer_arquivo(reg: &mut dyn Registro, arq: &Path, volta_plano: Option<&dyn Fn(&str) -> bool>) -> Result<usize, String> {
    let t = std::fs::read_to_string(arq).map_err(|e| format!("não li {}: {e}", arq.display()))?;
    let d = Diario::ler_texto(&t)?;
    let mut falhas = Vec::new();
    for a in d.valores.iter().rev() {
        let r = match &a.valor { Some(v) => reg.escrever(a.raiz, &a.chave, &a.nome, v), None => reg.apagar(a.raiz, &a.chave, &a.nome) };
        if let Err(e) = r { falhas.push(format!("{}\\{}\\{}: {e}", a.raiz.nome(), a.chave, a.nome)); }
    }
    if let (Some(p), Some(f)) = (&d.plano, volta_plano) { if !f(p) { falhas.push(format!("plano de energia {p}")); } }
    if !falhas.is_empty() { return Err(format!("não voltei {} itens:\n  {}", falhas.len(), falhas.join("\n  "))); }
    let _ = std::fs::rename(arq, arq.with_extension("desfeito"));
    Ok(d.valores.len())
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

fn executar(reg: &mut dyn Registro, pasta: &Path, args: &[String]) -> i32 {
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
                let k = desfazer_arquivo(reg, &d, Some(&plano_trocar))?;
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
        _ => { ajuda(); return 2; }
    };
    match res { Ok(m) => { println!("{m}"); 0 } Err(e) => { eprintln!("erro: {e}"); 1 } }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let pasta = std::env::var_os("NULA_WIN_DIARIOS").map(PathBuf::from).unwrap_or_else(diario::pasta);
    #[cfg(windows)]
    let code = executar(&mut registro::Windows, &pasta, &args);
    #[cfg(not(windows))]
    let code = {
        eprintln!("(fora do Windows: usando um registro de mentira com uma RX 580 e a integrada do 4600G)");
        executar(&mut testes_apoio::pc_falso(), &pasta, &args)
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
        m.escritas = 0;
        m
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use registro::Memoria;
    use testes_apoio::pc_falso;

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
            assert_eq!(executar(&mut m, &d, &a(&["aplicar", nivel])), 0);
            assert_ne!(m.mapa, antes);
            assert_eq!(m.ler(Raiz::Hklm, &format!(r"{}\0001", ajustes::CLASSE_VIDEO), "EnableUlps"),
                       Some(if nivel == "seguro" { Valor::dword(1) } else { Valor::dword(0) }));
            // a integrada não foi tocada
            assert_eq!(m.ler(Raiz::Hklm, &format!(r"{}\0000", ajustes::CLASSE_VIDEO), "EnableUlps"), Some(Valor::dword(1)));
            assert_eq!(executar(&mut m, &d, &a(&["desfazer"])), 0);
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
        assert_eq!(executar(&mut m, &d, &a(&["aplicar", "forte"])), 1);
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
        assert_eq!(executar(&mut m, &d, &a(&["desfazer"])), 0);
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
        assert_eq!(executar(&mut m, &d, &a(&["aplicar", "seguro"])), 0);
        std::thread::sleep(std::time::Duration::from_millis(5));
        assert_eq!(executar(&mut m, &d, &a(&["ppt", "fabrica"])), 0);
        assert!(m.ler(Raiz::Hklm, &k, PPT).is_none());
        assert_eq!(executar(&mut m, &d, &a(&["aplicar", "forte"])), 0);
        assert_eq!(executar(&mut m, &d, &a(&["desfazer", "tudo"])), 0);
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
        assert_eq!(executar(&mut m, &d, &a(&["ppt", "salvar", arq.to_str().unwrap()])), 0);
        assert_eq!(executar(&mut m, &d, &a(&["ppt", "fabrica"])), 0);
        assert_eq!(executar(&mut m, &d, &a(&["ppt", "voltar", arq.to_str().unwrap()])), 0);
        assert_eq!(m.ler(Raiz::Hklm, &k, PPT).unwrap().dados, ppt);
        // arquivo bobo é recusado
        std::fs::write(d.join("ruim.ppt"), b"oi").unwrap();
        assert_eq!(executar(&mut m, &d, &a(&["ppt", "voltar", d.join("ruim.ppt").to_str().unwrap()])), 1);
    }

    #[test]
    fn diario_texto_ida_e_volta() {
        let di = Diario { descricao: "x".into(), plano: Some("381b4222-f694-41f0-9685-ff5bb260df2e".into()), valores: vec![
            Antigo { raiz: Raiz::Hkcu, chave: r"A\B C".into(), nome: "GPU Priority".into(), valor: Some(Valor::sz("High")) },
            Antigo { raiz: Raiz::Hklm, chave: "K".into(), nome: "N".into(), valor: None }] };
        let d2 = Diario::ler_texto(&di.texto()).unwrap();
        assert_eq!(d2.valores, di.valores);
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
        assert_eq!(executar(&mut m, &d, &a(&["aplicar", "extremo", "--ensaio"])), 0);
        assert_eq!(m.mapa, antes);
        assert!(diario::ativo(&d).is_none());
        let _ = Memoria::default();
    }
}
