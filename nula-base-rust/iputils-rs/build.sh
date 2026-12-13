#!/bin/bash
# Compila o nula-iputils com o perfil Nula + perfil enxuto (std recompilada, panic=immediate-abort).
# NULA_OPT=s (padrão) ou NULA_OPT=3. A pasta do projeto é noexec: o alvo fica em /tmp/ip-target.
# Binário: /tmp/ip-target/x86_64-unknown-linux-gnu/release/nula-iputils
set -eu
cd "$(dirname "$0")"
source ../perfil/nula-env.sh
source ../perfil/nula-enxuto.sh
export CARGO_PROFILE_RELEASE_OPT_LEVEL=${NULA_OPT:-s}
# Sem tabelas de unwind (panic=immediate-abort não precisa): o .eh_frame (1,3 KB) empurrava o
# segmento só-leitura pra uma terceira página. Os argumentos de link (-z separate-code e frio.ld)
# estão no nula-iputils/build.rs.
export RUSTFLAGS="$RUSTFLAGS -Cforce-unwind-tables=no"
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/tmp/ip-target}
cargo build --release $NULA_ENXUTO_ARGS "$@"
