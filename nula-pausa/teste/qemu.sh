#!/bin/bash
# Sobe uma VM (QEMU, sem KVM: TCG) com kernel 6.8 + initramfs de busybox, zram e os binários
# estáticos, e roda teste/vm-init.sh: caminho principal (cgroup v2 com memory).
# Uso: bash teste/qemu.sh   (precisa dos binários musl: veja o README)
set -eu
D0=$(cd "$(dirname "$0")" && pwd)
TD=${CARGO_TARGET_DIR:-$D0/../target}/x86_64-unknown-linux-musl/release
K=${KERNEL:-/boot/vmlinuz-6.8.0-155-generic}
M=${MODULOS:-/lib/modules/6.8.0-155-generic}
T=$(mktemp -d /tmp/pausa-vm.XXXX)
R=$T/raiz
mkdir -p $R/{bin,dev,proc,sys,run,tmp,etc,lib/modules}
cp /usr/bin/busybox $R/bin/busybox; ln -s busybox $R/bin/sh
cp $TD/nula-pausa $TD/examples/jogo_falso $R/bin/
cp $D0/analisar.awk $R/analisar.awk
install -m755 $D0/vm-init.sh $R/init
for m in drivers/block/zram/zram lib/lz4/lz4_compress crypto/lz4 crypto/zstd; do
    zstd -q -d -o $R/lib/modules/$(basename $m).ko $M/kernel/$m.ko.zst
done
(cd $R && find . | cpio -o -H newc --quiet | gzip -1) > $T/initramfs.gz
echo "initramfs: $(du -h $T/initramfs.gz | cut -f1), VM rodando (TCG, demora uns minutos)..."
timeout ${TEMPO:-1800} qemu-system-x86_64 -accel tcg,thread=multi -m 2048 -smp 2 -nographic -no-reboot \
    -kernel $K -initrd $T/initramfs.gz -append "console=ttyS0 quiet panic=-1 rdinit=/init" > $T/serial.log 2>&1 || true
tr -d '\r' < $T/serial.log | grep -v '^q ' | sed -n '/== VM/,/FIM-VM/p'
echo "serial em $T/serial.log"
