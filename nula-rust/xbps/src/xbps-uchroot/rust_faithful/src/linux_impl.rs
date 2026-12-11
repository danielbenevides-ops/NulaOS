//! Linux-specific implementation for xbps-uchroot

#[cfg(target_os = "linux")]
mod imp {
    use nix::mount::{mount, MsFlags};
    use nix::unistd::{chdir, chroot, execvp, Gid, Uid};
    use nix::sys::wait::{waitpid, WaitStatus};
    use std::ffi::CString;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process;

    use crate::error::{Result, XbpsUchrootError};
    use crate::cli::BindMount;

    static mut TMPDIR: Option<String> = None;
    static mut OVERLAYFS_ON_TMPFS: bool = false;

    pub fn run_uchroot(
        chroot_dir: &PathBuf,
        cmd: &str,
        cmd_args: &[String],
        bind_ro: &[String],
        bind_rw: &[String],
        overlayfs: bool,
        tmpfs: bool,
        tmpfs_opts: Option<String>,
    ) -> Result<()> {
        // C: getresuid()/getresgid(); only the real ids are used.
        let ruid = Uid::current();
        let mut rgid = Gid::current();
        if rgid.as_raw() == 0 {
            rgid = Gid::from_raw(ruid.as_raw());
        }

        // Create tempdir if overlayfs is requested
        let (tmpdir, overlayfs_on_tmpfs) = if overlayfs {
            // C: mkdtemp("<chrootdir>.XXXXXXXXXX") -> sibling of the chroot dir
            let parent = chroot_dir.parent().unwrap_or_else(|| Path::new("/"));
            let tmpdir = tempfile::Builder::new()
                .prefix(&format!("{}.", chroot_dir.file_name().unwrap().to_string_lossy()))
                .rand_bytes(10)
                .tempdir_in(parent)
                .map_err(|e| XbpsUchrootError::MountError(format!("failed to create tmpdir: {}", e)))?;
            
            let path = tmpdir.path().to_path_buf();
            fs::create_dir_all(&path).map_err(|e| XbpsUchrootError::MountError(format!("failed to create tmpdir: {}", e)))?;
            
            // We need to keep the tempdir alive, so we leak it
            let path_str = path.to_string_lossy().to_string();
            std::mem::forget(tmpdir);
            
            // chown the tempdir
            nix::unistd::chown(&path, Some(ruid), Some(rgid))
                .map_err(|e| XbpsUchrootError::MountError(format!("chown tmpdir: {}", e)))?;
            
            (Some(path_str), tmpfs)
        } else {
            (None, false)
        };
        let _ = overlayfs_on_tmpfs;

        unsafe {
            TMPDIR = tmpdir.clone();
            OVERLAYFS_ON_TMPFS = tmpfs;
        }

        // Setup signal handlers to clean up the temporary masterdir (C: only with -O)
        if overlayfs {
            setup_signal_handlers()?;
        }

        // C: clone(2) with new mount/ipc/uts/pid namespaces; if that fails
        // (e.g. inside a container) retry with no new namespaces.
        let clone_flags: libc::c_long = (libc::SIGCHLD
            | libc::CLONE_NEWNS
            | libc::CLONE_NEWIPC
            | libc::CLONE_NEWUTS
            | libc::CLONE_NEWPID) as libc::c_long;
        let container_flags: libc::c_long = libc::SIGCHLD as libc::c_long;

        // Safety: raw clone(2) without CLONE_VM behaves like fork(2).
        let mut child = unsafe { libc::syscall(libc::SYS_clone, clone_flags, 0 as libc::c_long) };
        if child == -1 {
            child = unsafe { libc::syscall(libc::SYS_clone, container_flags, 0 as libc::c_long) };
        }

        match child {
            -1 => Err(XbpsUchrootError::NamespaceError(format!("clone: {}", std::io::Error::last_os_error()))),
            0 => {
                // Child process: never returns on success (execvp).
                if let Err(e) = child_process(chroot_dir, cmd, cmd_args, bind_ro, bind_rw, overlayfs, overlayfs_on_tmpfs, tmpfs_opts.as_deref(), ruid, rgid) {
                    eprintln!("ERROR: {}", e);
                }
                unsafe { libc::_exit(1) }
            }
            pid => {
                let child = nix::unistd::Pid::from_raw(pid as libc::pid_t);
                // Parent process - wait for child
                loop {
                    match waitpid(child, None) {
                        Ok(WaitStatus::Exited(_, status)) => {
                            if let Some(tmpdir) = &tmpdir {
                                if !overlayfs_on_tmpfs {
                                    cleanup_overlayfs(tmpdir)?;
                                } else {
                                    // For tmpfs, just remove the directory
                                    let _ = fs::remove_dir_all(tmpdir);
                                }
                            }
                            process::exit(status);
                        }
                        Ok(WaitStatus::Signaled(_, _, _)) => {
                            // C: !WIFEXITED -> cleanup and return -1
                            if let Some(tmpdir) = &tmpdir {
                                if !overlayfs_on_tmpfs {
                                    cleanup_overlayfs(tmpdir)?;
                                } else {
                                    let _ = fs::remove_dir(tmpdir);
                                }
                            }
                            process::exit(255);
                        }
                        Err(nix::Error::EINTR) => continue,
                        Err(e) => return Err(XbpsUchrootError::WaitError(format!("waitpid: {}", e))),
                        _ => continue,
                    }
                }
            }
        }
    }

    fn setup_signal_handlers() -> Result<()> {
        // C: memset(&sa, 0); sa.sa_handler = sighandler_cleanup; sigaction(...)
        for sig in [libc::SIGINT, libc::SIGTERM, libc::SIGQUIT] {
            unsafe {
                let mut sa: libc::sigaction = std::mem::zeroed();
                sa.sa_sigaction = sighandler_cleanup as extern "C" fn(i32) as libc::sighandler_t;
                if libc::sigaction(sig, &sa, std::ptr::null_mut()) == -1 {
                    return Err(XbpsUchrootError::NamespaceError(format!(
                        "sigaction {}: {}", sig, std::io::Error::last_os_error())));
                }
            }
        }
        Ok(())
    }

    extern "C" fn sighandler_cleanup(signum: i32) {
        unsafe {
            if let Some(tmpdir) = &*std::ptr::addr_of!(TMPDIR) {
                if !OVERLAYFS_ON_TMPFS {
                    let _ = cleanup_overlayfs(tmpdir);
                } else {
                    let _ = fs::remove_dir(tmpdir);
                }
            }
        }
        unsafe { libc::_exit(signum) }
    }

    fn cleanup_overlayfs(tmpdir: &str) -> Result<()> {
        // Recursively remove the temporary dir
        fn walk_dir(path: &std::path::Path) -> Result<()> {
            if path.is_dir() {
                for entry in fs::read_dir(path)? {
                    let entry = entry?;
                    let path = entry.path();
                    if path.is_dir() {
                        walk_dir(&path)?;
                        fs::remove_dir(&path)?;
                    } else {
                        fs::remove_file(&path)?;
                    }
                }
            }
            Ok(())
        }

        walk_dir(std::path::Path::new(tmpdir))?;
        fs::remove_dir(tmpdir)?;
        Ok(())
    }

    fn child_process(
        chroot_dir: &PathBuf,
        cmd: &str,
        cmd_args: &[String],
        bind_ro: &[String],
        bind_rw: &[String],
        overlayfs: bool,
        overlayfs_on_tmpfs: bool,
        tmpfs_opts: Option<&str>,
        ruid: nix::unistd::Uid,
        rgid: nix::unistd::Gid,
    ) -> Result<()> {
        // Restrict privileges
        // SECBIT_NOROOT | SECBIT_NOROOT_LOCKED (linux/securebits.h)
        const SECBIT_NOROOT: libc::c_ulong = 1 << 0;
        const SECBIT_NOROOT_LOCKED: libc::c_ulong = 1 << 1;
        unsafe {
            if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1 as libc::c_ulong, 0 as libc::c_ulong, 0 as libc::c_ulong, 0 as libc::c_ulong) == -1
                && std::io::Error::last_os_error().raw_os_error() != Some(libc::EINVAL)
            {
                return Err(XbpsUchrootError::NamespaceError(format!(
                    "prctl PR_SET_NO_NEW_PRIVS: {}", std::io::Error::last_os_error())));
            }
            if libc::prctl(libc::PR_SET_SECUREBITS, SECBIT_NOROOT | SECBIT_NOROOT_LOCKED, 0 as libc::c_ulong, 0 as libc::c_ulong, 0 as libc::c_ulong) == -1 {
                return Err(XbpsUchrootError::NamespaceError(format!(
                    "prctl PR_SET_SECUREBITS: {}", std::io::Error::last_os_error())));
            }
        }

        // Mount / as private
        mount(
            None::<&str>,
            "/",
            Some("none"),
            MsFlags::MS_PRIVATE | MsFlags::MS_REC,
            None::<&str>,
        ).map_err(|e| XbpsUchrootError::MountError(format!("Failed to mount / private: {}", e)))?;

        // Setup overlayfs if requested
        let chroot_dir = if overlayfs {
            setup_overlayfs(chroot_dir, ruid, rgid, overlayfs_on_tmpfs, tmpfs_opts)?
        } else {
            chroot_dir.to_path_buf()
        };

        // Mount /proc
        let proc_mount = chroot_dir.join("proc");
        fs::create_dir_all(&proc_mount)?;
        if mount(Some("proc"), &proc_mount, Some("proc"), MsFlags::MS_MGC_VAL | MsFlags::MS_PRIVATE | MsFlags::MS_RDONLY, None::<&str>).is_err() {
            // Try bind mount
            add_bind_mount(&chroot_dir, "/proc", "/proc", true)?;
        }

        // Bind mount /sys, /dev (ro) and /dev/shm (rw)
        add_bind_mount(&chroot_dir, "/sys", "/sys", true)?;
        add_bind_mount(&chroot_dir, "/dev", "/dev", true)?;
        add_bind_mount(&chroot_dir, "/dev/shm", "/dev/shm", false)?;

        // Bind mount user-specified directories
        for bm in bind_ro {
            if let Some(mount) = parse_bind_mount(bm, true) {
                bind_mount(&chroot_dir, &mount.src, &mount.dest)?;
                if mount.ro {
                    remount_rdonly(&chroot_dir, &mount.src, &mount.dest)?;
                }
            }
        }
        
        for bm in bind_rw {
            if let Some(mount) = parse_bind_mount(bm, false) {
                bind_mount(&chroot_dir, &mount.src, &mount.dest)?;
            }
        }

        // Change to chroot directory
        chdir(&chroot_dir).map_err(|e| XbpsUchrootError::ChrootError(format!("chdir to {}: {}", chroot_dir.display(), e)))?;

        // Mount devpts
        let dev_pts = chroot_dir.join("dev/pts");
        fs::create_dir_all(&dev_pts)?;
        mount(
            Some("devpts"),
            &dev_pts,
            Some("devpts"),
            MsFlags::MS_NOSUID | MsFlags::MS_NOEXEC,
            Some("newinstance,ptmxmode=0666,mode=620"),
        ).map_err(|e| XbpsUchrootError::MountError(format!("Failed to mount /dev/pts: {}", e)))?;

        // Bind mount chroot_dir to itself
        mount(
            Some("."),
            ".",
            None::<&str>,
            MsFlags::MS_BIND | MsFlags::MS_PRIVATE,
            None::<&str>,
        ).map_err(|e| XbpsUchrootError::MountError(format!("Failed to bind mount {}: {}", chroot_dir.display(), e)))?;

        // Move chroot_dir to / and chroot (C ignores the result of this mount)
        let _ = mount(
            Some(chroot_dir.as_path()),
            "/",
            None::<&str>,
            MsFlags::MS_MOVE,
            None::<&str>,
        );

        chroot(".").map_err(|e| XbpsUchrootError::ChrootError(format!("Failed to chroot to {}: {}", chroot_dir.display(), e)))?;

        // Switch back to original uid/gid
        nix::unistd::setgid(rgid).map_err(|e| XbpsUchrootError::ChrootError(format!("setgid: {}", e)))?;
        nix::unistd::setuid(ruid).map_err(|e| XbpsUchrootError::ChrootError(format!("setuid: {}", e)))?;

        // Execute command
        let cmd_cstr = CString::new(cmd)?;
        let args_cstr: Vec<CString> = std::iter::once(cmd_cstr.clone())
            .chain(cmd_args.iter().map(|a| CString::new(a.as_str()).unwrap()))
            .collect();

        let err = match execvp(&cmd_cstr, &args_cstr) {
            Err(e) => e,
            Ok(never) => match never {},
        };
        Err(XbpsUchrootError::ExecError(format!("Failed to execute command {}: {}", cmd, err)))
    }

    fn setup_overlayfs(
        chroot_dir: &PathBuf,
        ruid: nix::unistd::Uid,
        rgid: nix::unistd::Gid,
        tmpfs: bool,
        tmpfs_opts: Option<&str>,
    ) -> Result<PathBuf> {
        let tmpdir = unsafe { (*std::ptr::addr_of!(TMPDIR)).clone() }.unwrap();
        let tmpdir = tmpdir.as_str();
        
        if tmpfs {
            // Mount tmpfs on tmpdir
            mount(
                Some("tmpfs"),
                tmpdir,
                Some("tmpfs"),
                MsFlags::empty(),
                tmpfs_opts,
            ).map_err(|e| XbpsUchrootError::MountError(format!("failed to mount tmpfs on {}: {}", tmpdir, e)))?;
        }

        // Create upperdir, workdir, newchrootdir
        let upperdir = PathBuf::from(tmpdir).join("upperdir");
        fs::create_dir_all(&upperdir)?;
        
        let workdir = PathBuf::from(tmpdir).join("workdir");
        fs::create_dir_all(&workdir)?;
        
        let newchrootdir = PathBuf::from(tmpdir).join("masterdir");
        fs::create_dir_all(&newchrootdir)?;

        let mopts = format!("upperdir={},lowerdir={},workdir={}", 
            upperdir.display(), chroot_dir.display(), workdir.display());

        mount(
            Some(chroot_dir.to_str().unwrap()),
            &newchrootdir,
            Some("overlay"),
            MsFlags::empty(),
            Some(mopts.as_str()),
        ).map_err(|e| XbpsUchrootError::MountError(format!("failed to mount overlayfs on {}: {}", newchrootdir.display(), e)))?;

        nix::unistd::chown(&upperdir, Some(ruid), Some(rgid))?;
        nix::unistd::chown(&workdir, Some(ruid), Some(rgid))?;
        nix::unistd::chown(&newchrootdir, Some(ruid), Some(rgid))?;

        Ok(newchrootdir)
    }

    fn parse_bind_mount(s: &str, ro: bool) -> Option<BindMount> {
        let parts: Vec<&str> = s.splitn(2, ':').collect();
        if parts.len() == 2 && !parts[0].is_empty() && !parts[1].is_empty() {
            Some(BindMount {
                src: parts[0].to_string(),
                dest: parts[1].to_string(),
                ro,
            })
        } else {
            None
        }
    }

    fn bind_mount(chroot_dir: &PathBuf, src: &str, dest: &str) -> Result<()> {
        let mount_dest = chroot_dir.join(dest.trim_start_matches('/'));

        if !mount_dest.exists() {
            fs::create_dir_all(&mount_dest)
                .map_err(|e| XbpsUchrootError::MountError(format!("Failed to create mount point {}: {}", mount_dest.display(), e)))?;
        }

        chdir(src).map_err(|e| XbpsUchrootError::MountError(format!("chdir to {}: {}", src, e)))?;

        mount(
            Some("."),
            &mount_dest,
            None::<&str>,
            MsFlags::MS_BIND | MsFlags::MS_PRIVATE,
            None::<&str>,
        ).map_err(|e| XbpsUchrootError::MountError(format!("Failed to bind mount {} at {}: {}", src, mount_dest.display(), e)))?;

        Ok(())
    }

    fn remount_rdonly(chroot_dir: &PathBuf, src: &str, dest: &str) -> Result<()> {
        let mount_dest = chroot_dir.join(dest.trim_start_matches('/'));

        chdir(src).map_err(|e| XbpsUchrootError::MountError(format!("chdir to {}: {}", src, e)))?;

        mount(
            Some("."),
            &mount_dest,
            None::<&str>,
            MsFlags::MS_REMOUNT | MsFlags::MS_BIND | MsFlags::MS_RDONLY,
            None::<&str>,
        ).map_err(|e| XbpsUchrootError::MountError(format!("Failed to remount read-only {} at {}: {}", src, mount_dest.display(), e)))?;

        Ok(())
    }

    fn add_bind_mount(chroot_dir: &PathBuf, src: &str, dest: &str, ro: bool) -> Result<()> {
        bind_mount(chroot_dir, src, dest)?;
        if ro {
            remount_rdonly(chroot_dir, src, dest)?;
        }
        Ok(())
    }
}

#[cfg(target_os = "linux")]
pub use imp::run_uchroot;

#[cfg(not(target_os = "linux"))]
pub fn run_uchroot(
    _chroot_dir: &std::path::PathBuf,
    _cmd: &str,
    _cmd_args: &[String],
    _bind_ro: &[String],
    _bind_rw: &[String],
    _overlayfs: bool,
    _tmpfs: bool,
    _tmpfs_opts: Option<String>,
) -> crate::error::Result<()> {
    Err(crate::error::XbpsUchrootError::UnsupportedPlatform(
        "xbps-uchroot requires Linux with namespace support".to_string()
    ))
}