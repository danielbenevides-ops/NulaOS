//! Laço guiado por evento: poll em poucos fds + timerfd. O processo dorme de
//! verdade entre eventos (0% de CPU parado) e acorda na hora certa.

use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::time::Duration;

pub struct Relogio {
    fd: OwnedFd,
}

impl Relogio {
    /// Relógio monotônico que dispara a cada `periodo`.
    pub fn periodico(periodo: Duration) -> io::Result<Relogio> {
        let fd = unsafe {
            libc::timerfd_create(libc::CLOCK_MONOTONIC, libc::TFD_NONBLOCK | libc::TFD_CLOEXEC)
        };
        if fd < 0 {
            return Err(crate::erro());
        }
        let r = Relogio { fd: unsafe { OwnedFd::from_raw_fd(fd) } };
        r.reprogramar(periodo)?;
        Ok(r)
    }

    pub fn reprogramar(&self, periodo: Duration) -> io::Result<()> {
        let ts = libc::timespec {
            tv_sec: periodo.as_secs() as _,
            tv_nsec: periodo.subsec_nanos() as _,
        };
        let spec = libc::itimerspec { it_interval: ts, it_value: ts };
        if unsafe { libc::timerfd_settime(self.fd.as_raw_fd(), 0, &spec, std::ptr::null_mut()) } != 0 {
            return Err(crate::erro());
        }
        Ok(())
    }

    /// Consome os disparos pendentes; devolve quantos foram.
    pub fn consumir(&self) -> u64 {
        let mut n: u64 = 0;
        unsafe { libc::read(self.fd.as_raw_fd(), &mut n as *mut u64 as *mut libc::c_void, 8) };
        n
    }
}

impl AsRawFd for Relogio {
    fn as_raw_fd(&self) -> RawFd {
        self.fd.as_raw_fd()
    }
}

/// Espera algum dos fds ficar pronto. `prontos[i]` diz se o fd `i` acordou.
/// Os eventos de cada fd vêm em `eventos` (POLLIN, POLLPRI...).
pub fn esperar(fds: &[(RawFd, i16)], prontos: &mut [bool], timeout_ms: i32) -> io::Result<usize> {
    let mut pfd = [libc::pollfd { fd: -1, events: 0, revents: 0 }; 8];
    let n = fds.len().min(8);
    for i in 0..n {
        pfd[i] = libc::pollfd { fd: fds[i].0, events: fds[i].1, revents: 0 };
    }
    let r = loop {
        let r = unsafe { libc::poll(pfd.as_mut_ptr(), n as _, timeout_ms) };
        if r < 0 && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
            continue;
        }
        break r;
    };
    if r < 0 {
        return Err(crate::erro());
    }
    for i in 0..n {
        prontos[i] = pfd[i].revents != 0;
    }
    Ok(r as usize)
}

/// Relógio monotônico em nanossegundos (pra medir sem alocar).
pub fn agora_ns() -> u64 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    ts.tv_sec as u64 * 1_000_000_000 + ts.tv_nsec as u64
}
