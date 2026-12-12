#!/bin/bash
# runsvdir: sobe os serviços, percebe novos/removidos, reinicia runsv morto, log no título, SIGHUP.
# Uso: teste_runsvdir.sh DIR_BIN SAIDA
B=$1; OUT=$2; export PATH=$B:$PATH
T=$(mktemp -d); D=$T/sv
mk() { mkdir -p $D/$1; printf '#!/bin/sh\nexec sleep 1000\n' > $D/$1/run; chmod +x $D/$1/run; }
runsvs() { pgrep -P $RP -a | awk '{print $3,$4}' | sort | sed "s#$T#T#"; }
{
mkdir -p $D; mk a; mk b; mk .escondido; mkdir -p $D/ruim; echo x > $D/ruim/run   # run não executável
runsvdir -P $D 'log: .........................................................................' & RP=$!
sleep 2.5
echo "## inicial"; runsvs
echo "## estados"; for s in a b; do sv status $D/$s | sed -E 's/\(pid [0-9]+\) [0-9]+s/P/'; done
echo "## titulo"; tr '\0' ' ' < /proc/$RP/cmdline | grep -o 'ruim[^.]*' | head -1 | sed -E 's/[0-9]{3,}/N/g'
echo "## novo c"; mk c; sleep 2.5; runsvs
echo "## remove b"; mv $D/b $T/b-fora; sleep 2.5; runsvs; pgrep -f "runsv b" >/dev/null && echo "runsv b vivo" || echo "runsv b parou"
echo "## mata runsv de a"; kill -9 $(pgrep -P $RP -f 'runsv a'); sleep 6.5; runsvs
echo "## SIGHUP"; kill -HUP $RP; sleep 1; wait $RP; echo "runsvdir rc=$?"; sleep 1; pgrep -f "runsv [ac]$" >/dev/null && echo "sobrou runsv" || echo "runsv todos saíram"
} > $OUT 2>&1
pkill -f "sleep 1000" ; pkill -f "runsv b"; rm -rf $T
