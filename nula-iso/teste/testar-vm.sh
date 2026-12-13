#!/bin/sh
# NulaOS: teste completo da ISO numa VM (QEMU + OVMF), sem ninguém mexer.
#
#   ./testar-vm.sh <NulaOS.iso> [pasta-de-trabalho]
#
# Fase 1: boota a ISO em UEFI com um disco extra "NULAAUTO" que traz as
#         respostas; o serviço nula-auto roda o nula-instalar e desliga.
# Fase 2: boota o disco instalado (sem a ISO). O nula-autoteste confere
#         serviços, rede, atualização, niri, som, Steam, volta e acervo,
#         escreve "NULA-TESTE ok|falha ..." na serial e desliga.
#         Quando o niri sobe, este script tira um print da tela (tela.png).
# Saída: resultado.txt (as linhas NULA-TESTE), fase1.log, fase2.log, tela.png.
# Precisa: qemu-system-x86_64, OVMF, mtools, dosfstools, python3.
# A ISO tem que ter sido feita com SERIAL=1 no construir.sh (console na serial).
set -eu
ISO=${1:?uso: $0 <iso> [pasta]}
W=${2:-/tmp/nula-teste-vm}
case "$W" in ""|/) exit 1 ;; esac
mkdir -p "$W"
AQUI=$(cd "$(dirname "$0")" && pwd)
OVMF_CODE=${OVMF_CODE:-$(ls /usr/share/edk2/x64/OVMF_CODE.4m.fd /usr/share/edk2/x64/OVMF_CODE.fd /usr/share/OVMF/OVMF_CODE_4M.fd /usr/share/edk2-ovmf/x64/OVMF_CODE.fd 2>/dev/null | head -1)}
OVMF_VARS=${OVMF_VARS:-$(ls /usr/share/edk2/x64/OVMF_VARS.4m.fd /usr/share/edk2/x64/OVMF_VARS.fd /usr/share/OVMF/OVMF_VARS_4M.fd /usr/share/edk2-ovmf/x64/OVMF_VARS.fd 2>/dev/null | head -1)}
[ -n "$OVMF_CODE" ] && [ -n "$OVMF_VARS" ] || { echo "falta o OVMF (OVMF_CODE/OVMF_VARS)" >&2; exit 1; }
ACEL=tcg; [ -w /dev/kvm ] && ACEL=kvm
# sem KVM, o -cpu max derrubou o qemu 8.2 (segfault) no boot pelo GRUB
CPU=qemu64,+ssse3,+sse4.1,+sse4.2,+popcnt; [ $ACEL = kvm ] && CPU=host
MEM=${MEM:-4096}
echo "acelerador: $ACEL, OVMF: $OVMF_CODE"

# ---- console na serial: a ISO oficial sai com "quiet" e sem ttyS0; pro teste
# troca só a linha do kernel no grub_void.cfg (o resto da ISO fica igual)
if command -v xorriso >/dev/null; then
	xorriso -osirrox on -indev "$ISO" -extract /boot/grub/grub_void.cfg "$W/grub_void.cfg" >/dev/null 2>&1
	chmod u+w "$W/grub_void.cfg" 2>/dev/null
	if [ -s "$W/grub_void.cfg" ] && ! grep -q ttyS0 "$W/grub_void.cfg"; then
		sed -i -e 's|/boot/vmlinuz|/boot/vmlinuz console=ttyS0,115200 console=tty0 earlyprintk=serial,ttyS0,115200|' -e 's/ quiet\([[:space:]]\|$\)/\1/' -e 's/terminal_output gfxterm$/terminal_output gfxterm serial/' -e '1i serial --unit=0 --speed=115200\nterminal_input console serial\nterminal_output console serial' "$W/grub_void.cfg"
		rm -f "$W/teste.iso"
		xorriso -indev "$ISO" -outdev "$W/teste.iso" -boot_image any replay \
			-update "$W/grub_void.cfg" /boot/grub/grub_void.cfg >"$W/xorriso.log" 2>&1 &&
			ISO="$W/teste.iso" && echo "console na serial: ligado (cópia da ISO em $ISO)"
	fi
else
	echo "aviso: sem xorriso, a ISO roda sem console na serial (só as marcas NULA-*)"
fi

# ---- disco de respostas
cat >"$W/instalar.conf" <<C
DISCO=/dev/vda
MAQUINA=nulateste
USUARIO=dani
SENHA=teste123
NOME="Teste"
FUSO=America/Fortaleza
ENTRAR_SOZINHO=1
TESTE=1
DEPOIS=desligar
C
# proxy do host (se houver) pra VM conseguir falar com o mirror; 127.0.0.1 vira 10.0.2.2
P=${HTTPS_PROXY:-${https_proxy:-}}
: >"$W/proxy.env"
if [ -n "$P" ]; then
	P=$(echo "$P" | sed -e 's#127\.0\.0\.1#10.0.2.2#' -e 's#localhost#10.0.2.2#')
	printf 'HTTPS_PROXY=%s\nhttps_proxy=%s\nHTTP_PROXY=%s\nhttp_proxy=%s\n' "$P" "$P" "$P" "$P" >"$W/proxy.env"
fi
CA=${SSL_CERT_FILE:-}
[ -z "$CA" ] && [ -r "$HOME/.ccr/ca-bundle.crt" ] && CA=$HOME/.ccr/ca-bundle.crt
rm -f "$W/auto.img"
mkfs.vfat -C -n NULAAUTO "$W/auto.img" 4096 >/dev/null
mcopy -i "$W/auto.img" "$W/instalar.conf" ::/instalar.conf
[ -s "$W/proxy.env" ] && mcopy -i "$W/auto.img" "$W/proxy.env" ::/proxy.env
[ -n "$CA" ] && mcopy -i "$W/auto.img" "$CA" ::/ca.crt

rm -f "$W/disco.qcow2"
qemu-img create -q -f qcow2 "$W/disco.qcow2" 30G
cp "$OVMF_VARS" "$W/vars.fd"

BASE="-machine q35,accel=$ACEL -cpu $CPU -smp 4 -m $MEM
 -drive if=pflash,format=raw,readonly=on,file=$OVMF_CODE
 -drive if=pflash,format=raw,file=$W/vars.fd
 -nic user,model=virtio-net-pci -no-reboot"

echo "== fase 1: instalar pela ISO ($(date +%T))"
# shellcheck disable=SC2086
rm -f "$W/mon1.sock"
timeout "${TEMPO_FASE1:-10800}" qemu-system-x86_64 $BASE \
	-drive file="$W/disco.qcow2",format=qcow2,if=virtio \
	-drive file="$W/auto.img",format=raw,if=virtio \
	-drive file="$ISO",media=cdrom,readonly=on \
	-boot order=d -display none -serial file:"$W/fase1.log" \
	-monitor unix:"$W/mon1.sock",server,nowait &
Q1=$!
"$AQUI/vigiar-tela.sh" "$W/mon1.sock" "$W/telas1" $Q1 "${OLHAR_TELA:-90}" &
# sem sinal do kernel na serial em SEM_KERNEL s: desiste cedo (a tela já foi pro log)
( sleep "${SEM_KERNEL:-480}"; grep -a -q "Linux version" "$W/fase1.log" || { echo "sem sinal do kernel na serial em ${SEM_KERNEL:-480} s, parando"; kill $Q1; } ) 2>/dev/null &
wait $Q1 || true
if ! grep -a -q "NULA-INSTALAR ok" "$W/fase1.log"; then
	echo "FASE 1 FALHOU ($(date +%T))"; tail -200 "$W/fase1.log"; exit 1
fi
echo "fase 1 ok ($(date +%T))"

echo "== fase 2: primeiro boot do disco instalado"
rm -f "$W/mon.sock"
# shellcheck disable=SC2086
timeout "${TEMPO_FASE2:-7200}" qemu-system-x86_64 $BASE \
	-drive file="$W/disco.qcow2",format=qcow2,if=virtio \
	-vga none -device virtio-vga \
	-audiodev none,id=som -device intel-hda -device hda-duplex,audiodev=som \
	-display none -serial file:"$W/fase2.log" \
	-monitor unix:"$W/mon.sock",server,nowait &
QP=$!
"$AQUI/vigiar-tela.sh" "$W/mon.sock" "$W/telas2" $QP "${OLHAR_TELA:-90}" &
PRINT=0
while kill -0 $QP 2>/dev/null; do
	if [ $PRINT = 0 ] && grep -a -q "NULA-TESTE tela" "$W/fase2.log" 2>/dev/null; then
		sleep 15
		python3 - "$W/mon.sock" "$W/tela.ppm" <<'PY' || true
import socket, sys, time
s = socket.socket(socket.AF_UNIX); s.connect(sys.argv[1]); time.sleep(0.5); s.recv(4096)
s.sendall(("screendump %s\n" % sys.argv[2]).encode()); time.sleep(3); s.close()
PY
		python3 "$AQUI/ppm2png.py" "$W/tela.ppm" "$W/tela.png" && echo "print da tela: $W/tela.png"
		PRINT=1
	fi
	if [ "${PRINT2:-0}" = 0 ] && grep -a -q "NULA-PRINT-FIM\|NULA-PRINT-FALHOU" "$W/fase2.log" 2>/dev/null; then
		grep -a "NULA-PRINT" "$W/fase2.log" | tr -d '\r'
		PRINT2=1
	fi
	sleep 5
done
grep -a "NULA-TESTE" "$W/fase2.log" | tr -d '\r' >"$W/resultado.txt" || true
grep -a "NULA-DIAG" "$W/fase2.log" | tr -d '\r' || true
cat "$W/resultado.txt"
grep -q "NULA-TESTE fim" "$W/resultado.txt" || { echo "FASE 2 NÃO TERMINOU"; tail -200 "$W/fase2.log"; exit 1; }
if grep -q "NULA-TESTE falha" "$W/resultado.txt"; then echo "ALGUNS TESTES FALHARAM"; exit 2; fi
echo "TUDO OK"
