#!/bin/bash
# Monta nula-procps (.xbps, x86_64) a partir dos binários já compilados com o perfil enxuto.
# Mesmo resultado do do_install do template, sem xbps-src.
# Uso: bash pacote/fazer_xbps.sh CAMINHO_DO_XBPS_CREATE PASTA_DOS_BINARIOS
#   (a pasta é target/x86_64-unknown-linux-gnu/release, com nula-procps, nula-free, nula-uptime, nula-pwdx)
set -eu
XC=${1:?caminho do xbps-create}; BD=${2:?pasta dos binários}
R=$(cd "$(dirname "$0")/.." && pwd); OUTD=$R/pacotes; S=$R/pacote/srcpkgs
W=$(mktemp -d /tmp/procps-xbps.XXXX); trap 'rm -rf "$W"' EXIT
V=0.5.0_1; d=$W/nula-procps; b=$d/usr/lib/nula/procps/bin
mkdir -p $b $d/etc/profile.d
for x in nula-procps nula-free nula-uptime nula-pwdx; do install -m755 $BD/$x $b/$x; done
# Só as ferramentas que não ficaram piores que o C (tempo e RAM). O sysctl está no nula-procps
# mas sem link (ver README e medicoes/medicoes.txt).
for f in pgrep pkill pidwait pidof pmap ps vmstat w; do ln -s nula-procps $b/$f; done
for f in free uptime pwdx; do ln -s nula-$f $b/$f; done
install -m644 $S/nula-procps/files/nula-procps.sh $d/etc/profile.d/
mkdir -p $OUTD
(cd $OUTD && $XC -q -A x86_64 -l GPL-2.0-or-later -m "DC·ДК <nula@localhost>" -H https://localhost/nulaos \
  -n nula-procps-$V -s "NulaOS: pgrep, pkill, pidwait, pidof, pmap, ps, vmstat, w, free, uptime e pwdx (procps-ng 4.0.6) em Rust" \
  -D "glibc>=2.35_1 procps-ng>=0" --shlib-requires "libc.so.6" $d)
(cd $OUTD && sha256sum *.xbps > SHA256SUMS)
ls -la $OUTD
