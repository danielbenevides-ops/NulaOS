#!/bin/bash
# Monta nula-procps (.xbps, x86_64) a partir do binário já compilado com o perfil Nula.
# Mesmo resultado do do_install do template, sem xbps-src.
# Uso: bash pacote/fazer_xbps.sh CAMINHO_DO_XBPS_CREATE CAMINHO_DO_BINARIO_NULA_PROCPS
set -eu
XC=${1:?caminho do xbps-create}; BIN=${2:?binário nula-procps}
R=$(cd "$(dirname "$0")/.." && pwd); OUTD=$R/pacotes; S=$R/pacote/srcpkgs
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
V=0.3.0_1; d=$W/nula-procps; b=$d/usr/lib/nula/procps/bin
mkdir -p $b $d/etc/profile.d
install -m755 $BIN $b/nula-procps
for f in pgrep free uptime vmstat ps; do ln -s nula-procps $b/$f; done
install -m644 $S/nula-procps/files/nula-procps.sh $d/etc/profile.d/
mkdir -p $OUTD
(cd $OUTD && $XC -q -A x86_64 -l GPL-2.0-or-later -m "DC·ДК <nula@localhost>" -H https://localhost/nulaos \
  -n nula-procps-$V -s "NulaOS: pgrep, free, uptime, vmstat e ps (compatíveis com procps-ng) em Rust" \
  -D "glibc>=2.34_1 libgcc>=4.4.0_1 procps-ng>=0" --shlib-requires "libc.so.6 libgcc_s.so.1" $d)
(cd $OUTD && sha256sum *.xbps > SHA256SUMS)
ls -la $OUTD
