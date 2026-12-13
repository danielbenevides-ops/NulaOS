//! Os passos da instalação, na ordem. Cada um mede o próprio tempo.

use crate::conf::{Conf, Relogio};
use crate::disco;
use crate::gerar;
use crate::sistema::{self, dizer, escrever, no_alvo, no_log, rodar, saida, tentar};
use std::io::{IsTerminal, Read, Write};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

pub const ALVO: &str = "/mnt/nula";
pub const TOPO: &str = "/run/nula-btrfs-topo";
pub const TOTAL: u32 = 8;

pub struct Instalacao {
    pub c: Conf,
    pub efi: bool,
    pub p_efi: String,
    pub p_raiz: String,
    pub uuid_raiz: String,
    pub uuid_efi: String,
    pub auto_dir: Option<PathBuf>,
    pub tempos: Vec<(String, f64)>,
    montado: bool,
}

/// Se algo falhar no meio, desmonta tudo pra deixar a live limpa.
impl Drop for Instalacao {
    fn drop(&mut self) {
        if self.montado {
            desmontar_tudo();
        }
    }
}

fn desmontar_tudo() {
    let _ = Command::new("umount").args(["-R", ALVO]).stderr(Stdio::null()).status();
    let _ = Command::new("umount").args(["-lR", ALVO]).stderr(Stdio::null()).status();
    let _ = Command::new("umount").arg(TOPO).stderr(Stdio::null()).status();
}

fn alvo(p: &str) -> PathBuf {
    Path::new(ALVO).join(p.trim_start_matches('/'))
}

fn ler(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_default()
}

/// Comandos de disco (os destrutivos). Separado pra o --plano mostrar igual.
pub fn comandos_disco(disco: &str) -> Vec<Vec<String>> {
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let efi = disco::particao(disco, 2);
    let raiz = disco::particao(disco, 3);
    vec![
        s(&["wipefs", "-af", disco]),
        s(&["sgdisk", "--zap-all", disco]),
        s(&["sgdisk", "-n1:0:+1M", "-t1:ef02", "-c1:NULA-BIOS", "-n2:0:+512M", "-t2:ef00", "-c2:NULA-EFI", "-n3:0:0", "-t3:8300", "-c3:NULA-RAIZ", disco]),
        s(&["mkfs.vfat", "-F", "32", "-n", "NULAEFI", &efi]),
        s(&["mkfs.btrfs", "-f", "-L", "NulaOS", &raiz]),
    ]
}

impl Instalacao {
    pub fn nova(c: Conf, auto_dir: Option<PathBuf>) -> Instalacao {
        Instalacao {
            efi: Path::new("/sys/firmware/efi").is_dir(),
            p_efi: disco::particao(&c.disco, 2),
            p_raiz: disco::particao(&c.disco, 3),
            uuid_raiz: String::new(),
            uuid_efi: String::new(),
            auto_dir,
            tempos: Vec::new(),
            montado: false,
            c,
        }
    }

    fn passo<F: FnOnce(&mut Self) -> Result<(), String>>(&mut self, n: u32, nome: &str, f: F) -> Result<(), String> {
        dizer(&format!("[{n}/{TOTAL}] {nome}"));
        let t = Instant::now();
        f(self)?;
        let s = t.elapsed().as_secs_f64();
        no_log(&format!("tempo [{n}] {nome}: {s:.1} s"));
        self.tempos.push((nome.to_string(), s));
        Ok(())
    }

    pub fn rodar_tudo(&mut self) -> Result<(), String> {
        self.passo(1, "particionando", Self::particionar)?;
        self.passo(2, "formatando (FAT32 na EFI, btrfs com zstd na raiz)", Self::formatar)?;
        self.passo(3, "copiando o sistema", Self::copiar)?;
        self.passo(4, "configurando (fstab, idioma, fuso, teclado, usuário)", Self::configurar)?;
        self.passo(5, "gerando o initramfs", Self::initramfs)?;
        self.passo(6, "instalando o GRUB", Self::grub)?;
        self.passo(7, "ligando os serviços", Self::servicos)?;
        self.passo(8, "ponto de volta da instalação limpa", Self::ponto_de_volta)?;
        sistema::no_log("fim");
        let _ = std::fs::copy(sistema::LOG, alvo("var/log/nula-instalar.log"));
        tentar(&["sync"]);
        desmontar_tudo();
        self.montado = false;
        Ok(())
    }

    fn particionar(&mut self) -> Result<(), String> {
        desmontar_tudo();
        for cmd in &comandos_disco(&self.c.disco)[..3] {
            rodar(&cmd.iter().map(String::as_str).collect::<Vec<_>>())?;
        }
        tentar(&["partprobe", &self.c.disco]);
        tentar(&["udevadm", "settle"]);
        for _ in 0..20 {
            if Path::new(&self.p_raiz).exists() && Path::new(&self.p_efi).exists() {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        Err(format!("a partição {} não apareceu", self.p_raiz))
    }

    fn formatar(&mut self) -> Result<(), String> {
        for cmd in &comandos_disco(&self.c.disco)[3..] {
            rodar(&cmd.iter().map(String::as_str).collect::<Vec<_>>())?;
        }
        std::fs::create_dir_all(TOPO).map_err(|e| e.to_string())?;
        self.montado = true;
        rodar(&["mount", "-t", "btrfs", &self.p_raiz, TOPO])?;
        for (sv, _) in gerar::SUBVOLUMES {
            rodar(&["btrfs", "subvolume", "create", &format!("{TOPO}/{sv}")])?;
        }
        rodar(&["umount", TOPO])?;
        for (sv, ponto) in gerar::SUBVOLUMES {
            let destino = alvo(ponto);
            std::fs::create_dir_all(&destino).map_err(|e| format!("{}: {e}", destino.display()))?;
            rodar(&["mount", "-t", "btrfs", "-o", &format!("subvol={sv},{}", gerar::OPCOES_BTRFS), &self.p_raiz, &destino.to_string_lossy()])?;
        }
        let efi = alvo("boot/efi");
        std::fs::create_dir_all(&efi).map_err(|e| e.to_string())?;
        rodar(&["mount", "-t", "vfat", &self.p_efi, &efi.to_string_lossy()])?;
        self.uuid_raiz = saida(&["blkid", "-s", "UUID", "-o", "value", &self.p_raiz])?;
        self.uuid_efi = saida(&["blkid", "-s", "UUID", "-o", "value", &self.p_efi])?;
        if self.uuid_raiz.is_empty() || self.uuid_efi.is_empty() {
            return Err("o blkid não deu o UUID das partições".into());
        }
        Ok(())
    }

    /// tar | tar, com o Rust no meio contando os bytes pra mostrar o andamento.
    fn copiar(&mut self) -> Result<(), String> {
        let log = || Stdio::from(std::fs::OpenOptions::new().append(true).open(sistema::LOG).unwrap());
        no_log("+ tar --create / | tar --extract -C /mnt/nula");
        let mut sai = Command::new("tar")
            .args(["--create", "--one-file-system", "--xattrs", "--numeric-owner", "-f", "-", "."])
            .current_dir("/")
            .stdout(Stdio::piped())
            .stderr(log())
            .spawn()
            .map_err(|e| format!("tar: {e}"))?;
        let mut entra = Command::new("tar")
            .args(["--extract", "--xattrs", "--xattrs-include=*", "--preserve-permissions", "--numeric-owner", "-f", "-", "-C", ALVO])
            .stdin(Stdio::piped())
            .stderr(log())
            .spawn()
            .map_err(|e| format!("tar: {e}"))?;
        let mut de = sai.stdout.take().ok_or("sem saída do tar")?;
        let mut para = entra.stdin.take().ok_or("sem entrada do tar")?;
        let tela = std::io::stdout().is_terminal();
        let mut buf = vec![0u8; 1 << 20];
        let (mut total, ini, mut ultimo) = (0u64, Instant::now(), Instant::now());
        loop {
            let n = de.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            para.write_all(&buf[..n]).map_err(|e| format!("a cópia falhou: {e} (veja {})", sistema::LOG))?;
            total += n as u64;
            if ultimo.elapsed().as_millis() >= 1000 {
                ultimo = Instant::now();
                let mb_s = total as f64 / 1_048_576.0 / ini.elapsed().as_secs_f64().max(0.001);
                if tela {
                    print!("\r      {} copiados, {mb_s:.0} MB/s   ", disco::tamanho(total));
                    let _ = std::io::stdout().flush();
                }
            }
        }
        drop(para);
        let a = sai.wait().map_err(|e| e.to_string())?;
        let b = entra.wait().map_err(|e| e.to_string())?;
        if tela {
            println!();
        }
        let s = ini.elapsed().as_secs_f64();
        dizer(&format!("      {} em {s:.0} s ({:.0} MB/s)", disco::tamanho(total), total as f64 / 1_048_576.0 / s.max(0.001)));
        // tar de criação sai 1 quando um arquivo muda enquanto lê (log da live): não é erro
        if !b.success() || a.code().is_some_and(|c| c > 1) {
            return Err(format!("a cópia falhou (veja {})", sistema::LOG));
        }
        Ok(())
    }

    fn configurar(&mut self) -> Result<(), String> {
        let c = self.c.clone();
        // o que é só da ISO live
        for d in ["tmp", "run"] {
            if let Ok(rd) = std::fs::read_dir(alvo(d)) {
                for e in rd.flatten() {
                    let p = e.path();
                    let _ = if p.is_dir() && !p.is_symlink() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
                }
            }
        }
        for f in ["etc/motd", "etc/sudoers.d/99-void-live", "etc/polkit-1/rules.d/void-live.rules", "usr/sbin/void-installer"] {
            let _ = std::fs::remove_file(alvo(f));
        }
        if let Ok(rd) = std::fs::read_dir(alvo("etc/dracut.conf.d")) {
            for e in rd.flatten() {
                if e.file_name().to_string_lossy().contains("live") {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        let live_conf = alvo("etc/default/live.conf");
        let usuario_live = gerar_usuario_live(&ler(&live_conf));
        let _ = std::fs::remove_file(&live_conf);
        for d in ["proc", "sys", "dev", "run", "tmp", "mnt"] {
            let _ = std::fs::create_dir_all(alvo(d));
        }
        tentar(&["chmod", "1777", &alvo("tmp").to_string_lossy()]);

        // chroot
        for d in ["proc", "sys", "dev", "run"] {
            rodar(&["mount", "--rbind", &format!("/{d}"), &alvo(d).to_string_lossy()])?;
            tentar(&["mount", "--make-rslave", &alvo(d).to_string_lossy()]);
        }
        if self.efi && Path::new("/sys/firmware/efi/efivars").is_dir() {
            tentar(&["mount", "-t", "efivarfs", "efivarfs", &alvo("sys/firmware/efi/efivars").to_string_lossy()]);
        }

        if no_alvo(ALVO, &["id", &usuario_live]).is_ok() {
            let _ = no_alvo(ALVO, &["userdel", "-r", &usuario_live]);
        }
        let agetty = alvo("etc/sv/agetty-tty1/conf");
        if agetty.is_file() {
            escrever(&agetty, &gerar::agetty_sem_autologin(&ler(&agetty), &usuario_live))?;
        }

        escrever(&alvo("etc/fstab"), &gerar::fstab(&self.uuid_raiz, &self.uuid_efi))?;
        escrever(&alvo("etc/hostname"), &format!("{}\n", c.maquina))?;
        escrever(&alvo("etc/hosts"), &gerar::hosts(&c.maquina))?;
        let lt = alvo("etc/localtime");
        let _ = std::fs::remove_file(&lt);
        symlink(format!("/usr/share/zoneinfo/{}", c.fuso), &lt).map_err(|e| format!("localtime: {e}"))?;
        let rc = alvo("etc/rc.conf");
        if rc.is_file() {
            escrever(&rc, &gerar::rc_conf(&ler(&rc), &c.teclado, c.relogio == Relogio::Local))?;
        }
        let loc = alvo("etc/default/libc-locales");
        if loc.is_file() {
            escrever(&loc, &gerar::libc_locales(&ler(&loc), &c.idioma))?;
            let _ = no_alvo(ALVO, &["xbps-reconfigure", "-f", "glibc-locales"]);
        }
        escrever(&alvo("etc/locale.conf"), &format!("LANG={}\n", c.idioma))?;
        // teclado do desktop: a config padrão do niri vem com "br"
        let niri = alvo("usr/share/nula/niri/config.kdl");
        if c.xkb != "br" && niri.is_file() {
            escrever(&niri, &ler(&niri).replace("layout \"br\"", &format!("layout \"{}\"", c.xkb)))?;
        }

        let grupos: Vec<&str> = ["wheel", "audio", "video", "input", "network", "kvm", "optical", "storage", "plugdev", "users"]
            .into_iter()
            .filter(|g| no_alvo(ALVO, &["getent", "group", g]).is_ok())
            .collect();
        let nome = if c.nome.is_empty() { c.usuario.clone() } else { c.nome.clone() };
        let gs = grupos.join(",");
        let mut add = vec!["useradd", "-m", "-s", "/bin/bash"];
        if !gs.is_empty() {
            add.extend(["-G", &gs]);
        }
        add.extend(["-c", &nome, &c.usuario]);
        no_alvo(ALVO, &add)?;
        sistema::no_alvo_com_entrada(ALVO, &["chpasswd", "-c", "SHA512"], &format!("{}:{}\n", c.usuario, c.senha)).map_err(|_| "não deu pra definir a senha".to_string())?;
        // root sem senha de login; administração pelo sudo (grupo wheel)
        let _ = no_alvo(ALVO, &["passwd", "-l", "root"]);
        let sud = alvo("etc/sudoers.d/wheel");
        escrever(&sud, gerar::SUDOERS_WHEEL)?;
        tentar(&["chmod", "440", &sud.to_string_lossy()]);
        if alvo("etc/polkit-1/rules.d").is_dir() {
            escrever(&alvo("etc/polkit-1/rules.d/50-nula-wheel.rules"), gerar::POLKIT_WHEEL)?;
        }
        let greeter = if no_alvo(ALVO, &["getent", "passwd", "_greeter"]).is_ok() { "_greeter" } else { "greeter" };
        escrever(&alvo("etc/nula/greetd.toml"), &gerar::greetd(greeter, &c.usuario, c.entrar_sozinho))?;
        Ok(())
    }

    fn initramfs(&mut self) -> Result<(), String> {
        let feitos = refazer_initramfs(ALVO, self.c.so_este_pc, false)?;
        no_log(&format!("initramfs {} pra {}", if self.c.so_este_pc { "só deste PC" } else { "genérico" }, feitos.join(", ")));
        Ok(())
    }

    fn grub(&mut self) -> Result<(), String> {
        let gd = alvo("etc/default/grub");
        escrever(&gd, &gerar::grub_default(&ler(&gd), self.c.teste))?;
        let bios = alvo("usr/lib/grub/i386-pc").is_dir();
        if self.efi {
            let mut a = vec!["grub-install", "--target=x86_64-efi", "--efi-directory=/boot/efi", "--bootloader-id=NulaOS", "--recheck"];
            if !efivars_gravavel() {
                a.push("--no-nvram");
            }
            no_alvo(ALVO, &a)?;
            // a entrada "NulaOS instalador" (do preparar-ssd.ps1) apontava pra partição
            // da live, que acabou de ser apagada: tira da NVRAM
            if efivars_gravavel() {
                if let Ok(s) = saida(&["efibootmgr"]) {
                    for n in gerar::entradas_efi(&s, "NulaOS instalador") {
                        no_log(&format!("tirando a entrada Boot{n} (NulaOS instalador) da NVRAM"));
                        tentar(&["efibootmgr", "-q", "-b", &n, "-B"]);
                    }
                }
            }
            // cópia no caminho padrão: placas que esquecem a entrada da NVRAM ainda bootam
            let padrao = alvo("boot/efi/EFI/BOOT/BOOTX64.EFI");
            if !padrao.exists() {
                let _ = std::fs::create_dir_all(padrao.parent().unwrap());
                std::fs::copy(alvo("boot/efi/EFI/NulaOS/grubx64.efi"), &padrao).map_err(|e| format!("BOOTX64.EFI: {e}"))?;
            }
        }
        if bios {
            no_alvo(ALVO, &["grub-install", "--target=i386-pc", &self.c.disco])?;
        } else if !self.efi {
            return Err("PC sem UEFI e a ISO não tem o grub BIOS (pacote grub)".into());
        }
        // Windows no menu (se tiver em algum disco)
        let gw = alvo("etc/grub.d/41_nula_windows");
        escrever(&gw, gerar::GRUB_WINDOWS)?;
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&gw, std::fs::Permissions::from_mode(0o755));
        }
        no_alvo(ALVO, &["grub-mkconfig", "-o", "/boot/grub/grub.cfg"])?;
        let cfg = alvo("boot/grub/grub.cfg");
        let (novo, sobrou) = gerar::grub_cfg_por_uuid(&ler(&cfg), &self.p_raiz, &self.uuid_raiz);
        escrever(&cfg, &novo)?;
        if sobrou {
            return Err("o grub.cfg ainda aponta a raiz pelo nome do disco".into());
        }
        if !novo.contains("rootflags=subvol=@") {
            return Err("o grub.cfg não tem rootflags=subvol=@ (o volta precisa)".into());
        }
        Ok(())
    }

    fn servicos(&mut self) -> Result<(), String> {
        let sv = alvo("etc/runit/runsvdir/default");
        std::fs::create_dir_all(&sv).map_err(|e| e.to_string())?;
        for s in ["nula-auto", "dhcpcd", "wpa_supplicant"] {
            let _ = std::fs::remove_file(sv.join(s));
        }
        let liga = |s: &str| {
            let p = sv.join(s);
            let _ = std::fs::remove_file(&p);
            symlink(format!("/etc/sv/{s}"), &p).is_ok()
        };
        // segundo estágio: pacotes que a ISO não trouxe, baixados no primeiro boot com internet
        if std::fs::metadata(alvo("etc/nula/segundo-estagio.txt")).map(|m| m.len() > 0).unwrap_or(false) {
            liga("nula-segundo-estagio");
        }
        let mut ligados = Vec::new();
        for s in ["dbus", "elogind", "NetworkManager", "chronyd", "nula-greetd", "nula-gamer", "nula-zram", "nula-oom", "earlyoom", "acpid"] {
            if alvo(&format!("etc/sv/{s}")).is_dir() && liga(s) {
                ligados.push(s);
            }
        }
        // nula-oom e earlyoom fazem a mesma coisa: fica o do NulaOS
        if ligados.contains(&"nula-oom") && ligados.contains(&"earlyoom") {
            let _ = std::fs::remove_file(sv.join("earlyoom"));
            ligados.retain(|s| *s != "earlyoom");
        }
        no_log(&format!("serviços: {}", ligados.join(" ")));
        if self.c.teste && alvo("usr/share/nula/teste/nula-autoteste").is_file() {
            let d = alvo("etc/sv/nula-autoteste");
            std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
            let _ = std::fs::remove_file(d.join("run"));
            let _ = symlink("/usr/share/nula/teste/nula-autoteste", d.join("run"));
            liga("nula-autoteste");
            escrever(&alvo("etc/nula/teste.conf"), &format!("USUARIO={}\n", self.c.usuario))?;
            if let Some(dir) = &self.auto_dir {
                let _ = std::fs::copy(dir.join("proxy.env"), alvo("etc/nula/teste-proxy.env"));
                let _ = std::fs::copy(dir.join("ca.crt"), alvo("etc/nula/teste-ca.crt"));
            }
        }
        escrever(&alvo("etc/issue"), gerar::ISSUE)?;
        Ok(())
    }

    /// Ponto 1 do volta = o sistema recém-instalado. `volta voltar 1` deixa tudo
    /// como saiu do instalador (o /home fica de fora, como em todo ponto).
    fn ponto_de_volta(&mut self) -> Result<(), String> {
        if !self.c.ponto_volta {
            dizer("      pulado (PONTO_VOLTA=0)");
            return Ok(());
        }
        if !alvo("usr/bin/volta").exists() {
            dizer("      aviso: o volta não está no sistema instalado; o ponto fica no disco, mas instale o nula-volta");
        }
        // tira o /proc, /sys... de dentro antes do snapshot
        for d in ["run", "dev", "sys", "proc"] {
            let _ = Command::new("umount").args(["-R", &alvo(d).to_string_lossy()]).stderr(Stdio::null()).status();
        }
        tentar(&["sync"]);
        let desc = format!("instalação limpa (nula-instalar {})", env!("CARGO_PKG_VERSION"));
        let ini = Instant::now();
        if sistema::existe_comando("volta") && rodar(&["volta", "--dispositivo", &self.p_raiz, "--subvol", "@", "--sim", "criar", &desc]).is_ok() {
            dizer(&format!("      ponto 1 criado pelo volta em {:.0} ms", ini.elapsed().as_secs_f64() * 1000.0));
            return Ok(());
        }
        // sem o volta na live: mesmo layout, feito com o btrfs-progs
        std::fs::create_dir_all(TOPO).map_err(|e| e.to_string())?;
        rodar(&["mount", "-t", "btrfs", "-o", "subvolid=5", &self.p_raiz, TOPO])?;
        let r = (|| {
            let v = format!("{TOPO}/@volta");
            if !Path::new(&v).exists() {
                rodar(&["btrfs", "subvolume", "create", &v])?;
            }
            std::fs::create_dir_all(format!("{v}/1")).map_err(|e| e.to_string())?;
            rodar(&["btrfs", "subvolume", "snapshot", "-r", &format!("{TOPO}/@"), &format!("{v}/1/raiz")])?;
            let agora = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let kernel = ler(Path::new("/proc/sys/kernel/osrelease"));
            escrever(Path::new(&format!("{v}/1/info")), &format!("data={agora}\ntipo=manual\ndesc={desc}\nkernel={}\npacotes=0\n", kernel.trim()))
        })();
        let _ = rodar(&["umount", TOPO]);
        r?;
        dizer(&format!("      ponto 1 criado (btrfs-progs) em {:.0} ms", ini.elapsed().as_secs_f64() * 1000.0));
        Ok(())
    }
}

/// Kernels instalados em `raiz` que têm /boot/vmlinuz-K, do mais novo pro mais velho.
fn kernels(raiz: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(raiz.join("usr/lib/modules"))
        .map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    v.retain(|k| raiz.join(format!("boot/vmlinuz-{k}")).exists());
    v.sort_by(|a, b| versao(b).cmp(&versao(a)));
    v
}

/// Gera o initramfs em `raiz` (a instalação em /mnt/nula, ou "/" no sistema já
/// instalado). `so_este_pc` liga o dracut --hostonly e deixa a config em
/// /etc/dracut.conf.d pra valer também quando o kernel atualizar; o contrário
/// apaga essa config e gera o genérico, que boota em qualquer PC.
/// `todos` refaz todos os kernels; senão só o mais novo (a instalação só tem um).
pub fn refazer_initramfs(raiz: &str, so_este_pc: bool, todos: bool) -> Result<Vec<String>, String> {
    let r = Path::new(raiz);
    let mut ks = kernels(r);
    if ks.is_empty() {
        return Err(format!("não achei kernel em {raiz}/usr/lib/modules com /boot/vmlinuz"));
    }
    if !todos {
        ks.truncate(1);
    }
    let conf = r.join(gerar::DRACUT_SO_ESTE_PC_ARQ);
    if so_este_pc {
        escrever(&conf, gerar::DRACUT_SO_ESTE_PC)?;
    } else if conf.exists() {
        std::fs::remove_file(&conf).map_err(|e| format!("não apaguei {}: {e}", conf.display()))?;
    }
    let modo = if so_este_pc { "--hostonly" } else { "--no-hostonly" };
    for k in &ks {
        let img = format!("/boot/initramfs-{k}.img");
        if raiz == "/" {
            rodar(&["dracut", modo, "--force", &img, k])?;
        } else {
            no_alvo(raiz, &["dracut", modo, "--force", &img, k])?;
        }
    }
    Ok(ks)
}

fn efivars_gravavel() -> bool {
    std::fs::metadata("/sys/firmware/efi/efivars").map(|m| !m.permissions().readonly()).unwrap_or(false)
        && Command::new("test").args(["-w", "/sys/firmware/efi/efivars"]).status().map(|s| s.success()).unwrap_or(false)
}

/// Usuário da live (o mklive grava em /etc/default/live.conf: USERNAME=anon).
fn gerar_usuario_live(live_conf: &str) -> String {
    crate::conf::ler_pares(live_conf).get("USERNAME").cloned().filter(|u| crate::conf::usuario_valido(u).is_ok()).unwrap_or_else(|| "anon".into())
}

/// "6.12.9_1" -> [6, 12, 9, 1], pra ordenar versões de kernel.
fn versao(s: &str) -> Vec<u64> {
    s.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).map(|p| p.parse().unwrap_or(0)).collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ordena_kernel() {
        let mut v = vec!["6.9.1_1", "6.12.9_1", "6.12.10_1"];
        v.sort_by(|a, b| versao(a).cmp(&versao(b)));
        assert_eq!(v.last(), Some(&"6.12.10_1"));
    }

    #[test]
    fn usuario_da_live() {
        assert_eq!(gerar_usuario_live("USERNAME=anon\nPASSWORD=x\n"), "anon");
        assert_eq!(gerar_usuario_live(""), "anon");
        assert_eq!(gerar_usuario_live("USERNAME=\"$(rm)\""), "anon");
    }

    #[test]
    fn disco_nvme() {
        let c = comandos_disco("/dev/nvme0n1");
        assert_eq!(c[3].last().unwrap(), "/dev/nvme0n1p2");
        assert_eq!(c[4].last().unwrap(), "/dev/nvme0n1p3");
    }
}
