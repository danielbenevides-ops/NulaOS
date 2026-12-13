//! As perguntas no terminal. Lê e escreve no /dev/tty, então funciona mesmo
//! com a saída indo pra um log.

use crate::conf::{self, Conf, Relogio};
use crate::disco::{self, Disco};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};

const NEGRITO: &str = "\x1b[1m";
const APAGADO: &str = "\x1b[2m";
const AVISO: &str = "\x1b[33m";
const FIM: &str = "\x1b[0m";

pub struct Tty {
    ler: BufReader<File>,
    esc: File,
}

impl Tty {
    pub fn abrir() -> Result<Tty, String> {
        let f = OpenOptions::new().read(true).write(true).open("/dev/tty").map_err(|e| format!("sem terminal (/dev/tty): {e}. Use --auto ARQUIVO"))?;
        let esc = f.try_clone().map_err(|e| e.to_string())?;
        Ok(Tty { ler: BufReader::new(f), esc })
    }

    pub fn dizer(&mut self, s: &str) {
        let _ = writeln!(self.esc, "{s}");
    }

    fn linha(&mut self) -> Result<String, String> {
        let mut s = String::new();
        let n = self.ler.read_line(&mut s).map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("terminal fechado, nada foi mexido".into());
        }
        Ok(s.trim_end_matches(['\n', '\r']).to_string())
    }

    /// Pergunta com valor padrão entre colchetes.
    pub fn perguntar(&mut self, texto: &str, padrao: &str) -> Result<String, String> {
        let _ = write!(self.esc, "{texto} {APAGADO}[{padrao}]{FIM}: ");
        let _ = self.esc.flush();
        let r = self.linha()?.trim().to_string();
        Ok(if r.is_empty() { padrao.to_string() } else { r })
    }

    /// Repete até `checar` aceitar.
    fn perguntar_ate<F: Fn(&str) -> Result<(), String>>(&mut self, texto: &str, padrao: &str, checar: F) -> Result<String, String> {
        loop {
            let r = self.perguntar(texto, padrao)?;
            match checar(&r) {
                Ok(()) => return Ok(r),
                Err(e) => self.dizer(&format!("  {AVISO}{e}{FIM}")),
            }
        }
    }

    pub fn sim_nao(&mut self, texto: &str, padrao: bool) -> Result<bool, String> {
        loop {
            let r = self.perguntar(texto, if padrao { "s" } else { "n" })?.to_lowercase();
            match r.as_str() {
                "s" | "sim" | "y" | "yes" => return Ok(true),
                "n" | "nao" | "não" | "no" => return Ok(false),
                _ => self.dizer("  responda s ou n"),
            }
        }
    }

    fn eco(&self, ligado: bool) {
        if let Ok(f) = File::open("/dev/tty") {
            let _ = Command::new("stty").arg(if ligado { "echo" } else { "-echo" }).stdin(Stdio::from(f)).status();
        }
    }

    fn senha_uma_vez(&mut self, texto: &str) -> Result<String, String> {
        let _ = write!(self.esc, "{texto}: ");
        let _ = self.esc.flush();
        self.eco(false);
        let r = self.linha();
        self.eco(true);
        let _ = writeln!(self.esc);
        r
    }

    pub fn senha(&mut self) -> Result<String, String> {
        loop {
            let a = self.senha_uma_vez("Senha do usuário (não aparece enquanto digita)")?;
            if a.is_empty() {
                self.dizer("  a senha não pode ser vazia");
                continue;
            }
            if a.contains(':') {
                self.dizer("  a senha não pode ter ':'");
                continue;
            }
            let b = self.senha_uma_vez("Repita a senha")?;
            if a != b {
                self.dizer("  as senhas não batem, de novo");
                continue;
            }
            if a.chars().count() < 6 {
                self.dizer(&format!("  {AVISO}senha curta (menos de 6). Vai assim mesmo.{FIM}"));
            }
            return Ok(a);
        }
    }
}

fn escolher_disco(t: &mut Tty, discos: &[Disco]) -> Result<(String, bool), String> {
    if discos.is_empty() {
        return Err("não achei nenhum disco".into());
    }
    t.dizer(&format!("{NEGRITO}Discos{FIM}"));
    let conteudos: Vec<disco::Conteudo> = discos.iter().map(|d| disco::conteudo(&d.nome)).collect();
    for (i, d) in discos.iter().enumerate() {
        let uso = disco::liberar_live(&d.nome);
        let ct = &conteudos[i];
        let mut nota = if !uso.is_empty() {
            format!("  {AVISO}em uso: {}{FIM}", uso.join(", "))
        } else if d.removivel {
            format!("  {APAGADO}removível{FIM}")
        } else {
            String::new()
        };
        if ct.live {
            nota += &format!("  {NEGRITO}<- este tem a live (VOID_LIVE){FIM}");
        }
        if ct.ntfs {
            nota += &format!("  {AVISO}tem Windows/NTFS{FIM}");
        }
        let modelo = if d.modelo.is_empty() { "?" } else { &d.modelo };
        t.dizer(&format!("  {}) {:<14} {:>9}  {} {}{}", i + 1, d.nome, d.tamanho(), modelo, d.tran, nota));
    }
    // sugere: o disco da live (preparar-ssd.ps1); senão o primeiro livre, fixo e sem NTFS
    let livre = |i: usize| disco::em_uso(&discos[i].nome).is_empty();
    let sugerido = (0..discos.len())
        .find(|&i| conteudos[i].live && !conteudos[i].ntfs && livre(i))
        .or_else(|| (0..discos.len()).find(|&i| livre(i) && !discos[i].removivel && !conteudos[i].ntfs))
        .or_else(|| (0..discos.len()).find(|&i| livre(i) && !conteudos[i].ntfs))
        .or_else(|| (0..discos.len()).find(|&i| livre(i)))
        .unwrap_or(0)
        + 1;
    loop {
        let r = t.perguntar("Em qual disco instalar? (número ou /dev/...)", &sugerido.to_string())?;
        let escolhido = match r.parse::<usize>() {
            Ok(n) if n >= 1 && n <= discos.len() => discos[n - 1].nome.clone(),
            Ok(_) => {
                t.dizer("  número fora da lista");
                continue;
            }
            Err(_) => r,
        };
        let Some(i) = discos.iter().position(|d| d.nome == escolhido) else {
            t.dizer("  esse disco não está na lista");
            continue;
        };
        let uso = disco::liberar_live(&escolhido);
        if !uso.is_empty() {
            t.dizer(&format!("  {AVISO}{escolhido}: {}. Escolha outro.{FIM}", disco::explicar_uso(&uso)));
            continue;
        }
        if conteudos[i].ntfs {
            t.dizer(&format!("  {AVISO}{NEGRITO}{escolhido} tem partição NTFS: pode ser o disco do Windows ou arquivos seus.{FIM}"));
            t.dizer(&format!("  {AVISO}Tudo nele vai ser apagado, o Windows também se estiver nele.{FIM}"));
            if t.perguntar("Digite SIM se é isso mesmo (Enter escolhe outro)", "")? != "SIM" {
                continue;
            }
            return Ok((escolhido, true));
        }
        return Ok((escolhido, false));
    }
}

/// Faz as perguntas e devolve as respostas. Só volta Ok depois de a pessoa
/// digitar APAGAR na tela de resumo.
pub fn perguntar_tudo(zoneinfo: &Path) -> Result<Conf, String> {
    let mut t = Tty::abrir()?;
    let mut c = Conf::default();
    t.dizer("");
    t.dizer(&format!("{NEGRITO}  ∅  Instalar o NulaOS{FIM}"));
    t.dizer(&format!("{APAGADO}  Enter aceita o que está entre colchetes. Ctrl+C sai sem mexer em nada.{FIM}"));
    t.dizer("");
    let discos = disco::listar();
    (c.disco, c.apagar_ntfs) = escolher_disco(&mut t, &discos)?;
    let tinha_live = disco::conteudo(&c.disco).live;
    t.dizer("");
    c.maquina = t.perguntar_ate("Nome do computador", "nula", conf::maquina_valida)?;
    c.usuario = t.perguntar_ate("Seu nome de usuário (minúsculas)", "dani", conf::usuario_valido)?;
    c.nome = t.perguntar("Nome completo (aparece no login)", &c.usuario.clone())?;
    c.senha = t.senha()?;
    loop {
        let f = t.perguntar("Fuso horário (? pra ver os do Brasil)", "America/Fortaleza")?;
        if f == "?" {
            t.dizer("  America/Sao_Paulo  America/Fortaleza  America/Recife  America/Bahia  America/Belem");
            t.dizer("  America/Araguaina (Tocantins)  America/Manaus  America/Cuiaba  America/Porto_Velho");
            t.dizer("  America/Rio_Branco  America/Noronha  UTC");
            continue;
        }
        match conf::fuso_valido(&f, zoneinfo) {
            Ok(()) => {
                c.fuso = f;
                break;
            }
            Err(e) => t.dizer(&format!("  {AVISO}{e}{FIM}")),
        }
    }
    c.teclado = t.perguntar("Teclado no console", "br-abnt2")?;
    c.xkb = t.perguntar("Teclado no desktop (xkb)", "br")?;
    c.entrar_sozinho = t.sim_nao("Entrar sem pedir senha ao ligar?", false)?;
    c.relogio = if t.sim_nao("Tem Windows nesse PC? (deixa o relógio em hora local)", true)? { Relogio::Local } else { Relogio::Utc };
    c.ponto_volta = t.sim_nao("Guardar um ponto de volta da instalação limpa?", true)?;
    t.dizer("  O initramfs só deste PC instala e liga mais rápido, mas o disco não boota fácil em outro PC");
    t.dizer("  (dá pra voltar depois com: sudo nula-instalar --initramfs generico).");
    c.so_este_pc = t.sim_nao("Initramfs só pra este PC?", true)?;

    let d = discos.iter().find(|d| d.nome == c.disco);
    t.dizer("");
    t.dizer(&format!("{NEGRITO}Resumo{FIM}"));
    t.dizer(&format!("  disco      {} ({}, {})", c.disco, d.map(|d| d.tamanho()).unwrap_or_default(), d.map(|d| d.modelo.as_str()).filter(|m| !m.is_empty()).unwrap_or("sem modelo")));
    t.dizer("  partições  1 MiB BIOS, 512 MiB EFI, resto em btrfs (@, @home, @log, @cache) com zstd");
    if tinha_live {
        t.dizer("  a partição VOID_LIVE (a live) também vai embora: a live já está na memória");
    }
    t.dizer(&format!("  máquina    {}   usuário {} ({})", c.maquina, c.usuario, c.nome));
    t.dizer(&format!("  fuso       {}   teclado {} / {}", c.fuso, c.teclado, c.xkb));
    t.dizer(&format!(
        "  login      {}   relógio {}   ponto de volta {}",
        if c.entrar_sozinho { "automático" } else { "com senha" },
        if c.relogio == Relogio::Local { "hora local" } else { "UTC" },
        if c.ponto_volta { "sim" } else { "não" }
    ));
    t.dizer(&format!("  initramfs  {}", if c.so_este_pc { "só deste PC" } else { "genérico (qualquer PC)" }));
    t.dizer("");
    t.dizer(&format!("{AVISO}{NEGRITO}Vou APAGAR TUDO em {} e instalar o NulaOS.{FIM}", c.disco));
    let r = t.perguntar("Digite APAGAR pra continuar", "não")?;
    if r != "APAGAR" {
        return Err("cancelado, nada foi mexido".into());
    }
    Ok(c)
}
