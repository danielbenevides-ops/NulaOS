//! Package script execution for xbps-install
//!
//! This module handles running pre/post install/remove scripts from packages,
//! following the xbps-reconfigure pattern.

use crate::xbps::Handle;
use crate::error::Result;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

/// Script actions
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptAction {
    PreInstall,
    PostInstall,
    PreRemove,
    PostRemove,
    PreUpdate,
    PostUpdate,
    Configure,
}

impl ScriptAction {
    pub fn as_str(&self) -> &'static str {
        match self {
            ScriptAction::PreInstall => "pre-install",
            ScriptAction::PostInstall => "post-install",
            ScriptAction::PreRemove => "pre-remove",
            ScriptAction::PostRemove => "post-remove",
            ScriptAction::PreUpdate => "pre-update",
            ScriptAction::PostUpdate => "post-update",
            ScriptAction::Configure => "configure",
        }
    }
}

/// Run a package script
pub fn run_script(handle: &mut Handle, pkgver: &str, action: &str, update: bool) -> Result<i32> {
    let pkgkey = handle.pkgdb_get_pkg(pkgver)
        .ok_or_else(|| crate::error::XbpsInstallError::PackageNotFound(pkgver.into()))?;
    
    let rv = pkg_exec_script(handle, &pkgkey, action, update);
    Ok(rv)
}

/// Execute a script from the package database
fn pkg_exec_script(handle: &Handle, pkgkey: &str, action: &str, update: bool) -> i32 {
    let Some(pkg_dict) = handle.pkgd(pkgkey) else { return 0 };
    
    // Get script data from package dictionary
    let script_data = match pkg_dict.get(action) {
        Some(plist::Value::Data(b)) => b.clone(),
        Some(plist::Value::String(s)) => s.clone().into_bytes(),
        _ => return 0, // No script
    };
    
    // Get pkgver from the package dictionary
    let pkgver = pkg_dict.get("pkgver").and_then(|v| v.as_string()).unwrap_or("");
    
    pkg_exec_buffer(handle, &script_data, pkgver, action, update)
}

/// Execute a script buffer
pub(crate) fn pkg_exec_buffer(handle: &Handle, blob: &[u8], pkgver: &str, action: &str, update: bool) -> i32 {
    // Skip if cross-compiling (target_arch is set)
    if handle.target_arch.is_some() {
        handle.dbg(&format!("{}: not executing {} action.\n", pkgver, action));
        return 0;
    }
    
    let host_root = handle.rootdir == "/";
    
    // Create temporary script file
    let script_path = if host_root {
        let tmpdir = std::env::var("TMPDIR").unwrap_or_else(|_| "/tmp".into());
        mkstemp_name(&format!("{}/.xbps-script-", tmpdir))
    } else {
        mkstemp_name(".xbps-script-")
    };
    
    // Full path on disk
    let disk_path = if host_root { 
        script_path.clone() 
    } else { 
        format!("{}/{}", handle.rootdir, script_path) 
    };
    
    let rv = (|| {
        // Write script to temporary file
        let mut f = match OpenOptions::new().write(true).create_new(true).open(&disk_path) {
            Ok(f) => f,
            Err(e) => {
                handle.dbg(&format!("pkg_exec_buffer: mkstemp {}\n", strerror(io_errno(&e))));
                return io_errno(&e);
            }
        };
        
        if let Err(e) = f.write_all(blob) {
            handle.dbg(&format!("pkg_exec_buffer: write {}\n", strerror(io_errno(&e))));
            return io_errno(&e);
        }
        
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = f.set_permissions(fs::Permissions::from_mode(0o750));
        }
        
        let _ = f.sync_data();
        drop(f);
        
        // Prepare arguments: <script> <ACTION> <pkgname> <version> <update> <conf_file> <native_arch>
        let pkgname = pkg_name(pkgver).expect("xbps_unreachable");
        let version = pkg_version(pkgver).expect("xbps_unreachable");
        let upd = if update { "yes" } else { "no" };
        let conf_file = "no"; // We don't handle conffiles in this simplified version
        
        let args = [
            script_path.as_str(),
            action,
            pkgname.as_str(),
            version,
            upd,
            conf_file,
            handle.native_arch.as_str(),
        ];
        
        // Find and execute shell
        match find_shell() {
            Some((shell, pre_args)) => {
                let mut argv: Vec<&str> = pre_args.iter().map(|s| s.as_str()).collect();
                argv.extend_from_slice(&args);
                handle.dbg(&format!("exec: {} {}\n", shell, argv.join(" ")));
                file_exec(handle, &shell, &argv)
            }
            None => {
                // No shell available
                println!(
                    "[xbps-install] no /bin/sh available; would run (cwd={}): /bin/sh {}",
                    handle.rootdir,
                    args.join(" ")
                );
                0
            }
        }
    })();
    
    // Clean up temporary file
    let _ = fs::remove_file(&disk_path);
    rv
}

/// Generate a unique temporary file name
fn mkstemp_name(template_prefix: &str) -> String {
    const CH: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
        ^ ((std::process::id() as u64) << 32);
    let mut s = String::from(template_prefix);
    for _ in 0..6 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        s.push(CH[((seed >> 33) % CH.len() as u64) as usize] as char);
    }
    s
}

/// Find a suitable shell
fn find_shell() -> Option<(String, Vec<String>)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let x_ok = |p: &str| {
            fs::metadata(p).map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0).unwrap_or(false)
        };
        for s in ["/bin/sh", "/bin/dash", "/bin/bash"] {
            if x_ok(s) {
                return Some((s.into(), vec![]));
            }
        }
        for s in ["/bin/busybox", "/bin/busybox.static"] {
            if x_ok(s) {
                return Some((s.into(), vec!["sh".into()]));
            }
        }
        None
    }
    #[cfg(not(unix))]
    {
        if let Ok(s) = std::env::var("XBPS_RECONFIGURE_SH") {
            if s.is_empty() || s == "none" {
                return None;
            }
            return Some((s, vec![]));
        }
        if let Some(path) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path) {
                let c = dir.join("sh.exe");
                if c.is_file() {
                    return Some((c.to_string_lossy().into_owned(), vec![]));
                }
            }
        }
        for c in [r"C:\Program Files\Git\bin\sh.exe", r"C:\Program Files\Git\usr\bin\sh.exe"] {
            if std::path::Path::new(c).is_file() {
                return Some((c.into(), vec![]));
            }
        }
        None
    }
}

/// Execute a file with arguments
fn file_exec(handle: &Handle, file: &str, args: &[&str]) -> i32 {
    let mut cmd = Command::new(file);
    cmd.args(args).current_dir(&handle.rootdir);
    
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let root = handle.rootdir.clone();
        let do_chroot = root != "/"
            && unsafe { libc::geteuid() } == 0
            && std::path::Path::new(&root).join("bin/sh").exists();
        unsafe {
            cmd.pre_exec(move || {
                if do_chroot {
                    std::os::unix::fs::chroot(&root)?;
                    std::env::set_current_dir("/")?;
                }
                libc::umask(0o022);
                Ok(())
            });
        }
    }
    
    match cmd.status() {
        Ok(st) => match st.code() {
            Some(c) => c,
            None => -1, // Terminated by signal
        },
        Err(e) => io_errno(&e),
    }
}

/// Map io::Error to errno
fn io_errno(e: &std::io::Error) -> i32 {
    #[cfg(unix)]
    if let Some(r) = e.raw_os_error() {
        return r;
    }
    match e.kind() {
        std::io::ErrorKind::NotFound => 2,      // ENOENT
        std::io::ErrorKind::PermissionDenied => 13, // EACCES
        std::io::ErrorKind::AlreadyExists => 17,    // EEXIST
        std::io::ErrorKind::InvalidInput | std::io::ErrorKind::InvalidData => 22, // EINVAL
        std::io::ErrorKind::NotADirectory => 20,    // ENOTDIR
        std::io::ErrorKind::IsADirectory => 21,     // EISDIR
        std::io::ErrorKind::WouldBlock => 11,       // EWOULDBLOCK
        std::io::ErrorKind::OutOfMemory => 12,      // ENOMEM
        _ => 5, // EIO
    }
}

/// strerror equivalent
fn strerror(e: i32) -> &'static str {
    match e {
        0 => "Success",
        2 => "No such file or directory",
        5 => "Input/output error",
        11 => "Resource temporarily unavailable",
        12 => "Out of memory",
        13 => "Permission denied",
        17 => "File exists",
        20 => "Not a directory",
        21 => "Is a directory",
        22 => "Invalid argument",
        34 => "Result not representable",
        40 => "Symbolic link loop",
        _ => "Unknown error",
    }
}

/// Extract pkgname from pkgver
fn pkg_name(pkgver: &str) -> Option<String> {
    let dash = pkgver.rfind('-')?;
    let p = &pkgver.as_bytes()[dash..];
    let mut valid = false;
    for i in 1..p.len() {
        if p[i] == b'_' {
            break;
        }
        if p[i].is_ascii_digit() {
            if let Some(r) = pkgver[dash + i + 1..].find('_') {
                valid = is_revision(&pkgver[dash + i + 1 + r + 1..]);
                break;
            }
        }
    }
    if !valid {
        return None;
    }
    Some(pkgver[..dash].to_string())
}

fn is_revision(s: &str) -> bool {
    if s.is_empty() { return false; }
    s.bytes().all(|b| b.is_ascii_digit() || b == b'_')
}

/// Extract version from pkgver
fn pkg_version(pkgver: &str) -> Option<&str> {
    let dash = pkgver.rfind('-')?;
    let p = &pkgver[dash + 1..];
    let b = p.as_bytes();
    for i in 0..b.len() {
        if b[i] == b'_' {
            break;
        }
        if b[i].is_ascii_digit() {
            if let Some(r) = p[i + 1..].find('_') {
                if !is_revision(&p[i + 1 + r + 1..]) {
                    break;
                }
                return Some(p);
            }
        }
    }
    None
}

/// Run multiple scripts in sequence
pub fn run_scripts(handle: &mut Handle, pkgver: &str, actions: &[ScriptAction], update: bool) -> Result<()> {
    for action in actions {
        let rv = run_script(handle, pkgver, action.as_str(), update)?;
        if rv != 0 {
            return Err(crate::error::XbpsInstallError::Internal(
                format!("Script {} failed with exit code {}", action.as_str(), rv)
            ));
        }
    }
    Ok(())
}

/// Run install scripts (pre-install, post-install)
pub fn run_install_scripts(handle: &mut Handle, pkgver: &str, update: bool) -> Result<()> {
    run_scripts(handle, pkgver, &[
        ScriptAction::PreInstall,
        ScriptAction::PostInstall,
    ], update)
}

/// Run remove scripts (pre-remove, post-remove)
pub fn run_remove_scripts(handle: &mut Handle, pkgver: &str, update: bool) -> Result<()> {
    run_scripts(handle, pkgver, &[
        ScriptAction::PreRemove,
        ScriptAction::PostRemove,
    ], update)
}

/// Run update scripts (pre-remove old, pre-install new, post-install new)
pub fn run_update_scripts(handle: &mut Handle, old_pkgver: &str, new_pkgver: &str) -> Result<()> {
    // Pre-remove for old version
    run_script(handle, old_pkgver, "pre-remove", true)?;
    
    // Pre-install for new version
    run_script(handle, new_pkgver, "pre-install", true)?;
    
    // Post-install for new version
    run_script(handle, new_pkgver, "post-install", true)?;
    
    // Post-remove for old version
    run_script(handle, old_pkgver, "post-remove", true)?;
    
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_script_action() {
        assert_eq!(ScriptAction::PreInstall.as_str(), "pre-install");
        assert_eq!(ScriptAction::PostInstall.as_str(), "post-install");
        assert_eq!(ScriptAction::PreRemove.as_str(), "pre-remove");
        assert_eq!(ScriptAction::PostRemove.as_str(), "post-remove");
    }
    
    #[test]
    fn test_pkg_name() {
        assert_eq!(pkg_name("foo-1.0_1"), Some("foo".to_string()));
        assert_eq!(pkg_name("foo-bar-1.0_1"), Some("foo-bar".to_string()));
        assert_eq!(pkg_name("foo"), None);
    }
    
    #[test]
    fn test_pkg_version() {
        assert_eq!(pkg_version("foo-1.0_1"), Some("1.0_1"));
        assert_eq!(pkg_version("foo-1.0.0_1"), Some("1.0.0_1"));
        assert_eq!(pkg_version("foo"), None);
    }
    
    #[test]
    fn test_mkstemp_name() {
        let name1 = mkstemp_name(".xbps-script-");
        let name2 = mkstemp_name(".xbps-script-");
        assert!(name1.starts_with(".xbps-script-"));
        assert!(name2.starts_with(".xbps-script-"));
        assert_ne!(name1, name2);
    }
}