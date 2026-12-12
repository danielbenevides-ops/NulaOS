// Reinício por kexec: o `reboot` do Nula pula a placa-mãe. O kernel novo é carregado na memória
// (kexec_file_load, sem precisar do kexec-tools) e o atual pula direto pra ele, sem POST, sem
// firmware, sem gerenciador de boot.
//
// Proteção: cada reinício por kexec deixa uma marca em /var/lib/nulit/kexec-pendente e acrescenta
// `nula.kexec=1` na linha do kernel. O boot seguinte só apaga a marca depois de ver a placa de vídeo
// de pé. Se a GPU não voltar no prazo, ou se a máquina tiver de ser religada no botão (o boot
// seguinte vem sem `nula.kexec=1` e a marca ainda está lá), o kexec é desligado sozinho e o Nula
// volta a reiniciar pela placa. `nulit kexec ligar` religa.
//
// /etc/nulit/reinicio.conf (tudo opcional):
//   modo = kexec | placa          padrão kexec
//   kernel = auto | /boot/vmlinuz-X   auto = o mais novo em /boot
//   initrd = auto | nenhum | /caminho
//   linha = atual | <linha do kernel>  atual = a de /proc/cmdline
//   conferir_gpu = sim | nao      padrão sim
//   prazo_gpu_s = 30
//   se_gpu_falhar = reiniciar | avisar   padrão reiniciar (desliga o kexec e reinicia pela placa)
//   carregar_cedo = nao | sim     sim = já deixa o kernel carregado depois do boot (o reboot fica
//                                 mais curto; custa a RAM do kernel + initramfs, ~20–40 MB)

use crate::sistema::{c, errno, log};
use std::path::Path;

pub const CONF: &str = "/etc/nulit/reinicio.conf";
pub const PENDENTE: &str = "/var/lib/nulit/kexec-pendente";
pub const DESLIGADO: &str = "/var/lib/nulit/kexec-desligado";
pub const PELA_PLACA: &str = "/run/nulit/pela-placa";
const CARREGADO: &str = "/run/nulit/kexec-carregado";
pub const INICIO_REBOOT: &str = "/var/lib/nulit/reboot-em";
const MARCA_LINHA: &str = "nula.kexec=1";
const KEXEC_FILE_NO_INITRAMFS: libc::c_ulong = 0x4;
const LINUX_REBOOT_CMD_KEXEC: libc::c_int = 0x4558_4543;

pub struct Conf {
    pub modo_kexec: bool,
    pub kernel: String,
    pub initrd: String,
    pub linha: String,
    pub conferir_gpu: bool,
    pub prazo_gpu_s: u64,
    pub reiniciar_se_falhar: bool,
    pub carregar_cedo: bool,
}

pub fn ler_conf() -> Conf {
    let mut k = Conf {
        modo_kexec: true,
        kernel: "auto".into(),
        initrd: "auto".into(),
        linha: "atual".into(),
        conferir_gpu: true,
        prazo_gpu_s: 30,
        reiniciar_se_falhar: true,
        carregar_cedo: false,
    };
    let t = std::fs::read_to_string(CONF).unwrap_or_default();
    for l in t.lines() {
        let l = l.split('#').next().unwrap_or("").trim();
        let Some((ch, v)) = l.split_once('=') else { continue };
        let (ch, v) = (ch.trim(), v.trim().trim_matches('"'));
        match ch {
            "modo" => k.modo_kexec = v != "placa",
            "kernel" => k.kernel = v.into(),
            "initrd" => k.initrd = v.into(),
            "linha" => k.linha = v.into(),
            "conferir_gpu" => k.conferir_gpu = v != "nao",
            "prazo_gpu_s" => k.prazo_gpu_s = v.parse().unwrap_or(30),
            "se_gpu_falhar" => k.reiniciar_se_falhar = v != "avisar",
            "carregar_cedo" => k.carregar_cedo = v == "sim",
            _ => {}
        }
    }
    k
}

/// "6.12.5_1" -> [6, 12, 5, 1] pra comparar versões de kernel.
fn chave_versao(v: &str) -> Vec<u64> {
    v.split(|ch: char| !ch.is_ascii_digit()).filter(|s| !s.is_empty()).map(|s| s.parse().unwrap_or(0)).collect()
}

/// Kernel mais novo em /boot (vmlinuz-<versão>), e a versão.
pub fn kernel_mais_novo(boot: &str) -> Option<(String, String)> {
    let mut melhor: Option<(Vec<u64>, String, String)> = None;
    for e in std::fs::read_dir(boot).ok()?.flatten() {
        let nome = e.file_name().to_string_lossy().into_owned();
        let Some(ver) = nome.strip_prefix("vmlinuz-") else { continue };
        if ver.ends_with(".old") || ver.is_empty() {
            continue;
        }
        let ch = chave_versao(ver);
        if melhor.as_ref().map_or(true, |m| ch > m.0) {
            melhor = Some((ch, format!("{boot}/{nome}"), ver.to_string()));
        }
    }
    melhor.map(|m| (m.1, m.2))
}

fn initrd_de(boot: &str, ver: &str) -> Option<String> {
    // Void (dracut), Ubuntu/Debian, Arch-like
    for n in [format!("initramfs-{ver}.img"), format!("initrd.img-{ver}"), format!("initrd-{ver}")] {
        let p = format!("{boot}/{n}");
        if Path::new(&p).exists() {
            return Some(p);
        }
    }
    None
}

/// Linha do kernel pro próximo boot: a atual, sem o que é do gerenciador de boot, com a marca.
pub fn montar_linha(base: &str) -> String {
    let mut v: Vec<&str> = base
        .split_whitespace()
        .filter(|p| !p.starts_with("BOOT_IMAGE=") && !p.starts_with("initrd=") && !p.starts_with("nula.kexec="))
        .collect();
    v.push(MARCA_LINHA);
    v.join(" ")
}

pub fn desligado_por_falha() -> Option<String> {
    std::fs::read_to_string(DESLIGADO).ok()
}

/// O que seria carregado: (kernel, initrd, linha). Não carrega nada.
pub fn plano(k: &Conf) -> Result<(String, Option<String>, String), String> {
    let (kernel, ver) = if k.kernel == "auto" {
        kernel_mais_novo("/boot").ok_or("nenhum /boot/vmlinuz-* encontrado")?
    } else {
        let ver = k.kernel.rsplit("vmlinuz-").next().unwrap_or("").to_string();
        (k.kernel.clone(), ver)
    };
    let initrd = match k.initrd.as_str() {
        "nenhum" => None,
        "auto" => initrd_de("/boot", &ver),
        p => Some(p.to_string()),
    };
    let base = if k.linha == "atual" {
        std::fs::read_to_string("/proc/cmdline").map_err(|e| format!("/proc/cmdline: {e}"))?
    } else {
        k.linha.clone()
    };
    Ok((kernel, initrd, montar_linha(&base)))
}

/// Carrega o kernel na memória pra o próximo reboot(KEXEC). Ok(descrição) ou Err(motivo).
pub fn carregar(k: &Conf) -> Result<String, String> {
    let (kernel, initrd, linha) = plano(k)?;
    let abrir = |p: &str| -> Result<i32, String> {
        let fd = unsafe { libc::open(c(p).as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC) };
        if fd < 0 {
            Err(format!("{p}: errno {}", errno()))
        } else {
            Ok(fd)
        }
    };
    let kfd = abrir(&kernel)?;
    let (ifd, flags) = match &initrd {
        Some(p) => (abrir(p)?, 0),
        None => (-1, KEXEC_FILE_NO_INITRAMFS),
    };
    let cl = c(&linha);
    let r = unsafe {
        libc::syscall(libc::SYS_kexec_file_load, kfd, ifd, linha.len() + 1, cl.as_ptr(), flags)
    };
    let e = errno();
    unsafe {
        libc::close(kfd);
        if ifd >= 0 {
            libc::close(ifd);
        }
    }
    if r != 0 {
        let motivo = match e {
            libc::ENOSYS => "kernel sem CONFIG_KEXEC_FILE".to_string(),
            libc::EPERM => "sem permissão (root? lockdown/Secure Boot?)".to_string(),
            libc::EKEYREJECTED | libc::EBADMSG => "kernel sem assinatura aceita (Secure Boot)".to_string(),
            libc::ENOEXEC => format!("{kernel} não é um bzImage que dá pra carregar"),
            _ => format!("errno {e}"),
        };
        return Err(format!("kexec_file_load falhou: {motivo}"));
    }
    let d = format!("{kernel}{} [{linha}]", initrd.map(|i| format!(" + {i}")).unwrap_or_default());
    let _ = std::fs::write(CARREGADO, &d);
    Ok(d)
}

/// O que está carregado é exatamente o que seria carregado agora? (kernel novo instalado = não)
fn ja_carregado(k: &Conf) -> Option<String> {
    if !carregado() {
        return None;
    }
    let (kernel, initrd, linha) = plano(k).ok()?;
    let d = format!("{kernel}{} [{linha}]", initrd.map(|i| format!(" + {i}")).unwrap_or_default());
    (std::fs::read_to_string(CARREGADO).ok()? == d).then_some(d)
}

/// Depois do boot confirmado: deixa o kernel carregado, se pedido (roda num processo filho).
pub fn carregar_cedo_se_pedido() {
    let k = ler_conf();
    if !k.carregar_cedo || !k.modo_kexec || desligado_por_falha().is_some() || ja_carregado(&k).is_some() {
        return;
    }
    let pid = unsafe { libc::fork() };
    if pid == 0 {
        let r = carregar(&k);
        match r {
            Ok(d) => log(&format!("kernel do próximo reinício já carregado: {d}")),
            Err(e) => log(&format!("carregar cedo: {e}")),
        }
        unsafe { libc::_exit(0) };
    }
}

pub fn carregado() -> bool {
    std::fs::read_to_string("/sys/kernel/kexec_loaded").map(|s| s.trim() == "1").unwrap_or(false)
}

/// Chamado no começo do desligamento (com /boot e /var ainda montados). true = dá pra pular a placa.
pub fn preparar() -> bool {
    if Path::new(PELA_PLACA).exists() {
        log("reinício pela placa (pedido)");
        return false;
    }
    let k = ler_conf();
    if !k.modo_kexec {
        return false;
    }
    if let Some(m) = desligado_por_falha() {
        log(&format!("reiniciando pela placa: o kexec está desligado ({})", m.trim()));
        return false;
    }
    let r = match ja_carregado(&k) {
        Some(d) => Ok(d),
        None => carregar(&k),
    };
    match r {
        Ok(d) => {
            let _ = std::fs::create_dir_all("/var/lib/nulit");
            if std::fs::write(PENDENTE, format!("{}\n", d)).is_err() {
                // sem a marca a proteção não funciona: melhor não arriscar
                log("não deu pra gravar a marca do kexec; reiniciando pela placa");
                unsafe { libc::syscall(libc::SYS_kexec_file_load, -1, -1, 0, 0, 0x1) }; // KEXEC_FILE_UNLOAD
                return false;
            }
            log(&format!("reinício por kexec: {d}"));
            true
        }
        Err(e) => {
            log(&format!("{e}; reiniciando pela placa"));
            false
        }
    }
}

/// Hora (relógio de parede) em que o reboot começou, pra medir o reinício inteiro no boot seguinte.
pub fn marcar_inicio_reboot(por_kexec: bool) {
    let mut t: libc::timespec = unsafe { std::mem::zeroed() };
    unsafe { libc::clock_gettime(libc::CLOCK_REALTIME, &mut t) };
    let _ = std::fs::create_dir_all("/var/lib/nulit");
    let _ = std::fs::write(
        INICIO_REBOOT,
        format!("{}.{:03} {}\n", t.tv_sec, t.tv_nsec / 1_000_000, if por_kexec { "kexec" } else { "placa" }),
    );
}

/// No "tudo pronto": quanto levou do reboot até aqui (precisão de ~1 s: o relógio vem do RTC).
pub fn medir_reinicio() {
    let Ok(t) = std::fs::read_to_string(INICIO_REBOOT) else { return };
    let _ = std::fs::remove_file(INICIO_REBOOT);
    let mut p = t.split_whitespace();
    let (Some(ini), como) = (p.next().and_then(|x| x.parse::<f64>().ok()), p.next().unwrap_or("?")) else { return };
    let mut a: libc::timespec = unsafe { std::mem::zeroed() };
    unsafe { libc::clock_gettime(libc::CLOCK_REALTIME, &mut a) };
    let agora = a.tv_sec as f64 + a.tv_nsec as f64 / 1e9;
    let s = format!("{:.1} s ({como}), do reboot até tudo pronto, ±1 s\n", agora - ini);
    log(&format!("último reinício: {}", s.trim()));
    let _ = std::fs::write("/run/nulit/ultimo-reinicio", s);
}

/// Depois de desmontar tudo. Só volta se falhar.
pub fn pular() {
    unsafe { libc::reboot(LINUX_REBOOT_CMD_KEXEC) };
    log(&format!("reboot(KEXEC) falhou: errno {}; reiniciando pela placa", errno()));
}

pub fn veio_de_kexec() -> bool {
    std::fs::read_to_string("/proc/cmdline").map(|s| s.split_whitespace().any(|p| p == MARCA_LINHA)).unwrap_or(false)
}

fn desligar_por(motivo: &str) {
    let _ = std::fs::create_dir_all("/var/lib/nulit");
    let _ = std::fs::write(DESLIGADO, format!("{motivo}\n"));
    let _ = std::fs::remove_file(PENDENTE);
    log(&format!("kexec desligado: {motivo} (religar: nulit kexec ligar)"));
}

/// Logo depois do estágio 1 (raiz já rw). Devolve Some(prazo em ms monotônico) se precisa conferir a GPU.
pub fn no_boot(agora_ms: u64) -> Option<u64> {
    if !Path::new(PENDENTE).exists() {
        return None;
    }
    if !veio_de_kexec() {
        // o último reinício foi por kexec e não foi confirmado; agora a máquina subiu pela placa
        desligar_por("o último boot por kexec não confirmou e a máquina foi religada");
        return None;
    }
    let k = ler_conf();
    if !k.conferir_gpu {
        let _ = std::fs::remove_file(PENDENTE);
        return None;
    }
    Some(agora_ms + k.prazo_gpu_s * 1000)
}

/// Placas de vídeo (classe PCI 0x03): todas têm um card DRM? (nenhuma placa = ok)
pub fn gpu_ok() -> bool {
    let Ok(rd) = std::fs::read_dir("/sys/bus/pci/devices") else { return true };
    let mut tem_gpu = false;
    for e in rd.flatten() {
        let p = e.path();
        let classe = std::fs::read_to_string(p.join("class")).unwrap_or_default();
        if !classe.trim().starts_with("0x03") {
            continue;
        }
        tem_gpu = true;
        let tem_card = std::fs::read_dir(p.join("drm"))
            .map(|d| d.flatten().any(|x| x.file_name().to_string_lossy().starts_with("card")))
            .unwrap_or(false);
        if tem_card {
            return true;
        }
    }
    !tem_gpu
}

pub enum Conferencia {
    Ok,
    Esperar,
    Falhou { reiniciar: bool },
}

pub fn conferir(agora: u64, prazo: u64) -> Conferencia {
    if gpu_ok() {
        let _ = std::fs::remove_file(PENDENTE);
        log("kexec confirmado: placa de vídeo de pé");
        return Conferencia::Ok;
    }
    if agora < prazo {
        return Conferencia::Esperar;
    }
    desligar_por("a placa de vídeo não voltou depois do kexec");
    Conferencia::Falhou { reiniciar: ler_conf().reiniciar_se_falhar }
}

/// `nulit kexec ...` fora do PID 1.
pub fn comando(args: &[&str]) -> i32 {
    match args {
        [] | ["status"] => {
            let k = ler_conf();
            println!("modo: {}", if k.modo_kexec { "kexec (pula a placa)" } else { "placa" });
            if let Some(m) = desligado_por_falha() {
                println!("desligado sozinho: {} (religar: nulit kexec ligar)", m.trim());
            }
            match plano(&k) {
                Ok((kn, ird, l)) => println!("próximo: {kn}{}\nlinha: {l}", ird.map(|i| format!(" + {i}")).unwrap_or_default()),
                Err(e) => println!("próximo: nada ({e})"),
            }
            println!("carregado agora: {}", if carregado() { "sim" } else { "não" });
            if let Ok(u) = std::fs::read_to_string("/run/nulit/ultimo-reinicio") {
                println!("último reinício: {}", u.trim());
            }
            println!("este boot veio de kexec: {}", if veio_de_kexec() { "sim" } else { "não" });
            println!("placa de vídeo de pé: {}", if gpu_ok() { "sim" } else { "não" });
            0
        }
        ["ligar"] => {
            let _ = std::fs::remove_file(DESLIGADO);
            let _ = std::fs::remove_file(PENDENTE);
            println!("kexec ligado");
            0
        }
        ["desligar"] => {
            let _ = std::fs::create_dir_all("/var/lib/nulit");
            match std::fs::write(DESLIGADO, "desligado à mão\n") {
                Ok(_) => {
                    println!("kexec desligado; reinícios vão pela placa");
                    0
                }
                Err(e) => {
                    eprintln!("nulit: {DESLIGADO}: {e}");
                    1
                }
            }
        }
        ["carregar"] => match carregar(&ler_conf()) {
            Ok(d) => {
                println!("carregado: {d}");
                0
            }
            Err(e) => {
                eprintln!("nulit: {e}");
                1
            }
        },
        // pro runit: /etc/runit/shutdown.d chama `preparar` (o 90-kexec.sh do Void faz o kexec -e)
        // e /etc/runit/core-services chama `conferir` no boot
        ["preparar"] => {
            let ok = preparar();
            marcar_inicio_reboot(ok);
            if ok {
                0
            } else {
                1
            }
        }
        ["conferir"] => {
            medir_reinicio(); // no runit: do reboot até os serviços básicos
            let Some(prazo) = no_boot(crate::sistema::monotonico_ms()) else { return 0 };
            loop {
                match conferir(crate::sistema::monotonico_ms(), prazo) {
                    Conferencia::Ok => return 0,
                    Conferencia::Esperar => {
                        unsafe { libc::usleep(500_000) };
                    }
                    Conferencia::Falhou { reiniciar } => {
                        if reiniciar {
                            let _ = std::process::Command::new("reboot").status();
                        }
                        return 1;
                    }
                }
            }
        }
        _ => {
            eprintln!("uso: nulit kexec [status|ligar|desligar|carregar|preparar|conferir]");
            2
        }
    }
}

#[cfg(test)]
mod t {
    use super::*;
    #[test]
    fn linha() {
        assert_eq!(
            montar_linha("BOOT_IMAGE=/vmlinuz root=/dev/sda2 ro initrd=\\x.img nula.kexec=1 quiet\n"),
            "root=/dev/sda2 ro quiet nula.kexec=1"
        );
    }
    #[test]
    fn versoes() {
        let d = std::env::temp_dir().join(format!("nk{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for n in ["vmlinuz-6.9.12_1", "vmlinuz-6.12.5_1", "vmlinuz-6.12.10_1", "vmlinuz-6.12.10_1.old", "vmlinuz"] {
            std::fs::write(d.join(n), "").unwrap();
        }
        let (p, v) = kernel_mais_novo(d.to_str().unwrap()).unwrap();
        assert_eq!(v, "6.12.10_1");
        assert!(p.ends_with("vmlinuz-6.12.10_1"));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
