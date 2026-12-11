//! D-Bus feito à mão: só o que um agente do polkit usa (chamar método,
//! responder, receber chamada). Little-endian, autenticação EXTERNAL (o
//! kernel diz quem somos pelo SO_PEERCRED), sem passar fds.

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;

pub const CHAMADA: u8 = 1;
pub const RETORNO: u8 = 2;
pub const ERRO: u8 = 3;

/// Escritor com alinhamento (relativo ao começo do corpo/cabeçalho).
pub struct Esc {
    pub b: Vec<u8>,
    pilha: Vec<usize>,
}

impl Esc {
    pub fn new() -> Esc {
        Esc { b: Vec::with_capacity(256), pilha: Vec::new() }
    }
    pub fn alinhar(&mut self, n: usize) -> &mut Self {
        while self.b.len() % n != 0 {
            self.b.push(0);
        }
        self
    }
    pub fn y(&mut self, v: u8) -> &mut Self {
        self.b.push(v);
        self
    }
    pub fn u(&mut self, v: u32) -> &mut Self {
        self.alinhar(4);
        self.b.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn t(&mut self, v: u64) -> &mut Self {
        self.alinhar(8);
        self.b.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn s(&mut self, v: &str) -> &mut Self {
        self.u(v.len() as u32);
        self.b.extend_from_slice(v.as_bytes());
        self.b.push(0);
        self
    }
    pub fn g(&mut self, v: &str) -> &mut Self {
        self.b.push(v.len() as u8);
        self.b.extend_from_slice(v.as_bytes());
        self.b.push(0);
        self
    }
    /// Começa um array cujo elemento alinha em `al` (8 pra struct/dict entry).
    pub fn arr_ini(&mut self, al: usize) -> &mut Self {
        self.u(0);
        let pos = self.b.len() - 4;
        self.alinhar(al);
        self.pilha.push(pos);
        self.pilha.push(self.b.len());
        self
    }
    pub fn arr_fim(&mut self) -> &mut Self {
        let ini = self.pilha.pop().unwrap();
        let pos = self.pilha.pop().unwrap();
        let n = (self.b.len() - ini) as u32;
        self.b[pos..pos + 4].copy_from_slice(&n.to_le_bytes());
        self
    }
    pub fn estrutura(&mut self) -> &mut Self {
        self.alinhar(8)
    }
}

/// Leitor com alinhamento.
pub struct Ler<'a> {
    d: &'a [u8],
    pub p: usize,
}

impl<'a> Ler<'a> {
    pub fn new(d: &'a [u8], p: usize) -> Self {
        Ler { d, p }
    }
    fn alinhar(&mut self, n: usize) {
        self.p = (self.p + n - 1) / n * n;
    }
    pub fn y(&mut self) -> u8 {
        let v = self.d.get(self.p).copied().unwrap_or(0);
        self.p += 1;
        v
    }
    pub fn u(&mut self) -> u32 {
        self.alinhar(4);
        let v = self.d.get(self.p..self.p + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).unwrap_or(0);
        self.p += 4;
        v
    }
    pub fn t(&mut self) -> u64 {
        self.alinhar(8);
        let v = self.d.get(self.p..self.p + 8).map(|b| u64::from_le_bytes(b.try_into().unwrap())).unwrap_or(0);
        self.p += 8;
        v
    }
    pub fn s(&mut self) -> &'a str {
        let n = self.u() as usize;
        let v = self.d.get(self.p..self.p + n).and_then(|b| std::str::from_utf8(b).ok()).unwrap_or("");
        self.p += n + 1;
        v
    }
    pub fn g(&mut self) -> &'a str {
        let n = self.y() as usize;
        let v = self.d.get(self.p..self.p + n).and_then(|b| std::str::from_utf8(b).ok()).unwrap_or("");
        self.p += n + 1;
        v
    }
    /// Lê o começo de um array; devolve onde ele termina.
    pub fn arr(&mut self, al: usize) -> usize {
        let n = self.u() as usize;
        self.alinhar(al);
        self.p + n
    }
    pub fn estrutura(&mut self) {
        self.alinhar(8)
    }

    /// Pula um valor do tipo completo que começa em `sig[0]`; devolve o resto da assinatura.
    pub fn pular<'s>(&mut self, sig: &'s str) -> &'s str {
        let c = sig.as_bytes().first().copied().unwrap_or(b'i');
        let resto = &sig[1..];
        match c {
            b'y' => { self.p += 1; resto }
            b'b' | b'i' | b'u' | b'h' => { self.u(); resto }
            b'n' | b'q' => { self.alinhar(2); self.p += 2; resto }
            b'x' | b't' | b'd' => { self.t(); resto }
            b's' | b'o' => { self.s(); resto }
            b'g' => { self.g(); resto }
            b'v' => {
                let s = self.g().to_string();
                self.pular(&s);
                resto
            }
            b'a' => {
                let el = tipo_completo(resto);
                let al = alinhamento(el);
                let fim = self.arr(al);
                self.p = fim;
                &resto[el.len()..]
            }
            b'(' | b'{' => {
                self.estrutura();
                let fecha = if c == b'(' { b')' } else { b'}' };
                let mut r = resto;
                while !r.is_empty() && r.as_bytes()[0] != fecha {
                    r = self.pular(r);
                }
                &r[1.min(r.len())..]
            }
            _ => resto,
        }
    }
}

/// O primeiro tipo completo de `s` (ex.: "a{sv}x" → "a{sv}").
pub fn tipo_completo(s: &str) -> &str {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() && b[i] == b'a' {
        i += 1;
    }
    if i < b.len() && (b[i] == b'(' || b[i] == b'{') {
        let mut nivel = 0;
        while i < b.len() {
            match b[i] {
                b'(' | b'{' => nivel += 1,
                b')' | b'}' => {
                    nivel -= 1;
                    if nivel == 0 {
                        break;
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }
    &s[..(i + 1).min(s.len())]
}

pub fn alinhamento(t: &str) -> usize {
    match t.as_bytes().first() {
        Some(b'y') | Some(b'g') | Some(b'v') => 1,
        Some(b'n') | Some(b'q') => 2,
        Some(b'x') | Some(b't') | Some(b'd') | Some(b'(') | Some(b'{') => 8,
        _ => 4,
    }
}

/// Mensagem recebida (cabeçalho já lido; corpo cru).
#[derive(Default, Debug)]
pub struct Msg {
    pub tipo: u8,
    pub serial: u32,
    pub caminho: String,
    pub interface: String,
    pub membro: String,
    pub erro: String,
    pub resposta_a: u32,
    pub remetente: String,
    pub assinatura: String,
    pub corpo: Vec<u8>,
}

pub struct Barramento {
    pub sock: UnixStream,
    serial: u32,
    entrada: Vec<u8>,
    pub nome: String,
}

impl Barramento {
    pub fn sistema() -> io::Result<Barramento> {
        let end = std::env::var("DBUS_SYSTEM_BUS_ADDRESS").ok();
        let cam = end
            .as_deref()
            .and_then(|e| e.split(';').find_map(|p| p.strip_prefix("unix:path=")))
            .unwrap_or("/run/dbus/system_bus_socket")
            .to_string();
        let mut sock = UnixStream::connect(cam)?;
        let uid = unsafe { libc::getuid() }.to_string();
        let hex: String = uid.bytes().map(|b| format!("{b:02x}")).collect();
        sock.write_all(format!("\0AUTH EXTERNAL {hex}\r\n").as_bytes())?;
        let mut linha = [0u8; 256];
        let n = sock.read(&mut linha)?;
        if !linha[..n].starts_with(b"OK") {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "D-Bus recusou a autenticação"));
        }
        sock.write_all(b"BEGIN\r\n")?;
        let mut b = Barramento { sock, serial: 0, entrada: Vec::with_capacity(4096), nome: String::new() };
        let s = b.chamar("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "Hello", "", &[])?;
        loop {
            let m = b.receber()?;
            if m.tipo == RETORNO && m.resposta_a == s {
                b.nome = Ler::new(&m.corpo, 0).s().to_string();
                break;
            }
        }
        Ok(b)
    }

    fn enviar(&mut self, tipo: u8, campos: impl FnOnce(&mut Esc), assinatura: &str, corpo: &[u8]) -> io::Result<u32> {
        self.serial += 1;
        let mut h = Esc::new();
        h.y(b'l').y(tipo).y(0).y(1).u(corpo.len() as u32).u(self.serial);
        h.arr_ini(8);
        campos(&mut h);
        if !assinatura.is_empty() {
            h.estrutura().y(8).g("g").g(assinatura);
        }
        h.arr_fim();
        h.alinhar(8);
        h.b.extend_from_slice(corpo);
        self.sock.write_all(&h.b)?;
        Ok(self.serial)
    }

    pub fn chamar(&mut self, dest: &str, caminho: &str, iface: &str, membro: &str, assinatura: &str, corpo: &[u8]) -> io::Result<u32> {
        self.enviar(
            CHAMADA,
            |h| {
                h.estrutura().y(1).g("o").s(caminho);
                h.estrutura().y(2).g("s").s(iface);
                h.estrutura().y(3).g("s").s(membro);
                h.estrutura().y(6).g("s").s(dest);
            },
            assinatura,
            corpo,
        )
    }

    pub fn responder(&mut self, m: &Msg) -> io::Result<()> {
        let (s, r) = (m.serial, m.remetente.clone());
        self.enviar(RETORNO, |h| {
            h.estrutura().y(5).g("u").u(s);
            h.estrutura().y(6).g("s").s(&r);
        }, "", &[])?;
        Ok(())
    }

    pub fn responder_erro(&mut self, m: &Msg, nome: &str, texto: &str) -> io::Result<()> {
        let (s, r) = (m.serial, m.remetente.clone());
        let mut c = Esc::new();
        c.s(texto);
        self.enviar(ERRO, |h| {
            h.estrutura().y(4).g("s").s(nome);
            h.estrutura().y(5).g("u").u(s);
            h.estrutura().y(6).g("s").s(&r);
        }, "s", &c.b)?;
        Ok(())
    }

    /// Mensagem completa já no buffer, sem ler do socket.
    pub fn pronta(&mut self) -> Option<Msg> {
        let d = &self.entrada;
        if d.len() < 16 {
            return None;
        }
        let corpo = u32::from_le_bytes(d[4..8].try_into().unwrap()) as usize;
        let campos = u32::from_le_bytes(d[12..16].try_into().unwrap()) as usize;
        let ini_corpo = (16 + campos + 7) / 8 * 8;
        if d.len() < ini_corpo + corpo {
            return None;
        }
        let mut m = Msg { tipo: d[1], serial: u32::from_le_bytes(d[8..12].try_into().unwrap()), ..Default::default() };
        let mut l = Ler::new(&d[..ini_corpo], 12);
        let fim = l.arr(8);
        while l.p < fim {
            l.estrutura();
            let cod = l.y();
            let sig = l.g().to_string();
            match (cod, sig.as_str()) {
                (1, "o") => m.caminho = l.s().into(),
                (2, "s") => m.interface = l.s().into(),
                (3, "s") => m.membro = l.s().into(),
                (4, "s") => m.erro = l.s().into(),
                (5, "u") => m.resposta_a = l.u(),
                (7, "s") => m.remetente = l.s().into(),
                (8, "g") => m.assinatura = l.g().into(),
                _ => {
                    l.pular(&sig);
                }
            }
        }
        m.corpo = d[ini_corpo..ini_corpo + corpo].to_vec();
        self.entrada.drain(..ini_corpo + corpo);
        Some(m)
    }

    /// Lê do socket o que tiver (bloqueia). false = fechou.
    pub fn ler(&mut self) -> io::Result<bool> {
        let mut b = [0u8; 4096];
        let n = self.sock.read(&mut b)?;
        self.entrada.extend_from_slice(&b[..n]);
        Ok(n > 0)
    }

    pub fn receber(&mut self) -> io::Result<Msg> {
        loop {
            if let Some(m) = self.pronta() {
                return Ok(m);
            }
            if !self.ler()? {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "D-Bus fechou"));
            }
        }
    }
}
