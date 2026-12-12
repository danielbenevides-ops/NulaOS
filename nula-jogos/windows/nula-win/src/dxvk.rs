//! Põe o DXVK (DirectX 8/9/10/11 por cima de Vulkan) na pasta de UM jogo, e tira de volta.
//! Não baixa nada: usa a pasta do DXVK que você baixou. Só copia DLLs pra pasta do jogo,
//! guarda as que já estavam lá como `*.nula-antes` e anota tudo em `nula-dxvk.txt`.
//! Na RX 580 com o driver do Windows, o DXVK 2.7 em diante não funciona (falta VK_KHR_maintenance5),
//! então só aceita até o 2.6.x.

use std::path::{Path, PathBuf};

pub const MANIFESTO: &str = "nula-dxvk.txt";
const ANTES: &str = "nula-antes";
static ANTICHEAT: &[&str] = &["easyanticheat", "battleye", "xigncode", "gameguard", "anticheat"];
/// Pastas que juntam vários jogos: a busca de anti-cheat para antes delas.
static TOPO: &[&str] = &["common", "steamapps", "epic games", "program files", "program files (x86)", "games", "jogos"];

/// 32 ou 64 bits, lendo o cabeçalho PE do .exe.
pub fn arquitetura(exe: &[u8]) -> Result<&'static str, String> {
    if exe.len() < 0x40 || &exe[0..2] != b"MZ" { return Err("não parece um .exe do Windows".into()); }
    let pe = u32::from_le_bytes(exe[0x3c..0x40].try_into().unwrap()) as usize;
    if exe.len() < pe + 6 || &exe[pe..pe + 4] != b"PE\0\0" { return Err("cabeçalho PE quebrado".into()); }
    match u16::from_le_bytes([exe[pe + 4], exe[pe + 5]]) {
        0x014c => Ok("x32"),
        0x8664 => Ok("x64"),
        m => Err(format!("arquitetura {m:#x} não suportada")),
    }
}

fn contem(h: &[u8], agulha: &str) -> bool {
    let a = agulha.as_bytes();
    h.windows(a.len()).any(|w| w.eq_ignore_ascii_case(a))
}

/// Quais DLLs do DXVK o jogo usa, procurando o nome da DLL do DirectX dentro do .exe.
pub fn dlls_do_jogo(exe: &[u8]) -> Result<Vec<&'static str>, String> {
    let mut v = Vec::new();
    if contem(exe, "d3d8.dll") { v.extend(["d3d8.dll", "d3d9.dll"]); }
    if contem(exe, "d3d9.dll") { v.push("d3d9.dll"); }
    if contem(exe, "d3d10") { v.extend(["d3d10core.dll", "d3d11.dll", "dxgi.dll"]); }
    if contem(exe, "d3d11.dll") { v.extend(["d3d11.dll", "dxgi.dll"]); }
    v.sort(); v.dedup();
    if v.is_empty() {
        return Err(if contem(exe, "d3d12.dll") { "o jogo é DirectX 12: o DXVK não cobre (isso é o vkd3d-proton, só no Linux)".into() }
                   else { "não achei DirectX 8/9/10/11 no .exe (pode ser OpenGL, Vulkan ou um lançador; aponte o .exe do jogo de verdade)".into() });
    }
    Ok(v)
}

/// Versão pelo nome da pasta (dxvk-2.6.2). None se não der pra saber.
pub fn versao(pasta: &Path) -> Option<(u32, u32)> {
    let n = pasta.file_name()?.to_string_lossy().to_lowercase();
    let r = n.split("dxvk-").nth(1)?;
    let mut p = r.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty()).map(|s| s.parse::<u32>().ok());
    Some((p.next()??, p.next().flatten().unwrap_or(0)))
}

/// Procura sinais de anti-cheat na pasta do .exe e acima dela, até a raiz do jogo
/// (no Unreal o .exe fica em Jogo/Binaries/Win64 e o anti-cheat na raiz).
pub fn anticheat(pasta: &Path) -> Option<String> {
    for p in pasta.ancestors().take(4) {
        let nome = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        if nome.is_empty() || TOPO.contains(&nome.as_str()) { break; }
        let Ok(rd) = std::fs::read_dir(p) else { continue };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_lowercase();
            if ANTICHEAT.iter().any(|a| n.contains(a)) { return Some(e.path().display().to_string()); }
        }
    }
    None
}

fn antes(p: &Path) -> PathBuf { PathBuf::from(format!("{}.{ANTES}", p.display())) }

pub fn por(exe: &Path, dxvk: &Path, forcar: bool, ensaio: bool) -> Result<String, String> {
    let bytes = std::fs::read(exe).map_err(|e| format!("{}: {e}", exe.display()))?;
    let arq = arquitetura(&bytes)?;
    let dlls = dlls_do_jogo(&bytes)?;
    let pasta = exe.parent().ok_or("caminho do .exe sem pasta")?;
    if pasta.join(MANIFESTO).exists() { return Err(format!("já tem DXVK do nula-win aqui. Tire antes: nula-win dxvk tirar \"{}\"", pasta.display())); }
    let mut avisos = Vec::new();
    match versao(dxvk) {
        Some((ma, mi)) if (ma, mi) >= (2, 7) && !forcar => return Err(format!(
            "DXVK {ma}.{mi}: do 2.7 em diante não roda na RX 580 com o driver do Windows (falta VK_KHR_maintenance5). Baixe o 2.6.x.")),
        Some(_) => {}
        None => avisos.push("não sei a versão pelo nome da pasta; use o DXVK 2.6.x (o 2.7+ não roda na RX 580 no Windows)".to_string()),
    }
    if let Some(a) = anticheat(pasta) {
        if !forcar { return Err(format!("achei anti-cheat ({a}). Trocar DLL do DirectX em jogo online com anti-cheat pode dar ban. Não vou pôr. (--forcar só se o jogo for offline)")); }
        avisos.push(format!("anti-cheat em {a}: só use offline"));
    }
    let origem = dxvk.join(arq);
    for d in &dlls { if !origem.join(d).is_file() { return Err(format!("falta {} na pasta do DXVK ({})", d, origem.display())); } }
    if ensaio {
        return Ok(format!("ensaio: copiaria {} ({arq}) de {} pra {}{}", dlls.join(", "), origem.display(), pasta.display(),
                          avisos.iter().map(|a| format!("\naviso: {a}")).collect::<String>()));
    }
    let mut feito: Vec<(String, bool)> = Vec::new();
    let desfaz = |feito: &[(String, bool)]| for (d, tinha) in feito.iter().rev() {
        let alvo = pasta.join(d);
        let _ = std::fs::remove_file(&alvo);
        if *tinha { let _ = std::fs::rename(antes(&alvo), &alvo); }
    };
    for d in &dlls {
        let alvo = pasta.join(d);
        let tinha = alvo.exists();
        let r = (|| -> std::io::Result<()> {
            if tinha {
                if antes(&alvo).exists() { return Err(std::io::Error::other(format!("{} já existe", antes(&alvo).display()))); }
                std::fs::rename(&alvo, antes(&alvo))?;
            }
            std::fs::copy(origem.join(d), &alvo)?;
            Ok(())
        })();
        match r {
            Ok(()) => feito.push((d.to_string(), tinha)),
            Err(e) => {
                if tinha && !alvo.exists() { let _ = std::fs::rename(antes(&alvo), &alvo); }
                desfaz(&feito);
                return Err(format!("falhou em {d}: {e}. Voltei o que já tinha copiado."));
            }
        }
    }
    let txt: String = feito.iter().map(|(d, t)| format!("{d}|{}\n", *t as u8)).collect();
    if let Err(e) = std::fs::write(pasta.join(MANIFESTO), txt) { desfaz(&feito); return Err(format!("não gravei {MANIFESTO}: {e}. Voltei tudo.")); }
    Ok(format!("DXVK posto ({arq}): {}. Pra tirar: nula-win dxvk tirar \"{}\"{}", dlls.join(", "), pasta.display(),
               avisos.iter().map(|a| format!("\naviso: {a}")).collect::<String>()))
}

pub fn tirar(pasta: &Path) -> Result<String, String> {
    let pasta = if pasta.is_file() { pasta.parent().unwrap_or(pasta) } else { pasta };
    let m = pasta.join(MANIFESTO);
    let t = std::fs::read_to_string(&m).map_err(|_| format!("não tem DXVK do nula-win em {}", pasta.display()))?;
    let mut falhas = Vec::new();
    let mut n = 0;
    for l in t.lines().rev() {
        let Some((d, tinha)) = l.split_once('|') else { continue };
        if d.contains(['/', '\\']) || d.contains("..") { falhas.push(format!("linha estranha: {l}")); continue; }
        let alvo = pasta.join(d);
        if let Err(e) = std::fs::remove_file(&alvo) { if alvo.exists() { falhas.push(format!("{d}: {e}")); continue; } }
        if tinha == "1" { if let Err(e) = std::fs::rename(antes(&alvo), &alvo) { falhas.push(format!("{d} (original): {e}")); continue; } }
        n += 1;
    }
    if !falhas.is_empty() { return Err(format!("não voltei tudo:\n  {}", falhas.join("\n  "))); }
    let _ = std::fs::remove_file(&m);
    Ok(format!("DXVK tirado: {n} DLLs, as originais voltaram."))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn exe(maquina: u16, texto: &str) -> Vec<u8> {
        let mut v = vec![0u8; 0x80];
        v[0..2].copy_from_slice(b"MZ");
        v[0x3c..0x40].copy_from_slice(&0x40u32.to_le_bytes());
        v[0x40..0x44].copy_from_slice(b"PE\0\0");
        v[0x44..0x46].copy_from_slice(&maquina.to_le_bytes());
        v.extend_from_slice(texto.as_bytes());
        v
    }
    fn montar(nome: &str, dxvk_nome: &str) -> (PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("nula-dxvk-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let jogo = base.join("Jogo");
        let dx = base.join(dxvk_nome);
        for a in ["x32", "x64"] {
            std::fs::create_dir_all(dx.join(a)).unwrap();
            for d in ["d3d8.dll", "d3d9.dll", "d3d10core.dll", "d3d11.dll", "dxgi.dll"] { std::fs::write(dx.join(a).join(d), format!("dxvk {a} {d}")).unwrap(); }
        }
        std::fs::create_dir_all(&jogo).unwrap();
        (jogo, dx)
    }

    #[test]
    fn le_arquitetura_e_api() {
        assert_eq!(arquitetura(&exe(0x14c, "")).unwrap(), "x32");
        assert_eq!(arquitetura(&exe(0x8664, "")).unwrap(), "x64");
        assert_eq!(dlls_do_jogo(&exe(0x14c, "..D3D9.DLL..")).unwrap(), vec!["d3d9.dll"]);
        assert_eq!(dlls_do_jogo(&exe(0x8664, "d3d11.dll")).unwrap(), vec!["d3d11.dll", "dxgi.dll"]);
        assert!(dlls_do_jogo(&exe(0x8664, "d3d12.dll")).unwrap_err().contains("12"));
        assert_eq!(versao(Path::new("/x/dxvk-2.6.2")), Some((2, 6)));
        assert_eq!(versao(Path::new("/x/dxvk-2.7")), Some((2, 7)));
        assert_eq!(versao(Path::new("/x/coisas")), None);
    }

    #[test]
    fn poe_e_tira_guardando_a_dll_que_ja_tinha() {
        let (jogo, dx) = montar("ok", "dxvk-2.6.2");
        std::fs::write(jogo.join("gta.exe"), exe(0x14c, "d3d9.dll")).unwrap();
        std::fs::write(jogo.join("d3d9.dll"), "original do jogo").unwrap();
        let r = por(&jogo.join("gta.exe"), &dx, false, false).unwrap();
        assert!(r.contains("x32"), "{r}");
        assert_eq!(std::fs::read_to_string(jogo.join("d3d9.dll")).unwrap(), "dxvk x32 d3d9.dll");
        assert!(por(&jogo.join("gta.exe"), &dx, false, false).is_err(), "não põe duas vezes");
        tirar(&jogo).unwrap();
        assert_eq!(std::fs::read_to_string(jogo.join("d3d9.dll")).unwrap(), "original do jogo");
        assert!(!jogo.join(MANIFESTO).exists());
        assert_eq!(std::fs::read_dir(&jogo).unwrap().count(), 2);
    }

    #[test]
    fn recusa_dxvk_novo_e_anticheat() {
        let (jogo, dx) = montar("recusa", "dxvk-2.7.1");
        std::fs::write(jogo.join("j.exe"), exe(0x8664, "d3d11.dll")).unwrap();
        assert!(por(&jogo.join("j.exe"), &dx, false, false).unwrap_err().contains("2.7"));
        let (jogo, dx) = montar("ac", "dxvk-2.6.2");
        std::fs::write(jogo.join("j.exe"), exe(0x8664, "d3d11.dll")).unwrap();
        std::fs::create_dir_all(jogo.join("EasyAntiCheat")).unwrap();
        assert!(por(&jogo.join("j.exe"), &dx, false, false).unwrap_err().contains("anti-cheat"));
        assert!(!jogo.join("d3d11.dll").exists());
    }
}
