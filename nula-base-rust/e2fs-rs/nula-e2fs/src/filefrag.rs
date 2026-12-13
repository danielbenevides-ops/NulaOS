//! filefrag (misc/filefrag.c do e2fsprogs 1.47.2, GPL): mostra os extents (pedaços) de um
//! arquivo, por FIEMAP ou, se não der, por FIBMAP. Mesmas chamadas ao kernel, mesmas contas
//! (com os mesmos estouros de inteiro do C) e mesma saída. -V vai pro C.

use crate::comum::{cstr, eprint_bytes, errno, hex, num, pad, perror, strerror, strtoul0, Out};
use crate::gnu_getopt::Getopt;

const FIEMAP_FLAG_SYNC: u32 = 0x1;
const FIEMAP_FLAG_XATTR: u32 = 0x2;
const FIEMAP_FLAG_CACHE: u32 = 0x4;
const FIEMAP_EXTENT_LAST: u32 = 0x1;
const FIEMAP_EXTENT_UNKNOWN: u32 = 0x2;
const FIEMAP_EXTENT_DATA_INLINE: u32 = 0x200;
const FIEMAP_EXTENT_MERGED: u32 = 0x1000;
const EXT4_FIEMAP_EXTENT_HOLE: u32 = 0x08000000;
const EXT4_EXTENTS_FL: u32 = 0x00080000;

const FS_IOC_FIEMAP: libc::c_ulong = 0xc020660b;
const EXT4_IOC_GET_ES_CACHE: libc::c_ulong = 0xc020662a;
const EXT4_IOC_GETSTATE: libc::c_ulong = 0x40046629;
const EXT3_IOC_GETFLAGS: libc::c_ulong = 0x80086601;
const FIBMAP: libc::c_ulong = 1;
const FIGETBSZ: libc::c_ulong = 2;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Extent {
    logical: u64,
    physical: u64,
    length: u64,
    reserved64: [u64; 2],
    flags: u32,
    reserved: [u32; 3],
}

#[repr(C)]
struct Fiemap {
    start: u64,
    length: u64,
    flags: u32,
    mapped_extents: u32,
    extent_count: u32,
    reserved: u32,
}

/// mesmo tamanho do buffer do C (__u64 buf[2048])
const BUF_U64: usize = 2048;
const COUNT: u32 = ((BUF_U64 * 8 - 32) / 56) as u32;

fn ulong_log2(mut arg: u64) -> i32 {
    let mut l = 0;
    arg >>= 1;
    while arg != 0 {
        l += 1;
        arg >>= 1;
    }
    l
}

fn ulong_log10(mut arg: u64) -> i32 {
    let mut l = 0;
    arg /= 10;
    while arg != 0 {
        l += 1;
        arg /= 10;
    }
    l
}

fn div_ceil(a: u32, b: u32) -> u32 {
    if a == 0 {
        return 0;
    }
    ((a - 1) / b) + 1
}

/// "%d" pra int
fn int(n: i64) -> Vec<u8> {
    if n < 0 {
        let mut v = b"-".to_vec();
        v.extend_from_slice(&num(n.unsigned_abs()));
        v
    } else {
        num(n as u64)
    }
}

struct Ff {
    verbose: i32,
    blocksize: u32,
    sync_file: bool,
    precache_file: bool,
    xattr_map: bool,
    force_bmap: bool,
    force_extent: bool,
    use_extent_cache: bool,
    logical_width: i32,
    physical_width: i32,
    hexa: bool,
    // os "static" do frag_report
    fsinfo: libc::statfs64,
    blksize: u32,
    last_device: u64,
    incompat_printed: bool,
    out: Out,
}

impl Ff {
    fn n(&self, v: u64) -> Vec<u8> {
        if self.hexa {
            hex(v)
        } else {
            num(v)
        }
    }

    fn print_extent_header(&mut self) {
        let mut v = b" ext: ".to_vec();
        v.extend_from_slice(&pad(b"logical_offset:", (self.logical_width * 2 + 3) as i64, false));
        v.push(b' ');
        v.extend_from_slice(&pad(b"physical_offset:", (self.physical_width * 2 + 3) as i64, false));
        v.extend_from_slice(b" length: ");
        v.extend_from_slice(&pad(b"expected:", (self.physical_width + 1) as i64, false));
        v.extend_from_slice(b" flags:\n");
        self.out.put(&v);
    }

    fn print_extent_info(&mut self, e: &Extent, cur_ex: i32, expected: u64, mut blk_shift: i32, st_size: i64) {
        if e.flags & FIEMAP_EXTENT_DATA_INLINE != 0 {
            blk_shift = 0;
        }
        let sh = blk_shift as u32;
        let mut ext_len = e.length >> sh;
        let ext_blks = e.length.wrapping_sub(1) >> sh;
        let logical_blk = e.logical >> sh;
        let physical_blk = if e.flags & FIEMAP_EXTENT_UNKNOWN != 0 { 0 } else { e.physical >> sh };
        let mut flags: Vec<u8> = Vec::with_capacity(64);
        if expected != 0 && e.flags & FIEMAP_EXTENT_UNKNOWN == 0 && e.flags & EXT4_FIEMAP_EXTENT_HOLE == 0 {
            flags.extend_from_slice(&pad(&self.n(expected >> sh), self.physical_width as i64, false));
            flags.extend_from_slice(b": ");
        } else {
            let k = (self.physical_width.max(0) as usize).min(19);
            flags.resize(k + 2, b' ');
        }
        print_flags(e.flags, &mut flags, true);
        if e.logical.wrapping_add(e.length) >= st_size as u64 {
            flags.extend_from_slice(if flags.is_empty() { b"eof" } else { b",eof" });
        }
        let ext_blks_phys = if e.flags & (FIEMAP_EXTENT_UNKNOWN | EXT4_FIEMAP_EXTENT_HOLE) != 0 {
            ext_len = 0;
            0
        } else {
            ext_blks
        };
        let lw = self.logical_width as i64;
        let pw = self.physical_width as i64;
        let mut v = pad(&int(cur_ex as i64), 4, false);
        v.extend_from_slice(b": ");
        v.extend_from_slice(&pad(&self.n(logical_blk), lw, false));
        v.extend_from_slice(b"..");
        v.extend_from_slice(&pad(&self.n(logical_blk.wrapping_add(ext_blks)), lw, false));
        v.extend_from_slice(b": ");
        v.extend_from_slice(&pad(&self.n(physical_blk), pw, false));
        v.extend_from_slice(b"..");
        v.extend_from_slice(&pad(&self.n(physical_blk.wrapping_add(ext_blks_phys)), pw, false));
        v.extend_from_slice(b": ");
        v.extend_from_slice(&pad(&self.n(ext_len), 6, false));
        v.extend_from_slice(b": ");
        v.extend_from_slice(&flags);
        v.push(b'\n');
        self.out.put(&v);
    }

    fn fiemap(&mut self, fd: i32, blk_shift: i32, num_extents: &mut i32, st_size: i64) -> i32 {
        let mut buf = vec![0u64; BUF_U64];
        let fm = buf.as_mut_ptr() as *mut Fiemap;
        let ext = unsafe { (buf.as_mut_ptr() as *mut u8).add(32) as *mut Extent };
        let mut fm_last = Extent::default();
        let mut flags = 0u32;
        if self.sync_file {
            flags |= FIEMAP_FLAG_SYNC;
        }
        if self.precache_file {
            flags |= FIEMAP_FLAG_CACHE;
        }
        if self.xattr_map {
            flags |= FIEMAP_FLAG_XATTR;
        }
        let cmd = if self.use_extent_cache { EXT4_IOC_GET_ES_CACHE } else { FS_IOC_FIEMAP };
        let mut header = false;
        let mut tot: i32 = 0;
        let mut n: i32 = 0;
        let mut last = false;
        loop {
            unsafe {
                (*fm).length = !0u64;
                (*fm).flags = flags;
                (*fm).extent_count = COUNT;
            }
            let r = unsafe { libc::ioctl(fd, cmd, fm) };
            if r < 0 {
                let rc = -errno();
                if rc == -libc::EBADR && !self.incompat_printed {
                    let mut m = b"FIEMAP failed with unknown flags ".to_vec();
                    m.extend_from_slice(&hex(unsafe { (*fm).flags } as u64));
                    m.push(b'\n');
                    eprint_bytes(&m);
                    self.incompat_printed = true;
                }
                return rc;
            }
            let mapped = unsafe { (*fm).mapped_extents };
            if mapped == 0 {
                break;
            }
            if self.verbose != 0 && !header {
                self.print_extent_header();
                header = true;
            }
            let mut i = 0usize;
            while (i as u32) < mapped {
                let e = unsafe { *ext.add(i) };
                let expected_dense = fm_last.physical.wrapping_add(fm_last.length);
                let mut expected = fm_last.physical.wrapping_add(e.logical).wrapping_sub(fm_last.logical);
                if e.logical != 0 && e.physical != expected && e.physical != expected_dense {
                    tot += 1;
                } else {
                    expected = 0;
                    if tot == 0 {
                        tot = 1;
                    }
                }
                if self.verbose != 0 {
                    self.print_extent_info(&e, n, expected, blk_shift, st_size);
                }
                if e.flags & FIEMAP_EXTENT_LAST != 0 {
                    last = true;
                }
                fm_last = e;
                n += 1;
                i += 1;
            }
            let e = unsafe { *ext.add(i - 1) };
            unsafe { (*fm).start = e.logical.wrapping_add(e.length) };
            if last {
                break;
            }
        }
        *num_extents = tot;
        0
    }

    #[allow(clippy::too_many_arguments)]
    fn fibmap(&mut self, fd: i32, blk_shift: i32, num_extents: &mut i32, st_blksize: i64, st_size: i64, numblocks: u64, is_ext2: bool) -> i32 {
        let mut fm_ext = Extent::default();
        let mut fm_last = Extent::default();
        let mut expected: u64 = 0;
        let bpib: i64 = st_blksize / 4;
        let ubpib = bpib as u64;
        if self.force_extent {
            fm_ext.flags = FIEMAP_EXTENT_MERGED;
        }
        if self.sync_file && unsafe { libc::fsync(fd) } != 0 {
            return -errno();
        }
        *num_extents = 0;
        let mut last_block: u64 = 0;
        let mut logical: u64 = 0;
        let ubs = st_blksize as u64;
        let mut i: u64 = 0;
        while i < numblocks {
            if is_ext2 && last_block != 0 {
                if ubpib != 0 && i.wrapping_sub(12) % ubpib == 0 {
                    last_block += 1;
                }
                let b2 = ubpib.wrapping_mul(ubpib);
                if b2 != 0 && i.wrapping_sub(12).wrapping_sub(ubpib) % b2 == 0 {
                    last_block += 1;
                }
                let b3 = b2.wrapping_mul(ubpib);
                if b3 != 0 && i.wrapping_sub(12).wrapping_sub(ubpib).wrapping_sub(b2) % b3 == 0 {
                    last_block += 1;
                }
            }
            let mut b: libc::c_uint = i as libc::c_uint;
            if unsafe { libc::ioctl(fd, FIBMAP, &mut b) } < 0 {
                return -errno();
            }
            let block = b as u64;
            if block != 0 {
                if *num_extents == 0 || block != last_block.wrapping_add(1) || fm_ext.logical.wrapping_add(fm_ext.length) != logical {
                    if *num_extents != 0 && fm_last.length != 0 {
                        expected = fm_last.physical.wrapping_add(fm_ext.logical.wrapping_sub(fm_last.logical));
                        if expected == fm_ext.physical {
                            expected = 0;
                        }
                    }
                    if self.force_extent && *num_extents == 0 {
                        self.print_extent_header();
                    }
                    if self.force_extent && *num_extents != 0 {
                        let e = fm_ext;
                        self.print_extent_info(&e, *num_extents - 1, expected, blk_shift, st_size);
                    }
                    if self.verbose != 0 && expected != 0 && ubs != 0 {
                        let mut m = b"Discontinuity: Block ".to_vec();
                        m.extend_from_slice(&num(fm_ext.logical / ubs));
                        m.extend_from_slice(b" is at ");
                        m.extend_from_slice(&num(fm_ext.physical / ubs));
                        m.extend_from_slice(b" (was ");
                        m.extend_from_slice(&num(expected / ubs));
                        m.extend_from_slice(b")\n");
                        self.out.put(&m);
                    }
                    fm_last = fm_ext;
                    *num_extents += 1;
                    fm_ext.physical = block.wrapping_mul(ubs);
                    fm_ext.logical = logical;
                    fm_ext.length = 0;
                }
                fm_ext.length = fm_ext.length.wrapping_add(ubs);
                last_block = block;
            }
            i += 1;
            logical = logical.wrapping_add(ubs);
        }
        if self.force_extent && *num_extents != 0 {
            if fm_last.length != 0 {
                expected = fm_last.physical.wrapping_add(fm_ext.logical.wrapping_sub(fm_last.logical));
                if expected == fm_ext.physical {
                    expected = 0;
                }
            }
            let e = fm_ext;
            self.print_extent_info(&e, *num_extents - 1, expected, blk_shift, st_size);
        }
        0
    }

    fn frag_report(&mut self, filename: &[u8]) -> i32 {
        let c = cstr(filename);
        let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY) };
        if fd < 0 {
            let e = errno();
            perror(b"open", e);
            return -e;
        }
        let rc = self.frag_report_fd(fd, filename);
        unsafe { libc::close(fd) };
        rc
    }

    fn frag_report_fd(&mut self, fd: i32, filename: &[u8]) -> i32 {
        let mut st: libc::stat64 = unsafe { std::mem::zeroed() };
        if unsafe { libc::fstat64(fd, &mut st) } < 0 {
            let e = errno();
            perror(b"stat", e);
            return -e;
        }
        let dev = st.st_dev;
        if self.last_device != dev || dev == 0 {
            if unsafe { libc::fstatfs64(fd, &mut self.fsinfo) } < 0 {
                let e = errno();
                perror(b"fstatfs", e);
                return -e;
            }
            let mut bs: libc::c_uint = self.blksize;
            if unsafe { libc::ioctl(fd, FIGETBSZ, &mut bs) } < 0 || bs == 0 {
                self.blksize = self.fsinfo.f_bsize as u32;
            } else {
                self.blksize = bs;
            }
            if self.verbose != 0 {
                let mut m = b"Filesystem type is: ".to_vec();
                m.extend_from_slice(&hex(self.fsinfo.f_type as u64));
                m.push(b'\n');
                self.out.put(&m);
            }
        }
        let blksize = self.blksize;
        let st_blksize = blksize as i64;
        let ft = self.fsinfo.f_type as u64;
        let mut is_ext2 = false;
        let mut data_blocks_per_cyl: i32 = 1;
        if ft == 0xef51 || ft == 0xef52 || ft == 0xef53 {
            let mut fl: libc::c_uint = 0;
            if unsafe { libc::ioctl(fd, EXT3_IOC_GETFLAGS, &mut fl) } == 0 && fl & EXT4_EXTENTS_FL == 0 {
                is_ext2 = true;
            }
        }
        if is_ext2 {
            let cylgroups = div_ceil(self.fsinfo.f_blocks as u32, blksize.wrapping_mul(8)) as i64;
            if self.verbose != 0 && self.last_device != dev {
                let mut m = b"Filesystem cylinder groups approximately ".to_vec();
                m.extend_from_slice(&int(cylgroups));
                m.push(b'\n');
                self.out.put(&m);
            }
            let q = if cylgroups != 0 { (self.fsinfo.f_files as u64) / 8 / (cylgroups as u64) } else { 0 };
            data_blocks_per_cyl = (blksize.wrapping_mul(8) as u64).wrapping_sub(q).wrapping_sub(3) as i32;
        }
        self.last_device = dev;
        let w = ulong_log10(self.fsinfo.f_blocks as u64);
        if w > self.physical_width {
            self.physical_width = w;
        }
        let numblocks = ((st.st_size + blksize as i64 - 1) / blksize as i64) as u64;
        let blk_shift = if self.blocksize != 0 { ulong_log2(self.blocksize as u64) } else { ulong_log2(blksize as u64) };
        let w = if self.use_extent_cache { 10 } else { ulong_log10(numblocks) };
        if w > self.logical_width {
            self.logical_width = w;
        }
        if self.verbose != 0 {
            let mut m = b"File size of ".to_vec();
            m.extend_from_slice(filename);
            m.extend_from_slice(b" is ");
            m.extend_from_slice(&num(st.st_size as u64));
            m.extend_from_slice(b" (");
            m.extend_from_slice(&num(numblocks.wrapping_mul(blksize as u64) >> blk_shift));
            m.extend_from_slice(if numblocks == 1 { b" block" } else { b" blocks" });
            m.extend_from_slice(b" of ");
            m.extend_from_slice(&int((1i64 << blk_shift) as i32 as i64));
            m.extend_from_slice(b" bytes)");
            self.out.put(&m);
            if self.use_extent_cache {
                let mut state: u32 = 0;
                if unsafe { libc::ioctl(fd, EXT4_IOC_GETSTATE, &mut state) } == 0 && state & 1 != 0 {
                    self.out.put(b" -- pre-cached");
                }
            }
            self.out.byte(b'\n');
        }
        let mut rc = 0;
        let mut num_extents: i32 = 1;
        let mut expected: i32 = -1;
        if !self.force_bmap {
            rc = self.fiemap(fd, blk_shift, &mut num_extents, st.st_size);
            expected = 0;
            if rc < 0 && (self.use_extent_cache || self.precache_file || self.xattr_map) {
                if rc != -libc::EBADR {
                    let mut m = filename.to_vec();
                    m.extend_from_slice(b": ");
                    m.extend_from_slice(if self.use_extent_cache { b"EXT4_IOC_GET_ES_CACHE" } else { b"FS_IOC_FIEMAP" });
                    m.extend_from_slice(b": ");
                    m.extend_from_slice(&strerror(-rc));
                    m.extend_from_slice(b"\n ");
                    eprint_bytes(&m);
                }
                return rc;
            }
        }
        if self.force_bmap || rc < 0 {
            let r = self.fibmap(fd, blk_shift, &mut num_extents, st_blksize, st.st_size, numblocks, is_ext2);
            if r < 0 {
                let mut m = filename.to_vec();
                if r == -libc::EINVAL || r == -libc::ENOTTY {
                    m.extend_from_slice(b": FIBMAP");
                    m.extend_from_slice(if self.force_bmap { b"" } else { b"/FIEMAP" });
                    m.extend_from_slice(b" unsupported\n");
                } else if r == -libc::EPERM {
                    m.extend_from_slice(b": FIBMAP requires root privileges\n");
                } else {
                    m.extend_from_slice(b": FIBMAP error: ");
                    m.extend_from_slice(&strerror(r));
                }
                eprint_bytes(&m);
                return r;
            }
            rc = 0;
            if data_blocks_per_cyl == 0 {
                // o C divide por zero aqui (SIGFPE); não acontece num fs de verdade
                unsafe { libc::raise(libc::SIGFPE) };
            }
            expected = r.wrapping_div(data_blocks_per_cyl).wrapping_add(1);
        }
        let mut m = filename.to_vec();
        if num_extents == 1 {
            m.extend_from_slice(b": 1 extent found");
        } else {
            m.extend_from_slice(b": ");
            m.extend_from_slice(&int(num_extents as i64));
            m.extend_from_slice(b" extents found");
        }
        if is_ext2 && expected != 0 && expected < num_extents {
            m.extend_from_slice(b", perfection would be ");
            m.extend_from_slice(&int(expected as i64));
            m.extend_from_slice(if expected > 1 { b" extents\n" } else { b" extent\n" });
        } else {
            m.push(b'\n');
        }
        self.out.put(&m);
        rc
    }
}

/// print_flags do filefrag: nomes conhecidos e, se pedido, os outros bits em hexa; tira a
/// última letra no fim (a vírgula, ou um espaço se não entrou nada: o C faz assim).
fn print_flags(mut fe: u32, buf: &mut Vec<u8>, unknown: bool) {
    const NOMES: [(u32, &[u8]); 12] = [
        (0x1, b"last,"),
        (0x2, b"unknown_loc,"),
        (0x4, b"delalloc,"),
        (0x8, b"encoded,"),
        (0x80, b"encrypted,"),
        (0x100, b"not_aligned,"),
        (0x200, b"inline,"),
        (0x400, b"tail_packed,"),
        (0x800, b"unwritten,"),
        (0x1000, b"merged,"),
        (0x2000, b"shared,"),
        (EXT4_FIEMAP_EXTENT_HOLE, b"hole,"),
    ];
    for &(m, n) in NOMES.iter() {
        if fe & m != 0 {
            buf.extend_from_slice(n);
            fe &= !m;
        }
    }
    if unknown {
        let mut mask: u32 = 1;
        while fe != 0 && mask != 0 {
            if fe & mask != 0 {
                buf.extend_from_slice(format!("{:#04x},", mask).as_bytes());
                fe &= !mask;
            }
            mask <<= 1;
        }
    }
    if !buf.is_empty() {
        buf.pop();
    }
}

fn usage(prog: &[u8]) -> ! {
    let mut m = b"Usage: ".to_vec();
    m.extend_from_slice(prog);
    m.extend_from_slice(b" [-b{blocksize}[KMG]] [-BeEksvxX] file ...\n");
    eprint_bytes(&m);
    unsafe { libc::_exit(1) };
}

pub fn main(mut args: Vec<Vec<u8>>) -> i32 {
    let mut ff = Ff {
        verbose: 0,
        blocksize: 0,
        sync_file: false,
        precache_file: false,
        xattr_map: false,
        force_bmap: false,
        force_extent: false,
        use_extent_cache: false,
        logical_width: 8,
        physical_width: 10,
        hexa: false,
        fsinfo: unsafe { std::mem::zeroed() },
        blksize: 0,
        last_device: 0,
        incompat_printed: false,
        out: Out::new(),
    };
    let mut g = Getopt::new();
    let mut li = 0usize;
    loop {
        let c = g.next(&mut args, b"Bb::eEkPsvVxX", None, &mut li, false);
        if c == -1 {
            break;
        }
        match c as u8 {
            b'B' => ff.force_bmap = true,
            b'b' => {
                if let Some(oa) = g.optarg.clone() {
                    let (mut val, fim) = strtoul0(&oa);
                    let fim = if fim == 0 { 0 } else { fim };
                    let ch = oa.get(fim).copied().unwrap_or(0);
                    match ch {
                        b'g' | b'G' => val = val.wrapping_mul(1024 * 1024 * 1024),
                        b'm' | b'M' => val = val.wrapping_mul(1024 * 1024),
                        b'k' | b'K' => val = val.wrapping_mul(1024),
                        _ => {}
                    }
                    if val > 1024 * 1024 * 1024 {
                        let mut m = args[0].clone();
                        m.extend_from_slice(b": blocksize ");
                        m.extend_from_slice(&num(val));
                        m.extend_from_slice(b" over 1GB\n");
                        eprint_bytes(&m);
                        usage(&args[0]);
                    }
                    ff.blocksize = val as u32;
                } else {
                    let mut m = args[0].clone();
                    m.extend_from_slice(b": -b needs a blocksize option, assuming 1024-byte blocks.\n");
                    eprint_bytes(&m);
                    ff.blocksize = 1024;
                }
            }
            b'E' | b'e' => {
                if c as u8 == b'E' {
                    ff.use_extent_cache = true;
                }
                ff.force_extent = true;
                if ff.verbose == 0 {
                    ff.verbose += 1;
                }
            }
            b'k' => ff.blocksize = 1024,
            b'P' => ff.precache_file = true,
            b's' => ff.sync_file = true,
            b'v' => ff.verbose += 1,
            b'x' => ff.xattr_map = true,
            b'X' => ff.hexa = true,
            // b'V' nunca chega aqui: o main manda pro C antes
            _ => usage(&args[0]),
        }
    }
    if g.optind == args.len() {
        usage(&args[0]);
    }
    let mut rc = 0;
    for k in g.optind..args.len() {
        let a = args[k].clone();
        let rc2 = ff.frag_report(&a);
        if rc2 < 0 && rc == 0 {
            rc = rc2;
        }
    }
    ff.out.flush();
    (-rc) & 0xff
}
