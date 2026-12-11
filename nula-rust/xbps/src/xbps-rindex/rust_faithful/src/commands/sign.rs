//! Signing commands: sign-repo, sign-pkg

use crate::error::{Result, XbpsRindexError};
use crate::xbps::{Handle, Dictionary, Data, xbps_repo_lock, xbps_repo_unlock, xbps_repo_open, xbps_repo_release, xbps_dictionary_count, xbps_dictionary_create, xbps_dictionary_get, xbps_dictionary_set, xbps_dictionary_set_cstring_nocopy, xbps_object_release, xbps_data_equals, xbps_dictionary_get_uint16};
use crate::crypto::{pubkey_from_privkey, rsa_sign_file, load_rsa_key};
use crate::cstr;
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::ptr;
use log::info;

/// Sign repository metadata
pub fn sign_repo(handle: &mut Handle, repodir: &Path, privkey: Option<PathBuf>, signedby: Option<String>, compression: Option<String>) -> Result<()> {
    let repo_path = repodir.to_string_lossy().to_string();
    let repo_cstr = CString::new(repo_path.clone())?;
    let signedby = signedby.ok_or_else(|| XbpsRindexError::MissingArgument("--signedby".to_string()))?;
    let signedby_cstr = CString::new(signedby.clone())?;

    let arch = handle.target_arch().unwrap_or_else(|| handle.native_arch());
    let arch_cstr = CString::new(arch.clone())?;

    // Open repository
    let repo = unsafe { crate::xbps::xbps_repo_open(handle.as_mut_ptr(), repo_cstr.as_ptr()) };
    if repo.is_null() {
        return Err(XbpsRindexError::RepoOpenFailed(format!("cannot read repository data: {}", std::io::Error::last_os_error())));
    }
    let repo_ref = unsafe { &*repo };

    if unsafe { crate::xbps::xbps_dictionary_count(repo_ref.idx) } == 0 {
        unsafe { crate::xbps::xbps_repo_release(repo) };
        return Err(XbpsRindexError::InvalidRepo("invalid repository, exiting!".to_string()));
    }

    // Load RSA private key
    let rsa = load_rsa_key(privkey)?;

    // Get public key from private key
    let pubkey_pem = pubkey_from_privkey(&rsa)?;
    let pubkey_data = Data::from_bytes(pubkey_pem.as_bytes()).ok_or(XbpsRindexError::Internal("failed to create public key data".to_string()))?;

    // Check if repository metadata needs update
    let rpubkey = unsafe { crate::xbps::xbps_dictionary_get(repo_ref.idxmeta, cstr!("public-key").as_ptr()) };
    let mut flush = false;

    if !rpubkey.is_null() && !unsafe { crate::xbps::xbps_data_equals(rpubkey, pubkey_data.as_ptr()) } {
        flush = true;
    }

    // Get public key components for key size
    let rsa_components = crate::crypto::get_rsa_components(&rsa)?;
    let pubkeysize = (rsa_components.modulus.len() * 8) as u16;
    let mut rpubkeysize: u16 = 0;
    unsafe { crate::xbps::xbps_dictionary_get_uint16(repo_ref.idxmeta, crate::cstr!("public-key-size").as_ptr(), &mut rpubkeysize) };
    if rpubkeysize != pubkeysize {
        flush = true;
    }

    let mut rsignedby: *const c_char = ptr::null_mut();
    unsafe { crate::xbps::xbps_dictionary_get_cstring_nocopy(repo_ref.idxmeta, crate::cstr!("signature-by").as_ptr(), &mut rsignedby) };
    if rsignedby.is_null() {
        flush = true;
    } else {
        let rsignedby_str = unsafe { CStr::from_ptr(rsignedby).to_string_lossy().into_owned() };
        if rsignedby_str != signedby {
            flush = true;
        }
    }

    if !flush {
        info!("Repository already signed with same key, skipping.");
        unsafe { crate::xbps::xbps_repo_release(repo) };
        return Ok(());
    }

    // Create new metadata
    let meta = Dictionary::new().ok_or(XbpsRindexError::Internal("failed to create meta dict".to_string()))?;
    meta.set_cstring("signature-type", "rsa")?;
    meta.set_cstring("signature-by", &signedby)?;
    meta.set_uint16("public-key-size", pubkeysize)?;
    unsafe { crate::xbps::xbps_dictionary_set(meta.as_ptr(), cstr!("public-key").as_ptr(), pubkey_data.as_ptr() as *mut c_void) };

    // Lock repository
    let arch_cstr = CString::new(handle.target_arch().unwrap_or_else(|| handle.native_arch()))?;
    let lockfd = unsafe { crate::xbps::xbps_repo_lock(repo_cstr.as_ptr(), arch_cstr.as_ptr()) };
    if lockfd < 0 {
        return Err(XbpsRindexError::RepoLockFailed(format!("cannot lock repository: {}", std::io::Error::last_os_error())));
    }

    // Write repodata - wrap raw pointers in Dictionary
    let index = Dictionary::from_ptr(repo_ref.index);
    let stage = Dictionary::from_ptr(repo_ref.stage);
    
    let compression = compression.unwrap_or_else(|| "zstd".to_string());
    let compression_cstr = CString::new(compression)?;
    let arch_cstr = CString::new(arch.clone())?;
    let r = crate::repo::repodata_flush(&repo_path, &arch, &index, &stage, Some(&meta), &compression_cstr);
    unsafe { crate::xbps::xbps_repo_unlock(repo_cstr.as_ptr(), arch_cstr.as_ptr(), lockfd) };

    if r < 0 {
        return Err(XbpsRindexError::Internal(format!("failed to write repodata: {}", std::io::Error::last_os_error())));
    }

    info!("Initialized signed repository ({} package{})",
        unsafe { crate::xbps::xbps_dictionary_count(repo_ref.idx) },
        if unsafe { crate::xbps::xbps_dictionary_count(repo_ref.idx) } == 1 { "" } else { "s" });

    unsafe { crate::xbps::xbps_repo_release(repo) };
    Ok(())
}

/// Sign binary package archives
pub fn sign_pkgs(handle: &mut Handle, packages: &[PathBuf], privkey: Option<PathBuf>, force: bool) -> Result<()> {
    let rsa = crate::crypto::load_rsa_key(privkey)?;

    for pkg_path in packages {
        let binpkg = pkg_path.to_string_lossy().to_string();
        let sigfile = format!("{}.sig2", binpkg);
        
        // Check if signature exists
        if !force && std::path::Path::new(&sigfile).exists() {
            info!("skipping {}, file signature found.", binpkg);
            continue;
        }

        // Sign the package
        let (sig, siglen) = crate::crypto::rsa_sign_file(&rsa, pkg_path)
            .map_err(|e| XbpsRindexError::CryptoError(format!("failed to sign {}", binpkg)))?;

        // Write signature
        let flags = if force { libc::O_WRONLY | libc::O_TRUNC } else { libc::O_CREAT | libc::O_EXCL };
        let mode = 0o644;
        let sigfile_cstr = CString::new(sigfile.clone())?;
        let fd = unsafe { libc::open(sigfile_cstr.as_ptr(), flags, mode) };
        if fd == -1 {
            return Err(XbpsRindexError::IoError(std::io::Error::last_os_error()));
        }

        let written = unsafe { libc::write(fd, sig.as_ptr() as *const c_void, siglen as usize) };
        unsafe { libc::close(fd) };

        if written < 0 || (written as usize) != (siglen as usize) {
            return Err(XbpsRindexError::IoError(std::io::Error::new(std::io::ErrorKind::WriteZero, "short write")));
        }

        info!("signed successfully {}", binpkg);
    }

    Ok(())
}