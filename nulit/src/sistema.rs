// Chamadas de sistema que o PID 1 faz direto, sem shell: mounts, hostname, loopback, kmsg.

use std::ffi::CString;
use std::io::Write;

pub fn c(s: &str) -> CString {
    CString::new(s).unwrap_or_else(|_| CString::new("?").unwrap())
}

pub fn errno() -> i32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
}

/// Escreve no log do kernel (aparece no dmesg com o tempo de boot) e no console se não houver kmsg.
pub fn log(msg: &str) {
    let linha = format!("<6>nulit: {msg}\n");
    match std::fs::OpenOptions::new().write(true).open("/dev/kmsg") {
        Ok(mut f) => {
            let _ = f.write_all(linha.as_bytes());
        }
        Err(_) => {
            let _ = std::io::stderr().write_all(&linha.as_bytes()[3..]);
        }
    }
}

pub fn montar(fonte: &str, alvo: &str, tipo: &str, flags: libc::c_ulong, dados: &str) -> bool {
    let _ = std::fs::create_dir_all(alvo);
    let (f, a, t, d) = (c(fonte), c(alvo), c(tipo), c(dados));
    let r = unsafe {
        libc::mount(
            f.as_ptr(),
            a.as_ptr(),
            t.as_ptr(),
            flags,
            if dados.is_empty() { std::ptr::null() } else { d.as_ptr() as *const libc::c_void },
        )
    };
    if r != 0 && errno() != libc::EBUSY {
        log(&format!("mount {alvo} ({tipo}) falhou: errno {}", errno()));
        return false;
    }
    true
}

fn montado(alvo: &str, mounts: &str) -> bool {
    mounts.lines().any(|l| l.split(' ').nth(1) == Some(alvo))
}

/// Estágio 1 inteiro: o que o runit faz com ~200 linhas de shell, aqui são syscalls.
pub fn estagio1(cfg: &crate::servico::Config) {
    let nosuid_nodev_noexec = libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC;
    montar("proc", "/proc", "proc", nosuid_nodev_noexec, "");
    let mounts = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    if !montado("/sys", &mounts) {
        montar("sysfs", "/sys", "sysfs", nosuid_nodev_noexec, "");
    }
    if !montado("/dev", &mounts) {
        montar("devtmpfs", "/dev", "devtmpfs", libc::MS_NOSUID, "mode=0755");
    }
    if !montado("/run", &mounts) {
        montar("tmpfs", "/run", "tmpfs", libc::MS_NOSUID | libc::MS_NODEV, "mode=0755,size=20%");
    }
    montar("devpts", "/dev/pts", "devpts", libc::MS_NOSUID | libc::MS_NOEXEC, "gid=5,mode=0620,ptmxmode=0666");
    montar("tmpfs", "/dev/shm", "tmpfs", libc::MS_NOSUID | libc::MS_NODEV, "mode=1777");
    if cfg.cgroup2 {
        montar("cgroup2", "/sys/fs/cgroup", "cgroup2", nosuid_nodev_noexec, "nsdelegate");
    }
    if cfg.raiz_rw {
        // remount rw da raiz (o kernel sobe ro pra o fsck poder rodar antes, se quiser)
        if !montar("", "/", "", libc::MS_REMOUNT, "") {
            log("raiz continua só leitura");
        }
    }
    if cfg.tmp_tmpfs && !montado("/tmp", &mounts) {
        montar("tmpfs", "/tmp", "tmpfs", libc::MS_NOSUID | libc::MS_NODEV, "mode=1777");
    }
    let _ = std::fs::create_dir_all("/run/nulit");
    if let Ok(h) = std::fs::read_to_string("/etc/hostname") {
        let h = h.trim();
        if !h.is_empty() {
            unsafe { libc::sethostname(h.as_ptr() as *const libc::c_char, h.len()) };
        }
    }
    loopback();
    unsafe { libc::reboot(libc::RB_DISABLE_CAD) }; // ctrl-alt-del vira SIGINT pra gente
}

/// `ip link set lo up` sem o ip.
fn loopback() {
    unsafe {
        let s = libc::socket(libc::AF_INET, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0);
        if s < 0 {
            return;
        }
        let mut ifr: libc::ifreq = std::mem::zeroed();
        ifr.ifr_name[0] = b'l' as libc::c_char;
        ifr.ifr_name[1] = b'o' as libc::c_char;
        if libc::ioctl(s, libc::SIOCGIFFLAGS as _, &mut ifr) == 0 {
            ifr.ifr_ifru.ifru_flags |= libc::IFF_UP as libc::c_short;
            libc::ioctl(s, libc::SIOCSIFFLAGS as _, &ifr);
        }
        libc::close(s);
    }
}

/// Desmonta tudo (na ordem inversa) e deixa a raiz só leitura.
pub fn desmontar_tudo() {
    let mounts = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    let alvos: Vec<&str> = mounts.lines().filter_map(|l| l.split(' ').nth(1)).collect();
    for a in alvos.iter().rev() {
        if *a == "/" || a.starts_with("/proc") || a.starts_with("/sys") || *a == "/dev" {
            continue;
        }
        let ca = c(a);
        unsafe {
            if libc::umount2(ca.as_ptr(), 0) != 0 {
                libc::umount2(ca.as_ptr(), libc::MNT_DETACH);
            }
        }
    }
    montar("", "/", "", libc::MS_REMOUNT | libc::MS_RDONLY, "");
}

/// Segundos desde o boot (CLOCK_BOOTTIME), em milissegundos.
pub fn agora_ms() -> u64 {
    let mut t: libc::timespec = unsafe { std::mem::zeroed() };
    unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut t) };
    t.tv_sec as u64 * 1000 + t.tv_nsec as u64 / 1_000_000
}

pub fn monotonico_ms() -> u64 {
    let mut t: libc::timespec = unsafe { std::mem::zeroed() };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t) };
    t.tv_sec as u64 * 1000 + t.tv_nsec as u64 / 1_000_000
}
