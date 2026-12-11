//! Buffer de senha: tamanho fixo, travado na RAM (nunca vai pra swap/zram),
//! fora de core dump, e zerado com escrita volátil (o compilador não pode
//! "otimizar" a limpeza fora) assim que não precisa mais.

pub const MAX: usize = 512;

pub struct Segredo {
    buf: Box<[u8; MAX]>,
    len: usize,
}

impl Default for Segredo {
    fn default() -> Self {
        Self::new()
    }
}

impl Segredo {
    pub fn new() -> Segredo {
        let buf = Box::new([0u8; MAX]);
        unsafe {
            let p = buf.as_ptr() as *mut libc::c_void;
            libc::mlock(p, MAX);
            libc::madvise(((p as usize) & !4095) as *mut libc::c_void, 4096 * 2, libc::MADV_DONTDUMP);
        }
        Segredo { buf, len: 0 }
    }

    /// Acrescenta bytes (falso se não couber; o que já tinha fica).
    pub fn acrescentar(&mut self, b: &[u8]) -> bool {
        if self.len + b.len() > MAX - 1 {
            return false;
        }
        self.buf[self.len..self.len + b.len()].copy_from_slice(b);
        self.len += b.len();
        true
    }

    /// Apaga o último caractere UTF-8.
    pub fn apagar_ultimo(&mut self) {
        while self.len > 0 {
            self.len -= 1;
            let b = self.buf[self.len];
            unsafe { std::ptr::write_volatile(&mut self.buf[self.len], 0) };
            if b & 0xc0 != 0x80 {
                break;
            }
        }
    }

    pub fn limpar(&mut self) {
        for b in self.buf.iter_mut() {
            unsafe { std::ptr::write_volatile(b, 0) };
        }
        std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
        self.len = 0;
    }

    pub fn bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }

    /// Quantos caracteres (pra desenhar os pontinhos).
    pub fn caracteres(&self) -> usize {
        self.bytes().iter().filter(|&&b| b & 0xc0 != 0x80).count()
    }

    pub fn vazio(&self) -> bool {
        self.len == 0
    }

    /// Cópia em outro buffer travado (pra entregar à thread do PAM).
    pub fn copia(&self) -> Segredo {
        let mut s = Segredo::new();
        s.acrescentar(self.bytes());
        s
    }
}

impl Drop for Segredo {
    fn drop(&mut self) {
        self.limpar();
        unsafe { libc::munlock(self.buf.as_ptr() as *const libc::c_void, MAX) };
    }
}
