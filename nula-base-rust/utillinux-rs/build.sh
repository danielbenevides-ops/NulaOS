#!/bin/bash
# Compila o nula-utillinux com o perfil Nula, estático (static-pie com a glibc).
# O alvo fica fora da pasta compartilhada (que é noexec): /tmp/ul-target.
set -eu
cd "$(dirname "$0")"
source ../perfil/nula-env.sh
export RUSTFLAGS="$RUSTFLAGS -C target-feature=+crt-static"
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/tmp/ul-target}
cargo build --release "$@"
mkdir -p /tmp/ul-bin
