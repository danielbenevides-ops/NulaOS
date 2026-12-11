//! Pure-Rust repository data I/O for xbps-rindex.
//!
//! Replaces the emulated libxbps object store for the index paths
//! (add / clean / remove-obsoletes). Ports:
//!   - lib/repo.c        xbps_repo_lock(), xbps_repo_unlock(), xbps_repo_open() (local)
//!   - lib/plist_fetch.c xbps_archive_fetch_plist()
//!   - bin/xbps-rindex/repoflush.c repodata_flush()
//!
//! On-disk format (same as C xbps 0.60): `<repodir>/<arch>-repodata` is a
//! (zstd by default) compressed tar with three members: `index.plist`,
//! `index-meta.plist`, `stage.plist`. An empty dictionary is stored as an
//! empty (0 byte) member.

use plist::{Dictionary, Value};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;
use std::path::Path;

pub const XBPS_REPODATA_INDEX: &str = "index.plist";
pub const XBPS_REPODATA_META: &str = "index-meta.plist";
pub const XBPS_REPODATA_STAGE: &str = "stage.plist";

/// In-memory copy of a local repository's repodata.
pub struct Repo {
    pub uri: String,
    pub index: Dictionary,
    pub stage: Dictionary,
    /// `None` when the repository is not signed (empty index-meta.plist).
    pub idxmeta: Option<Dictionary>,
}

/// Native/target architecture like xbps_init(): XBPS_TARGET_ARCH wins,
/// then XBPS_ARCH, then uname(2) machine.
pub fn native_arch() -> String {
    if let Ok(a) = std::env::var("XBPS_ARCH") {
        if !a.is_empty() {
            return a;
        }
    }
    let mut u: libc::utsname = unsafe { std::mem::zeroed() };
    if unsafe { libc::uname(&mut u) } == 0 {
        let m = unsafe { std::ffi::CStr::from_ptr(u.machine.as_ptr()) };
        return m.to_string_lossy().into_owned();
    }
    "x86_64".to_string()
}

pub fn target_arch() -> Option<String> {
    std::env::var("XBPS_TARGET_ARCH").ok().filter(|a| !a.is_empty())
}

/// Architecture used for the repodata file name: target_arch or native_arch.
pub fn repo_arch() -> String {
    target_arch().unwrap_or_else(native_arch)
}

/// xbps_pkg_arch_match(xhp, orig, NULL)
pub fn pkg_arch_match(orig: &str) -> bool {
    orig == "noarch" || orig == repo_arch()
}

/// xbps_repo_lock(): flock(LOCK_EX) on `<repodir>/<arch>-repodata.lock`.
pub fn repo_lock(repodir: &str, arch: &str) -> Result<File, io::Error> {
    let path = format!("{}/{}-repodata.lock", repodir, arch);
    let f = OpenOptions::new()
        .write(true)
        .create(true)
        .mode(0o660)
        .custom_flags(libc::O_CLOEXEC)
        .open(&path)?;
    if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        return Ok(f);
    }
    let e = io::Error::last_os_error();
    if e.raw_os_error() != Some(libc::EWOULDBLOCK) {
        return Err(e);
    }
    eprint!("WARNING: repository locked: {}: waiting...", repodir);
    if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX) } == -1 {
        return Err(io::Error::last_os_error());
    }
    Ok(f)
}

/// xbps_repo_unlock(): close the fd and remove the lock file.
pub fn repo_unlock(repodir: &str, arch: &str, lock: File) {
    drop(lock);
    let _ = fs::remove_file(format!("{}/{}-repodata.lock", repodir, arch));
}

/// Open a compressed (or plain) tar stream, detecting the filter by magic.
fn decompressor<'a>(mut r: Box<dyn Read + 'a>) -> io::Result<Box<dyn Read + 'a>> {
    let mut magic = [0u8; 6];
    let mut n = 0;
    while n < magic.len() {
        let k = r.read(&mut magic[n..])?;
        if k == 0 {
            break;
        }
        n += k;
    }
    let head = io::Cursor::new(magic[..n].to_vec());
    let chained: Box<dyn Read + 'a> = Box::new(head.chain(r));
    let m = &magic[..n];
    Ok(if m.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
        Box::new(zstd::stream::read::Decoder::new(chained)?)
    } else if m.starts_with(&[0x1f, 0x8b]) {
        Box::new(flate2::read::GzDecoder::new(chained))
    } else if m.starts_with(&[0xfd, b'7', b'z', b'X', b'Z', 0x00]) {
        Box::new(xz2::read::XzDecoder::new(chained))
    } else if m.starts_with(b"BZh") {
        Box::new(bzip2::read::BzDecoder::new(chained))
    } else if m.starts_with(&[0x04, 0x22, 0x4d, 0x18]) {
        Box::new(lz4_flex::frame::FrameDecoder::new(chained))
    } else {
        chained
    })
}

/// Parse a plist member; an empty member is an empty dictionary.
fn parse_dict(buf: &[u8]) -> io::Result<Dictionary> {
    if buf.is_empty() {
        return Ok(Dictionary::new());
    }
    match Value::from_reader(io::Cursor::new(buf)) {
        Ok(Value::Dictionary(d)) => Ok(d),
        Ok(_) => Err(io::Error::from_raw_os_error(libc::EINVAL)),
        Err(e) => Err(io::Error::new(io::ErrorKind::InvalidData, e.to_string())),
    }
}

/// Read all members whose name (without a leading "./") is in `wanted`.
fn read_members(path: &Path, wanted: &[&str]) -> io::Result<Vec<(String, Vec<u8>)>> {
    let f = File::open(path)?;
    let rd = decompressor(Box::new(io::BufReader::new(f)))?;
    let mut ar = tar::Archive::new(rd);
    let mut out = Vec::new();
    for ent in ar.entries()? {
        let mut ent = ent?;
        let name = ent.path()?.to_string_lossy().into_owned();
        let name = name.trim_start_matches("./").trim_start_matches('/').to_string();
        if wanted.contains(&name.as_str()) {
            let mut buf = Vec::new();
            ent.read_to_end(&mut buf)?;
            out.push((name, buf));
            if out.len() == wanted.len() {
                break;
            }
        }
    }
    Ok(out)
}

/// xbps_repo_open() for a local repository. `Ok(None)` == ENOENT.
pub fn repo_open(repodir: &str, arch: &str) -> io::Result<Option<Repo>> {
    let path = format!("{}/{}-repodata", repodir, arch);
    if let Err(e) = fs::metadata(&path) {
        if e.kind() == io::ErrorKind::NotFound {
            return Ok(None);
        }
        return Err(e);
    }
    let members = read_members(
        Path::new(&path),
        &[XBPS_REPODATA_INDEX, XBPS_REPODATA_META, XBPS_REPODATA_STAGE],
    )?;
    let mut repo = Repo {
        uri: repodir.to_string(),
        index: Dictionary::new(),
        stage: Dictionary::new(),
        idxmeta: None,
    };
    let mut have_index = false;
    for (name, buf) in members {
        match name.as_str() {
            XBPS_REPODATA_INDEX => {
                repo.index = parse_dict(&buf)?;
                have_index = true;
            }
            XBPS_REPODATA_STAGE => repo.stage = parse_dict(&buf)?,
            XBPS_REPODATA_META => {
                let d = parse_dict(&buf)?;
                if !d.is_empty() {
                    repo.idxmeta = Some(d);
                }
            }
            _ => {}
        }
    }
    if !have_index {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{}: missing {}", path, XBPS_REPODATA_INDEX),
        ));
    }
    Ok(Some(repo))
}

/// xbps_archive_fetch_plist(file, "/props.plist")
pub fn fetch_props_plist(file: &str) -> Option<Dictionary> {
    let members = read_members(Path::new(file), &["props.plist"]).ok()?;
    let (_, buf) = members.into_iter().next()?;
    match Value::from_reader(io::Cursor::new(buf)).ok()? {
        Value::Dictionary(d) => Some(d),
        _ => None,
    }
}

/// proplib externalizes dictionaries with sorted keys; do the same so the
/// output is stable and diffable against C xbps.
fn sorted(v: &Value) -> Value {
    match v {
        Value::Dictionary(d) => {
            let mut keys: Vec<&String> = d.keys().collect();
            keys.sort();
            let mut nd = Dictionary::new();
            for k in keys {
                nd.insert(k.clone(), sorted(&d[k]));
            }
            Value::Dictionary(nd)
        }
        Value::Array(a) => Value::Array(a.iter().map(sorted).collect()),
        other => other.clone(),
    }
}

/// xbps_dictionary_externalize()
pub fn externalize(d: &Dictionary) -> io::Result<Vec<u8>> {
    let mut buf = Vec::new();
    sorted(&Value::Dictionary(d.clone()))
        .to_writer_xml(&mut buf)
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))?;
    buf.push(b'\n');
    Ok(buf)
}

fn append_buf<W: Write>(ar: &mut tar::Builder<W>, name: &str, data: &[u8]) -> io::Result<()> {
    // xbps_archive_append_buf(ar, buf, len, name, 0644, "root", "root")
    let mut h = tar::Header::new_ustar();
    h.set_path(name)?;
    h.set_size(data.len() as u64);
    h.set_mode(0o644);
    h.set_uid(0);
    h.set_gid(0);
    h.set_username("root")?;
    h.set_groupname("root")?;
    h.set_mtime(0);
    h.set_entry_type(tar::EntryType::Regular);
    h.set_cksum();
    ar.append(&h, data)
}

fn archive_dict<W: Write>(ar: &mut tar::Builder<W>, name: &str, d: Option<&Dictionary>) -> io::Result<()> {
    match d {
        Some(d) if !d.is_empty() => append_buf(ar, name, &externalize(d)?),
        _ => append_buf(ar, name, b""),
    }
}

/// repodata_flush(): write `<repodir>/<arch>-repodata` atomically
/// (temp file + rename), compressed with `compression` (default zstd).
pub fn repodata_flush(
    repodir: &str,
    arch: &str,
    index: &Dictionary,
    stage: Option<&Dictionary>,
    meta: Option<&Dictionary>,
    compression: Option<&str>,
) -> io::Result<()> {
    let path = format!("{}/{}-repodata", repodir, arch);

    let mut tarbuf = Vec::new();
    {
        let mut ar = tar::Builder::new(&mut tarbuf);
        archive_dict(&mut ar, XBPS_REPODATA_INDEX, Some(index))?;
        archive_dict(&mut ar, XBPS_REPODATA_META, meta)?;
        archive_dict(&mut ar, XBPS_REPODATA_STAGE, stage)?;
        ar.finish()?;
    }

    let compressed: Vec<u8> = match compression.unwrap_or("zstd") {
        "zstd" => zstd::stream::encode_all(io::Cursor::new(&tarbuf), 9)?,
        "gzip" => {
            let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::new(9));
            e.write_all(&tarbuf)?;
            e.finish()?
        }
        "bzip2" => {
            let mut e = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::new(9));
            e.write_all(&tarbuf)?;
            e.finish()?
        }
        "xz" => {
            let mut e = xz2::write::XzEncoder::new(Vec::new(), 9);
            e.write_all(&tarbuf)?;
            e.finish()?
        }
        "lz4" => {
            let mut e = lz4_flex::frame::FrameEncoder::new(Vec::new());
            e.write_all(&tarbuf)?;
            e.finish().map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))?
        }
        "none" => tarbuf,
        _ => return Err(io::Error::from_raw_os_error(libc::EINVAL)),
    };

    // mkstemp("<path>.XXXXXXX") with umask(S_IXUSR|S_IRWXG|S_IRWXO), then
    // fchmod 0664 & ~umask and rename over the old repodata.
    let tmp = tempfile::Builder::new()
        .prefix(&format!("{}-repodata.", arch))
        .rand_bytes(7)
        .tempfile_in(repodir)?;
    tmp.as_file().write_all(&compressed)?;
    tmp.as_file().sync_all()?;
    let prev = unsafe { libc::umask(0) };
    unsafe { libc::umask(prev) };
    let mode = 0o664 & !(prev as u32);
    fs::set_permissions(tmp.path(), std::os::unix::fs::PermissionsExt::from_mode(mode))?;
    tmp.persist(&path).map_err(|e| e.error)?;
    Ok(())
}

/// xbps_file_sha256()
pub fn file_sha256(path: &str) -> io::Result<String> {
    use sha2::{Digest, Sha256};
    let mut f = File::open(path)?;
    let mut h = Sha256::new();
    io::copy(&mut f, &mut h)?;
    Ok(hex::encode(h.finalize()))
}

/// xbps_pkg_name(): "foo-1.0_1" -> "foo"
pub fn pkg_name(pkgver: &str) -> Option<String> {
    let v = pkg_version(pkgver)?;
    Some(pkgver[..pkgver.len() - v.len() - 1].to_string())
}

/// xbps_pkg_version(): "foo-1.0_1" -> "1.0_1" (requires a valid _revision)
pub fn pkg_version(pkgver: &str) -> Option<&str> {
    let dash = pkgver.rfind('-')?;
    let ver = &pkgver[dash + 1..];
    let us = ver.rfind('_')?;
    let rev = &ver[us + 1..];
    if rev.is_empty() || !rev.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(ver)
}

/// xbps_binpkg_pkgver(): "foo-1.0_1.x86_64.xbps" -> "foo-1.0_1"
pub fn binpkg_pkgver(binpkg: &str) -> Option<String> {
    let base = binpkg.rsplit('/').next()?;
    let stem = base.strip_suffix(".xbps")?;
    let dot = stem.rfind('.')?;
    let pkgver = &stem[..dot];
    pkg_version(pkgver)?;
    Some(pkgver.to_string())
}

/// xbps_pkg_reverts()
pub fn pkg_reverts(pkg: &Dictionary, pkgver: &str) -> bool {
    let reverts = match pkg.get("reverts").and_then(|v| v.as_array()) {
        Some(a) if !a.is_empty() => a,
        _ => return false,
    };
    let version = match pkg_version(pkgver) {
        Some(v) => v,
        None => return false,
    };
    reverts.iter().any(|r| r.as_string() == Some(version))
}

pub fn dict_str<'a>(d: &'a Dictionary, key: &str) -> Option<&'a str> {
    d.get(key).and_then(|v| v.as_string())
}
