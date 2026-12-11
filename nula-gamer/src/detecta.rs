//! Decide se um processo é jogo, olhando /proc/<pid>/comm e cmdline.

use crate::config::Config;
use std::fs;

pub struct Proc {
    pub comm: String,
    pub args: Vec<String>,
}

pub fn ler(pid: i32) -> Option<Proc> {
    let comm = fs::read_to_string(format!("/proc/{}/comm", pid)).ok()?;
    let raw = fs::read(format!("/proc/{}/cmdline", pid)).unwrap_or_default();
    let args = raw
        .split(|b| *b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect();
    Some(Proc { comm: comm.trim_end().to_string(), args })
}

/// Último pedaço de um caminho Unix ou Windows (C:\x\jogo.exe -> jogo.exe).
fn base(s: &str) -> &str {
    s.rsplit(['/', '\\']).next().unwrap_or(s)
}

/// Devolve o motivo se o processo for jogo.
pub fn eh_jogo(p: &Proc, c: &Config) -> Option<String> {
    if c.jogos.iter().any(|j| j == &p.comm) {
        return Some(format!("lista de jogos ({})", p.comm));
    }
    if c.detectar_gamescope && (p.comm == "gamescope" || p.comm == "gamescope-wl") {
        return Some("gamescope".into());
    }
    if c.detectar_steam
        && p.comm == "reaper"
        && p.args.iter().any(|a| a == "SteamLaunch")
    {
        let app = p.args.iter().find(|a| a.starts_with("AppId=")).cloned().unwrap_or_default();
        return Some(format!("Steam {}", app));
    }
    if c.detectar_exe {
        // Wine reescreve argv[0] pro caminho do .exe; o comm vira o nome (cortado em 15).
        let a0 = p.args.first().map(|s| base(s).to_ascii_lowercase()).unwrap_or_default();
        let cand = if a0.ends_with(".exe") {
            a0
        } else if p.comm.to_ascii_lowercase().ends_with(".exe") {
            p.comm.to_ascii_lowercase()
        } else {
            return None;
        };
        if !c.ignorar_exe.iter().any(|i| i.eq_ignore_ascii_case(&cand)) {
            return Some(format!("Windows {}", cand));
        }
    }
    None
}

pub fn pids() -> Vec<i32> {
    let mut v = vec![];
    if let Ok(rd) = fs::read_dir("/proc") {
        for e in rd.flatten() {
            if let Some(n) = e.file_name().to_str().and_then(|s| s.parse().ok()) {
                v.push(n);
            }
        }
    }
    v
}

#[cfg(test)]
mod testes {
    use super::*;

    fn p(comm: &str, args: &[&str]) -> Proc {
        Proc { comm: comm.into(), args: args.iter().map(|s| s.to_string()).collect() }
    }

    #[test]
    fn regras() {
        let c = Config::default();
        assert!(eh_jogo(&p("eldenring.exe", &["Z:\\jogos\\ER\\eldenring.exe"]), &c).is_some());
        assert!(eh_jogo(&p("wine64-preload", &["C:\\Games\\Hades\\Hades.exe", "-x"]), &c).is_some());
        assert!(eh_jogo(&p("explorer.exe", &["C:\\windows\\explorer.exe", "/desktop"]), &c).is_none());
        assert!(eh_jogo(&p("steamwebhelper", &["C:\\x\\steamwebhelper.exe"]), &c).is_none());
        assert!(eh_jogo(&p("reaper", &["/s/reaper", "SteamLaunch", "AppId=570", "--"]), &c).is_some());
        assert!(eh_jogo(&p("reaper", &["/s/reaper", "outra"]), &c).is_none());
        assert!(eh_jogo(&p("bash", &["bash"]), &c).is_none());
        assert!(eh_jogo(&p("gamescope", &["gamescope", "--", "x"]), &c).is_some());
        let mut c2 = Config::default();
        c2.jogos = vec!["java".into()];
        assert!(eh_jogo(&p("java", &["java", "-jar", "mc.jar"]), &c2).is_some());
    }
}
