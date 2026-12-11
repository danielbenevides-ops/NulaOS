#!/bin/bash
# simula o do_build do xbps-src (patch Nula) num template com nula_enxuto=yes
set -e
VP=/home/user/vpt2
export PATH=/home/user/w/tgt-nb/release:$PATH
XBPS_NULA=yes; XBPS_NULA_NIVEL=x86-64-v3; export XBPS_NULA XBPS_NULA_NIVEL
nula_enxuto=yes
. $VP/common/environment/build-style/cargo.sh
echo "hostmakedepends:$hostmakedepends"
do_build() { :; }
. $VP/common/build-style/cargo.sh
make_cmd=cargo RUST_TARGET=x86_64-unknown-linux-gnu
export CARGO_TARGET_DIR=/home/user/w/tgt-glue
cd /home/user/w/reconstruction/xbps-uhelper/rust_faithful
do_build
ls -l $CARGO_TARGET_DIR/x86_64-unknown-linux-gnu/release/xbps-uhelper
$CARGO_TARGET_DIR/x86_64-unknown-linux-gnu/release/xbps-uhelper getpkgversion app-2.0_1
