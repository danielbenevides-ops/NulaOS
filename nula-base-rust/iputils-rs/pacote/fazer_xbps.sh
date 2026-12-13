#!/bin/bash
# Monta nula-iputils (.xbps, x86_64) a partir do binário já compilado (bash build.sh).
# Mesmo resultado do do_install do template, sem xbps-src.
# Uso: bash pacote/fazer_xbps.sh CAMINHO_DO_XBPS_CREATE [CAMINHO_DO_BINARIO]
set -eu
XC=${1:?caminho do xbps-create}; BIN=${2:-/tmp/ip-target/x86_64-unknown-linux-gnu/release/nula-iputils}
R=$(cd "$(dirname "$0")/.." && pwd); OUTD=$R/pacotes; S=$R/pacote/srcpkgs
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
V=0.1.0_1; d=$W/nula-iputils; B=$d/usr/lib/nula/iputils/bin
mkdir -p $B $d/etc/profile.d $OUTD
install -m755 $BIN $B/nula-iputils
for f in $(grep -v '^#' $R/pacote/FERRAMENTAS); do ln -s nula-iputils $B/$f; done
install -m644 $S/nula-iputils/files/nula-iputils.sh $d/etc/profile.d/
rm -f $OUTD/nula-iputils-*.xbps
# dinâmico na glibc; __isoc23_strtol (GLIBC_2.38) => glibc >= 2.38. Sem capacidades (igual ao Void).
(cd $OUTD && $XC -q -A x86_64 -l "GPL-2.0-or-later, BSD-3-Clause" -m "DC·ДК <nula@localhost>" -H https://localhost/nulaos \
  -n nula-iputils-$V -s "NulaOS: tracepath, arping e clockdiff (iputils 20250605) em Rust" \
  -D "glibc>=2.38_1" --shlib-requires "libc.so.6" $d)
(cd $OUTD && sha256sum *.xbps > SHA256SUMS)
ls -la $OUTD; cat $OUTD/SHA256SUMS
