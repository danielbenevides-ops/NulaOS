//! SHA-1 e SHA-256 escritos à mão (sem crates: o crates.io não estava acessível aqui) e o hash
//! Authenticode de arquivos PE (.sys, .dll, .exe), que é o que o catálogo (.cat) de um driver guarda.

pub fn sha1(d: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    for bloco in preparar(d).chunks(64) {
        let mut w = [0u32; 80];
        for i in 0..16 { w[i] = u32::from_be_bytes(bloco[i * 4..i * 4 + 4].try_into().unwrap()); }
        for i in 16..80 { w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1); }
        let (mut a, mut b, mut c, mut dd, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & dd), 0x5A827999),
                20..=39 => (b ^ c ^ dd, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & dd) | (c & dd), 0x8F1BBCDC),
                _ => (b ^ c ^ dd, 0xCA62C1D6u32),
            };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*wi);
            e = dd; dd = c; c = b.rotate_left(30); b = a; a = t;
        }
        for (x, y) in h.iter_mut().zip([a, b, c, dd, e]) { *x = x.wrapping_add(y); }
    }
    let mut o = [0u8; 20];
    for (i, x) in h.iter().enumerate() { o[i * 4..i * 4 + 4].copy_from_slice(&x.to_be_bytes()); }
    o
}

const K256: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256(d: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    for bloco in preparar(d).chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 { w[i] = u32::from_be_bytes(bloco[i * 4..i * 4 + 4].try_into().unwrap()); }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K256[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [t1.wrapping_add(t2), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for (x, y) in h.iter_mut().zip(v) { *x = x.wrapping_add(y); }
    }
    let mut o = [0u8; 32];
    for (i, x) in h.iter().enumerate() { o[i * 4..i * 4 + 4].copy_from_slice(&x.to_be_bytes()); }
    o
}

/// Padding padrão de SHA-1/SHA-2 (blocos de 64 bytes, tamanho em bits big-endian no fim).
/// Copia o arquivo inteiro: tudo bem pros tamanhos de driver (dezenas de MB).
fn preparar(d: &[u8]) -> Vec<u8> {
    let mut m = Vec::with_capacity(d.len() + 72);
    m.extend_from_slice(d);
    m.push(0x80);
    while m.len() % 64 != 56 { m.push(0); }
    m.extend_from_slice(&((d.len() as u64) * 8).to_be_bytes());
    m
}

fn u16le(d: &[u8], o: usize) -> Option<usize> { d.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize) }
fn u32le(d: &[u8], o: usize) -> Option<usize> { d.get(o..o + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize) }

/// Partes de um PE que entram no hash Authenticode: tudo, menos o CheckSum, a entrada do diretório
/// de certificados e os próprios certificados (a assinatura embutida, que fica no fim do arquivo).
/// None = não é um PE válido.
pub fn pe_partes(d: &[u8]) -> Option<Vec<std::ops::Range<usize>>> {
    if d.get(0..2)? != b"MZ" { return None; }
    let pe = u32le(d, 0x3c)?;
    if d.get(pe..pe + 4)? != b"PE\0\0" { return None; }
    let opt = pe + 24;
    let dirs = match u16le(d, opt)? { 0x10b => opt + 96, 0x20b => opt + 112, _ => return None };
    let soma = opt + 64;
    let cert_dir = dirs + 4 * 8;
    let n_dirs = u32le(d, dirs - 4)?;
    let (cert_ini, cert_tam) = if n_dirs > 4 { (u32le(d, cert_dir)?, u32le(d, cert_dir + 4)?) } else { (0, 0) };
    let fim = if cert_tam > 0 && cert_ini + cert_tam <= d.len() && cert_ini > cert_dir + 8 { cert_ini } else { d.len() };
    if cert_dir + 8 > fim { return None; }
    let mut p = vec![0..soma, soma + 4..cert_dir, cert_dir + 8..fim];
    if cert_tam > 0 && cert_ini + cert_tam < d.len() { p.push(cert_ini + cert_tam..d.len()); }
    Some(p)
}

pub fn pe_sha1(d: &[u8]) -> Option<[u8; 20]> {
    let v: Vec<u8> = pe_partes(d)?.into_iter().flat_map(|r| d[r].to_vec()).collect();
    Some(sha1(&v))
}
pub fn pe_sha256(d: &[u8]) -> Option<[u8; 32]> {
    let v: Vec<u8> = pe_partes(d)?.into_iter().flat_map(|r| d[r].to_vec()).collect();
    Some(sha256(&v))
}

#[cfg(test)]
pub fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn vetores_conhecidos() {
        assert_eq!(hex(&sha1(b"abc")), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(hex(&sha1(b"")), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(hex(&sha256(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let longo = vec![b'a'; 1_000_000];
        assert_eq!(hex(&sha256(&longo)), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
        assert_eq!(hex(&sha1(&longo)), "34aa973cd4c4daa4f61eeb2bdbad27316534016f");
    }
}
