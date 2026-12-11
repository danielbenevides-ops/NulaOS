//! PAM do jeito padrão: pam_start("nula-trava", usuário) → pam_authenticate →
//! pam_setcred(PAM_REFRESH_CRED) → pam_end. Quem decide se a senha confere são
//! os módulos do sistema (/etc/pam.d/nula-trava); este programa nunca lê
//! /etc/shadow nem guarda a senha. A conversa entrega uma cópia em malloc
//! (o PAM exige e libera) e a nossa fica num buffer travado que é zerado.

use nula_defensivo::segredo::Segredo;
use std::ffi::CString;
use std::os::raw::{c_char, c_int, c_void};

#[repr(C)]
struct Mensagem {
    estilo: c_int,
    texto: *const c_char,
}
#[repr(C)]
struct Resposta {
    resp: *mut c_char,
    retcode: c_int,
}
#[repr(C)]
struct Conversa {
    f: extern "C" fn(c_int, *mut *const Mensagem, *mut *mut Resposta, *mut c_void) -> c_int,
    dados: *mut c_void,
}

#[link(name = "pam")]
extern "C" {
    fn pam_start(serv: *const c_char, user: *const c_char, conv: *const Conversa, h: *mut *mut c_void) -> c_int;
    fn pam_authenticate(h: *mut c_void, flags: c_int) -> c_int;
    fn pam_setcred(h: *mut c_void, flags: c_int) -> c_int;
    fn pam_end(h: *mut c_void, status: c_int) -> c_int;
}

const PAM_SUCCESS: c_int = 0;
const PAM_BUF_ERR: c_int = 5;
const PAM_CONV_ERR: c_int = 19;
const PAM_REFRESH_CRED: c_int = 0x0010;

struct Dados<'a> {
    senha: &'a Segredo,
    usuario: &'a CString,
}

unsafe fn copia_c(b: &[u8]) -> *mut c_char {
    let p = libc::malloc(b.len() + 1) as *mut u8;
    if !p.is_null() {
        std::ptr::copy_nonoverlapping(b.as_ptr(), p, b.len());
        *p.add(b.len()) = 0;
    }
    p as *mut c_char
}

extern "C" fn conversa(n: c_int, msgs: *mut *const Mensagem, resp: *mut *mut Resposta, dados: *mut c_void) -> c_int {
    if n <= 0 || n > 32 {
        return PAM_CONV_ERR;
    }
    unsafe {
        let d = &*(dados as *const Dados);
        let r = libc::calloc(n as usize, std::mem::size_of::<Resposta>()) as *mut Resposta;
        if r.is_null() {
            return PAM_BUF_ERR;
        }
        for i in 0..n as usize {
            let m = &**msgs.add(i);
            (*r.add(i)).resp = match m.estilo {
                1 => copia_c(d.senha.bytes()),           // PAM_PROMPT_ECHO_OFF
                2 => copia_c(d.usuario.as_bytes()),       // PAM_PROMPT_ECHO_ON
                _ => std::ptr::null_mut(),                // aviso/erro: ignorado
            };
        }
        *resp = r;
    }
    PAM_SUCCESS
}

pub fn usuario_atual() -> Option<CString> {
    unsafe {
        let pw = libc::getpwuid(libc::getuid());
        if pw.is_null() {
            return None;
        }
        Some(std::ffi::CStr::from_ptr((*pw).pw_name).to_owned())
    }
}

/// true se a senha confere. Bloqueia (rodar fora da thread da tela).
pub fn autenticar(servico: &str, usuario: &CString, senha: &Segredo) -> bool {
    let serv = CString::new(servico).unwrap();
    let dados = Dados { senha, usuario };
    let conv = Conversa { f: conversa, dados: &dados as *const Dados as *mut c_void };
    let mut h: *mut c_void = std::ptr::null_mut();
    unsafe {
        if pam_start(serv.as_ptr(), usuario.as_ptr(), &conv, &mut h) != PAM_SUCCESS {
            return false;
        }
        let r = pam_authenticate(h, 0);
        if r == PAM_SUCCESS {
            pam_setcred(h, PAM_REFRESH_CRED);
        }
        pam_end(h, r);
        r == PAM_SUCCESS
    }
}
