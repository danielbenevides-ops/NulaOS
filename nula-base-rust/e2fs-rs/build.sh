#!/bin/bash
# Compila o nula-e2fs com o perfil Nula + perfil enxuto (std recompilada, panic=immediate-abort).
# NULA_OPT=s ou 3 (padrão 3; ver medicoes). NULA_ESTATICO=1 liga +crt-static (static-pie).
# O alvo fica fora da pasta compartilhada (que é noexec): /tmp/e2-target.
# Binário: /tmp/e2-target/x86_64-unknown-linux-gnu/release/nula-e2fs
set -eu
cd "$(dirname "$0")"
source ../perfil/nula-env.sh
source ../perfil/nula-enxuto.sh
export CARGO_PROFILE_RELEASE_OPT_LEVEL=${NULA_OPT:-3}
if [ "${NULA_ESTATICO:-1}" = 1 ]; then
	export RUSTFLAGS="$RUSTFLAGS -C target-feature=+crt-static"
fi
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/tmp/e2-target}
cargo build --release $NULA_ENXUTO_ARGS "$@"
B=$CARGO_TARGET_DIR/x86_64-unknown-linux-gnu/release/nula-e2fs
mkdir -p /tmp/e2-bin
for f in lsattr chattr filefrag e2label dumpe2fs; do ln -sf $B /tmp/e2-bin/$f; done
ls -l $B
