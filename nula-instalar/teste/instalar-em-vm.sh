#!/bin/sh
# Testa o nula-instalar (Rust) de ponta a ponta no QEMU, com UEFI (OVMF).
# Baseado no nula-iso/teste/instalador-em-vm.sh: uma raiz Linux qualquer com
# kernel, dracut, grub, btrfs-progs, o nula-base, o nula-instalar e o volta faz
# o papel da live; o instalador roda nela contra um disco virtual vazio.
#
#   sudo ./instalar-em-vm.sh <raiz-live> [pasta] [auto|tui]
#
# auto: usa --auto (como o serviço nula-auto). Depois de instalar, confere os
#       subvolumes e o ponto 1 do volta, "estraga" a raiz e roda
#       `volta voltar 1` pelo pendrive; a fase 2 então boota a raiz que voltou.
# tui:  responde as perguntas pelo terminal (script + pipe), com erros de
#       propósito (usuário com maiúscula, fuso "?") pra ver se ele pergunta de novo.
#
# Passa quando a fase 1 imprime NULA-INSTALAR ok (e, no auto, VOLTA ok) e a
# fase 2 boota só do disco e chega no login.
set -eu
RAIZ=${1:?uso: $0 <raiz-live> [pasta] [auto|tui] [pc|generico]}
W=${2:-/tmp/nula-inst-rust}
MODO=${3:-auto}
case "$W" in ""|/) exit 1 ;; esac
OVMF_CODE=${OVMF_CODE:-$(ls /usr/share/OVMF/OVMF_CODE_4M.fd /usr/share/edk2/x64/OVMF_CODE.4m.fd /usr/share/edk2-ovmf/x64/OVMF_CODE.fd 2>/dev/null | head -1)}
OVMF_VARS=${OVMF_VARS:-$(ls /usr/share/OVMF/OVMF_VARS_4M.fd /usr/share/edk2/x64/OVMF_VARS.4m.fd /usr/share/edk2-ovmf/x64/OVMF_VARS.fd 2>/dev/null | head -1)}
[ -n "$OVMF_CODE" ] || { echo "falta o OVMF" >&2; exit 1; }
ACEL=tcg; [ -w /dev/kvm ] && ACEL=kvm
# no TCG o -cpu max derrubou o qemu 8.2 (segfault) ao subir o kernel pelo GRUB
CPU2=qemu64,+ssse3,+sse4.1,+sse4.2,+popcnt; [ $ACEL = kvm ] && CPU2=host
mkdir -p "$W"

cat >"$RAIZ/usr/local/sbin/nula-teste-init" <<'I'
#!/bin/sh
mount -t proc proc /proc; mount -t sysfs sys /sys; mount -t devtmpfs dev /dev 2>/dev/null
mkdir -p /dev/pts /run; mount -t devpts devpts /dev/pts; mount -t tmpfs tmpfs /run
mount -o remount,rw /
mount -t efivarfs efivarfs /sys/firmware/efi/efivars 2>/dev/null
MODO=$(cat /etc/nula-teste-modo)
ini=$(date +%s)
if [ "$MODO" = tui ]; then
	# respostas, uma por linha (vazio = aceita o padrão)
	printf '%s\n' "" nulatui Dani dani "Dani Teste" teste123 teste123 "?" America/Araguaina "" "" n n "" "" APAGAR >/run/respostas
	# o script não sai sozinho enquanto o stdin está aberto: espera o
	# nula-instalar terminar e fecha
	( sleep 2; cat /run/respostas; sleep 3600 ) | NULA_TESTE=1 script -qfec nula-instalar /dev/null &
	sleep 10
	while pgrep -x nula-instalar >/dev/null; do sleep 2; done
	pkill -x sleep; sleep 1; pkill -x script
	ok=0; grep -qx fim /var/log/nula-instalar.log && ok=1
else
	cat >/run/instalar.conf <<C
DISCO=/dev/vdb
MAQUINA=nulateste
USUARIO=dani
SENHA=teste123
NOME="Teste"
TESTE=1
INITRAMFS=$(cat /etc/nula-teste-initramfs)
C
	ok=0; nula-instalar --auto /run/instalar.conf && ok=1
fi
fim=$(date +%s)
if [ $ok = 1 ]; then echo "NULA-INSTALAR ok em $((fim-ini)) s"; else echo "NULA-INSTALAR falha"; tail -30 /var/log/nula-instalar.log; fi
grep '^tempo' /var/log/nula-instalar.log

# confere o disco instalado
mkdir -p /t /m
mount -o subvolid=5 /dev/vdb3 /t && {
	echo "subvolumes no topo: $(ls /t | tr '\n' ' ')"
	echo "ponto 1: $(tr '\n' ' ' </t/@volta/1/info 2>/dev/null)"
	echo "ponto 1 só leitura: $(btrfs property get -ts /t/@volta/1/raiz ro 2>&1)"
	echo "fstab: $(grep -c 'subvol=@' /t/@/etc/fstab) linhas com subvol"
	echo "grub: $(grep -c 'rootflags=subvol=@' /t/@/boot/grub/grub.cfg) entradas com rootflags=subvol=@, $(grep -c 'root=UUID=' /t/@/boot/grub/grub.cfg) com root=UUID"
	echo "usuario: $(grep '^dani:' /t/@/etc/passwd)"
	echo "fuso: $(readlink /t/@/etc/localtime)"
	echo "initramfs: $(du -h /t/@/boot/initramfs-*.img | cut -f1 | tr '\n' ' ')$( [ -e /t/@/etc/dracut.conf.d/10-nula-este-pc.conf ] && echo 'só deste PC' || echo 'genérico')"
	umount /t
}
volta --dispositivo /dev/vdb3 --subvol @ listar
if [ "$MODO" = auto ] && [ $ok = 1 ]; then
	# estraga a raiz e volta pro ponto 1, como faria pelo pendrive
	mount -o subvol=@ /dev/vdb3 /m
	echo quebrado >/m/etc/ESTRAGADO; rm -rf /m/usr/share/doc
	umount /m
	t0=$(date +%s%N)
	volta --dispositivo /dev/vdb3 --subvol @ --sim voltar 1
	t1=$(date +%s%N)
	mount -o subvol=@ /dev/vdb3 /m
	if [ ! -e /m/etc/ESTRAGADO ] && [ -d /m/usr/share/doc ]; then echo "VOLTA ok: voltar 1 levou $(( (t1-t0)/1000000 )) ms"; else echo "VOLTA falha"; fi
	umount /m
	mount -o subvolid=5 /dev/vdb3 /t && { echo "depois de voltar: $(ls /t | tr '\n' ' ')"; umount /t; }
	# troca pro initramfs genérico e de volta, como o Dani faria no sistema instalado
	mount -o subvol=@ /dev/vdb3 /m && mount /dev/vdb2 /m/boot/efi
	for d in proc sys dev; do mount --rbind /$d /m/$d; done
	for m in generico pc; do
		t0=$(date +%s)
		if chroot /m /usr/bin/nula-instalar --initramfs $m >/run/troca.txt 2>&1; then
			c=$( [ -e /m/etc/dracut.conf.d/10-nula-este-pc.conf ] && echo pc || echo generico)
			echo "TROCA $m: $( [ $c = $m ] && echo ok || echo falha) em $(( $(date +%s)-t0 )) s, initramfs $(du -h /m/boot/initramfs-*.img | cut -f1)"
		else echo "TROCA $m: falha"; cat /run/troca.txt; fi
	done
	for d in proc sys dev; do umount -R /m/$d; done
	umount /m/boot/efi; umount /m
fi
sync; echo o >/proc/sysrq-trigger; sleep 5
I
chmod +x "$RAIZ/usr/local/sbin/nula-teste-init"
echo "$MODO" >"$RAIZ/etc/nula-teste-modo"
echo "${4:-pc}" >"$RAIZ/etc/nula-teste-initramfs"

KVER=$(ls "$RAIZ/usr/lib/modules" | sort -V | tail -1)
cp "$RAIZ/boot/vmlinuz-$KVER" "$W/vmlinuz"
INITRD=$(ls "$RAIZ/boot/initrd.img-$KVER" "$RAIZ/boot/initramfs-$KVER.img" 2>/dev/null | head -1)
cp "$INITRD" "$W/initrd"

echo "== montando a imagem da live ($(du -sh "$RAIZ" | cut -f1)), modo $MODO"
rm -f "$W/live.img" "$W/disco.qcow2"
mke2fs -q -t ext4 -L nulalive -d "$RAIZ" "$W/live.img" 6G
qemu-img create -q -f qcow2 "$W/disco.qcow2" 20G
cp "$OVMF_VARS" "$W/vars.fd"

echo "== fase 1: instalar (acel=$ACEL) $(date +%T)"
timeout 3600 qemu-system-x86_64 -machine q35,accel=$ACEL -cpu max -smp 4 -m 3072 \
	-drive if=pflash,format=raw,readonly=on,file="$OVMF_CODE" \
	-drive if=pflash,format=raw,file="$W/vars.fd" \
	-kernel "$W/vmlinuz" -initrd "$W/initrd" \
	-append "root=/dev/vda rw console=ttyS0 init=/usr/local/sbin/nula-teste-init" \
	-drive file="$W/live.img",format=raw,if=virtio \
	-drive file="$W/disco.qcow2",format=qcow2,if=virtio \
	-display none -serial file:"$W/fase1.log" -no-reboot || true
grep -a -q "NULA-INSTALAR ok" "$W/fase1.log" || { echo "FASE 1 FALHOU"; tail -40 "$W/fase1.log"; exit 1; }
grep -a -E "NULA-INSTALAR|^tempo|subvolumes|ponto 1|fstab:|grub:|usuario:|fuso:|initramfs:|TROCA|VOLTA|depois de voltar|^ +[0-9]+ " "$W/fase1.log"
if [ "$MODO" = auto ]; then grep -a -q "VOLTA ok" "$W/fase1.log" && [ "$(grep -a -c 'TROCA .*: ok' "$W/fase1.log")" = 2 ] || { echo "VOLTA/TROCA FALHOU"; exit 1; }; fi
echo "fase 1 ok"

echo "== fase 2: boot do disco instalado (só UEFI, sem a live) $(date +%T)"
cp "$OVMF_VARS" "$W/vars2.fd"
timeout 1800 qemu-system-x86_64 -machine q35,accel=$ACEL -cpu $CPU2 -smp 4 -m 3072 \
	-drive if=pflash,format=raw,readonly=on,file="$OVMF_CODE" \
	-drive if=pflash,format=raw,file="$W/vars2.fd" \
	-drive file="$W/disco.qcow2",format=qcow2,if=virtio \
	-display none -serial file:"$W/fase2.log" -no-reboot &
QP=$!
i=0
while [ $i -lt 1500 ]; do
	grep -a -q "login:" "$W/fase2.log" 2>/dev/null && break
	sleep 5; i=$((i+5))
done
kill $QP 2>/dev/null || true
if grep -a -q "login:" "$W/fase2.log"; then
	echo "fase 2 ok: chegou no login em ~${i} s"
	grep -a -o -E "rootflags=subvol=@|root=UUID=[^ ]*|nula(teste|tui) login:" "$W/fase2.log" | sort -u
else
	echo "FASE 2 FALHOU"; tail -40 "$W/fase2.log"; exit 1
fi
