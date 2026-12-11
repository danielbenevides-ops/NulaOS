//! nula-senha: agente de autenticação do polkit pro NulaOS (o que aparece
//! quando um programa pede senha de administrador: pkexec, montar disco etc.).
//!
//! Funciona como o polkit-gnome/lxpolkit, só que sem GTK: fala D-Bus e Wayland
//! direto no socket. Quem confere a senha é o polkit-agent-helper-1 do próprio
//! polkit (setuid, PAM do sistema); este programa nunca vê /etc/shadow e só
//! guarda a senha no tempo de mandar pro ajudante, num buffer travado na RAM e
//! zerado em seguida.
//!
//! Defesas: instância única, RAM travada depois de subir (fica residente sem ir
//! pra swap), senha em buffer fixo travado, prioridade alta, uma janela por vez
//! (pedidos novos fazem fila), Esc sempre cancela, ajudante morto = falha.
//!
//! Uso: nula-senha [--processo PID] [--sem-defesa]
//!   --processo PID  registra pra um processo (como pkttyagent --process), em vez da sessão

mod dbus;

use dbus::{Barramento, Esc, Ler, Msg};
use nula_defensivo::prioridade::Perfil;
use nula_defensivo::segredo::Segredo;
use nula_defensivo::sinais::Sinais;
use nula_defensivo::unica::{self, Instancia};
use nula_defensivo::{blindar, falha, fixar, laco};
use nula_tela::cor;
use nula_tela::desenho::{quebrar, Tela};
use nula_tela::shm::Buffer;
use nula_tela::teclado::{Tecla, Teclado};
use nula_tela::wl::{self, Args, Conexao};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::os::unix::process::CommandExt;

const NOME: &str = "nula-senha";
const CAMINHO: &str = "/org/nula/Senha";
const AUTORIDADE: &str = "org.freedesktop.PolicyKit1";
const PERFIL: Perfil = Perfil {
    nice: -5,
    tempo_real: 0,
    io_tempo_real: true,
    oom_adj: -900,
    cgroup: Some("nula.reservado"),
    memoria_minima: 32 << 20,
};
const LARG: usize = 560;
const ALT: usize = 230;

struct Pedido {
    msg: Msg,
    cookie: String,
    mensagem: String,
    usuario: String,
}

struct Ajudante {
    filho: Child,
    entrada: ChildStdin,
    saida: ChildStdout,
    buf: Vec<u8>,
    pediu_senha: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Fase {
    Digitando,
    Verificando,
    Errada,
}

#[derive(Default)]
struct Janela {
    sup: u32,
    camada: u32,
    buffers: [Option<Buffer>; 2],
    configurada: bool,
    quadro: u32,
    pendente: bool,
}

struct Tela_ {
    c: Conexao,
    reg: u32,
    compositor: u32,
    shm: u32,
    seat: u32,
    teclado: u32,
    camadas: u32,
    xkb: Option<Teclado>,
}

struct App {
    bus: Barramento,
    tela: Option<Tela_>,
    fila: VecDeque<Pedido>,
    atual: Option<Pedido>,
    ajudante: Option<Ajudante>,
    janela: Janela,
    senha: Segredo,
    fase: Fase,
    aviso: String,
    enviar_ao_pedir: bool,
    medir: bool,
}

fn agora() -> u64 {
    laco::agora_ns()
}

fn tempo_inicio(pid: u32) -> u64 {
    let s = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    s.rsplit_once(')')
        .and_then(|(_, r)| r.split_whitespace().nth(19))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

fn ajudante_caminho() -> &'static str {
    for c in [
        "/usr/libexec/polkit-agent-helper-1",
        "/usr/lib/polkit-1/polkit-agent-helper-1",
        "/usr/libexec/polkit-1/polkit-agent-helper-1",
        "/usr/lib/polkit/polkit-agent-helper-1",
    ] {
        if std::path::Path::new(c).exists() {
            return c;
        }
    }
    "/usr/libexec/polkit-agent-helper-1"
}

fn nome_do_uid(uid: u32) -> Option<String> {
    unsafe {
        let pw = libc::getpwuid(uid);
        if pw.is_null() {
            return None;
        }
        Some(std::ffi::CStr::from_ptr((*pw).pw_name).to_string_lossy().into_owned())
    }
}

/// Corpo de (sa{sv}) com o "sujeito" do registro: sessão ou processo.
fn sujeito(c: &mut Esc, processo: Option<u32>) {
    c.estrutura();
    match processo {
        Some(pid) => {
            c.s("unix-process").arr_ini(8);
            c.estrutura().s("pid").g("u").u(pid);
            c.estrutura().s("start-time").g("t").t(tempo_inicio(pid));
            c.arr_fim();
        }
        None => {
            let sessao = std::env::var("XDG_SESSION_ID").unwrap_or_default();
            c.s("unix-session").arr_ini(8);
            c.estrutura().s("session-id").g("s").s(&sessao);
            c.arr_fim();
        }
    }
}

fn main() {
    falha::instalar(NOME);
    let mut sem_defesa = false;
    let mut processo = None;
    let v: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < v.len() {
        match v[i].as_str() {
            "--sem-defesa" => sem_defesa = true,
            "--processo" => {
                processo = v.get(i + 1).and_then(|p| p.parse().ok());
                i += 1;
            }
            _ => {
                println!("uso: nula-senha [--processo PID] [--sem-defesa]");
                return;
            }
        }
        i += 1;
    }
    let _unica = match unica::garantir("senha", b"oi") {
        Ok(Instancia::Primeira(l)) => Some(l),
        Ok(Instancia::JaExiste { .. }) => {
            eprintln!("{NOME}: já tem um agente rodando");
            return;
        }
        Err(_) => None,
    };
    let mut rel = blindar(if sem_defesa { &Perfil::NENHUM } else { &PERFIL });
    if !sem_defesa {
        // Sessão própria = grupo de CPU próprio (autogroup): o que mais rodar na
        // sessão de quem abriu o agente não divide a CPU com ele. Falha (e tudo
        // bem) se já for líder de grupo, como quando roda direto de um shell.
        unsafe { libc::setsid() };
    }
    let sinais = Sinais::capturar(&[libc::SIGTERM, libc::SIGINT, libc::SIGHUP]).ok();

    let mut bus = Barramento::sistema().unwrap_or_else(|e| {
        eprintln!("{NOME}: sem D-Bus do sistema: {e}");
        std::process::exit(1)
    });
    let mut c = Esc::new();
    sujeito(&mut c, processo);
    let lingua = std::env::var("LANG").unwrap_or_else(|_| "pt_BR.UTF-8".into());
    c.s(&lingua).s(CAMINHO);
    let serial = bus
        .chamar(AUTORIDADE, "/org/freedesktop/PolicyKit1/Authority", "org.freedesktop.PolicyKit1.Authority", "RegisterAuthenticationAgent", "(sa{sv})ss", &c.b)
        .unwrap_or(0);
    let mut adiadas = Vec::new();
    loop {
        let m = bus.receber().unwrap_or_else(|e| {
            eprintln!("{NOME}: D-Bus caiu: {e}");
            std::process::exit(1)
        });
        if m.resposta_a == serial && (m.tipo == dbus::RETORNO || m.tipo == dbus::ERRO) {
            if m.tipo == dbus::ERRO {
                let t = Ler::new(&m.corpo, 0).s().to_string();
                eprintln!("{NOME}: o polkit recusou o registro: {} {t}", m.erro);
                std::process::exit(1);
            }
            break;
        }
        adiadas.push(m);
    }

    let mut app = App {
        bus,
        tela: None,
        fila: VecDeque::new(),
        atual: None,
        ajudante: None,
        janela: Janela::default(),
        senha: Segredo::new(),
        fase: Fase::Digitando,
        aviso: String::new(),
        enviar_ao_pedir: false,
        medir: std::env::var_os("NULA_SENHA_MEDIR").is_some(),
    };
    app.conectar_tela();
    if !sem_defesa {
        rel.memoria_travada = fixar::travar_exceto(&["memfd:nula-tela"]);
        fixar::pre_tocar_pilha(128 * 1024);
        nula_defensivo::prioridade::aplicar_cgroup(&PERFIL, &mut rel.prioridade);
    }
    if std::env::var_os("NULA_SENHA_RELATORIO").is_some() {
        eprintln!("{NOME}: registrado ({}), defesa {rel}", app.bus.nome);
    }
    for m in adiadas {
        app.mensagem(m);
    }

    let mut dados = Vec::with_capacity(4096);
    loop {
        let fds = [
            (app.bus.sock.as_raw_fd(), libc::POLLIN),
            (app.tela.as_ref().map(|t| t.c.as_raw_fd()).unwrap_or(-1), libc::POLLIN),
            (app.ajudante.as_ref().map(|a| a.saida.as_raw_fd()).unwrap_or(-1), libc::POLLIN),
            (sinais.as_ref().map(|s| s.as_raw_fd()).unwrap_or(-1), libc::POLLIN),
        ];
        let mut prontos = [false; 8];
        if laco::esperar(&fds, &mut prontos, -1).is_err() {
            continue;
        }
        if prontos[0] {
            match app.bus.ler() {
                Ok(true) => {}
                _ => {
                    eprintln!("{NOME}: D-Bus do sistema fechou");
                    std::process::exit(1)
                }
            }
            while let Some(m) = app.bus.pronta() {
                app.mensagem(m);
            }
        }
        if prontos[1] {
            let ok = app.tela.as_mut().map(|t| matches!(t.c.ler(), Ok(n) if n > 0)).unwrap_or(false);
            if !ok {
                // Compositor sumiu: cancela o que estiver aberto e segue sem tela.
                app.tela = None;
                app.janela = Janela::default();
                app.cancelar_atual("sem tela");
            } else {
                while let Some((obj, op)) = app.tela.as_mut().and_then(|t| t.c.proximo(&mut dados)) {
                    app.evento(obj, op, &dados);
                }
            }
        }
        if prontos[2] {
            app.ler_ajudante();
        }
        if prontos[3] {
            if sinais.as_ref().and_then(|s| s.proximo()).is_some() {
                app.cancelar_atual("agente saindo");
                let mut c = Esc::new();
                sujeito(&mut c, processo);
                c.s(CAMINHO);
                let _ = app.bus.chamar(AUTORIDADE, "/org/freedesktop/PolicyKit1/Authority", "org.freedesktop.PolicyKit1.Authority", "UnregisterAuthenticationAgent", "(sa{sv})s", &c.b);
                std::process::exit(0);
            }
        }
        if let Some(t) = app.tela.as_mut() {
            t.c.enviar().ok();
        }
    }
}

impl App {
    fn conectar_tela(&mut self) {
        let Ok(mut c) = Conexao::conectar() else { return };
        let reg = c.registro();
        let cb = c.sincronizar();
        self.tela = Some(Tela_ { c, reg, compositor: 0, shm: 0, seat: 0, teclado: 0, camadas: 0, xkb: None });
        let mut d = Vec::new();
        'fora: loop {
            let t = self.tela.as_mut().unwrap();
            t.c.enviar().ok();
            if !matches!(t.c.ler(), Ok(n) if n > 0) {
                self.tela = None;
                return;
            }
            while let Some((obj, op)) = self.tela.as_mut().unwrap().c.proximo(&mut d) {
                if obj == cb {
                    break 'fora;
                }
                self.evento(obj, op, &d);
            }
        }
        let t = self.tela.as_ref().unwrap();
        if t.camadas == 0 || t.shm == 0 {
            eprintln!("{NOME}: compositor sem wlr-layer-shell; sem janela de senha");
            self.tela = None;
        }
    }

    fn mensagem(&mut self, m: Msg) {
        if m.tipo != dbus::CHAMADA {
            return;
        }
        if m.caminho != CAMINHO || m.interface != "org.freedesktop.PolicyKit1.AuthenticationAgent" {
            let _ = self.bus.responder_erro(&m, "org.freedesktop.DBus.Error.UnknownMethod", "método desconhecido");
            return;
        }
        match m.membro.as_str() {
            "BeginAuthentication" => {
                let t0 = agora();
                let mut l = Ler::new(&m.corpo, 0);
                let _acao = l.s().to_string();
                let mensagem = l.s().to_string();
                let _icone = l.s();
                l.pular("a{ss}");
                let cookie = l.s().to_string();
                let meu = unsafe { libc::getuid() };
                let mut uids = Vec::new();
                let fim = l.arr(8);
                while l.p < fim {
                    l.estrutura();
                    let tipo = l.s().to_string();
                    let f2 = l.arr(8);
                    while l.p < f2 {
                        l.estrutura();
                        let k = l.s().to_string();
                        let sig = l.g().to_string();
                        if tipo == "unix-user" && k == "uid" && sig == "u" {
                            uids.push(l.u());
                        } else {
                            l.pular(&sig);
                        }
                    }
                }
                // Prefere o próprio usuário; senão root; senão o primeiro da lista.
                let uid = if uids.contains(&meu) { Some(meu) } else if uids.contains(&0) { Some(0) } else { uids.first().copied() };
                let Some(usuario) = uid.and_then(nome_do_uid) else {
                    let _ = self.bus.responder_erro(&m, "org.freedesktop.PolicyKit1.Error.Failed", "nenhuma identidade usável");
                    return;
                };
                if self.medir {
                    eprintln!("{NOME}: pedido {t0}");
                }
                self.fila.push_back(Pedido { msg: m, cookie, mensagem, usuario });
                if self.atual.is_none() {
                    self.proximo();
                }
            }
            "CancelAuthentication" => {
                let cookie = Ler::new(&m.corpo, 0).s().to_string();
                if self.atual.as_ref().is_some_and(|p| p.cookie == cookie) {
                    self.cancelar_atual("cancelado pelo sistema");
                } else if let Some(i) = self.fila.iter().position(|p| p.cookie == cookie) {
                    let p = self.fila.remove(i).unwrap();
                    let _ = self.bus.responder_erro(&p.msg, "org.freedesktop.PolicyKit1.Error.Cancelled", "cancelado");
                }
                let _ = self.bus.responder(&m);
            }
            _ => {
                let _ = self.bus.responder_erro(&m, "org.freedesktop.DBus.Error.UnknownMethod", "método desconhecido");
            }
        }
    }

    fn proximo(&mut self) {
        let Some(p) = self.fila.pop_front() else { return };
        if self.tela.is_none() {
            self.conectar_tela();
        }
        if self.tela.is_none() {
            let _ = self.bus.responder_erro(&p.msg, "org.freedesktop.PolicyKit1.Error.Failed", "sem tela pra pedir a senha");
            return self.proximo();
        }
        self.fase = Fase::Digitando;
        self.aviso.clear();
        self.senha.limpar();
        self.atual = Some(p);
        if !self.iniciar_ajudante() {
            return self.terminar(false, "não consegui rodar o polkit-agent-helper-1");
        }
        self.abrir_janela();
    }

    fn iniciar_ajudante(&mut self) -> bool {
        let Some(p) = self.atual.as_ref() else { return false };
        let mut cmd = Command::new(ajudante_caminho());
        // Sessão própria = grupo de CPU próprio (autogroup do kernel). Sem isso o
        // ajudante (que calcula o hash da senha, a parte pesada) divide a CPU com
        // tudo que estiver na mesma sessão, inclusive um jogo ou compilação aberta dali.
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
        let filho = cmd
            .arg(&p.usuario)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut filho) = filho else { return false };
        let mut entrada = filho.stdin.take().unwrap();
        let saida = filho.stdout.take().unwrap();
        // O cookie vai pela entrada (não aparece no ps).
        if entrada.write_all(format!("{}\n", p.cookie).as_bytes()).is_err() {
            return false;
        }
        self.enviar_ao_pedir = false;
        self.ajudante = Some(Ajudante { filho, entrada, saida, buf: Vec::new(), pediu_senha: false });
        true
    }

    fn matar_ajudante(&mut self) {
        if let Some(mut a) = self.ajudante.take() {
            // O ajudante é setuid root: o kill costuma falhar e ele sai sozinho
            // depois do SUCCESS/FAILURE. Esperar por ele aqui atrasava a resposta
            // pro polkit, então quem espera é uma thread à parte.
            let _ = a.filho.kill();
            drop(a.entrada);
            drop(a.saida);
            if !matches!(a.filho.try_wait(), Ok(Some(_))) {
                let mut f = a.filho;
                let _ = std::thread::Builder::new().stack_size(64 * 1024).spawn(move || {
                    let _ = f.wait();
                });
            }
        }
    }

    fn ler_ajudante(&mut self) {
        let Some(a) = self.ajudante.as_mut() else { return };
        let mut b = [0u8; 1024];
        let n = a.saida.read(&mut b).unwrap_or(0);
        if n == 0 {
            // Ajudante saiu sem dizer SUCCESS/FAILURE: conta como falha.
            self.matar_ajudante();
            return self.falhou();
        }
        a.buf.extend_from_slice(&b[..n]);
        while let Some(i) = self.ajudante.as_ref().and_then(|a| a.buf.iter().position(|&c| c == b'\n')) {
            let linha: Vec<u8> = self.ajudante.as_mut().unwrap().buf.drain(..=i).collect();
            let linha = String::from_utf8_lossy(&linha[..linha.len() - 1]).into_owned();
            if linha.starts_with("PAM_PROMPT_ECHO_OFF") {
                self.ajudante.as_mut().unwrap().pediu_senha = true;
                if self.enviar_ao_pedir {
                    self.mandar_senha();
                }
            } else if linha.starts_with("PAM_PROMPT_ECHO_ON") {
                let u = self.atual.as_ref().map(|p| p.usuario.clone()).unwrap_or_default();
                let _ = self.ajudante.as_mut().unwrap().entrada.write_all(format!("{u}\n").as_bytes());
            } else if let Some(t) = linha.strip_prefix("PAM_ERROR_MSG ").or_else(|| linha.strip_prefix("PAM_TEXT_INFO ")) {
                self.aviso = t.trim().to_string();
                self.desenhar();
            } else if linha == "SUCCESS" {
                self.matar_ajudante();
                return self.terminar(true, "");
            } else if linha == "FAILURE" {
                self.matar_ajudante();
                return self.falhou();
            }
        }
    }

    fn falhou(&mut self) {
        if self.atual.is_none() {
            return;
        }
        self.fase = Fase::Errada;
        self.senha.limpar();
        if !self.iniciar_ajudante() {
            return self.terminar(false, "não consegui rodar o polkit-agent-helper-1");
        }
        self.desenhar();
    }

    fn mandar_senha(&mut self) {
        let Some(a) = self.ajudante.as_mut() else { return };
        let mut s = self.senha.copia();
        s.acrescentar(b"\n");
        let _ = a.entrada.write_all(s.bytes());
        drop(s);
        self.senha.limpar();
        self.enviar_ao_pedir = false;
        self.fase = Fase::Verificando;
        self.desenhar();
    }

    fn cancelar_atual(&mut self, motivo: &str) {
        if self.atual.is_some() {
            self.matar_ajudante();
            self.terminar(false, motivo);
        }
    }

    fn terminar(&mut self, ok: bool, motivo: &str) {
        self.senha.limpar();
        self.fechar_janela();
        if let Some(p) = self.atual.take() {
            if ok {
                if self.medir {
                    eprintln!("{NOME}: sucesso {}", agora());
                }
                let _ = self.bus.responder(&p.msg);
            } else {
                let _ = self.bus.responder_erro(&p.msg, "org.freedesktop.PolicyKit1.Error.Cancelled", motivo);
            }
        }
        self.proximo();
    }

    // ---------- Wayland ----------

    fn abrir_janela(&mut self) {
        let Some(t) = self.tela.as_mut() else { return };
        let c = &mut t.c;
        let sup = c.novo_id();
        c.pedido(t.compositor, 0).u(sup).fim();
        let camada = c.novo_id();
        // get_layer_surface(id, surface, output=nenhum, layer=3 overlay, namespace)
        c.pedido(t.camadas, 0).u(camada).u(sup).u(0).u(3).s("nula-senha").fim();
        c.pedido(camada, 0).u(LARG as u32).u(ALT as u32).fim(); // set_size
        c.pedido(camada, 4).u(1).fim(); // teclado exclusivo
        c.pedido(sup, 6).fim(); // commit sem buffer: pede o configure
        self.janela = Janela { sup, camada, ..Default::default() };
    }

    fn fechar_janela(&mut self) {
        let Some(t) = self.tela.as_mut() else { return };
        let j = std::mem::take(&mut self.janela);
        if j.camada != 0 {
            t.c.pedido(j.camada, 7).fim();
            t.c.pedido(j.sup, 0).fim();
        }
        for b in j.buffers.into_iter().flatten() {
            b.destruir(&mut t.c);
        }
        t.c.enviar().ok();
    }

    fn evento(&mut self, obj: u32, op: u16, d: &[u8]) {
        if wl::evento_do_display(obj, op, d, NOME) {
            return;
        }
        let Some(t) = self.tela.as_mut() else { return };
        let mut a = Args::new(d);
        if obj == t.reg {
            if op == 0 {
                let (nome, iface, ver) = (a.u(), a.s(), a.u());
                match iface {
                    "wl_compositor" => t.compositor = t.c.ligar(t.reg, nome, iface, ver.min(4)),
                    "wl_shm" => t.shm = t.c.ligar(t.reg, nome, iface, 1),
                    "wl_seat" if t.seat == 0 => t.seat = t.c.ligar(t.reg, nome, iface, ver.min(5)),
                    "zwlr_layer_shell_v1" => t.camadas = t.c.ligar(t.reg, nome, iface, ver.min(3)),
                    _ => {}
                }
            }
        } else if obj == t.seat && op == 0 {
            let caps = a.u();
            if caps & 2 != 0 && t.teclado == 0 {
                t.teclado = t.c.novo_id();
                t.c.pedido(t.seat, 1).u(t.teclado).fim();
            } else if caps & 2 == 0 && t.teclado != 0 {
                t.c.pedido(t.teclado, 0).fim();
                t.teclado = 0;
                t.xkb = None;
            }
        } else if obj == t.teclado && t.teclado != 0 {
            match op {
                0 => {
                    let (fmt, tam) = (a.u(), a.u());
                    if let Some(fd) = t.c.tomar_fd() {
                        if fmt == 1 {
                            t.xkb = Teclado::do_mapa(fd, tam as usize);
                        }
                    }
                }
                3 => {
                    let (_s, _t, tecla, estado) = (a.u(), a.u(), a.u(), a.u());
                    if estado == 1 && self.atual.is_some() {
                        self.tecla(tecla);
                    }
                }
                4 => {
                    let (_s, dep, lat, loc, grp) = (a.u(), a.u(), a.u(), a.u(), a.u());
                    if let Some(x) = t.xkb.as_mut() {
                        x.modificadores(dep, lat, loc, grp);
                    }
                }
                _ => {}
            }
        } else if obj == self.janela.camada && obj != 0 {
            match op {
                0 => {
                    let serial = a.u();
                    t.c.pedido(obj, 6).u(serial).fim(); // ack_configure
                    if self.janela.buffers[0].is_none() {
                        for k in 0..2 {
                            self.janela.buffers[k] = Buffer::novo(&mut t.c, t.shm, LARG, ALT).ok();
                        }
                    }
                    self.janela.configurada = true;
                    self.desenhar();
                    if self.medir {
                        let cb = self.tela.as_mut().unwrap().c.novo_id();
                        let sup = self.janela.sup;
                        let t = self.tela.as_mut().unwrap();
                        t.c.pedido(sup, 3).u(cb).fim(); // frame: avisa quando aparecer
                        t.c.pedido(sup, 6).fim();
                        self.janela.quadro = cb;
                    }
                }
                _ => self.cancelar_atual("janela fechada pelo compositor"),
            }
        } else if obj == self.janela.quadro && obj != 0 {
            self.janela.quadro = 0;
            eprintln!("{NOME}: visivel {}", agora());
        } else if self.janela.buffers.iter().flatten().any(|b| b.id == obj) {
            for b in self.janela.buffers.iter_mut().flatten() {
                if b.id == obj {
                    b.ocupado = false;
                }
            }
            if self.janela.pendente {
                self.desenhar();
            }
        }
    }

    fn tecla(&mut self, k: u32) {
        let Some(x) = self.tela.as_ref().and_then(|t| t.xkb.as_ref()) else { return };
        if self.fase == Fase::Verificando {
            if matches!(x.traduzir(k), Tecla::Esc) {
                self.cancelar_atual("cancelado pelo usuário");
            }
            return;
        }
        match x.traduzir(k) {
            Tecla::Esc => return self.cancelar_atual("cancelado pelo usuário"),
            Tecla::Enter => {
                if self.senha.vazio() {
                    return;
                }
                if self.medir {
                    eprintln!("{NOME}: enter {}", agora());
                }
                if self.ajudante.as_ref().is_some_and(|a| a.pediu_senha) {
                    return self.mandar_senha();
                }
                self.enviar_ao_pedir = true;
                self.fase = Fase::Verificando;
            }
            Tecla::Apagar => self.senha.apagar_ultimo(),
            Tecla::Texto(b, n) => {
                self.senha.acrescentar(&b[..n]);
                if self.fase == Fase::Errada {
                    self.fase = Fase::Digitando;
                }
            }
            Tecla::Nada => return,
        }
        self.desenhar();
    }

    fn desenhar(&mut self) {
        let Some(t) = self.tela.as_mut() else { return };
        let j = &mut self.janela;
        if !j.configurada {
            return;
        }
        let Some(k) = (0..2).find(|&k| j.buffers[k].as_ref().is_some_and(|b| !b.ocupado)) else {
            j.pendente = true;
            return;
        };
        j.pendente = false;
        let b = j.buffers[k].as_mut().unwrap();
        let mut d = Tela::new(b.pixels(), LARG, ALT);
        d.preencher(cor::FUNDO);
        d.moldura(0, 0, LARG as i32, ALT as i32, cor::APAGADO);
        let (estado_cor, estado_txt) = match self.fase {
            Fase::Digitando if !self.aviso.is_empty() => (cor::APAGADO, self.aviso.clone()),
            Fase::Digitando => (cor::APAGADO, "enter confirma · esc cancela".to_string()),
            Fase::Verificando => (cor::AMBAR, "verificando...".to_string()),
            Fase::Errada => (cor::ERRO, "senha errada, tente de novo".to_string()),
        };
        let anel = match self.fase {
            Fase::Digitando => cor::LINHA,
            Fase::Verificando => cor::AMBAR,
            Fase::Errada => cor::ERRO,
        };
        d.vazio(38.0, 36.0, 12.0, 1.5, anel);
        d.texto(64, 27, "autenticação necessária", cor::LINHA);
        let (msg, usuario) = self.atual.as_ref().map(|p| (p.mensagem.as_str(), p.usuario.as_str())).unwrap_or(("", ""));
        for (i, l) in quebrar(msg, 56).iter().take(3).enumerate() {
            d.texto(24, 64 + i as i32 * 20, l, cor::APAGADO);
        }
        d.texto(24, 128, &format!("senha de {usuario}"), cor::LINHA);
        d.moldura(24, 152, LARG as i32 - 48, 30, cor::APAGADO);
        let n = self.senha.caracteres().min(34);
        for i in 0..n {
            d.ponto(40.0 + i as f32 * 14.0, 167.0, 3.0, cor::LINHA);
        }
        d.texto(24, 196, &estado_txt, estado_cor);
        let (id, sup) = (b.id, j.sup);
        b.ocupado = true;
        t.c.pedido(sup, 1).u(id).i(0).i(0).fim();
        t.c.pedido(sup, 2).i(0).i(0).i(LARG as i32).i(ALT as i32).fim();
        t.c.pedido(sup, 6).fim();
    }
}
