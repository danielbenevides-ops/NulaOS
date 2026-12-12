//! Máquina de estados contínua: ausente < eco < ativo < jogo(nível 0..3).
//! Função pura (só números entram, modo sai), pra dar pra testar com tempo simulado.
//!
//! Histerese em tudo: subir é rápido, descer é lento. Assim não fica oscilando e
//! o jogo nunca espera o daemon pra ganhar potência.

use crate::ajustes::Modo;

#[derive(Clone, Debug)]
pub struct Limiares {
    /// sem teclado/mouse/controle há N s (e sem som, GPU e CPU calmas) => ausente
    pub ausente_apos_s: f64,
    /// jogo aberto mas ninguém mexe há N s (jogo esquecido no menu) => nível mínimo. 0 desliga
    pub jogo_ausente_apos_s: f64,
    /// PSI cpu "some avg10" (%) pra entrar no ativo, e abaixo do qual conta como calmo
    pub ativo_psi_entra: f32,
    pub ativo_psi_sai: f32,
    /// GPU ocupada (%) fora de jogo pra entrar no ativo / contar como calma
    pub ativo_gpu_entra: f32,
    pub ativo_gpu_sai: f32,
    /// tempo calmo pra sair do ativo
    pub ativo_calmo_s: f64,
    /// controle de potência no jogo (GPU ocupada %, média móvel)
    pub nivel_cheio_acima: f32,
    pub nivel_sobe_acima: f32,
    pub nivel_desce_abaixo: f32,
    pub nivel_desce_apos_s: f64,
    pub nivel_minimo: u8,
}

impl Default for Limiares {
    fn default() -> Self {
        Limiares {
            ausente_apos_s: 300.0,
            jogo_ausente_apos_s: 600.0,
            ativo_psi_entra: 10.0,
            ativo_psi_sai: 3.0,
            ativo_gpu_entra: 40.0,
            ativo_gpu_sai: 15.0,
            ativo_calmo_s: 20.0,
            nivel_cheio_acima: 90.0,
            nivel_sobe_acima: 80.0,
            nivel_desce_abaixo: 55.0,
            nivel_desce_apos_s: 15.0,
            nivel_minimo: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Entradas {
    pub agora_s: f64,
    pub ocioso_s: f64,
    pub psi_cpu: f32,
    pub gpu: f32,
    /// última leitura crua da GPU (sem média): usada só pra SUBIR rápido
    pub gpu_pico: f32,
    pub audio: bool,
    pub tem_jogo: bool,
    /// nível que a memória lembra pra esse jogo (None = começa cheio)
    pub nivel_inicial: Option<u8>,
}

pub const NIVEL_MAX: u8 = 3;

#[derive(Debug)]
pub struct Maquina {
    pub modo: Modo,
    quente_seguidas: u8,
    calmo_desde: Option<f64>,
    baixo_desde: Option<f64>,
    ultimo_t: Option<f64>,
    /// segundos em cada nível desde que o jogo abriu (pra aprender)
    pub tempo_nivel: [f64; 4],
}

impl Maquina {
    pub fn nova() -> Maquina {
        Maquina { modo: Modo::Eco, quente_seguidas: 0, calmo_desde: None, baixo_desde: None, ultimo_t: None, tempo_nivel: [0.0; 4] }
    }

    /// Nível em que o jogo passou mais tempo (o que a memória guarda).
    pub fn nivel_tipico(&self) -> Option<u8> {
        let tot: f64 = self.tempo_nivel.iter().sum();
        if tot < 5.0 {
            return None;
        }
        let (i, _) = self.tempo_nivel.iter().enumerate().fold((3, -1.0), |a, (i, t)| if *t > a.1 { (i, *t) } else { a });
        Some(i as u8)
    }

    pub fn passo(&mut self, e: &Entradas, l: &Limiares) -> Modo {
        let dt = self.ultimo_t.map(|t| (e.agora_s - t).max(0.0)).unwrap_or(0.0);
        self.ultimo_t = Some(e.agora_s);
        if let Modo::Jogo(n) = self.modo {
            self.tempo_nivel[n as usize] += dt;
        }

        if e.tem_jogo {
            let n = match self.modo {
                Modo::Jogo(n) => self.controle(n, e, l),
                _ => {
                    // acabou de entrar: começa no nível lembrado e zera o controle
                    self.baixo_desde = None;
                    self.tempo_nivel = [0.0; 4];
                    e.nivel_inicial.unwrap_or(NIVEL_MAX).min(NIVEL_MAX)
                }
            };
            let n = if l.jogo_ausente_apos_s > 0.0 && e.ocioso_s >= l.jogo_ausente_apos_s { l.nivel_minimo } else { n };
            self.modo = Modo::Jogo(n);
            return self.modo;
        }

        let quente = e.psi_cpu >= l.ativo_psi_entra || e.gpu >= l.ativo_gpu_entra;
        let calmo = e.psi_cpu < l.ativo_psi_sai && e.gpu < l.ativo_gpu_sai;
        self.quente_seguidas = if quente { self.quente_seguidas.saturating_add(1) } else { 0 };

        if e.ocioso_s >= l.ausente_apos_s && !e.audio && calmo {
            self.calmo_desde = None;
            self.modo = Modo::Ausente;
            return self.modo;
        }
        self.modo = match self.modo {
            Modo::Ativo => {
                if calmo {
                    let d = *self.calmo_desde.get_or_insert(e.agora_s);
                    if e.agora_s - d >= l.ativo_calmo_s {
                        self.calmo_desde = None;
                        Modo::Eco
                    } else {
                        Modo::Ativo
                    }
                } else {
                    self.calmo_desde = None;
                    Modo::Ativo
                }
            }
            // duas amostras quentes seguidas pra subir (um pico só não conta)
            _ if self.quente_seguidas >= 2 => Modo::Ativo,
            _ => Modo::Eco,
        };
        self.modo
    }

    /// Controle de potência dentro do jogo: sobe rápido, desce devagar.
    /// Baixar o limite da GPU faz ela ficar mais ocupada (mesmo trabalho, clock menor):
    /// é realimentação negativa, então assenta numa faixa entre desce_abaixo e sobe_acima.
    fn controle(&mut self, n: u8, e: &Entradas, l: &Limiares) -> u8 {
        // subir olha a leitura crua (reage em 1 amostra); descer olha a média (não cai por 1 quadro leve)
        let sobe = e.gpu.max(e.gpu_pico);
        if sobe >= l.nivel_cheio_acima {
            self.baixo_desde = None;
            return NIVEL_MAX;
        }
        if sobe >= l.nivel_sobe_acima {
            self.baixo_desde = None;
            return (n + 1).min(NIVEL_MAX);
        }
        if e.gpu < l.nivel_desce_abaixo && n > l.nivel_minimo {
            let d = *self.baixo_desde.get_or_insert(e.agora_s);
            if e.agora_s - d >= l.nivel_desce_apos_s {
                self.baixo_desde = Some(e.agora_s);
                return n - 1;
            }
            return n;
        }
        self.baixo_desde = None;
        n
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn e(t: f64) -> Entradas {
        Entradas { agora_s: t, ..Default::default() }
    }

    #[test]
    fn eco_ativo_com_histerese() {
        let l = Limiares::default();
        let mut m = Maquina::nova();
        assert_eq!(m.passo(&e(0.0), &l), Modo::Eco);
        // um pico só de PSI não sobe
        assert_eq!(m.passo(&Entradas { psi_cpu: 30.0, ..e(2.0) }, &l), Modo::Eco);
        assert_eq!(m.passo(&e(4.0), &l), Modo::Eco);
        // dois seguidos sobem
        m.passo(&Entradas { psi_cpu: 30.0, ..e(6.0) }, &l);
        assert_eq!(m.passo(&Entradas { psi_cpu: 30.0, ..e(8.0) }, &l), Modo::Ativo);
        // entre os limiares (5%) fica ativo: não oscila
        for t in 0..20 {
            assert_eq!(m.passo(&Entradas { psi_cpu: 5.0, ..e(10.0 + t as f64) }, &l), Modo::Ativo);
        }
        // calmo por menos de 20 s continua ativo, depois desce
        assert_eq!(m.passo(&e(40.0), &l), Modo::Ativo);
        assert_eq!(m.passo(&e(59.0), &l), Modo::Ativo);
        assert_eq!(m.passo(&e(60.0), &l), Modo::Eco);
    }

    #[test]
    fn ausente_e_volta() {
        let l = Limiares::default();
        let mut m = Maquina::nova();
        assert_eq!(m.passo(&Entradas { ocioso_s: 299.0, ..e(0.0) }, &l), Modo::Eco);
        assert_eq!(m.passo(&Entradas { ocioso_s: 300.0, ..e(1.0) }, &l), Modo::Ausente);
        // tocando música não é ausente
        assert_eq!(m.passo(&Entradas { ocioso_s: 900.0, audio: true, ..e(2.0) }, &l), Modo::Eco);
        assert_eq!(m.passo(&Entradas { ocioso_s: 900.0, ..e(3.0) }, &l), Modo::Ausente);
        // compilando sozinho também não
        m.passo(&Entradas { ocioso_s: 900.0, psi_cpu: 20.0, ..e(4.0) }, &l);
        assert_eq!(m.passo(&Entradas { ocioso_s: 900.0, psi_cpu: 20.0, ..e(5.0) }, &l), Modo::Ativo);
        // mexeu no mouse: sai na hora
        m.passo(&Entradas { ocioso_s: 900.0, ..e(100.0) }, &l);
        assert_eq!(m.passo(&Entradas { ocioso_s: 900.0, ..e(101.0) }, &l), Modo::Ausente);
        assert_eq!(m.passo(&Entradas { ocioso_s: 0.0, ..e(102.0) }, &l), Modo::Eco);
    }

    #[test]
    fn controle_de_potencia_no_jogo() {
        let l = Limiares::default();
        let mut m = Maquina::nova();
        let j = |t: f64, gpu: f32| Entradas { tem_jogo: true, gpu, gpu_pico: gpu, agora_s: t, ..Default::default() };
        // jogo novo começa cheio
        assert_eq!(m.passo(&j(0.0, 10.0), &l), Modo::Jogo(3));
        // indie a 60 fps com GPU em 30%: desce um nível a cada 15 s
        assert_eq!(m.passo(&j(1.0, 30.0), &l), Modo::Jogo(3));
        assert_eq!(m.passo(&j(15.0, 30.0), &l), Modo::Jogo(3));
        assert_eq!(m.passo(&j(16.0, 30.0), &l), Modo::Jogo(2));
        assert_eq!(m.passo(&j(31.0, 30.0), &l), Modo::Jogo(1));
        // na faixa boa (60%) para de descer
        for t in 32..80 {
            assert_eq!(m.passo(&j(t as f64, 60.0), &l), Modo::Jogo(1));
        }
        // cena pesada: 82% sobe um, 95% vai direto pro cheio
        assert_eq!(m.passo(&j(80.0, 82.0), &l), Modo::Jogo(2));
        m.passo(&j(81.0, 60.0), &l);
        assert_eq!(m.passo(&j(82.0, 95.0), &l), Modo::Jogo(3));
        // pico cru com média ainda baixa também sobe na hora
        m.passo(&j(83.0, 60.0), &l);
        assert_eq!(m.passo(&Entradas { gpu_pico: 97.0, ..j(83.5, 70.0) }, &l), Modo::Jogo(3));
        // nível típico = onde passou mais tempo (o 1)
        assert_eq!(m.nivel_tipico(), Some(1));
        // jogo esquecido no menu, ninguém mexe há 10 min: nível mínimo
        assert_eq!(m.passo(&Entradas { ocioso_s: 600.0, ..j(90.0, 99.0) }, &l), Modo::Jogo(0));
        assert_eq!(m.passo(&j(91.0, 99.0), &l), Modo::Jogo(3));
        // fechou o jogo
        assert_eq!(m.passo(&e(100.0), &l), Modo::Eco);
        // jogo que a memória conhece começa no nível lembrado
        assert_eq!(m.passo(&Entradas { nivel_inicial: Some(1), ..j(200.0, 0.0) }, &l), Modo::Jogo(1));
    }
}
