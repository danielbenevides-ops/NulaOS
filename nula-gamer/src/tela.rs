//! RX 580 parada com a memória no máximo.
//!
//! O amdgpu só troca o clock da memória durante o blanking vertical. Na Polaris 20 com GDDR5 ele
//! precisa de pelo menos 450 µs (smu7_hwmgr.c, smu7_vblank_too_short); com menos, a memória fica
//! presa em 2000 MHz e a placa gasta ~27 W parada em vez de ~6 W (relato drm/amd #1412).
//! Monitor de 144 Hz com EDID "apertado" costuma dar uns 200 µs.
//!
//! - `checar`: lê o EDID, calcula o blanking de cada modo e, pros curtos, imprime um modo CVT-RB
//!   (blanking ≥ 460 µs por definição) pronto pro bloco `output` do niri.
//! - daemon: fora do jogo, se a memória está no nível de cima com a GPU parada por 60 s, avisa.
//!
//! E o C6 da CPU: sem ele o Ryzen parado não baixa a tensão (~0,82 V em vez de 0,4–0,5 V).

use crate::ajustes::r;
use std::fs;
use std::path::Path;
use std::time::Instant;

pub const LIMITE_US: f64 = 450.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Modo {
    pub pclk_khz: u32,
    pub h: u32,
    pub hblank: u32,
    pub v: u32,
    pub vblank: u32,
}

impl Modo {
    pub fn htotal(&self) -> u32 {
        self.h + self.hblank
    }
    pub fn vtotal(&self) -> u32 {
        self.v + self.vblank
    }
    pub fn hz(&self) -> f64 {
        self.pclk_khz as f64 * 1000.0 / (self.htotal() as f64 * self.vtotal() as f64)
    }
    pub fn blanking_us(&self) -> f64 {
        self.vblank as f64 * self.htotal() as f64 / (self.pclk_khz as f64 / 1000.0)
    }
}

/// um descritor de timing detalhado (18 bytes) do EDID
fn dtd(b: &[u8]) -> Option<Modo> {
    if b.len() < 18 {
        return None;
    }
    let pclk = u16::from_le_bytes([b[0], b[1]]) as u32 * 10;
    if pclk == 0 {
        return None;
    }
    let m = Modo {
        pclk_khz: pclk,
        h: b[2] as u32 | ((b[4] as u32 & 0xF0) << 4),
        hblank: b[3] as u32 | ((b[4] as u32 & 0x0F) << 8),
        v: b[5] as u32 | ((b[7] as u32 & 0xF0) << 4),
        vblank: b[6] as u32 | ((b[7] as u32 & 0x0F) << 8),
    };
    (m.h > 0 && m.v > 0).then_some(m)
}

/// todos os modos detalhados: bloco base e extensões CTA-861
pub fn modos_edid(e: &[u8]) -> Vec<Modo> {
    let mut v = vec![];
    if e.len() < 128 || e[..8] != [0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0] {
        return v;
    }
    for i in 0..4 {
        v.extend(dtd(&e[54 + 18 * i..72 + 18 * i]));
    }
    for blk in e.chunks(128).skip(1) {
        if blk.len() < 128 || blk[0] != 0x02 {
            continue;
        }
        let d = blk[2] as usize;
        if d < 4 {
            continue;
        }
        let mut o = d;
        while o + 18 <= 127 {
            match dtd(&blk[o..o + 18]) {
                Some(m) => v.push(m),
                None => break,
            }
            o += 18;
        }
    }
    v.dedup();
    v
}

/// CVT com blanking reduzido (v1): blanking vertical mínimo de 460 µs, hblank fixo de 160 px.
pub fn cvt_rb(h: u32, v: u32, hz: f64) -> (f64, String) {
    let hper = (1e6 / hz - 460.0) / v as f64;
    let vbi = ((460.0 / hper).floor() as u32 + 1).max(3 + 5 + 6);
    let (vt, ht) = (v + vbi, h + 160);
    let pclk = 0.25 * (hz * vt as f64 * ht as f64 / 1e6 / 0.25).floor();
    let ml = format!(
        "modeline {:.2} {} {} {} {} {} {} {} {} \"+hsync\" \"-vsync\"",
        pclk,
        h,
        h + 48,
        h + 80,
        ht,
        v,
        v + 3,
        v + 8,
        vt
    );
    (pclk, ml)
}

/// Relatório do `checar` pras telas ligadas.
pub fn relatorio_telas() -> Vec<String> {
    let mut out = vec![];
    let Ok(rd) = fs::read_dir(r("/sys/class/drm")) else { return out };
    let mut saidas: Vec<_> = rd.flatten().map(|e| e.path()).filter(|p| p.join("edid").exists()).collect();
    saidas.sort();
    for s in saidas {
        let ligada = fs::read_to_string(s.join("status")).map(|x| x.trim() == "connected").unwrap_or(false);
        let edid = fs::read(s.join("edid")).unwrap_or_default();
        if !ligada || edid.is_empty() {
            continue;
        }
        let nome = s.file_name().unwrap_or_default().to_string_lossy().to_string();
        let modos = modos_edid(&edid);
        if modos.is_empty() {
            out.push(format!("tela {}: EDID sem modo detalhado", nome));
            continue;
        }
        for m in &modos {
            let us = m.blanking_us();
            let hz = m.hz();
            let ok = us >= LIMITE_US;
            out.push(format!(
                "tela {}: {}x{} a {:.0} Hz, blanking {:.0} µs -> {}",
                nome,
                m.h,
                m.v,
                hz,
                us,
                if ok { "ok, a memória da RX 580 pode baixar" } else { "curto: memória da RX 580 presa no máximo parada" }
            ));
            if !ok {
                let (pclk, ml) = cvt_rb(m.h, m.v, hz.round());
                out.push(format!("  no niri, dentro de output \"{}\":  {}", nome.splitn(2, '-').nth(1).unwrap_or(&nome), ml));
                if pclk > 600.0 && nome.contains("HDMI") {
                    out.push("  esse modo passa de 600 MHz: só funciona por DisplayPort".into());
                }
            }
        }
    }
    out
}

/// estados de ocioso da CPU0; avisa se o mais fundo (C2 do ACPI = CC6 no Zen) não existe ou está desligado
pub fn relatorio_c6() -> Vec<String> {
    let base = r("/sys/devices/system/cpu/cpu0/cpuidle");
    let mut estados: Vec<(String, bool)> = vec![];
    for i in 0..10 {
        let d = base.join(format!("state{}", i));
        let Ok(n) = fs::read_to_string(d.join("name")) else { break };
        let off = fs::read_to_string(d.join("disable")).map(|x| x.trim() == "1").unwrap_or(false);
        estados.push((n.trim().to_string(), off));
    }
    if estados.is_empty() {
        return vec!["cpu ocioso: sem cpuidle (driver não carregou?)".into()];
    }
    let lista: Vec<String> = estados.iter().map(|(n, o)| if *o { format!("{}(desligado)", n) } else { n.clone() }).collect();
    let mut v = vec![format!("cpu ocioso: {}", lista.join(" "))];
    let fundo = estados.iter().any(|(n, o)| !o && (n == "C2" || n == "C3" || n.contains("C6")));
    if !fundo {
        v.push("  aviso: sem C6 a CPU parada não baixa a tensão. Na BIOS: Global C-state Control = Auto/Enabled".into());
    }
    v
}

/// nível atual e se é o de cima, de pp_dpm_mclk
pub fn mclk_no_topo(gpu: &Path) -> Option<bool> {
    let t = fs::read_to_string(gpu.join("pp_dpm_mclk")).ok()?;
    let linhas: Vec<&str> = t.lines().filter(|l| !l.trim().is_empty()).collect();
    if linhas.len() < 2 {
        return None;
    }
    let atual = linhas.iter().position(|l| l.trim_end().ends_with('*'))?;
    Some(atual == linhas.len() - 1)
}

#[derive(Default)]
pub struct Vigia {
    desde: Option<Instant>,
    pub aviso: Option<String>,
}

impl Vigia {
    /// chamado a cada amostra fora do jogo; devolve a mensagem uma vez, quando o aviso aparece
    pub fn amostra(&mut self, gpus: &[std::path::PathBuf], gpu_pct: f32) -> Option<String> {
        let preso = gpu_pct < 5.0 && gpus.iter().any(|g| mclk_no_topo(g) == Some(true));
        if !preso {
            self.desde = None;
            return None;
        }
        let d = *self.desde.get_or_insert_with(Instant::now);
        if self.aviso.is_none() && d.elapsed().as_secs() >= 60 {
            let m = "memória da GPU presa no máximo com a placa parada (gasta ~20 W à toa): rode nula-gamer checar".to_string();
            self.aviso = Some(m.clone());
            return Some(m);
        }
        None
    }

    pub fn zerar(&mut self) {
        self.desde = None;
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn edid_com(m: &[u8; 18]) -> Vec<u8> {
        let mut e = vec![0u8; 128];
        e[..8].copy_from_slice(&[0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0]);
        e[54..72].copy_from_slice(m);
        e
    }

    #[test]
    fn blanking_e_cvt() {
        // 1080p144 apertado: 332,75 MHz, 2080x1111 (hblank 160, vblank 31)
        let pclk = (332_750 / 10) as u16;
        let mut d = [0u8; 18];
        d[..2].copy_from_slice(&pclk.to_le_bytes());
        d[2] = (1920 & 0xFF) as u8;
        d[3] = 160;
        d[4] = (((1920 >> 8) << 4) | (160 >> 8)) as u8;
        d[5] = (1080 & 0xFF) as u8;
        d[6] = 31;
        d[7] = (((1080 >> 8) << 4) | (31 >> 8)) as u8;
        let m = modos_edid(&edid_com(&d));
        assert_eq!(m.len(), 1);
        assert!((m[0].hz() - 144.0).abs() < 0.1);
        let us = m[0].blanking_us();
        assert!(us > 190.0 && us < 200.0, "{}", us);
        let (pclk, ml) = cvt_rb(1920, 1080, 144.0);
        assert!((pclk - 346.5).abs() < 0.01, "{}", pclk);
        assert!(ml.contains("1920 1968 2000 2080 1080 1083 1088 1157"), "{}", ml);
        // o CVT-RB passa na regra do driver
        let vb = 1157 - 1080;
        assert!(vb as f64 * 2080.0 / pclk >= LIMITE_US);
        // 1080p60 oficial bate com o CVT-RB conhecido (138,50 MHz)
        assert!((cvt_rb(1920, 1080, 60.0).0 - 138.5).abs() < 0.01);
    }
}
