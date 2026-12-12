//! Conversa com o kernel e com o resto do sistema: relógios, montar o topo do
//! btrfs, chamar o `volta`, avisar o usuário.

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;

#[repr(C)]
struct Timespec {
    s: i64,
    ns: i64,
}

extern "C" {
    fn clock_gettime(c: i32, t: *mut Timespec) -> i32;
    fn mount(src: *const i8, alvo: *const i8, tipo: *const i8, flags: u64, dados: *const u8) -> i32;
    fn umount2(alvo: *const i8, flags: i32) -> i32;
    fn sync();
}

const CLOCK_REALTIME: i32 = 0;
const CLOCK_BOOTTIME: i32 = 7;

fn relogio(c: i32) -> f64 {
    let mut t = Timespec { s: 0, ns: 0 };
    unsafe { clock_gettime(c, &mut t) };
    t.s as f64 + t.ns as f64 / 1e9
}

/// segundos desde o boot (conta o tempo suspenso também)
pub fn uptime() -> f64 {
    relogio(CLOCK_BOOTTIME)
}

pub fn relogio_parede() -> f64 {
    relogio(CLOCK_REALTIME)
}

pub fn agora() -> u64 {
    relogio_parede() as u64
}

pub fn sincronizar_disco() {
    unsafe { sync() };
}

/// (dispositivo, subvolume) de um ponto de montagem btrfs (igual ao volta)
pub fn achar_montagem(ponto: &Path) -> Option<(String, String)> {
    let s = std::fs::read_to_string("/proc/self/mountinfo").ok()?;
    let alvo = ponto.to_string_lossy();
    let mut achou = None;
    for l in s.lines() {
        let Some((a, b)) = l.split_once(" - ") else { continue };
        let f: Vec<&str> = a.split(' ').collect();
        let g: Vec<&str> = b.split(' ').collect();
        if f.len() > 4 && f[4] == alvo && g.first() == Some(&"btrfs") {
            if let Some(d) = g.get(1) {
                achou = Some((d.to_string(), f[3].trim_start_matches('/').to_string()));
            }
        }
    }
    achou
}

/// Topo do btrfs (subvolid=5) montado num lugar temporário; desmonta ao sair.
pub struct Topo(pub PathBuf);

impl Topo {
    pub fn abrir(dispositivo: &str) -> Result<Topo, String> {
        let p = PathBuf::from(format!("/run/nula-guarda-topo-{}", std::process::id()));
        std::fs::create_dir_all(&p).map_err(|e| e.to_string())?;
        let c = |s: &str| CString::new(s).unwrap();
        let alvo = CString::new(p.as_os_str().as_bytes()).unwrap();
        let r = unsafe { mount(c(dispositivo).as_ptr(), alvo.as_ptr(), c("btrfs").as_ptr(), 0, c("subvolid=5").as_ptr() as *const u8) };
        if r != 0 {
            let e = std::io::Error::last_os_error();
            let _ = std::fs::remove_dir(&p);
            return Err(format!("não consegui montar o topo de {dispositivo}: {e}"));
        }
        Ok(Topo(p))
    }
}

impl Drop for Topo {
    fn drop(&mut self) {
        let alvo = CString::new(self.0.as_os_str().as_bytes()).unwrap();
        unsafe { umount2(alvo.as_ptr(), 2) }; // MNT_DETACH
        let _ = std::fs::remove_dir(&self.0);
    }
}

pub fn existe_no_path(prog: &str) -> Option<PathBuf> {
    if prog.contains('/') {
        let p = PathBuf::from(prog);
        return p.exists().then_some(p);
    }
    let path = std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin:/usr/sbin:/sbin".into());
    path.split(':').map(|d| Path::new(d).join(prog)).find(|p| p.exists())
}

/// roda e devolve (deu certo, saída + erros)
pub fn rodar(prog: &str, args: &[&str]) -> (bool, String) {
    match Command::new(prog).args(args).output() {
        Ok(o) => (o.status.success(), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))),
        Err(e) => (false, format!("{prog}: {e}")),
    }
}

/// Pacotes que mudaram desde o ponto, pelo `volta mudou N` ("~ mesa 24.0_1 -> 24.1_1").
pub fn mudou(volta: &str, raiz: &Path, ponto: u32) -> Vec<String> {
    let (ok, s) = rodar(volta, &["--raiz", &raiz.to_string_lossy(), "mudou", &ponto.to_string()]);
    if !ok {
        return vec![];
    }
    s.lines()
        .filter_map(|l| {
            let c: Vec<&str> = l.split_whitespace().collect();
            match c.as_slice() {
                ["~", n, a, "->", b] => Some(format!("{n} ({a} → {b})")),
                ["+", n, v] => Some(format!("{n} {v} (novo)")),
                ["-", n, v] => Some(format!("{n} {v} (removido)")),
                _ => None,
            }
        })
        .collect()
}

/// Avisa quem estiver logado: notify-send na sessão de cada usuário (se existir).
/// O aviso de verdade fica em /var/lib/nula-guarda/aviso; isto é só o "plim".
pub fn notificar(titulo: &str, msg: &str) {
    let Some(ns) = existe_no_path("notify-send") else { return };
    let Ok(rd) = std::fs::read_dir("/run/user") else { return };
    let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    for e in rd.flatten() {
        let uid = e.file_name().to_string_lossy().to_string();
        let bus = e.path().join("bus");
        if !bus.exists() {
            continue;
        }
        let Some(nome) = passwd.lines().find_map(|l| {
            let c: Vec<&str> = l.split(':').collect();
            (c.len() > 2 && c[2] == uid).then(|| c[0].to_string())
        }) else {
            continue;
        };
        let endereco = format!("DBUS_SESSION_BUS_ADDRESS=unix:path={}", bus.display());
        let ns = ns.to_string_lossy().to_string();
        // chpst é do runit; sem ele, tenta su
        let r = if existe_no_path("chpst").is_some() {
            Command::new("chpst").args(["-u", &nome, "env", &endereco, &ns, "-u", "critical", "-a", "NulaOS", titulo, msg]).spawn()
        } else {
            Command::new("su").args(["-s", "/bin/sh", &nome, "-c", &format!("{endereco} '{ns}' -u critical '{}' '{}'", titulo.replace('\'', ""), msg.replace('\'', ""))]).spawn()
        };
        let _ = r;
    }
}

/// Copia um arquivo de estado pra mesma pasta dentro de outra raiz.
pub fn copiar_estado(de: &Path, pra: &Path, nomes: &[&str]) -> Result<(), String> {
    std::fs::create_dir_all(pra).map_err(|e| format!("{}: {e}", pra.display()))?;
    for n in nomes {
        let a = de.join(n);
        if a.exists() {
            std::fs::copy(&a, pra.join(n)).map_err(|e| format!("{n}: {e}"))?;
        } else {
            let _ = std::fs::remove_file(pra.join(n));
        }
    }
    Ok(())
}
