#!/bin/bash
# Original (nula-gamer 0.1) x protótipo, lado a lado e ao mesmo tempo (mesmo ruído do sistema):
# acordadas e CPU parado e com um programa criando ~200 threads/s (navegador, jogo carregando).
D0=$(cd "$(dirname "$0")" && pwd)
ORIG=${ORIG:?caminho do binário original}; NOVO=${NOVO:?caminho do protótipo}
sobe() { # nome binario [env extra]
  local T=$(mktemp -d /tmp/ngc.XXXX); mkdir -p $T/run
  python3 -I $D0/fake.py $T/raiz criar; printf 'scx_jogo =\nausente_apos = 100000\n' > $T/conf
  env NULA_GAMER_RAIZ=$T/raiz NULA_GAMER_RUN=$T/run NULA_GAMER_CONFIG=$T/conf NULA_GAMER_PROC=$T/fproc NULA_GAMER_DADOS=$T/d $3 \
    $2 daemon 2>/dev/null </dev/null >/dev/null &
  echo $!
}
P1=$(sobe orig $ORIG); P2=$(sobe novo $NOVO); P3=$(sobe novo-sem-filtro $NOVO NULA_GAMER_SEM_FILTRO=1)
sleep 1
le() { for p in $P1 $P2 $P3; do echo "$(awk '{print $14+$15}' /proc/$p/stat) $(awk '/ctxt_switches/{s+=$2} END{print s}' /proc/$p/status)"; done; }
rodada() { # nome segundos
  local a=($(le)); sleep $2; local b=($(le))
  printf "%-28s orig: %3d ticks %6d acordadas | novo: %3d ticks %6d acordadas | novo sem filtro: %3d ticks %6d acordadas\n" "$1" \
    $((b[0]-a[0])) $((b[1]-a[1])) $((b[2]-a[2])) $((b[3]-a[3])) $((b[4]-a[4])) $((b[5]-a[5]))
}
rodada "parado 60 s" 60
python3 -I -c '
import threading, time
fim = time.time() + 62
while time.time() < fim:
    ts = [threading.Thread(target=lambda: None) for _ in range(20)]
    [t.start() for t in ts]; [t.join() for t in ts]; time.sleep(0.1)
' & W=$!
sleep 1; rodada "~200 threads/s por 60 s" 60
wait $W
( fim=$((SECONDS+61)); while [ $SECONDS -lt $fim ]; do for i in $(seq 50); do /bin/true; done; sleep 0.2; done ) & W=$!
sleep 0.5; rodada "~190 execs/s por 60 s" 60
wait $W
kill $P1 $P2 $P3; wait
