#!/bin/bash
# Compila o nula-utillinux com o perfil Nula, estático (static-pie com a glibc), e o perfil
# enxuto com opt 3 (std recompilada, panic=immediate-abort; desde 0.1.0_2, 13/12).
# O alvo fica fora da pasta compartilhada (que é noexec): /tmp/ul-target.
# Binário: /tmp/ul-target/x86_64-unknown-linux-gnu/release/nula-utillinux
set -eu
cd "$(dirname "$0")"
source ../perfil/nula-env.sh
source ../perfil/nula-enxuto.sh
export CARGO_PROFILE_RELEASE_OPT_LEVEL=3   # com "s" os casos pesados ficam mais lentos
export RUSTFLAGS="$RUSTFLAGS -C target-feature=+crt-static"
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/tmp/ul-target}
cargo build --release $NULA_ENXUTO_ARGS "$@"
mkdir -p /tmp/ul-bin
