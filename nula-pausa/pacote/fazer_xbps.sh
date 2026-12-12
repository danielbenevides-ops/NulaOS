#!/bin/sh
# Monta o .xbps do nula-pausa a partir do binário já compilado, sem xbps-src.
# É o mesmo resultado do post_install do srcpkgs/nula-pausa/template.
# Uso: pacote/fazer_xbps.sh CAMINHO_DO_XBPS_CREATE [binário]
#   binário padrão: $CARGO_TARGET_DIR/x86_64-unknown-linux-musl/release/nula-pausa
set -eu
XC=${1:?caminho do xbps-create}
R=$(cd "$(dirname "$0")/.." && pwd)
B=${2:-${CARGO_TARGET_DIR:-$R/target}/x86_64-unknown-linux-musl/release/nula-pausa}
F=$R/files
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
d=$T/nula-pausa
mkdir -p $d/usr/bin $d/etc/sv $d/etc/nulit/servicos $d/usr/share/nula-pausa $d/usr/share/doc/nula-pausa
install -m755 "$B" $d/usr/bin/nula-pausa
install -m644 $F/nula-pausa.conf $d/etc/nula-pausa.conf
install -m644 $F/nulit/nula-pausa $d/etc/nulit/servicos/nula-pausa
install -m644 $F/atalhos/niri.kdl $F/atalhos/nula-atalhos $d/usr/share/nula-pausa/
cp -r $F/sv/nula-pausa $d/etc/sv/
install -m644 $R/README.md $d/usr/share/doc/nula-pausa/README.md
install -m755 $R/srcpkgs/nula-pausa/INSTALL $d/INSTALL
install -m755 $R/srcpkgs/nula-pausa/REMOVE $d/REMOVE
(cd $R/pacote && $XC -A x86_64 -l BSD-2-Clause -m "dani" -H https://github.com/danielbenevides-ops/nulaos -n nula-pausa-0.1.0_1 \
  -s "NulaOS: pausa o jogo e devolve a RAM dele ao sistema" \
  -D "runit-void>=0" -F /etc/nula-pausa.conf $d)
ls -la $R/pacote/*.xbps
