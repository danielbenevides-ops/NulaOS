#!/bin/bash
# Monta nula-e2fs (.xbps, x86_64) a partir do binário já compilado (bash build.sh).
# Mesmo resultado do do_install do template, sem xbps-src.
# Uso: bash pacote/fazer_xbps.sh CAMINHO_DO_XBPS_CREATE [CAMINHO_DO_BINARIO]
set -eu
XC=${1:?caminho do xbps-create}; BIN=${2:-/tmp/e2-target/x86_64-unknown-linux-gnu/release/nula-e2fs}
R=$(cd "$(dirname "$0")/.." && pwd); OUTD=$R/pacotes; S=$R/pacote/srcpkgs
W=$(mktemp -d /tmp/e2-xbps.XXXX); trap 'rm -rf "$W"' EXIT
V=0.1.0_1; d=$W/nula-e2fs; B=$d/usr/lib/nula/e2fs/bin
mkdir -p $B $d/etc/profile.d
install -m755 $BIN $B/nula-e2fs
for f in $(grep -v '^#' $R/pacote/FERRAMENTAS); do ln -s nula-e2fs $B/$f; done
install -m644 $S/nula-e2fs/files/nula-e2fs.sh $d/etc/profile.d/
mkdir -p $OUTD
rm -f $OUTD/nula-e2fs-*.xbps
# binário estático (static-pie): não pede libc.so.6; depende do e2fsprogs pro repasse ao C
(cd $OUTD && $XC -q -A x86_64 -l "GPL-2.0-or-later, LGPL-2.1-or-later, MIT" -m "DC·ДК <nula@localhost>" -H https://localhost/nulaos \
  -n nula-e2fs-$V -s "NulaOS: lsattr, chattr e filefrag (e2fsprogs 1.47.2) em Rust" \
  -D "e2fsprogs>=1.47.2_1" $d)
(cd $OUTD && sha256sum *.xbps > SHA256SUMS)
ls -la $OUTD; cat $OUTD/SHA256SUMS
