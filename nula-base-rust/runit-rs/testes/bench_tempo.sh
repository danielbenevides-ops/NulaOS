#!/bin/bash
# Tempos do sv/chpst/svlogd e subida de 200 serviços. Rode tudo preso num núcleo só e num
# namespace de PID próprio:  taskset -c 3 unshare --pid --fork --mount-proc bench_tempo.sh DIR_BIN ROTULO
B=$1; L=$2; T=$(mktemp -d)
hf() { # nome, opções extras..., comando  -> média em µs
  local n=$1; shift
  hyperfine -N --export-json $T/h.json "$@" >/dev/null 2>&1 || { echo "$L $n ERRO"; return; }
  python3 -I -c "import json,sys;r=json.load(open(sys.argv[1]))['results'][0];print('%s %s media_us=%.1f desvio_us=%.1f'%(sys.argv[2],sys.argv[3],r['mean']*1e6,r['stddev']*1e6))" $T/h.json $L $n
}
mkdir -p $T/sv/a; printf '#!/bin/sh\nexec sleep 100000\n' > $T/sv/a/run; chmod +x $T/sv/a/run
$B/runsv $T/sv/a & RP=$!; sleep 1.5; cd $T/sv
hf sv_status -w 20 -r 500 "$B/sv status $T/sv/a"
hf sv_check -w 10 -r 300 "$B/sv check $T/sv/a"
hf sv_down_w -w 3 -r 60 -p "$B/sv -w 5 up $T/sv/a" "$B/sv -w 5 down $T/sv/a"
hf sv_up_w -w 3 -r 60 -p "$B/sv -w 5 down $T/sv/a" "$B/sv -w 5 up $T/sv/a"
# restart sem a pausa de 1 s do runsv (o serviço fica 1,1 s de pé antes de cada medida)
$B/sv -w 5 up $T/sv/a >/dev/null
hf sv_restart_w -w 2 -r 30 -p "sleep 1.1" "$B/sv -w 5 restart $T/sv/a"
$B/sv exit $T/sv/a >/dev/null; wait $RP; pkill -x sleep; cd /
mkdir $T/env; echo 1 > $T/env/X
hf chpst -w 20 -r 500 "$B/chpst -e $T/env -n 1 /bin/true"
python3 -I -c "
import sys
w=sys.stdout.write
for i in range(1000000): w('servico[%d]: mensagem de log numero %d com algum texto\n'%(i%97,i))" > $T/linhas.txt
mkdir $T/lv; printf 's1000000\nn5\n' > $T/lv/config
hyperfine -r 7 -p "rm -rf $T/lv/@* $T/lv/current" --export-json $T/h4.json --input $T/linhas.txt -N "$B/svlogd -tt $T/lv" >/dev/null 2>&1
python3 -I -c "import json,sys;r=json.load(open(sys.argv[1]))['results'][0];print('%s svlogd_1M_linhas media_ms=%.1f desvio_ms=%.1f'%(sys.argv[2],r['mean']*1e3,r['stddev']*1e3))" $T/h4.json $L
# 200 serviços: tempo até todos terem pid, e PSS somado dos runsv
mkdir $T/big; for i in $(seq 1 200); do mkdir $T/big/s$i; printf '#!/bin/sh\nexec sleep 100000\n' > $T/big/s$i/run; chmod +x $T/big/s$i/run; done
t0=$(date +%s%N); PATH=$B:$PATH $B/runsvdir $T/big & RD=$!
while true; do n=0; for i in $(seq 1 200); do [ -s $T/big/s$i/supervise/pid ] && n=$((n+1)); done; [ $n -ge 200 ] && break; sleep 0.02; done
t1=$(date +%s%N); echo "$L up200_ms $(( (t1-t0)/1000000 ))"; sleep 2
tot=0; for p in $(pgrep -P $RD -x runsv); do tot=$((tot+$(awk '/^Pss:/{print $2}' /proc/$p/smaps_rollup))); done; echo "$L pss_200runsv_total_kB $tot"
kill -HUP $RD; wait $RD 2>/dev/null; sleep 1; pkill -x sleep; rm -rf $T
