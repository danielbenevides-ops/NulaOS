//! Desenho em software num buffer XRGB8888: só o que os diálogos do Nula usam.
//! Borda suave pela distância até a forma (sem tabela, sem alocar).

static FONTE: &[u8] = include_bytes!("fonte.bin");
pub const FL: usize = 9;
pub const FA: usize = 18;

pub struct Tela<'a> {
    pub px: &'a mut [u32],
    pub l: usize,
    pub a: usize,
}

#[inline]
fn misturar(dst: u32, cor: u32, a: u32) -> u32 {
    if a >= 255 {
        return cor;
    }
    let inv = 255 - a;
    let c = |s: u32| (((cor >> s) & 0xff) * a + ((dst >> s) & 0xff) * inv) / 255;
    (c(16) << 16) | (c(8) << 8) | c(0)
}

impl<'a> Tela<'a> {
    pub fn new(px: &'a mut [u32], l: usize, a: usize) -> Self {
        Tela { px, l, a }
    }

    #[inline]
    fn pintar(&mut self, x: i32, y: i32, cor: u32, alfa: u32) {
        if x < 0 || y < 0 || x as usize >= self.l || y as usize >= self.a || alfa == 0 {
            return;
        }
        let i = y as usize * self.l + x as usize;
        self.px[i] = misturar(self.px[i], cor, alfa);
    }

    pub fn preencher(&mut self, cor: u32) {
        self.px.fill(cor);
    }

    pub fn retangulo(&mut self, x: i32, y: i32, l: i32, a: i32, cor: u32) {
        let x0 = x.max(0) as usize;
        let x1 = ((x + l).max(0) as usize).min(self.l);
        for yy in y.max(0)..(y + a).min(self.a as i32) {
            let base = yy as usize * self.l;
            if x0 < x1 {
                self.px[base + x0..base + x1].fill(cor);
            }
        }
    }

    /// Contorno de 1 px (linhas finas, estilo do Nula).
    pub fn moldura(&mut self, x: i32, y: i32, l: i32, a: i32, cor: u32) {
        self.retangulo(x, y, l, 1, cor);
        self.retangulo(x, y + a - 1, l, 1, cor);
        self.retangulo(x, y, 1, a, cor);
        self.retangulo(x + l - 1, y, 1, a, cor);
    }

    /// Anel (círculo vazado) de raio `r` e espessura `esp`.
    pub fn anel(&mut self, cx: f32, cy: f32, r: f32, esp: f32, cor: u32) {
        let m = (r + esp + 2.0) as i32;
        for y in (cy as i32 - m)..=(cy as i32 + m) {
            for x in (cx as i32 - m)..=(cx as i32 + m) {
                let d = ((x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy) - r).abs();
                let a = (esp / 2.0 + 0.5 - d).clamp(0.0, 1.0);
                self.pintar(x, y, cor, (a * 255.0) as u32);
            }
        }
    }

    pub fn ponto(&mut self, cx: f32, cy: f32, r: f32, cor: u32) {
        let m = (r + 2.0) as i32;
        for y in (cy as i32 - m)..=(cy as i32 + m) {
            for x in (cx as i32 - m)..=(cx as i32 + m) {
                let d = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy);
                let a = (r + 0.5 - d).clamp(0.0, 1.0);
                self.pintar(x, y, cor, (a * 255.0) as u32);
            }
        }
    }

    pub fn linha(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, esp: f32, cor: u32) {
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len2 = (dx * dx + dy * dy).max(1e-6);
        let m = esp + 2.0;
        let (xa, xb) = (x0.min(x1) - m, x0.max(x1) + m);
        let (ya, yb) = (y0.min(y1) - m, y0.max(y1) + m);
        for y in ya as i32..=yb as i32 {
            for x in xa as i32..=xb as i32 {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let t = (((px - x0) * dx + (py - y0) * dy) / len2).clamp(0.0, 1.0);
                let d = (px - (x0 + t * dx)).hypot(py - (y0 + t * dy));
                let a = (esp / 2.0 + 0.5 - d).clamp(0.0, 1.0);
                self.pintar(x, y, cor, (a * 255.0) as u32);
            }
        }
    }

    /// O símbolo do Nula: ∅ (anel cortado por uma diagonal).
    pub fn vazio(&mut self, cx: f32, cy: f32, r: f32, esp: f32, cor: u32) {
        self.anel(cx, cy, r, esp, cor);
        let k = r * 1.2 * std::f32::consts::FRAC_1_SQRT_2;
        self.linha(cx - k, cy + k, cx + k, cy - k, esp, cor);
    }

    /// Texto (Latin-1; o resto vira '?'). Devolve a largura em px.
    pub fn texto(&mut self, x: i32, y: i32, t: &str, cor: u32) -> i32 {
        let mut cx = x;
        for ch in t.chars() {
            let c = ch as u32;
            let c = if (32..=255).contains(&c) && !(127..160).contains(&c) { c } else { '?' as u32 };
            let g = &FONTE[(c as usize - 32) * FL * FA..(c as usize - 31) * FL * FA];
            for gy in 0..FA {
                for gx in 0..FL {
                    let a = g[gy * FL + gx] as u32;
                    if a > 0 {
                        self.pintar(cx + gx as i32, y + gy as i32, cor, a);
                    }
                }
            }
            cx += FL as i32;
        }
        cx - x
    }

    pub fn texto_centro(&mut self, cx: i32, y: i32, t: &str, cor: u32) {
        let w = largura(t);
        self.texto(cx - w / 2, y, t, cor);
    }
}

pub fn largura(t: &str) -> i32 {
    (t.chars().count() * FL) as i32
}

/// Quebra `t` em linhas de até `max` caracteres (por palavra).
pub fn quebrar(t: &str, max: usize) -> Vec<String> {
    let mut v = Vec::new();
    let mut l = String::new();
    for p in t.split_whitespace() {
        if !l.is_empty() && l.chars().count() + 1 + p.chars().count() > max {
            v.push(std::mem::take(&mut l));
        }
        if !l.is_empty() {
            l.push(' ');
        }
        l.push_str(p);
    }
    if !l.is_empty() {
        v.push(l);
    }
    v
}
