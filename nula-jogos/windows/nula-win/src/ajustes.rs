//! Tabela de ajustes. Cada um diz onde mexe, o valor, o nível de risco e por quê.
//! Ganhos aqui NÃO foram medidos na RX 580: confirme com o roteiro de teste e desfaça o que não ajudar.

use crate::registro::{Raiz, Valor};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Nivel { Seguro, Forte, Extremo }

impl Nivel {
    pub fn de(s: &str) -> Option<Nivel> {
        match s { "seguro" => Some(Nivel::Seguro), "forte" => Some(Nivel::Forte), "extremo" => Some(Nivel::Extremo), _ => None }
    }
    pub fn nome(self) -> &'static str { match self { Nivel::Seguro => "seguro", Nivel::Forte => "forte", Nivel::Extremo => "extremo" } }
}

#[derive(Clone, Copy)]
pub enum Onde {
    /// Chave do driver da placa (HKLM\...\Class\{4d36e968...}\000N), achada na hora.
    Placa,
    Fixo(Raiz, &'static str),
}

#[derive(Clone, Copy)]
pub enum V { D(u32), S(&'static str) }

pub struct Ajuste {
    pub nivel: Nivel,
    pub onde: Onde,
    pub nome: &'static str,
    pub valor: V,
    pub explica: &'static str,
}

impl Ajuste {
    pub fn valor(&self) -> Valor { match self.valor { V::D(d) => Valor::dword(d), V::S(s) => Valor::sz(s) } }
}

pub const CLASSE_VIDEO: &str = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
const MMCSS: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile";
const MMCSS_JOGOS: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile\Tasks\Games";

use Nivel::*; use Onde::*; use V::*;

pub static AJUSTES: &[Ajuste] = &[
    // ---------- seguro: o Windows já tem esses botões, aqui só liga/desliga de uma vez ----------
    Ajuste { nivel: Seguro, onde: Fixo(Raiz::Hkcu, r"Software\Microsoft\GameBar"), nome: "AutoGameModeEnabled", valor: D(1),
             explica: "Modo de Jogo do Windows ligado (é o padrão; garante que ninguém desligou)" },
    Ajuste { nivel: Seguro, onde: Fixo(Raiz::Hkcu, r"System\GameConfigStore"), nome: "GameDVR_Enabled", valor: D(0),
             explica: "desliga a gravação em segundo plano da Xbox Game Bar (ela fica gravando e usa o codificador da placa)" },
    Ajuste { nivel: Seguro, onde: Fixo(Raiz::Hkcu, r"Software\Microsoft\Windows\CurrentVersion\GameDVR"), nome: "AppCaptureEnabled", valor: D(0),
             explica: "mesma coisa, pelo outro interruptor que o Windows usa" },
    Ajuste { nivel: Seguro, onde: Fixo(Raiz::Hklm, MMCSS), nome: "SystemResponsiveness", valor: D(10),
             explica: "MMCSS reserva 10% da CPU pra tarefas de fundo em vez de 20% (padrão)" },
    Ajuste { nivel: Seguro, onde: Fixo(Raiz::Hklm, MMCSS_JOGOS), nome: "GPU Priority", valor: D(8),
             explica: "prioridade de GPU da categoria Jogos do MMCSS" },
    Ajuste { nivel: Seguro, onde: Fixo(Raiz::Hklm, MMCSS_JOGOS), nome: "Priority", valor: D(6),
             explica: "prioridade de CPU da categoria Jogos do MMCSS" },
    Ajuste { nivel: Seguro, onde: Fixo(Raiz::Hklm, MMCSS_JOGOS), nome: "Scheduling Category", valor: S("High"),
             explica: "categoria de escalonamento alta pros jogos que usam MMCSS" },
    Ajuste { nivel: Seguro, onde: Fixo(Raiz::Hklm, MMCSS_JOGOS), nome: "SFIO Priority", valor: S("High"),
             explica: "prioridade de disco alta pros jogos que usam MMCSS" },
    Ajuste { nivel: Seguro, onde: Placa, nome: "ReportAnalytics", valor: D(0),
             explica: "driver AMD não manda telemetria" },
    // ---------- forte: costuma ajudar resposta e 1% low, gasta um pouco mais parado ----------
    Ajuste { nivel: Forte, onde: Fixo(Raiz::Hklm, r"SYSTEM\CurrentControlSet\Control\PriorityControl"), nome: "Win32PrioritySeparation", valor: D(0x26),
             explica: "fatias de tempo curtas e reforço 3x pro programa em primeiro plano (o jogo)" },
    Ajuste { nivel: Forte, onde: Placa, nome: "EnableUlps", valor: D(0),
             explica: "desliga o ULPS (estado de energia ultrabaixa da placa); evita a placa demorar a acordar" },
    Ajuste { nivel: Forte, onde: Placa, nome: "EnableUlps_NA", valor: S("0"),
             explica: "mesma coisa, no valor de texto que alguns drivers leem" },
    Ajuste { nivel: Forte, onde: Placa, nome: "PP_SclkDeepSleepDisable", valor: D(1),
             explica: "o clock dos shaders não entra em sono profundo: sobe mais rápido quando o jogo pede (gasta mais parado)" },
    Ajuste { nivel: Forte, onde: Placa, nome: "StutterMode", valor: D(0),
             explica: "desliga o 'stutter mode' da memória de vídeo parada (diz-se que corta piscadas e micro-travadas; gasta mais parado)" },
    // ---------- extremo: só pra comparar no roteiro. Mais calor e consumo parado; ganho não comprovado ----------
    Ajuste { nivel: Extremo, onde: Placa, nome: "PP_ForceHighDPMLevel", valor: D(1),
             explica: "trava a placa no clock máximo SEMPRE, até parada. Esquenta e gasta mais. Só pra teste" },
    Ajuste { nivel: Extremo, onde: Placa, nome: "DisableGfxClockGating", valor: D(1), explica: "não desliga o clock de partes ociosas da GPU" },
    Ajuste { nivel: Extremo, onde: Placa, nome: "DisablePowerGating", valor: D(1), explica: "não corta a energia de partes ociosas da GPU" },
    Ajuste { nivel: Extremo, onde: Placa, nome: "DisableGfxCGPowerGating", valor: D(1), explica: "idem, bloco gráfico" },
    Ajuste { nivel: Extremo, onde: Placa, nome: "DisableStaticGfxMGPowerGating", valor: D(1), explica: "idem, gating estático" },
    Ajuste { nivel: Extremo, onde: Placa, nome: "DisableDynamicGfxMGPowerGating", valor: D(1), explica: "idem, gating dinâmico" },
    Ajuste { nivel: Extremo, onde: Placa, nome: "DisableCpPowerGating", valor: D(1), explica: "idem, processador de comandos" },
];

/// Plano de energia "Alto desempenho" do Windows (GUID fixo).
pub const PLANO_ALTO: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";

pub fn do_nivel(n: Nivel) -> impl Iterator<Item = &'static Ajuste> { AJUSTES.iter().filter(move |a| a.nivel <= n) }
