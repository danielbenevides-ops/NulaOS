#!/bin/bash
# Confere o MD5 do nula-utillinux (src/md5.rs) contra o md5sum, com entradas de vários tamanhos
# (dando os bytes em pedaços de tamanhos diferentes). Uso: bash testes/md5_confere.sh
set -u
cat > /tmp/ul-md5test.rs <<'RS'
#[path = "/mnt/project-files/nula-base-rust/utillinux-rs/nula-utillinux/src/md5.rs"]
mod md5;
fn main() {
    use std::io::Read;
    let mut d = Vec::new();
    std::io::stdin().read_to_end(&mut d).unwrap();
    let mut m = md5::Md5::new();
    let (mut i, mut k) = (0, 1);
    while i < d.len() { let n = k.min(d.len() - i); m.update(&d[i..i + n]); i += n; k = k * 3 % 97 + 1; }
    for b in m.finish() { print!("{:02x}", b); }
    println!();
}
RS
rustc --edition 2021 -C opt-level=3 -C target-cpu=x86-64-v3 -o /tmp/ul-md5test /tmp/ul-md5test.rs || exit 1
ok=0; tot=0
for n in 0 1 2 55 56 57 63 64 65 119 120 127 128 129 1000 4096 4097 65536 100000 1000000; do
    head -c $n /dev/urandom > /tmp/ul-md5in
    a=$(/tmp/ul-md5test < /tmp/ul-md5in); b=$(md5sum < /tmp/ul-md5in | cut -c1-32)
    tot=$((tot+1)); [ "$a" = "$b" ] && ok=$((ok+1)) || echo "diferente com $n bytes"
done
echo "md5: $ok/$tot iguais ao md5sum"
[ $ok = $tot ]
