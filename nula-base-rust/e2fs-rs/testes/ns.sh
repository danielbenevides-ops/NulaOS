#!/bin/bash
# Roda um comando com as imagens de teste montadas, num namespace de montagem próprio
# (unshare -m): nada aparece nem muda nas montagens da máquina. As imagens são arquivos em
# /tmp/e2-img criados por testes/cria_imagens.sh. No fim tira +i/+a de tudo (com o chattr em C
# de referência) e desmonta.
# Uso: bash testes/ns.sh COMANDO ARGS...
set -eu
if [ "${NULA_E2_NS:-}" != 1 ]; then
	exec env NULA_E2_NS=1 unshare -m --propagation private bash "$0" "$@"
fi
I=/tmp/e2-img; M=/tmp/e2-mnt
CH=${NULA_E2_CHATTR_C:-/tmp/e2-cbin/chattr}
mkdir -p $M/ext4 $M/ext2 $M/ext4k1 $M/tmpfs $M/ramfs
mount -o loop $I/ext4.img $M/ext4
mount -o loop $I/ext2.img $M/ext2
mount -o loop $I/ext4k1.img $M/ext4k1
mount -t tmpfs -o size=16m nula-e2-tmpfs $M/tmpfs
mount -t ramfs nula-e2-ramfs $M/ramfs
limpa() {
	for d in ext4 ext2 ext4k1 tmpfs; do
		$CH -R -f -i -a $M/$d 2>/dev/null || true
	done
	sync
	umount $M/ext4 $M/ext2 $M/ext4k1 $M/tmpfs $M/ramfs
}
trap limpa EXIT
"$@"
