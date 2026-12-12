//! Config simples, igual a do nula-gamer: `chave = valor`, `#` comenta.

use std::fs;

#[derive(Debug, Clone)]
pub struct Config {
    /// onde o MangoHud grava os CSV (output_folder do MangoHud)
    pub pasta_mangohud: String,
    /// encurta o CSV do MangoHud quando passa disso (KB); 0 = nunca
    pub encurtar_kb: u64,
    /// arquivo do nula-gamer com "PID NOME" de cada jogo
    pub arquivo_jogos: String,
    /// quadro conta como engasgo se passar de `fator` × mediana...
    pub fator: f64,
    /// ...e de `minimo_ms`
    pub minimo_ms: f64,
    /// quantos quadros entram na mediana móvel
    pub janela_quadros: usize,
    /// ms antes e depois do quadro ruim que entram na conta do culpado
    pub margem_ms: u64,
    /// tempo entre leituras (ms) com jogo aberto
    pub tique_ms: u64,
    /// culpado só é apontado se explicar pelo menos isso (ms)...
    pub culpa_minima_ms: f64,
    /// ...e essa fração do atraso do quadro
    pub culpa_fracao: f64,
    /// notify-send na hora
    pub notificar: bool,
    /// no máximo uma notificação a cada N s
    pub notificar_intervalo_s: u64,
    /// pasta do estado ao vivo (linha pro overlay)
    pub pasta_run: String,
    /// histórico
    pub historico: String,
    /// quantas vezes o mesmo culpado aparece antes de sugerir pausar
    pub sugerir_apos: usize,
    /// config do nula-gamer (só lida, nunca alterada)
    pub conf_gamer: String,
    /// travar a memória do daemon (mlockall)
    pub travar_memoria: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            pasta_mangohud: "/run/nula-engasgo/mangohud".into(),
            encurtar_kb: 1024,
            arquivo_jogos: "/run/nula-gamer/jogos".into(),
            fator: 2.0,
            minimo_ms: 25.0,
            janela_quadros: 120,
            margem_ms: 100,
            tique_ms: 50,
            culpa_minima_ms: 4.0,
            culpa_fracao: 0.25,
            notificar: true,
            notificar_intervalo_s: 10,
            pasta_run: "/run/nula-engasgo".into(),
            historico: "/var/lib/nula-engasgo/historico".into(),
            sugerir_apos: 3,
            conf_gamer: "/etc/nula-gamer.conf".into(),
            travar_memoria: true,
        }
    }
}

fn sim(v: &str) -> Option<bool> {
    match v {
        "sim" | "s" | "1" | "true" | "yes" | "ligado" => Some(true),
        "nao" | "não" | "n" | "0" | "false" | "no" | "desligado" => Some(false),
        _ => None,
    }
}

/// `chave = valor  # comentário` -> (chave, valor)
pub fn linhas(texto: &str) -> Vec<(String, String)> {
    texto
        .lines()
        .filter_map(|l| {
            let l = l.split('#').next().unwrap_or("").trim();
            let (k, v) = l.split_once('=')?;
            Some((k.trim().to_string(), v.trim().to_string()))
        })
        .collect()
}

impl Config {
    pub fn ler(caminho: &str) -> Config {
        let mut c = Config::default();
        let Ok(t) = fs::read_to_string(caminho) else { return c };
        for (k, v) in linhas(&t) {
            let ok = c.aplicar(&k, &v);
            if !ok {
                eprintln!("nula-engasgo: config: ignorei {k} = {v}");
            }
        }
        c
    }

    pub fn aplicar(&mut self, k: &str, v: &str) -> bool {
        macro_rules! num {
            ($campo:expr) => {
                match v.replace(',', ".").parse() {
                    Ok(x) => {
                        $campo = x;
                        true
                    }
                    Err(_) => false,
                }
            };
        }
        macro_rules! bol {
            ($campo:expr) => {
                match sim(v) {
                    Some(x) => {
                        $campo = x;
                        true
                    }
                    None => false,
                }
            };
        }
        match k {
            "pasta_mangohud" => {
                self.pasta_mangohud = v.into();
                true
            }
            "arquivo_jogos" => {
                self.arquivo_jogos = v.into();
                true
            }
            "pasta_run" => {
                self.pasta_run = v.into();
                true
            }
            "historico" => {
                self.historico = v.into();
                true
            }
            "conf_gamer" => {
                self.conf_gamer = v.into();
                true
            }
            "encurtar_kb" => num!(self.encurtar_kb),
            "fator" => num!(self.fator),
            "minimo_ms" => num!(self.minimo_ms),
            "janela_quadros" => num!(self.janela_quadros),
            "margem_ms" => num!(self.margem_ms),
            "tique_ms" => num!(self.tique_ms),
            "culpa_minima_ms" => num!(self.culpa_minima_ms),
            "culpa_fracao" => num!(self.culpa_fracao),
            "notificar_intervalo" => num!(self.notificar_intervalo_s),
            "sugerir_apos" => num!(self.sugerir_apos),
            "notificar" => bol!(self.notificar),
            "travar_memoria" => bol!(self.travar_memoria),
            _ => false,
        }
    }
}

/// serviços que o nula-gamer já pausa no modo jogo (só leitura)
pub fn pausados_no_gamer(conf_gamer: &str) -> Vec<String> {
    let Ok(t) = fs::read_to_string(conf_gamer) else { return vec![] };
    linhas(&t)
        .into_iter()
        .filter(|(k, _)| k == "pausar_servicos")
        .flat_map(|(_, v)| v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect::<Vec<_>>())
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_config_comentada() {
        let mut c = Config::default();
        for (k, v) in linhas("fator = 2,5   # vírgula também vale\nminimo_ms=30\nnotificar = nao\n# nada = 1\n") {
            assert!(c.aplicar(&k, &v), "{k}");
        }
        assert_eq!(c.fator, 2.5);
        assert_eq!(c.minimo_ms, 30.0);
        assert!(!c.notificar);
    }
}
