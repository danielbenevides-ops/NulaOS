//! /etc/nula-pausa.conf: "chave = valor", # comenta.

#[derive(Clone, Debug, PartialEq)]
pub enum Metodo {
    Auto,
    Cgroup,
    Sinal,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PreCarga {
    /// lê as páginas (process_vm_readv): volta e já solta a cópia do zram
    Ler,
    /// MADV_WILLNEED: o kernel traz, mas a cópia comprimida fica no zram
    Willneed,
    Nao,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub metodo: Metodo,
    pub adotar: bool,
    pub threads: usize,
    pub pre_carga: PreCarga,
    /// true: traz a memória e só depois solta o jogo (volta liso); false: solta já e traz junto
    pub pre_carga_antes: bool,
    pub swap_minimo: u64,
    pub online: Vec<String>,
    pub offline: Vec<String>,
    pub nunca: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        let l = |s: &str| s.split(',').map(|x| x.trim().to_lowercase()).filter(|x| !x.is_empty()).collect();
        Config {
            metodo: Metodo::Auto,
            adotar: true,
            threads: 4,
            pre_carga: PreCarga::Ler,
            pre_carga_antes: true,
            swap_minimo: 256 << 20,
            online: l("cs2, dota2, r5apex.exe, r5apex_dx12.exe, rocketleague.exe, destiny2.exe, \
                       fortniteclient*, eldenring.exe, gta5.exe, gta5_enhanced.exe, overwatch.exe, \
                       marvel-win64-shipping.exe, thefinals.exe, warframe.x64.exe, tslgame.exe"),
            offline: Vec::new(),
            nunca: l("niri, xwayland, xorg, gamescope*, pipewire*, wireplumber, dbus-daemon, dbus-broker, \
                      seatd, elogind*, runit*, runsv*, nulit, udevd, kwin*, sway, foot, nula-*, sshd, login, agetty"),
        }
    }
}

pub fn caminho() -> String {
    std::env::var("NULA_PAUSA_CONF").unwrap_or_else(|_| "/etc/nula-pausa.conf".into())
}

pub fn ler() -> Config {
    let mut c = Config::default();
    let Ok(s) = std::fs::read_to_string(caminho()) else { return c };
    for l in s.lines() {
        let l = l.split('#').next().unwrap_or("").trim();
        let Some((k, v)) = l.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim());
        let lista = || v.split(',').map(|x| x.trim().to_lowercase()).filter(|x| !x.is_empty()).collect();
        match k {
            "metodo" => {
                c.metodo = match v {
                    "cgroup" => Metodo::Cgroup,
                    "sinal" => Metodo::Sinal,
                    _ => Metodo::Auto,
                }
            }
            "adotar" => c.adotar = v == "sim",
            "threads" => c.threads = v.parse().unwrap_or(4).clamp(1, 32),
            "pre_carga" => {
                c.pre_carga = match v {
                    "willneed" => PreCarga::Willneed,
                    "nao" | "não" => PreCarga::Nao,
                    _ => PreCarga::Ler,
                }
            }
            "pre_carga_quando" => c.pre_carga_antes = v != "junto",
            "swap_minimo_mb" => c.swap_minimo = v.parse::<u64>().unwrap_or(256) << 20,
            "online" => c.online = lista(),
            "offline" => c.offline = lista(),
            "nunca" => c.nunca = lista(),
            _ => {}
        }
    }
    c
}

/// Nome bate com algum da lista? "x*" = começa com x. Sem diferença de maiúscula.
pub fn bate(lista: &[String], nome: &str) -> bool {
    let n = nome.to_lowercase();
    lista.iter().any(|p| match p.strip_suffix('*') {
        Some(pre) => n.starts_with(pre),
        None => n == *p,
    })
}

/// Nomes de um processo pra conferir nas listas: comm (cortado em 15 letras pelo kernel)
/// e o nome do executável no argv[0] (o Wine põe "C:\...\Jogo.exe").
pub fn nomes(pid: i32) -> Vec<String> {
    let mut v = vec![crate::sistema::nome(pid)];
    if let Ok(b) = std::fs::read(format!("{}/{}/cmdline", crate::sistema::proc_dir(), pid)) {
        let a0 = String::from_utf8_lossy(b.split(|&c| c == 0).next().unwrap_or(&[])).to_string();
        let base = a0.rsplit(['/', '\\']).next().unwrap_or("").to_string();
        if !base.is_empty() {
            v.push(base);
        }
    }
    v
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn listas() {
        let c = Config::default();
        assert!(bate(&c.online, "CS2"));
        assert!(bate(&c.online, "FortniteClient-Win64-Shipping.exe"));
        assert!(bate(&c.nunca, "pipewire-pulse"));
        assert!(!bate(&c.nunca, "eldenring.exe"));
    }
}
