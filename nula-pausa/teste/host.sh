#!/bin/bash
# Teste na máquina de verdade (root), caminho reserva: SIGSTOP + process_madvise + zram.
# Não mexe em cgroup nenhum (metodo = sinal). Liga o zram em /dev/zram0 e desliga no fim.
# Uso: bash teste/host.sh [MB do jogo falso, padrão 3072]
set -u
D0=$(cd "$(dirname "$0")" && pwd)
TD=${CARGO_TARGET_DIR:-$D0/../target}
B=${B:-$TD/x86_64-unknown-linux-musl/release/nula-pausa}
J=${J:-$TD/x86_64-unknown-linux-musl/release/examples/jogo_falso}
MB=${1:-3072}
T=$(mktemp -d /tmp/pausa.XXXX); chmod 755 $T
export NULA_PAUSA_RUN=$T/run NULA_PAUSA_CONF=$T/conf NULA_GAMER_JOGOS=$T/jogos NULA_PAUSA_SEM_AVISO=1
OK=0; F=0
confere() { if [ "$2" = "$3" ]; then echo "  ok  $1 = $2"; OK=$((OK+1)); else echo "  FALHA $1: esperado '$3', veio '$2'"; F=$((F+1)); fi; }
contem() { if grep -q -- "$2" <<<"$3"; then echo "  ok  $1"; OK=$((OK+1)); else echo "  FALHA $1: '$2' não achado em: $3"; F=$((F+1)); fi; }
ma() { awk '/MemAvailable/{print $2*1024}' /proc/meminfo; }
gb() { awk -v b=$1 'BEGIN{printf "%.2f GB", b/1e9}'; }
agora_ms() { date +%s%3N; }
estado() { awk '{print $3}' /proc/$1/stat; }
conf() { printf 'metodo = sinal\npre_carga = %s\npre_carga_quando = %s\nthreads = %s\nswap_minimo_mb = 256\noffline = jogo_falso\n' "$1" "${2:-antes}" "${3:-4}" > $T/conf; }
rodando() { [ "$(estado $1)" = T ] && echo parado || echo rodando; }
espera_log() { for i in $(seq 100); do grep -q -- "$1" $T/daemon.log && return; sleep 0.1; done; }
zmem() { awk '{print $3}' /sys/block/zram0/mm_stat; }
sobe() { $B daemon 2>>$T/daemon.log & DM=$!; for i in $(seq 50); do [ -S $T/run/ctl ] && break; sleep 0.1; done; }
desce() { kill $DM 2>/dev/null; wait $DM 2>/dev/null; }
conf ler

echo "== sem swap: não pausa"
swapon --show | grep -q . && { echo "já tem swap ligado; desligue antes"; exit 1; }
sleep 600 & S=$!
sobe
R=$($B pausar $S 2>&1); contem "recusa sem swap" "sem swap nem zram" "$R"
confere "sleep continua rodando" "$(rodando $S)" rodando

echo "== liga zram (8G)"
echo 1 > /sys/block/zram0/reset 2>/dev/null
ALG=lz4; grep -q lz4 /sys/block/zram0/comp_algorithm || ALG=lzo-rle
echo $ALG > /sys/block/zram0/comp_algorithm
echo 8G > /sys/block/zram0/disksize
mkswap /dev/zram0 >/dev/null && swapon -p 100 /dev/zram0
confere "zram ligado" "$(swapon --show=NAME --noheadings)" /dev/zram0
echo "  compressão: $ALG"

echo "== permissões (SO_PEERCRED)"
R=$(setpriv --reuid=65534 --regid=65534 --clear-groups $B pausar $S 2>&1); contem "nobody não pausa processo do root" "não é seu" "$R"
setpriv --reuid=65534 --regid=65534 --clear-groups sleep 600 & SN=$!
sleep 0.2
R=$(setpriv --reuid=65534 --regid=65534 --clear-groups $B pausar $SN 2>&1); contem "nobody pausa o próprio" "pausei sleep" "$R"
confere "sleep do nobody parado" "$(estado $SN)" T
R=$(setpriv --reuid=65534 --regid=65534 --clear-groups $B voltar 2>&1); contem "nobody volta o próprio" "voltou sleep" "$R"
confere "sleep do nobody rodando" "$(rodando $SN)" rodando
kill $SN $S
cp /bin/sleep $T/cs2; $T/cs2 600 & ON=$!; sleep 0.2
R=$($B pausar $ON 2>&1); contem "jogo online recusado" "lista de jogos online" "$R"
R=$($B pausar --mesmo-assim $ON 2>&1); contem "online com --mesmo-assim" "pausei cs2" "$R"
$B voltar $ON >/dev/null; kill $ON
R=$($B pausar 1 2>&1); contem "não pausa o PID 1" "não pauso o PID 1" "$R"

echo "== jogo falso de $MB MB"
$J $MB > $T/jogo.log & G=$!
for i in $(seq 120); do grep -q pronto $T/jogo.log && break; sleep 0.5; done
head -1 $T/jogo.log
echo "$G jogo_falso" > $T/jogos
sleep 3
RES=$T/resultados.txt; : > $RES
rodada() { # pre_carga quando threads
    desce; conf $1 $2 $3; sobe
    sleep 2
    local a0=$(ma) r0=$(awk '/VmRSS/{print $2*1024}' /proc/$G/status) z0
    local t0=$(agora_ms)
    R=$($B alternar 2>&1)          # sem argumento: pega o jogo da lista do nula-gamer
    local t1=$(agora_ms)
    contem "pausou o jogo da lista ($1 $2, $3 threads)" "pausei jogo_falso" "$R"
    echo "$R" | sed 's/^/    /'
    confere "jogo parado" "$(estado $G)" T
    sleep 2
    local a1=$(ma) r1=$(awk '/VmRSS/{print $2*1024}' /proc/$G/status)
    read -r z_orig z_compr z_mem _ < /sys/block/zram0/mm_stat
    local n0=$(grep -c '^q' $T/jogo.log)
    sleep 1
    confere "nenhum quadro parado" "$(grep -c '^q' $T/jogo.log)" "$n0"
    local V=$(agora_ms)
    R=$($B alternar 2>&1); local t2=$(agora_ms)
    contem "voltou" "voltou jogo_falso" "$R"; echo "$R" | sed 's/^/    /'
    sleep 6
    local a2=$(ma) zd=$(zmem)
    read -r antes depois q1 rit pior < <(awk -v V=$V -f $D0/analisar.awk $T/jogo.log)
    confere "continua do quadro seguinte" "$depois" "$((antes+1))"
    printf '%-8s %-5s %s thr | MemAvailable %s -> %s (+%s) -> %s | RSS %s -> %s | zram %s em %s (RAM %s; depois de voltar %s) | pausar %s ms | voltar (cmd) %s ms | 1o quadro %s ms | ritmo %s ms | pior quadro %s ms\n' \
        $1 $2 $3 "$(gb $a0)" "$(gb $a1)" "$(gb $((a1-a0)))" "$(gb $a2)" "$(gb $r0)" "$(gb $r1)" "$(gb $z_orig)" "$(gb $z_compr)" "$(gb $z_mem)" "$(gb $zd)" \
        $((t1-t0)) $((t2-V)) "$q1" "$rit" "$pior" | tee -a $RES
}
rodada ler antes 4
rodada ler junto 4
rodada willneed antes 4
rodada nao antes 4
rodada ler antes 1

echo "== daemon cai com o jogo pausado"
$B pausar $G >/dev/null 2>&1
confere "parado" "$(estado $G)" T
kill -9 $DM; wait $DM 2>/dev/null
sleep 1; confere "continua parado sem o daemon" "$(estado $G)" T
R=$($B voltar --tudo 2>&1)   # é o que o finish do serviço roda (root, sem daemon)
contem "voltar --tudo sem daemon" "voltou jogo_falso" "$R"
confere "rodando de novo" "$(rodando $G)" rodando
$B pausar $G >/dev/null 2>&1   # sem daemon: root faz direto
kill -9 $DM 2>/dev/null; rm -f $T/run/ctl; sobe; espera_log "na partida"
confere "daemon novo solta na partida" "$(rodando $G)" rodando
contem "log da partida" "na partida: voltou" "$(cat $T/daemon.log)"
echo "  RAM do daemon parado: $(grep -E 'VmRSS' /proc/$DM/status | tr -s ' \t' ' '), binário $(stat -c %s $B) bytes"
$B pausar $G >/dev/null 2>&1
desce   # TERM: solta tudo antes de sair
confere "TERM solta o jogo" "$(rodando $G)" rodando

echo "== fim"
kill -USR1 $G; wait $G
contem "dados do jogo intactos depois de 8 pausas" "dados intactos" "$(tail -1 $T/jogo.log)"
confere "daemon sem pânico" "$(grep -c panicked $T/daemon.log)" 0
swapoff /dev/zram0; echo 1 > /sys/block/zram0/reset
confere "zram desligado" "$(swapon --show --noheadings | wc -l)" 0
echo "== resultado: $OK ok, $F falha(s)"
echo "== medições:"; cat $RES
echo "log em $T"
