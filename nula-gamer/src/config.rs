//! Config simples: `chave = valor`, `#` comenta, listas separadas por vírgula.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct Config {
    pub varredura_s: u64,
    pub espera_saida_s: u64,
    pub detectar_exe: bool,
    pub detectar_steam: bool,
    pub detectar_gamescope: bool,
    pub jogos: Vec<String>,
    pub ignorar_exe: Vec<String>,

    pub cpu_epp_eco: String,
    pub cpu_epp_jogo: String,
    pub cpu_governor_eco: String,
    pub cpu_governor_jogo: String,
    pub cpu_boost_eco: Option<bool>,
    pub cpu_boost_jogo: Option<bool>,

    pub gpu_nivel_eco: String,
    pub gpu_nivel_jogo: String,
    pub gpu_perfil_eco: String,
    pub gpu_perfil_jogo: String,
    pub gpu_limite_eco: u32,
    pub gpu_limite_jogo: u32,

    pub nice_jogo: i32,
    pub ionice_jogo: bool,

    pub scx_eco: String,
    pub scx_jogo: String,

    pub pausar_servicos: Vec<String>,
    pub sysctl_jogo: Vec<(String, String)>,
    pub arquivos_jogo: Vec<(String, String)>,

    pub travar_memoria: bool,

    // --- estados novos (ausente/ativo) e níveis do jogo ---
    pub cpu_epp_ausente: String,
    pub cpu_epp_ativo: String,
    pub cpu_governor_ausente: String,
    pub cpu_governor_ativo: String,
    pub cpu_boost_ausente: Option<bool>,
    pub gpu_perfil_ausente: String,
    pub gpu_perfil_ativo: String,
    pub gpu_perfil_leve: String,
    pub gpu_limite_ausente: u32,
    pub gpu_limite_ativo: u32,
    /// % do limite de fábrica em cada nível do jogo (0 = fábrica)
    pub gpu_limite_niveis: [u32; 4],

    // --- sinais ---
    pub amostra_s: f64,
    pub lim: crate::estado::Limiares,
    pub detectar_comportamento: bool,
    /// GPU geral acima disso (%) => procura qual processo está usando
    pub comportamento_gatilho: f32,
    /// fatia da GPU (%) de um processo pra contar como jogo
    pub comportamento_gpu: f32,
    pub ignorar_gpu: Vec<String>,
    pub aprender: bool,

    // --- rodada 2: núcleo do barulho, folga de timer, memória fria ---
    /// "auto" (só quando tem CPU de fundo), "sempre" ou "nao"
    pub nucleo_ruido: String,
    /// CPU de fundo (% da CPU toda) que liga a separação, e abaixo de quanto ela desliga
    pub nucleo_ruido_liga: f32,
    pub nucleo_ruido_desliga: f32,
    /// processos do usuário que nunca vão pro núcleo do barulho
    pub nucleo_ruido_isentos: Vec<String>,
    /// timerslack_ns das threads do jogo (0 = não mexe)
    pub timerslack_jogo: u64,
    /// serviços que ganham folga de timer grande fora do jogo e pageout no ausente
    pub servicos_fundo: Vec<String>,
    pub folga_fundo_ns: u64,
    /// MADV_COLD em processo sem usar CPU há N minutos (0 = desliga)
    pub memoria_fria_min: f64,
    pub pageout_ausente: bool,
}

/// O que aplicar em um modo.
pub struct Perfil<'a> {
    pub epp: &'a str,
    pub governor: &'a str,
    pub boost: Option<bool>,
    pub gpu_nivel: &'a str,
    pub gpu_perfil: &'a str,
    pub gpu_limite: u32,
}

const IGNORAR_PADRAO: &[&str] = &[
    // processos do próprio Wine
    "explorer.exe", "services.exe", "winedevice.exe", "plugplay.exe", "svchost.exe",
    "rpcss.exe", "conhost.exe", "start.exe", "wineboot.exe", "winemenubuilder.exe",
    "tabtip.exe", "rundll32.exe", "cmd.exe", "regedit.exe", "msiexec.exe", "winecfg.exe",
    "iexplore.exe", "mscorsvw.exe", "control.exe", "reg.exe", "taskmgr.exe",
    // clientes e launchers (não são o jogo)
    "steam.exe", "steamwebhelper.exe", "steamservice.exe", "steamerrorreporter.exe",
    "epicgameslauncher.exe", "epicwebhelper.exe", "galaxyclient.exe", "galaxyclient helper.exe",
    "eadesktop.exe", "eabackgroundservice.exe", "upc.exe", "ubisoftconnect.exe",
    "battle.net.exe", "crashreportclient.exe", "unitycrashhandler64.exe",
];

impl Default for Config {
    fn default() -> Self {
        Config {
            varredura_s: 30,
            espera_saida_s: 10,
            detectar_exe: true,
            detectar_steam: true,
            detectar_gamescope: true,
            jogos: vec![],
            ignorar_exe: IGNORAR_PADRAO.iter().map(|s| s.to_string()).collect(),
            cpu_epp_eco: "balance_power".into(),
            cpu_epp_jogo: "performance".into(),
            cpu_governor_eco: "schedutil".into(),
            cpu_governor_jogo: "performance".into(),
            cpu_boost_eco: None,
            cpu_boost_jogo: Some(true),
            gpu_nivel_eco: "auto".into(),
            gpu_nivel_jogo: "manual".into(),
            gpu_perfil_eco: "POWER_SAVING".into(),
            gpu_perfil_jogo: "3D_FULL_SCREEN".into(),
            gpu_limite_eco: 0,
            gpu_limite_jogo: 0,
            nice_jogo: -5,
            ionice_jogo: true,
            scx_eco: String::new(),
            scx_jogo: "scx_lavd --performance".into(),
            pausar_servicos: vec![],
            sysctl_jogo: vec![
                ("vm.compaction_proactiveness".into(), "0".into()),
                ("vm.watermark_scale_factor".into(), "200".into()),
                ("vm.stat_interval".into(), "10".into()),
            ],
            arquivos_jogo: vec![("/sys/kernel/mm/lru_gen/min_ttl_ms".into(), "1000".into())],
            travar_memoria: true,
            cpu_epp_ausente: "power".into(),
            cpu_epp_ativo: "balance_performance".into(),
            cpu_governor_ausente: "powersave".into(),
            cpu_governor_ativo: "schedutil".into(),
            cpu_boost_ausente: Some(false),
            gpu_perfil_ausente: "POWER_SAVING".into(),
            gpu_perfil_ativo: "BOOTUP_DEFAULT".into(),
            gpu_perfil_leve: "BOOTUP_DEFAULT".into(),
            gpu_limite_ausente: 60,
            gpu_limite_ativo: 0,
            gpu_limite_niveis: [55, 70, 85, 0],
            amostra_s: 2.0,
            lim: Default::default(),
            detectar_comportamento: true,
            comportamento_gatilho: 20.0,
            comportamento_gpu: 25.0,
            ignorar_gpu: ["niri", "Xwayland", "kwin_wayland", "gnome-shell", "sway", "Hyprland", "labwc", "weston", "cosmic-comp"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
            aprender: true,
            nucleo_ruido: "auto".into(),
            nucleo_ruido_liga: 5.0,
            nucleo_ruido_desliga: 3.0,
            nucleo_ruido_isentos: [
                "niri", "pipewire", "pipewire-pulse", "wireplumber", "Xwayland", "xwayland-satellite",
                "gamescope", "gamescope-wl", "wineserver", "nula-gamer",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect(),
            timerslack_jogo: 1,
            servicos_fundo: ["syncthing", "crond", "cupsd", "bluetoothd", "udisksd", "upowerd", "colord"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
            folga_fundo_ns: 10_000_000,
            memoria_fria_min: 10.0,
            pageout_ausente: true,
        }
    }
}

fn sim(v: &str) -> Option<bool> {
    match v.trim().to_ascii_lowercase().as_str() {
        "sim" | "s" | "1" | "true" | "on" | "yes" => Some(true),
        "nao" | "não" | "n" | "0" | "false" | "off" | "no" => Some(false),
        _ => None,
    }
}

fn lista(v: &str) -> Vec<String> {
    v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

fn pares(v: &str) -> Vec<(String, String)> {
    lista(v)
        .into_iter()
        .filter_map(|p| p.split_once('=').map(|(a, b)| (a.trim().to_string(), b.trim().to_string())))
        .collect()
}

impl Config {
    pub fn perfil(&self, m: crate::ajustes::Modo) -> Perfil<'_> {
        use crate::ajustes::Modo;
        match m {
            Modo::Ausente => Perfil {
                epp: &self.cpu_epp_ausente,
                governor: &self.cpu_governor_ausente,
                boost: self.cpu_boost_ausente,
                gpu_nivel: &self.gpu_nivel_eco,
                gpu_perfil: &self.gpu_perfil_ausente,
                gpu_limite: self.gpu_limite_ausente,
            },
            Modo::Eco => Perfil {
                epp: &self.cpu_epp_eco,
                governor: &self.cpu_governor_eco,
                boost: self.cpu_boost_eco,
                gpu_nivel: &self.gpu_nivel_eco,
                gpu_perfil: &self.gpu_perfil_eco,
                gpu_limite: self.gpu_limite_eco,
            },
            Modo::Ativo => Perfil {
                epp: &self.cpu_epp_ativo,
                governor: &self.cpu_governor_ativo,
                boost: self.cpu_boost_jogo,
                gpu_nivel: &self.gpu_nivel_eco,
                gpu_perfil: &self.gpu_perfil_ativo,
                gpu_limite: self.gpu_limite_ativo,
            },
            // CPU sempre cheia no jogo (picos de frametime vêm da CPU); a economia vem da GPU
            Modo::Jogo(n) => Perfil {
                epp: &self.cpu_epp_jogo,
                governor: &self.cpu_governor_jogo,
                boost: self.cpu_boost_jogo,
                gpu_nivel: &self.gpu_nivel_jogo,
                gpu_perfil: if n >= 2 { &self.gpu_perfil_jogo } else { &self.gpu_perfil_leve },
                gpu_limite: self.gpu_limite_niveis[(n as usize).min(3)],
            },
        }
    }

    pub fn carregar(caminho: &Path) -> (Config, Vec<String>) {
        let mut c = Config::default();
        let mut avisos = vec![];
        let texto = match fs::read_to_string(caminho) {
            Ok(t) => t,
            Err(_) => {
                avisos.push(format!("sem {}, usando padrões", caminho.display()));
                return (c, avisos);
            }
        };
        let mut kv: HashMap<String, String> = HashMap::new();
        for (n, linha) in texto.lines().enumerate() {
            let l = linha.split('#').next().unwrap_or("").trim();
            if l.is_empty() {
                continue;
            }
            match l.split_once('=') {
                Some((k, v)) => {
                    kv.insert(k.trim().to_string(), v.trim().to_string());
                }
                None => avisos.push(format!("linha {} ignorada: {}", n + 1, l)),
            }
        }
        for (k, v) in kv {
            let v0 = v.clone();
            let num = |v: &str| v.parse::<u64>().ok();
            let ok = match k.as_str() {
                "varredura" => num(&v).map(|x| c.varredura_s = x.max(5)).is_some(),
                "espera_saida" => num(&v).map(|x| c.espera_saida_s = x).is_some(),
                "detectar_exe" => sim(&v).map(|x| c.detectar_exe = x).is_some(),
                "detectar_steam" => sim(&v).map(|x| c.detectar_steam = x).is_some(),
                "detectar_gamescope" => sim(&v).map(|x| c.detectar_gamescope = x).is_some(),
                "jogos" => {
                    c.jogos = lista(&v);
                    true
                }
                "ignorar_exe_extra" => {
                    c.ignorar_exe.extend(lista(&v).into_iter().map(|s| s.to_ascii_lowercase()));
                    true
                }
                "cpu_epp_eco" => { c.cpu_epp_eco = v; true }
                "cpu_epp_jogo" => { c.cpu_epp_jogo = v; true }
                "cpu_governor_eco" => { c.cpu_governor_eco = v; true }
                "cpu_governor_jogo" => { c.cpu_governor_jogo = v; true }
                "cpu_boost_eco" => { c.cpu_boost_eco = sim(&v); true }
                "cpu_boost_jogo" => { c.cpu_boost_jogo = sim(&v); true }
                "gpu_nivel_eco" => { c.gpu_nivel_eco = v; true }
                "gpu_nivel_jogo" => { c.gpu_nivel_jogo = v; true }
                "gpu_perfil_eco" => { c.gpu_perfil_eco = v; true }
                "gpu_perfil_jogo" => { c.gpu_perfil_jogo = v; true }
                "gpu_limite_eco" => v.parse().map(|x: u32| c.gpu_limite_eco = x.min(100)).is_ok(),
                "gpu_limite_jogo" => v.parse().map(|x: u32| c.gpu_limite_jogo = x.min(100)).is_ok(),
                "nice_jogo" => v.parse().map(|x: i32| c.nice_jogo = x.clamp(-20, 0)).is_ok(),
                "ionice_jogo" => sim(&v).map(|x| c.ionice_jogo = x).is_some(),
                "scx_eco" => { c.scx_eco = v; true }
                "scx_jogo" => { c.scx_jogo = v; true }
                "pausar_servicos" => { c.pausar_servicos = lista(&v); true }
                "sysctl_jogo" => { c.sysctl_jogo = pares(&v); true }
                "arquivos_jogo" => { c.arquivos_jogo = pares(&v); true }
                "travar_memoria" => sim(&v).map(|x| c.travar_memoria = x).is_some(),
                "cpu_epp_ausente" => { c.cpu_epp_ausente = v; true }
                "cpu_epp_ativo" => { c.cpu_epp_ativo = v; true }
                "cpu_governor_ausente" => { c.cpu_governor_ausente = v; true }
                "cpu_governor_ativo" => { c.cpu_governor_ativo = v; true }
                "cpu_boost_ausente" => { c.cpu_boost_ausente = sim(&v); true }
                "gpu_perfil_ausente" => { c.gpu_perfil_ausente = v; true }
                "gpu_perfil_ativo" => { c.gpu_perfil_ativo = v; true }
                "gpu_perfil_leve" => { c.gpu_perfil_leve = v; true }
                "gpu_limite_ausente" => v.parse().map(|x: u32| c.gpu_limite_ausente = x.min(100)).is_ok(),
                "gpu_limite_ativo" => v.parse().map(|x: u32| c.gpu_limite_ativo = x.min(100)).is_ok(),
                "gpu_limite_niveis" => {
                    let n: Vec<u32> = lista(&v).iter().filter_map(|x| x.parse().ok()).collect();
                    if n.len() == 4 {
                        for (i, x) in n.into_iter().enumerate() {
                            c.gpu_limite_niveis[i] = x.min(100);
                        }
                        true
                    } else {
                        false
                    }
                }
                "amostra" => v.parse().map(|x: f64| c.amostra_s = x.clamp(0.25, 30.0)).is_ok(),
                "ausente_apos" => v.parse().map(|x: f64| c.lim.ausente_apos_s = x).is_ok(),
                "jogo_ausente_apos" => v.parse().map(|x: f64| c.lim.jogo_ausente_apos_s = x).is_ok(),
                "ativo_psi" => v.parse().map(|x: f32| c.lim.ativo_psi_entra = x).is_ok(),
                "ativo_calmo" => v.parse().map(|x: f64| c.lim.ativo_calmo_s = x).is_ok(),
                "nivel_desce_apos" => v.parse().map(|x: f64| c.lim.nivel_desce_apos_s = x).is_ok(),
                "nivel_minimo" => v.parse().map(|x: u8| c.lim.nivel_minimo = x.min(3)).is_ok(),
                "nucleo_ruido" => matches!(v.as_str(), "auto" | "sempre" | "nao").then(|| c.nucleo_ruido = v.clone()).is_some(),
                "nucleo_ruido_liga" => v.parse().map(|x: f32| c.nucleo_ruido_liga = x).is_ok(),
                "nucleo_ruido_desliga" => v.parse().map(|x: f32| c.nucleo_ruido_desliga = x).is_ok(),
                "nucleo_ruido_isentos_extra" => { c.nucleo_ruido_isentos.extend(lista(&v)); true }
                "timerslack_jogo" => num(&v).map(|x| c.timerslack_jogo = x).is_some(),
                "servicos_fundo" => { c.servicos_fundo = lista(&v); true }
                "folga_fundo_ns" => num(&v).map(|x| c.folga_fundo_ns = x).is_some(),
                "memoria_fria_min" => v.parse().map(|x: f64| c.memoria_fria_min = x.max(0.0)).is_ok(),
                "pageout_ausente" => sim(&v).map(|x| c.pageout_ausente = x).is_some(),
                "detectar_comportamento" => sim(&v).map(|x| c.detectar_comportamento = x).is_some(),
                "comportamento_gatilho" => v.parse().map(|x: f32| c.comportamento_gatilho = x).is_ok(),
                "comportamento_gpu" => v.parse().map(|x: f32| c.comportamento_gpu = x).is_ok(),
                "ignorar_gpu_extra" => { c.ignorar_gpu.extend(lista(&v)); true }
                "aprender" => sim(&v).map(|x| c.aprender = x).is_some(),
                _ => {
                    avisos.push(format!("chave desconhecida: {}", k));
                    true
                }
            };
            if !ok {
                avisos.push(format!("valor inválido em {}: {}", k, v0));
            }
        }
        (c, avisos)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_config() {
        let d = std::env::temp_dir().join(format!("ng-cfg-{}", std::process::id()));
        fs::write(&d, "# x\njogos = minecraft, java\nnice_jogo = -30\ncpu_boost_eco = nao\nsysctl_jogo = a.b=1, c.d = 2\nfoo=1\n").unwrap();
        let (c, av) = Config::carregar(&d);
        assert_eq!(c.jogos, vec!["minecraft", "java"]);
        assert_eq!(c.nice_jogo, -20);
        assert_eq!(c.cpu_boost_eco, Some(false));
        assert_eq!(c.sysctl_jogo.len(), 2);
        assert!(av.iter().any(|a| a.contains("foo")));
        fs::remove_file(d).ok();
    }
}
