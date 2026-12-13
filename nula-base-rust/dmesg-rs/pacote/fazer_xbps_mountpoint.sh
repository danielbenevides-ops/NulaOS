#!/bin/bash
# Monta nula-mountpoint (.xbps, x86_64) a partir do binário já compilado com o perfil Nula + enxuto (revisão 3, sem libgcc_s;
# a revisão 3 só corrige a saída com erro de escrita: >/dev/full, 2>/dev/full e >&- viravam SIGILL na 2).
# Mesmo resultado do do_install do template, sem xbps-src.
# Uso: bash pacote/fazer_xbps.sh CAMINHO_DO_XBPS_CREATE CAMINHO_DO_BINARIO_MOUNTPOINT
set -eu
XC=${1:?caminho do xbps-create}; BIN=${2:?binário mountpoint}
R=$(cd "$(dirname "$0")/.." && pwd); OUTD=$R/pacotes; S=$R/pacote/srcpkgs
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
V=0.1.0_3; rm -f $OUTD/nula-mountpoint-*.xbps; d=$W/nula-mountpoint
mkdir -p $d/usr/lib/nula/util-linux/bin $d/etc/profile.d
install -m755 $BIN $d/usr/lib/nula/util-linux/bin/mountpoint
install -m644 $S/nula-mountpoint/files/nula-mountpoint.sh $d/etc/profile.d/
(cd $OUTD && $XC -q -A x86_64 -l GPL-2.0-or-later -m "DC·ДК <nula@localhost>" -H https://localhost/nulaos \
  -n nula-mountpoint-$V -s "NulaOS: mountpoint (compatível com util-linux) em Rust" \
  -D "glibc>=2.34_1" --shlib-requires "libc.so.6" $d)
(cd $OUTD && sha256sum *.xbps > SHA256SUMS)
ls -la $OUTD
