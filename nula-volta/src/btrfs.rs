//! O pedaço do btrfs que a volta usa, falando direto com o kernel.
//! Números das ioctls tirados de include/uapi/linux/btrfs.h.

use std::ffi::CString;
use std::fs::File;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

extern "C" {
    fn ioctl(fd: i32, req: u64, ...) -> i32;
    fn mount(src: *const i8, alvo: *const i8, tipo: *const i8, flags: u64, dados: *const u8) -> i32;
    fn umount2(alvo: *const i8, flags: i32) -> i32;
    fn statfs(caminho: *const i8, buf: *mut StatFs) -> i32;
}

#[repr(C)]
struct StatFs {
    f_type: i64,
    resto: [i64; 15],
}

const BTRFS_SUPER_MAGIC: i64 = 0x9123683E;
const SUBVOL_RDONLY: u64 = 1 << 1;

// _IOW(0x94, nr, 4096)
const IOC_SNAP_CREATE_V2: u64 = 0x5000_9417;
const IOC_SUBVOL_CREATE: u64 = 0x5000_940E;
const IOC_SNAP_DESTROY: u64 = 0x5000_940F;

#[repr(C)]
struct VolArgs {
    fd: i64,
    name: [u8; 4088],
}

#[repr(C)]
struct VolArgsV2 {
    fd: i64,
    transid: u64,
    flags: u64,
    unused: [u64; 4],
    name: [u8; 4040],
}

fn nome_em<const N: usize>(nome: &str) -> io::Result<[u8; N]> {
    let b = nome.as_bytes();
    if b.is_empty() || b.len() >= 255 || b.contains(&b'/') || b.contains(&0) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("nome inválido: {nome}")));
    }
    let mut a = [0u8; N];
    a[..b.len()].copy_from_slice(b);
    Ok(a)
}

fn checa(r: i32) -> io::Result<()> {
    if r < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

pub fn eh_btrfs(p: &Path) -> bool {
    let Ok(c) = CString::new(p.as_os_str().as_bytes()) else { return false };
    let mut s = StatFs { f_type: 0, resto: [0; 15] };
    unsafe { statfs(c.as_ptr(), &mut s) == 0 && s.f_type == BTRFS_SUPER_MAGIC }
}

/// Snapshot de `origem` (raiz de subvolume) em `destino_dir/nome`.
pub fn snapshot(origem: &Path, destino_dir: &Path, nome: &str, so_leitura: bool) -> io::Result<()> {
    let src = File::open(origem)?;
    let dst = File::open(destino_dir)?;
    let mut a = VolArgsV2 { fd: src.as_raw_fd() as i64, transid: 0, flags: if so_leitura { SUBVOL_RDONLY } else { 0 }, unused: [0; 4], name: nome_em(nome)? };
    checa(unsafe { ioctl(dst.as_raw_fd(), IOC_SNAP_CREATE_V2, &mut a as *mut VolArgsV2) })
}

pub fn criar_subvolume(dir: &Path, nome: &str) -> io::Result<()> {
    let d = File::open(dir)?;
    let mut a = VolArgs { fd: 0, name: nome_em(nome)? };
    checa(unsafe { ioctl(d.as_raw_fd(), IOC_SUBVOL_CREATE, &mut a as *mut VolArgs) })
}

pub fn apagar_subvolume(dir: &Path, nome: &str) -> io::Result<()> {
    let d = File::open(dir)?;
    let mut a = VolArgs { fd: 0, name: nome_em(nome)? };
    checa(unsafe { ioctl(d.as_raw_fd(), IOC_SNAP_DESTROY, &mut a as *mut VolArgs) })
}

/// Monta o topo do btrfs (subvolid=5), onde ficam @ e @volta lado a lado.
pub fn montar_topo(dispositivo: &str, alvo: &Path) -> io::Result<()> {
    std::fs::create_dir_all(alvo)?;
    let s = CString::new(dispositivo).unwrap();
    let a = CString::new(alvo.as_os_str().as_bytes()).unwrap();
    let t = CString::new("btrfs").unwrap();
    let d = b"subvolid=5\0";
    // MS_NOATIME | MS_NODEV | MS_NOSUID | MS_NOEXEC
    checa(unsafe { mount(s.as_ptr(), a.as_ptr(), t.as_ptr(), 1024 | 4 | 2 | 8, d.as_ptr()) })
}

pub fn desmontar(alvo: &Path) {
    if let Ok(a) = CString::new(alvo.as_os_str().as_bytes()) {
        unsafe {
            // MNT_DETACH: não trava se alguém ainda estiver olhando
            umount2(a.as_ptr(), 2);
        }
    }
    let _ = std::fs::remove_dir(alvo);
}
