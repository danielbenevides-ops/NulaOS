#!/bin/bash
# uso: bench_acpid.sh <acpid>   memória parado e tempo pra 500 eventos com uma regra que roda um comando
A=$1; trap "" PIPE
D=$(mktemp -d); cd $D; mkdir ev; printf 'event=.*\naction=echo >> %s/n\n' $D > ev/r; mkfifo fifo
(sleep 120 > fifo &)
"$A" -f -e fifo -c ev -s $D/sock > /dev/null 2>&1 & AP=$!; sleep 0.5
echo "RSS parado: $(awk '/VmRSS/{print $2}' /proc/$AP/status) kB  PSS: $(awk '/^Pss:/{print $2}' /proc/$AP/smaps_rollup) kB"
exec 7>fifo
T0=$(date +%s%N); for i in $(seq 500); do echo "button/power PBTN 00000080 $i"; done >&7
while [ "$(wc -l < n 2>/dev/null || echo 0)" -lt 500 ]; do sleep 0.002; done
T1=$(date +%s%N); echo "500 eventos: $(( (T1-T0)/1000000 )) ms"
echo "RSS depois: $(awk '/VmRSS/{print $2}' /proc/$AP/status) kB"
kill $AP; exec 7>&-; pkill -f "sleep 120"; cd /; rm -rf "$D"
