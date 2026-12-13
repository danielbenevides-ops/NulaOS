#!/bin/bash
# Monta nula-lspci (.xbps, x86_64) a partir do binário já compilado com o perfil Nula + enxuto (revisão 2, sem libgcc_s).
# Mesmo resultado do do_install do template, sem xbps-src.
# Uso: bash pacote/fazer_xbps.sh CAMINHO_DO_XBPS_CREATE CAMINHO_DO_BINARIO_LSPCI
set -eu
XC=${1:?caminho do xbps-create}; BIN=${2:?binário lspci}
R=$(cd "$(dirname "$0")/.." && pwd); OUTD=$R/pacotes; S=$R/pacote/srcpkgs
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
V=0.1.0_2; d=$W/nula-lspci
mkdir -p $d/usr/lib/nula/pciutils/bin $d/etc/profile.d
install -m755 $BIN $d/usr/lib/nula/pciutils/bin/lspci
install -m644 $S/nula-lspci/files/nula-lspci.sh $d/etc/profile.d/
(cd $OUTD && $XC -q -A x86_64 -l GPL-2.0-or-later -m "DC·ДК <nula@localhost>" -H https://localhost/nulaos \
  -n nula-lspci-$V -s "NulaOS: lspci (compatível com pciutils 3.14) em Rust" \
  -D "glibc>=2.34_1 hwids>=0" --shlib-requires "libc.so.6" $d)
(cd $OUTD && sha256sum *.xbps > SHA256SUMS)
ls -la $OUTD
