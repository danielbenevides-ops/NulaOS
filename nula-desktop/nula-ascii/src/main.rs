//! nula-ascii — desktop em modo texto do NulaOS.
//!
//! Roda direto no console do Linux (tty) ou em qualquer terminal. Sem
//! compositor, sem GPU, sem X/Wayland: janelas lado a lado (mestre + pilha),
//! cada uma com um terminal (pty) dentro, e uma barra de status.
//!
//! Teclas (prefixo Ctrl-a, igual ao screen):
//!   c  nova janela        n/p  próxima/anterior     m  vira mestre
//!   x  fecha janela       h/l  mestre menor/maior   a  manda Ctrl-a
//!   j  modo jogo: sai do modo texto, roda $NULA_JOGO e volta quando o jogo fecha
//!   q  sai

use std::ffi::CString;
use std::io::Write;
use std::os::fd::RawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

static REDIMENSIONOU: AtomicBool = AtomicBool::new(false);
extern "C" fn ao_winch(_: libc::c_int) {
    REDIMENSIONOU.store(true, Ordering::Relaxed);
}

#[derive(Clone, Copy, PartialEq)]
struct Celula {
    ch: char,
    fg: vt100::Color,
    bg: vt100::Color,
    attr: u8, // 1 negrito, 2 sublinhado, 4 invertido
}
const VAZIA: Celula = Celula { ch: ' ', fg: vt100::Color::Default, bg: vt100::Color::Default, attr: 0 };

struct Janela {
    fd: RawFd,
    pid: libc::pid_t,
    nome: String,
    vt: vt100::Parser,
    suja: bool,
    // retângulo do conteúdo (sem a linha de título)
    x: u16, y: u16, w: u16, h: u16,
}

fn tamanho_terminal() -> (u16, u16) {
    let mut ws: libc::winsize = unsafe { std::mem::zeroed() };
    unsafe { libc::ioctl(0, libc::TIOCGWINSZ, &mut ws) };
    if ws.ws_row == 0 { (24, 80) } else { (ws.ws_row, ws.ws_col) }
}

fn define_tamanho(fd: RawFd, linhas: u16, colunas: u16) {
    let ws = libc::winsize { ws_row: linhas, ws_col: colunas, ws_xpixel: 0, ws_ypixel: 0 };
    unsafe { libc::ioctl(fd, libc::TIOCSWINSZ, &ws) };
}

/// Abre um pty e roda `prog` dentro dele.
fn abre_janela(prog: &str, linhas: u16, colunas: u16) -> Option<Janela> {
    let (mut mestre, mut escravo) = (0, 0);
    let ws = libc::winsize { ws_row: linhas.max(1), ws_col: colunas.max(1), ws_xpixel: 0, ws_ypixel: 0 };
    if unsafe { libc::openpty(&mut mestre, &mut escravo, std::ptr::null_mut(), std::ptr::null(), &ws) } != 0 {
        return None;
    }
    // Tudo que o filho precisa é preparado antes do fork.
    let sh = CString::new("/bin/sh").unwrap();
    let c = CString::new("-c").unwrap();
    let cmd = CString::new(format!("exec {prog}")).unwrap();
    let argv = [sh.as_ptr(), c.as_ptr(), cmd.as_ptr(), std::ptr::null()];
    let term = CString::new("TERM").unwrap();
    let screen = CString::new("screen").unwrap();
    let pid = unsafe { libc::fork() };
    if pid < 0 { return None; }
    if pid == 0 {
        unsafe {
            libc::setsid();
            libc::ioctl(escravo, libc::TIOCSCTTY, 0);
            libc::dup2(escravo, 0);
            libc::dup2(escravo, 1);
            libc::dup2(escravo, 2);
            if escravo > 2 { libc::close(escravo); }
            libc::close(mestre);
            libc::setenv(term.as_ptr(), screen.as_ptr(), 1);
            libc::signal(libc::SIGWINCH, libc::SIG_DFL);
            libc::execv(sh.as_ptr(), argv.as_ptr());
            libc::_exit(127);
        }
    }
    unsafe {
        libc::close(escravo);
        let fl = libc::fcntl(mestre, libc::F_GETFL);
        libc::fcntl(mestre, libc::F_SETFL, fl | libc::O_NONBLOCK);
        libc::fcntl(mestre, libc::F_SETFD, libc::FD_CLOEXEC);
    }
    let nome = prog.split_whitespace().next().unwrap_or(prog);
    let nome = nome.rsplit('/').next().unwrap_or(nome).to_string();
    Some(Janela { fd: mestre, pid, nome, vt: vt100::Parser::new(linhas.max(1), colunas.max(1), 0), suja: true, x: 0, y: 0, w: colunas, h: linhas })
}

struct Status {
    cpu_ant: (u64, u64),
    cpu_pct: u32,
    mem_livre_mb: u64,
    texto_hora: String,
}

fn le_cpu() -> (u64, u64) {
    let s = std::fs::read_to_string("/proc/stat").unwrap_or_default();
    let l = s.lines().next().unwrap_or("");
    let v: Vec<u64> = l.split_whitespace().skip(1).filter_map(|x| x.parse().ok()).collect();
    let total: u64 = v.iter().sum();
    let ocioso = v.get(3).copied().unwrap_or(0) + v.get(4).copied().unwrap_or(0);
    (total, ocioso)
}

fn le_mem_livre_mb() -> u64 {
    let s = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    s.lines().find(|l| l.starts_with("MemAvailable:"))
        .and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse::<u64>().ok())
        .map(|kb| kb / 1024).unwrap_or(0)
}

fn hora_local() -> String {
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)
    }
}

impl Status {
    fn atualiza(&mut self) {
        let (t, o) = le_cpu();
        let (dt, d_o) = (t.saturating_sub(self.cpu_ant.0), o.saturating_sub(self.cpu_ant.1));
        if dt > 0 { self.cpu_pct = (100 * (dt - d_o.min(dt)) / dt) as u32; }
        self.cpu_ant = (t, o);
        self.mem_livre_mb = le_mem_livre_mb();
        self.texto_hora = hora_local();
    }
}

struct Mesa {
    janelas: Vec<Janela>,
    foco: usize,
    mestre_pct: u16,
    linhas: u16,
    colunas: u16,
    tras: Vec<Celula>,
    frente: Vec<Celula>,
    tudo_sujo: bool,
    status: Status,
    prefixo: bool,
}

impl Mesa {
    fn layout(&mut self) {
        let area_h = self.linhas.saturating_sub(1); // última linha = barra
        let n = self.janelas.len();
        if n == 0 { return; }
        let mw = if n == 1 { self.colunas } else { (self.colunas as u32 * self.mestre_pct as u32 / 100) as u16 };
        let mut ret = Vec::with_capacity(n);
        ret.push((0u16, 0u16, mw, area_h));
        if n > 1 {
            let sx = mw + 1;
            let sw = self.colunas.saturating_sub(sx);
            let k = (n - 1) as u16;
            let mut y = 0;
            for i in 0..k {
                let h = if i == k - 1 { area_h - y } else { area_h / k };
                ret.push((sx, y, sw, h));
                y += h;
            }
        }
        for (j, (x, y, w, h)) in self.janelas.iter_mut().zip(ret) {
            let ch = h.saturating_sub(1).max(1);
            let cw = w.max(1);
            if (j.w, j.h) != (cw, ch) {
                j.vt.set_size(ch, cw);
                define_tamanho(j.fd, ch, cw);
                unsafe { libc::kill(j.pid, libc::SIGWINCH) };
            }
            j.x = x; j.y = y + 1; j.w = cw; j.h = ch;
            j.suja = true;
        }
        self.tudo_sujo = true;
    }

    fn redimensiona(&mut self) {
        let (l, c) = tamanho_terminal();
        self.linhas = l; self.colunas = c;
        let n = l as usize * c as usize;
        self.tras = vec![VAZIA; n];
        self.frente = vec![Celula { ch: '\0', ..VAZIA }; n]; // força redesenho total
        self.layout();
    }

    fn poe(&mut self, x: u16, y: u16, c: Celula) {
        if x < self.colunas && y < self.linhas {
            let i = y as usize * self.colunas as usize + x as usize;
            self.tras[i] = c;
        }
    }

    fn escreve(&mut self, x: u16, y: u16, s: &str, attr: u8, max: u16) {
        for (i, ch) in s.chars().take(max as usize).enumerate() {
            self.poe(x + i as u16, y, Celula { ch, attr, ..VAZIA });
        }
    }

    fn compoe(&mut self) {
        let n = self.janelas.len();
        if self.tudo_sujo {
            for c in self.tras.iter_mut() { *c = VAZIA; }
            if n > 1 {
                let x = self.janelas[1].x - 1;
                for y in 0..self.linhas.saturating_sub(1) { self.poe(x, y, Celula { ch: '|', ..VAZIA }); }
            }
        }
        for i in 0..n {
            if !(self.janelas[i].suja || self.tudo_sujo) { continue; }
            let (x, y, w, h) = { let j = &self.janelas[i]; (j.x, j.y, j.w, j.h) };
            // título
            let focada = i == self.foco;
            let titulo = format!("{}:{}{}", i + 1, self.janelas[i].nome, if focada { " *" } else { "" });
            for cx in 0..w { self.poe(x + cx, y - 1, Celula { ch: '-', attr: if focada { 4 } else { 0 }, ..VAZIA }); }
            self.escreve(x + 1, y - 1, &format!(" {titulo} "), if focada { 5 } else { 1 }, w.saturating_sub(2));
            for r in 0..h {
                for col in 0..w {
                    let cel = match self.janelas[i].vt.screen().cell(r, col) {
                        Some(c) if c.is_wide_continuation() => continue,
                        Some(c) => Celula {
                            ch: if c.has_contents() { c.contents().chars().next().unwrap_or(' ') } else { ' ' },
                            fg: c.fgcolor(), bg: c.bgcolor(),
                            attr: (c.bold() as u8) | ((c.underline() as u8) << 1) | ((c.inverse() as u8) << 2),
                        },
                        None => VAZIA,
                    };
                    self.poe(x + col, y + r, cel);
                }
            }
            self.janelas[i].suja = false;
        }
        // barra de status (só ASCII: funciona com a fonte do console)
        let barra_y = self.linhas.saturating_sub(1);
        let lista: Vec<String> = self.janelas.iter().enumerate()
            .map(|(i, j)| if i == self.foco { format!("[{}:{}]", i + 1, j.nome) } else { format!(" {}:{} ", i + 1, j.nome) })
            .collect();
        let esq = format!(" (/) Nula {}", lista.join(""));
        let dir = format!("{}CPU {:>3}% | RAM livre {} MB | {} ",
            if self.prefixo { "^A | " } else { "" }, self.status.cpu_pct, self.status.mem_livre_mb, self.status.texto_hora);
        for cx in 0..self.colunas { self.poe(cx, barra_y, Celula { ch: ' ', attr: 4, ..VAZIA }); }
        self.escreve(0, barra_y, &esq, 4, self.colunas);
        let dx = self.colunas.saturating_sub(dir.chars().count() as u16);
        self.escreve(dx, barra_y, &dir, 4, self.colunas - dx);
        self.tudo_sujo = false;
    }

    /// Manda pro terminal só as células que mudaram.
    fn desenha(&mut self, saida: &mut Vec<u8>) {
        saida.clear();
        let mut ultimo: Option<(vt100::Color, vt100::Color, u8)> = None;
        let mut cursor: Option<(u16, u16)> = None;
        for y in 0..self.linhas {
            for x in 0..self.colunas {
                let i = y as usize * self.colunas as usize + x as usize;
                let c = self.tras[i];
                if self.frente[i] == c { continue; }
                self.frente[i] = c;
                if cursor != Some((x, y)) { let _ = write!(saida, "\x1b[{};{}H", y + 1, x + 1); }
                let est = (c.fg, c.bg, c.attr);
                if ultimo != Some(est) {
                    saida.extend_from_slice(b"\x1b[0");
                    if c.attr & 1 != 0 { saida.extend_from_slice(b";1"); }
                    if c.attr & 2 != 0 { saida.extend_from_slice(b";4"); }
                    if c.attr & 4 != 0 { saida.extend_from_slice(b";7"); }
                    sgr_cor(saida, c.fg, false);
                    sgr_cor(saida, c.bg, true);
                    saida.push(b'm');
                    ultimo = Some(est);
                }
                let mut b = [0u8; 4];
                saida.extend_from_slice(c.ch.encode_utf8(&mut b).as_bytes());
                cursor = Some((x + 1, y));
            }
        }
        saida.extend_from_slice(b"\x1b[0m");
        if let Some(j) = self.janelas.get(self.foco) {
            let (r, c) = j.vt.screen().cursor_position();
            let _ = write!(saida, "\x1b[{};{}H", j.y + r + 1, j.x + c + 1);
            saida.extend_from_slice(if j.vt.screen().hide_cursor() { b"\x1b[?25l" } else { b"\x1b[?25h" });
        }
    }

    fn fecha(&mut self, i: usize) {
        let j = self.janelas.remove(i);
        unsafe {
            libc::kill(j.pid, libc::SIGHUP);
            libc::close(j.fd);
        }
        if self.foco >= self.janelas.len() && self.foco > 0 { self.foco -= 1; }
        self.layout();
    }
}

fn sgr_cor(s: &mut Vec<u8>, c: vt100::Color, fundo: bool) {
    match c {
        vt100::Color::Default => {}
        vt100::Color::Idx(n) if n < 8 => { let _ = write!(s, ";{}", if fundo { 40 } else { 30 } + n as u32); }
        vt100::Color::Idx(n) if n < 16 => { let _ = write!(s, ";{}", if fundo { 100 } else { 90 } + (n - 8) as u32); }
        vt100::Color::Idx(n) => { let _ = write!(s, ";{};5;{}", if fundo { 48 } else { 38 }, n); }
        vt100::Color::Rgb(r, g, b) => { let _ = write!(s, ";{};2;{};{};{}", if fundo { 48 } else { 38 }, r, g, b); }
    }
}

struct Terminal { original: libc::termios }
impl Terminal {
    fn entra() -> Terminal {
        let mut t: libc::termios = unsafe { std::mem::zeroed() };
        unsafe { libc::tcgetattr(0, &mut t) };
        let original = t;
        unsafe {
            libc::cfmakeraw(&mut t);
            libc::tcsetattr(0, libc::TCSANOW, &t);
        }
        escreve_tudo(1, b"\x1b[?1049h\x1b[2J");
        Terminal { original }
    }
    fn sai(&self) {
        escreve_tudo(1, b"\x1b[0m\x1b[2J\x1b[?25h\x1b[?1049l");
        unsafe { libc::tcsetattr(0, libc::TCSANOW, &self.original) };
    }
}

fn escreve_tudo(fd: RawFd, mut b: &[u8]) {
    while !b.is_empty() {
        let n = unsafe { libc::write(fd, b.as_ptr() as *const _, b.len()) };
        if n < 0 {
            let e = std::io::Error::last_os_error().kind();
            if e == std::io::ErrorKind::Interrupted { continue; }
            if e == std::io::ErrorKind::WouldBlock {
                let mut p = libc::pollfd { fd, events: libc::POLLOUT, revents: 0 };
                unsafe { libc::poll(&mut p, 1, 100) };
                continue;
            }
            return;
        }
        b = &b[n as usize..];
    }
}

fn main() {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
    let inicial = std::env::args().nth(1).unwrap_or_else(|| shell.clone());
    unsafe { libc::signal(libc::SIGWINCH, ao_winch as extern "C" fn(libc::c_int) as usize) };
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_IGN) };

    let term = Terminal::entra();
    let (l, c) = tamanho_terminal();
    let mut mesa = Mesa {
        janelas: Vec::new(), foco: 0, mestre_pct: 55, linhas: l, colunas: c,
        tras: Vec::new(), frente: Vec::new(), tudo_sujo: true,
        status: Status { cpu_ant: le_cpu(), cpu_pct: 0, mem_livre_mb: 0, texto_hora: String::new() },
        prefixo: false,
    };
    mesa.status.atualiza();
    if let Some(j) = abre_janela(&inicial, l.saturating_sub(2), c) { mesa.janelas.push(j); }
    mesa.redimensiona();

    let mut buf = vec![0u8; 16384];
    let mut saida = Vec::with_capacity(65536);
    let mut proximo_status = Instant::now() + Duration::from_secs(2);
    let mut fds: Vec<libc::pollfd> = Vec::new();

    'principal: loop {
        if mesa.janelas.is_empty() { break; }
        if REDIMENSIONOU.swap(false, Ordering::Relaxed) { mesa.redimensiona(); }
        mesa.compoe();
        mesa.desenha(&mut saida);
        if !saida.is_empty() { escreve_tudo(1, &saida); }

        fds.clear();
        fds.push(libc::pollfd { fd: 0, events: libc::POLLIN, revents: 0 });
        for j in &mesa.janelas { fds.push(libc::pollfd { fd: j.fd, events: libc::POLLIN, revents: 0 }); }
        let espera = proximo_status.saturating_duration_since(Instant::now()).as_millis() as i32;
        let r = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as _, espera) };
        if r < 0 { continue; } // EINTR (SIGWINCH)
        if Instant::now() >= proximo_status {
            mesa.status.atualiza();
            // relógio muda por minuto: 2 s basta e quase não acorda a CPU
            proximo_status = Instant::now() + Duration::from_secs(2);
        }

        // saída dos programas
        let mut mortas = Vec::new();
        for (k, p) in fds.iter().enumerate().skip(1) {
            if p.revents == 0 { continue; }
            let j = &mut mesa.janelas[k - 1];
            let n = unsafe { libc::read(j.fd, buf.as_mut_ptr() as *mut _, buf.len()) };
            if n > 0 { j.vt.process(&buf[..n as usize]); j.suja = true; }
            else if n == 0 || p.revents & (libc::POLLHUP | libc::POLLERR) != 0 { mortas.push(k - 1); }
        }
        for i in mortas.into_iter().rev() { mesa.fecha(i); }
        unsafe { while libc::waitpid(-1, std::ptr::null_mut(), libc::WNOHANG) > 0 {} }

        // teclado
        if fds[0].revents & libc::POLLIN != 0 {
            let n = unsafe { libc::read(0, buf.as_mut_ptr() as *mut _, buf.len()) };
            if n <= 0 { break; }
            let mut repassa: Vec<u8> = Vec::new();
            for &b in &buf[..n as usize] {
                if mesa.prefixo {
                    mesa.prefixo = false;
                    mesa.tudo_sujo = true;
                    let total = mesa.janelas.len();
                    match b {
                        b'c' => {
                            let (h, w) = (mesa.linhas / 2, mesa.colunas / 2);
                            if let Some(j) = abre_janela(&shell, h, w) { mesa.janelas.push(j); mesa.foco = mesa.janelas.len() - 1; mesa.layout(); }
                        }
                        b'n' => mesa.foco = (mesa.foco + 1) % total,
                        b'p' => mesa.foco = (mesa.foco + total - 1) % total,
                        b'm' => { mesa.janelas.swap(0, mesa.foco); mesa.foco = 0; mesa.layout(); }
                        b'x' => { let f = mesa.foco; mesa.fecha(f); }
                        b'h' => { mesa.mestre_pct = mesa.mestre_pct.saturating_sub(5).max(20); mesa.layout(); }
                        b'l' => { mesa.mestre_pct = (mesa.mestre_pct + 5).min(80); mesa.layout(); }
                        b'a' => repassa.push(1),
                        b'q' => break 'principal,
                        b'j' => {
                            // Modo jogo: sem desktop nenhum por baixo. O jogo roda
                            // direto no tty (ex.: gamescope com backend DRM).
                            let jogo = std::env::var("NULA_JOGO").unwrap_or_else(|_| "gamescope -- steam -gamepadui".into());
                            term.sai();
                            let _ = std::process::Command::new("/bin/sh").arg("-c").arg(&jogo).status();
                            let t2 = Terminal::entra();
                            std::mem::forget(t2);
                            mesa.redimensiona();
                        }
                        _ => {}
                    }
                    continue;
                }
                if b == 1 { mesa.prefixo = true; mesa.tudo_sujo = true; continue; }
                repassa.push(b);
            }
            if !repassa.is_empty() {
                if let Some(j) = mesa.janelas.get(mesa.foco) { escreve_tudo(j.fd, &repassa); }
            }
        }
    }
    for j in &mesa.janelas { unsafe { libc::kill(j.pid, libc::SIGHUP) }; }
    term.sai();
}
