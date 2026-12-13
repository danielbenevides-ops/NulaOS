//! MD5 (RFC 1321), como o lib/md5.c do util-linux (domínio público). Só o necessário pro
//! mcookie: atualizar aos pedaços e fechar.

pub struct Md5 {
    s: [u32; 4],
    buf: [u8; 64],
    nbuf: usize,
    total: u64,
}

// As constantes (floor(abs(sin(i+1)) * 2^32)) e as rotações estão escritas nos 64 passos do bloco().

impl Md5 {
    pub fn new() -> Md5 {
        Md5 { s: [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476], buf: [0; 64], nbuf: 0, total: 0 }
    }

    #[inline(always)]
    fn bloco(&mut self, b: &[u8]) {
        let b: &[u8; 64] = b.try_into().unwrap();
        let mut m = [0u32; 16];
        for (i, x) in m.iter_mut().enumerate() {
            *x = u32::from_le_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]]);
        }
        let [mut a, bb, mut c, mut d] = self.s;
        // 64 passos desenrolados (índices e rotações fixos, como as macros do lib/md5.c)
        macro_rules! p {
            ($a:ident, $b:ident, $c:ident, $d:ident, $f:expr, $k:expr, $g:expr, $r:expr) => {
                // a+m+k não depende do passo anterior: soma antes e só depois junta o f, pra
                // encurtar a cadeia (o black_box impede o LLVM de pôr a constante depois do f,
                // o que deixava o MD5 uns 15% mais lento que o do C)
                $a = $b.wrapping_add(
                    std::hint::black_box($a.wrapping_add(m[$g].wrapping_add($k))).wrapping_add($f).rotate_left($r),
                );
            };
        }
        let mut b = bb;
        p!(a, b, c, d, d ^ (b & (c ^ d)), 0xd76aa478, 0, 7);
        p!(d, a, b, c, c ^ (a & (b ^ c)), 0xe8c7b756, 1, 12);
        p!(c, d, a, b, b ^ (d & (a ^ b)), 0x242070db, 2, 17);
        p!(b, c, d, a, a ^ (c & (d ^ a)), 0xc1bdceee, 3, 22);
        p!(a, b, c, d, d ^ (b & (c ^ d)), 0xf57c0faf, 4, 7);
        p!(d, a, b, c, c ^ (a & (b ^ c)), 0x4787c62a, 5, 12);
        p!(c, d, a, b, b ^ (d & (a ^ b)), 0xa8304613, 6, 17);
        p!(b, c, d, a, a ^ (c & (d ^ a)), 0xfd469501, 7, 22);
        p!(a, b, c, d, d ^ (b & (c ^ d)), 0x698098d8, 8, 7);
        p!(d, a, b, c, c ^ (a & (b ^ c)), 0x8b44f7af, 9, 12);
        p!(c, d, a, b, b ^ (d & (a ^ b)), 0xffff5bb1, 10, 17);
        p!(b, c, d, a, a ^ (c & (d ^ a)), 0x895cd7be, 11, 22);
        p!(a, b, c, d, d ^ (b & (c ^ d)), 0x6b901122, 12, 7);
        p!(d, a, b, c, c ^ (a & (b ^ c)), 0xfd987193, 13, 12);
        p!(c, d, a, b, b ^ (d & (a ^ b)), 0xa679438e, 14, 17);
        p!(b, c, d, a, a ^ (c & (d ^ a)), 0x49b40821, 15, 22);
        p!(a, b, c, d, c ^ (d & (b ^ c)), 0xf61e2562, 1, 5);
        p!(d, a, b, c, b ^ (c & (a ^ b)), 0xc040b340, 6, 9);
        p!(c, d, a, b, a ^ (b & (d ^ a)), 0x265e5a51, 11, 14);
        p!(b, c, d, a, d ^ (a & (c ^ d)), 0xe9b6c7aa, 0, 20);
        p!(a, b, c, d, c ^ (d & (b ^ c)), 0xd62f105d, 5, 5);
        p!(d, a, b, c, b ^ (c & (a ^ b)), 0x02441453, 10, 9);
        p!(c, d, a, b, a ^ (b & (d ^ a)), 0xd8a1e681, 15, 14);
        p!(b, c, d, a, d ^ (a & (c ^ d)), 0xe7d3fbc8, 4, 20);
        p!(a, b, c, d, c ^ (d & (b ^ c)), 0x21e1cde6, 9, 5);
        p!(d, a, b, c, b ^ (c & (a ^ b)), 0xc33707d6, 14, 9);
        p!(c, d, a, b, a ^ (b & (d ^ a)), 0xf4d50d87, 3, 14);
        p!(b, c, d, a, d ^ (a & (c ^ d)), 0x455a14ed, 8, 20);
        p!(a, b, c, d, c ^ (d & (b ^ c)), 0xa9e3e905, 13, 5);
        p!(d, a, b, c, b ^ (c & (a ^ b)), 0xfcefa3f8, 2, 9);
        p!(c, d, a, b, a ^ (b & (d ^ a)), 0x676f02d9, 7, 14);
        p!(b, c, d, a, d ^ (a & (c ^ d)), 0x8d2a4c8a, 12, 20);
        p!(a, b, c, d, b ^ c ^ d, 0xfffa3942, 5, 4);
        p!(d, a, b, c, a ^ b ^ c, 0x8771f681, 8, 11);
        p!(c, d, a, b, d ^ a ^ b, 0x6d9d6122, 11, 16);
        p!(b, c, d, a, c ^ d ^ a, 0xfde5380c, 14, 23);
        p!(a, b, c, d, b ^ c ^ d, 0xa4beea44, 1, 4);
        p!(d, a, b, c, a ^ b ^ c, 0x4bdecfa9, 4, 11);
        p!(c, d, a, b, d ^ a ^ b, 0xf6bb4b60, 7, 16);
        p!(b, c, d, a, c ^ d ^ a, 0xbebfbc70, 10, 23);
        p!(a, b, c, d, b ^ c ^ d, 0x289b7ec6, 13, 4);
        p!(d, a, b, c, a ^ b ^ c, 0xeaa127fa, 0, 11);
        p!(c, d, a, b, d ^ a ^ b, 0xd4ef3085, 3, 16);
        p!(b, c, d, a, c ^ d ^ a, 0x04881d05, 6, 23);
        p!(a, b, c, d, b ^ c ^ d, 0xd9d4d039, 9, 4);
        p!(d, a, b, c, a ^ b ^ c, 0xe6db99e5, 12, 11);
        p!(c, d, a, b, d ^ a ^ b, 0x1fa27cf8, 15, 16);
        p!(b, c, d, a, c ^ d ^ a, 0xc4ac5665, 2, 23);
        p!(a, b, c, d, c ^ (b | !d), 0xf4292244, 0, 6);
        p!(d, a, b, c, b ^ (a | !c), 0x432aff97, 7, 10);
        p!(c, d, a, b, a ^ (d | !b), 0xab9423a7, 14, 15);
        p!(b, c, d, a, d ^ (c | !a), 0xfc93a039, 5, 21);
        p!(a, b, c, d, c ^ (b | !d), 0x655b59c3, 12, 6);
        p!(d, a, b, c, b ^ (a | !c), 0x8f0ccc92, 3, 10);
        p!(c, d, a, b, a ^ (d | !b), 0xffeff47d, 10, 15);
        p!(b, c, d, a, d ^ (c | !a), 0x85845dd1, 1, 21);
        p!(a, b, c, d, c ^ (b | !d), 0x6fa87e4f, 8, 6);
        p!(d, a, b, c, b ^ (a | !c), 0xfe2ce6e0, 15, 10);
        p!(c, d, a, b, a ^ (d | !b), 0xa3014314, 6, 15);
        p!(b, c, d, a, d ^ (c | !a), 0x4e0811a1, 13, 21);
        p!(a, b, c, d, c ^ (b | !d), 0xf7537e82, 4, 6);
        p!(d, a, b, c, b ^ (a | !c), 0xbd3af235, 11, 10);
        p!(c, d, a, b, a ^ (d | !b), 0x2ad7d2bb, 2, 15);
        p!(b, c, d, a, d ^ (c | !a), 0xeb86d391, 9, 21);
        let bb = b;
        self.s[0] = self.s[0].wrapping_add(a);
        self.s[1] = self.s[1].wrapping_add(bb);
        self.s[2] = self.s[2].wrapping_add(c);
        self.s[3] = self.s[3].wrapping_add(d);
    }

    pub fn update(&mut self, mut d: &[u8]) {
        self.total = self.total.wrapping_add(d.len() as u64);
        if self.nbuf > 0 {
            let n = (64 - self.nbuf).min(d.len());
            self.buf[self.nbuf..self.nbuf + n].copy_from_slice(&d[..n]);
            self.nbuf += n;
            d = &d[n..];
            if self.nbuf < 64 {
                return;
            }
            let b = self.buf;
            self.bloco(&b);
            self.nbuf = 0;
        }
        // blocos inteiros direto da entrada
        let mut ch = d.chunks_exact(64);
        for b in &mut ch {
            self.bloco(b);
        }
        let r = ch.remainder();
        self.buf[..r.len()].copy_from_slice(r);
        self.nbuf = r.len();
    }

    pub fn finish(mut self) -> [u8; 16] {
        let bits = self.total.wrapping_mul(8);
        self.update(&[0x80]);
        while self.nbuf != 56 {
            self.update(&[0]);
        }
        self.update(&bits.to_le_bytes());
        let mut o = [0u8; 16];
        for (i, w) in self.s.iter().enumerate() {
            o[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
        }
        o
    }
}

impl Default for Md5 {
    fn default() -> Self {
        Self::new()
    }
}
