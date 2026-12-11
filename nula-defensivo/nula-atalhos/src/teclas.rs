//! Nomes de tecla (estilo sxhkd/X11) → código evdev do kernel.

pub const CTRL: u8 = 1;
pub const SHIFT: u8 = 2;
pub const ALT: u8 = 4;
pub const SUPER: u8 = 8;

/// Modificador de um código evdev (0 = não é modificador).
pub fn modificador(c: u16) -> u8 {
    match c {
        29 | 97 => CTRL,
        42 | 54 => SHIFT,
        56 | 100 => ALT,
        125 | 126 => SUPER,
        _ => 0,
    }
}

pub fn mod_por_nome(n: &str) -> Option<u8> {
    Some(match n {
        "ctrl" | "control" => CTRL,
        "shift" => SHIFT,
        "alt" | "mod1" => ALT,
        "super" | "mod4" | "logo" | "win" => SUPER,
        _ => return None,
    })
}

pub fn codigo(n: &str) -> Option<u16> {
    let n = n.to_ascii_lowercase();
    let b = n.as_bytes();
    if b.len() == 1 {
        let c = b[0];
        const LETRAS: &[u8; 26] = b"abcdefghijklmnopqrstuvwxyz";
        const COD: [u16; 26] = [30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17, 45, 21, 44];
        if let Some(i) = LETRAS.iter().position(|&l| l == c) {
            return Some(COD[i]);
        }
        if c.is_ascii_digit() {
            return Some(if c == b'0' { 11 } else { (c - b'0') as u16 + 1 });
        }
    }
    if let Some(f) = n.strip_prefix('f').and_then(|x| x.parse::<u16>().ok()) {
        return match f {
            1..=10 => Some(58 + f),
            11 => Some(87),
            12 => Some(88),
            _ => None,
        };
    }
    Some(match n.as_str() {
        "escape" | "esc" => 1,
        "minus" => 12,
        "equal" => 13,
        "backspace" => 14,
        "tab" => 15,
        "bracketleft" => 26,
        "bracketright" => 27,
        "return" | "enter" => 28,
        "semicolon" => 39,
        "apostrophe" => 40,
        "grave" => 41,
        "backslash" => 43,
        "comma" => 51,
        "period" => 52,
        "slash" => 53,
        "space" => 57,
        "print" | "sysrq" => 99,
        "home" => 102,
        "up" => 103,
        "prior" | "page_up" => 104,
        "left" => 105,
        "right" => 106,
        "end" => 107,
        "down" => 108,
        "next" | "page_down" => 109,
        "insert" => 110,
        "delete" => 111,
        "pause" => 119,
        "xf86audiomute" => 113,
        "xf86audiolowervolume" => 114,
        "xf86audioraisevolume" => 115,
        "xf86poweroff" => 116,
        "xf86audionext" => 163,
        "xf86audioplay" => 164,
        "xf86audioprev" => 165,
        "xf86monbrightnessdown" => 224,
        "xf86monbrightnessup" => 225,
        _ => return None,
    })
}
