//! Pedaços da lib/e2p do e2fsprogs (LGPL-2.0): fgetflags, fsetflags, fgetversion, fsetversion,
//! fgetproject, fsetproject e print_flags. Fazem as mesmas chamadas ao kernel, na mesma ordem,
//! e deixam o mesmo errno.

use crate::comum::{cstr, errno, set_errno, Out};

pub const EXT2_SECRM_FL: u64 = 0x00000001;
pub const EXT2_UNRM_FL: u64 = 0x00000002;
pub const EXT2_COMPR_FL: u64 = 0x00000004;
pub const EXT2_SYNC_FL: u64 = 0x00000008;
pub const EXT2_IMMUTABLE_FL: u64 = 0x00000010;
pub const EXT2_APPEND_FL: u64 = 0x00000020;
pub const EXT2_NODUMP_FL: u64 = 0x00000040;
pub const EXT2_NOATIME_FL: u64 = 0x00000080;
pub const EXT2_NOCOMPR_FL: u64 = 0x00000400;
pub const EXT4_ENCRYPT_FL: u64 = 0x00000800;
pub const EXT2_INDEX_FL: u64 = 0x00001000;
pub const EXT3_JOURNAL_DATA_FL: u64 = 0x00004000;
pub const EXT2_NOTAIL_FL: u64 = 0x00008000;
pub const EXT2_DIRSYNC_FL: u64 = 0x00010000;
pub const EXT2_TOPDIR_FL: u64 = 0x00020000;
pub const EXT4_EXTENTS_FL: u64 = 0x00080000;
pub const EXT4_VERITY_FL: u64 = 0x00100000;
pub const FS_NOCOW_FL: u64 = 0x00800000;
pub const FS_DAX_FL: u64 = 0x02000000;
pub const EXT4_INLINE_DATA_FL: u64 = 0x10000000;
pub const EXT4_PROJINHERIT_FL: u64 = 0x20000000;
pub const EXT4_CASEFOLD_FL: u64 = 0x40000000;

const EXT2_IOC_GETFLAGS: libc::c_ulong = 0x80086601;
const EXT2_IOC_SETFLAGS: libc::c_ulong = 0x40086602;
const EXT2_IOC_GETVERSION: libc::c_ulong = 0x80087601;
const EXT2_IOC_SETVERSION: libc::c_ulong = 0x40087602;
const FS_IOC_FSGETXATTR: libc::c_ulong = 0x801c581f;
const FS_IOC_FSSETXATTR: libc::c_ulong = 0x401c5820;

/// fgetflags/fsetflags abrem com O_NOFOLLOW; os outros seguem o link.
const OPEN_FLAGS_NF: i32 = libc::O_RDONLY | libc::O_NONBLOCK | libc::O_LARGEFILE | libc::O_NOFOLLOW;
const OPEN_FLAGS: i32 = libc::O_RDONLY | libc::O_NONBLOCK | libc::O_LARGEFILE;

#[repr(C)]
#[derive(Default)]
struct FsXattr {
    fsx_xflags: u32,
    fsx_extsize: u32,
    fsx_nextents: u32,
    fsx_projid: u32,
    fsx_cowextsize: u32,
    fsx_pad: [u8; 8],
}

fn reg_ou_dir(m: u32) -> bool {
    let t = m & libc::S_IFMT;
    t == libc::S_IFREG || t == libc::S_IFDIR
}

/// Abre como o fgetflags/fsetflags: stat antes (tipo esquisito = EOPNOTSUPP), open sem seguir
/// link (ELOOP/ENXIO viram EOPNOTSUPP) e fstat depois. Devolve o fd ou -1 com errno.
fn abre_flags(name: &[u8]) -> i32 {
    let c = cstr(name);
    let mut st: libc::stat64 = unsafe { std::mem::zeroed() };
    if unsafe { libc::stat64(c.as_ptr(), &mut st) } == 0 && !reg_ou_dir(st.st_mode) {
        set_errno(libc::EOPNOTSUPP);
        return -1;
    }
    let fd = unsafe { libc::open(c.as_ptr(), OPEN_FLAGS_NF) };
    if fd == -1 {
        let e = errno();
        if e == libc::ELOOP || e == libc::ENXIO {
            set_errno(libc::EOPNOTSUPP);
        }
        return -1;
    }
    if unsafe { libc::fstat64(fd, &mut st) } == 0 && !reg_ou_dir(st.st_mode) {
        unsafe { libc::close(fd) };
        set_errno(libc::EOPNOTSUPP);
        return -1;
    }
    fd
}

pub fn fgetflags(name: &[u8]) -> Result<u64, i32> {
    let fd = abre_flags(name);
    if fd == -1 {
        return Err(errno());
    }
    let mut f: libc::c_int = 0;
    let r = unsafe { libc::ioctl(fd, EXT2_IOC_GETFLAGS, &mut f) };
    let mut e = 0;
    if r == -1 {
        e = errno();
        if e == libc::ENOTTY {
            e = libc::EOPNOTSUPP;
        }
    }
    unsafe { libc::close(fd) };
    if r == -1 {
        set_errno(e);
        return Err(e);
    }
    // o C guarda o int num unsigned long: o bit 31 se estende
    Ok(f as libc::c_long as u64)
}

pub fn fsetflags(name: &[u8], flags: u64) -> Result<(), i32> {
    let fd = abre_flags(name);
    if fd == -1 {
        return Err(errno());
    }
    let mut f: libc::c_int = flags as libc::c_int;
    let r = unsafe { libc::ioctl(fd, EXT2_IOC_SETFLAGS, &mut f) };
    let mut e = 0;
    if r == -1 {
        e = errno();
        if e == libc::ENOTTY {
            e = libc::EOPNOTSUPP;
        }
    }
    unsafe { libc::close(fd) };
    if r == -1 {
        set_errno(e);
        return Err(e);
    }
    Ok(())
}

fn abre(name: &[u8]) -> i32 {
    let c = cstr(name);
    unsafe { libc::open(c.as_ptr(), OPEN_FLAGS) }
}

pub fn fgetversion(name: &[u8]) -> Result<u32, i32> {
    let fd = abre(name);
    if fd == -1 {
        return Err(errno());
    }
    let mut ver: libc::c_uint = u32::MAX;
    let r = unsafe { libc::ioctl(fd, EXT2_IOC_GETVERSION, &mut ver) };
    let e = if r == -1 { errno() } else { 0 };
    unsafe { libc::close(fd) };
    if r == -1 {
        set_errno(e);
        return Err(e);
    }
    Ok(ver)
}

pub fn fsetversion(name: &[u8], version: u64) -> Result<(), i32> {
    let fd = abre(name);
    if fd == -1 {
        return Err(errno());
    }
    let mut ver: libc::c_int = version as libc::c_int;
    let r = unsafe { libc::ioctl(fd, EXT2_IOC_SETVERSION, &mut ver) };
    let e = if r == -1 { errno() } else { 0 };
    unsafe { libc::close(fd) };
    if r == -1 {
        set_errno(e);
        return Err(e);
    }
    Ok(())
}

pub fn fgetproject(name: &[u8]) -> Result<u32, i32> {
    let fd = abre(name);
    if fd == -1 {
        return Err(errno());
    }
    let mut fsx = FsXattr::default();
    let r = unsafe { libc::ioctl(fd, FS_IOC_FSGETXATTR, &mut fsx) };
    let e = if r == -1 { errno() } else { 0 };
    unsafe { libc::close(fd) };
    if r == -1 {
        set_errno(e);
        return Err(e);
    }
    Ok(fsx.fsx_projid)
}

pub fn fsetproject(name: &[u8], project: u64) -> Result<(), i32> {
    let fd = abre(name);
    if fd == -1 {
        return Err(errno());
    }
    let mut fsx = FsXattr::default();
    let mut r = unsafe { libc::ioctl(fd, FS_IOC_FSGETXATTR, &mut fsx) };
    let mut e = 0;
    if r == -1 {
        e = errno();
    } else {
        fsx.fsx_projid = project as u32;
        r = unsafe { libc::ioctl(fd, FS_IOC_FSSETXATTR, &mut fsx) };
        if r == -1 {
            e = errno();
        }
    }
    unsafe { libc::close(fd) };
    if r == -1 {
        set_errno(e);
        return Err(e);
    }
    Ok(())
}

/// Tabela do lib/e2p/pf.c, na mesma ordem.
const FLAGS: [(u64, u8, &[u8]); 22] = [
    (EXT2_SECRM_FL, b's', b"Secure_Deletion"),
    (EXT2_UNRM_FL, b'u', b"Undelete"),
    (EXT2_SYNC_FL, b'S', b"Synchronous_Updates"),
    (EXT2_DIRSYNC_FL, b'D', b"Synchronous_Directory_Updates"),
    (EXT2_IMMUTABLE_FL, b'i', b"Immutable"),
    (EXT2_APPEND_FL, b'a', b"Append_Only"),
    (EXT2_NODUMP_FL, b'd', b"No_Dump"),
    (EXT2_NOATIME_FL, b'A', b"No_Atime"),
    (EXT2_COMPR_FL, b'c', b"Compression_Requested"),
    (EXT4_ENCRYPT_FL, b'E', b"Encrypted"),
    (EXT3_JOURNAL_DATA_FL, b'j', b"Journaled_Data"),
    (EXT2_INDEX_FL, b'I', b"Indexed_directory"),
    (EXT2_NOTAIL_FL, b't', b"No_Tailmerging"),
    (EXT2_TOPDIR_FL, b'T', b"Top_of_Directory_Hierarchies"),
    (EXT4_EXTENTS_FL, b'e', b"Extents"),
    (FS_NOCOW_FL, b'C', b"No_COW"),
    (FS_DAX_FL, b'x', b"DAX"),
    (EXT4_CASEFOLD_FL, b'F', b"Casefold"),
    (EXT4_INLINE_DATA_FL, b'N', b"Inline_Data"),
    (EXT4_PROJINHERIT_FL, b'P', b"Project_Hierarchy"),
    (EXT4_VERITY_FL, b'V', b"Verity"),
    (EXT2_NOCOMPR_FL, b'm', b"Dont_Compress"),
];

/// print_flags(f, flags, options): curto = uma letra ou '-' por flag; longo = nomes com ", ".
pub fn print_flags(out: &mut Out, flags: u64, longo: bool) {
    let mut v: Vec<u8> = Vec::with_capacity(64);
    let mut first = true;
    for &(fl, c, nome) in FLAGS.iter() {
        if flags & fl != 0 {
            if longo {
                if first {
                    first = false;
                } else {
                    v.extend_from_slice(b", ");
                }
                v.extend_from_slice(nome);
            } else {
                v.push(c);
            }
        } else if !longo {
            v.push(b'-');
        }
    }
    if longo && first {
        v.extend_from_slice(b"---");
    }
    out.put(&v);
}
