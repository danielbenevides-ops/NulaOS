//! Protocolo do Wayland feito à mão.
//!
//! Cada mensagem é: id do objeto (u32), (tamanho << 16 | opcode) (u32) e os
//! argumentos alinhados em 4 bytes. fds viajam como SCM_RIGHTS junto dos bytes.
//! Só o necessário pros componentes do Nula: sem tabela de interfaces, o
//! programa sabe que objeto é cada id.

use std::collections::VecDeque;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};

pub const DISPLAY: u32 = 1;

pub struct Conexao {
    fd: OwnedFd,
    saida: Vec<u8>,
    saida_fds: Vec<RawFd>,
    entrada: Vec<u8>,
    ini: usize,
    fds: VecDeque<OwnedFd>,
    proximo_id: u32,
}

/// Pedido sendo montado direto no buffer de saída.
pub struct Pedido<'a> {
    c: &'a mut Conexao,
    ini: usize,
}

impl<'a> Pedido<'a> {
    pub fn u(self, v: u32) -> Self {
        self.c.saida.extend_from_slice(&v.to_ne_bytes());
        self
    }
    pub fn i(self, v: i32) -> Self {
        self.u(v as u32)
    }
    pub fn s(self, t: &str) -> Self {
        let n = t.len() + 1;
        self.c.saida.extend_from_slice(&(n as u32).to_ne_bytes());
        self.c.saida.extend_from_slice(t.as_bytes());
        let pad = (4 - n % 4) % 4 + 1;
        self.c.saida.extend(std::iter::repeat(0).take(pad));
        self
    }
    /// O fd é emprestado: continua do chamador (o kernel duplica no envio).
    pub fn fd(self, f: RawFd) -> Self {
        self.c.saida_fds.push(f);
        self
    }
    pub fn fim(self) {
        let tam = (self.c.saida.len() - self.ini) as u32;
        let h = &mut self.c.saida[self.ini + 4..self.ini + 8];
        let op = u32::from_ne_bytes([h[0], h[1], h[2], h[3]]);
        h.copy_from_slice(&((tam << 16) | op).to_ne_bytes());
    }
}

/// Leitor dos argumentos de um evento.
pub struct Args<'a> {
    d: &'a [u8],
    p: usize,
}

impl<'a> Args<'a> {
    pub fn new(d: &'a [u8]) -> Self {
        Args { d, p: 0 }
    }
    pub fn u(&mut self) -> u32 {
        let v = self.d.get(self.p..self.p + 4).map(|b| u32::from_ne_bytes([b[0], b[1], b[2], b[3]]));
        self.p += 4;
        v.unwrap_or(0)
    }
    pub fn i(&mut self) -> i32 {
        self.u() as i32
    }
    pub fn s(&mut self) -> &'a str {
        let n = self.u() as usize;
        let b = self.d.get(self.p..self.p + n.saturating_sub(1)).unwrap_or(&[]);
        self.p += (n + 3) & !3;
        std::str::from_utf8(b).unwrap_or("")
    }
    pub fn arr(&mut self) -> &'a [u8] {
        let n = self.u() as usize;
        let b = self.d.get(self.p..self.p + n).unwrap_or(&[]);
        self.p += (n + 3) & !3;
        b
    }
}

impl Conexao {
    /// Conecta em $WAYLAND_DISPLAY (relativo a $XDG_RUNTIME_DIR) ou $WAYLAND_SOCKET.
    pub fn conectar() -> io::Result<Conexao> {
        let fd = if let Some(n) = std::env::var("WAYLAND_SOCKET").ok().and_then(|s| s.parse::<i32>().ok()) {
            std::env::remove_var("WAYLAND_SOCKET");
            unsafe { libc::fcntl(n, libc::F_SETFD, libc::FD_CLOEXEC) };
            unsafe { OwnedFd::from_raw_fd(n) }
        } else {
            let nome = std::env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "wayland-0".into());
            let cam = if nome.starts_with('/') {
                nome
            } else {
                let dir = std::env::var("XDG_RUNTIME_DIR")
                    .map_err(|_| io::Error::new(io::ErrorKind::NotFound, "XDG_RUNTIME_DIR vazio"))?;
                format!("{dir}/{nome}")
            };
            let s = std::os::unix::net::UnixStream::connect(&cam)?;
            OwnedFd::from(s)
        };
        Ok(Conexao {
            fd,
            saida: Vec::with_capacity(4096),
            saida_fds: Vec::new(),
            entrada: Vec::with_capacity(8192),
            ini: 0,
            fds: VecDeque::new(),
            proximo_id: 2,
        })
    }

    pub fn novo_id(&mut self) -> u32 {
        let id = self.proximo_id;
        self.proximo_id += 1;
        id
    }

    pub fn pedido(&mut self, obj: u32, op: u16) -> Pedido<'_> {
        let ini = self.saida.len();
        self.saida.extend_from_slice(&obj.to_ne_bytes());
        self.saida.extend_from_slice(&(op as u32).to_ne_bytes());
        Pedido { c: self, ini }
    }

    /// wl_display.get_registry → id do registro.
    pub fn registro(&mut self) -> u32 {
        let r = self.novo_id();
        self.pedido(DISPLAY, 1).u(r).fim();
        r
    }

    /// wl_display.sync → id do callback (o evento 0 dele marca "tudo antes chegou").
    pub fn sincronizar(&mut self) -> u32 {
        let cb = self.novo_id();
        self.pedido(DISPLAY, 0).u(cb).fim();
        cb
    }

    /// wl_registry.bind com new_id sem tipo (interface + versão explícitas).
    pub fn ligar(&mut self, reg: u32, nome: u32, iface: &str, versao: u32) -> u32 {
        let id = self.novo_id();
        self.pedido(reg, 0).u(nome).s(iface).u(versao).u(id).fim();
        id
    }

    /// Manda tudo que está no buffer (fds vão no primeiro pedaço).
    pub fn enviar(&mut self) -> io::Result<()> {
        let mut feito = 0;
        while feito < self.saida.len() {
            let mut iov = libc::iovec {
                iov_base: self.saida[feito..].as_ptr() as *mut libc::c_void,
                iov_len: self.saida.len() - feito,
            };
            let mut ctl = [0u64; 32];
            let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
            msg.msg_iov = &mut iov;
            msg.msg_iovlen = 1;
            if !self.saida_fds.is_empty() {
                let n = self.saida_fds.len().min(28);
                let tam = unsafe { libc::CMSG_SPACE((n * 4) as u32) } as usize;
                msg.msg_control = ctl.as_mut_ptr() as *mut libc::c_void;
                msg.msg_controllen = tam as _;
                unsafe {
                    let c = libc::CMSG_FIRSTHDR(&msg);
                    (*c).cmsg_level = libc::SOL_SOCKET;
                    (*c).cmsg_type = libc::SCM_RIGHTS;
                    (*c).cmsg_len = libc::CMSG_LEN((n * 4) as u32) as _;
                    std::ptr::copy_nonoverlapping(self.saida_fds.as_ptr(), libc::CMSG_DATA(c) as *mut i32, n);
                }
                self.saida_fds.drain(..n);
            }
            let r = unsafe { libc::sendmsg(self.fd.as_raw_fd(), &msg, libc::MSG_NOSIGNAL) };
            if r < 0 {
                let e = io::Error::last_os_error();
                if e.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                if e.kind() == io::ErrorKind::WouldBlock {
                    let mut p = libc::pollfd { fd: self.fd.as_raw_fd(), events: libc::POLLOUT, revents: 0 };
                    unsafe { libc::poll(&mut p, 1, 1000) };
                    continue;
                }
                return Err(e);
            }
            feito += r as usize;
        }
        self.saida.clear();
        Ok(())
    }

    /// Lê o que chegou no socket (bloqueia se não tiver nada). 0 = conexão fechou.
    pub fn ler(&mut self) -> io::Result<usize> {
        if self.ini > 0 {
            self.entrada.drain(..self.ini);
            self.ini = 0;
        }
        let antes = self.entrada.len();
        self.entrada.resize(antes + 8192, 0);
        let mut iov = libc::iovec {
            iov_base: self.entrada[antes..].as_mut_ptr() as *mut libc::c_void,
            iov_len: 8192,
        };
        let mut ctl = [0u64; 32];
        let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
        msg.msg_iov = &mut iov;
        msg.msg_iovlen = 1;
        msg.msg_control = ctl.as_mut_ptr() as *mut libc::c_void;
        msg.msg_controllen = std::mem::size_of_val(&ctl) as _;
        let r = loop {
            let r = unsafe { libc::recvmsg(self.fd.as_raw_fd(), &mut msg, libc::MSG_CMSG_CLOEXEC) };
            if r < 0 && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                continue;
            }
            break r;
        };
        if r < 0 {
            self.entrada.truncate(antes);
            return Err(io::Error::last_os_error());
        }
        self.entrada.truncate(antes + r as usize);
        unsafe {
            let mut c = libc::CMSG_FIRSTHDR(&msg);
            while !c.is_null() {
                if (*c).cmsg_level == libc::SOL_SOCKET && (*c).cmsg_type == libc::SCM_RIGHTS {
                    let n = ((*c).cmsg_len as usize - libc::CMSG_LEN(0) as usize) / 4;
                    let p = libc::CMSG_DATA(c) as *const i32;
                    for k in 0..n {
                        self.fds.push_back(OwnedFd::from_raw_fd(*p.add(k)));
                    }
                }
                c = libc::CMSG_NXTHDR(&msg, c);
            }
        }
        Ok(r as usize)
    }

    /// Próximo evento completo do buffer: (objeto, opcode). Os argumentos vão
    /// pra `dados` (reaproveitado, sem alocar depois de aquecido).
    pub fn proximo(&mut self, dados: &mut Vec<u8>) -> Option<(u32, u16)> {
        let d = &self.entrada[self.ini..];
        if d.len() < 8 {
            return None;
        }
        let obj = u32::from_ne_bytes([d[0], d[1], d[2], d[3]]);
        let h = u32::from_ne_bytes([d[4], d[5], d[6], d[7]]);
        let tam = (h >> 16) as usize;
        if tam < 8 || d.len() < tam {
            return None;
        }
        dados.clear();
        dados.extend_from_slice(&d[8..tam]);
        self.ini += tam;
        Some((obj, (h & 0xffff) as u16))
    }

    /// Pega o próximo fd recebido (na ordem em que os eventos chegaram).
    pub fn tomar_fd(&mut self) -> Option<OwnedFd> {
        self.fds.pop_front()
    }
}

impl AsRawFd for Conexao {
    fn as_raw_fd(&self) -> RawFd {
        self.fd.as_raw_fd()
    }
}

/// Trata eventos do wl_display (erro do protocolo = fim). true se era do display.
pub fn evento_do_display(obj: u32, op: u16, dados: &[u8], nome: &str) -> bool {
    if obj != DISPLAY {
        return false;
    }
    if op == 0 {
        let mut a = Args::new(dados);
        let (o, cod, m) = (a.u(), a.u(), a.s());
        eprintln!("{nome}: erro do compositor no objeto {o} (código {cod}): {m}");
        std::process::exit(1);
    }
    true
}
