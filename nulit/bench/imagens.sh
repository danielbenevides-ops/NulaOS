#!/bin/bash
# Gera img-A.ext4 (sem udev) e img-B.ext4 (com udev) a partir do rootfs.
set -e
cd "$(dirname $0)/.."
N=nulit/target/x86_64-unknown-linux-musl/release/nulit
M=medidor/target/x86_64-unknown-linux-musl/release/medidor
for C in A B; do bench/montar_rootfs.sh rootfs $C $N $M >/dev/null && rm -f img-$C.ext4 && mke2fs -q -t ext4 -d rootfs img-$C.ext4 600M; done
echo imagens ok
