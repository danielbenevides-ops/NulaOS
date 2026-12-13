//! e2label (o tune2fs chamado como e2label, misc/tune2fs.c do e2fsprogs 1.47.2, GPL), SÓ a
//! leitura: `e2label ARQUIVO` de uma imagem em arquivo comum que não está montada. Faz as
//! mesmas checagens do ext2fs_open2 com EXT2_FLAG_SUPER_ONLY (lib/ext2fs/openfs.c, LGPL) e
//! imprime o nome do volume. Tudo o que não for esse caminho feliz vai pro C, sem mudar nada:
//! trocar o nome (2 argumentos), dispositivo de bloco, LABEL=/UUID=, "?" no nome, imagem
//! montada ou em swap, superbloco com qualquer problema (o C é quem dá a mensagem de erro).

use crate::comum::{cstr, repassa_c, Out};

const LOOP_GET_STATUS64: libc::c_ulong = 0x4C05;

fn le16(b: &[u8], o: usize) -> u32 {
    u16::from_le_bytes([b[o], b[o + 1]]) as u32
}
fn le32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

/// crc32c como o ext2fs_crc32c_le (sem inverter no fim).
fn crc32c_le(mut crc: u32, data: &[u8]) -> u32 {
    for &x in data {
        crc ^= x as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0x82F6_3B78 } else { crc >> 1 };
        }
    }
    crc
}

fn eh_dispositivo(m: u32) -> bool {
    let t = m & libc::S_IFMT;
    t == libc::S_IFBLK || t == libc::S_IFCHR
}

/// O getmntent decodifica \040 \011 \012 \134; aqui, qualquer barra invertida = "pode ser".
/// Devolve true se a imagem PODE estar montada (aí quem responde é o C).
fn talvez_montado(name: &[u8], dev: u64, ino: u64) -> bool {
    let Ok(m) = std::fs::read("/proc/mounts") else { return true };
    for linha in m.split(|&c| c == b'\n') {
        let mut campos = linha.split(|&c| c == b' ' || c == b'\t').filter(|s| !s.is_empty());
        let Some(fsname) = campos.next() else { continue };
        if fsname.first() != Some(&b'/') {
            continue;
        }
        if fsname.contains(&b'\\') || fsname == name {
            return true;
        }
        let c = cstr(fsname);
        let mut st: libc::stat64 = unsafe { std::mem::zeroed() };
        if unsafe { libc::stat64(c.as_ptr(), &mut st) } != 0 {
            continue;
        }
        if eh_dispositivo(st.st_mode) {
            if libc::major(st.st_rdev) == 7 {
                let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY) };
                if fd < 0 {
                    return true;
                }
                let mut info = [0u64; 29]; // struct loop_info64 (232 bytes)
                let r = unsafe { libc::ioctl(fd, LOOP_GET_STATUS64, info.as_mut_ptr()) };
                unsafe { libc::close(fd) };
                if r < 0 || (info[0] == dev && info[1] == ino) {
                    return true;
                }
            }
        } else if st.st_dev == dev && st.st_ino == ino {
            return true;
        }
    }
    // swap: o C compara o nome com a 1ª coluna do /proc/swaps
    if let Ok(s) = std::fs::read("/proc/swaps") {
        for linha in s.split(|&c| c == b'\n') {
            let nome = linha.split(|&c| c == b' ' || c == b'\t').next().unwrap_or(b"");
            if nome == name {
                return true;
            }
        }
    }
    false
}

/// As checagens do ext2fs_open2 (SUPER_ONLY, JOURNAL_DEV_OK, 64BITS, sem RW) e a do tune2fs
/// (journal device). Devolve o nome do volume se o C também imprimiria só ele.
fn rotulo(sb: &[u8]) -> Option<Vec<u8>> {
    let ro = le32(sb, 100);
    let incompat = le32(sb, 96);
    if ro & 0x400 != 0 {
        // metadata_csum: tipo crc32c e checksum certo
        if sb[373] != 1 || crc32c_le(!0, &sb[..1020]) != le32(sb, 1020) {
            return None;
        }
    }
    if le16(sb, 56) != 0xEF53 || le32(sb, 76) > 1 {
        return None;
    }
    const SUPP: u32 = 0x2 | 0x8 | 0x10 | 0x4 | 0x40 | 0x200 | 0x400 | 0x100 | 0x80 | 0x8000 | 0x10000 | 0x20000 | 0x2000 | 0x4000;
    if incompat & !SUPP != 0 {
        return None;
    }
    let log_bs = le32(sb, 24);
    let log_cs = le32(sb, 28);
    if log_bs > 6 || log_cs > 19 || log_bs > log_cs || sb[372] > 31 {
        return None;
    }
    let bigalloc = ro & 0x200 != 0;
    if !bigalloc && log_bs != log_cs {
        return None;
    }
    let bs: u32 = 1024 << log_bs;
    let rev = le32(sb, 76);
    let inode_size: u32 = if rev == 0 { 128 } else { le16(sb, 88) };
    if inode_size < 128 || inode_size > bs || inode_size & (inode_size - 1) != 0 {
        return None;
    }
    let is64 = incompat & 0x80 != 0;
    let desc_size: u32 = if is64 { le16(sb, 254) } else { 32 };
    if is64 && (desc_size == 0 || desc_size > 1024 || desc_size < 64 || desc_size & (desc_size - 1) != 0) {
        return None;
    }
    let ratio = log_cs - log_bs;
    let bpg = le32(sb, 32);
    let cpg = le32(sb, 36);
    if bpg != cpg.wrapping_shl(ratio) {
        return None;
    }
    let ipg = le32(sb, 40);
    let ibpg = ipg.wrapping_mul(inode_size).wrapping_add(bs - 1) / bs;
    if incompat & 0x8 != 0 {
        // journal device: o tune2fs diz "Cannot modify a journal device."
        return None;
    }
    if ipg == 0 {
        return None;
    }
    let cluster_size: u32 = 1024u32.wrapping_shl(log_cs);
    let max_bpg = (65536u32 - 8).wrapping_mul(cluster_size / bs);
    let max_ipg = 65536u32.wrapping_sub(bs / inode_size);
    let dpb = bs / desc_size;
    let blocks: u64 = le32(sb, 4) as u64 | if is64 { (le32(sb, 336) as u64) << 32 } else { 0 };
    let first = le32(sb, 20) as u64;
    if bpg < 8 || bpg > max_bpg || ibpg > max_ipg || dpb == 0 || first >= blocks {
        return None;
    }
    let a = blocks - first;
    let groups: u64 = if a == 0 { 0 } else { (a - 1) / bpg as u64 + 1 };
    if groups >> 32 != 0 {
        return None;
    }
    if groups.wrapping_mul(ipg as u64) != le32(sb, 0) as u64 {
        return None;
    }
    let g32 = groups as u32;
    let desc_blocks = if g32 == 0 { 0 } else { (g32 - 1) / dpb + 1 };
    if incompat & 0x10 != 0 && le32(sb, 260) > desc_blocks {
        return None;
    }
    let nome = &sb[120..136];
    let fim = nome.iter().position(|&c| c == 0).unwrap_or(16);
    Some(nome[..fim].to_vec())
}

pub fn main(args: Vec<Vec<u8>>) -> i32 {
    let c_faz = || -> ! { repassa_c("e2label", &args) };
    if args.len() != 2 {
        c_faz();
    }
    let name = &args[1];
    if name.contains(&b'?') || name.contains(&b'=') || name.is_empty() {
        c_faz();
    }
    for v in ["EXT2FS_PRETEND_RO_MOUNT", "EXT2FS_PRETEND_RW_MOUNT", "EXT2FS_NO_MTAB_OK", "SOURCE_DATE_EPOCH", "E2FSPROGS_FAKE_TIME", "TEST_IO_FLAGS", "TEST_IO_DEBUG", "UNIX_IO_FORCE_BOUNCE", "UNIX_IO_NOZEROOUT"] {
        if std::env::var_os(v).is_some() {
            c_faz();
        }
    }
    let c = cstr(name);
    let mut st: libc::stat64 = unsafe { std::mem::zeroed() };
    if unsafe { libc::stat64(c.as_ptr(), &mut st) } != 0 || (st.st_mode & libc::S_IFMT) != libc::S_IFREG {
        c_faz();
    }
    if talvez_montado(name, st.st_dev, st.st_ino) {
        c_faz();
    }
    let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY) };
    if fd < 0 {
        c_faz();
    }
    let mut sb = [0u8; 1024];
    let r = unsafe { libc::pread64(fd, sb.as_mut_ptr() as *mut libc::c_void, 1024, 1024) };
    unsafe { libc::close(fd) };
    if r != 1024 {
        c_faz();
    }
    let Some(rot) = rotulo(&sb) else { c_faz() };
    let mut out = Out::new();
    out.put(&rot);
    out.byte(b'\n');
    out.flush();
    0
}
