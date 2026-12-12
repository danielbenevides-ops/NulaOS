#!/bin/sh
# NulaOS: adiciona boot UEFI numa ISO do void-mklive que so tem BIOS (isolinux).
# Mantem o isolinux (BIOS) e acrescenta uma ESP FAT com grub standalone (UEFI).
# uso: build-uefi.sh <iso-de-entrada> <iso-de-saida> [pasta de trabalho]
set -eu
SRC=${1:?uso: $0 <iso-de-entrada> <iso-de-saida> [pasta de trabalho]}
OUT=${2:?falta a iso de saida}
W=${3:-/tmp/nula-uefi}
case "$W" in ""|/) echo "pasta de trabalho invalida" >&2; exit 1;; esac
rm -rf "${W:?}/iso" "${W:?}/esp"
mkdir -p "$W/iso" "$W/esp/EFI/BOOT"
xorriso -osirrox on -indev "$SRC" -extract / "$W/iso" >/dev/null 2>&1
# o grub le o label da ISO; as entradas repetem os parametros do isolinux.cfg
cat > "$W/grub.cfg" <<'G'
set timeout=5
set default=0
search --no-floppy --set=root --label VOID_LIVE
menuentry "NulaOS (UEFI)" {
	linux /boot/vmlinuz root=live:CDLABEL=VOID_LIVE init=/sbin/init ro rd.luks=0 rd.md=0 rd.dm=0 loglevel=4 vconsole.unicode=1 vconsole.keymap=us locale.LANG=en_US.UTF-8 rd.overlayfs=1 console=tty0 console=ttyS0,115200
	initrd /boot/initrd
}
menuentry "NulaOS (UEFI, sem grafico)" {
	linux /boot/vmlinuz root=live:CDLABEL=VOID_LIVE init=/sbin/init ro rd.luks=0 rd.md=0 rd.dm=0 loglevel=4 vconsole.unicode=1 vconsole.keymap=us locale.LANG=en_US.UTF-8 rd.overlayfs=1 nomodeset console=tty0 console=ttyS0,115200
	initrd /boot/initrd
}
G
grub-mkstandalone -O x86_64-efi -o "$W/esp/EFI/BOOT/BOOTX64.EFI" \
	--modules="part_gpt part_msdos fat iso9660 search search_label linux normal configfile echo" \
	"boot/grub/grub.cfg=$W/grub.cfg"
truncate -s 64M "$W/efiboot.img"
mkfs.fat -F 32 -n NULAEFI "$W/efiboot.img" >/dev/null
mmd -i "$W/efiboot.img" ::/EFI ::/EFI/BOOT
mcopy -i "$W/efiboot.img" "$W/esp/EFI/BOOT/BOOTX64.EFI" ::/EFI/BOOT/
cp "$W/efiboot.img" "$W/iso/boot/efiboot.img"
xorriso -as mkisofs -r -J -joliet-long -l -V VOID_LIVE \
	-b boot/isolinux/isolinux.bin -c boot/isolinux/boot.cat -no-emul-boot -boot-load-size 4 -boot-info-table \
	-eltorito-alt-boot -e boot/efiboot.img -no-emul-boot -isohybrid-gpt-basdat \
	-o "$OUT" "$W/iso"
echo "ISO com BIOS + UEFI: $OUT"
