//! Buffer de pixels em memfd compartilhado com o compositor (XRGB8888).

use crate::wl::Conexao;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

pub struct Buffer {
    pub id: u32,
    pub l: usize,
    pub a: usize,
    /// O compositor ainda está lendo (não mexer até chegar o release).
    pub ocupado: bool,
    ptr: *mut u32,
    tam: usize,
}

impl Buffer {
    pub fn novo(c: &mut Conexao, shm: u32, l: usize, a: usize) -> io::Result<Buffer> {
        let tam = l * a * 4;
        let fd = unsafe { libc::memfd_create(c"nula-tela".as_ptr(), libc::MFD_CLOEXEC) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };
        if unsafe { libc::ftruncate(fd.as_raw_fd(), tam as libc::off_t) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let ptr = unsafe {
            libc::mmap(std::ptr::null_mut(), tam, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, fd.as_raw_fd(), 0)
        };
        if ptr == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        let pool = c.novo_id();
        c.pedido(shm, 0).u(pool).fd(fd.as_raw_fd()).i(tam as i32).fim();
        let id = c.novo_id();
        // create_buffer(id, offset, largura, altura, stride, formato=1 XRGB8888)
        c.pedido(pool, 0).u(id).i(0).i(l as i32).i(a as i32).i(l as i32 * 4).u(1).fim();
        c.pedido(pool, 1).fim(); // wl_shm_pool.destroy (o buffer continua valendo)
        c.enviar()?; // o fd precisa sair antes de ser fechado aqui
        Ok(Buffer { id, l, a, ocupado: false, ptr: ptr as *mut u32, tam })
    }

    pub fn pixels(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.ptr, self.l * self.a) }
    }

    pub fn destruir(self, c: &mut Conexao) {
        c.pedido(self.id, 0).fim();
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe { libc::munmap(self.ptr as *mut libc::c_void, self.tam) };
    }
}
