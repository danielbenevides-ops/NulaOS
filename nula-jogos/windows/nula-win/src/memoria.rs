//! Lê os pentes de RAM (só leitura) e diz se estão em dois canais e na velocidade de fábrica.
//! No 4600G isso pesa em dobro: a CPU e a Vega (que gera os quadros) usam a mesma memória.

#[derive(Debug, PartialEq)]
pub struct Pente { pub lugar: String, pub gb: u64, pub nominal: u32, pub atual: u32 }

/// Linhas "lugar|bytes|Speed|ConfiguredClockSpeed" (saída do PowerShell).
pub fn ler(texto: &str) -> Vec<Pente> {
    texto.lines().filter_map(|l| {
        let c: Vec<&str> = l.trim().split('|').collect();
        if c.len() != 4 { return None; }
        Some(Pente { lugar: c[0].trim().to_string(), gb: c[1].trim().parse::<u64>().ok()? >> 30,
                     nominal: c[2].trim().parse().unwrap_or(0), atual: c[3].trim().parse().unwrap_or(0) })
    }).collect()
}

/// Canal pelo nome do slot: "DIMM_A2"/"ChannelA-DIMM1"/"A1" -> 'A'.
pub fn canal(lugar: &str) -> Option<char> {
    let u = lugar.to_uppercase();
    if let Some(p) = u.find("CHANNEL") { return u[p + 7..].trim_start_matches([' ', '_', '-']).chars().next().filter(|c| c.is_ascii_alphabetic()); }
    let fim = u.rsplit(|c: char| c == '_' || c == ' ' || c == '-').next().unwrap_or(&u);
    let mut cs = fim.chars();
    match (cs.next(), cs.next()) { (Some(a), Some(d)) if a.is_ascii_alphabetic() && d.is_ascii_digit() => Some(a), _ => None }
}

pub fn avaliar(ps: &[Pente]) -> String {
    if ps.is_empty() { return "não consegui ler os pentes".into(); }
    let mut s: String = ps.iter().map(|p| format!("{}: {} GB, padrão do pente {} MT/s, rodando a {} MT/s\n", p.lugar, p.gb, p.nominal, p.atual)).collect();
    let mut canais: Vec<char> = ps.iter().filter_map(|p| canal(&p.lugar)).collect();
    canais.sort(); canais.dedup();
    if ps.len() == 1 {
        s += "UM PENTE SÓ: a memória roda em um canal, metade da banda. É o ganho mais barato do PC: um segundo pente igual.\n";
    } else if canais.len() == 1 {
        s += "ATENÇÃO: os pentes parecem estar no mesmo canal. Veja no manual da placa-mãe os slots certos pra dois pentes (quase sempre A2 e B2).\n";
    } else if canais.len() >= 2 {
        s += "dois canais: ok.\n";
    } else {
        s += "não deu pra saber os canais pelo nome dos slots; confira no CPU-Z (aba Memory, Channel # = Dual).\n";
    }
    let atual = ps.iter().map(|p| p.atual).min().unwrap_or(0);
    let nominal = ps.iter().map(|p| p.nominal).min().unwrap_or(0);
    if atual > 0 && nominal > atual {
        s += &format!("a memória está abaixo do que os pentes aguentam ({atual} de {nominal} MT/s): ligue o XMP/DOCP na BIOS (RAM-4600G.md).\n");
    } else if atual > 0 && atual < 3200 {
        s += &format!("{atual} MT/s é pouco pro 4600G. Se o pente é de 3200 ou mais (olhe a etiqueta), ligue o XMP/DOCP; senão, o guia RAM-4600G.md mostra como tentar mais com segurança.\n");
    }
    s
}

#[cfg(windows)]
pub fn do_pc() -> String {
    let cmd = "Get-CimInstance Win32_PhysicalMemory | ForEach-Object { $_.DeviceLocator + '|' + $_.Capacity + '|' + $_.Speed + '|' + $_.ConfiguredClockSpeed }";
    match std::process::Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", cmd]).output() {
        Ok(o) => avaliar(&ler(&String::from_utf8_lossy(&o.stdout))),
        Err(e) => format!("não rodei o PowerShell: {e}"),
    }
}

#[cfg(not(windows))]
pub fn do_pc() -> String { avaliar(&ler("DIMM_A2|8589934592|3200|2400\n")) }

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_e_avalia() {
        let ps = ler("DIMM_A2|8589934592|3200|2666\r\nDIMM_B2|8589934592|3200|2666\r\nlixo\n");
        assert_eq!(ps.len(), 2);
        assert_eq!(ps[0], Pente { lugar: "DIMM_A2".into(), gb: 8, nominal: 3200, atual: 2666 });
        let r = avaliar(&ps);
        assert!(r.contains("dois canais: ok") && r.contains("XMP"), "{r}");
        assert!(avaliar(&ps[..1]).contains("UM PENTE SÓ"));
        assert!(avaliar(&ler("DIMM_A1|8589934592|3200|3200\nDIMM_A2|8589934592|3200|3200\n")).contains("mesmo canal"));
        assert_eq!(canal("ChannelB-DIMM0"), Some('B'));
        assert_eq!(canal("DIMM 1"), None);
        assert!(!avaliar(&ler("A1|8589934592|3600|3600\nB1|8589934592|3600|3600\n")).contains("XMP"));
    }
}
