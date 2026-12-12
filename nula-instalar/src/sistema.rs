//! Rodar programas com a saída no log, e o chroot no sistema novo.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};

pub const LOG: &str = "/var/log/nula-instalar.log";
static ARQ: OnceLock<Mutex<Option<File>>> = OnceLock::new();

pub fn abrir_log(caminho: &str) {
    if let Some(p) = Path::new(caminho).parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let f = OpenOptions::new().create(true).write(true).truncate(true).open(caminho).ok();
    let _ = ARQ.set(Mutex::new(f));
}

pub fn no_log(s: &str) {
    if let Some(m) = ARQ.get() {
        if let Ok(mut g) = m.lock() {
            if let Some(f) = g.as_mut() {
                let _ = writeln!(f, "{s}");
            }
        }
    }
}

fn saida_log() -> Stdio {
    ARQ.get()
        .and_then(|m| m.lock().ok().and_then(|g| g.as_ref().and_then(|f| f.try_clone().ok())))
        .map(Stdio::from)
        .unwrap_or_else(Stdio::null)
}

/// Mostra na tela e guarda no log.
pub fn dizer(s: &str) {
    println!("{s}");
    no_log(s);
}

pub fn existe_comando(c: &str) -> bool {
    std::env::var("PATH")
        .unwrap_or_else(|_| "/usr/bin:/usr/sbin:/bin:/sbin".into())
        .split(':')
        .any(|d| Path::new(d).join(c).is_file())
}

/// Roda e manda a saída pro log; erro se sair diferente de 0.
pub fn rodar(args: &[&str]) -> Result<(), String> {
    no_log(&format!("+ {}", args.join(" ")));
    let st = Command::new(args[0])
        .args(&args[1..])
        .stdin(Stdio::null())
        .stdout(saida_log())
        .stderr(saida_log())
        .status()
        .map_err(|e| format!("não rodei {}: {e}", args[0]))?;
    if st.success() {
        Ok(())
    } else {
        Err(format!("falhou: {} (veja {LOG})", args.join(" ")))
    }
}

/// Igual ao `rodar`, mas não para se falhar.
pub fn tentar(args: &[&str]) -> bool {
    rodar(args).is_ok()
}

/// Roda e devolve o stdout (sem o \n do fim).
pub fn saida(args: &[&str]) -> Result<String, String> {
    no_log(&format!("+ {}", args.join(" ")));
    let o = Command::new(args[0]).args(&args[1..]).stdin(Stdio::null()).stderr(saida_log()).output().map_err(|e| format!("não rodei {}: {e}", args[0]))?;
    if !o.status.success() {
        return Err(format!("falhou: {}", args.join(" ")));
    }
    Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
}

/// Comando dentro do sistema novo, com ambiente limpo.
pub fn chroot_args<'a>(alvo: &'a str, args: &[&'a str]) -> Vec<&'a str> {
    let mut v = vec!["chroot", alvo, "/usr/bin/env", "-i", "PATH=/usr/bin:/usr/sbin:/bin:/sbin", "HOME=/root", "LANG=C"];
    v.extend_from_slice(args);
    v
}

pub fn no_alvo(alvo: &str, args: &[&str]) -> Result<(), String> {
    rodar(&chroot_args(alvo, args))
}

/// Manda `texto` pro stdin de um comando no chroot (chpasswd), sem a senha aparecer no log.
pub fn no_alvo_com_entrada(alvo: &str, args: &[&str], texto: &str) -> Result<(), String> {
    let a = chroot_args(alvo, args);
    no_log(&format!("+ {} (entrada escondida)", a.join(" ")));
    let mut f = Command::new(a[0]).args(&a[1..]).stdin(Stdio::piped()).stdout(saida_log()).stderr(saida_log()).spawn().map_err(|e| e.to_string())?;
    f.stdin.take().ok_or("sem stdin")?.write_all(texto.as_bytes()).map_err(|e| e.to_string())?;
    if f.wait().map_err(|e| e.to_string())?.success() {
        Ok(())
    } else {
        Err(format!("falhou: {}", a.join(" ")))
    }
}

pub fn escrever(caminho: &Path, texto: &str) -> Result<(), String> {
    if let Some(p) = caminho.parent() {
        std::fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    std::fs::write(caminho, texto).map_err(|e| format!("não escrevi {}: {e}", caminho.display()))?;
    no_log(&format!("escrito {}", caminho.display()));
    Ok(())
}

pub fn eh_root() -> bool {
    // sem libc: o dono do /proc/self é o uid efetivo
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self").map(|m| m.uid() == 0).unwrap_or(false)
}
