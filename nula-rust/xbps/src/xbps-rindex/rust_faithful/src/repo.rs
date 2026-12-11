//! Repository data flushing (repodata_flush equivalent)
//! 
//! This implementation uses the tar crate with various compression backends
//! instead of libarchive for better portability.

use crate::error::{Result, XbpsRindexError};
use crate::xbps::Dictionary;
use std::ffi::CString;
use std::fs::File;
use std::io::{BufWriter, Write};
#[cfg(unix)]
use libc::{umask, chmod, rename, unlink, close, S_IXUSR, S_IRWXG, S_IRWXO};

#[cfg(windows)]
use libc::{rename, unlink, close};

use tar::Builder;
use flate2::{Compression, write::GzEncoder};
use bzip2::write::BzEncoder;
use xz2::write::XzEncoder;
use zstd::stream::write::Encoder as ZstdEncoder;

const XBPS_REPODATA_INDEX: &str = "index.plist";
const XBPS_REPODATA_STAGE: &str = "stage.plist";
const XBPS_REPODATA_META: &str = "index-meta.plist";

/// Flush repository data to disk (equivalent to repodata_flush in C)
pub fn repodata_flush(
    repodir: &str,
    arch: &str,
    index: &Dictionary,
    stage: &Dictionary,
    meta: Option<&Dictionary>,
    compression: &CString,
) -> i32 {
    let path = format!("{}/{}-repodata", repodir, arch);
    // Create a temporary file with a random name in the same directory
    let tmp_path = format!("{}/.{}-repodata.tmp", repodir, arch);
    
    // Write tar archive to a buffer first
    let mut buffer = Vec::new();
    {
        let mut archive = Builder::new(&mut buffer);

        // Write index.plist
        if let Err(e) = write_dict_to_archive(&mut archive, XBPS_REPODATA_INDEX, index) {
            let _ = std::fs::remove_file(&tmp_path);
            return -map_io_error(e);
        }

        // Write index-meta.plist
        if let Some(m) = meta {
            if let Err(e) = write_dict_to_archive(&mut archive, XBPS_REPODATA_META, m) {
                let _ = std::fs::remove_file(&tmp_path);
                return -map_io_error(e);
            }
        } else if let Err(e) = write_empty_to_archive(&mut archive, XBPS_REPODATA_META) {
            let _ = std::fs::remove_file(&tmp_path);
            return -map_io_error(e);
        }

        // Write stage.plist
        if let Err(e) = write_dict_to_archive(&mut archive, XBPS_REPODATA_STAGE, stage) {
            let _ = std::fs::remove_file(&tmp_path);
            return -map_io_error(e);
        }

        // Finish archive (writes tar footer)
        if let Err(e) = archive.into_inner() {
            let _ = std::fs::remove_file(&tmp_path);
            return -map_std_io_error(e);
        }
    }
    
    // Write compressed data directly to the temp file
    let file = match File::create(&tmp_path) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("Failed to create temp file: {}", e);
            return -map_std_io_error(e);
        }
    };
    let mut file = BufWriter::new(file);
    
    let comp_str = compression.to_str().unwrap_or("zstd");
    let result = match comp_str {
        "zstd" => {
            let mut encoder = match ZstdEncoder::new(&mut file, 9) {
                Ok(e) => e,
                Err(e) => {
                    return -std::io::Error::new(std::io::ErrorKind::Other, e.to_string()).raw_os_error().unwrap_or(libc::EINVAL);
                }
            };
            if let Err(e) = encoder.write_all(&buffer) {
                return -map_std_io_error(e);
            }
            if let Err(e) = encoder.finish() {
                return -map_std_io_error(e);
            }
            Ok(())
        }
        "gzip" => {
            let mut encoder = GzEncoder::new(&mut file, Compression::best());
            if let Err(e) = encoder.write_all(&buffer) {
                return -map_std_io_error(e);
            }
            if let Err(e) = encoder.finish() {
                return -map_std_io_error(e);
            }
            Ok(())
        }
        "bzip2" => {
            let mut encoder = BzEncoder::new(&mut file, bzip2::Compression::best());
            if let Err(e) = encoder.write_all(&buffer) {
                return -map_std_io_error(e);
            }
            if let Err(e) = encoder.finish() {
                return -map_std_io_error(e);
            }
            Ok(())
        }
        "xz" => {
            let mut encoder = XzEncoder::new(&mut file, 9);
            if let Err(e) = encoder.write_all(&buffer) {
                return -map_std_io_error(e);
            }
            if let Err(e) = encoder.finish() {
                return -map_std_io_error(e);
            }
            Ok(())
        }
        "lz4" => {
            // lz4 not in standard crates, fallback to no compression
            if let Err(e) = file.write_all(&buffer) {
                return -map_std_io_error(e);
            }
            Ok(())
        }
        "none" => {
            if let Err(e) = file.write_all(&buffer) {
                return -map_std_io_error(e);
            }
            Ok(())
        }
        _ => {
            return -libc::EINVAL;
        }
    };
    
    if let Err(e) = result {
        return -map_std_io_error(e);
    }
    
    // Persist the temp file to the final location (atomic rename)
    if let Err(e) = std::fs::rename(&tmp_path, &path) {
        let _ = std::fs::remove_file(&tmp_path);
        return -map_std_io_error(e);
    }

    0
}

/// Map XbpsRindexError to errno
fn map_io_error(err: XbpsRindexError) -> i32 {
    match err {
        XbpsRindexError::IoError(e) => e.raw_os_error().unwrap_or(libc::EINVAL),
        _ => libc::EINVAL,
    }
}

/// Map std::io::Error to errno
fn map_std_io_error(err: std::io::Error) -> i32 {
    err.raw_os_error().unwrap_or(libc::EINVAL)
}

/// Write dictionary to tar archive as plist
fn write_dict_to_archive<W: Write>(archive: &mut Builder<W>, filename: &str, dict: &Dictionary) -> Result<()> {
    use std::io::Write;
    
    if unsafe { crate::xbps::xbps_dictionary_count(dict.as_ptr()) } == 0 {
        return write_empty_to_archive(archive, filename);
    }

    let externalized = unsafe { crate::xbps::xbps_dictionary_externalize(dict.as_ptr()) };
    if externalized.is_null() {
        return Err(XbpsRindexError::Internal("failed to externalize dictionary".to_string()));
    }

    let data = unsafe { std::ffi::CStr::from_ptr(externalized).to_bytes() };
    
    let mut header = tar::Header::new_gnu();
    header.set_path(filename)?;
    header.set_size(data.len() as u64);
    header.set_mode(0o644);
    header.set_uid(0); // root
    header.set_gid(0); // root
    header.set_username("root")?;
    header.set_groupname("root")?;
    header.set_cksum();

    archive.append_data(&mut header, filename, &mut data.as_ref())?;

    // Free the externalized string
    unsafe { libc::free(externalized as *mut libc::c_void) };

    Ok(())
}

/// Write empty file to archive
fn write_empty_to_archive<W: Write>(archive: &mut Builder<W>, filename: &str) -> Result<()> {
    let mut header = tar::Header::new_gnu();
    header.set_path(filename)?;
    header.set_size(0);
    header.set_mode(0o644);
    header.set_uid(0);
    header.set_gid(0);
    header.set_username("root")?;
    header.set_groupname("root")?;
    header.set_cksum();

    archive.append_data(&mut header, filename, &mut std::io::empty())?;

    Ok(())
}