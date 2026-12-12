//! Tecla do Wayland → texto, com libxkbcommon. O compositor manda o mapa de
//! teclas (fd + tamanho) e os modificadores; a gente só traduz.

use std::os::fd::{AsRawFd, OwnedFd};
use std::os::raw::{c_char, c_int, c_void};

#[link(name = "xkbcommon")]
extern "C" {
    fn xkb_context_new(flags: c_int) -> *mut c_void;
    fn xkb_context_unref(c: *mut c_void);
    fn xkb_keymap_new_from_buffer(c: *mut c_void, b: *const c_char, n: usize, fmt: c_int, flags: c_int) -> *mut c_void;
    fn xkb_keymap_unref(k: *mut c_void);
    fn xkb_state_new(k: *mut c_void) -> *mut c_void;
    fn xkb_state_unref(s: *mut c_void);
    fn xkb_state_update_mask(s: *mut c_void, dep: u32, lat: u32, loc: u32, dl: u32, ll: u32, lol: u32) -> c_int;
    fn xkb_state_key_get_one_sym(s: *mut c_void, key: u32) -> u32;
    fn xkb_state_key_get_utf8(s: *mut c_void, key: u32, buf: *mut c_char, n: usize) -> c_int;
}

pub enum Tecla {
    Enter,
    Apagar,
    Esc,
    Texto([u8; 8], usize),
    Nada,
}

pub struct Teclado {
    ctx: *mut c_void,
    mapa: *mut c_void,
    estado: *mut c_void,
}

impl Teclado {
    /// `fd`/`tam` do evento wl_keyboard.keymap (formato 1 = xkb texto).
    pub fn do_mapa(fd: OwnedFd, tam: usize) -> Option<Teclado> {
        unsafe {
            let p = libc::mmap(std::ptr::null_mut(), tam, libc::PROT_READ, libc::MAP_PRIVATE, fd.as_raw_fd(), 0);
            if p == libc::MAP_FAILED {
                return None;
            }
            let n = libc::strnlen(p as *const c_char, tam);
            let ctx = xkb_context_new(0);
            let mapa = if ctx.is_null() { std::ptr::null_mut() } else { xkb_keymap_new_from_buffer(ctx, p as *const c_char, n, 1, 0) };
            libc::munmap(p, tam);
            if mapa.is_null() {
                if !ctx.is_null() {
                    xkb_context_unref(ctx);
                }
                return None;
            }
            let estado = xkb_state_new(mapa);
            Some(Teclado { ctx, mapa, estado })
        }
    }

    pub fn modificadores(&mut self, dep: u32, lat: u32, loc: u32, grupo: u32) {
        unsafe { xkb_state_update_mask(self.estado, dep, lat, loc, 0, 0, grupo) };
    }

    /// `tecla` é o código evdev do evento wl_keyboard.key (xkb soma 8).
    pub fn traduzir(&self, tecla: u32) -> Tecla {
        let k = tecla + 8;
        let sym = unsafe { xkb_state_key_get_one_sym(self.estado, k) };
        match sym {
            0xff0d | 0xff8d => return Tecla::Enter,
            0xff08 => return Tecla::Apagar,
            0xff1b => return Tecla::Esc,
            _ => {}
        }
        let mut b = [0u8; 8];
        let n = unsafe { xkb_state_key_get_utf8(self.estado, k, b.as_mut_ptr() as *mut c_char, 8) };
        if n <= 0 || n >= 8 || b[0] < 0x20 || b[0] == 0x7f {
            return Tecla::Nada;
        }
        Tecla::Texto(b, n as usize)
    }
}

impl Drop for Teclado {
    fn drop(&mut self) {
        unsafe {
            xkb_state_unref(self.estado);
            xkb_keymap_unref(self.mapa);
            xkb_context_unref(self.ctx);
        }
    }
}
