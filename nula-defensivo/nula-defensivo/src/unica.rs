//! Instância única via socket Unix abstrato.
//!
//! O nome fica no espaço abstrato do kernel (começa com \0), então não existe
//! arquivo de trava pra sobrar depois de um crash: quando o processo morre, o
//! nome é liberado na hora. A segunda instância conecta na primeira, manda um
//! pedido curto (ex.: "mostrar") e sai.

use std::io::{self, Read, Write};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
use std::time::Duration;

pub enum Instancia {
    /// Somos a primeira. O listener fica não bloqueante pra entrar no poll.
    Primeira(UnixListener),
    /// Já tinha uma rodando; o pedido foi entregue (ou não, se ela travou).
    JaExiste { entregue: bool },
}

fn endereco(nome: &str) -> io::Result<SocketAddr> {
    let uid = unsafe { libc::getuid() };
    SocketAddr::from_abstract_name(format!("nula.{nome}.{uid}").as_bytes())
}

/// Tenta virar a instância única de `nome` (por usuário).
pub fn garantir(nome: &str, pedido: &[u8]) -> io::Result<Instancia> {
    let end = endereco(nome)?;
    match UnixListener::bind_addr(&end) {
        Ok(l) => {
            l.set_nonblocking(true)?;
            Ok(Instancia::Primeira(l))
        }
        Err(e) if e.kind() == io::ErrorKind::AddrInUse => {
            let entregue = UnixStream::connect_addr(&end)
                .and_then(|mut s| {
                    s.set_write_timeout(Some(Duration::from_millis(200)))?;
                    s.write_all(pedido)
                })
                .is_ok();
            Ok(Instancia::JaExiste { entregue })
        }
        Err(e) => Err(e),
    }
}

/// Lê um pedido pendente (não bloqueia). Pedidos têm até 64 bytes.
pub fn pedido_pendente(l: &UnixListener, buf: &mut [u8; 64]) -> Option<usize> {
    let (mut s, _) = l.accept().ok()?;
    s.set_read_timeout(Some(Duration::from_millis(50))).ok()?;
    s.read(buf).ok()
}

/// Diz se a instância única `nome` do usuário `uid` está rodando, sem falar com
/// ela (só procura o nome abstrato em /proc/net/unix). Serve pra um programa
/// saber, por exemplo, se a tela de bloqueio está ativa.
pub fn existe(nome: &str, uid: u32) -> bool {
    let alvo = format!("@nula.{nome}.{uid}");
    std::fs::read_to_string("/proc/net/unix")
        .map(|s| s.lines().any(|l| l.split_whitespace().last() == Some(alvo.as_str())))
        .unwrap_or(false)
}
