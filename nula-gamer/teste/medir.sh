#!/bin/bash
# RAM, CPU e acordadas do daemon em cada estado (config padrão: amostra de 2 s).
D0=$(cd "$(dirname "$0")" && pwd)
B=${B:-${CARGO_TARGET_DIR:-$D0/../target}/release/nula-gamer}
T=$(mktemp -d /tmp/ngm.XXXX); R=$T/raiz
export NULA_GAMER_RAIZ=$R NULA_GAMER_RUN=$T/run NULA_GAMER_CONFIG=$T/conf NULA_GAMER_PROC=$T/fproc NULA_GAMER_DADOS=$T/dados
mkdir -p $T/run $T/fproc $T/bin; python3 -I $D0/fake.py $R criar
printf 'scx_jogo =\nausente_apos = 5\n' > $T/conf
G=$R/sys/class/drm/card1/device
$B daemon 2>$T/log </dev/null >/dev/null & D=$!
sleep 1
tk=$(getconf CLK_TCK)
cpu() { awk '{print $14+$15}' /proc/$D/stat; }
acord() { awk '/^voluntary_ctxt/{v=$2} /^nonvoluntary/{n=$2} END{print v+n}' /proc/$D/status; }
mem() { grep -E "^(VmRSS|RssAnon|VmLck)" /proc/$D/status | tr -s ' ' | tr '\n' ' '; }
modo() { sed -n 's/^modo=//p' $T/run/estado; }
mede() { # nome segundos
  local c0=$(cpu) a0=$(acord); sleep $2; local c1=$(cpu) a1=$(acord)
  echo "$1 ($2 s, modo=$(modo)): $((c1-c0)) ticks de CPU (1 tick = $((1000/tk)) ms), $(( (a1-a0) )) acordadas = $(awk "BEGIN{printf \"%.2f\", ($a1-$a0)/$2}")/s"
}
echo "memória: $(mem)"
toque() { python3 -I $D0/toque.py $R/dev/input/event0 >/dev/null; }
# eco: alguém mexendo de vez em quando (toque a cada 2 s)
( while :; do toque; sleep 2; done ) & TQ=$!
mede "eco, parado" 60
kill $TQ; wait $TQ 2>/dev/null; sleep 7
mede "ausente" 60
toque; sleep 0.5
( while :; do toque; sleep 2; done ) & TQ=$!
cp /bin/sleep $T/bin/jogo; $T/bin/jogo 300 & J=$!; echo 40 > $T/taxa
python3 -I $D0/gpu_fake.py $T/fproc $J jogo $T/taxa & GF=$!
echo 45 > $G/gpu_busy_percent; sleep 12
mede "jogo (achado pela GPU, controle de nível ligado)" 60
kill $J $GF; echo 0 > $G/gpu_busy_percent; sleep 13
n=0; c0=$(cpu); fim=$((SECONDS+60))
while [ $SECONDS -lt $fim ]; do for i in $(seq 50); do /bin/true; done; n=$((n+50)); sleep 0.2; done
c1=$(cpu); echo "rajada de exec: $n execs em 60 s ($((n/60))/s): $((c1-c0)) ticks"
kill $D; wait $D
# pior caso: GPU ocupada sem nenhum processo reconhecível -> varre o /proc de verdade a cada amostra
export NULA_GAMER_PROC=/proc
$B daemon 2>>$T/log </dev/null >/dev/null & D=$!
sleep 1; echo 60 > $G/gpu_busy_percent; sleep 3
np=$(ls -d /proc/[0-9]* | wc -l); nf=$(ls /proc/[0-9]*/fd 2>/dev/null | grep -vc ':$')
mede "pior caso: GPU a 60% sem jogo, varrendo /proc real ($np processos, ~$nf fds)" 60
echo "memória no fim: $(mem)"
kill $TQ; kill $D; wait $D
