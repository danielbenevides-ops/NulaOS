//! Sinais como fd (signalfd): SIGTERM, SIGINT, SIGWINCH etc. chegam pelo mesmo
//! poll do resto, sem handler assíncrono e sem flag global.

use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};

pub struct Sinais {
    fd: OwnedFd,
}

impl Sinais {
    pub fn capturar(lista: &[i32]) -> io::Result<Sinais> {
        unsafe {
            let mut set: libc::sigset_t = std::mem::zeroed();
            libc::sigemptyset(&mut set);
            for &s in lista {
                libc::sigaddset(&mut set, s);
            }
            if libc::sigprocmask(libc::SIG_BLOCK, &set, std::ptr::null_mut()) != 0 {
                return Err(crate::erro());
            }
            let fd = libc::signalfd(-1, &set, libc::SFD_NONBLOCK | libc::SFD_CLOEXEC);
            if fd < 0 {
                return Err(crate::erro());
            }
            Ok(Sinais { fd: OwnedFd::from_raw_fd(fd) })
        }
    }

    /// Próximo sinal pendente, se houver.
    pub fn proximo(&self) -> Option<i32> {
        let mut info: libc::signalfd_siginfo = unsafe { std::mem::zeroed() };
        let n = unsafe {
            libc::read(
                self.fd.as_raw_fd(),
                &mut info as *mut _ as *mut libc::c_void,
                std::mem::size_of::<libc::signalfd_siginfo>(),
            )
        };
        (n > 0).then_some(info.ssi_signo as i32)
    }
}

impl AsRawFd for Sinais {
    fn as_raw_fd(&self) -> RawFd {
        self.fd.as_raw_fd()
    }
}

/// Os filhos não devem herdar a máscara bloqueada. Chame no filho antes do exec.
pub fn desbloquear_todos() {
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigfillset(&mut set);
        libc::sigprocmask(libc::SIG_UNBLOCK, &set, std::ptr::null_mut());
    }
}
