#!/bin/bash
# Simula o do_build do xbps-src com o patch Nula, fora do chroot.
set -e
VP=/tmp/vp
export PATH=/home/user/build/nula-build/target/release:$PATH
export XBPS_WRAPPERDIR=/home/user/build/glue/wrappers XBPS_MAKEJOBS=4
mkdir -p $XBPS_WRAPPERDIR
XBPS_NULA=yes XBPS_NULA_NIVEL=x86-64-v3 XBPS_NULA_PGO=yes XBPS_NULA_BOLT=yes
export XBPS_NULA XBPS_NULA_NIVEL XBPS_NULA_PGO XBPS_NULA_BOLT
. $VP/common/environment/build-style/cargo.sh
echo "hostmakedepends:$hostmakedepends"
. $VP/common/build-helper/rust.sh
export CARGO_HOME=$HOME/.cargo   # fora do chroot nao existe /host/cargo
echo "RUSTFLAGS=$RUSTFLAGS LTO=$CARGO_PROFILE_RELEASE_LTO PANIC=$CARGO_PROFILE_RELEASE_PANIC"
. $VP/common/build-style/cargo.sh
make_cmd=cargo RUST_TARGET=x86_64-unknown-linux-gnu configure_args="-p uu_sort"
export CARGO_TARGET_DIR=/home/user/build/glue/target
nula_pgo_carga='T=/home/user/build/pgo/treino.txt; $NULA_BIN/sort $T >/dev/null; $NULA_BIN/sort -u -t" " -k3,3 $T >/dev/null'
nula_bolt_bins=sort
cd /home/user/build/integra/src/uutils
do_build
ls -la $CARGO_TARGET_DIR/x86_64-unknown-linux-gnu/release/sort
