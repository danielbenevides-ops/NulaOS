//! Pure-Rust stand-in for libarchive's `pax_restricted` tar writer as used by
//! xbps-create (`archive_write_set_format_pax_restricted`). Emits ustar
//! headers laid out like libarchive's archive_write_set_format_ustar.c
//! template and only falls back to a pax extended header ('x') when a field
//! cannot be represented in ustar (restricted mode semantics).

pub const AE_IFREG: u8 = b'0';
pub const AE_IFLNK_HARD: u8 = b'1';
pub const AE_IFLNK: u8 = b'2';

#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub pathname: String,
    pub typeflag: u8,
    pub perm: u32,
    pub uid: u64,
    pub gid: u64,
    pub uname: String,
    pub gname: String,
    pub size: u64,
    pub mtime: i64,
    pub linkname: String,
}

pub struct TarWriter {
    pub buf: Vec<u8>,
}

const USTAR_ID_MAX: u64 = 0o7777777; // 6 octal digits field + terminator => libarchive max 8 chars
const USTAR_SIZE_MAX: u64 = 0o77777777777;

/// format_octal(): right-justified zero-padded octal into `width` digits.
fn octal(dst: &mut [u8], mut v: u64, width: usize) {
    for i in (0..width).rev() {
        dst[i] = b'0' + (v & 7) as u8;
        v >>= 3;
    }
}

fn is_ascii(s: &str) -> bool {
    s.bytes().all(|b| b < 0x80)
}

fn pax_record(out: &mut String, key: &str, val: &str) {
    // "%d %s=%s\n" where %d counts the whole record including itself
    let base = key.len() + val.len() + 3; // ' ' '=' '\n'
    let mut len = base + 1;
    loop {
        let n = base + len.to_string().len();
        if n == len {
            break;
        }
        len = n;
    }
    out.push_str(&format!("{} {}={}\n", len, key, val));
}

impl TarWriter {
    pub fn new() -> Self {
        TarWriter { buf: Vec::new() }
    }

    /// Split a path into ustar (prefix, name) like libarchive does.
    fn split_path(path: &str) -> Option<(String, String)> {
        let b = path.as_bytes();
        if b.len() <= 100 {
            return Some((String::new(), path.to_string()));
        }
        // find a '/' such that prefix <= 155 and name <= 100
        let start = b.len().saturating_sub(101);
        for i in start..b.len().min(156) {
            if b[i] == b'/' && i > 0 && b.len() - i - 1 <= 100 && b.len() - i - 1 > 0 {
                return Some((path[..i].to_string(), path[i + 1..].to_string()));
            }
        }
        None
    }

    fn raw_header(&mut self, e: &Entry, name: &str, prefix: &str, linkname: &str, size: u64) {
        let mut h = [0u8; 512];
        let put = |h: &mut [u8; 512], off: usize, max: usize, s: &[u8]| {
            let n = s.len().min(max);
            h[off..off + n].copy_from_slice(&s[..n]);
        };
        put(&mut h, 0, 100, name.as_bytes());
        // mode: 6 digits + " \0"
        octal(&mut h[100..106], (e.perm & 0o7777) as u64, 6);
        h[106] = b' ';
        octal(&mut h[108..114], e.uid.min(USTAR_ID_MAX), 6);
        h[114] = b' ';
        octal(&mut h[116..122], e.gid.min(USTAR_ID_MAX), 6);
        h[122] = b' ';
        octal(&mut h[124..135], size.min(USTAR_SIZE_MAX), 11);
        octal(&mut h[136..147], e.mtime.max(0) as u64 & USTAR_SIZE_MAX, 11);
        for c in &mut h[148..156] {
            *c = b' ';
        }
        h[156] = e.typeflag;
        put(&mut h, 157, 100, linkname.as_bytes());
        h[257..263].copy_from_slice(b"ustar\0");
        h[263..265].copy_from_slice(b"00");
        put(&mut h, 265, 32, e.uname.as_bytes());
        put(&mut h, 297, 32, e.gname.as_bytes());
        octal(&mut h[329..335], 0, 6);
        h[335] = b' ';
        octal(&mut h[337..343], 0, 6);
        h[343] = b' ';
        put(&mut h, 345, 155, prefix.as_bytes());
        let sum: u32 = h.iter().map(|&b| b as u32).sum();
        octal(&mut h[148..154], sum as u64, 6);
        h[154] = 0;
        h[155] = b' ';
        self.buf.extend_from_slice(&h);
    }

    fn pad(&mut self) {
        let r = self.buf.len() % 512;
        if r != 0 {
            self.buf.resize(self.buf.len() + 512 - r, 0);
        }
    }

    /// archive_write_header() for pax_restricted.
    pub fn write_header(&mut self, e: &Entry) {
        let split = Self::split_path(&e.pathname);
        let mut need_ext = false;
        let mut pax = String::new();
        if split.is_none() || !is_ascii(&e.pathname) {
            need_ext = true;
            pax_record(&mut pax, "path", &e.pathname);
        }
        if e.linkname.len() > 100 || !is_ascii(&e.linkname) {
            need_ext = true;
            pax_record(&mut pax, "linkpath", &e.linkname);
        }
        if e.uid > USTAR_ID_MAX {
            need_ext = true;
            pax_record(&mut pax, "uid", &e.uid.to_string());
        }
        if e.gid > USTAR_ID_MAX {
            need_ext = true;
            pax_record(&mut pax, "gid", &e.gid.to_string());
        }
        if e.uname.len() > 32 || !is_ascii(&e.uname) {
            need_ext = true;
            pax_record(&mut pax, "uname", &e.uname);
        }
        if e.gname.len() > 32 || !is_ascii(&e.gname) {
            need_ext = true;
            pax_record(&mut pax, "gname", &e.gname);
        }
        let size = if e.typeflag == AE_IFREG { e.size } else { 0 };
        if size > USTAR_SIZE_MAX {
            need_ext = true;
            pax_record(&mut pax, "size", &size.to_string());
        }
        if need_ext {
            // libarchive names the attribute entry "<dir>/PaxHeader/<base>"
            let (dir, base) = match e.pathname.rfind('/') {
                Some(i) => (&e.pathname[..i], &e.pathname[i + 1..]),
                None => (".", e.pathname.as_str()),
            };
            let pname = format!("{}/PaxHeader/{}", dir, base);
            let pname: String = pname.chars().filter(|c| c.is_ascii()).take(99).collect();
            let pe = Entry {
                pathname: pname.clone(),
                typeflag: b'x',
                perm: 0o644,
                uid: e.uid.min(USTAR_ID_MAX),
                gid: e.gid.min(USTAR_ID_MAX),
                uname: e.uname.chars().filter(|c| c.is_ascii()).take(32).collect(),
                gname: e.gname.chars().filter(|c| c.is_ascii()).take(32).collect(),
                size: pax.len() as u64,
                mtime: e.mtime,
                linkname: String::new(),
            };
            self.raw_header(&pe, &pname, "", "", pax.len() as u64);
            self.buf.extend_from_slice(pax.as_bytes());
            self.pad();
        }
        let (prefix, name) = match split {
            Some((p, n)) => (p, n),
            None => (String::new(), e.pathname.chars().filter(|c| c.is_ascii()).take(100).collect()),
        };
        let link: String = e.linkname.chars().filter(|c| c.is_ascii()).take(100).collect();
        let prefix: String = prefix.chars().filter(|c| c.is_ascii()).collect();
        let name: String = name.chars().filter(|c| c.is_ascii()).collect();
        self.raw_header(e, &name, &prefix, &link, size);
    }

    pub fn write_data(&mut self, data: &[u8]) {
        self.buf.extend_from_slice(data);
    }

    /// archive_write_finish_entry(): pad data to the 512-byte boundary.
    pub fn finish_entry(&mut self) {
        self.pad();
    }

    /// archive_write_close(): two zero blocks. libarchive skips block padding
    /// to 10240 when the output fd is a regular file (bytes_in_last_block=1).
    pub fn close(mut self) -> Vec<u8> {
        self.buf.resize(self.buf.len() + 1024, 0);
        self.buf
    }
}
