#!/bin/bash
# Monta nula-kmod (.xbps, x86_64) a partir do binário já compilado com o perfil Nula.
# Mesmo resultado do do_install do template, sem xbps-src.
# O binário só liga na libc; libzstd, liblzma e libz são abertas com dlopen quando aparece um módulo
# comprimido, por isso entram em -D (dependência normal) e não em --shlib-requires.
# Compilar antes (como no template, perfil enxuto desde 0.1.0_2):
#   source ../perfil/nula-env.sh && source ../perfil/nula-enxuto.sh && export CARGO_PROFILE_RELEASE_OPT_LEVEL=3
#   cargo build --release --no-default-features --features kmod34,sem-openssl $NULA_ENXUTO_ARGS
#   (binário em target/x86_64-unknown-linux-gnu/release/nula-kmod)
# Uso: bash pacote/fazer_xbps.sh CAMINHO_DO_XBPS_CREATE CAMINHO_DO_BINARIO_NULA_KMOD
set -eu
XC=${1:?caminho do xbps-create}; BIN=${2:?binário nula-kmod}
R=$(cd "$(dirname "$0")/.." && pwd); OUTD=$R/pacotes; S=$R/pacote/srcpkgs
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
V=0.1.0_2; d=$W/nula-kmod; b=$d/usr/lib/nula/kmod/bin
LINKS=$(sed -n 's/^\tfor f in \(.*\); do$/\1/p' $S/nula-kmod/template)
mkdir -p $b $d/etc/profile.d
install -m755 $BIN $b/nula-kmod
strip --strip-all $b/nula-kmod   # o xbps-src também tira os símbolos
for f in $LINKS; do ln -s nula-kmod $b/$f; done
install -m644 $S/nula-kmod/files/nula-kmod.sh $d/etc/profile.d/
mkdir -p $OUTD; rm -f $OUTD/nula-kmod-*.xbps
(cd $OUTD && $XC -q -A x86_64 -l GPL-2.0-or-later -m "DC·ДК <nula@localhost>" -H https://localhost/nulaos \
  -n nula-kmod-$V -s "NulaOS: lsmod, modinfo, depmod e modprobe (só consulta) compatíveis com o kmod, em Rust" \
  -D "glibc>=2.34_1 libzstd>=1.5.0_1 liblzma>=5.2.0_1 zlib>=1.2.3_1 kmod>=34_1" \
  --shlib-requires "libc.so.6" $d)
(cd $OUTD && sha256sum *.xbps > SHA256SUMS)
ls -la $OUTD
