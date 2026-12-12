#!/bin/bash
# Monta nula-runit e nula-runit-sistema (.xbps, x86_64) a partir do binário já compilado
# com o perfil Nula. É o mesmo resultado do do_install dos templates, sem xbps-src.
# Uso: bash pacote/fazer_xbps.sh CAMINHO_DO_XBPS_CREATE CAMINHO_DO_BINARIO_nula-runit
# (a pasta compartilhada é noexec: copie o xbps-create pra fora dela e dê chmod +x)
set -eu
XC=${1:?caminho do xbps-create}; BIN=${2:?binário nula-runit}
R=$(cd "$(dirname "$0")/.." && pwd); OUTD=$R/pacotes
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
MANT="DC·ДК <nula@localhost>"; HP=https://localhost/nulaos
NOMES="runit runit-init runsv runsvchdir runsvdir sv svlogd utmpset chpst envdir envuidgid pgrphack setuidgid setlock softlimit halt poweroff reboot pause vlogger"

d=$W/nula-runit; mkdir -p $d/usr/bin $d/usr/lib/nula/runit/bin
strip -o $d/usr/bin/nula-runit $BIN; chmod 755 $d/usr/bin/nula-runit
for f in $NOMES; do ln -s ../../../../bin/nula-runit $d/usr/lib/nula/runit/bin/$f; done
(cd $OUTD && $XC -A x86_64 -l BSD-3-Clause -m "$MANT" -H $HP -n nula-runit-0.1.0_1 \
  -s "NulaOS: runit (runsv, sv, runsvdir, chpst, svlogd...) reescrito em Rust" \
  -D "glibc>=2.34_1 libgcc>=4.4.0_1" --shlib-requires "libc.so.6 libgcc_s.so.1" $d)

d=$W/nula-runit-sistema; mkdir -p $d/usr/bin $d/var
for f in chpst runit runit-init runsv runsvchdir runsvdir sv svlogd utmpset; do ln -s nula-runit $d/usr/bin/$f; done
ln -s ../run/runit/runsvdir/current $d/var/service
(cd $OUTD && $XC -A x86_64 -l BSD-3-Clause -m "$MANT" -H $HP -n nula-runit-sistema-0.1.0_1 \
  -s "NulaOS: usa o nula-runit (Rust) no lugar do runit em C" \
  -D "nula-runit-0.1.0_1" -P "runit-2.3.1_99" -R "runit>=0" $d)
(cd $OUTD && sha256sum *.xbps > SHA256SUMS)
ls -la $OUTD
