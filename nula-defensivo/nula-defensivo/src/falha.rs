//! Caminho de falha seguro.
//!
//! Se algo der muito errado, o componente não pode deixar o terminal quebrado
//! nem ficar meio vivo. O gancho de pânico restaura o terminal, escreve uma
//! linha com write(2) direto (sem buffer, sem alocar) e sai. Com panic=abort no
//! perfil de release, não existe desenrolar pilha no meio do caos.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

static TERMIOS: OnceLock<libc::termios> = OnceLock::new();
static INSTALADO: AtomicBool = AtomicBool::new(false);

pub(crate) fn guardar_termios(t: libc::termios) {
    let _ = TERMIOS.set(t);
}

fn escrever_cru(b: &[u8]) {
    unsafe { libc::write(2, b.as_ptr() as *const libc::c_void, b.len()) };
}

/// Instala o gancho de pânico. `nome` aparece na mensagem.
pub fn instalar(nome: &'static str) {
    if INSTALADO.swap(true, Ordering::SeqCst) {
        return;
    }
    std::panic::set_hook(Box::new(move |info| {
        if let Some(t) = TERMIOS.get() {
            unsafe { libc::tcsetattr(0, libc::TCSANOW, t) };
            escrever_cru(b"\x1b[?25h\x1b[?1049l");
        }
        escrever_cru(nome.as_bytes());
        escrever_cru(b": falha interna, saindo com seguranca\n");
        if let Some(l) = info.location() {
            let s = format!("  em {}:{}\n", l.file(), l.line());
            escrever_cru(s.as_bytes());
        }
    }));
}

/// Converte um erro "não fatal" em degradação: devolve o padrão e segue.
/// Ex.: /proc/<pid>/stat sumiu porque o processo morreu entre listar e ler.
pub fn ou_padrao<T: Default, E>(r: Result<T, E>) -> T {
    r.unwrap_or_default()
}
