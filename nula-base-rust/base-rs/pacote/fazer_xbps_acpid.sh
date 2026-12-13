#!/bin/bash
# Monta só o nula-acpid 0.2.0 (.xbps, x86_64), compilado com o perfil enxuto
# (perfil/nula-enxuto.sh: std recompilada, opt "s", panic=immediate-abort, sem libgcc_s).
# Uso: bash pacote/fazer_xbps_acpid.sh CAMINHO_DO_XBPS_CREATE PASTA_COM_acpid_E_acpi_listen
set -eu
XC=${1:?caminho do xbps-create}; BIN=${2:?pasta com acpid e acpi_listen}
R=$(cd "$(dirname "$0")/.." && pwd); OUTD=$R/pacotes; S=$R/pacote/srcpkgs
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
d=$W/nula-acpid; mkdir -p $d/usr/lib/nula/acpid/bin $d/etc/sv/nula-acpid
install -m755 $BIN/acpid $BIN/acpi_listen $d/usr/lib/nula/acpid/bin/
install -m755 $S/nula-acpid/files/nula-acpid/run $d/etc/sv/nula-acpid/run
ln -s /run/runit/supervise.nula-acpid $d/etc/sv/nula-acpid/supervise
(cd $OUTD && $XC -q -A x86_64 -l BSD-2-Clause -m "DC·ДК <nula@localhost>" -H https://localhost/nulaos \
  -n nula-acpid-0.2.0_2 -s "NulaOS: acpid e acpi_listen em Rust (proc, netlink e input)" \
  -D "glibc>=2.34_1" --shlib-requires "libc.so.6" $d)
(cd $OUTD && sha256sum *.xbps > SHA256SUMS)
