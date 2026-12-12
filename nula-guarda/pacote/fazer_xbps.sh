#!/bin/sh
# Monta o .xbps do nula-guarda a partir do binário já compilado, sem xbps-src.
# É o mesmo resultado do post_install do srcpkgs/nula-guarda/template.
# Uso: pacote/fazer_xbps.sh CAMINHO_DO_XBPS_CREATE [binário]
#   binário padrão: $CARGO_TARGET_DIR/x86_64-unknown-linux-musl/release/nula-guarda
set -eu
XC=${1:?caminho do xbps-create}
R=$(cd "$(dirname "$0")/.." && pwd)
B=${2:-${CARGO_TARGET_DIR:-$R/target}/x86_64-unknown-linux-musl/release/nula-guarda}
F=$R/files
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
d=$T/nula-guarda
mkdir -p $d/usr/bin $d/etc/sv $d/etc/profile.d $d/etc/nulit/servicos $d/var/lib/nula-guarda $d/usr/libexec/xbps-ganchos/antes $d/usr/share/doc/nula-guarda
install -m755 "$B" $d/usr/bin/nula-guarda
install -m644 $F/nula-guarda.conf $d/etc/nula-guarda.conf
install -m755 $F/20-guarda $d/usr/libexec/xbps-ganchos/antes/20-guarda
install -m644 $F/profile.d/nula-guarda.sh $d/etc/profile.d/nula-guarda.sh
install -m644 $F/nulit/nula-guarda $d/etc/nulit/servicos/nula-guarda
cp -r $F/sv/nula-guarda $d/etc/sv/
install -m644 $R/README.md $d/usr/share/doc/nula-guarda/README.md
(cd $R/pacote && $XC -A x86_64 -l MIT -m "dani" -H https://github.com/danielbenevides-ops/NulaOS -n nula-guarda-0.1.0_1 \
  -s "NulaOS: atualização que não pode piorar (mede depois de atualizar e volta se piorou)" \
  -D "nula-volta>=0.1.0_1" -F /etc/nula-guarda.conf $d)
ls -la $R/pacote/*.xbps
