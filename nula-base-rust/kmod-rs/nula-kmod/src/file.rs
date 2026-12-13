//! libkmod-file.c: abre o módulo, descobre a compressão pelos primeiros bytes e descompacta
//! (zstd e xz com as mesmas bibliotecas do C; gzip só com a feature "gzip"). Na versão kmod34
//! as bibliotecas são abertas com dlopen só quando aparece um módulo comprimido (ver dl.rs).

use crate::base::*;
use crate::ctx::Ctx;

const F: &str = "libkmod/libkmod-file.c";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Comp {
    None,
    Zstd,
    Xz,
    #[cfg(feature = "gzip")]
    Gz,
}

pub enum Mem {
    Map(*const u8, usize),
    Vec(Vec<u8>),
}

pub struct KFile {
    pub fd: i32,
    pub comp: Comp,
    /// None = ainda não carregado ou a carga falhou (memory == NULL no C).
    pub mem: Option<Mem>,
    /// elf já montado (kmod_file_get_elf guarda o resultado; NULL não fica guardado)
    pub elf_ok: bool,
}

impl Drop for KFile {
    fn drop(&mut self) {
        if let Some(Mem::Map(p, n)) = self.mem {
            unsafe { libc::munmap(p as *mut libc::c_void, n) };
        }
        if self.fd >= 0 {
            unsafe { libc::close(self.fd) };
        }
    }
}

impl KFile {
    pub fn data(&self) -> Option<&[u8]> {
        match &self.mem {
            None => None,
            Some(Mem::Map(p, n)) => Some(unsafe { std::slice::from_raw_parts(*p, *n) }),
            Some(Mem::Vec(v)) => Some(v.as_slice()),
        }
    }
}

const MAGIC_ZSTD: &[u8] = &[0x28, 0xB5, 0x2F, 0xFD];
const MAGIC_XZ: &[u8] = &[0xfd, b'7', b'z', b'X', b'Z', 0];
#[cfg(feature = "gzip")]
const MAGIC_GZ: &[u8] = &[0x1f, 0x8b];

/// kmod_file_open(). Err(errno) como o C deixa em errno.
pub fn open(path: &[u8]) -> Result<KFile, i32> {
    let c = cs(path);
    let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC) };
    if fd < 0 {
        return Err(errno());
    }
    let magic_max = 6;
    let r = read_fd_str(fd, magic_max + 1);
    unsafe { libc::lseek(fd, 0, libc::SEEK_SET) };
    let buf = match r {
        Err(e) => {
            unsafe { libc::close(fd) };
            return Err(e);
        }
        Ok(b) => b,
    };
    if buf.len() != magic_max {
        unsafe { libc::close(fd) };
        return Err(EINVAL);
    }
    let comp = if buf.starts_with(MAGIC_ZSTD) {
        Comp::Zstd
    } else if buf.starts_with(MAGIC_XZ) {
        Comp::Xz
    } else {
        #[cfg(feature = "gzip")]
        {
            if buf.starts_with(MAGIC_GZ) {
                Comp::Gz
            } else {
                Comp::None
            }
        }
        #[cfg(not(feature = "gzip"))]
        {
            Comp::None
        }
    };
    Ok(KFile { fd, comp, mem: None, elf_ok: false })
}

/// kmod_file_load_contents(): só carrega se ainda não há memória (os erros já vão pro log).
/// Err(errno positivo) é o valor que o kmod 34 devolve (o 31 não devolve nada).
pub fn load_contents(ctx: &Ctx, f: &mut KFile) -> Result<(), i32> {
    if f.mem.is_some() {
        return Ok(());
    }
    match f.comp {
        Comp::None => {
            let mut st: libc::stat = unsafe { std::mem::zeroed() };
            if unsafe { libc::fstat(f.fd, &mut st) } < 0 {
                return Err(errno());
            }
            let n = st.st_size as usize;
            let p = unsafe { libc::mmap(std::ptr::null_mut(), n, libc::PROT_READ, libc::MAP_PRIVATE, f.fd, 0) };
            if p == libc::MAP_FAILED {
                // o C 31 guarda MAP_FAILED e segue; tratamos como sem memória
                return Err(errno());
            }
            f.mem = Some(Mem::Map(p as *const u8, n));
            Ok(())
        }
        #[cfg(not(feature = "kmod34"))]
        Comp::Zstd => {
            load_zstd(ctx, f);
            Ok(())
        }
        #[cfg(feature = "kmod34")]
        Comp::Zstd => load_zstd34(ctx, f),
        Comp::Xz => load_xz(ctx, f),
        #[cfg(feature = "gzip")]
        Comp::Gz => load_gz(ctx, f),
    }
}

fn read_fd(fd: i32, buf: &mut [u8]) -> Result<usize, i32> {
    let r = unsafe { libc::read(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
    if r < 0 {
        Err(errno())
    } else {
        Ok(r as usize)
    }
}

/// kmod 34 (libkmod-file-zstd.c): mapeia o arquivo inteiro e descompacta de uma vez no tamanho
/// que o cabeçalho do primeiro quadro diz.
#[cfg(feature = "kmod34")]
fn load_zstd34(ctx: &Ctx, f: &mut KFile) -> Result<(), i32> {
    use crate::dl::{ZSTD_CONTENTSIZE_ERROR, ZSTD_CONTENTSIZE_UNKNOWN};
    const G: &str = "libkmod/libkmod-file-zstd.c";
    const FN: &str = "kmod_file_load_zstd";
    // libzstd só é aberta agora (dlopen), quando aparece um módulo .zst de verdade
    let z = match crate::dl::zstd() {
        Ok(z) => z,
        Err(e) => {
            ctx.kerr(G, 56, FN, &fmtb!("zstd: can't load and resolve symbols (", strerror(-e), ")"));
            return Err(EINVAL);
        }
    };
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe { libc::fstat(f.fd, &mut st) } < 0 {
        let e = errno();
        ctx.kerr(G, 63, FN, &fmtb!("zstd: ", strerror(e), "\n"));
        return Err(e);
    }
    let n = st.st_size as usize;
    let p = unsafe { libc::mmap(std::ptr::null_mut(), n, libc::PROT_READ, libc::MAP_PRIVATE, f.fd, 0) };
    if p == libc::MAP_FAILED {
        return Err(errno());
    }
    struct Map(*mut libc::c_void, usize);
    impl Drop for Map {
        fn drop(&mut self) {
            unsafe { libc::munmap(self.0, self.1) };
        }
    }
    let m = Map(p, n);
    let frame = unsafe { (z.get_frame_content_size)(m.0, m.1) };
    if frame == 0 || frame == ZSTD_CONTENTSIZE_UNKNOWN || frame == ZSTD_CONTENTSIZE_ERROR {
        ctx.kerr(G, 80, FN, b"zstd: Failed to determine decompression size\n");
        return Err(EINVAL);
    }
    if frame > usize::MAX as u64 {
        return Err(ENOMEM);
    }
    let mut out: Vec<u8> = Vec::new();
    if out.try_reserve_exact(frame as usize).is_err() {
        return Err(ENOMEM);
    }
    let r = unsafe { (z.decompress)(out.as_mut_ptr() as *mut libc::c_void, frame as usize, m.0, m.1) };
    if unsafe { (z.is_error)(r) } != 0 {
        let nome = unsafe { std::ffi::CStr::from_ptr((z.get_error_name)(r)) }.to_bytes();
        ctx.kerr(G, 98, FN, &fmtb!("zstd: ", nome, "\n"));
        return Err(EINVAL);
    }
    unsafe { out.set_len(r) };
    f.mem = Some(Mem::Vec(out));
    Ok(())
}

/// kmod 34 (libkmod-file-xz.c), com a liblzma aberta só agora (dlopen).
/// inline(never): os dois buffers de 8 KB na pilha só existem quando o módulo é xz (se a função
/// fosse embutida em load_contents, toda carga, até de .zst, tocaria 16 KB de pilha).
#[cfg(feature = "kmod34")]
#[inline(never)]
fn load_xz(ctx: &Ctx, f: &mut KFile) -> Result<(), i32> {
    use crate::dl::*;
    const FX: &str = "kmod_file_load_xz";
    let lz = match crate::dl::lzma() {
        Ok(z) => z,
        Err(e) => {
            ctx.kerr(F, 0, FX, &fmtb!("xz: can't load and resolve symbols (", strerror(-e), ")"));
            return Err(EINVAL);
        }
    };
    let mut strm = LzmaStream::novo();
    let r = unsafe { (lz.stream_decoder)(&mut strm, u64::MAX, LZMA_CONCATENATED) };
    if r == LZMA_MEM_ERROR {
        ctx.kerr(F, 0, FX, &fmtb!("xz: ", strerror(ENOMEM), "\n"));
        return Err(ENOMEM);
    } else if r != LZMA_OK {
        ctx.kerr(F, 0, FX, b"xz: Internal error (bug)\n");
        return Err(EINVAL);
    }
    let ret = xz_uncompress(ctx, lz, &mut strm, f);
    unsafe { (lz.end)(&mut strm) };
    ret
}

#[cfg(feature = "kmod34")]
#[inline(never)]
fn xz_uncompress(ctx: &Ctx, lz: &crate::dl::Lzma, strm: &mut crate::dl::LzmaStream, f: &mut KFile) -> Result<(), i32> {
    use crate::dl::*;
    const BUFSIZ: usize = 8192;
    let mut inb = [0u8; BUFSIZ];
    let mut outb = [0u8; BUFSIZ];
    let mut action = LZMA_RUN;
    let mut total: Vec<u8> = Vec::new();
    strm.avail_in = 0;
    strm.next_out = outb.as_mut_ptr();
    strm.avail_out = BUFSIZ;
    loop {
        if strm.avail_in == 0 {
            let n = read_fd(f.fd, &mut inb)?;
            strm.next_in = inb.as_ptr();
            strm.avail_in = n;
            if n == 0 {
                action = LZMA_FINISH;
            }
        }
        let r = unsafe { (lz.code)(strm, action) };
        if strm.avail_out == 0 || r != LZMA_OK {
            total.extend_from_slice(&outb[..BUFSIZ - strm.avail_out]);
            strm.next_out = outb.as_mut_ptr();
            strm.avail_out = BUFSIZ;
        }
        if r == LZMA_STREAM_END {
            break;
        }
        if r != LZMA_OK {
            let fb = "xz_uncompress_belch";
            match r {
                LZMA_MEM_ERROR => ctx.kerr(F, 0, fb, &fmtb!("xz: ", strerror(ENOMEM), "\n")),
                LZMA_FORMAT_ERROR => ctx.kerr(F, 0, fb, b"xz: File format not recognized\n"),
                LZMA_OPTIONS_ERROR => ctx.kerr(F, 0, fb, b"xz: Unsupported compression options\n"),
                LZMA_DATA_ERROR => ctx.kerr(F, 0, fb, b"xz: File is corrupt\n"),
                LZMA_BUF_ERROR => ctx.kerr(F, 0, fb, b"xz: Unexpected end of input\n"),
                _ => ctx.kerr(F, 0, fb, b"xz: Internal error (bug)\n"),
            }
            return Err(EINVAL);
        }
    }
    f.mem = Some(Mem::Vec(total));
    Ok(())
}

#[cfg(not(feature = "kmod34"))]
fn load_zstd(ctx: &Ctx, f: &mut KFile) {
    use zstd_safe::{DCtx, InBuffer, OutBuffer};
    let mut d = DCtx::create();
    let mut next_block = d.init().unwrap_or(zstd_safe::DCtx::in_size());
    let out_min = DCtx::out_size();
    let mut inb: Vec<u8> = Vec::new();
    // Saída: o C aumenta o buffer de out_min em out_min (realloc). Aqui o tamanho final vem do
    // cabeçalho do zstd (quando existe) e é reservado de uma vez, sem zerar memória; o
    // resultado é o mesmo byte a byte, com menos cópias e menos pico de memória.
    let mut outv: Vec<u8> = Vec::new();
    let mut primeiro = true;
    loop {
        if inb.len() < next_block {
            inb = vec![0u8; next_block];
        }
        let n = match read_fd(f.fd, &mut inb[..next_block]) {
            Ok(n) => n,
            Err(e) => {
                ctx.kerr(F, 90, "zstd_read_block", &fmtb!("zstd: ", strerror(e), "\n"));
                return;
            }
        };
        if n == 0 {
            break;
        }
        if primeiro {
            primeiro = false;
            if let Ok(Some(sz)) = zstd_safe::get_frame_content_size(&inb[..n]) {
                if sz < (1 << 31) {
                    outv.reserve_exact(sz as usize + out_min);
                }
            }
        }
        let mut ipos = 0usize;
        loop {
            if outv.capacity() - outv.len() < out_min {
                outv.reserve_exact(out_min);
            }
            let (r, used) = {
                let mut ib = InBuffer::around(&inb[ipos..n]);
                let p0 = outv.len();
                let mut ob = OutBuffer::around_pos(&mut outv, p0);
                let r = d.decompress_stream(&mut ob, &mut ib);
                (r, ib.pos())
            };
            ipos += used;
            match r {
                Err(code) => {
                    ctx.kerr(F, 136, "zstd_decompress_block", &fmtb!("zstd: ", zstd_safe::get_error_name(code), "\n"));
                    return;
                }
                Ok(hint) => {
                    if hint > 0 {
                        next_block = hint;
                    }
                }
            }
            if !(ipos < n || outv.capacity() - outv.len() < out_min) {
                break;
            }
        }
    }
    f.mem = Some(Mem::Vec(outv));
}

#[cfg(not(feature = "kmod34"))]
#[inline(never)]
fn load_xz(ctx: &Ctx, f: &mut KFile) -> Result<(), i32> {
    use xz2::stream::{Action, Error as XE, Status, Stream, CONCATENATED};
    let fx = if cfg!(feature = "kmod34") { "kmod_file_load_xz" } else { "load_xz" };
    let mut s = match Stream::new_stream_decoder(u64::MAX, CONCATENATED) {
        Ok(s) => s,
        Err(XE::Mem) => {
            ctx.kerr(F, 292, fx, &fmtb!("xz: ", strerror(ENOMEM), "\n"));
            return Err(ENOMEM);
        }
        Err(_) => {
            ctx.kerr(F, 295, fx, b"xz: Internal error (bug)\n");
            return Err(EINVAL);
        }
    };
    const BUFSIZ: usize = 8192;
    let mut inb = [0u8; BUFSIZ];
    let mut outb = [0u8; BUFSIZ];
    let mut avail_in = 0usize;
    let mut in_pos = 0usize;
    let mut out_pos = 0usize;
    let mut action = Action::Run;
    let mut total: Vec<u8> = Vec::new();
    loop {
        if avail_in == 0 {
            match read_fd(f.fd, &mut inb) {
                Err(e) => return Err(e),
                Ok(n) => {
                    avail_in = n;
                    in_pos = 0;
                    if n == 0 {
                        action = Action::Finish;
                    }
                }
            }
        }
        let bi = s.total_in();
        let bo = s.total_out();
        let r = s.process(&inb[in_pos..in_pos + avail_in], &mut outb[out_pos..], action);
        let ui = (s.total_in() - bi) as usize;
        let uo = (s.total_out() - bo) as usize;
        in_pos += ui;
        avail_in -= ui;
        out_pos += uo;
        // lzma_ret: OK, STREAM_END, BUF_ERROR (MemNeeded no xz2) ou erro
        enum R {
            Ok,
            End,
            Err(&'static str),
        }
        let rr = match r {
            Ok(Status::Ok) | Ok(Status::GetCheck) => R::Ok,
            Ok(Status::StreamEnd) => R::End,
            Ok(Status::MemNeeded) => R::Err("xz: Unexpected end of input\n"),
            Err(XE::Mem) => R::Err(""),
            Err(XE::Format) => R::Err("xz: File format not recognized\n"),
            Err(XE::Options) => R::Err("xz: Unsupported compression options\n"),
            Err(XE::Data) => R::Err("xz: File is corrupt\n"),
            Err(_) => R::Err("xz: Internal error (bug)\n"),
        };
        if out_pos == BUFSIZ || !matches!(rr, R::Ok) {
            total.extend_from_slice(&outb[..out_pos]);
            out_pos = 0;
        }
        match rr {
            R::End => break,
            R::Ok => {}
            R::Err(m) => {
                let line = match m {
                    "" => 209,
                    "xz: File format not recognized\n" => 212,
                    "xz: Unsupported compression options\n" => 215,
                    "xz: File is corrupt\n" => 218,
                    "xz: Unexpected end of input\n" => 221,
                    _ => 224,
                };
                if m.is_empty() {
                    ctx.kerr(F, line, "xz_uncompress_belch", &fmtb!("xz: ", strerror(ENOMEM), "\n"));
                } else {
                    ctx.kerr(F, line, "xz_uncompress_belch", m.as_bytes());
                }
                return Err(EINVAL);
            }
        }
    }
    f.mem = Some(Mem::Vec(total));
    Ok(())
}

#[cfg(all(feature = "gzip", not(feature = "kmod34")))]
mod zlib_lig {
    #[link(name = "z")]
    extern "C" {
        pub fn gzdopen(fd: i32, mode: *const libc::c_char) -> *mut libc::c_void;
        pub fn gzread(f: *mut libc::c_void, buf: *mut libc::c_void, len: libc::c_uint) -> i32;
        pub fn gzerror(f: *mut libc::c_void, errnum: *mut i32) -> *const libc::c_char;
        pub fn gzclose(f: *mut libc::c_void) -> i32;
    }
}

/// load_zlib (31) / kmod_file_load_zlib (34): com a própria zlib, pras mensagens de erro saírem iguais.
#[cfg(feature = "gzip")]
fn load_gz(ctx: &Ctx, f: &mut KFile) -> Result<(), i32> {
    const READ_STEP: usize = 16 * 1024;
    const Z_ERRNO: i32 = -1;
    let fx = if cfg!(feature = "kmod34") { "kmod_file_load_zlib" } else { "load_zlib" };
    #[cfg(not(feature = "kmod34"))]
    let zlib = &crate::dl::Zlib { gzdopen: zlib_lig::gzdopen, gzread: zlib_lig::gzread, gzerror: zlib_lig::gzerror, gzclose: zlib_lig::gzclose };
    #[cfg(feature = "kmod34")]
    let zlib = match crate::dl::zlib() {
        Ok(z) => z,
        Err(e) => {
            ctx.kerr(F, 60, fx, &fmtb!("zlib: can't load and resolve symbols (", strerror(-e), ")"));
            return Err(EINVAL);
        }
    };
    unsafe { *libc::__errno_location() = 0 };
    let gzfd = unsafe { libc::fcntl(f.fd, libc::F_DUPFD_CLOEXEC, 3) };
    if gzfd < 0 {
        return Err(errno());
    }
    let gzf = unsafe { (zlib.gzdopen)(gzfd, b"rb\0".as_ptr() as *const libc::c_char) };
    if gzf.is_null() {
        let e = errno();
        unsafe { libc::close(gzfd) };
        return Err(e);
    }
    let mut v: Vec<u8> = Vec::new();
    loop {
        if v.len() == v.capacity() {
            v.reserve_exact(READ_STEP);
        }
        let livre = v.capacity() - v.len();
        let r = unsafe { (zlib.gzread)(gzf, v.as_mut_ptr().add(v.len()) as *mut libc::c_void, livre as libc::c_uint) };
        if r == 0 {
            break;
        }
        if r < 0 {
            let mut gzerr = 0i32;
            let msg = unsafe { std::ffi::CStr::from_ptr((zlib.gzerror)(gzf, &mut gzerr)) }.to_bytes().to_vec();
            let e = errno();
            ctx.kerr(F, 347, fx, &fmtb!("gzip: ", msg, "\n"));
            unsafe { (zlib.gzclose)(gzf) };
            return Err(if gzerr == Z_ERRNO { e } else { EINVAL });
        }
        unsafe { v.set_len(v.len() + r as usize) };
    }
    unsafe { (zlib.gzclose)(gzf) };
    f.mem = Some(Mem::Vec(v));
    Ok(())
}
