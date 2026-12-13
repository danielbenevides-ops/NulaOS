#!/bin/bash
# Monta nula-which, nula-gzip, nula-ping e nula-acpid (.xbps, x86_64) a partir dos binários
# já compilados com o perfil Nula. Mesmo resultado do do_install dos templates, sem xbps-src.
# Uso: bash pacote/fazer_xbps.sh CAMINHO_DO_XBPS_CREATE PASTA_DOS_BINARIOS
# O nula-acpid agora sai do pacote/fazer_xbps_acpid.sh (0.2.0, perfil enxuto); a parte dele aqui é a 0.1.0 antiga.
# which, gzip e ping 0.1.0_2 (perfil enxuto) saem do pacote/fazer_xbps_enxuto.sh; este script é da 0.1.0_1.
# (a pasta compartilhada é noexec: copie o xbps-create pra fora dela e dê chmod +x)
set -eu
XC=${1:?caminho do xbps-create}; BIN=${2:?pasta com which, gzip, ping, acpid, acpi_listen}
R=$(cd "$(dirname "$0")/.." && pwd); OUTD=$R/pacotes; S=$R/pacote/srcpkgs
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
MANT="DC·ДК <nula@localhost>"; HP=https://localhost/nulaos; V=0.1.0_1
DEPS="glibc>=2.34_1 libgcc>=4.4.0_1"; SH="libc.so.6 libgcc_s.so.1"
cria(){ (cd $OUTD && $XC -q -A x86_64 -l BSD-2-Clause -m "$MANT" -H $HP "$@"); }

d=$W/nula-which; mkdir -p $d/usr/lib/nula/which/bin $d/etc/profile.d
install -m755 $BIN/which $d/usr/lib/nula/which/bin/which
install -m644 $S/nula-which/files/nula-which.sh $d/etc/profile.d/
cria -n nula-which-$V -s "NulaOS: which (compatível com GNU which 2.25) em Rust" -D "$DEPS" --shlib-requires "$SH" $d

d=$W/nula-gzip; mkdir -p $d/usr/lib/nula/gzip/bin $d/etc/profile.d
install -m755 $BIN/gzip $d/usr/lib/nula/gzip/bin/gzip
ln -s gzip $d/usr/lib/nula/gzip/bin/gunzip; ln -s gzip $d/usr/lib/nula/gzip/bin/zcat
install -m644 $S/nula-gzip/files/nula-gzip.sh $d/etc/profile.d/
cria -n nula-gzip-$V -s "NulaOS: gzip/gunzip/zcat em Rust (deflate do zlib-rs)" -D "$DEPS" --shlib-requires "$SH" $d

d=$W/nula-ping; mkdir -p $d/usr/bin
install -m755 $BIN/ping $d/usr/bin/nula-ping
install -m644 $S/nula-ping/INSTALL $d/INSTALL
cria -n nula-ping-$V -s "NulaOS: ping (compatível com iputils) em Rust" -D "$DEPS libcap-progs>=0" --shlib-requires "$SH" \
  --alternatives "ping:ping:/usr/bin/nula-ping ping6:ping6:/usr/bin/nula-ping" $d

d=$W/nula-acpid; mkdir -p $d/usr/lib/nula/acpid/bin $d/etc/sv/nula-acpid
install -m755 $BIN/acpid $BIN/acpi_listen $d/usr/lib/nula/acpid/bin/
install -m755 $S/nula-acpid/files/nula-acpid/run $d/etc/sv/nula-acpid/run
ln -s /run/runit/supervise.nula-acpid $d/etc/sv/nula-acpid/supervise
cria -n nula-acpid-$V -s "NulaOS: acpid e acpi_listen em Rust (proc, netlink e input)" -D "$DEPS" --shlib-requires "$SH" $d

(cd $OUTD && sha256sum *.xbps > SHA256SUMS)
ls -la $OUTD
