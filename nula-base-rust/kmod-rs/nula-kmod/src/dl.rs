//! Bibliotecas de compressão abertas só quando um módulo comprimido aparece (dlopen), como o
//! kmod 34 faz com a opção "dlopen" do meson. O lsmod e o modprobe quase nunca descompactam
//! nada; assim eles não pagam o custo de carregar libzstd, liblzma e libz em toda execução.
//! Mensagens e códigos de erro iguais aos de shared/util.c (dlsym_many).

use std::ffi::c_void;
use std::sync::OnceLock;

/// Abre `lib` e procura os símbolos; Err(errno negativo) como o C: -ENOENT se a biblioteca não
/// abre, -ENXIO se falta um símbolo.
fn abre<const N: usize>(lib: &[u8], nomes: [&[u8]; N]) -> Result<[usize; N], i32> {
    let h = unsafe { libc::dlopen(lib.as_ptr() as *const libc::c_char, libc::RTLD_LAZY) };
    if h.is_null() {
        return Err(-libc::ENOENT);
    }
    let mut r = [0usize; N];
    for (i, n) in nomes.iter().enumerate() {
        let p = unsafe { libc::dlsym(h, n.as_ptr() as *const libc::c_char) };
        if p.is_null() {
            return Err(-libc::ENXIO);
        }
        r[i] = p as usize;
    }
    Ok(r)
}

// ------------------------------------------------------------------ zstd

pub struct Zstd {
    pub get_frame_content_size: unsafe extern "C" fn(*const c_void, usize) -> u64,
    pub decompress: unsafe extern "C" fn(*mut c_void, usize, *const c_void, usize) -> usize,
    pub is_error: unsafe extern "C" fn(usize) -> u32,
    pub get_error_name: unsafe extern "C" fn(usize) -> *const libc::c_char,
}

pub const ZSTD_CONTENTSIZE_UNKNOWN: u64 = u64::MAX;
pub const ZSTD_CONTENTSIZE_ERROR: u64 = u64::MAX - 1;

pub fn zstd() -> Result<&'static Zstd, i32> {
    static L: OnceLock<Result<Zstd, i32>> = OnceLock::new();
    L.get_or_init(|| {
        let s = abre(b"libzstd.so.1\0", [b"ZSTD_getFrameContentSize\0", b"ZSTD_decompress\0", b"ZSTD_isError\0", b"ZSTD_getErrorName\0"])?;
        Ok(unsafe {
            Zstd {
                get_frame_content_size: std::mem::transmute::<usize, _>(s[0]),
                decompress: std::mem::transmute::<usize, _>(s[1]),
                is_error: std::mem::transmute::<usize, _>(s[2]),
                get_error_name: std::mem::transmute::<usize, _>(s[3]),
            }
        })
    })
    .as_ref()
    .map_err(|&e| e)
}

// ------------------------------------------------------------------ xz (liblzma)

/// lzma_stream da liblzma 5 (o resto da estrutura são campos reservados, zerados como no
/// LZMA_STREAM_INIT).
#[repr(C)]
pub struct LzmaStream {
    pub next_in: *const u8,
    pub avail_in: usize,
    pub total_in: u64,
    pub next_out: *mut u8,
    pub avail_out: usize,
    pub total_out: u64,
    allocator: *const c_void,
    internal: *mut c_void,
    reserved_ptr: [*mut c_void; 4],
    reserved_int: [u64; 2],
    reserved_sz: [usize; 2],
    reserved_enum: [u32; 2],
}

impl LzmaStream {
    pub fn novo() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

pub const LZMA_OK: u32 = 0;
pub const LZMA_STREAM_END: u32 = 1;
pub const LZMA_MEM_ERROR: u32 = 5;
pub const LZMA_FORMAT_ERROR: u32 = 7;
pub const LZMA_OPTIONS_ERROR: u32 = 8;
pub const LZMA_DATA_ERROR: u32 = 9;
pub const LZMA_BUF_ERROR: u32 = 10;
pub const LZMA_RUN: u32 = 0;
pub const LZMA_FINISH: u32 = 3;
pub const LZMA_CONCATENATED: u32 = 0x08;

pub struct Lzma {
    pub stream_decoder: unsafe extern "C" fn(*mut LzmaStream, u64, u32) -> u32,
    pub code: unsafe extern "C" fn(*mut LzmaStream, u32) -> u32,
    pub end: unsafe extern "C" fn(*mut LzmaStream),
}

pub fn lzma() -> Result<&'static Lzma, i32> {
    static L: OnceLock<Result<Lzma, i32>> = OnceLock::new();
    L.get_or_init(|| {
        let s = abre(b"liblzma.so.5\0", [b"lzma_stream_decoder\0", b"lzma_code\0", b"lzma_end\0"])?;
        Ok(unsafe {
            Lzma {
                stream_decoder: std::mem::transmute::<usize, _>(s[0]),
                code: std::mem::transmute::<usize, _>(s[1]),
                end: std::mem::transmute::<usize, _>(s[2]),
            }
        })
    })
    .as_ref()
    .map_err(|&e| e)
}

// ------------------------------------------------------------------ zlib

pub struct Zlib {
    pub gzdopen: unsafe extern "C" fn(i32, *const libc::c_char) -> *mut c_void,
    pub gzread: unsafe extern "C" fn(*mut c_void, *mut c_void, libc::c_uint) -> i32,
    pub gzerror: unsafe extern "C" fn(*mut c_void, *mut i32) -> *const libc::c_char,
    pub gzclose: unsafe extern "C" fn(*mut c_void) -> i32,
}

pub fn zlib() -> Result<&'static Zlib, i32> {
    static L: OnceLock<Result<Zlib, i32>> = OnceLock::new();
    L.get_or_init(|| {
        let s = abre(b"libz.so.1\0", [b"gzdopen\0", b"gzread\0", b"gzerror\0", b"gzclose\0"])?;
        Ok(unsafe {
            Zlib {
                gzdopen: std::mem::transmute::<usize, _>(s[0]),
                gzread: std::mem::transmute::<usize, _>(s[1]),
                gzerror: std::mem::transmute::<usize, _>(s[2]),
                gzclose: std::mem::transmute::<usize, _>(s[3]),
            }
        })
    })
    .as_ref()
    .map_err(|&e| e)
}
