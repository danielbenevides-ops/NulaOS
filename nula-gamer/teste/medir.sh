#!/bin/bash
# RAM e CPU do daemon: 60 s parado e 60 s com ~200 programas abrindo por segundo.
B=/home/claude/nulaos/nula-gamer/target/release/nula-gamer
T=$(mktemp -d /tmp/ngm.XXXX); export NULA_GAMER_RAIZ=$T/raiz NULA_GAMER_RUN=$T/run NULA_GAMER_CONFIG=$T/conf
mkdir -p $T/run; python3 -I /home/claude/teste-gamer/fake.py $T/raiz criar; echo "scx_jogo =" > $T/conf
$B daemon 2>/dev/null </dev/null >/dev/null & D=$!
sleep 1
tk=$(getconf CLK_TCK)
cpu() { awk '{print $14+$15}' /proc/$D/stat; }
mem() { grep -E "^(VmRSS|RssAnon|VmLck)" /proc/$D/status | tr -s ' ' | tr '\n' ' '; }
echo "memória: $(mem)"
c0=$(cpu); sleep 60; c1=$(cpu)
echo "parado 60 s: $((c1-c0)) ticks de CPU (1 tick = $((1000/tk)) ms)"
n=0; c0=$(cpu); fim=$((SECONDS+60))
while [ $SECONDS -lt $fim ]; do for i in $(seq 50); do /bin/true; done; n=$((n+50)); sleep 0.2; done
c1=$(cpu)
echo "com $n execs em 60 s ($((n/60))/s): $((c1-c0)) ticks"
echo "memória depois: $(mem)"
kill $D; wait $D
