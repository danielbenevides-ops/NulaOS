#!/bin/bash
# Cria as imagens de teste (arquivos em /tmp/e2-img, nunca disco de verdade) com o mke2fs
# 1.47.2 compilado em /tmp/e2-c, e põe os arquivos de teste dentro (testes/fixtures.py).
set -eu
MK=${NULA_E2_MKE2FS:-/tmp/e2-c/usr/sbin/mke2fs}
I=/tmp/e2-img
mkdir -p $I
case "$I" in /tmp/e2-*) ;; *) echo "pasta errada"; exit 1;; esac
rm -f $I/ext4.img $I/ext2.img $I/ext4k1.img
# UUID e hash fixos: as imagens saem iguais a cada vez
E="-E hash_seed=0e2f0e2f-0000-4000-8000-000000000001"
$MK -q -F -t ext4 -b 4096 -O inline_data,verity -U 0e2f0e2f-0000-4000-8000-0000000000a4 -L nula-ext4 $E $I/ext4.img 96M
$MK -q -F -t ext2 -b 1024 -U 0e2f0e2f-0000-4000-8000-0000000000a2 -L nula-ext2 $E $I/ext2.img 24M
$MK -q -F -t ext4 -b 1024 -U 0e2f0e2f-0000-4000-8000-0000000000a1 $E $I/ext4k1.img 32M
bash "$(dirname "$0")/ns.sh" python3 -I "$(dirname "$0")/fixtures.py"
