//! Discos: listar (pelo lsblk), nome das partições e se algo do disco está montado.

use std::process::Command;

#[derive(Debug, Clone, PartialEq)]
pub struct Disco {
    pub nome: String,
    pub bytes: u64,
    pub modelo: String,
    pub tran: String,
    pub removivel: bool,
}

impl Disco {
    pub fn tamanho(&self) -> String {
        tamanho(self.bytes)
    }
}

pub fn tamanho(b: u64) -> String {
    let g = b as f64 / 1_073_741_824.0;
    if g >= 1024.0 {
        format!("{:.1} TiB", g / 1024.0)
    } else if g >= 1.0 {
        format!("{g:.0} GiB")
    } else {
        format!("{:.0} MiB", b as f64 / 1_048_576.0)
    }
}

/// /dev/sda + 2 = /dev/sda2 ; /dev/nvme0n1 + 2 = /dev/nvme0n1p2
pub fn particao(disco: &str, n: u32) -> String {
    if disco.ends_with(|c: char| c.is_ascii_digit()) {
        format!("{disco}p{n}")
    } else {
        format!("{disco}{n}")
    }
}

/// Lê a saída de `lsblk -dpnbP -o NAME,SIZE,TYPE,TRAN,RM,MODEL`.
pub fn ler_lsblk(saida: &str) -> Vec<Disco> {
    let mut v = Vec::new();
    for l in saida.lines() {
        let campos = pares(l);
        let pega = |k: &str| campos.iter().find(|(a, _)| a == k).map(|(_, b)| b.clone()).unwrap_or_default();
        if pega("TYPE") != "disk" {
            continue;
        }
        let nome = pega("NAME");
        if ["/dev/loop", "/dev/zram", "/dev/ram", "/dev/sr"].iter().any(|p| nome.starts_with(p)) {
            continue;
        }
        v.push(Disco {
            bytes: pega("SIZE").parse().unwrap_or(0),
            modelo: pega("MODEL").trim().to_string(),
            tran: pega("TRAN"),
            removivel: pega("RM") == "1",
            nome,
        });
    }
    v
}

/// KEY="valor" KEY2="valor 2" (o lsblk escapa aspas como \x22)
fn pares(l: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut resto = l.trim();
    while let Some(eq) = resto.find("=\"") {
        let k = resto[..eq].trim().to_string();
        let depois = &resto[eq + 2..];
        let fim = depois.find('"').unwrap_or(depois.len());
        out.push((k, depois[..fim].replace("\\x20", " ").replace("\\x22", "\"")));
        resto = depois.get(fim + 1..).unwrap_or("");
    }
    out
}

pub fn listar() -> Vec<Disco> {
    match Command::new("lsblk").args(["-dpnbP", "-o", "NAME,SIZE,TYPE,TRAN,RM,MODEL"]).output() {
        Ok(o) => ler_lsblk(&String::from_utf8_lossy(&o.stdout)),
        Err(_) => Vec::new(),
    }
}

/// Fontes montadas (do /proc/self/mountinfo) que são o disco ou partições dele.
pub fn montagens_do_disco(mountinfo: &str, disco: &str) -> Vec<String> {
    let mut v = Vec::new();
    for l in mountinfo.lines() {
        let Some((a, b)) = l.split_once(" - ") else { continue };
        let fonte = b.split(' ').nth(1).unwrap_or("");
        let ponto = a.split(' ').nth(4).unwrap_or("");
        let eh_dele = fonte == disco
            || (fonte.starts_with(disco) && fonte[disco.len()..].trim_start_matches('p').chars().all(|c| c.is_ascii_digit()) && fonte.len() > disco.len());
        if eh_dele {
            v.push(format!("{fonte} em {ponto}"));
        }
    }
    v
}

/// O disco tem alguma partição montada (pelo nome ou por estar por baixo de
/// um holder, como o pendrive da ISO)? Usa o lsblk pra pegar os filhos.
pub fn em_uso(disco: &str) -> Vec<String> {
    let mut v = montagens_do_disco(&std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default(), disco);
    if let Ok(o) = Command::new("lsblk").args(["-lnpo", "NAME,MOUNTPOINTS", disco]).output() {
        for l in String::from_utf8_lossy(&o.stdout).lines() {
            let mut it = l.split_whitespace();
            if let (Some(n), Some(m)) = (it.next(), it.next()) {
                let s = format!("{n} em {m}");
                if !v.contains(&s) {
                    v.push(s);
                }
            }
        }
    }
    v
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn nomes_de_particao() {
        assert_eq!(particao("/dev/sda", 3), "/dev/sda3");
        assert_eq!(particao("/dev/vdb", 2), "/dev/vdb2");
        assert_eq!(particao("/dev/nvme0n1", 3), "/dev/nvme0n1p3");
        assert_eq!(particao("/dev/mmcblk0", 1), "/dev/mmcblk0p1");
    }

    #[test]
    fn le_lsblk() {
        let s = "NAME=\"/dev/sda\" SIZE=\"500107862016\" TYPE=\"disk\" TRAN=\"sata\" RM=\"0\" MODEL=\"Samsung\\x20SSD\\x20870\"\n\
                 NAME=\"/dev/loop0\" SIZE=\"1000\" TYPE=\"loop\" TRAN=\"\" RM=\"0\" MODEL=\"\"\n\
                 NAME=\"/dev/sr0\" SIZE=\"1000\" TYPE=\"rom\" TRAN=\"sata\" RM=\"1\" MODEL=\"DVD\"\n\
                 NAME=\"/dev/zram0\" SIZE=\"1000\" TYPE=\"disk\" TRAN=\"\" RM=\"0\" MODEL=\"\"\n\
                 NAME=\"/dev/nvme0n1\" SIZE=\"1000204886016\" TYPE=\"disk\" TRAN=\"nvme\" RM=\"0\" MODEL=\"WD\"\n";
        let d = ler_lsblk(s);
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].modelo, "Samsung SSD 870");
        assert_eq!(d[0].tamanho(), "466 GiB");
        assert_eq!(d[1].nome, "/dev/nvme0n1");
    }

    #[test]
    fn montagens() {
        let mi = "22 1 8:1 / / rw - ext4 /dev/sda1 rw\n\
                  23 1 8:16 / /mnt rw - btrfs /dev/sdb rw\n\
                  24 1 8:17 / /x rw - vfat /dev/sda10 rw\n\
                  25 1 9:1 / /y rw - ext4 /dev/sdab1 rw\n\
                  26 1 9:1 / /z rw - ext4 /dev/nvme0n1p2 rw\n";
        assert_eq!(montagens_do_disco(mi, "/dev/sda"), vec!["/dev/sda1 em /", "/dev/sda10 em /x"]);
        assert_eq!(montagens_do_disco(mi, "/dev/sdb"), vec!["/dev/sdb em /mnt"]);
        assert_eq!(montagens_do_disco(mi, "/dev/nvme0n1"), vec!["/dev/nvme0n1p2 em /z"]);
        assert!(montagens_do_disco(mi, "/dev/sdc").is_empty());
    }
}
