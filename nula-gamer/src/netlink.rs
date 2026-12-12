//! Eventos de processo do kernel (proc connector). O kernel avisa cada exec/exit,
//! então o daemon dorme até algo acontecer em vez de varrer /proc toda hora.

use std::io;
use std::mem::size_of;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};

const CN_IDX_PROC: u32 = 1;
const CN_VAL_PROC: u32 = 1;
const PROC_CN_MCAST_LISTEN: u32 = 1;
const PROC_EVENT_EXEC: u32 = 0x0000_0002;
const PROC_EVENT_COMM: u32 = 0x0000_0200;
const PROC_EVENT_EXIT: u32 = 0x8000_0000;

/// Com filtro, nem EXIT pede: thread que termina também gera EXIT, e um navegador cria e
/// mata centenas por segundo. A saída do jogo vem por pidfd (um fd por jogo, acorda só quando ELE sai).
const PROC_EVENT_EXEC_COMM: u32 = PROC_EVENT_EXEC | PROC_EVENT_COMM;

const NLMSG_HDR: usize = 16;

/// Kernel 6.6+ aceita filtro por tipo de evento no próprio pedido de inscrição
/// (struct proc_input { mcast_op, event_type }). Sem filtro o kernel manda TODO fork
/// e toda thread nova: num jogo com 100 threads isso é acordar o daemon à toa.
fn kernel_filtra() -> bool {
    if std::env::var_os("NULA_GAMER_SEM_FILTRO").is_some() {
        return false;
    }
    let mut u: libc::utsname = unsafe { std::mem::zeroed() };
    if unsafe { libc::uname(&mut u) } != 0 {
        return false;
    }
    let rel: String = u.release.iter().take_while(|c| **c != 0).map(|c| *c as u8 as char).collect();
    let mut n = rel.split(|c: char| !c.is_ascii_digit()).filter_map(|x| x.parse::<u32>().ok());
    let (a, b) = (n.next().unwrap_or(0), n.next().unwrap_or(0));
    (a, b) >= (6, 6)
}
const CN_MSG: usize = 20;

pub enum Evento {
    /// processo (tgid) trocou de programa ou de nome: vale olhar de novo
    Olhar(i32),
    /// processo inteiro (não só uma thread) saiu
    Saiu(i32),
}

pub struct ProcConn {
    fd: OwnedFd,
}

impl ProcConn {
    pub fn abrir() -> io::Result<ProcConn> {
        unsafe {
            let fd = libc::socket(
                libc::AF_NETLINK,
                libc::SOCK_DGRAM | libc::SOCK_CLOEXEC,
                libc::NETLINK_CONNECTOR,
            );
            if fd < 0 {
                return Err(io::Error::last_os_error());
            }
            let fd = OwnedFd::from_raw_fd(fd);
            let mut sa: libc::sockaddr_nl = std::mem::zeroed();
            sa.nl_family = libc::AF_NETLINK as u16;
            sa.nl_pid = 0; // o kernel escolhe
            sa.nl_groups = CN_IDX_PROC;
            if libc::bind(
                fd.as_raw_fd(),
                &sa as *const _ as *const libc::sockaddr,
                size_of::<libc::sockaddr_nl>() as u32,
            ) < 0
            {
                return Err(io::Error::last_os_error());
            }
            // buffer de recepção maior: rajadas de exec (compilação) não perdem evento
            let tam: libc::c_int = 1 << 20;
            libc::setsockopt(
                fd.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_RCVBUF,
                &tam as *const _ as *const libc::c_void,
                size_of::<libc::c_int>() as u32,
            );
            // pede pra ouvir (só exec/comm/exit quando o kernel deixa filtrar)
            let filtra = kernel_filtra();
            let carga: usize = if filtra { 8 } else { 4 };
            let total = NLMSG_HDR + CN_MSG + carga;
            let mut buf = vec![0u8; total];
            buf[0..4].copy_from_slice(&(total as u32).to_ne_bytes()); // nlmsg_len
            buf[4..6].copy_from_slice(&(libc::NLMSG_DONE as u16).to_ne_bytes()); // type
            buf[12..16].copy_from_slice(&(libc::getpid() as u32).to_ne_bytes());
            let c = NLMSG_HDR;
            buf[c..c + 4].copy_from_slice(&CN_IDX_PROC.to_ne_bytes());
            buf[c + 4..c + 8].copy_from_slice(&CN_VAL_PROC.to_ne_bytes());
            buf[c + 16..c + 18].copy_from_slice(&(carga as u16).to_ne_bytes()); // len
            buf[c + 20..c + 24].copy_from_slice(&PROC_CN_MCAST_LISTEN.to_ne_bytes());
            if filtra {
                buf[c + 24..c + 28].copy_from_slice(&PROC_EVENT_EXEC_COMM.to_ne_bytes());
            }
            let mut dst: libc::sockaddr_nl = std::mem::zeroed();
            dst.nl_family = libc::AF_NETLINK as u16;
            let r = libc::sendto(
                fd.as_raw_fd(),
                buf.as_ptr() as *const libc::c_void,
                buf.len(),
                0,
                &dst as *const _ as *const libc::sockaddr,
                size_of::<libc::sockaddr_nl>() as u32,
            );
            if r < 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(ProcConn { fd })
        }
    }

    pub fn raw(&self) -> RawFd {
        self.fd.as_raw_fd()
    }

    /// Lê o que tiver sem bloquear. `perdeu` vira true se o buffer estourou (ENOBUFS).
    pub fn ler(&self, saida: &mut Vec<Evento>, perdeu: &mut bool) {
        let mut buf = [0u8; 8192];
        loop {
            let n = unsafe {
                libc::recv(self.raw(), buf.as_mut_ptr() as *mut libc::c_void, buf.len(), libc::MSG_DONTWAIT)
            };
            if n < 0 {
                let e = io::Error::last_os_error();
                if e.raw_os_error() == Some(libc::ENOBUFS) {
                    *perdeu = true;
                    continue;
                }
                return;
            }
            let n = n as usize;
            let mut off = 0;
            while off + NLMSG_HDR <= n {
                let len = u32::from_ne_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
                if len < NLMSG_HDR || off + len > n {
                    break;
                }
                let ev = off + NLMSG_HDR + CN_MSG;
                if ev + 24 <= off + len {
                    let what = u32::from_ne_bytes(buf[ev..ev + 4].try_into().unwrap());
                    let d = ev + 16; // what, cpu, timestamp_ns
                    let pid = i32::from_ne_bytes(buf[d..d + 4].try_into().unwrap());
                    let tgid = i32::from_ne_bytes(buf[d + 4..d + 8].try_into().unwrap());
                    match what {
                        PROC_EVENT_EXEC | PROC_EVENT_COMM => saida.push(Evento::Olhar(tgid)),
                        PROC_EVENT_EXIT if pid == tgid => saida.push(Evento::Saiu(tgid)),
                        _ => {}
                    }
                }
                off += (len + 3) & !3;
            }
        }
    }
}
