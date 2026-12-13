#!/bin/bash
# Monta nula-which 0.1.0_2, nula-gzip 0.1.0_3 e nula-ping 0.1.0_3 (.xbps, x86_64), compilados com o perfil enxuto
# (perfil/nula-enxuto.sh: std recompilada, panic=immediate-abort, sem libgcc_s).
# which com opt "s"; gzip e ping com opt 3 (ver medicoes/medicoes.txt, seções 13/12 b e 13/12 c).
# A revisão 3 de gzip e ping só corrige a saída com erro de escrita (>/dev/full, 2>/dev/full, >&-),
# que na revisão 2 virava SIGILL. O which não mudou: se a pasta não tiver o binário which, ele é pulado.
# Uso: bash pacote/fazer_xbps_enxuto.sh CAMINHO_DO_XBPS_CREATE PASTA_COM_which_gzip_ping
set -eu
XC=${1:?caminho do xbps-create}; BIN=${2:?pasta com which, gzip e ping}
R=$(cd "$(dirname "$0")/.." && pwd); OUTD=$R/pacotes; S=$R/pacote/srcpkgs
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
VW=0.1.0_2; V=0.1.0_3; DEPS="glibc>=2.34_1"; SH="libc.so.6"
cria(){ (cd $OUTD && $XC -q -A x86_64 -l BSD-2-Clause -m "DC·ДК <nula@localhost>" -H https://localhost/nulaos "$@"); }

if [ -e $BIN/which ]; then
d=$W/nula-which; mkdir -p $d/usr/lib/nula/which/bin $d/etc/profile.d
install -m755 $BIN/which $d/usr/lib/nula/which/bin/which
install -m644 $S/nula-which/files/nula-which.sh $d/etc/profile.d/
rm -f $OUTD/nula-which-*.xbps
cria -n nula-which-$VW -s "NulaOS: which (compatível com GNU which 2.25) em Rust" -D "$DEPS" --shlib-requires "$SH" $d
fi

rm -f $OUTD/nula-gzip-*.xbps
d=$W/nula-gzip; mkdir -p $d/usr/lib/nula/gzip/bin $d/etc/profile.d
install -m755 $BIN/gzip $d/usr/lib/nula/gzip/bin/gzip
ln -s gzip $d/usr/lib/nula/gzip/bin/gunzip; ln -s gzip $d/usr/lib/nula/gzip/bin/zcat
install -m644 $S/nula-gzip/files/nula-gzip.sh $d/etc/profile.d/
cria -n nula-gzip-$V -s "NulaOS: gzip/gunzip/zcat em Rust (deflate do zlib-rs)" -D "$DEPS" --shlib-requires "$SH" $d

rm -f $OUTD/nula-ping-*.xbps
d=$W/nula-ping; mkdir -p $d/usr/bin
install -m755 $BIN/ping $d/usr/bin/nula-ping
install -m644 $S/nula-ping/INSTALL $d/INSTALL
cria -n nula-ping-$V -s "NulaOS: ping (compatível com iputils) em Rust" -D "$DEPS libcap-progs>=0" --shlib-requires "$SH" \
  --alternatives "ping:ping:/usr/bin/nula-ping ping6:ping6:/usr/bin/nula-ping" $d

(cd $OUTD && sha256sum *.xbps > SHA256SUMS)
