#!/bin/bash
# Monta nula-utillinux (.xbps, x86_64) a partir do binário já compilado (bash build.sh enxuto).
# Mesmo resultado do do_install do template, sem xbps-src.
# Uso: bash pacote/fazer_xbps.sh CAMINHO_DO_XBPS_CREATE [CAMINHO_DO_BINARIO]
set -eu
XC=${1:?caminho do xbps-create}; BIN=${2:-/tmp/ul-target/x86_64-unknown-linux-gnu/release/nula-utillinux}
R=$(cd "$(dirname "$0")/.." && pwd); OUTD=$R/pacotes; S=$R/pacote/srcpkgs
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
V=0.2.0_1; d=$W/nula-utillinux; B=$d/usr/lib/nula/utillinux/bin
mkdir -p $B $d/etc/profile.d
install -m755 $BIN $B/nula-utillinux
for f in $(grep -v '^#' $R/pacote/FERRAMENTAS); do ln -s nula-utillinux $B/$f; done
install -m644 $S/nula-utillinux/files/nula-utillinux.sh $d/etc/profile.d/
rm -f $OUTD/nula-utillinux-*.xbps
# binário estático (static-pie): não pede libc.so.6; depende do util-linux pro repasse ao C
(cd $OUTD && $XC -q -A x86_64 -l "GPL-2.0-or-later, GPL-2.0-only, BSD-4-Clause-UC, BSD-3-Clause, LGPL-2.1-or-later, MIT, Public Domain" -m "DC·ДК <nula@localhost>" -H https://localhost/nulaos \
  -n nula-utillinux-$V -s "NulaOS: ferramentas do util-linux (getopt, findmnt, hexdump, logger, lsmem...) em Rust" \
  -D "util-linux>=2.39_1" $d)
(cd $OUTD && sha256sum *.xbps > SHA256SUMS)
ls -la $OUTD; cat $OUTD/SHA256SUMS
