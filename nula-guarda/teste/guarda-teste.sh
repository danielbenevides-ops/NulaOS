#!/bin/bash
# Teste ponta a ponta do nula-guarda numa raiz btrfs de verdade (arquivo + loop), como root.
# Usa o `volta` de verdade e os ganchos 10-volta e 20-guarda do jeito que o
# xbps-install em Rust roda (mesma ordem, mesmas variáveis). Os "boots" são o
# `nula-guarda servico` com as medições injetadas (NULA_GUARDA_MEDICAO), e
# "reiniciar" é desmontar e montar subvol=@ de novo.
#
# uso: sudo ./guarda-teste.sh <pasta com volta e nula-guarda>
set -u
BIN=${1:?uso: $0 <pasta com volta e nula-guarda>}
AQUI=$(cd "$(dirname "$0")" && pwd)
export PATH="$BIN:$PATH"
W=$(mktemp -d /tmp/guarda-teste.XXXXXX)
IMG=$W/disco.img; R=$W/raiz; LOG=$W/log
OK=0; FALHA=0; BOOT=0
passo() { if eval "$2"; then echo "PASS  $1"; OK=$((OK+1)); else echo "FALHA $1"; FALHA=$((FALHA+1)); tail -20 "$LOG"; fi; }
G() { nula-guarda --raiz "$R" "$@"; }

truncate -s 1G "$IMG" && mkfs.btrfs -q -f "$IMG"
DEV=$(losetup -f --show "$IMG")
mkdir -p "$W/topo" "$R"
mount "$DEV" "$W/topo" && btrfs -q subvolume create "$W/topo/@" && umount "$W/topo"
montar() { mount -o subvol=@ "$DEV" "$R"; }
# o umount às vezes dá "busy" por um instante logo depois do `volta voltar`
# (o kernel ainda soltando o subvolume renomeado): tenta de novo antes de desistir
reiniciar() {
	local i; for i in 1 2 3 4 5; do umount "$R" 2>/dev/null && break; command sleep 1; done
	mountpoint -q "$R" && { echo "umount: $R continua ocupado"; fuser -vm "$R" 2>&1 | head; return 1; }
	montar; sleep 1   # o volta nomeia a raiz guardada pelo segundo
}
sleep() { command sleep "$@"; }
montar

# um "sistema": pkgdb do xbps (o volta lê as versões dele), conf, ganchos
pkgdb() {  # pkgdb nome-versão...
	{ echo '<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict>'
	  for p in "$@"; do echo "<key>${p%-*}</key><dict><key>pkgver</key><string>$p</string></dict>"; done
	  echo '</dict></plist>'; } >"$R/var/db/xbps/pkgdb-0.38.plist"
}
mkdir -p "$R/var/db/xbps" "$R/etc" "$R/usr/libexec/xbps-ganchos/antes" "$R/var/tmp"
pkgdb mesa-24.0_1 linux6.6-6.6.30_1 base-system-0.114_1
cp "$AQUI/../files/nula-guarda.conf" "$R/etc/nula-guarda.conf"
install -m755 "$AQUI/../../nula-volta/files/10-volta" "$AQUI/../files/20-guarda" "$R/usr/libexec/xbps-ganchos/antes/"

# o que o xbps-install faz: roda os ganchos em ordem e depois mexe nos arquivos
atualizar() {  # atualizar "pacotes" "pkgdb depois..."
	local pk=$1; shift
	for g in $(ls "$R/usr/libexec/xbps-ganchos/antes/" | sort); do
		XBPS_GANCHO_RAIZ="$R" XBPS_GANCHO_PACOTES="$pk" "$R/usr/libexec/xbps-ganchos/antes/$g"
	done
	pkgdb "$@"
	echo "$pk" >"$R/usr/atualizacao-$(date +%s%N)"
}
# um boot: o serviço com a medição injetada (boot ms, RAM MB)
boot() {  # boot boot_ms ram_mb [extra]
	BOOT=$((BOOT+1))
	NULA_GUARDA_RUN="$W/run$BOOT" NULA_GUARDA_MEDICAO="boot_ms=$1 ram_kb=$(($2*1024)) cpu_us=150000 arq_us=60000 proc_us=200000 ${3:-}" \
		G servico >>"$LOG" 2>&1
}
NIVEL=600   # RAM parada "normal" do momento (muda quando o usuário aceita algo)
normal() { boot $((8000 + RANDOM % 200)) $((NIVEL + RANDOM % 8)); }   # ruído de ±100 ms e ±4 MB
pendente() { [ -e "$R/var/lib/nula-guarda/pendente" ]; }
pontos_antes() { mount -o subvolid=5 "$DEV" "$W/topo"; ls -d "$W/topo"/@.antes-* 2>/dev/null | wc -l; umount "$W/topo"; }

echo ":: histórico curto: atualizar logo depois de instalar não é julgado"
normal; normal
atualizar "mesa-24.0.1_1" mesa-24.0.1_1 linux6.6-6.6.30_1 base-system-0.114_1 2>>"$LOG"
passo "o gancho anotou o ponto 1 no pendente" 'grep -q "^ponto=1$" $R/var/lib/nula-guarda/pendente'
boot 8000 900
passo "com 2 medições, nem +300 MB faz voltar (não julga)" '! pendente && [ $(pontos_antes) = 0 ] && grep -q "não julguei" $R/var/lib/nula-guarda/eventos'
normal; normal; normal

echo ":: atualização que sobe a RAM parada em 80 MB"
atualizar "mesa-24.1_1 linux6.6-6.6.31_1" mesa-24.1_1 linux6.6-6.6.31_1 base-system-0.114_1 2>"$LOG"
passo "gancho avisa que vai medir e voltar pro ponto 2" 'grep -q "volto pro ponto 2" $LOG && grep -q "^ponto=2$" $R/var/lib/nula-guarda/pendente'
boot 8050 683
passo "o serviço chamou o volta voltar 2" 'grep -q "Voltei pro ponto 2" $LOG && [ $(pontos_antes) = 1 ]'
passo "a mensagem diz o que piorou e o que mudou" 'grep -q "Depois de atualizar mesa e linux6.6, a RAM parada subiu" $LOG && grep -q "mesa (24.0.1_1 → 24.1_1)" $R/var/lib/nula-guarda/aviso'
cp "$R/var/lib/nula-guarda/aviso" "$W/aviso-voltou.txt"
reiniciar
passo "depois de reiniciar, @ é o ponto 2 (pkgdb com mesa 24.0.1)" 'grep -q "mesa-24.0.1_1" $R/var/db/xbps/pkgdb-0.38.plist && ! grep -q "mesa-24.1_1" $R/var/db/xbps/pkgdb-0.38.plist'
passo "o histórico, o aviso e os recusados vieram junto pra raiz nova" 'grep -q "tipo=ruim" $R/var/lib/nula-guarda/historico && [ -s $R/var/lib/nula-guarda/aviso ] && grep -q "^mesa-24.1_1" $R/var/lib/nula-guarda/recusados'
passo "e não há pendente na raiz nova (nada de voltar em laço)" '! pendente'
normal
passo "o boot seguinte só mede (boa)" '[ $(grep -c "tipo=boa" $R/var/lib/nula-guarda/historico) = 7 ] && [ $(pontos_antes) = 1 ]'
atualizar "mesa-24.1_1" mesa-24.1_1 linux6.6-6.6.30_1 base-system-0.114_1 2>"$LOG"
passo "instalar de novo o que foi recusado avisa" 'grep -q "mesa-24.1_1 já foi recusado" $LOG'
G manter >"$LOG" 2>&1   # tem pendente ainda sem medição: aceita a próxima como base
passo "manter com pendente sem medição: a próxima medição vira base" 'grep -q "^aceitar=1" $R/var/lib/nula-guarda/pendente'
boot 8000 690
passo "e virou mesmo (sem voltar, com marca de base)" '! pendente && [ $(pontos_antes) = 1 ] && tail -1 $R/var/lib/nula-guarda/historico | grep -q "base=1"'
NIVEL=690; normal; normal

echo ":: ruído: piora pequena só no 1º boot não faz voltar"
atualizar "xorg-server-21.1.14_1" mesa-24.1_1 linux6.6-6.6.30_1 base-system-0.114_1 xorg-server-21.1.14_1 2>/dev/null
boot 8000 735        # +45 MB: passa dos 35 MB (5%), mas não de 2×
passo "1º boot: piorou pouco, fica pendente pra confirmar" 'pendente && grep -q "^remedidas=1" $R/var/lib/nula-guarda/pendente && grep -q "tipo=pos" $R/var/lib/nula-guarda/historico'
boot 8000 692        # normal de novo
passo "2º boot normal: aceita, sem voltar" '! pendente && [ $(pontos_antes) = 1 ] && grep -q "nada piorou" $R/var/lib/nula-guarda/eventos'

echo ":: piora pequena que se repete volta; e o boot mais lento também conta"
atualizar "linux6.6-6.6.40_1" mesa-24.1_1 linux6.6-6.6.40_1 base-system-0.114_1 xorg-server-21.1.14_1 2>/dev/null
boot 9100 690        # +1,1 s (limite 0,8 s)
passo "1º boot: +1,1 s de boot, confirma no próximo" 'pendente && grep -q "^remedidas=1" $R/var/lib/nula-guarda/pendente'
boot 9200 691
passo "2º boot: confirmou, voltou" 'grep -q "o boot ficou mais lento em 1,[01]" $LOG && [ $(pontos_antes) = 2 ]'
reiniciar
passo "voltou pro kernel 6.6.30" 'grep -q "linux6.6-6.6.30_1" $R/var/db/xbps/pkgdb-0.38.plist'
normal; normal

echo ":: manter mesmo assim, antes de reiniciar: desfaz a volta"
atualizar "jogo-servico-1.0_1" mesa-24.1_1 linux6.6-6.6.30_1 base-system-0.114_1 xorg-server-21.1.14_1 jogo-servico-1.0_1 2>/dev/null
boot 8000 800
passo "voltou (RAM +110 MB)" '[ $(pontos_antes) = 3 ] && grep -q "jogo-servico" $R/var/lib/nula-guarda/recusados'
G manter >"$LOG" 2>&1
passo "manter desfez a troca de raiz" 'grep -q "desfiz a volta" $LOG'
reiniciar
passo "depois de reiniciar continua com a atualização" 'grep -q "jogo-servico-1.0_1" $R/var/db/xbps/pkgdb-0.38.plist && ! pendente'
passo "a medição dela virou a base e saiu dos recusados" 'grep "tipo=boa" $R/var/lib/nula-guarda/historico | tail -1 | grep -q "ram_kb=819200.*base=1" && ! grep -q jogo-servico $R/var/lib/nula-guarda/recusados'
boot 8000 805
passo "e o boot seguinte com 805 MB é normal" '[ $(pontos_antes) = 3 ]'
NIVEL=805

echo ":: boot falhando: 2 boots sem terminar depois do update"
atualizar "eudev-3.2.14_2" mesa-24.1_1 linux6.6-6.6.30_1 base-system-0.114_1 xorg-server-21.1.14_1 jogo-servico-1.0_1 eudev-3.2.14_2 2>/dev/null
NULA_GUARDA_RUN="$W/runf1" NULA_GUARDA_MEDICAO=falha G servico >>"$LOG" 2>&1
NULA_GUARDA_RUN="$W/runf2" NULA_GUARDA_MEDICAO=falha G servico >>"$LOG" 2>&1
passo "contou 2 tentativas" 'grep -q "^tentativas=2" $R/var/lib/nula-guarda/pendente'
NULA_GUARDA_RUN="$W/runf3" NULA_GUARDA_MEDICAO=falha G servico >"$LOG" 2>&1
passo "no 3º boot volta sem medir" 'grep -q "não terminou de subir em 2 boots" $LOG && [ $(pontos_antes) = 4 ]'
reiniciar
passo "e está sem o eudev novo" '! grep -q "eudev-3.2.14_2" $R/var/db/xbps/pkgdb-0.38.plist'

echo ":: manter depois de reiniciar: a próxima instalação é aceita"
G manter >"$LOG" 2>&1
passo "manter sem pendente deixa marcado pra aceitar" '[ -e $R/var/lib/nula-guarda/aceitar ] && grep -q "eudev" $R/var/lib/nula-guarda/aceitar'
atualizar "eudev-3.2.14_2" mesa-24.1_1 linux6.6-6.6.30_1 base-system-0.114_1 xorg-server-21.1.14_1 jogo-servico-1.0_1 eudev-3.2.14_2 2>/dev/null
boot 8000 900
passo "a atualização entrou e virou base" '! pendente && [ $(pontos_antes) = 4 ] && tail -1 $R/var/lib/nula-guarda/historico | grep -q base=1'

echo ":: serviço que parou de subir depois do update"
NIVEL=900; normal; normal
atualizar "sddm-0.21_1" mesa-24.1_1 linux6.6-6.6.30_1 base-system-0.114_1 xorg-server-21.1.14_1 jogo-servico-1.0_1 eudev-3.2.14_2 sddm-0.21_1 2>/dev/null
boot 8000 900 "faltou=sddm"; boot 8000 900 "faltou=sddm"
passo "não ficou de pé em 2 boots: volta" 'grep -q "não ficou de pé: sddm" $R/var/lib/nula-guarda/eventos && [ $(pontos_antes) = 5 ]'
reiniciar

echo ":: raiz que não é btrfs: só avisa"
F=$W/semb; mkdir -p "$F/var/lib" "$F/etc"; cp "$R/etc/nula-guarda.conf" "$F/etc/"
XBPS_GANCHO_RAIZ=$F XBPS_GANCHO_PACOTES="x-1_1" nula-guarda gancho >"$LOG" 2>&1
passo "gancho em raiz sem btrfs anota sem ponto" 'grep -q "não vou conseguir voltar" $LOG && grep -q "^sem_ponto=" $F/var/lib/nula-guarda/pendente'

echo ":: estado e histórico"
G estado >"$W/estado.txt" 2>&1; G historico >"$W/historico.txt" 2>&1
passo "estado mostra a base e o aviso" 'grep -q "base (mediana de" $W/estado.txt'
passo "histórico lista as medições e o que aconteceu" 'grep -q "voltei pro ponto" $W/historico.txt'
echo; echo "---- aviso que o usuário viu quando subiu a RAM ----"; cat "$W/aviso-voltou.txt"
echo "---- nula-guarda historico (fim) ----"; tail -12 "$W/historico.txt"

echo
echo "TOTAL: $OK passaram, $FALHA falharam"
umount "$R"; losetup -d "$DEV"; rm -rf "$W"
[ $FALHA = 0 ]
