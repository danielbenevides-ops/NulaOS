#!/bin/bash
# RAM em repouso: runsvdir + N runsv + N svlogd (cada serviço tem log/run com svlogd).
# Uso (como root, dentro de um namespace de PID próprio, ex.: unshare --pid --fork --mount-proc):
#   bench_memoria.sh DIR_BIN ROTULO N
# Imprime, por tipo de processo, a média e o total de Rss, Pss e Private (smaps_rollup), em KB.
B=$1; L=$2; N=${3:-20}; T=$(mktemp -d)
for i in $(seq 1 $N); do
  mkdir -p $T/sv/s$i/log $T/logs/s$i
  printf '#!/bin/sh\nexec sleep 100000\n' > $T/sv/s$i/run
  printf '#!/bin/sh\nexec %s/svlogd -tt %s/logs/s%s\n' $B $T $i > $T/sv/s$i/log/run
  chmod +x $T/sv/s$i/run $T/sv/s$i/log/run
done
PATH=$B:$PATH $B/runsvdir $T/sv & RD=$!
# espera todos os svlogd e mais 3 s parados
for k in $(seq 1 200); do [ $(pgrep -x svlogd | wc -l) -ge $N ] && break; sleep 0.05; done; sleep 3
med() { # rótulo, pids...
  local nome=$1; shift
  for p in "$@"; do awk -v p=$p '/^Rss:/{r=$2} /^Pss:/{s=$2} /^Private_(Clean|Dirty):/{v+=$2} END{print r, s, v}' /proc/$p/smaps_rollup; done |
  awk -v L=$L -v n=$nome -v N=$N '{r+=$1; s+=$2; v+=$3; c++} END{printf "%s N=%d %-8s procs=%d  media: rss=%d pss=%d priv=%d  total: rss=%d pss=%d priv=%d\n", L, N, n, c, r/c, s/c, v/c, r, s, v}'
}
med runsvdir $RD
med runsv $(pgrep -P $RD -x runsv)
med svlogd $(pgrep -x svlogd)
med todos $RD $(pgrep -P $RD -x runsv) $(pgrep -x svlogd)
kill -HUP $RD; wait $RD 2>/dev/null; sleep 0.5; pkill -x sleep; pkill -x svlogd; rm -rf $T
