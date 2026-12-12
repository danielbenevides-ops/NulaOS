#!/bin/bash
# Boot de verdade no QEMU (TCG, sem KVM): o nula-guarda volta sozinho uma
# atualização que subiu a RAM parada.
#
# Máquina: -m 1024 -smp 2, kernel 6.8 + initramfs (busybox + btrfs), raiz btrfs
# num disco virtual com subvolume @, Nulit como init, volta e nula-guarda
# estáticos (musl). Roteiro:
#   boots 1-4  medições normais (base)
#   boot 5     no fim, o "xbps-install" roda os ganchos 10-volta e 20-guarda de
#              verdade e instala o pacote "pesado" (um serviço que prende 80 MB)
#   boot 6     o pesado sobe; o nula-guarda mede, vê +80 MB, chama
#              `volta voltar` e reinicia sozinho (reiniciar_sozinho=sim)
#   boot 7     sobe no ponto de antes: sem o pesado, RAM normal, com o aviso
# Entre um boot e outro o script monta o disco e confere.
#
# uso: ./qemu-teste.sh <nula-guarda musl> <volta musl> <nulit musl> [kernel]
set -u
GUARDA=${1:?uso: $0 <nula-guarda> <volta> <nulit> [kernel]}
VOLTA=${2:?}; NULIT=${3:?}
KERNEL=${4:-/boot/vmlinuz-6.8.0-155-generic}
KVER=$(basename "$KERNEL" | sed 's/^vmlinuz-//')
MODS=/lib/modules/$KVER
AQUI=$(cd "$(dirname "$0")" && pwd)
W=$(mktemp -d /tmp/guarda-qemu.XXXXXX)
OK=0; FALHA=0
passo() { if eval "$2"; then echo "PASS  $1"; OK=$((OK+1)); else echo "FALHA $1"; FALHA=$((FALHA+1)); fi; }

echo ":: initramfs (busybox + módulos do btrfs)"
I=$W/initrd; mkdir -p "$I/bin" "$I/mod"
cp /usr/bin/busybox "$I/bin/"
for a in sh mount umount insmod switch_root mkdir sleep cat; do ln -s busybox "$I/bin/$a"; done
for m in kernel/lib/libcrc32c kernel/lib/raid6/raid6_pq kernel/crypto/xor kernel/fs/btrfs/btrfs; do
	zstd -q -d "$MODS/$m.ko.zst" -o "$I/mod/$(basename $m).ko"
done
cat >"$I/init" <<'EOF'
#!/bin/sh
mkdir -p /proc /sys /dev /novaraiz
mount -t proc proc /proc; mount -t devtmpfs dev /dev
for m in libcrc32c raid6_pq xor btrfs; do insmod /mod/$m.ko 2>/dev/null; done
mount -t btrfs -o subvol=@ /dev/vda /novaraiz || { echo "initramfs: não montou a raiz"; sh; }
umount /dev; umount /proc
exec switch_root /novaraiz /usr/bin/nulit
EOF
chmod +x "$I/init"
(cd "$I" && find . | cpio -o -H newc --quiet | gzip -1) >"$W/initrd.gz"

echo ":: disco: btrfs com @, busybox, Nulit, volta, nula-guarda"
IMG=$W/disco.img
truncate -s 1G "$IMG"; mkfs.btrfs -q -f "$IMG"
DEV=$(losetup -f --show "$IMG"); M=$W/m; mkdir -p "$M"
mount "$DEV" "$M"; btrfs -q subvolume create "$M/@"; R=$M/@
mkdir -p "$R"/{bin,sbin,usr/bin,proc,sys,dev,run,tmp,root,var/lib,var/log,var/tmp,var/db/xbps,etc/nulit/servicos,usr/libexec/xbps-ganchos/antes,usr/libexec/teste}
cp /usr/bin/busybox "$R/bin/"
for a in $(busybox --list); do case $a in reboot|poweroff|halt|init|busybox) ;; *) ln -s busybox "$R/bin/$a";; esac; done
install -m755 "$GUARDA" "$R/usr/bin/nula-guarda"; install -m755 "$VOLTA" "$R/usr/bin/volta"; install -m755 "$NULIT" "$R/usr/bin/nulit"
for a in reboot poweroff halt; do ln -s nulit "$R/usr/bin/$a"; done
echo nula-teste >"$R/etc/hostname"
echo "root:x:0:0:root:/root:/bin/sh" >"$R/etc/passwd"
install -m755 "$AQUI/../../nula-volta/files/10-volta" "$AQUI/../files/20-guarda" "$R/usr/libexec/xbps-ganchos/antes/"
cp "$AQUI/../files/nulit/nula-guarda" "$R/etc/nulit/servicos/"
# conf de teste: TCG é ~10x mais lento, e cada boot aqui é caro; o resto é o padrão
sed -e 's/^espera_s=.*/espera_s=10/' -e 's/^repeticoes=.*/repeticoes=3/' -e 's/^reiniciar_sozinho=.*/reiniciar_sozinho=sim/' \
    -e 's/^ocupado_cpu_pct=.*/ocupado_cpu_pct=80/' -e 's/^ocupado_espera_max_s=.*/ocupado_espera_max_s=60/' \
    "$AQUI/../files/nula-guarda.conf" >"$R/etc/nula-guarda.conf"
cat >"$R/var/db/xbps/pkgdb-0.38.plist" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict>
<key>base-system</key><dict><key>pkgver</key><string>base-system-0.114_1</string></dict>
<key>busybox</key><dict><key>pkgver</key><string>busybox-1.36.1_1</string></dict>
</dict></plist>
EOF
# serviços "do sistema" (pra ter o que esperar no boot)
printf 'exec = sleep 2147483647\n' >"$R/etc/nulit/servicos/relogio"
printf 'exec = sh -c "sleep 1; exec sleep 2147483647"\n' >"$R/etc/nulit/servicos/rede"
# controle do teste: espera o nula-guarda terminar, faz a "atualização" se pedida e desliga
cat >"$R/usr/libexec/teste/controle.sh" <<'EOF'
while [ ! -e /run/nula-guarda/feito ]; do sleep 1; done
if [ -e /etc/teste-atualizar ]; then
	rm -f /etc/teste-atualizar
	sh /usr/libexec/teste/atualizar.sh >/var/log/teste-atualizar.log 2>&1
fi
sync; sleep 2; poweroff
EOF
printf 'exec = sh /usr/libexec/teste/controle.sh\n' >"$R/etc/nulit/servicos/teste-controle"
# o que o xbps-install faz numa atualização: ganchos "antes", depois arquivos e pkgdb
cat >"$R/usr/libexec/teste/atualizar.sh" <<'EOF'
for g in $(ls /usr/libexec/xbps-ganchos/antes | sort); do
	XBPS_GANCHO_RAIZ=/ XBPS_GANCHO_PACOTES="pesado-1.0_1" /usr/libexec/xbps-ganchos/antes/$g
done
cp /usr/libexec/teste/pesado /etc/nulit/servicos/pesado
sed -i 's#</dict></plist>#<key>pesado</key><dict><key>pkgver</key><string>pesado-1.0_1</string></dict>\n</dict></plist>#' /var/db/xbps/pkgdb-0.38.plist
sync
EOF
cat >"$R/usr/libexec/teste/pesado" <<'EOF'
# pacote "pesado": prende 80 MB de RAM num tmpfs (shmem não conta como disponível)
exec = sh -c "dd if=/dev/zero of=/run/pesado bs=1M count=80 2>/dev/null; exec sleep 2147483647"
EOF
umount "$M"

boot() {  # boot N
	timeout 900 qemu-system-x86_64 -accel tcg,thread=multi -m 1024 -smp 2 -nographic -no-reboot \
		-kernel "$KERNEL" -initrd "$W/initrd.gz" -append "console=ttyS0 quiet loglevel=3 panic=-1" \
		-drive "file=$IMG,if=virtio,format=raw" -nic none -serial "file:$W/serial$1.log" -monitor none </dev/null >/dev/null 2>&1
	echo "   boot $1: $(($(date +%s) - T0)) s no relógio do host"
}
montar() { mount -o subvolid=5 "$DEV" "$M"; }
H=$M/@/var/lib/nula-guarda

for n in 1 2 3 4; do T0=$(date +%s); boot $n; done
montar
passo "4 boots normais: 4 medições boas" '[ "$(grep -c tipo=boa $H/historico)" = 4 ]'
echo "   histórico:"; grep tipo= "$H/historico" | sed 's/^/     /'
touch "$M/@/etc/teste-atualizar"; umount "$M"

T0=$(date +%s); boot 5
montar
passo "a atualização rodou os ganchos: ponto 1 criado e pendente anotado" '[ -d $M/@volta/1/raiz ] && grep -q "^ponto=1$" $H/pendente && grep -q pesado $H/pendente'
passo "o ponto 1 não tem o pesado" '[ ! -e $M/@volta/1/raiz/etc/nulit/servicos/pesado ] && [ -e $M/@/etc/nulit/servicos/pesado ]'
sed 's/^/     /' "$M/@/var/log/teste-atualizar.log"
umount "$M"

T0=$(date +%s); boot 6
montar
ANTES=$(ls -d "$M"/@.antes-* 2>/dev/null | head -1)
passo "boot 6: o nula-guarda voltou (existe @.antes-…, a raiz da atualização)" '[ -n "$ANTES" ]'
passo "a raiz da atualização tem a medição ruim e o motivo" '[ -n "$ANTES" ] && grep -q "tipo=ruim" $ANTES/var/lib/nula-guarda/historico'
echo "   log do nula-guarda no boot 6:"; [ -n "$ANTES" ] && tail -8 "$ANTES/var/log/nula-guarda.log" | sed 's/^/     /'
passo "boot 6 terminou reiniciando (o nula-guarda reiniciou sozinho, não foi o poweroff do teste)" 'grep -q "reboot: Restarting system" $W/serial6.log && ! grep -q "reboot: Power down" $W/serial6.log'
passo "o @ novo é o ponto (sem o pesado) e já tem o aviso" '[ ! -e $M/@/etc/nulit/servicos/pesado ] && [ -s $H/aviso ]'
umount "$M"

T0=$(date +%s); boot 7
montar
passo "boot 7 subiu no ponto e mediu de novo (boa, sem pendente)" '[ "$(grep tipo= $H/historico | tail -1 | grep -c tipo=boa)" = 1 ] && [ ! -e $H/pendente ]'
passo "o boot medido não é 0 (veio do /run/nulit/tempos)" '! grep tipo= $H/historico | grep -q "boot_ms=0 "'
passo "boot 7 sem o pesado: RAM parada de volta perto da base" '[ $(grep tipo= $H/historico | tail -1 | sed "s/.*ram_kb=\([0-9]*\).*/\1/") -lt $((140*1024)) ]'
echo "   aviso:"; sed 's/^/     /' "$H/aviso"
echo "   histórico final:"; grep tipo= "$H/historico" | sed 's/^/     /'
echo "   log do nula-guarda no boot 7:"; tail -3 "$M/@/var/log/nula-guarda.log" | sed 's/^/     /'
cp "$H/historico" "$W/../guarda-qemu-historico.txt" 2>/dev/null
umount "$M"

echo
echo "TOTAL: $OK passaram, $FALHA falharam"
losetup -d "$DEV"
[ "${MANTER:-0}" = 1 ] && echo "arquivos em $W" || rm -rf "$W"
[ $FALHA = 0 ]
