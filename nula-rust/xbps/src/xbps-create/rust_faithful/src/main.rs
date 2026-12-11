//! Faithful pure-Rust reconstruction of xbps-create (void-linux/xbps b834536,
//! bin/xbps-create/main.c). Function names mirror the C source.


// NulaOS: alocador mimalloc (feature "mimalloc", desligada por padrão)
#[cfg(feature = "mimalloc")]
#[global_allocator]
static NULA_ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

mod proplib;
mod tar;

use proplib::PObj;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::exit;

const PROGNAME: &str = "xbps-create";
const XBPS_RELVER: &str = "XBPS: 0.60.5 API: 20250629 GIT: b834536";
const XBPS_NAME_SIZE: usize = 64;
const PATH_MAX: usize = 4096;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum EntryType {
    Metadata = 1,
    Links,
    Dirs,
    Files,
    ConfFiles,
}

struct XEntry {
    size: u64,
    etype: EntryType,
    file: String,
    target: Option<String>,
    sha256: String,
    inode: u64,
}

fn usage(fail: bool) -> ! {
    print!(
        "Usage: {p} [OPTIONS] -A <arch> -n <pkgver> -s \"<desc>\" destdir\n\n\
OPTIONS\n\
 -A, --architecture   Package architecture (e.g: noarch, i686, etc)\n\
 -B, --built-with     Package builder string (e.g: xbps-src-30)\n\
 -C, --conflicts      Conflicts (blank separated list, e.g: 'foo>=2.0 blah<=2.0')\n\
 -c, --changelog      Changelog URL\n\
 -D, --dependencies   Dependencies (blank separated list, e.g: 'foo>=1.0_1 blah<2.1')\n\
 -F, --config-files   Configuration files (blank separated list,\n\
                      e.g '/etc/foo.conf /etc/foo-blah.conf')\n\
 -H, --homepage       Homepage\n\
 -h, --help           Show usage\n\
 -l, --license        License\n\
 -M, --mutable-files  Mutable files list (blank separated list,\n\
                      e.g: '/usr/lib/foo /usr/bin/blah')\n\
 -m, --maintainer     Maintainer\n\
 -n, --pkgver         Package name/version tuple (e.g `foo-1.0_1')\n\
 -P, --provides       Provides (blank separated list, e.g: 'foo-9999 blah-1.0')\n\
 -p, --preserve       Enable package preserve boolean\n\
 -q, --quiet          Work silently\n\
 -R, --replaces       Replaces (blank separated list, e.g: 'foo>=1.0 blah<2.0')\n\
 -r, --reverts        Reverts (blank separated list, e.g: '1.0_1 2.0_3')\n\
 -S, --long-desc      Long description (80 cols per line)\n\
 -s, --desc           Short description (max 80 characters)\n\
 -t, --tags           A list of tags/categories (blank separated list)\n\
 -V, --version        Show XBPS version\n\
 --alternatives       List of available alternatives this pkg provides\n\
                      This expects a blank separated list of <name>:<symlink>:<target>, e.g\n\
                      'vi:/usr/bin/vi:/usr/bin/vim foo:/usr/bin/foo:/usr/bin/blah'\n\
 --build-options      A string with the used build options\n\
 --compression        Compression format: none, gzip, bzip2, lz4, xz, zstd (default)\n\
 --shlib-provides     List of provided shared libraries (blank separated list,\n\
                      e.g 'libfoo.so.1 libblah.so.2')\n\
 --shlib-requires     List of required shared libraries (blank separated list,\n\
                      e.g 'libfoo.so.1 libblah.so.2')\n\n\
NOTE:\n\
 At least three flags are required: architecture, pkgver and desc.\n\n\
EXAMPLE:\n\
 $ {p} -A noarch -n foo-1.0_1 -s \"foo pkg\" destdir\n",
        p = PROGNAME
    );
    let _ = io::stdout().flush();
    exit(if fail { 1 } else { 0 });
}

/// die(): message + ": " + strerror(errno) (empty when errno == 0).
fn die(msg: &str, err: Option<&io::Error>) -> ! {
    let _ = io::stdout().flush();
    let e = match err {
        Some(e) => strerror(e),
        None => String::new(),
    };
    eprintln!("{}: ERROR: {}: {}", PROGNAME, msg, e);
    exit(1);
}

fn diex(msg: &str) -> ! {
    let _ = io::stdout().flush();
    eprintln!("{}: ERROR: {}", PROGNAME, msg);
    exit(1);
}

fn strerror(e: &io::Error) -> String {
    use io::ErrorKind::*;
    match e.kind() {
        NotFound => "No such file or directory".into(),
        PermissionDenied => "Permission denied".into(),
        AlreadyExists => "File exists".into(),
        NotADirectory => "Not a directory".into(),
        _ => {
            let s = e.to_string();
            match s.find(" (os error") {
                Some(i) => s[..i].to_string(),
                None => s,
            }
        }
    }
}

fn entry_type_str(t: EntryType) -> &'static str {
    match t {
        EntryType::Links => "links",
        EntryType::Dirs => "dirs",
        EntryType::Files => "files",
        EntryType::ConfFiles => "conf_files",
        EntryType::Metadata => "metadata",
    }
}

// ---------------------------------------------------------------- libxbps util

fn is_revision(s: &[u8]) -> bool {
    if s.is_empty() {
        return false;
    }
    s.iter().all(|&c| c.is_ascii_digit() || c == b'_')
}

/// xbps_pkg_version()
fn xbps_pkg_version(pkg: &str) -> Option<&str> {
    let i = pkg.rfind('-')?;
    let p = &pkg[i + 1..];
    let b = p.as_bytes();
    for k in 0..b.len() {
        if b[k] == b'_' {
            break;
        }
        if b[k].is_ascii_digit() {
            if let Some(r) = p[k + 1..].find('_') {
                let r = k + 1 + r;
                if !is_revision(&b[r + 1..]) {
                    break;
                }
                return Some(p);
            }
        }
    }
    None
}

/// xbps_pkg_name()
fn xbps_pkg_name(pkg: &str, len: usize) -> Option<String> {
    let i = pkg.rfind('-')?;
    let p = &pkg[i..];
    let b = p.as_bytes();
    let mut valid = false;
    for k in 1..b.len() {
        if b[k] == b'_' {
            break;
        }
        if b[k].is_ascii_digit() {
            if let Some(r) = p[k + 1..].find('_') {
                let r = k + 1 + r;
                valid = is_revision(&b[r + 1..]);
                break;
            }
        }
    }
    if !valid {
        return None;
    }
    let plen = pkg.len() - p.len() + 1;
    if plen > len {
        return None;
    }
    Some(pkg[..plen - 1].to_string())
}

/// xbps_sanitize_path(): collapse repeated slashes.
fn xbps_sanitize_path(src: &str) -> String {
    let b = src.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    for i in 0..b.len() {
        if b[i] == b'/' && i + 1 < b.len() && b[i + 1] == b'/' {
            continue;
        }
        out.push(b[i]);
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// xbps_path_join(dst, destdir, file)
fn xbps_path_join(a: &str, b: &str) -> String {
    let mut dst = a.to_string();
    if b.is_empty() {
        return dst;
    }
    if dst.is_empty() {
        return b.to_string();
    }
    if !dst.ends_with('/') {
        dst.push('/');
    }
    dst.push_str(b.strip_prefix('/').unwrap_or(b));
    dst
}

/// dirname(3)
fn dirname(p: &str) -> String {
    let t = p.trim_end_matches('/');
    if t.is_empty() {
        return if p.is_empty() { ".".into() } else { "/".into() };
    }
    match t.rfind('/') {
        None => ".".into(),
        Some(i) => {
            let d = t[..i].trim_end_matches('/');
            if d.is_empty() {
                "/".into()
            } else {
                d.into()
            }
        }
    }
}

/// xbps_file_sha256()
fn xbps_file_sha256(path: &str) -> Option<String> {
    let mut f = fs::File::open(path).ok()?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 65536];
    loop {
        match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => h.update(&buf[..n]),
            Err(_) => return None,
        }
    }
    Some(h.finalize().iter().map(|b| format!("{:02x}", b)).collect())
}

fn path_to_unix(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    // strip Windows verbatim prefix produced by canonicalize()
    s.strip_prefix("//?/").map(|x| x.to_string()).unwrap_or(s)
}

// --------------------------------------------------------- stat abstraction

struct Stat {
    is_dir: bool,
    is_reg: bool,
    is_lnk: bool,
    is_fifo: bool,
    is_sock: bool,
    size: u64,
    nlink: u64,
    ino: u64,
    dev: u64,
    uid: u64,
    gid: u64,
    mode: u32,
    mtime: i64,
}

#[cfg(unix)]
extern "C" {
    fn geteuid() -> u32;
    fn getegid() -> u32;
}

fn my_euid() -> u64 {
    #[cfg(unix)]
    unsafe {
        return geteuid() as u64;
    }
    #[cfg(not(unix))]
    0
}
fn my_egid() -> u64 {
    #[cfg(unix)]
    unsafe {
        return getegid() as u64;
    }
    #[cfg(not(unix))]
    0
}

fn to_stat(m: &fs::Metadata) -> Stat {
    let ft = m.file_type();
    let mtime = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{FileTypeExt, MetadataExt};
        Stat {
            is_dir: ft.is_dir(),
            is_reg: ft.is_file(),
            is_lnk: ft.is_symlink(),
            is_fifo: ft.is_fifo(),
            is_sock: ft.is_socket(),
            size: m.size(),
            nlink: m.nlink(),
            ino: m.ino(),
            dev: m.dev(),
            uid: m.uid() as u64,
            gid: m.gid() as u64,
            mode: m.mode() & 0o7777,
            mtime,
        }
    }
    #[cfg(not(unix))]
    {
        // Windows: no POSIX ownership/mode/inode. Synthesize sane values:
        // owner == effective user (=> root:root), 0755 dirs, 0644/0444 files,
        // 0777 symlinks; hardlink detection unavailable on stable std.
        let is_lnk = ft.is_symlink();
        let mode = if is_lnk {
            0o777
        } else if ft.is_dir() {
            0o755
        } else if m.permissions().readonly() {
            0o444
        } else {
            0o644
        };
        Stat {
            is_dir: ft.is_dir(),
            is_reg: ft.is_file(),
            is_lnk,
            is_fifo: false,
            is_sock: false,
            size: if is_lnk { 0 } else { m.len() },
            nlink: 1,
            // unique non-zero pseudo inode (real st_ino is never 0 on Linux;
            // file_index() is unstable on Windows std)
            ino: {
                use std::sync::atomic::{AtomicU64, Ordering};
                static NEXT: AtomicU64 = AtomicU64::new(1);
                NEXT.fetch_add(1, Ordering::Relaxed)
            },
            dev: 0,
            uid: 0,
            gid: 0,
            mode,
            mtime,
        }
    }
}

fn lstat(p: &str) -> io::Result<Stat> {
    fs::symlink_metadata(p).map(|m| to_stat(&m))
}

// ----------------------------------------------------------------- state

struct Ctx {
    instsize: u64,
    pkg_propsd: PObj,
    pkg_filesd: PObj,
    /// all_filesd: key -> (sanitized file, inode). Order kept like a dict.
    all_filesd: std::collections::BTreeMap<String, Option<u64>>,
    destdir: String,
    xentry_list: Vec<XEntry>,
}

fn validate_pkgver(s: &str) -> bool {
    xbps_pkg_version(s).is_some()
}

impl Ctx {
    fn props(&mut self) -> &mut std::collections::BTreeMap<String, PObj> {
        self.pkg_propsd.as_dict_mut()
    }

    fn process_array(&mut self, key: &str, val: Option<&str>, validate: Option<fn(&str) -> bool>) {
        let val = match val {
            Some(v) => v,
            None => return,
        };
        let mut array = Vec::new();
        if !val.contains(' ') {
            if let Some(f) = validate {
                if !f(val) {
                    diex(&format!("{}: invalid value: {}", key, val));
                }
            }
            array.push(PObj::Str(val.to_string()));
        } else {
            for p in val.split(' ').filter(|s| !s.is_empty()) {
                if let Some(f) = validate {
                    if !f(p) {
                        diex(&format!("{}: invalid value: {}", key, p));
                    }
                }
                array.push(PObj::Str(p.to_string()));
            }
        }
        self.props().insert(key.to_string(), PObj::Array(array));
    }

    fn process_one_alternative(&mut self, altgrname: &str, val: &str) {
        let props = self.props();
        let d = props
            .entry("alternatives".to_string())
            .or_insert_with(PObj::dict)
            .as_dict_mut();
        let altfiles = match val.find(':') {
            Some(i) => &val[i + 1..],
            None => diex("invalid alternative"),
        };
        let a = d
            .entry(altgrname.to_string())
            .or_insert_with(|| PObj::Array(Vec::new()));
        if let PObj::Array(v) = a {
            v.push(PObj::Str(altfiles.to_string()));
        }
    }

    fn process_dict_of_arrays(&mut self, _key: &str, val: Option<&str>) {
        let val = match val {
            Some(v) => v,
            None => return,
        };
        // strtok(args, ":") -> first non-empty token
        let first_tok = |s: &str| -> Option<String> {
            s.split(':').find(|t| !t.is_empty()).map(|t| t.to_string())
        };
        if !val.contains(' ') {
            let altgrname = first_tok(val).unwrap_or_else(|| diex("invalid alternative"));
            self.process_one_alternative(&altgrname, val);
            return;
        }
        for p in val.split(' ').filter(|s| !s.is_empty()) {
            let altgrname = first_tok(p).unwrap_or_else(|| diex("invalid alternative"));
            self.process_one_alternative(&altgrname, p);
        }
    }

    fn process_file(&mut self, file: &str, key: &str) {
        let mut f = match fs::File::open(file) {
            Ok(f) => f,
            Err(_) => return,
        };
        let md = match f.metadata() {
            Ok(m) => m,
            Err(e) => die(&format!("lstat: {}", file), Some(&e)),
        };
        if !md.is_file() {
            return;
        }
        let mut blob = Vec::with_capacity(md.len() as usize);
        if let Err(e) = f.read_to_end(&mut blob) {
            die(&format!("fread: {}", file), Some(&e));
        }
        self.props().insert(key.to_string(), PObj::Data(blob));
    }

    fn entry_is_conf_file(&self, file: &str) -> bool {
        match self.pkg_propsd.as_dict().get("conf_files") {
            Some(PObj::Array(a)) => a.iter().any(|o| matches!(o, PObj::Str(s) if s == file)),
            _ => false,
        }
    }

    fn ftw_cb(&mut self, fpath: &str, sb: &Stat) -> i32 {
        const IGNORED: &[&str] = &[
            ".",
            "./INSTALL.msg",
            "./REMOVE.msg",
            "./props.plist",
            "./files.plist",
            "./flist",
            "./rdeps",
            "./shlib-provides",
            "./shlib-requires",
        ];
        if IGNORED.contains(&fpath) {
            return 0;
        }
        // sanitized file path: strchr(fpath, '.') + 1
        let filep = &fpath[fpath.find('.').unwrap() + 1..];
        let mut xe = XEntry {
            size: 0,
            etype: EntryType::Files,
            file: fpath.to_string(),
            target: None,
            sha256: String::new(),
            inode: 0,
        };
        self.all_filesd.insert(fpath.to_string(), None);

        if fpath == "./INSTALL" || fpath == "./REMOVE" {
            xe.etype = EntryType::Metadata;
            self.xentry_list.push(xe);
            return 0;
        }

        if sb.is_lnk {
            xe.etype = EntryType::Links;
            let buf = match fs::read_link(fpath) {
                Ok(b) => path_to_unix(&b),
                Err(e) => die(&format!("readlink: {}", fpath), Some(&e)),
            };
            if buf.len() >= PATH_MAX {
                die(&format!("readlink: {}", fpath), None);
            }
            if buf.contains("./") {
                match fs::canonicalize(fpath) {
                    Err(_) => {
                        // dangling: keep same target, may come from another pkg
                        xe.target = Some(xbps_sanitize_path(&buf));
                    }
                    Ok(p) => {
                        // NB: faithful to C, realpath(destdir) is evaluated
                        // *after* chdir(destdir).
                        let p2 = match fs::canonicalize(&self.destdir) {
                            Ok(p2) => p2,
                            Err(e) => die(
                                &format!(
                                    "failed to sanitize destdir {}: {}",
                                    self.destdir,
                                    strerror(&e)
                                ),
                                Some(&e),
                            ),
                        };
                        let p = path_to_unix(&p);
                        let p2 = path_to_unix(&p2);
                        let p3 = p.get(p2.len()..).unwrap_or("").to_string();
                        xe.target = Some(xbps_sanitize_path(&p3));
                    }
                }
            } else if !buf.starts_with('/') {
                let dname = dirname(filep);
                let p2 = format!("{}/{}", dname, buf);
                xe.target = Some(xbps_sanitize_path(&p2));
            } else {
                xe.target = Some(xbps_sanitize_path(&buf));
            }
        } else if sb.is_reg {
            let hlink = sb.nlink > 1
                && self
                    .xentry_list
                    .iter()
                    .any(|x| x.inode == sb.ino);
            let mut inode = 0u64;
            if sb.nlink > 1 {
                for (_, ino) in self.all_filesd.iter() {
                    // xbps_dictionary_get_uint64 leaves `inode` untouched when absent
                    if let Some(ino) = ino {
                        inode = *ino;
                    }
                    if inode == sb.ino {
                        break;
                    }
                }
            }
            if !hlink != (inode != sb.ino) {
                die("Inconsistent results from xbps_dictionary_t and linked list!\n", None);
            }
            if inode != sb.ino {
                self.instsize += sb.size;
            }
            xe.etype = if self.entry_is_conf_file(filep) {
                EntryType::ConfFiles
            } else {
                EntryType::Files
            };
            xe.sha256 = match xbps_file_sha256(fpath) {
                Some(s) => s,
                None => die(&format!("failed to process hash for: {}", fpath), None),
            };
            self.all_filesd.insert(fpath.to_string(), Some(sb.ino));
            xe.inode = sb.ino;
            xe.size = sb.size;
        } else if sb.is_dir {
            xe.etype = EntryType::Dirs;
        } else if sb.is_fifo {
            die(&format!("cannot package fifo {}", fpath), None);
        } else if sb.is_sock {
            die(&format!("cannot package socket {}", fpath), None);
        } else {
            die(&format!("cannot package {}", fpath), None);
        }
        self.xentry_list.push(xe);
        0
    }

    /// walk_dir(): scandir+alphasort, iterated in reverse, post-order dirs.
    fn walk_dir(&mut self, path: &str) -> i32 {
        let rd = match fs::read_dir(path) {
            Ok(r) => r,
            Err(e) => die("scandir", Some(&e)),
        };
        let mut names: Vec<String> = rd
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        // alphasort (strcoll); C/POSIX locale == byte order
        names.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
        let mut rv = 0;
        for name in names.iter().rev() {
            if name == "." || name == ".." {
                continue;
            }
            if path.len() + name.len() + 1 >= PATH_MAX - 1 {
                rv = -1;
                break;
            }
            let tmp_path = format!("{}/{}", path, name);
            let sb = match lstat(&tmp_path) {
                Ok(s) => s,
                Err(e) => die(&format!("lstat: {}", tmp_path), Some(&e)),
            };
            if sb.is_dir {
                rv = self.walk_dir(&tmp_path);
                if rv != 0 {
                    break;
                }
            }
            rv = self.ftw_cb(&tmp_path, &sb);
            if rv != 0 {
                break;
            }
        }
        rv
    }

    fn process_xentry(&mut self, etype: EntryType, mutable_files: Option<&str>) {
        let mut a = Vec::new();
        let mut found = false;
        for xe in self.xentry_list.iter().rev() {
            if xe.etype != etype {
                continue;
            }
            found = true;
            let mut d = std::collections::BTreeMap::new();
            let p = &xe.file[xe.file.find('.').unwrap() + 1..];
            if let Some(mf) = mutable_files {
                if !mf.contains(' ') && mf == p {
                    d.insert("mutable".to_string(), PObj::Bool(true));
                } else if mf.split(' ').filter(|t| !t.is_empty()).any(|t| t == p) {
                    d.insert("mutable".to_string(), PObj::Bool(true));
                }
            }
            d.insert("file".to_string(), PObj::Str(p.to_string()));
            if let Some(t) = &xe.target {
                d.insert("target".to_string(), PObj::Str(t.clone()));
            }
            if !xe.sha256.is_empty() {
                d.insert("sha256".to_string(), PObj::Str(xe.sha256.clone()));
            }
            if xe.size != 0 {
                d.insert("size".to_string(), PObj::U64(xe.size));
            }
            a.push(PObj::Dict(d));
        }
        if found {
            self.pkg_filesd
                .as_dict_mut()
                .insert(entry_type_str(etype).to_string(), PObj::Array(a));
        }
    }

    fn process_destdir(&mut self, mutable_files: Option<&str>) {
        if self.walk_dir(".") < 0 {
            die(
                "failed to process destdir files (nftw)",
                Some(&io::Error::from_raw_os_error(36)),
            );
        }
        self.process_xentry(EntryType::Files, mutable_files);
        self.process_xentry(EntryType::ConfFiles, None);
        self.process_xentry(EntryType::Links, None);
        self.process_xentry(EntryType::Dirs, None);
    }
}

// ----------------------------------------------------------- archive part

/// archive_entry_linkresolver (tar strategy): first occurrence of an inode
/// carries the data, later ones become hardlinks to it.
struct LinkResolver {
    seen: HashMap<(u64, u64), String>,
}

fn write_entry(ar: &mut tar::TarWriter, e: &tar::Entry, sourcepath: &str) {
    ar.write_header(e);
    if e.typeflag != tar::AE_IFREG || e.size == 0 {
        return;
    }
    let mut f = match fs::File::open(sourcepath) {
        Ok(f) => f,
        Err(err) => die(&format!("cannot open: {}", sourcepath), Some(&err)),
    };
    let mut buf = vec![0u8; 65536];
    let mut written = 0u64;
    loop {
        match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                // libarchive never writes past the declared entry size
                let n = n.min((e.size - written) as usize);
                ar.write_data(&buf[..n]);
                written += n as u64;
                if written == e.size {
                    break;
                }
            }
            Err(err) => die(&format!("cannot open: {}", sourcepath), Some(&err)),
        }
    }
    // short file: libarchive pads entry with zeros up to declared size
    if written < e.size {
        ar.write_data(&vec![0u8; (e.size - written) as usize]);
    }
    ar.finish_entry();
}

fn process_entry_file(
    ctx: &Ctx,
    ar: &mut tar::TarWriter,
    resolver: &mut LinkResolver,
    xe: &XEntry,
    filematch: Option<&str>,
) {
    if let Some(m) = filematch {
        if xe.file != m {
            return;
        }
    }
    let path = xbps_path_join(&ctx.destdir, &xe.file);
    let mut st = match lstat(&path) {
        Ok(s) => s,
        Err(e) => die(&format!("lstat: {}", xe.file), Some(&e)),
    };
    let euid = my_euid();
    let egid = my_egid();
    if st.uid == euid {
        st.uid = 0;
    }
    if st.gid == egid {
        st.gid = 0;
    }
    let mut e = tar::Entry {
        pathname: xe.file.clone(),
        typeflag: if st.is_lnk { tar::AE_IFLNK } else { tar::AE_IFREG },
        perm: st.mode,
        uid: st.uid,
        gid: st.gid,
        uname: String::new(),
        gname: String::new(),
        size: if st.is_reg { st.size } else { 0 },
        mtime: st.mtime,
        linkname: String::new(),
    };
    // faithful quirk: compared *after* uid was rewritten to 0
    if st.uid == euid {
        e.uname = "root".into();
    }
    if st.gid == egid {
        e.gname = "root".into();
    }
    if st.is_lnk {
        let buf = match fs::read_link(&path) {
            Ok(b) => path_to_unix(&b),
            Err(err) => die(&format!("readlink: {}", xe.file), Some(&err)),
        };
        if buf.len() >= PATH_MAX {
            die(&format!("readlink: {}", xe.file), None);
        }
        e.linkname = buf;
    }
    // archive_entry_linkify()
    if st.is_reg && st.nlink > 1 {
        let key = (st.dev, st.ino);
        if let Some(first) = resolver.seen.get(&key) {
            e.typeflag = tar::AE_IFLNK_HARD;
            e.linkname = first.clone();
            e.size = 0;
        } else {
            resolver.seen.insert(key, xe.file.clone());
        }
    }
    write_entry(ar, &e, &path);
}

fn append_buf(ar: &mut tar::TarWriter, buf: &[u8], fname: &str, mode: u32, uname: &str, gname: &str) {
    let e = tar::Entry {
        pathname: fname.into(),
        typeflag: tar::AE_IFREG,
        perm: mode,
        uid: 0,
        gid: 0,
        uname: uname.into(),
        gname: gname.into(),
        size: buf.len() as u64,
        mtime: 0,
        linkname: String::new(),
    };
    ar.write_header(&e);
    ar.write_data(buf);
    ar.finish_entry();
}

fn process_archive(
    ctx: &mut Ctx,
    ar: &mut tar::TarWriter,
    resolver: &mut LinkResolver,
    pkgver: &str,
    quiet: bool,
) {
    let list = std::mem::take(&mut ctx.xentry_list);
    for xe in &list {
        process_entry_file(ctx, ar, resolver, xe, Some("./INSTALL"));
        process_entry_file(ctx, ar, resolver, xe, Some("./REMOVE"));
    }
    let instsize = ctx.instsize;
    ctx.props().insert("installed_size".into(), PObj::U64(instsize));

    let xml = proplib::externalize(&ctx.pkg_propsd);
    append_buf(ar, xml.as_bytes(), "./props.plist", 0o644, "root", "root");

    let xml = proplib::externalize(&ctx.pkg_filesd);
    append_buf(ar, xml.as_bytes(), "./files.plist", 0o644, "root", "root");
    ctx.all_filesd.clear();

    let stdout = io::stdout();
    for xe in &list {
        if xe.etype == EntryType::Metadata || xe.etype == EntryType::Dirs {
            continue;
        }
        if !quiet {
            let mut o = stdout.lock();
            let _ = writeln!(o, "{}: adding `{}' ...", pkgver, xe.file);
            let _ = o.flush();
        }
        process_entry_file(ctx, ar, resolver, xe, None);
    }
}

// --------------------------------------------------------- compression

fn compress(name: Option<&str>, tar: Vec<u8>) -> Vec<u8> {
    use std::io::Write as _;
    match name {
        None | Some("zstd") => {
            // libarchive: zstd compression-level=9. NulaOS: libzstd via crate
            // zstd no mesmo nível 9 do C (o ruzstd só tinha o nível ~1).
            zstd::stream::encode_all(&tar[..], 9)
                .unwrap_or_else(|e| die("archive_write_add_filter_zstd", Some(&e)))
        }
        Some("xz") => {
            let mut opts = lzma_rust2::XzOptions::with_preset(9);
            opts.set_check_sum_type(lzma_rust2::CheckType::Crc64);
            let mut w = lzma_rust2::XzWriter::new(Vec::new(), opts)
                .unwrap_or_else(|e| die("archive_write_add_filter_xz", Some(&e)));
            w.write_all(&tar).unwrap_or_else(|e| die("archive_write_data", Some(&e)));
            w.finish().unwrap_or_else(|e| die("archive_write_close", Some(&e)))
        }
        Some("gzip") => {
            let mut w = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::new(9));
            w.write_all(&tar).unwrap_or_else(|e| die("archive_write_data", Some(&e)));
            w.finish().unwrap_or_else(|e| die("archive_write_close", Some(&e)))
        }
        Some("bzip2") => {
            let mut w = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::new(9));
            w.write_all(&tar).unwrap_or_else(|e| die("archive_write_data", Some(&e)));
            w.finish().unwrap_or_else(|e| die("archive_write_close", Some(&e)))
        }
        Some("lz4") => {
            // libarchive lz4 level 9 => HC; lz4_flex has only the fast
            // compressor. Frame format is standard (LZ4 frame, 4MB blocks).
            let mut w = lz4_flex::frame::FrameEncoder::new(Vec::new());
            w.write_all(&tar).unwrap_or_else(|e| die("archive_write_data", Some(&e)));
            w.finish()
                .unwrap_or_else(|e| die("archive_write_close", Some(&io::Error::other(e))))
        }
        Some("none") => tar,
        Some(other) => diex(&format!("unknown compression format {}", other)),
    }
}

// ------------------------------------------------------------- getopt_long

const SHORTOPTS: &str = "A:B:C:c:D:F:G:H:hl:M:m:n:P:pqr:R:S:s:t:V";
const LONGOPTS: &[(&str, bool, char)] = &[
    ("alternatives", true, '4'),
    ("architecture", true, 'A'),
    ("build-options", true, '2'),
    ("built-with", true, 'B'),
    ("changelog", true, 'c'),
    ("compression", true, '3'),
    ("config-files", true, 'F'),
    ("conflicts", true, 'C'),
    ("dependencies", true, 'D'),
    ("desc", true, 's'),
    ("help", false, 'h'),
    ("homepage", true, 'H'),
    ("license", true, 'l'),
    ("long-desc", true, 'S'),
    ("maintainer", true, 'm'),
    ("mutable-files", true, 'M'),
    ("pkgver", true, 'n'),
    ("preserve", false, 'p'),
    ("provides", true, 'P'),
    ("quiet", false, 'q'),
    ("replaces", true, 'R'),
    ("reverts", true, 'r'),
    ("shlib-provides", true, '0'),
    ("shlib-requires", true, '1'),
    ("source-revisions", true, 'G'),
    ("sourcepkg", true, '5'),
    ("tags", true, 't'),
    ("version", false, 'V'),
];

/// GNU getopt_long with argument permutation. Returns (opts, operands).
fn getopt_long(args: &[String]) -> (Vec<(char, Option<String>)>, Vec<String>) {
    let mut opts = Vec::new();
    let mut operands = Vec::new();
    let short_arg = |c: char| -> Option<bool> {
        let i = SHORTOPTS.find(c)?;
        if c == ':' {
            return None;
        }
        Some(SHORTOPTS[i + 1..].starts_with(':'))
    };
    let mut i = 1;
    while i < args.len() {
        let a = &args[i];
        if a == "--" {
            operands.extend(args[i + 1..].iter().cloned());
            break;
        }
        if let Some(body) = a.strip_prefix("--") {
            let (name, inline) = match body.find('=') {
                Some(k) => (&body[..k], Some(body[k + 1..].to_string())),
                None => (body, None),
            };
            let exact = LONGOPTS.iter().find(|o| o.0 == name);
            let cands: Vec<_> = LONGOPTS.iter().filter(|o| o.0.starts_with(name)).collect();
            let opt = match exact {
                Some(o) => o,
                None if cands.len() == 1 => cands[0],
                None if cands.is_empty() => {
                    eprintln!("{}: unrecognized option '--{}'", PROGNAME, name);
                    opts.push(('?', None));
                    i += 1;
                    continue;
                }
                None => {
                    let poss: Vec<String> = cands.iter().map(|o| format!("'--{}'", o.0)).collect();
                    eprintln!(
                        "{}: option '--{}' is ambiguous; possibilities: {}",
                        PROGNAME,
                        name,
                        poss.join(" ")
                    );
                    opts.push(('?', None));
                    i += 1;
                    continue;
                }
            };
            if opt.1 {
                if let Some(v) = inline {
                    opts.push((opt.2, Some(v)));
                } else if i + 1 < args.len() {
                    i += 1;
                    opts.push((opt.2, Some(args[i].clone())));
                } else {
                    eprintln!("{}: option '--{}' requires an argument", PROGNAME, opt.0);
                    opts.push(('?', None));
                }
            } else if inline.is_some() {
                eprintln!("{}: option '--{}' doesn't allow an argument", PROGNAME, opt.0);
                opts.push(('?', None));
            } else {
                opts.push((opt.2, None));
            }
            i += 1;
            continue;
        }
        if a.starts_with('-') && a.len() > 1 {
            let chars: Vec<char> = a[1..].chars().collect();
            let mut k = 0;
            while k < chars.len() {
                let c = chars[k];
                match short_arg(c) {
                    None => {
                        eprintln!("{}: invalid option -- '{}'", PROGNAME, c);
                        opts.push(('?', None));
                        k += 1;
                    }
                    Some(false) => {
                        opts.push((c, None));
                        k += 1;
                    }
                    Some(true) => {
                        let rest: String = chars[k + 1..].iter().collect();
                        if !rest.is_empty() {
                            opts.push((c, Some(rest)));
                        } else if i + 1 < args.len() {
                            i += 1;
                            opts.push((c, Some(args[i].clone())));
                        } else {
                            eprintln!("{}: option requires an argument -- '{}'", PROGNAME, c);
                            opts.push(('?', None));
                        }
                        break;
                    }
                }
            }
            i += 1;
            continue;
        }
        operands.push(a.clone());
        i += 1;
    }
    (opts, operands)
}

// -------------------------------------------------------------------- main

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    let (opts, operands) = getopt_long(&argv);

    let mut arch = None;
    let mut bwith = None;
    let mut conflicts = None;
    let mut changelog = None;
    let mut deps = None;
    let mut config_files = None;
    let mut srcrevs = None;
    let mut homepage = None;
    let mut license = None;
    let mut mutable_files = None;
    let mut maint = None;
    let mut pkgver: Option<String> = None;
    let mut provides = None;
    let mut preserve = false;
    let mut quiet = false;
    let mut replaces = None;
    let mut reverts = None;
    let mut ldesc = None;
    let mut desc = None;
    let mut tags = None;
    let mut shlib_provides = None;
    let mut shlib_requires = None;
    let mut buildopts = None;
    let mut compression: Option<String> = None;
    let mut alternatives = None;
    let mut sourcepkg = None;

    // getopt_long processes options in order; operands are permuted to end.
    for (c, optarg) in opts {
        let optarg = optarg.filter(|s| !s.is_empty());
        match c {
            'A' => arch = optarg,
            'B' => bwith = optarg,
            'C' => conflicts = optarg,
            'c' => changelog = optarg,
            'D' => deps = optarg,
            'F' => config_files = optarg,
            'G' => srcrevs = optarg,
            'h' => usage(false),
            'H' => homepage = optarg,
            'l' => license = optarg,
            'M' => mutable_files = optarg,
            'm' => maint = optarg,
            'n' => pkgver = optarg,
            'P' => provides = optarg,
            'p' => preserve = true,
            'q' => quiet = true,
            'R' => replaces = optarg,
            'r' => reverts = optarg,
            'S' => ldesc = optarg,
            's' => desc = optarg,
            't' => tags = optarg,
            'V' => {
                println!("{}", XBPS_RELVER);
                exit(0);
            }
            '0' => shlib_provides = optarg,
            '1' => shlib_requires = optarg,
            '2' => buildopts = optarg,
            '3' => compression = optarg,
            '4' => alternatives = optarg,
            '5' => sourcepkg = optarg,
            _ => usage(true),
        }
    }
    if operands.is_empty() {
        usage(true);
    }
    let destdir = operands[0].clone();

    let pkgver = match pkgver {
        Some(p) => p,
        None => diex("pkgver not set!"),
    };
    let desc = desc.unwrap_or_else(|| diex("short description not set!"));
    let arch = arch.unwrap_or_else(|| diex("architecture not set!"));

    let pkgname = match xbps_pkg_name(&pkgver, XBPS_NAME_SIZE) {
        Some(n) => n,
        None => diex(&format!("invalid pkgver! got `{}' expected `foo-1.0_1'", pkgver)),
    };
    let version = match xbps_pkg_version(&pkgver) {
        Some(v) => v.to_string(),
        None => diex(&format!("invalid pkgver! got `{}' expected `foo-1.0_1'", pkgver)),
    };

    match fs::metadata(&destdir) {
        Err(e) => die(&format!("stat: {}", destdir), Some(&e)),
        Ok(m) if !m.is_dir() => diex(&format!("destdir `{}' is not a directory!", destdir)),
        Ok(_) => {}
    }

    let mut ctx = Ctx {
        instsize: 0,
        pkg_propsd: PObj::dict(),
        pkg_filesd: PObj::dict(),
        all_filesd: Default::default(),
        destdir: destdir.clone(),
        xentry_list: Vec::new(),
    };

    {
        let p = ctx.props();
        p.insert("architecture".into(), PObj::Str(arch.clone()));
        p.insert("pkgname".into(), PObj::Str(pkgname));
        p.insert("version".into(), PObj::Str(version));
        p.insert("pkgver".into(), PObj::Str(pkgver.clone()));
        p.insert("short_desc".into(), PObj::Str(desc));
        let opt = [
            ("homepage", &homepage),
            ("license", &license),
            ("maintainer", &maint),
            ("long_desc", &ldesc),
            ("packaged-with", &bwith),
            ("source-revisions", &srcrevs),
            ("sourcepkg", &sourcepkg),
            ("tags", &tags),
        ];
        for (k, v) in opt {
            if let Some(v) = v {
                p.insert(k.into(), PObj::Str(v.clone()));
            }
        }
        if preserve {
            p.insert("preserve".into(), PObj::Bool(true));
        }
        if let Some(v) = &buildopts {
            p.insert("build-options".into(), PObj::Str(v.clone()));
        }
        if let Some(v) = &changelog {
            p.insert("changelog".into(), PObj::Str(v.clone()));
        }
    }

    ctx.process_array("run_depends", deps.as_deref(), None);
    ctx.process_array("conf_files", config_files.as_deref(), None);
    ctx.process_array("conflicts", conflicts.as_deref(), None);
    ctx.process_array("provides", provides.as_deref(), Some(validate_pkgver));
    ctx.process_array("replaces", replaces.as_deref(), None);
    ctx.process_array("reverts", reverts.as_deref(), None);
    ctx.process_array("shlib-provides", shlib_provides.as_deref(), None);
    ctx.process_array("shlib-requires", shlib_requires.as_deref(), None);
    ctx.process_dict_of_arrays("alternatives", alternatives.as_deref());

    let cwd: PathBuf = match std::env::current_dir() {
        Ok(c) => c,
        Err(e) => die("getcwd", Some(&e)),
    };
    if let Err(e) = std::env::set_current_dir(&destdir) {
        die(&format!("chdir: {}", destdir), Some(&e));
    }

    ctx.process_file("INSTALL.msg", "install-msg");
    ctx.process_file("REMOVE.msg", "remove-msg");

    ctx.process_destdir(mutable_files.as_deref());

    if let Err(e) = std::env::set_current_dir(&cwd) {
        die(&format!("chdir: {}", cwd.display()), Some(&e));
    }

    // mkstemp(".xbps-pkg-XXXXXXXXX")
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
        ^ (std::process::id() as u128) << 32;
    const ALNUM: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut s = seed;
    let suffix: String = (0..9)
        .map(|_| {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ALNUM[((s >> 64) % ALNUM.len() as u128) as usize] as char
        })
        .collect();
    let tname = format!(".xbps-pkg-{}", suffix);
    let mut pkg_fd = match fs::OpenOptions::new().write(true).create_new(true).open(&tname) {
        Ok(f) => f,
        Err(e) => die("mkstemp", Some(&e)),
    };

    // validate compression before producing anything (libarchive filter set
    // up happens before writing in C as well)
    match compression.as_deref() {
        None | Some("zstd") | Some("xz") | Some("gzip") | Some("bzip2") | Some("lz4")
        | Some("none") => {}
        Some(other) => {
            drop(pkg_fd);
            // C leaves the mkstemp file behind on this error path
            diex(&format!("unknown compression format {}", other));
        }
    }

    let mut ar = tar::TarWriter::new();
    let mut resolver = LinkResolver { seen: HashMap::new() };
    process_archive(&mut ctx, &mut ar, &mut resolver, &pkgver, quiet);
    let tarbuf = ar.close();
    let data = compress(compression.as_deref(), tarbuf);
    if let Err(e) = pkg_fd.write_all(&data) {
        die(&format!("archive_write_close: {}", tname), Some(&e));
    }

    let binpkg = format!("{}.{}.xbps", pkgver, arch);
    let _ = pkg_fd.sync_data();
    drop(pkg_fd);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // 0666 & ~umask; umask read requires libc, assume 022
        let _ = fs::set_permissions(&tname, fs::Permissions::from_mode(0o644));
    }
    if let Err(e) = fs::rename(&tname, &binpkg) {
        die(&format!("rename: {} to {}", tname, binpkg), Some(&e));
    }
    if !quiet {
        println!("{}: binary package created successfully ({})", pkgver, binpkg);
    }
    exit(0);
}
