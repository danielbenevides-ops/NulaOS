//! Assinatura no fim do módulo (libkmod-signature.c). O C usa o OpenSSL para ler o PKCS#7;
//! aqui há um leitor DER pequeno que tira só o que o modinfo mostra: emissor (CN), número de
//! série, algoritmo de hash e a assinatura.

const SIG_MAGIC: &[u8] = b"~Module signature appended~\n";

pub struct SigInfo {
    pub id_type: Vec<u8>,
    pub signer: Vec<u8>,
    pub key_id: Vec<u8>,
    pub hash_algo: Vec<u8>,
    pub sig: Vec<u8>,
}

const PKEY_HASH: [&str; 9] = ["md4", "md5", "sha1", "rmd160", "sha256", "sha384", "sha512", "sha224", "sm3"];
const PKEY_ID: [&str; 3] = ["PGP", "X509", "PKCS#7"];

pub fn info(mem: &[u8]) -> Option<SigInfo> {
    let mut size = mem.len();
    if size < SIG_MAGIC.len() {
        return None;
    }
    size -= SIG_MAGIC.len();
    if &mem[size..size + SIG_MAGIC.len()] != SIG_MAGIC {
        return None;
    }
    if size < 12 {
        return None;
    }
    size -= 12;
    let ms = &mem[size..size + 12];
    let (algo, hash, id_type, signer_len, key_id_len) = (ms[0], ms[1], ms[2], ms[3] as usize, ms[4] as usize);
    if algo >= 2 || hash >= 9 || id_type >= 3 {
        return None;
    }
    let sig_len = u32::from_be_bytes([ms[8], ms[9], ms[10], ms[11]]) as usize;
    if sig_len == 0 || (size as i64) < (signer_len + key_id_len + sig_len) as i64 {
        return None;
    }
    if id_type == 2 {
        if cfg!(feature = "sem-openssl") {
            // sem OpenSSL a libkmod não abre o PKCS#7: só o tipo e "unknown"
            return Some(SigInfo { id_type: b"PKCS#7".to_vec(), signer: Vec::new(), key_id: Vec::new(), hash_algo: b"unknown".to_vec(), sig: Vec::new() });
        }
        return fill_pkcs7(&mem[size - sig_len..size]);
    }
    let mut s = size - sig_len;
    let sig = mem[s..s + sig_len].to_vec();
    s -= key_id_len;
    let key_id = mem[s..s + key_id_len].to_vec();
    s -= signer_len;
    let signer = mem[s..s + signer_len].to_vec();
    Some(SigInfo { id_type: PKEY_ID[id_type as usize].into(), signer, key_id, hash_algo: PKEY_HASH[hash as usize].into(), sig })
}

/// Um elemento DER: (tag, conteúdo, resto)
fn tlv(b: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    if b.len() < 2 {
        return None;
    }
    let tag = b[0];
    if tag & 0x1f == 0x1f {
        return None; // tags longas não aparecem aqui
    }
    let l0 = b[1];
    let (len, hdr) = if l0 & 0x80 == 0 {
        (l0 as usize, 2)
    } else {
        let n = (l0 & 0x7f) as usize;
        if n == 0 || n > 4 || b.len() < 2 + n {
            return None;
        }
        let mut l = 0usize;
        for &x in &b[2..2 + n] {
            l = (l << 8) | x as usize;
        }
        // DER exige a forma mais curta
        if l < 0x80 || (n > 1 && b[2] == 0) {
            return None;
        }
        (l, 2 + n)
    };
    if b.len() < hdr + len {
        return None;
    }
    Some((tag, &b[hdr..hdr + len], &b[hdr + len..]))
}

fn expect(b: &[u8], tag: u8) -> Option<(&[u8], &[u8])> {
    let (t, c, r) = tlv(b)?;
    if t != tag {
        return None;
    }
    Some((c, r))
}

const OID_SIGNED_DATA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x02];
const OID_CN: &[u8] = &[0x55, 0x04, 0x03];

fn oid_name(oid: &[u8]) -> Vec<u8> {
    // nomes longos do OpenSSL para os hashes mais comuns
    let table: &[(&[u8], &str)] = &[
        (&[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x02, 0x05], "md5"),
        (&[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x02, 0x04], "md4"),
        (&[0x2b, 0x0e, 0x03, 0x02, 0x1a], "sha1"),
        (&[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01], "sha256"),
        (&[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x02], "sha384"),
        (&[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x03], "sha512"),
        (&[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x04], "sha224"),
        (&[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x05], "sha512-224"),
        (&[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x06], "sha512-256"),
        (&[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x07], "sha3-224"),
        (&[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x08], "sha3-256"),
        (&[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x09], "sha3-384"),
        (&[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x0a], "sha3-512"),
        (&[0x2b, 0x24, 0x03, 0x02, 0x01], "ripemd160"),
        (&[0x2a, 0x81, 0x1c, 0xcf, 0x55, 0x01, 0x83, 0x11], "sm3"),
    ];
    for (o, n) in table {
        if *o == oid {
            return n.as_bytes().to_vec();
        }
    }
    // forma numérica, como OBJ_obj2txt
    let mut s = String::new();
    let mut v: u64 = 0;
    let mut first = true;
    for &b in oid {
        v = (v << 7) | (b & 0x7f) as u64;
        if b & 0x80 == 0 {
            if first {
                let (a, c) = if v < 40 { (0, v) } else if v < 80 { (1, v - 40) } else { (2, v - 80) };
                s.push_str(&format!("{}.{}", a, c));
                first = false;
            } else {
                s.push_str(&format!(".{}", v));
            }
            v = 0;
        }
    }
    s.into_bytes()
}

fn fill_pkcs7(raw: &[u8]) -> Option<SigInfo> {
    // ContentInfo
    let (ci, _) = expect(raw, 0x30)?;
    let (oid, r) = expect(ci, 0x06)?;
    if oid != OID_SIGNED_DATA {
        return None;
    }
    let (expl, _) = expect(r, 0xa0)?;
    let (sd, _) = expect(expl, 0x30)?;
    let (_ver, r) = expect(sd, 0x02)?;
    let (_dalgs, r) = expect(r, 0x31)?;
    let (_cinfo, mut r) = expect(r, 0x30)?;
    // certificados [0] e crls [1] opcionais
    loop {
        let (t, _, rr) = tlv(r)?;
        if t == 0xa0 || t == 0xa1 {
            r = rr;
        } else {
            break;
        }
    }
    let (sis, _) = expect(r, 0x31)?;
    let (si, _) = expect(sis, 0x30)?;
    let (_v, r) = expect(si, 0x02)?;
    let (ias, r) = expect(r, 0x30)?;
    let (issuer, ir) = expect(ias, 0x30)?;
    let (serial, _) = expect(ir, 0x02)?;
    let (dalg, mut r) = expect(r, 0x30)?;
    let (dig_oid, _) = expect(dalg, 0x06)?;
    if let Some((t, _, rr)) = tlv(r) {
        if t == 0xa0 {
            r = rr;
        }
    }
    let (_salg, r) = expect(r, 0x30)?;
    let (sig, _) = expect(r, 0x04)?;

    // número de série como BIGNUM: sem zeros à esquerda, sem sinal
    let mut sn: &[u8] = serial;
    let neg = sn.first().map_or(false, |&b| b & 0x80 != 0);
    let key_id = if neg {
        // complemento de dois -> magnitude
        let mut v: Vec<u8> = sn.iter().map(|b| !b).collect();
        for i in (0..v.len()).rev() {
            let (x, c) = v[i].overflowing_add(1);
            v[i] = x;
            if !c {
                break;
            }
        }
        let k = v.iter().position(|&b| b != 0).unwrap_or(v.len());
        v[k..].to_vec()
    } else {
        while sn.first() == Some(&0) {
            sn = &sn[1..];
        }
        sn.to_vec()
    };

    // CN do emissor; sem CN, o C usa o último item
    let mut signer: Vec<u8> = Vec::new();
    let mut last: Option<&[u8]> = None;
    let mut found = false;
    let mut rr = issuer;
    while !rr.is_empty() && !found {
        let (set, rest) = expect(rr, 0x31)?;
        rr = rest;
        let mut s = set;
        while !s.is_empty() {
            let (atv, rest2) = expect(s, 0x30)?;
            s = rest2;
            let (o, vr) = expect(atv, 0x06)?;
            let (_t, val, _) = tlv(vr)?;
            last = Some(val);
            if o == OID_CN {
                found = true;
                break;
            }
        }
    }
    if let Some(v) = last {
        let k = v.iter().position(|&c| c == 0).unwrap_or(v.len());
        signer = v[..k].to_vec();
    }
    Some(SigInfo { id_type: b"PKCS#7".to_vec(), signer, key_id, hash_algo: oid_name(dig_oid), sig: sig.to_vec() })
}
