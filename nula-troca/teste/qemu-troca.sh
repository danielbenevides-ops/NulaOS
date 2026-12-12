#!/bin/sh
# Teste ponta a ponta da troca Nula ⇄ Windows no QEMU, com Secure Boot
# ligado e SÓ as chaves de fábrica da Microsoft no firmware (OVMF .ms).
#
# Caminho testado:
#   firmware ─► shim (Microsoft) ─► UKI "Nula" assinado com chave MOK
#   nula-windows: BootNext=Windows + zzz -R (hiberna e reinicia)
#   firmware ─► "Windows" (falso, outro UKI) ─► BootNext=NulaOS, reinicia
#   firmware ─► shim ─► UKI Nula ─► kernel acorda da hibernação
#   nula-windows continua: a mesma marca na RAM prova que nada fechou.
#
# Uso: KERNEL=/caminho/bzImage sh qemu-troca.sh [pasta-de-trabalho]
# Precisa: qemu-system-x86_64, ovmf, shim-signed (Ubuntu), systemd-boot-efi,
# systemd-ukify, sbsigntool, python3-virt-firmware, busybox-static,
# efibootmgr, dosfstools, mtools, openssl, cpio.
set -eu
AQUI=$(cd "$(dirname "$0")" && pwd)
RAIZ=$(dirname "$AQUI")
W=${1:-$(mktemp -d)}
KERNEL=${KERNEL:?defina KERNEL=bzImage (kernel sem a trava de lockdown no Secure Boot, como o do Void)}
SHIM=${SHIM:-/usr/lib/shim/shimx64.efi.signed.latest}
MM=${MM:-/usr/lib/shim/mmx64.efi}
STUB=${STUB:-/usr/lib/systemd/boot/efi/linuxx64.efi.stub}
CODE=${CODE:-/usr/share/OVMF/OVMF_CODE_4M.ms.fd}
VARS=${VARS:-/usr/share/OVMF/OVMF_VARS_4M.ms.fd}
mkdir -p "$W"; cd "$W"

echo "== chave MOK"
openssl req -new -x509 -newkey rsa:2048 -nodes -days 30 -sha256 \
	-subj "/CN=NulaOS MOK teste/" -keyout mok.key -out mok.crt 2>/dev/null

echo "== initramfs"
rm -rf rd; mkdir -p rd/bin rd/sbin rd/etc rd/proc rd/sys rd/dev rd/run rd/lib64 rd/usr/bin
cp /bin/busybox rd/bin/busybox
for a in $(rd/bin/busybox --list); do [ "$a" = busybox ] || ln -sf busybox "rd/bin/$a"; done
for b in efibootmgr flock; do cp "$(command -v $b)" rd/usr/bin/$b; done
ldd "$(command -v efibootmgr)" "$(command -v flock)" | awk '/=>/{print $3} /ld-linux/{print $1}' | sort -u | while read -r l; do
	d=rd$(dirname "$l"); mkdir -p "$d"; cp -L "$l" "$d/"
done
cp "$AQUI/zzz-void" rd/usr/bin/zzz
cp "$RAIZ/bin/nula-windows" rd/usr/bin/nula-windows
cp "$AQUI/init" rd/init
chmod +x rd/usr/bin/* rd/init
(cd rd && find . | cpio -o -H newc 2>/dev/null) > rd.cpio

echo "== UKIs assinados com a MOK"
for papel in nula win; do
	# Só o Nula acorda da hibernação; o "Windows" falso não pode ler o swap.
	extra=""; [ $papel = nula ] && extra="resume=/dev/vda2"
	ukify build --linux="$KERNEL" --initrd=rd.cpio --stub="$STUB" \
		--cmdline="console=ttyS0 papel=$papel $extra no_console_suspend" \
		--output="$papel.efi" >/dev/null
	sbsign --key mok.key --cert mok.crt --output "$papel.signed.efi" "$papel.efi" 2>/dev/null
done
sbverify --cert mok.crt nula.signed.efi

echo "== disco (ESP + swap)"
rm -f disco.img esp.img
truncate -s 600M disco.img
printf 'label: gpt\nstart=2048, size=131072, type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B\nsize=+, type=0657FD6D-A4AB-436C-8478-82BB1B87B7AD\n' | sfdisk -q disco.img
truncate -s 64M esp.img; mkfs.vfat -F 32 esp.img >/dev/null
for d in EFI EFI/BOOT EFI/NulaOS EFI/FakeWin; do mmd -i esp.img "::$d"; done
for d in BOOT NulaOS; do
	mcopy -i esp.img "$SHIM" "::EFI/$d/$( [ $d = BOOT ] && echo BOOTX64.EFI || echo shimx64.efi)"
	mcopy -i esp.img "$MM" "::EFI/$d/mmx64.efi"
	mcopy -i esp.img nula.signed.efi "::EFI/$d/grubx64.efi"
done
mcopy -i esp.img "$SHIM" ::EFI/FakeWin/shimx64.efi
mcopy -i esp.img "$MM" ::EFI/FakeWin/mmx64.efi
mcopy -i esp.img win.signed.efi ::EFI/FakeWin/grubx64.efi
dd if=esp.img of=disco.img bs=512 seek=2048 conv=notrunc status=none

echo "== firmware: chaves de fábrica (Microsoft) + MOK já confirmada"
virt-fw-vars -i "$VARS" -o vars.fd --add-mok 605dab50-e046-4300-abb6-3dd810dd8b23 mok.crt >/dev/null 2>&1
virt-fw-vars -i vars.fd --print 2>/dev/null | grep -E '^(SecureBoot|PK|KEK|db|MokList)' || true

ACEL=tcg; [ -w /dev/kvm ] && ACEL=kvm
echo "== QEMU ($ACEL)"
timeout "${TEMPO:-900}" qemu-system-x86_64 -machine q35,smm=on,accel=$ACEL -m 512 \
	-global driver=cfi.pflash01,property=secure,value=on \
	-drive if=pflash,format=raw,unit=0,file="$CODE",readonly=on \
	-drive if=pflash,format=raw,unit=1,file=vars.fd \
	-drive file=disco.img,if=virtio,format=raw \
	-nographic -no-user-config -nodefaults -serial stdio -display none \
	2>&1 | tee log.txt | grep -E 'TESTE:|Boot[0-9A-F]{4}|BootCurrent|BootNext|Hibernat|PM: |Troca|^  [A-Z]|Security Violation|Access Denied|shim' || true
echo "== resultado"
grep -q 'TESTE: OK' log.txt && { echo "PASSOU"; exit 0; } || { echo "FALHOU (veja $W/log.txt)"; exit 1; }
