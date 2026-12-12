#!/bin/sh
# Monta o disco de teste (GPT: ESP FAT + raiz ext4) com busybox, Nulit, nula-acpid e efibootmgr.
#   montar_vm.sh <saída> <nulit> <acpid> <kernel> <uki|grub0|grub5>
# Precisa: busybox estático, ukify + linuxx64.efi.stub, grub-mkstandalone, mtools, mkfs.vfat, mkfs.ext4, sfdisk.
set -eu
SAI=$1; NULIT=$2; ACPID=$3; KERNEL=$4; LOADER=$5
AQUI=$(cd "$(dirname "$0")" && pwd)
VER=$(basename "$KERNEL" | sed 's/^vmlinuz-//')
T=$(mktemp -d); R=$T/raiz
mkdir -p $R/bin $R/sbin $R/usr/bin $R/usr/sbin $R/etc/nulit/servicos $R/etc/acpi/events $R/boot/efi \
	$R/proc $R/sys $R/dev $R/run $R/tmp $R/var/lib $R/teste $R/lib/modules $R/root
cp /bin/busybox $R/bin/busybox
for a in $(/bin/busybox --list); do [ -e $R/bin/$a ] || ln -s busybox $R/bin/$a; done
cp "$NULIT" $R/usr/bin/nulit
for l in reboot poweroff halt; do rm -f $R/bin/$l; ln -s ../usr/bin/nulit $R/bin/$l; done
cp "$ACPID" $R/usr/sbin/acpid
mkdir -p $R/usr/libexec && cp "$AQUI/../bin/nula-botao" $R/usr/libexec/
cp "$AQUI/../bin/nula-boot-direto" "$AQUI/../bin/nula-reiniciar" $R/usr/bin/
cp /usr/bin/efibootmgr $R/usr/bin/
for lib in $(ldd /usr/bin/efibootmgr | grep -o '/[^ ]*'); do mkdir -p $R$(dirname $lib); cp -L $lib $R$lib; done
cp "$KERNEL" $R/boot/
for m in nls_iso8859_1 ttm drm_ttm_helper drm_vram_helper bochs; do
	f=$(modinfo -k "$VER" -F filename $m); zstd -qdc "$f" > $R/lib/modules/$m.ko
done
cp "$AQUI"/vm/*.sh $R/teste/
cp -r "$AQUI"/vm/servicos/* $R/etc/nulit/servicos/
cp "$AQUI"/vm/acpi/* $R/etc/acpi/events/
echo nula-teste > $R/etc/hostname
echo 'ID=nulaos
NAME="NulaOS (teste)"' > $R/etc/os-release
LINHA="console=ttyS0 root=/dev/vda2 rw rootfstype=ext4 init=/usr/bin/nulit loglevel=7"
printf 'LINHA="%s"\nESP=/boot/efi\n' "$LINHA" > $R/etc/default-nula-boot-direto
mkdir -p $R/etc/default && mv $R/etc/default-nula-boot-direto $R/etc/default/nula-boot-direto
"$NULIT" compilar $R/etc/nulit/servicos $R/etc/nulit/nulit.conf $R/etc/nulit/grafo 2>/dev/null || true
rm -f $R/etc/nulit/grafo  # o Nulit lê os textos no primeiro boot (o caminho absoluto é o do convidado)

# ESP
dd if=/dev/zero of=$T/esp.img bs=1M count=64 status=none
mkfs.vfat -F 32 $T/esp.img >/dev/null
mmd -i $T/esp.img ::/EFI ::/EFI/BOOT ::/EFI/Nula
case $LOADER in
uki)
	ukify build --linux "$KERNEL" --cmdline "$LINHA" --uname "$VER" --os-release "@$R/etc/os-release" \
		--stub /usr/lib/systemd/boot/efi/linuxx64.efi.stub --output $T/nula.efi >/dev/null
	mcopy -i $T/esp.img $T/nula.efi ::/EFI/BOOT/BOOTX64.EFI ;;
grub*)
	TO=${LOADER#grub}
	cat > $T/grub.cfg <<G
set timeout=$TO
menuentry "NulaOS" {
	insmod part_gpt
	insmod ext2
	linux (hd0,gpt2)/boot/vmlinuz-$VER $LINHA
}
G
	grub-mkstandalone -O x86_64-efi -o $T/grubx64.efi --modules="part_gpt ext2 linux normal" \
		"boot/grub/grub.cfg=$T/grub.cfg" >/dev/null
	mcopy -i $T/esp.img $T/grubx64.efi ::/EFI/BOOT/BOOTX64.EFI ;;
esac

# raiz
dd if=/dev/zero of=$T/raiz.img bs=1M count=200 status=none
mkfs.ext4 -q -F -d $R $T/raiz.img

# disco GPT: 1 MiB de folga, ESP 64 MiB, raiz 200 MiB
dd if=/dev/zero of="$SAI" bs=1M count=266 status=none
sfdisk -q "$SAI" <<S
label: gpt
start=2048, size=131072, type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B
start=133120, size=409600, type=0FC63DAF-8483-4772-8E79-3D69C47D4709
S
dd if=$T/esp.img of="$SAI" bs=512 seek=2048 conv=notrunc status=none
dd if=$T/raiz.img of="$SAI" bs=512 seek=133120 conv=notrunc status=none
rm -rf "$T"
echo "disco $SAI ($LOADER) pronto"
