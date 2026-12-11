//! Quadro de terminal que só redesenha o que mudou ("damage-only").
//!
//! Guarda a tela anterior linha a linha. Em cada `desenhar`, compara e manda
//! só as linhas diferentes, tudo num único write. Os buffers são alocados uma
//! vez no começo e reaproveitados, então o laço quente não aloca.

use std::io::{self, Write};

pub struct Quadro {
    larg: usize,
    alt: usize,
    atual: Vec<Vec<u8>>,
    anterior: Vec<Vec<u8>>,
    saida: Vec<u8>,
    sujo_total: bool,
    /// Bytes mandados no último desenho (pra medir o ganho).
    pub ultimo_envio: usize,
}

impl Quadro {
    pub fn novo(larg: usize, alt: usize) -> Self {
        let linha = || Vec::with_capacity(larg * 4 + 16);
        Quadro {
            larg,
            alt,
            atual: (0..alt).map(|_| linha()).collect(),
            anterior: (0..alt).map(|_| linha()).collect(),
            saida: Vec::with_capacity(larg * alt * 4 + 64),
            sujo_total: true,
            ultimo_envio: 0,
        }
    }

    pub fn largura(&self) -> usize {
        self.larg
    }
    pub fn altura(&self) -> usize {
        self.alt
    }

    /// Mudou o tamanho do terminal: refaz os buffers e redesenha tudo.
    pub fn redimensionar(&mut self, larg: usize, alt: usize) {
        if (larg, alt) != (self.larg, self.alt) {
            *self = Quadro::novo(larg, alt);
        }
        self.sujo_total = true;
    }

    /// Força um redesenho completo no próximo quadro (ex.: pedido de "mostrar").
    pub fn invalidar(&mut self) {
        self.sujo_total = true;
    }

    /// Escreve a linha `y`. Corta no tamanho da tela (conta caracteres UTF-8).
    pub fn linha(&mut self, y: usize, texto: &str) {
        if y >= self.alt {
            return;
        }
        let l = &mut self.atual[y];
        l.clear();
        let mut n = 0;
        for (i, c) in texto.char_indices() {
            if n == self.larg {
                l.extend_from_slice(&texto.as_bytes()[..i]);
                return;
            }
            let _ = c;
            n += 1;
        }
        l.extend_from_slice(texto.as_bytes());
    }

    /// Mesma coisa, com vídeo reverso (linha selecionada / cabeçalho).
    pub fn linha_invertida(&mut self, y: usize, texto: &str) {
        self.linha(y, texto);
        if y < self.alt {
            let l = &mut self.atual[y];
            l.splice(0..0, b"\x1b[7m".iter().copied());
            l.extend_from_slice(b"\x1b[K\x1b[0m");
        }
    }

    pub fn desenhar(&mut self, out: &mut impl Write) -> io::Result<usize> {
        self.saida.clear();
        if self.sujo_total {
            self.saida.extend_from_slice(b"\x1b[H\x1b[2J");
        }
        for y in 0..self.alt {
            if !self.sujo_total && self.atual[y] == self.anterior[y] {
                continue;
            }
            let _ = write!(self.saida, "\x1b[{};1H", y + 1);
            self.saida.extend_from_slice(&self.atual[y]);
            self.saida.extend_from_slice(b"\x1b[K");
            self.anterior[y].clear();
            self.anterior[y].extend_from_slice(&self.atual[y]);
        }
        self.sujo_total = false;
        if !self.saida.is_empty() {
            out.write_all(&self.saida)?;
            out.flush()?;
        }
        self.ultimo_envio = self.saida.len();
        Ok(self.saida.len())
    }
}

/// Tamanho do terminal (colunas, linhas).
pub fn tamanho_terminal() -> (usize, usize) {
    let mut ws: libc::winsize = unsafe { std::mem::zeroed() };
    if unsafe { libc::ioctl(1, libc::TIOCGWINSZ, &mut ws) } == 0 && ws.ws_col > 0 {
        (ws.ws_col as usize, ws.ws_row as usize)
    } else {
        (80, 24)
    }
}

/// Terminal em modo cru (tecla a tecla, sem eco). Restaura ao sair do escopo.
pub struct ModoCru {
    antigo: libc::termios,
}

impl ModoCru {
    pub fn ligar() -> Option<ModoCru> {
        unsafe {
            let mut t: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(0, &mut t) != 0 {
                return None;
            }
            let antigo = t;
            t.c_lflag &= !(libc::ICANON | libc::ECHO);
            t.c_cc[libc::VMIN] = 0;
            t.c_cc[libc::VTIME] = 0;
            libc::tcsetattr(0, libc::TCSANOW, &t);
            crate::falha::guardar_termios(antigo);
            // tela alternativa + esconde cursor
            let _ = io::stdout().write_all(b"\x1b[?1049h\x1b[?25l");
            Some(ModoCru { antigo })
        }
    }
}

impl Drop for ModoCru {
    fn drop(&mut self) {
        unsafe { libc::tcsetattr(0, libc::TCSANOW, &self.antigo) };
        let _ = io::stdout().write_all(b"\x1b[?25h\x1b[?1049l");
        let _ = io::stdout().flush();
    }
}
