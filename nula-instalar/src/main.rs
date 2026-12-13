//! nula-instalar: instala o NulaOS no disco, a partir da ISO live.
//!
//! Reescrita em Rust do nula-instalar em shell (mesmo layout, mesmo arquivo
//! --auto), com perguntas no terminal, validação antes de apagar, andamento da
//! cópia, tempo de cada passo no log e o ponto 1 do volta no fim.

mod conf;
mod disco;
mod gerar;
mod passos;
mod sistema;
mod tui;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

const AJUDA: &str = "nula-instalar: instala o NulaOS no disco (a partir da ISO live)

uso:
  sudo nula-instalar               pergunta tudo no terminal (disco, usuário, senha, fuso...)
  sudo nula-instalar --auto ARQ    lê as respostas de ARQ (teste em VM, serviço nula-auto)
  nula-instalar --plano ARQ        mostra o que faria com essas respostas, sem mexer em nada
  sudo nula-instalar --initramfs generico|pc
                                   no sistema já instalado: refaz o initramfs genérico
                                   (boota em qualquer PC; use antes de mudar o disco de
                                   PC ou trocar placa-mãe) ou volta pro só-deste-PC
  nula-instalar --versao

O que faz: apaga o disco, cria GPT com BIOS boot (1 MiB), EFI (512 MiB) e
btrfs no resto, com subvolumes @ (raiz), @home, @log e @cache (o layout do
volta), copia o sistema da ISO, cria o usuário, instala o GRUB (UEFI e BIOS),
liga os serviços e guarda o ponto de volta 1 (a instalação limpa).

Arquivo --auto (KEY=valor; obrigatórios DISCO, USUARIO e SENHA):
  DISCO=/dev/vda  MAQUINA=nula  USUARIO=dani  SENHA=...  NOME=\"Dani\"
  FUSO=America/Fortaleza  TECLADO=br-abnt2  XKB=br  IDIOMA=pt_BR.UTF-8
  ENTRAR_SOZINHO=0|1  RELOGIO=localtime|utc  PONTO_VOLTA=1|0  TESTE=0|1
  APAGAR_NTFS=0|1   (1 = pode apagar disco que tem NTFS/Windows; padrão 0, recusa)
  INITRAMFS=pc|generico   (pc = padrão: só o que este PC usa, instala e boota mais rápido)
  DEPOIS=desligar|reiniciar|nada   (quem usa é o serviço nula-auto)
Log: /var/log/nula-instalar.log (copiado pro sistema instalado)
";

/// Mínimo de disco: a ISO tem uns 3 GiB e jogo não cabe em menos que isso mesmo.
const MINIMO: u64 = 16 * 1024 * 1024 * 1024;

fn zoneinfo() -> PathBuf {
    PathBuf::from(std::env::var("NULA_ZONEINFO").unwrap_or_else(|_| "/usr/share/zoneinfo".into()))
}

fn plano(c: &conf::Conf) {
    println!("Respostas ok. Com elas o nula-instalar faria:");
    println!("  disco {}: apagar e particionar", c.disco);
    for cmd in passos::comandos_disco(&c.disco) {
        println!("    {}", cmd.join(" "));
    }
    println!("  subvolumes: {}", gerar::SUBVOLUMES.iter().map(|(s, p)| format!("{s} em {p}")).collect::<Vec<_>>().join(", "));
    println!("  copiar a live pra /mnt/nula (tar), máquina {}, usuário {} ({}), fuso {}", c.maquina, c.usuario, if c.nome.is_empty() { &c.usuario } else { &c.nome }, c.fuso);
    println!("  teclado {} / {}, idioma {}, relógio {:?}, login {}", c.teclado, c.xkb, c.idioma, c.relogio, if c.entrar_sozinho { "automático" } else { "com senha" });
    println!("  initramfs {} (dracut), GRUB UEFI + BIOS com rootflags=subvol=@, serviços", if c.so_este_pc { "só deste PC (--hostonly)" } else { "genérico" });
    println!("  ponto de volta 1: {}", if c.ponto_volta { "sim" } else { "não" });
    println!("Nada foi mexido.");
}

fn checar_disco(c: &conf::Conf) -> Result<(), String> {
    let meta = std::fs::metadata(&c.disco).map_err(|_| format!("disco {} não existe", c.disco))?;
    use std::os::unix::fs::FileTypeExt;
    if !meta.file_type().is_block_device() {
        return Err(format!("{} não é um disco", c.disco));
    }
    let uso = disco::liberar_live(&c.disco);
    if !uso.is_empty() {
        return Err(format!("{}: {}", c.disco, disco::explicar_uso(&uso)));
    }
    // nunca apaga disco com NTFS (o do Windows) sem a pessoa confirmar isso
    if disco::conteudo(&c.disco).ntfs && !c.apagar_ntfs {
        return Err(format!(
            "{} tem partição NTFS (Windows ou arquivos do Windows). Não apago sem confirmação: \
             no modo com perguntas, digite SIM quando ele avisar; no --auto, ponha APAGAR_NTFS=1",
            c.disco
        ));
    }
    if let Some(d) = disco::listar().into_iter().find(|d| d.nome == c.disco) {
        if d.bytes > 0 && d.bytes < MINIMO {
            return Err(format!("{} tem só {}; o NulaOS precisa de pelo menos 16 GiB", c.disco, d.tamanho()));
        }
    }
    for p in ["sgdisk", "wipefs", "mkfs.vfat", "mkfs.btrfs", "btrfs", "tar", "chroot", "blkid", "mount", "umount"] {
        if !sistema::existe_comando(p) {
            return Err(format!("falta o programa {p} na ISO"));
        }
    }
    Ok(())
}

/// Garante /usr/sbin e /sbin no PATH (rodando como init ou por um serviço o
/// PATH pode vir vazio, e wipefs, sgdisk e mkfs.* ficam no sbin).
fn arrumar_path() {
    let atual = std::env::var("PATH").unwrap_or_default();
    let mut v: Vec<&str> = atual.split(':').filter(|d| !d.is_empty()).collect();
    for d in ["/usr/local/sbin", "/usr/local/bin", "/usr/sbin", "/usr/bin", "/sbin", "/bin"] {
        if !v.contains(&d) {
            v.push(d);
        }
    }
    std::env::set_var("PATH", v.join(":"));
}

fn principal() -> Result<(), String> {
    arrumar_path();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut auto: Option<PathBuf> = None;
    let mut so_plano = false;
    let mut initramfs: Option<bool> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--auto" => {
                auto = Some(PathBuf::from(args.get(i + 1).ok_or("falta o arquivo de respostas")?));
                i += 1;
            }
            "--plano" => {
                so_plano = true;
                auto = Some(PathBuf::from(args.get(i + 1).ok_or("falta o arquivo de respostas")?));
                i += 1;
            }
            "--initramfs" => {
                initramfs = Some(match args.get(i + 1).map(String::as_str) {
                    Some("pc") => true,
                    Some("generico" | "genérico") => false,
                    _ => return Err("use --initramfs generico ou --initramfs pc".into()),
                });
                i += 1;
            }
            "-h" | "--help" | "ajuda" => {
                print!("{AJUDA}");
                return Ok(());
            }
            "--versao" | "--version" => {
                println!("nula-instalar {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            o => return Err(format!("opção desconhecida: {o} (veja --help)")),
        }
        i += 1;
    }

    if so_plano {
        let c = conf::Conf::de_arquivo(auto.as_deref().unwrap())?;
        c.validar(&zoneinfo())?;
        plano(&c);
        return Ok(());
    }

    if !sistema::eh_root() {
        // igual ao shell: pede o sudo sozinho
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let st = std::process::Command::new("sudo").arg(exe).args(&args).status().map_err(|_| "rode como root: sudo nula-instalar".to_string())?;
        std::process::exit(st.code().unwrap_or(1));
    }

    if let Some(pc) = initramfs {
        return trocar_initramfs(pc);
    }

    sistema::abrir_log(sistema::LOG);
    let mut c = match &auto {
        Some(p) => conf::Conf::de_arquivo(p)?,
        None => tui::perguntar_tudo(&zoneinfo())?,
    };
    // só pro teste em VM do modo com perguntas: console serial no sistema instalado
    if std::env::var("NULA_TESTE").as_deref() == Ok("1") {
        c.teste = true;
    }
    c.validar(&zoneinfo())?;
    checar_disco(&c)?;

    let ini = std::time::Instant::now();
    let auto_dir = auto.as_deref().and_then(Path::parent).map(Path::to_path_buf);
    let mut inst = passos::Instalacao::nova(c, auto_dir);
    sistema::dizer(&format!(
        "NulaOS: instalando em {} ({}), usuário {}, máquina {}",
        inst.c.disco,
        if inst.efi { "UEFI" } else { "BIOS" },
        inst.c.usuario,
        inst.c.maquina
    ));
    inst.rodar_tudo()?;
    let total = ini.elapsed().as_secs_f64();
    let resumo: Vec<String> = inst.tempos.iter().map(|(n, s)| format!("{}: {s:.0} s", n.split(' ').next().unwrap_or(n))).collect();
    println!("Tempo: {total:.0} s ({})", resumo.join(", "));
    println!("Pronto! Tire o pendrive (se tiver) e reinicie. Login: {}", inst.c.usuario);
    if inst.c.ponto_volta {
        println!("Se um dia quebrar algo: `volta listar` e `volta voltar 1` volta pra instalação limpa (o /home fica).");
    }
    Ok(())
}

/// `--initramfs generico|pc` no sistema instalado (não na live).
fn trocar_initramfs(pc: bool) -> Result<(), String> {
    if Path::new("/run/rootfsbase").exists() {
        return Err("isso é pro sistema instalado, não pra ISO live".into());
    }
    sistema::abrir_log("/var/log/nula-instalar.log");
    let ini = std::time::Instant::now();
    let ks = passos::refazer_initramfs("/", pc, true)?;
    println!(
        "Initramfs {} pra {} ({:.0} s).",
        if pc { "só deste PC" } else { "genérico" },
        ks.join(", "),
        ini.elapsed().as_secs_f64()
    );
    if pc {
        println!("Menor e mais rápido, mas o disco não boota fácil em outro PC. Pra voltar: sudo nula-instalar --initramfs generico");
    } else {
        println!("Agora o disco boota em qualquer PC. Pra voltar pro só-deste-PC: sudo nula-instalar --initramfs pc");
    }
    Ok(())
}

fn main() -> ExitCode {
    match principal() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ERRO: {e}");
            sistema::no_log(&format!("ERRO: {e}"));
            ExitCode::from(1)
        }
    }
}
