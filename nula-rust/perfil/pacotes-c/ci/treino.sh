#!/bin/bash
# Carga de treino do PGO (roda os binários instrumentados; LLVM_PROFILE_FILE vem de fora).
# Os dados de treino são DIFERENTES dos do bench (bench.py), pra não decorar o teste.
# Uso: treino.sh <pacote> <raiz da variante> <pasta de dados>
set -u
PKG=$1; R=$2; D=$3
export LD_LIBRARY_PATH="$R/usr/lib"
mkdir -p "$D"
if [ ! -s "$D/treino.tar" ]; then
	# texto (templates do void-packages) + binários do sistema, ~48 MB
	tar -cf - /tmp/nula-c/vp/srcpkgs /usr/bin 2>/dev/null | head -c 50000000 > "$D/treino.tar"
fi
T=$D/treino.tar
case "$PKG" in
zstd)
	Z=$R/usr/bin/zstd
	for l in 1 3 6 12; do $Z -q -T1 -$l -c "$T" > "$D/t.zst" && $Z -q -d -c "$D/t.zst" > /dev/null; done
	head -c 8000000 "$T" > "$D/t8"; $Z -q -T1 -19 -c "$D/t8" > "$D/t8.zst"; $Z -q -d -c "$D/t8.zst" >/dev/null
	$Z -q -T1 --fast=3 -c "$T" | $Z -q -d > /dev/null
	$Z -b1 -e3 -i1 "$D/t8" > /dev/null 2>&1
	;;
xz)
	X=$R/usr/bin/xz
	head -c 12000000 "$T" > "$D/t12"
	for l in 0 3 6; do $X -T1 -$l -c "$D/t12" > "$D/t.xz" && $X -d -c "$D/t.xz" > /dev/null; done
	$X -T1 -1 -c "$T" | $X -d > /dev/null
	;;
bash)
	B=$R/usr/bin/bash
	$B --norc -c '
		declare -A h; a=(); s=""
		for ((i=0;i<60000;i++)); do
			k="k$((i%977))"; h[$k]=$(( ${h[$k]:-0} + i ))
			a+=("$i"); s+="${i:0:1}"
			case $((i%5)) in 0) x=${s//1/2};; 1) x=${#s};; 2) printf -v x "%05d" $i;; esac
		done
		f() { local n=$1; ((n<2)) && { echo $n; return; }; echo $(( $(f $((n-1))) + $(f $((n-2))) )); }
		f 16 >/dev/null
		IFS=, read -ra p <<< "a,b,c,d,e"; for w in "${p[@]}"; do [[ $w =~ [a-c] ]] && :; done
		while read -r l; do t=${l%% *}; done < /tmp/nula-c/vp/srcpkgs/bash/template
		echo ok' > /dev/null
	;;
openssl)
	O=$R/usr/bin/openssl
	export OPENSSL_CONF=/dev/null
	for a in sha256 sha512 sha1 md5 aes-128-gcm aes-256-gcm aes-256-cbc chacha20-poly1305; do $O speed -seconds 1 -evp $a > /dev/null 2>&1; done
	for a in rsa2048 rsa4096 ecdsap256 ecdsap384 ed25519 ecdhx25519 ecdhp256; do $O speed -seconds 1 $a > /dev/null 2>&1; done
	$O dgst -sha256 "$T" > /dev/null; $O dgst -sha512 "$T" > /dev/null
	$O enc -aes-256-gcm -pbkdf2 -pass pass:nula -in "$T" -out /dev/null 2>/dev/null || $O enc -aes-256-cbc -pbkdf2 -pass pass:nula -in "$T" -out /dev/null
	$O genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:2048 -out "$D/k.pem" 2>/dev/null
	$O req -new -x509 -key "$D/k.pem" -subj /CN=nula -days 1 -out "$D/c.pem" 2>/dev/null
	$O x509 -in "$D/c.pem" -noout -text > /dev/null
	;;
esac
echo "treino $PKG ok"
