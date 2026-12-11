#!/bin/bash
# Teste da volta numa raiz btrfs de verdade (arquivo de imagem + loop), como root.
# Monta um "sistema" copiando o /usr da máquina, instala pacotes com o
# xbps-install em Rust (com o gancho do NulaOS), quebra o sistema e volta.
#
# uso: sudo ./volta-teste.sh <pasta com xbps-* e volta> <repo .xbps com ola-nula>
set -u
BIN=${1:?uso: $0 <pasta com xbps-* e volta> <repo com ola-nula>}
REPO=${2:?falta o repo}
AQUI=$(cd "$(dirname "$0")" && pwd)
export PATH="$BIN:$PATH"
W=$(mktemp -d /tmp/volta-teste.XXXXXX)
IMG=$W/disco.img; R=$W/raiz
OK=0; FALHA=0
passo() { if eval "$2"; then echo "PASS  $1"; OK=$((OK+1)); else echo "FALHA $1"; FALHA=$((FALHA+1)); tail -15 "$W/log"; fi; }
ms() { python3 -c 'import sys,time,subprocess,resource
t=time.perf_counter(); r=subprocess.run(sys.argv[1:],capture_output=True,text=True)
dt=(time.perf_counter()-t)*1000; ru=resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
sys.stderr.write(r.stdout+r.stderr); print(f"{dt:.1f} ms, pico de RAM {ru} KiB")' "$@"; }

truncate -s 16G "$IMG" && mkfs.btrfs -q -f "$IMG"
DEV=$(losetup -f --show "$IMG")
mkdir -p "$W/topo" "$R"
mount "$DEV" "$W/topo" && btrfs -q subvolume create "$W/topo/@" && umount "$W/topo"
mount -o subvol=@,compress=zstd:1 "$DEV" "$R"
echo ":: copiando /usr e /etc pra imitar um sistema instalado"
cp -a /usr /etc "$R"/ 2>/dev/null; mkdir -p "$R/var/db/xbps" "$R/tmp" "$R/run"
install -Dm755 "$AQUI/../files/10-volta" "$R/usr/libexec/xbps-ganchos/antes/10-volta"
sync
echo ":: raiz de teste: $(du -sh --apparent-size "$R" | cut -f1) em $(find "$R" -xdev | wc -l) arquivos"

echo ":: ponto manual"
ms volta --raiz "$R" criar "sistema recém instalado" 2>"$W/log" | sed 's/^/   tempo: /'
passo "criar ponto manual" 'grep -q "ponto 1 criado" $W/log'

echo ":: instalando com o xbps-install em Rust (o gancho dispara a volta)"
XBPS_GANCHOS=1 xbps-install -r "$R" -R "$REPO" -y ola-nula >"$W/log" 2>&1
passo "xbps-install instalou ola-nula" '[ -x $R/usr/bin/ola-nula ]'
volta --raiz "$R" listar >"$W/log" 2>&1
passo "o gancho criou o ponto automático 2 antes de instalar" 'grep -qE "^ +2 .*auto .*xbps: .*ola-nula" $W/log'
mount -o subvolid=5 "$DEV" "$W/topo"; [ ! -e "$W/topo/@volta/2/raiz/usr/bin/ola-nula" ]; rc=$?; umount "$W/topo"
passo "o ponto 2 não tem o ola-nula (foi tirado antes)" '[ $rc = 0 ]'
NULA_VOLTA=0 XBPS_GANCHOS=1 xbps-remove -r "$R" -y ola-nula >/dev/null 2>&1
volta --raiz "$R" listar >"$W/log" 2>&1
passo "NULA_VOLTA=0 desliga (sem ponto novo)" '! grep -qE "^ +3 " $W/log'

echo ":: estragando o sistema: apaga /usr/bin e reescreve ~500 MB de bibliotecas"
XBPS_GANCHOS=1 xbps-install -r "$R" -R "$REPO" -y ola-nula >/dev/null 2>&1   # ponto 3
rm -rf "$R/usr/bin"
n=0; tam=0; for f in $(find "$R/usr/lib" -xdev -type f -size +1M | head -400); do tam=$((tam+$(stat -c %s "$f"))); cat "$f" >"$f.novo" && mv "$f.novo" "$f"; n=$((n+1)); done
sync
echo "   mudei $n arquivos ($((tam/1048576)) MiB sem compressão) e apaguei o /usr/bin"
mount -o subvolid=5 "$DEV" "$W/topo"
echo "   espaço de cada ponto (Exclusive = o que só ele segura no disco):"
btrfs filesystem du -s "$W/topo/@volta/"*/raiz "$W/topo/@" | sed 's/^/     /'
umount "$W/topo"
volta --raiz "$R" mudou 2 >"$W/log" 2>&1
passo "mudou 2 lista ola-nula como novo" 'grep -q "^+ ola-nula 1" $W/log'

echo ":: voltando pro ponto 2"
ms volta --raiz "$R" voltar 2 --sim 2>"$W/log" | sed 's/^/   tempo: /'
passo "voltar avisa pra reiniciar" 'grep -q "reinicie" $W/log'
umount "$R"; mount -o subvol=@,compress=zstd:1 "$DEV" "$R"   # "reiniciar"
passo "depois de reiniciar o /usr/bin voltou" '[ -x $R/usr/bin/sh ] && [ $(ls $R/usr/bin | wc -l) -gt 100 ]'
passo "e o ola-nula sumiu (estado do ponto 2)" '[ ! -e $R/usr/bin/ola-nula ]'
passo "a raiz nova é gravável" 'touch $R/tmp/escrevi'
volta --raiz "$R" listar >"$W/log" 2>&1
passo "a raiz estragada ficou guardada" 'grep -q "@.antes-" $W/log'
volta --raiz "$R" limpar >"$W/log" 2>&1
passo "limpar apaga a raiz antiga" 'grep -q "raiz antiga @.antes-.* apagada" $W/log'

echo ":: limite de automáticos (manter=3)"
echo manter=3 >"$W/volta.conf"
for i in 1 2 3 4 5; do VOLTA_CONF="$W/volta.conf" volta --raiz "$R" auto "teste $i" 2>/dev/null; done
volta --raiz "$R" listar >"$W/log" 2>&1
passo "ficam só 3 automáticos, os manuais ficam todos" '[ $(grep -c " auto " $W/log) = 3 ] && grep -q "manual" $W/log'
volta --raiz /tmp auto "não é btrfs" >"$W/log" 2>&1; rc=$?
passo "volta auto em raiz que não é btrfs sai quieto (não trava instalação)" '[ $rc = 0 ] && [ ! -s $W/log ]'

echo
echo "TOTAL: $OK passaram, $FALHA falharam"
umount "$R"; losetup -d "$DEV"; rm -rf "$W"
[ $FALHA = 0 ]
