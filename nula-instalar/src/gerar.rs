//! Arquivos de configuração que o instalador escreve. Tudo aqui é texto puro,
//! sem tocar no disco, pra dar pra testar com `cargo test`.

pub const OPCOES_BTRFS: &str = "compress=zstd:1,noatime";

/// Subvolumes no topo do btrfs e onde cada um monta. `@` é a raiz que o volta usa.
pub const SUBVOLUMES: [(&str, &str); 4] = [("@", "/"), ("@home", "/home"), ("@log", "/var/log"), ("@cache", "/var/cache")];

pub fn fstab(uuid_raiz: &str, uuid_efi: &str) -> String {
    let mut s = String::from("# NulaOS — gerado pelo nula-instalar\n");
    for (sv, ponto) in SUBVOLUMES {
        s += &format!("UUID={uuid_raiz}  {ponto:<11} btrfs  subvol={sv},{OPCOES_BTRFS}  0 0\n");
    }
    s += &format!("UUID={uuid_efi}   /boot/efi   vfat   defaults,umask=0077  0 2\n");
    s += "tmpfs  /tmp  tmpfs  defaults,nosuid,nodev  0 0\n";
    s
}

pub fn hosts(maquina: &str) -> String {
    format!("127.0.0.1  localhost\n::1        localhost\n127.0.1.1  {maquina}\n")
}

/// Tira as linhas com essas chaves (KEY=...) e põe as novas no fim.
pub fn trocar_chaves(texto: &str, novas: &[(&str, String)]) -> String {
    let mut s: String = texto
        .lines()
        .filter(|l| !novas.iter().any(|(k, _)| l.trim_start().starts_with(&format!("{k}="))))
        .map(|l| format!("{l}\n"))
        .collect();
    for (k, v) in novas {
        s += &format!("{k}={v}\n");
    }
    s
}

pub fn rc_conf(antigo: &str, teclado: &str, relogio_local: bool) -> String {
    let hw = if relogio_local { "localtime" } else { "UTC" };
    let s = trocar_chaves(antigo, &[("KEYMAP", format!("\"{teclado}\"")), ("HARDWARECLOCK", format!("\"{hw}\""))]);
    // o fuso agora vem do /etc/localtime
    s.lines().filter(|l| !l.starts_with("TIMEZONE=")).map(|l| format!("{l}\n")).collect()
}

pub fn grub_default(antigo: &str, teste: bool) -> String {
    let extra = if teste { " console=ttyS0,115200 console=tty0" } else { "" };
    trocar_chaves(
        antigo,
        &[
            ("GRUB_DISTRIBUTOR", "\"NulaOS\"".into()),
            ("GRUB_TIMEOUT", "3".into()),
            // rootflags=subvol=@: o `volta voltar` troca o @ e o próximo boot já sobe nele
            ("GRUB_CMDLINE_LINUX_DEFAULT", format!("\"loglevel=4 rootflags=subvol=@{extra}\"")),
            ("GRUB_DISABLE_OS_PROBER", "false".into()),
        ],
    )
}

/// /etc/grub.d/41_nula_windows: entrada do Windows no menu do GRUB, procurada
/// na hora do boot (o bootmgfw.efi em qualquer disco). Só aparece se o
/// os-prober não achou o Windows, pra não ficar duas vezes.
pub const GRUB_WINDOWS: &str = r#"#!/bin/sh
# NulaOS (nula-instalar): Windows no menu do GRUB, se existir em algum disco.
set -e
if command -v os-prober >/dev/null 2>&1 && [ "${GRUB_DISABLE_OS_PROBER:-false}" != true ] \
	&& os-prober 2>/dev/null | grep -qi windows; then
	exit 0
fi
cat <<'EOF'
if [ "${grub_platform}" = "efi" ]; then
	insmod part_gpt
	insmod fat
	insmod chain
	if search --no-floppy --file --set=nula_win /EFI/Microsoft/Boot/bootmgfw.efi; then
		menuentry "Windows" --class windows --class os {
			search --no-floppy --file --set=root /EFI/Microsoft/Boot/bootmgfw.efi
			chainloader /EFI/Microsoft/Boot/bootmgfw.efi
		}
	fi
fi
EOF
"#;

/// Números (Boot0003 -> "0003") das entradas da NVRAM com esse nome exato, na
/// saída do `efibootmgr`.
pub fn entradas_efi(saida: &str, nome: &str) -> Vec<String> {
    let mut v = Vec::new();
    for l in saida.lines() {
        let Some(resto) = l.strip_prefix("Boot") else { continue };
        if resto.len() < 5 || !resto[..4].chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        let r = resto[4..].trim_start_matches('*').trim_start();
        // depois do nome vem um tab e o caminho (efibootmgr novo) ou nada
        let rotulo = r.split('\t').next().unwrap_or("").trim_end();
        let rotulo = rotulo.split("  ").next().unwrap_or("").trim_end();
        if rotulo == nome {
            v.push(resto[..4].to_string());
        }
    }
    v
}

/// Sem /dev/disk/by-uuid no chroot o grub-mkconfig escreve root=/dev/vdb3, que
/// muda de nome quando o pendrive sai. Troca pelo UUID. Devolve o texto novo e
/// se ainda sobrou algum root=/dev/.
pub fn grub_cfg_por_uuid(cfg: &str, part_raiz: &str, uuid: &str) -> (String, bool) {
    let mut out = String::with_capacity(cfg.len());
    let agulha = format!("root={part_raiz}");
    let mut resto = cfg;
    while let Some(i) = resto.find(&agulha) {
        let depois = &resto[i + agulha.len()..];
        // só troca se o nome terminou (vdb3 e não vdb30)
        if depois.chars().next().is_none_or(|c| c.is_whitespace() || c == '\'' || c == '"') {
            out += &resto[..i];
            out += &format!("root=UUID={uuid}");
        } else {
            out += &resto[..i + agulha.len()];
        }
        resto = depois;
    }
    out += resto;
    let sobrou = out.contains("root=/dev/");
    (out, sobrou)
}

/// Descomenta o idioma no /etc/default/libc-locales do Void.
pub fn libc_locales(antigo: &str, idioma: &str) -> String {
    antigo
        .lines()
        .map(|l| match l.strip_prefix('#') {
            Some(r) if r.starts_with(&format!("{idioma} ")) => format!("{r}\n"),
            _ => format!("{l}\n"),
        })
        .collect()
}

pub fn greetd(greeter: &str, usuario: &str, entrar_sozinho: bool) -> String {
    let mut s = String::from("# NulaOS: login (gerado pelo nula-instalar)\n[terminal]\nvt = 7\n\n[default_session]\n");
    s += "command = \"tuigreet --time --remember --asterisks --greeting 'NulaOS' --cmd nula-sessao\"\n";
    s += &format!("user = \"{greeter}\"\n");
    if entrar_sozinho {
        s += &format!("\n[initial_session]\ncommand = \"nula-sessao\"\nuser = \"{usuario}\"\n");
    }
    s
}

/// Config do dracut pro initramfs só deste PC. Fica no sistema instalado pra
/// valer também nas atualizações de kernel. O root vem da linha do GRUB
/// (hostonly_cmdline=no), então o `volta voltar` continua funcionando.
pub const DRACUT_SO_ESTE_PC_ARQ: &str = "etc/dracut.conf.d/10-nula-este-pc.conf";
pub const DRACUT_SO_ESTE_PC: &str = "# NulaOS: initramfs só com o que este PC usa (menor, instala e boota mais rápido).
# Trocou de PC ou de placa? Antes de mover o disco rode:
#   sudo nula-instalar --initramfs generico
hostonly=\"yes\"
hostonly_cmdline=\"no\"
";

pub const POLKIT_WHEEL: &str = "polkit.addAdminRule(function(action, subject) {\n    return [\"unix-group:wheel\"];\n});\n";
pub const SUDOERS_WHEEL: &str = "%wheel ALL=(ALL:ALL) ALL\n";
pub const ISSUE: &str = "\n  ∅  NulaOS  \\r  (\\l)\n\n";

/// Agetty da live entra sozinho com o usuário da live; no sistema instalado, não.
pub fn agetty_sem_autologin(conf: &str, usuario_live: &str) -> String {
    conf.replace(&format!("--noclear -a {usuario_live}"), "--noclear")
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn fstab_tem_os_quatro_subvolumes_e_a_efi() {
        let f = fstab("RAIZ-1", "EFI-2");
        for sv in ["subvol=@,", "subvol=@home,", "subvol=@log,", "subvol=@cache,"] {
            assert!(f.contains(sv), "{sv}");
        }
        assert_eq!(f.matches("UUID=RAIZ-1").count(), 4);
        assert!(f.contains("UUID=EFI-2   /boot/efi"));
        assert!(f.contains("compress=zstd:1,noatime"));
    }

    #[test]
    fn grub_default_troca_e_nao_duplica() {
        let a = "GRUB_DEFAULT=0\nGRUB_TIMEOUT=5\nGRUB_CMDLINE_LINUX_DEFAULT=\"quiet\"\n";
        let b = grub_default(a, false);
        let c = grub_default(&b, true);
        assert_eq!(c.matches("GRUB_TIMEOUT=").count(), 1);
        assert_eq!(c.matches("GRUB_CMDLINE_LINUX_DEFAULT=").count(), 1);
        assert!(c.contains("rootflags=subvol=@ console=ttyS0"));
        assert!(c.contains("GRUB_DEFAULT=0"));
        assert!(!b.contains("console="));
    }

    #[test]
    fn grub_cfg_vira_uuid_sem_pegar_vizinho() {
        let cfg = "linux /vmlinuz root=/dev/vdb3 ro rootflags=subvol=@\nlinux /x root=/dev/vdb30 ro\nlinux /y root=/dev/vdb3\n";
        let (n, sobrou) = grub_cfg_por_uuid(cfg, "/dev/vdb3", "abc");
        assert!(n.contains("root=UUID=abc ro rootflags"));
        assert!(n.ends_with("root=UUID=abc\n"));
        assert!(n.contains("root=/dev/vdb30"));
        assert!(sobrou);
        let (_, sobrou2) = grub_cfg_por_uuid("root=/dev/nvme0n1p3 ro", "/dev/nvme0n1p3", "u");
        assert!(!sobrou2);
    }

    #[test]
    fn rc_conf_relogio_e_teclado() {
        let r = rc_conf("KEYMAP=\"us\"\nTIMEZONE=\"UTC\"\nFONT=x\n", "br-abnt2", true);
        assert_eq!(r, "FONT=x\nKEYMAP=\"br-abnt2\"\nHARDWARECLOCK=\"localtime\"\n");
        assert!(rc_conf("", "us", false).contains("HARDWARECLOCK=\"UTC\""));
    }

    #[test]
    fn locales() {
        let l = libc_locales("#en_US.UTF-8 UTF-8\n#pt_BR.UTF-8 UTF-8\n#pt_BR ISO-8859-1\n", "pt_BR.UTF-8");
        assert_eq!(l, "#en_US.UTF-8 UTF-8\npt_BR.UTF-8 UTF-8\n#pt_BR ISO-8859-1\n");
    }

    #[test]
    fn greetd_entrar_sozinho() {
        assert!(!greetd("_greeter", "dani", false).contains("initial_session"));
        let g = greetd("_greeter", "dani", true);
        assert!(g.contains("[initial_session]") && g.contains("user = \"dani\""));
    }

    #[test]
    fn agetty() {
        assert_eq!(agetty_sem_autologin("GETTY_ARGS=\"--noclear -a anon\"", "anon"), "GETTY_ARGS=\"--noclear\"");
    }

    #[test]
    fn acha_entrada_do_instalador() {
        let s = "BootCurrent: 0004\nBootNext: 0004\nBootOrder: 0000,0004\n\
                 Boot0000* Windows Boot Manager\tHD(1,GPT,...)/File(\\EFI\\Microsoft\\Boot\\bootmgfw.efi)\n\
                 Boot0004* NulaOS instalador\tHD(2,GPT,...)/File(\\EFI\\BOOT\\BOOTX64.EFI)\n\
                 Boot0005* NulaOS\tHD(2,GPT,...)\n\
                 Boot000A  NulaOS instalador\n";
        assert_eq!(entradas_efi(s, "NulaOS instalador"), vec!["0004", "000A"]);
        assert_eq!(entradas_efi(s, "NulaOS"), vec!["0005"]);
    }
}
