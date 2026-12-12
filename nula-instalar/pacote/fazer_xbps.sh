#!/bin/sh
# Monta o nula-instalar-<versão>_1.x86_64.xbps a partir do binário do cargo,
# com o mesmo conteúdo que o template (srcpkgs/nula-instalar) instalaria.
#   sh pacote/fazer_xbps.sh CAMINHO_DO_XBPS_CREATE
# (o xbps-create em Rust do NulaOS está em nula-rust/xbps/bin; copie pra fora
#  da pasta compartilhada e dê chmod +x)
set -eu
XC=${1:?caminho do xbps-create}
R=$(cd "$(dirname "$0")/.." && pwd)
V=$(sed -n 's/^version = "\(.*\)"/\1/p' "$R/Cargo.toml" | head -1)
(cd "$R" && cargo build --release)
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
install -Dm755 "$R/target/release/nula-instalar" "$W/usr/bin/nula-instalar"
install -Dm644 "$R/README.md" "$W/usr/share/doc/nula-instalar/README.md"
rm -f "$R/pacote/"nula-instalar-*.xbps
(cd "$R/pacote" && "$XC" -q -A x86_64 -n "nula-instalar-${V}_1" \
	-s "NulaOS: instalador no terminal (btrfs com @, @home, @log, @cache e ponto de volta)" \
	-l MIT -m dani -H https://github.com/danielbenevides-ops/NulaOS \
	-D "glibc>=2.34_1 gptfdisk>=0 dosfstools>=0 btrfs-progs>=0 tar>=0" \
	--shlib-requires "libc.so.6 libgcc_s.so.1" "$W")
ls -la "$R/pacote/"*.xbps
