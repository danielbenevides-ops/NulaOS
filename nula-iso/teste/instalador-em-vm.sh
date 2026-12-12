#!/bin/sh
# Testa o nula-instalar de ponta a ponta numa VM, sem precisar da ISO do Void:
# uma raiz Linux qualquer (com kernel, dracut, grub e o nula-base copiado) faz
# o papel da live; o instalador roda nela contra um disco virtual vazio; depois
# o disco instalado boota sozinho no QEMU com UEFI (OVMF).
#
#   sudo ./instalador-em-vm.sh <raiz-live> [pasta-de-trabalho]
#
# Passa quando a fase 1 imprime "NULA-INSTALAR ok" e a fase 2 chega no login
# (se o /home ou outro subvolume do fstab falhar, o boot cai no modo de emergência e não chega no login).
set -eu
RAIZ=${1:?uso: $0 <raiz-live> [pasta]}
W=${2:-/tmp/nula-inst-vm}
case "$W" in ""|/) exit 1 ;; esac
OVMF_CODE=${OVMF_CODE:-$(ls /usr/share/OVMF/OVMF_CODE_4M.fd /usr/share/edk2/x64/OVMF_CODE.4m.fd /usr/share/edk2-ovmf/x64/OVMF_CODE.fd 2>/dev/null | head -1)}
OVMF_VARS=${OVMF_VARS:-$(ls /usr/share/OVMF/OVMF_VARS_4M.fd /usr/share/edk2/x64/OVMF_VARS.4m.fd /usr/share/edk2-ovmf/x64/OVMF_VARS.fd 2>/dev/null | head -1)}
[ -n "$OVMF_CODE" ] || { echo "falta o OVMF" >&2; exit 1; }
ACEL=tcg; [ -w /dev/kvm ] && ACEL=kvm
# no TCG o -cpu max derrubou o qemu 8.2 (segfault) ao subir o kernel pelo GRUB
CPU2=qemu64,+ssse3,+sse4.1,+sse4.2,+popcnt; [ $ACEL = kvm ] && CPU2=host
mkdir -p "$W"

# script que roda como init na "live" de teste
cat >"$RAIZ/usr/local/sbin/nula-teste-init" <<'I'
#!/bin/sh
mount -t proc proc /proc; mount -t sysfs sys /sys; mount -t devtmpfs dev /dev 2>/dev/null
mkdir -p /dev/pts /run; mount -t devpts devpts /dev/pts; mount -t tmpfs tmpfs /run
mount -o remount,rw /
cat >/run/instalar.conf <<C
DISCO=/dev/vdb
MAQUINA=nulateste
USUARIO=dani
SENHA=teste123
NOME="Teste"
TESTE=1
C
if nula-instalar --auto /run/instalar.conf; then echo "NULA-INSTALAR ok"; else echo "NULA-INSTALAR falha"; tail -30 /var/log/nula-instalar.log; fi
sync; echo o >/proc/sysrq-trigger; sleep 5
I
chmod +x "$RAIZ/usr/local/sbin/nula-teste-init"

KVER=$(ls "$RAIZ/usr/lib/modules" | sort -V | tail -1)
cp "$RAIZ/boot/vmlinuz-$KVER" "$W/vmlinuz"
INITRD=$(ls "$RAIZ/boot/initrd.img-$KVER" "$RAIZ/boot/initramfs-$KVER.img" 2>/dev/null | head -1)
cp "$INITRD" "$W/initrd"

echo "== montando a imagem da live ($(du -sh "$RAIZ" | cut -f1))"
rm -f "$W/live.img" "$W/disco.qcow2"
mke2fs -q -t ext4 -L nulalive -d "$RAIZ" "$W/live.img" 6G
qemu-img create -q -f qcow2 "$W/disco.qcow2" 20G
cp "$OVMF_VARS" "$W/vars.fd"

echo "== fase 1: instalar (acel=$ACEL)"
timeout 3600 qemu-system-x86_64 -machine q35,accel=$ACEL -cpu max -smp 4 -m 3072 \
	-drive if=pflash,format=raw,readonly=on,file="$OVMF_CODE" \
	-drive if=pflash,format=raw,file="$W/vars.fd" \
	-kernel "$W/vmlinuz" -initrd "$W/initrd" \
	-append "root=/dev/vda rw console=ttyS0 init=/usr/local/sbin/nula-teste-init" \
	-drive file="$W/live.img",format=raw,if=virtio \
	-drive file="$W/disco.qcow2",format=qcow2,if=virtio \
	-display none -serial file:"$W/fase1.log" -no-reboot || true
grep -q "NULA-INSTALAR ok" "$W/fase1.log" || { echo "FASE 1 FALHOU"; tail -40 "$W/fase1.log"; exit 1; }
echo "fase 1 ok"

echo "== fase 2: boot do disco instalado (só UEFI, sem a live)"
cp "$OVMF_VARS" "$W/vars2.fd"
timeout 1800 qemu-system-x86_64 -machine q35,accel=$ACEL -cpu $CPU2 -smp 4 -m 3072 \
	-drive if=pflash,format=raw,readonly=on,file="$OVMF_CODE" \
	-drive if=pflash,format=raw,file="$W/vars2.fd" \
	-drive file="$W/disco.qcow2",format=qcow2,if=virtio \
	-display none -serial file:"$W/fase2.log" -no-reboot &
QP=$!
i=0
while [ $i -lt 1500 ]; do
	grep -q "login:" "$W/fase2.log" 2>/dev/null && break
	sleep 5; i=$((i+5))
done
kill $QP 2>/dev/null || true
if grep -q "login:" "$W/fase2.log"; then
	echo "fase 2 ok: chegou no login"
	grep -a -E "GRUB|NulaOS|subvol|Mounted|btrfs" "$W/fase2.log" | head -20
else
	echo "FASE 2 FALHOU"; tail -40 "$W/fase2.log"; exit 1
fi
