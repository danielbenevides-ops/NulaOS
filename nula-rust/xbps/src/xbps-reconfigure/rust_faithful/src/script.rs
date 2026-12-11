//! Port of lib/package_script.c (xbps_pkg_exec_script / xbps_pkg_exec_buffer)
//! and lib/external/fexec.c (xbps_file_exec).
//!
//! argv is exactly libxbps': <shell> <script> <ACTION> <pkgname> <version>
//! <update yes|no> <conf_file "no"> <native_arch>; cwd = rootdir.

use crate::pkgdb::Handle;
use crate::util::*;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::process::Command;

fn mkstemp_name(template_prefix: &str) -> String {
    const CH: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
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

/// package_script.c: xbps_pkg_exec_script()
pub fn pkg_exec_script(xhp: &Handle, pkgkey: &str, script: &str, action: &str, update: bool) -> i32 {
    let Some(d) = xhp.pkgd(pkgkey) else { return 0 };
    let data = match d.get(script) {
        Some(plist::Value::Data(b)) => b.clone(),
        Some(plist::Value::String(s)) => s.clone().into_bytes(),
        _ => return 0,
    };
    let pkgver = d.get("pkgver").and_then(|v| v.as_string()).unwrap_or("").to_string();
    pkg_exec_buffer(xhp, &data, &pkgver, action, update)
}

/// package_script.c: xbps_pkg_exec_buffer()
pub fn pkg_exec_buffer(xhp: &Handle, blob: &[u8], pkgver: &str, action: &str, update: bool) -> i32 {
    if xhp.target_arch.is_some() {
        xhp.dbg(&format!("{}: not executing {} install/remove action.\n", pkgver, action));
        return 0;
    }
    let host_root = xhp.rootdir == "/";
    // fpath: absolute under $TMPDIR for "/", else relative to rootdir (cwd).
    let fpath = if host_root {
        let tmpdir = std::env::var("TMPDIR").unwrap_or_else(|_| "/tmp".into());
        mkstemp_name(&format!("{}/.xbps-script-", tmpdir))
    } else {
        mkstemp_name(".xbps-script-")
    };
    // "chdir(rootdir)": we keep our own cwd and run the child in rootdir.
    if !std::path::Path::new(&xhp.rootdir).is_dir() {
        return ENOENT;
    }
    let disk_path = if host_root { fpath.clone() } else { format!("{}/{}", xhp.rootdir, fpath) };

    let rv = (|| {
        let mut f = match OpenOptions::new().write(true).create_new(true).open(&disk_path) {
            Ok(f) => f,
            Err(e) => {
                xhp.dbg(&format!("xbps_pkg_exec_buffer: mkstemp {}\n", strerror(io_errno(&e))));
                return io_errno(&e);
            }
        };
        if let Err(e) = f.write_all(blob) {
            xhp.dbg(&format!("xbps_pkg_exec_buffer: write {}\n", strerror(io_errno(&e))));
            return io_errno(&e);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = f.set_permissions(fs::Permissions::from_mode(0o750));
        }
        let _ = f.sync_data();
        drop(f);

        let pkgname = pkg_name(pkgver).expect("xbps_unreachable");
        let version = pkg_version(pkgver).expect("xbps_unreachable");
        let upd = if update { "yes" } else { "no" };
        let tail = [fpath.as_str(), action, pkgname.as_str(), version, upd, "no", xhp.native_arch.as_str()];

        match find_shell() {
            Some((shell, pre)) => {
                let mut argv: Vec<&str> = pre.iter().map(|s| s.as_str()).collect();
                argv.extend_from_slice(&tail);
                xhp.dbg(&format!("exec: {} {}\n", shell, argv.join(" ")));
                file_exec(xhp, &shell, &argv)
            }
            None => {
                // No POSIX shell on this host: report what libxbps would run.
                println!(
                    "[xbps-reconfigure] no /bin/sh available; would run (cwd={}): /bin/sh {}",
                    xhp.rootdir,
                    tail.join(" ")
                );
                0
            }
        }
    })();

    let _ = fs::remove_file(&disk_path);
    rv
}

/// Shell search. Unix: libxbps order (/bin/sh, /bin/dash, /bin/bash,
/// busybox sh). Windows: $XBPS_RECONFIGURE_SH, sh.exe on PATH, Git for Windows.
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

/// fexec.c: pfcexec() — fork/exec/wait; chroot into rootdir when euid==0
/// and rootdir/bin/sh exists (Unix only). Returns exit status, -1 on signal.
fn file_exec(xhp: &Handle, file: &str, args: &[&str]) -> i32 {
    let mut cmd = Command::new(file);
    cmd.args(args).current_dir(&xhp.rootdir);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let root = xhp.rootdir.clone();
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
            None => -1,
        },
        Err(e) => io_errno(&e),
    }
}
