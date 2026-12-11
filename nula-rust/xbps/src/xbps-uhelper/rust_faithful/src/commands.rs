//! Command implementations for xbps-uhelper

use crate::error::{Result, XbpsUhelperError};
use crate::xbps::Handle;
use std::ffi::CString;
use std::path::PathBuf;
use std::ptr;

/// Print architecture
pub fn arch(handle: &mut Handle) -> Result<()> {
    let arch = if handle.target_arch().is_some() && handle.target_arch() != Some(handle.native_arch()) {
        handle.target_arch().unwrap()
    } else {
        handle.native_arch()
    };
    println!("{}", arch);
    Ok(())
}

/// Print binpkg architecture
pub fn binpkgarch(packages: &[String]) -> Result<()> {
    for pkg in packages {
        let pkg_cstr = CString::new(pkg.clone())?;
        let arch = unsafe { crate::xbps::xbps_binpkg_arch(pkg_cstr.as_ptr()) };
        if arch.is_null() {
            eprintln!("Invalid string '{}', expected <pkgname>-<version>_<revision>.<arch>.xbps", pkg);
            return Err(XbpsUhelperError::InvalidPackageString(pkg.clone()));
        }
        let arch_str = unsafe { std::ffi::CStr::from_ptr(arch).to_string_lossy().into_owned() };
        println!("{}", arch_str);
    }
    Ok(())
}

/// Print binpkg version
pub fn binpkgver(packages: &[String]) -> Result<()> {
    for pkg in packages {
        let pkg_cstr = CString::new(pkg.clone())?;
        let ver = unsafe { crate::xbps::xbps_binpkg_pkgver(pkg_cstr.as_ptr()) };
        if ver.is_null() {
            eprintln!("Invalid string '{}', expected <pkgname>-<version>_<revision>.<arch>.xbps", pkg);
            return Err(XbpsUhelperError::InvalidPackageString(pkg.clone()));
        }
        let ver_str = unsafe { std::ffi::CStr::from_ptr(ver).to_string_lossy().into_owned() };
        println!("{}", ver_str);
    }
    Ok(())
}

/// Compare two versions
/// Exit code is the comparison result; like C, the comparison is printed
/// (to stderr) only with -v.
pub fn cmpver(v1: String, v2: String, verbose: bool) -> Result<()> {
    let v1_cstr = CString::new(v1.clone())?;
    let v2_cstr = CString::new(v2.clone())?;
    let rv = unsafe { crate::xbps::xbps_cmpver(v1_cstr.as_ptr(), v2_cstr.as_ptr()) };
    
    let cmp_str = match rv {
        1 => ">",
        0 => "=",
        -1 => "<",
        _ => "?",
    };
    if verbose {
        eprintln!("{} {} {}", v1, cmp_str, v2);
    }
    process::exit(rv);
}

/// Get package name from pkgver or dep
pub fn getname(args: &[String]) -> Result<()> {
    for arg in args {
        let mut pkgname = vec![0u8; 64];
        let arg_cstr = CString::new(arg.clone())?;
        
        let success = unsafe { crate::xbps::xbps_pkgpattern_name(pkgname.as_mut_ptr() as *mut libc::c_char, 64, arg_cstr.as_ptr()) } ||
                      unsafe { crate::xbps::xbps_pkg_name(pkgname.as_mut_ptr() as *mut libc::c_char, 64, arg_cstr.as_ptr()) };
        
        if success {
            let name = String::from_utf8_lossy(&pkgname).trim_end_matches('\0').to_string();
            println!("{}", name);
        } else {
            eprintln!("Invalid string '{}', expected <string><comparator><version> or <string>-<version>_<revision>", arg);
            return Err(XbpsUhelperError::InvalidArgument(arg.clone()));
        }
    }
    Ok(())
}

/// Get package name from dependencies
pub fn getpkgdepname(deps: &[String]) -> Result<()> {
    for dep in deps {
        let mut pkgname = vec![0u8; 64];
        let dep_cstr = CString::new(dep.clone())?;
        
        if unsafe { crate::xbps::xbps_pkgpattern_name(pkgname.as_mut_ptr() as *mut libc::c_char, 64, dep_cstr.as_ptr()) } {
            let name = String::from_utf8_lossy(&pkgname).trim_end_matches('\0').to_string();
            println!("{}", name);
        } else {
            eprintln!("Invalid string '{}', expected <string><comparator><version>", dep);
            return Err(XbpsUhelperError::InvalidDependencyString(dep.clone()));
        }
    }
    Ok(())
}

/// Get version constraint from dependencies
pub fn getpkgdepversion(deps: &[String]) -> Result<()> {
    for dep in deps {
        let dep_cstr = CString::new(dep.clone())?;
        let ver = unsafe { crate::xbps::xbps_pkgpattern_version(dep_cstr.as_ptr()) };
        if ver.is_null() {
            eprintln!("Invalid string '{}', expected <string><comparator><version>", dep);
            return Err(XbpsUhelperError::InvalidDependencyString(dep.clone()));
        }
        let ver_str = unsafe { std::ffi::CStr::from_ptr(ver).to_string_lossy().into_owned() };
        println!("{}", ver_str);
    }
    Ok(())
}

/// Get package name from pkgvers
pub fn getpkgname(pkgvers: &[String]) -> Result<()> {
    for pkgver in pkgvers {
        let mut pkgname = vec![0u8; 64];
        let pkgver_cstr = CString::new(pkgver.clone())?;
        
        if unsafe { crate::xbps::xbps_pkg_name(pkgname.as_mut_ptr() as *mut libc::c_char, 64, pkgver_cstr.as_ptr()) } {
            let name = String::from_utf8_lossy(&pkgname).trim_end_matches('\0').to_string();
            println!("{}", name);
        } else {
            eprintln!("Invalid string '{}', expected <string>-<version>_<revision>", pkgver);
            return Err(XbpsUhelperError::InvalidPackageString(pkgver.clone()));
        }
    }
    Ok(())
}

/// Get revision from pkgvers
pub fn getpkgrevision(pkgvers: &[String]) -> Result<()> {
    for pkgver in pkgvers {
        let pkgver_cstr = CString::new(pkgver.clone())?;
        let rev = unsafe { crate::xbps::xbps_pkg_revision(pkgver_cstr.as_ptr()) };
        if rev.is_null() {
            return Err(XbpsUhelperError::InvalidPackageString(pkgver.clone()));
        }
        let rev_str = unsafe { std::ffi::CStr::from_ptr(rev).to_string_lossy().into_owned() };
        println!("{}", rev_str);
    }
    Ok(())
}

/// Get version from pkgvers
pub fn getpkgversion(pkgvers: &[String]) -> Result<()> {
    for pkgver in pkgvers {
        let pkgver_cstr = CString::new(pkgver.clone())?;
        let ver = unsafe { crate::xbps::xbps_pkg_version(pkgver_cstr.as_ptr()) };
        if ver.is_null() {
            eprintln!("Invalid string '{}', expected <string>-<version>_<revision>", pkgver);
            return Err(XbpsUhelperError::InvalidPackageString(pkgver.clone()));
        }
        let ver_str = unsafe { std::ffi::CStr::from_ptr(ver).to_string_lossy().into_owned() };
        println!("{}", ver_str);
    }
    Ok(())
}

/// Get version from pkgver or dep
pub fn getversion(args: &[String]) -> Result<()> {
    for arg in args {
        let arg_cstr = CString::new(arg.clone())?;
        let ver = unsafe { crate::xbps::xbps_pkgpattern_version(arg_cstr.as_ptr()) };
        let ver = if ver.is_null() {
            unsafe { crate::xbps::xbps_pkg_version(arg_cstr.as_ptr()) }
        } else {
            ver
        };
        
        if ver.is_null() {
            eprintln!("Invalid string '{}', expected <string><comparator><version> or <string>-<version>_<revision>", arg);
            return Err(XbpsUhelperError::InvalidArgument(arg.clone()));
        }
        let ver_str = unsafe { std::ffi::CStr::from_ptr(ver).to_string_lossy().into_owned() };
        println!("{}", ver_str);
    }
    Ok(())
}

/// Match pkgver against dependency
pub fn pkgmatch(pkgver: String, dep: String, verbose: bool) -> Result<()> {
    let pkgver_cstr = CString::new(pkgver.clone())?;
    let dep_cstr = CString::new(dep.clone())?;
    let rv = unsafe { crate::xbps::xbps_pkgpattern_match(pkgver_cstr.as_ptr(), dep_cstr.as_ptr()) };
    
    if rv >= 0 {
        if verbose {
            eprintln!("{} {} {}", pkgver, if rv == 1 { "matches" } else { "does not match" }, dep);
        }
    } else if verbose {
        eprintln!("ERROR: {}: not a pattern", dep);
    }
    process::exit(rv);
}

/// Print version of installed real packages
pub fn real_version(handle: &mut Handle, pkgvers: &[String]) -> Result<()> {
    for pkgver in pkgvers {
        let dict = unsafe { crate::xbps::xbps_pkgdb_get_pkg(&mut handle.inner, CString::new(pkgver.clone())?.as_ptr()) };
        if dict.is_null() {
            eprintln!("Could not find package '{}'", pkgver);
            return Err(XbpsUhelperError::PackageNotFound(pkgver.clone()));
        }
        let pkgver_str = unsafe {
            let mut ver: *const libc::c_char = ptr::null_mut();
            crate::xbps::xbps_dictionary_get_cstring_nocopy(dict, CString::new("pkgver")?.as_ptr(), &mut ver);
            if ver.is_null() {
                return Err(XbpsUhelperError::Internal("missing pkgver".to_string()));
            }
            std::ffi::CStr::from_ptr(ver).to_string_lossy().into_owned()
        };
        let version = unsafe { crate::xbps::xbps_pkg_version(CString::new(pkgver_str)?.as_ptr()) };
        if version.is_null() {
            return Err(XbpsUhelperError::Internal("xbps_pkg_version returned null".to_string()));
        }
        println!("{}", unsafe { std::ffi::CStr::from_ptr(version).to_string_lossy().into_owned() });
    }
    Ok(())
}

/// Print version of installed packages
pub fn version(handle: &mut Handle, pkgvers: &[String]) -> Result<()> {
    for pkgver in pkgvers {
        let dict = unsafe { crate::xbps::xbps_pkgdb_get_pkg(&mut handle.inner, CString::new(pkgver.clone())?.as_ptr()) };
        let dict = if dict.is_null() {
            unsafe { crate::xbps::xbps_pkgdb_get_virtualpkg(&mut handle.inner, CString::new(pkgver.clone())?.as_ptr()) }
        } else {
            dict
        };
        
        if dict.is_null() {
            eprintln!("Could not find package '{}'", pkgver);
            return Err(XbpsUhelperError::PackageNotFound(pkgver.clone()));
        }
        
        let pkgver_str = unsafe {
            let mut ver: *const libc::c_char = ptr::null_mut();
            crate::xbps::xbps_dictionary_get_cstring_nocopy(dict, CString::new("pkgver")?.as_ptr(), &mut ver);
            if ver.is_null() {
                return Err(XbpsUhelperError::Internal("missing pkgver".to_string()));
            }
            std::ffi::CStr::from_ptr(ver).to_string_lossy().into_owned()
        };
        let version = unsafe { crate::xbps::xbps_pkg_version(CString::new(pkgver_str)?.as_ptr()) };
        if version.is_null() {
            return Err(XbpsUhelperError::Internal("xbps_pkg_version returned null".to_string()));
        }
        println!("{}", unsafe { std::ffi::CStr::from_ptr(version).to_string_lossy().into_owned() });
    }
    Ok(())
}

/// Print system directory
pub fn getsystemdir() -> Result<()> {
    println!("{}", crate::xbps::XBPS_SYSDEFCONF_PATH);
    Ok(())
}

/// Print SHA256 digests
pub fn digest(files: &[PathBuf]) -> Result<()> {
    for file in files {
        let mut sha256 = [0u8; 65];
        let file_cstr = CString::new(file.to_string_lossy().as_ref())?;
        if !unsafe { crate::xbps::xbps_file_sha256(sha256.as_mut_ptr() as *mut libc::c_char, 65, file_cstr.as_ptr()) } {
            eprintln!("couldn't get hash for {} ({})", file.display(), std::io::Error::last_os_error());
            return Err(XbpsUhelperError::Sha256Error(file.to_string_lossy().into_owned()));
        }
        let hash = unsafe { std::ffi::CStr::from_ptr(sha256.as_ptr() as *const libc::c_char) }.to_string_lossy().into_owned();
        println!("{}", hash);
    }
    Ok(())
}

/// Fetch files from URLs
pub fn fetch(handle: &mut Handle, urls: &[String]) -> Result<()> {
    for url in urls {
        let filename = fname(url);
        let url_cstr = CString::new(url.clone())?;
        let filename_cstr = CString::new(filename.clone())?;
        let rv = unsafe { crate::xbps::xbps_fetch_file_dest(&mut handle.inner, url_cstr.as_ptr(), filename_cstr.as_ptr(), CString::new("v")?.as_ptr()) };
        
        if rv == -1 {
            let err = unsafe { crate::xbps::xbps_fetch_error_string() };
            eprintln!("{}: {}", url, unsafe { std::ffi::CStr::from_ptr(err).to_string_lossy().into_owned() });
        } else if rv == 0 {
            println!("{}: file is identical with remote.", url);
        }
    }
    Ok(())
}

/// Extract filename from URL
fn fname(url: &str) -> String {
    if let Some(pos) = url.rfind('>') {
        return url[pos+1..].to_string();
    }
    if let Some(pos) = url.rfind('/') {
        return url[pos+1..].to_string();
    }
    url.to_string()
}

use std::process;