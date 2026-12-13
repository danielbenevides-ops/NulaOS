#!/bin/bash
# Monta nula-procps (.xbps, x86_64) a partir do binário já compilado com o perfil Nula.
# Mesmo resultado do do_install do template, sem xbps-src.
# Uso: bash pacote/fazer_xbps.sh CAMINHO_DO_XBPS_CREATE CAMINHO_DO_BINARIO_NULA_PROCPS
set -eu
XC=${1:?caminho do xbps-create}; BIN=${2:?binário nula-procps}
R=$(cd "$(dirname "$0")/.." && pwd); OUTD=$R/pacotes; S=$R/pacote/srcpkgs
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
V=0.4.0_1; d=$W/nula-procps; b=$d/usr/lib/nula/procps/bin
mkdir -p $b $d/etc/profile.d
install -m755 $BIN $b/nula-procps
# Só as ferramentas que não ficaram piores que o C (tempo e RAM). sysctl, pwdx, free e uptime
# estão no binário mas sem link (ver README e medicoes/medicoes.txt).
for f in pgrep pkill pidwait pidof pmap ps vmstat w; do ln -s nula-procps $b/$f; done
install -m644 $S/nula-procps/files/nula-procps.sh $d/etc/profile.d/
mkdir -p $OUTD
(cd $OUTD && $XC -q -A x86_64 -l GPL-2.0-or-later -m "DC·ДК <nula@localhost>" -H https://localhost/nulaos \
  -n nula-procps-$V -s "NulaOS: pgrep, pkill, pidwait, pidof, pmap, ps, vmstat e w (procps-ng 4.0.6) em Rust" \
  -D "glibc>=2.35_1 procps-ng>=0" --shlib-requires "libc.so.6" $d)
(cd $OUTD && sha256sum *.xbps > SHA256SUMS)
ls -la $OUTD
