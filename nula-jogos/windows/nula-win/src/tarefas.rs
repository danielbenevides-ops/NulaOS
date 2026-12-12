//! Tarefas agendadas do pacote AMD que rodam em segundo plano sem ajudar o jogo
//! (telemetria, procurar atualização, AMD Link, gravação ReLive ao ligar).
//! Desligar uma tarefa não apaga nada: `desfazer` liga de volta exatamente as que estavam ligadas.

pub trait Tarefas {
    /// Nome completo (com a pasta, ex.: \AMD\StartDVR) e se está ligada.
    fn listar(&self) -> Vec<(String, bool)>;
    fn definir(&mut self, nome: &str, ligada: bool) -> bool;
}

/// Padrões (sem diferenciar maiúsculas) de tarefas AMD que dá pra cortar, com o motivo.
pub static CORTAR: &[(&str, &str)] = &[
    ("uep", "telemetria (Programa de Experiência do Usuário da AMD)"),
    ("userexperience", "telemetria (Programa de Experiência do Usuário da AMD)"),
    ("update", "procura atualização em segundo plano (atualize na mão pelo Adrenalin)"),
    ("installlauncher", "procura atualização em segundo plano"),
    ("link", "AMD Link (jogar pelo celular); descontinuado"),
    ("dvr", "ReLive ligado junto com o Windows (gravação de fundo usa o codificador da placa)"),
];

pub fn motivo(nome: &str) -> Option<&'static str> {
    let n = nome.to_lowercase();
    if !n.contains("amd") { return None; }
    CORTAR.iter().find(|(p, _)| n.contains(p)).map(|(_, m)| *m)
}

#[cfg(windows)]
pub struct Windows;

#[cfg(windows)]
impl Tarefas for Windows {
    fn listar(&self) -> Vec<(String, bool)> {
        // State em inglês (Ready, Disabled, Running) independe do idioma do Windows
        let cmd = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-ScheduledTask | ForEach-Object { $_.TaskPath + $_.TaskName + '|' + $_.State }";
        let Ok(o) = std::process::Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", cmd]).output() else { return vec![] };
        String::from_utf8_lossy(&o.stdout).lines().filter_map(|l| {
            let (n, e) = l.trim().rsplit_once('|')?;
            Some((n.to_string(), e != "Disabled"))
        }).collect()
    }
    fn definir(&mut self, nome: &str, ligada: bool) -> bool {
        std::process::Command::new("schtasks").args(["/Change", "/TN", nome, if ligada { "/ENABLE" } else { "/DISABLE" }])
            .stdout(std::process::Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
    }
}

/// Pra testes e pra rodar fora do Windows.
#[derive(Default)]
pub struct Memoria { pub t: Vec<(String, bool)>, pub falhar: Option<String> }

impl Tarefas for Memoria {
    fn listar(&self) -> Vec<(String, bool)> { self.t.clone() }
    fn definir(&mut self, nome: &str, ligada: bool) -> bool {
        if self.falhar.as_deref() == Some(nome) { return false; }
        match self.t.iter_mut().find(|(n, _)| n == nome) { Some(x) => { x.1 = ligada; true } None => false }
    }
}
