//! nula-trava: tela de bloqueio do NulaOS.
//!
//! Usa o protocolo ext-session-lock-v1 (niri, sway e outros): quem garante o
//! bloqueio é o compositor. Se este programa travar, cair ou for morto, a tela
//! continua bloqueada (preta) até um novo nula-trava destravar. Falha fechada.
//!
//! Defesas: instância única (chamar de novo com a tela já bloqueada não abre
//! outro), RAM travada depois do primeiro quadro (a senha e o código nunca vão
//! pra swap/zram), senha num buffer fixo travado e zerado, PAM numa thread à
//! parte (a tela continua respondendo enquanto o PAM pensa), prioridade alta,
//! sinais de término ignorados, só redesenha o miolo da tela.
//!
//! Uso: nula-trava [-f] [--sem-defesa]
//!   -f  volta pro terminal só depois que a tela estiver bloqueada (igual swaylock -f)

mod pam;

use nula_defensivo::prioridade::Perfil;
use nula_defensivo::segredo::Segredo;
use nula_defensivo::sinais::Sinais;
use nula_defensivo::unica::{self, Instancia};
use nula_defensivo::{blindar, falha, fixar, laco};
use nula_tela::desenho::{self, Tela};
use nula_tela::shm::Buffer;
use nula_tela::teclado::{Tecla, Teclado};
use nula_tela::wl::{self, Args, Conexao};
use nula_tela::cor;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::sync::mpsc;

const NOME: &str = "nula-trava";
const PERFIL: Perfil = Perfil {
    nice: -10,
    tempo_real: 0,
    io_tempo_real: true,
    oom_adj: -1000,
    cgroup: Some("nula.reservado"),
    memoria_minima: 32 << 20,
};

#[derive(Clone, Copy, PartialEq)]
enum Estado {
    Esperando,
    Verificando,
    Errado,
}

struct Saida {
    nome: u32,
    output: u32,
    sup: u32,
    trava_sup: u32,
    /// Dois buffers: o compositor pode segurar o que está na tela até
    /// receber o próximo (o renderizador pixman do wlroots faz isso).
    buffers: [Option<Buffer>; 2],
    pintado: [bool; 2],
    l: usize,
    a: usize,
    pintada: bool,
    pendente: bool,
}

struct App {
    c: Conexao,
    reg: u32,
    compositor: u32,
    shm: u32,
    seat: u32,
    teclado: u32,
    gerente: u32,
    trava: u32,
    travado: bool,
    saidas: Vec<Saida>,
    xkb: Option<Teclado>,
    senha: Segredo,
    estado: Estado,
    erros: u32,
    aviso_pai: Option<OwnedFd>,
    destravar: bool,
    pedido_senha: Option<Segredo>,
}

fn main() {
    falha::instalar(NOME);
    let mut sem_defesa = false;
    let mut fundo = false;
    for a in std::env::args().skip(1) {
        match a.as_str() {
            "-f" | "--fundo" => fundo = true,
            "--sem-defesa" => sem_defesa = true,
            "-h" | "--ajuda" => {
                println!("uso: nula-trava [-f] [--sem-defesa]");
                return;
            }
            _ => {}
        }
    }
    // Já tem uma tela de bloqueio: nada a fazer (não empilha outra).
    let _unica = match unica::garantir("trava", b"mostrar") {
        Ok(Instancia::Primeira(l)) => Some(l),
        Ok(Instancia::JaExiste { .. }) => {
            eprintln!("{NOME}: já tem uma tela de bloqueio ativa");
            return;
        }
        Err(_) => None,
    };
    // -f: o pai espera o filho avisar "bloqueou" por um pipe e só então sai.
    let mut aviso_pai = None;
    if fundo {
        let mut p = [0i32; 2];
        unsafe { libc::pipe2(p.as_mut_ptr(), libc::O_CLOEXEC) };
        match unsafe { libc::fork() } {
            -1 => {
                eprintln!("{NOME}: fork falhou");
                std::process::exit(1)
            }
            0 => {
                unsafe { libc::close(p[0]) };
                aviso_pai = Some(unsafe { OwnedFd::from_raw_fd(p[1]) });
                unsafe { libc::setsid() };
                // Larga o terminal de quem chamou (senão quem lê a saída do
                // pai fica esperando o filho). stderr fica se pediram relatório.
                let manter_err = std::env::var_os("NULA_TRAVA_RELATORIO").is_some()
                    || std::env::var_os("NULA_DEPURAR").is_some();
                unsafe {
                    let nulo = libc::open(c"/dev/null".as_ptr(), libc::O_RDWR | libc::O_CLOEXEC);
                    if nulo >= 0 {
                        libc::dup2(nulo, 0);
                        libc::dup2(nulo, 1);
                        if !manter_err {
                            libc::dup2(nulo, 2);
                        }
                        libc::close(nulo);
                    }
                }
            }
            _ => {
                unsafe { libc::close(p[1]) };
                let mut b = [0u8; 1];
                let n = unsafe { libc::read(p[0], b.as_mut_ptr() as *mut libc::c_void, 1) };
                std::process::exit(if n == 1 { 0 } else { 1 });
            }
        }
    }
    let mut rel = blindar(if sem_defesa { &Perfil::NENHUM } else { &PERFIL });

    let usuario = pam::usuario_atual().unwrap_or_else(|| {
        eprintln!("{NOME}: não achei o usuário atual");
        std::process::exit(1)
    });
    let c = Conexao::conectar().unwrap_or_else(|e| {
        eprintln!("{NOME}: sem compositor Wayland: {e}");
        std::process::exit(1)
    });
    let sinais = Sinais::capturar(&[libc::SIGTERM, libc::SIGINT, libc::SIGHUP, libc::SIGQUIT]).ok();

    let mut app = App {
        c,
        reg: 0,
        compositor: 0,
        shm: 0,
        seat: 0,
        teclado: 0,
        gerente: 0,
        trava: 0,
        travado: false,
        saidas: Vec::new(),
        xkb: None,
        senha: Segredo::new(),
        estado: Estado::Esperando,
        erros: 0,
        aviso_pai,
        destravar: false,
        pedido_senha: None,
    };
    app.reg = app.c.registro();
    let cb = app.c.sincronizar();
    app.c.enviar().ok();
    let mut dados = Vec::with_capacity(4096);
    app.esperar_callback(cb, &mut dados);
    if app.gerente == 0 || app.compositor == 0 || app.shm == 0 {
        eprintln!("{NOME}: o compositor não tem ext-session-lock-v1 (niri, sway ≥ 1.8...)");
        std::process::exit(1);
    }
    app.trava = app.c.novo_id();
    app.c.pedido(app.gerente, 1).u(app.trava).fim();
    for i in 0..app.saidas.len() {
        app.criar_superficie(i);
    }
    app.c.enviar().ok();

    // Thread do PAM: recebe uma cópia travada da senha, devolve true/false.
    let (tx_senha, rx_senha) = mpsc::channel::<Segredo>();
    let (tx_res, rx_res) = mpsc::channel::<bool>();
    let mut p = [0i32; 2];
    unsafe { libc::pipe2(p.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) };
    let (acorda_r, acorda_w) = unsafe { (OwnedFd::from_raw_fd(p[0]), OwnedFd::from_raw_fd(p[1])) };
    {
        let usuario = usuario.clone();
        let w = acorda_w.as_raw_fd();
        std::thread::spawn(move || {
            for s in rx_senha {
                let ok = pam::autenticar(NOME, &usuario, &s);
                drop(s);
                let _ = tx_res.send(ok);
                unsafe { libc::write(w, b"!".as_ptr() as *const libc::c_void, 1) };
            }
        });
    }
    let _ = &acorda_w;

    let mut completo = sem_defesa;
    loop {
        let fds = [
            (app.c.as_raw_fd(), libc::POLLIN),
            (acorda_r.as_raw_fd(), libc::POLLIN),
            (sinais.as_ref().map(|s| s.as_raw_fd()).unwrap_or(-1), libc::POLLIN),
        ];
        let mut prontos = [false; 8];
        if laco::esperar(&fds, &mut prontos, -1).is_err() {
            continue;
        }
        if prontos[0] {
            match app.c.ler() {
                Ok(0) | Err(_) => {
                    // Compositor sumiu: a sessão bloqueada some junto com ele.
                    eprintln!("{NOME}: conexão com o compositor fechou");
                    std::process::exit(1);
                }
                Ok(_) => {}
            }
            while let Some((obj, op)) = app.c.proximo(&mut dados) {
                app.evento(obj, op, &dados);
            }
        }
        if prontos[1] {
            let mut b = [0u8; 16];
            unsafe { libc::read(acorda_r.as_raw_fd(), b.as_mut_ptr() as *mut libc::c_void, 16) };
            while let Ok(ok) = rx_res.try_recv() {
                if ok {
                    app.destravar = true;
                } else {
                    app.erros += 1;
                    app.estado = Estado::Errado;
                    app.redesenhar();
                }
            }
        }
        if prontos.get(2).copied().unwrap_or(false) {
            while let Some(s) = sinais.as_ref().and_then(|s| s.proximo()) {
                eprintln!("{NOME}: sinal {s} ignorado (a tela só destrava com a senha)");
            }
        }
        if let Some(s) = app.pedido_senha.take() {
            let _ = tx_senha.send(s);
        }
        if app.destravar {
            // unlock_and_destroy e um roundtrip pra garantir que chegou.
            app.c.pedido(app.trava, 2).fim();
            let cb = app.c.sincronizar();
            app.c.enviar().ok();
            app.esperar_callback(cb, &mut dados);
            std::process::exit(0);
        }
        app.c.enviar().ok();
        // Parte cara da defesa só depois que a tela está bloqueada e pintada.
        if !completo && app.travado && app.saidas.iter().all(|s| s.pintada) {
            rel.completar_sem_futuro(&PERFIL);
            completo = true;
            if std::env::var_os("NULA_TRAVA_RELATORIO").is_some() {
                eprintln!("{NOME}: defesa {rel}");
            }
        }
    }
}

trait Completar {
    fn completar_sem_futuro(&mut self, p: &Perfil);
}
impl Completar for nula_defensivo::Relatorio {
    fn completar_sem_futuro(&mut self, p: &Perfil) {
        self.memoria_travada = fixar::travar_exceto(&["memfd:nula-tela"]);
        fixar::pre_tocar_pilha(128 * 1024);
        nula_defensivo::prioridade::aplicar_cgroup(p, &mut self.prioridade);
    }
}

impl App {
    fn esperar_callback(&mut self, cb: u32, dados: &mut Vec<u8>) {
        loop {
            while let Some((obj, op)) = self.c.proximo(dados) {
                if obj == cb {
                    return;
                }
                self.evento(obj, op, dados);
            }
            self.c.enviar().ok();
            match self.c.ler() {
                Ok(0) | Err(_) => {
                    eprintln!("{NOME}: conexão com o compositor fechou");
                    std::process::exit(1)
                }
                _ => {}
            }
        }
    }

    fn criar_superficie(&mut self, i: usize) {
        if self.trava == 0 {
            return;
        }
        let sup = self.c.novo_id();
        self.c.pedido(self.compositor, 0).u(sup).fim();
        let ts = self.c.novo_id();
        let out = self.saidas[i].output;
        self.c.pedido(self.trava, 1).u(ts).u(sup).u(out).fim();
        self.saidas[i].sup = sup;
        self.saidas[i].trava_sup = ts;
    }

    fn evento(&mut self, obj: u32, op: u16, d: &[u8]) {
        if std::env::var_os("NULA_DEPURAR").is_some() {
            eprintln!("ev obj={obj} op={op} len={} seat={} tec={} xkb={}", d.len(), self.seat, self.teclado, self.xkb.is_some());
        }
        if wl::evento_do_display(obj, op, d, NOME) {
            return;
        }
        let mut a = Args::new(d);
        if obj == self.reg {
            match op {
                0 => {
                    let (nome, iface, ver) = (a.u(), a.s(), a.u());
                    match iface {
                        "wl_compositor" => self.compositor = self.c.ligar(self.reg, nome, iface, ver.min(4)),
                        "wl_shm" => self.shm = self.c.ligar(self.reg, nome, iface, 1),
                        "wl_seat" if self.seat == 0 => self.seat = self.c.ligar(self.reg, nome, iface, ver.min(5)),
                        "ext_session_lock_manager_v1" => self.gerente = self.c.ligar(self.reg, nome, iface, 1),
                        "wl_output" => {
                            let output = self.c.ligar(self.reg, nome, iface, ver.min(3));
                            self.saidas.push(Saida { nome, output, sup: 0, trava_sup: 0, buffers: [None, None], pintado: [false; 2], l: 0, a: 0, pintada: false, pendente: false });
                            // Monitor ligado com a tela já bloqueada: cobre ele também.
                            let i = self.saidas.len() - 1;
                            self.criar_superficie(i);
                        }
                        _ => {}
                    }
                }
                1 => {
                    let nome = a.u();
                    if let Some(i) = self.saidas.iter().position(|s| s.nome == nome) {
                        let s = self.saidas.remove(i);
                        if s.trava_sup != 0 {
                            self.c.pedido(s.trava_sup, 0).fim();
                            self.c.pedido(s.sup, 0).fim();
                        }
                        for b in s.buffers.into_iter().flatten() {
                            b.destruir(&mut self.c);
                        }
                    }
                }
                _ => {}
            }
        } else if obj == self.trava && self.trava != 0 {
            match op {
                0 => {
                    self.travado = true;
                    if let Some(p) = self.aviso_pai.take() {
                        unsafe { libc::write(p.as_raw_fd(), b"1".as_ptr() as *const libc::c_void, 1) };
                    }
                }
                _ => {
                    if !self.travado {
                        eprintln!("{NOME}: o compositor recusou o bloqueio (outra tela de bloqueio ativa?)");
                        std::process::exit(1);
                    }
                    // O compositor encerrou o bloqueio por conta própria.
                    self.c.pedido(self.trava, 0).fim();
                    self.c.enviar().ok();
                    std::process::exit(0);
                }
            }
        } else if obj == self.seat && op == 0 {
            let caps = a.u();
            if caps & 2 != 0 && self.teclado == 0 {
                self.teclado = self.c.novo_id();
                self.c.pedido(self.seat, 1).u(self.teclado).fim();
            } else if caps & 2 == 0 && self.teclado != 0 {
                // Último teclado desconectado: solta o objeto; quando voltar, pega outro.
                self.c.pedido(self.teclado, 0).fim();
                self.teclado = 0;
                self.xkb = None;
            }
        } else if obj == self.teclado && self.teclado != 0 {
            match op {
                0 => {
                    let (fmt, tam) = (a.u(), a.u()); // o fd vem por fora (SCM_RIGHTS)
                    if let Some(fd) = self.c.tomar_fd() {
                        if fmt == 1 {
                            self.xkb = Teclado::do_mapa(fd, tam as usize);
                        }
                    }
                }
                3 => {
                    let (_serial, _t, tecla, estado) = (a.u(), a.u(), a.u(), a.u());
                    if estado == 1 {
                        self.tecla(tecla);
                    }
                }
                4 => {
                    let (_s, dep, lat, loc, grp) = (a.u(), a.u(), a.u(), a.u(), a.u());
                    if let Some(x) = self.xkb.as_mut() {
                        x.modificadores(dep, lat, loc, grp);
                    }
                }
                _ => {}
            }
        } else if let Some(i) = self.saidas.iter().position(|s| s.trava_sup == obj && obj != 0) {
            if op == 0 {
                let (serial, l, h) = (a.u(), a.u() as usize, a.u() as usize);
                self.c.pedido(obj, 1).u(serial).fim();
                let s = &mut self.saidas[i];
                if s.l != l || s.a != h || s.buffers[0].is_none() {
                    for b in s.buffers.iter_mut().filter_map(|b| b.take()) {
                        b.destruir(&mut self.c);
                    }
                    let s = &mut self.saidas[i];
                    s.l = l;
                    s.a = h;
                    s.pintado = [false; 2];
                    s.pintada = false;
                    for k in 0..2 {
                        match Buffer::novo(&mut self.c, self.shm, l.max(1), h.max(1)) {
                            Ok(b) => self.saidas[i].buffers[k] = Some(b),
                            Err(e) => eprintln!("{NOME}: sem memória pro quadro: {e}"),
                        }
                    }
                }
                self.desenhar(i);
            }
        } else if let Some(i) = self.saidas.iter().position(|s| s.buffers.iter().flatten().any(|b| b.id == obj)) {
            if op == 0 {
                let s = &mut self.saidas[i];
                for b in s.buffers.iter_mut().flatten() {
                    if b.id == obj {
                        b.ocupado = false;
                    }
                }
                if s.pendente {
                    self.desenhar(i);
                }
            }
        }
    }

    fn tecla(&mut self, k: u32) {
        if self.estado == Estado::Verificando {
            return;
        }
        let Some(x) = self.xkb.as_ref() else { return };
        let t = x.traduzir(k);
        if std::env::var_os("NULA_DEPURAR").is_some() {
            eprintln!("tecla {k} -> {}", match &t { Tecla::Texto(_, n) => format!("texto {n}"), Tecla::Enter => "enter".into(), Tecla::Nada => "nada".into(), _ => "outra".into() });
        }
        match t {
            Tecla::Enter => {
                if self.senha.vazio() {
                    return;
                }
                self.pedido_senha = Some(self.senha.copia());
                self.senha.limpar();
                self.estado = Estado::Verificando;
            }
            Tecla::Apagar => self.senha.apagar_ultimo(),
            Tecla::Esc => self.senha.limpar(),
            Tecla::Texto(b, n) => {
                self.senha.acrescentar(&b[..n]);
                if self.estado == Estado::Errado {
                    self.estado = Estado::Esperando;
                }
            }
            Tecla::Nada => return,
        }
        self.redesenhar();
    }

    fn redesenhar(&mut self) {
        for i in 0..self.saidas.len() {
            self.desenhar(i);
        }
    }

    /// Primeira vez: tela inteira. Depois: só o miolo (onde o estado muda).
    fn desenhar(&mut self, i: usize) {
        let (n, estado, erros) = (self.senha.caracteres(), self.estado, self.erros);
        let s = &mut self.saidas[i];
        let Some(k) = (0..2).find(|&k| s.buffers[k].as_ref().is_some_and(|b| !b.ocupado)) else {
            s.pendente = s.buffers[0].is_some();
            return;
        };
        let primeira = !s.pintado[k];
        s.pintado[k] = true;
        let b = s.buffers[k].as_mut().unwrap();
        s.pendente = false;
        let (l, h) = (b.l, b.a);
        let mut t = Tela::new(b.pixels(), l, h);
        let (cx, cy) = (l as i32 / 2, h as i32 / 2);
        let (mx, my, mw, mh) = (cx - 220, cy - 110, 440, 240);
        if primeira {
            t.preencher(cor::FUNDO);
        } else {
            t.retangulo(mx, my, mw, mh, cor::FUNDO);
        }
        let cor_anel = match estado {
            Estado::Esperando => cor::LINHA,
            Estado::Verificando => cor::AMBAR,
            Estado::Errado => cor::ERRO,
        };
        t.vazio(cx as f32, cy as f32 - 30.0, 44.0, 2.0, cor_anel);
        let pontos = n.min(24);
        let x0 = cx as f32 - (pontos as f32 - 1.0) * 7.0;
        for k in 0..pontos {
            t.ponto(x0 + k as f32 * 14.0, cy as f32 + 44.0, 3.0, cor::LINHA);
        }
        let msg = match estado {
            Estado::Verificando => "verificando...".to_string(),
            Estado::Errado if erros > 1 => format!("senha errada ({erros}x)"),
            Estado::Errado => "senha errada".to_string(),
            Estado::Esperando if n == 0 => "digite a senha".to_string(),
            Estado::Esperando => String::new(),
        };
        t.texto_centro(cx, cy + 66, &msg, cor::APAGADO);
        let _ = desenho::FA;
        let (bid, sup) = (b.id, s.sup);
        b.ocupado = true;
        self.c.pedido(sup, 1).u(bid).i(0).i(0).fim();
        if !s.pintada {
            self.c.pedido(sup, 2).i(0).i(0).i(l as i32).i(h as i32).fim();
            s.pintada = true;
        } else {
            self.c.pedido(sup, 2).i(mx).i(my).i(mw).i(mh).fim();
        }
        self.c.pedido(sup, 6).fim();
    }
}
