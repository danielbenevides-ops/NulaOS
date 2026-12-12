#!/bin/bash
# uso: bench_runit.sh <dir_bin> <rotulo>   (dir_bin tem runsv runsvdir sv chpst svlogd)
B=$1; L=$2; T=$(mktemp -d)
rss(){ grep VmRSS /proc/$1/status | awk '{print $2}'; }
pss(){ awk '/^Pss:/{p=$2} /^Private_Clean/{c=$2} /^Private_Dirty/{d=$2} END{print p" priv="c+d}' /proc/$1/smaps_rollup; }
# 1) RSS em repouso: runsvdir com 1 serviço + log
mkdir -p $T/sv/a/log
printf '#!/bin/sh\nexec sleep 1000\n' > $T/sv/a/run; printf '#!/bin/sh\nexec %s/svlogd %s/logs\n' $B $T > $T/sv/a/log/run; mkdir $T/logs; chmod +x $T/sv/a/run $T/sv/a/log/run
PATH=$B:$PATH $B/runsvdir $T/sv & RD=$!; sleep 2
P_RSV=$(pgrep -f "^runsv a$" | head -1); P_LOG=$(pgrep -f "svlogd $T/logs" | head -1)
echo "$L rss_runsvdir_kB $(rss $RD)"; echo "$L rss_runsv_kB $(rss $P_RSV)"; echo "$L pss_runsv_kB $(pss $P_RSV)"; echo "$L rss_svlogd_kB $(rss $P_LOG)"
# 2) latência do sv status
cd $T/sv; hyperfine -N -w 20 -r 300 --export-json $T/h1.json "$B/sv status $T/sv/a" >/dev/null 2>&1; echo "$L sv_status_us $(python3 -c "import json;print(round(json.load(open('$T/h1.json'))['results'][0]['mean']*1e6,1))")"
# 3) sv restart -w (ciclo completo de parar/subir)
hyperfine -N -w 3 -r 50 --export-json $T/h2.json "$B/sv -w 5 restart $T/sv/a" >/dev/null 2>&1; echo "$L sv_restart_ms $(python3 -c "import json;print(round(json.load(open('$T/h2.json'))['results'][0]['mean']*1e3,2))")"
cd /
kill -HUP $RD; wait $RD 2>/dev/null; sleep 0.5
# 4) chpst: custo do exec
mkdir $T/env; echo 1 > $T/env/X
hyperfine -N -w 20 -r 500 --export-json $T/h3.json "$B/chpst -e $T/env -n 1 /bin/true" >/dev/null 2>&1; echo "$L chpst_us $(python3 -c "import json;print(round(json.load(open('$T/h3.json'))['results'][0]['mean']*1e6,1))")"
# 5) runsvdir com 200 serviços: tempo até todos estarem 'run'
mkdir $T/big; for i in $(seq 1 200); do mkdir $T/big/s$i; printf '#!/bin/sh\nexec sleep 1000\n' > $T/big/s$i/run; chmod +x $T/big/s$i/run; done
t0=$(date +%s%N); PATH=$B:$PATH $B/runsvdir $T/big & RD=$!
while true; do n=$(for i in $(seq 1 200); do [ -s $T/big/s$i/supervise/pid ] && echo; done | wc -l); [ $n -ge 200 ] && break; sleep 0.02; done
t1=$(date +%s%N); echo "$L up200_ms $(( (t1-t0)/1000000 ))"
tot=0; for p in $(pgrep -f "^runsv s[0-9]+$"); do tot=$((tot+$(awk '/^Pss:/{print $2}' /proc/$p/smaps_rollup))); done; echo "$L pss_200runsv_total_kB $tot"
kill -HUP $RD; wait $RD 2>/dev/null; sleep 1; pkill -f "sleep 1000" 
# 6) svlogd vazão: 1M linhas com -tt e rotação
python3 -c "
import sys
w=sys.stdout.write
for i in range(1000000): w('servico[%d]: mensagem de log numero %d com algum texto\n'%(i%97,i))" > $T/linhas.txt
mkdir $T/lv; echo s1000000 > $T/lv/config; echo n5 >> $T/lv/config
hyperfine -r 5 -p "rm -rf $T/lv/@* $T/lv/current" --export-json $T/h4.json "$B/svlogd -tt $T/lv < $T/linhas.txt" > $T/h4.log 2>&1 || cat $T/h4.log; echo "$L svlogd_1M_linhas_ms $(python3 -c "import json;print(round(json.load(open('$T/h4.json'))['results'][0]['mean']*1e3,1))")"
/usr/bin/time -f "$L svlogd_maxrss_kB %M" $B/svlogd -tt $T/lv < $T/linhas.txt
rm -rf $T
