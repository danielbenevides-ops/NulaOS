#!/bin/sh
# NulaOS: teste do caminho "sem pendrive" (windows/preparar-ssd.ps1) numa VM.
#
#   sudo ./testar-ssd-vm.sh <NulaOS.iso> [pasta-de-trabalho]
#
# Monta dois discos do jeito que o PC do Dani fica depois do script do Windows:
#   disco 1 "Windows": GPT com ESP (EFI/Microsoft/Boot/bootmgfw.efi), MSR e
#           uma partição NTFS com um arquivo. NÃO pode mudar nem 1 byte.
#   disco 2 "SSD secundário": o que o preparar-ssd.ps1 deixa: MSR + partição
#           VOID_LIVE (FAT32, tipo EFI) com os arquivos da ISO e o boot na RAM.
# Fase 1: boota pelo disco 2 (sem CD, sem pendrive), a live vai pra RAM e o
#         nula-auto instala no disco 2 (DISCO=/dev/vdb).
# Confere: disco 1 igual (sha256), tabela do disco 2, GRUB com o Windows.
# Fase 2: boota o NulaOS instalado (com o disco do Windows junto) e roda o
#         nula-autoteste.
# Saída: resultado.txt (linhas SSD-TESTE e NULA-TESTE), fase1.log, fase2.log.
# Precisa: qemu, OVMF, sgdisk, mtools, dosfstools, ntfs-3g (mkntfs/ntfscp),
#          xorriso; root pra conferir o grub.cfg (losetup + mount).
set -eu
AQUI=$(cd "$(dirname "$0")" && pwd)
ISO=${1:?uso: $0 <iso> [pasta]}
W=${2:-/tmp/nula-teste-ssd}
case "$W" in ""|/) exit 1 ;; esac
mkdir -p "$W"
OVMF_CODE=${OVMF_CODE:-$(ls /usr/share/edk2/x64/OVMF_CODE.4m.fd /usr/share/edk2/x64/OVMF_CODE.fd /usr/share/OVMF/OVMF_CODE_4M.fd /usr/share/edk2-ovmf/x64/OVMF_CODE.fd 2>/dev/null | head -1)}
OVMF_VARS=${OVMF_VARS:-$(ls /usr/share/edk2/x64/OVMF_VARS.4m.fd /usr/share/edk2/x64/OVMF_VARS.fd /usr/share/OVMF/OVMF_VARS_4M.fd /usr/share/edk2-ovmf/x64/OVMF_VARS.fd 2>/dev/null | head -1)}
[ -n "$OVMF_CODE" ] && [ -n "$OVMF_VARS" ] || { echo "falta o OVMF" >&2; exit 1; }
ACEL=tcg; [ -w /dev/kvm ] && ACEL=kvm
CPU=qemu64,+ssse3,+sse4.1,+sse4.2,+popcnt; [ $ACEL = kvm ] && CPU=host
MEM=${MEM:-6144}
RES="$W/resultado.txt"
: >"$RES"
ok() { echo "SSD-TESTE ok $*" | tee -a "$RES"; }
falha() { echo "SSD-TESTE falha $*" | tee -a "$RES"; }
echo "acelerador: $ACEL"

# ---- disco 1: "Windows" (8 GiB): ESP 100 MiB, MSR 16 MiB, NTFS no resto
WIN="$W/windows.raw"
rm -f "$WIN" "$W"/*.img
truncate -s 8G "$WIN"
sgdisk -n1:2048:+100M -t1:ef00 -c1:"EFI system partition" \
	-n2:0:+16M -t2:0c01 -c2:"Microsoft reserved partition" \
	-n3:0:0 -t3:0700 -c3:"Basic data partition" "$WIN" >/dev/null
ini() { sgdisk -i "$2" "$1" | sed -n 's/^First sector: \([0-9]*\).*/\1/p'; }
fim() { sgdisk -i "$2" "$1" | sed -n 's/^Last sector: \([0-9]*\).*/\1/p'; }
mkfs.vfat -F 32 -n SYSTEM -C "$W/esp.img" $(( ($(fim "$WIN" 1) - $(ini "$WIN" 1) + 1) / 2 )) >/dev/null
mmd -i "$W/esp.img" ::/EFI ::/EFI/Microsoft ::/EFI/Microsoft/Boot
head -c 65536 /dev/urandom >"$W/bootmgfw.efi"
mcopy -i "$W/esp.img" "$W/bootmgfw.efi" ::/EFI/Microsoft/Boot/bootmgfw.efi
dd if="$W/esp.img" of="$WIN" bs=512 seek="$(ini "$WIN" 1)" conv=notrunc status=none
NS=$(( $(fim "$WIN" 3) - $(ini "$WIN" 3) + 1 ))
truncate -s $((NS * 512)) "$W/ntfs.img"
mkntfs -q -F -Q -s 512 -L Windows -p "$(ini "$WIN" 3)" -H 255 -S 63 "$W/ntfs.img" >/dev/null
echo "arquivo do Dani que não pode sumir" >"$W/importante.txt"
ntfscp -q "$W/ntfs.img" "$W/importante.txt" importante.txt
dd if="$W/ntfs.img" of="$WIN" bs=512 seek="$(ini "$WIN" 3)" conv=notrunc,sparse status=none
rm -f "$W/esp.img" "$W/ntfs.img"
SHA_WIN=$(sha256sum "$WIN" | cut -d' ' -f1)
echo "disco do Windows: $SHA_WIN"

# ---- disco 2: "SSD secundário" como o preparar-ssd.ps1 deixa (40 GiB)
SSD="$W/ssd.raw"
rm -f "$SSD"
truncate -s 40G "$SSD"
sgdisk -n1:2048:+16M -t1:0c01 -c1:"Microsoft reserved partition" \
	-n2:0:+4G -t2:ef00 -c2:"Basic data partition" "$SSD" >/dev/null
rm -rf "$W/iso"
mkdir -p "$W/iso"
xorriso -osirrox on -indev "$ISO" -extract / "$W/iso" >/dev/null 2>&1
chmod -R u+w "$W/iso"
[ -f "$W/iso/EFI/BOOT/BOOTX64.EFI" ] || { falha "iso-sem-EFI-BOOT (build antigo)"; exit 1; }
grep -q '^default=linux$' "$W/iso/boot/grub/grub_void.cfg" || { falha "iso-sem-default-linux"; exit 1; }
sed -i 's/^default=linux$/default=linuxram/' "$W/iso/boot/grub/grub_void.cfg"
# console na serial só no teste (a ISO oficial sai com quiet)
sed -i -e 's|/boot/vmlinuz|/boot/vmlinuz console=ttyS0,115200 console=tty0 earlyprintk=serial,ttyS0,115200|' -e 's/ quiet\([[:space:]]\|$\)/\1/' -e 's/terminal_output gfxterm$/terminal_output gfxterm serial/' -e '1i serial --unit=0 --speed=115200\nterminal_input console serial\nterminal_output console serial' "$W/iso/boot/grub/grub_void.cfg"
mkfs.vfat -F 32 -n VOID_LIVE -C "$W/live.img" $(( ($(fim "$SSD" 2) - $(ini "$SSD" 2) + 1) / 2 )) >/dev/null
( cd "$W/iso" && mcopy -s -i "$W/live.img" ./* ::/ )
dd if="$W/live.img" of="$SSD" bs=512 seek="$(ini "$SSD" 2)" conv=notrunc,sparse status=none
rm -rf "$W/live.img" "$W/iso"
ok "discos-montados"

# ---- respostas
cat >"$W/instalar.conf" <<C
DISCO=/dev/vdb
MAQUINA=nulassd
USUARIO=dani
SENHA=teste123
NOME="Teste"
FUSO=America/Fortaleza
ENTRAR_SOZINHO=1
TESTE=1
DEPOIS=desligar
C
P=${HTTPS_PROXY:-${https_proxy:-}}
: >"$W/proxy.env"
if [ -n "$P" ]; then
	P=$(echo "$P" | sed -e 's#127\.0\.0\.1#10.0.2.2#' -e 's#localhost#10.0.2.2#')
	printf 'HTTPS_PROXY=%s\nhttps_proxy=%s\nHTTP_PROXY=%s\nhttp_proxy=%s\n' "$P" "$P" "$P" "$P" >"$W/proxy.env"
fi
rm -f "$W/auto.img"
mkfs.vfat -C -n NULAAUTO "$W/auto.img" 4096 >/dev/null
mcopy -i "$W/auto.img" "$W/instalar.conf" ::/instalar.conf
[ -s "$W/proxy.env" ] && mcopy -i "$W/auto.img" "$W/proxy.env" ::/proxy.env
cp "$OVMF_VARS" "$W/vars.fd"

BASE="-machine q35,accel=$ACEL -cpu $CPU -smp 4 -m $MEM
 -drive if=pflash,format=raw,readonly=on,file=$OVMF_CODE
 -drive if=pflash,format=raw,file=$W/vars.fd
 -nic user,model=virtio-net-pci -no-reboot"
DISCOS="-drive file=$WIN,format=raw,if=none,id=win -device virtio-blk-pci,drive=win,bootindex=2
 -drive file=$SSD,format=raw,if=none,id=ssd -device virtio-blk-pci,drive=ssd,bootindex=1"

echo "== fase 1: boot pela partição VOID_LIVE do SSD e instalar nele ($(date +%T))"
# shellcheck disable=SC2086
rm -f "$W/mon1.sock"
timeout "${TEMPO_FASE1:-7200}" qemu-system-x86_64 $BASE $DISCOS \
	-drive file="$W/auto.img",format=raw,if=none,id=auto -device virtio-blk-pci,drive=auto \
	-display none -serial file:"$W/fase1.log" \
	-monitor unix:"$W/mon1.sock",server,nowait &
Q1=$!
"$AQUI/vigiar-tela.sh" "$W/mon1.sock" "$W/telas1" $Q1 "${OLHAR_TELA:-90}" &
# sem sinal do kernel na serial em SEM_KERNEL s: desiste cedo (a tela já foi pro log)
( sleep "${SEM_KERNEL:-480}"; grep -a -q "Linux version" "$W/fase1.log" || { echo "sem sinal do kernel na serial em ${SEM_KERNEL:-480} s, parando"; kill $Q1; } ) 2>/dev/null &
wait $Q1 || true
if grep -a -q "NULA-INSTALAR ok" "$W/fase1.log"; then ok "instalou-pelo-ssd"; else
	falha "instalou-pelo-ssd"; tail -200 "$W/fase1.log"; exit 1
fi

# ---- conferências do lado de fora
if [ "$(sha256sum "$WIN" | cut -d' ' -f1)" = "$SHA_WIN" ]; then ok "disco-do-windows-intacto"; else falha "disco-do-windows-intacto"; fi
T=$(sgdisk -p "$SSD")
echo "$T"
if echo "$T" | grep -q "NULA-EFI" && echo "$T" | grep -q "NULA-RAIZ" && ! echo "$T" | grep -q "Basic data"; then
	ok "ssd-com-layout-do-nula"
else falha "ssd-com-layout-do-nula"; fi
if [ "$(id -u)" = 0 ] && command -v losetup >/dev/null; then
	L=$(losetup -fP --show "$SSD")
	mkdir -p "$W/m"
	if mount -o ro,subvol=@ "${L}p3" "$W/m" 2>/dev/null; then
		if grep -q 'menuentry .*Windows' "$W/m/boot/grub/grub.cfg"; then ok "grub-com-windows"; else falha "grub-com-windows"; fi
		grep -a "NulaOS instalador\|Windows\|entrada" "$W/m/var/log/nula-instalar.log" | tail -5 || true
		umount "$W/m"
	else falha "montar-raiz-pra-conferir"; fi
	losetup -d "$L"
else echo "(sem root: não conferi o grub.cfg por fora)"; fi

echo "== fase 2: primeiro boot do NulaOS instalado no SSD ($(date +%T))"
# shellcheck disable=SC2086
timeout "${TEMPO_FASE2:-7200}" qemu-system-x86_64 $BASE $DISCOS \
	-vga none -device virtio-vga \
	-audiodev none,id=som -device intel-hda -device hda-duplex,audiodev=som \
	-display none -serial file:"$W/fase2.log" || true
grep -a "NULA-TESTE" "$W/fase2.log" | tr -d '\r' >>"$RES" || true
grep -a "NULA-DIAG" "$W/fase2.log" | tr -d '\r' || true
if [ "$(sha256sum "$WIN" | cut -d' ' -f1)" = "$SHA_WIN" ]; then ok "disco-do-windows-intacto-depois-do-boot"; else falha "disco-do-windows-intacto-depois-do-boot"; fi
cat "$RES"
grep -q "NULA-TESTE fim" "$RES" || { echo "FASE 2 NÃO TERMINOU"; tail -200 "$W/fase2.log"; exit 1; }
if grep -q "falha" "$RES"; then echo "ALGUNS TESTES FALHARAM"; exit 2; fi
echo "TUDO OK"
