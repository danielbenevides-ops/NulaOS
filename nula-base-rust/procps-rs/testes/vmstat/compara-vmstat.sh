#!/bin/bash
# uso: compara-vmstat.sh SEMENTE_INI SEMENTE_FIM  -> compara o vmstat do C (CB, padrão /usr/bin/vmstat)
# com o Rust (RB, padrão /tmp/vmstat, um link pro nula-procps com o nome vmstat) em /proc falso.
# Precisa do shim: gcc -O2 -shared -fPIC -o /tmp/vmshim.so shim.c -ldl
T=$(cd "$(dirname "$0")" && pwd); CB=${CB:-/usr/bin/vmstat}; RB=${RB:-/tmp/vmstat}; ok=0; bad=0
OPTS=("" "-a" "-w" "-a -w" "-n 1 3" "1 4" "2 3" "-y 1 3" "-a -w 3 3" "-t 1 2" "-S M" "-S m 1 2" "-S k -a" "-S B 1 2" "-S b -w" "-s" "-s -S M" "-s -S m" "-S kb -s" "-f" "-d" "-d 1 2" "-d -n 1 3" "-d -w" "-d -t" "-D" "-p vda" "-p /dev/vda1 1 3" "-p sda2 -n 2 2" "-p nope" "-p vda -w" "-m" "-m 1 3" "-m -n 1 2" "-m -w" "1 0" "-y 1 0" "-d 1 0" "-x" "1 2 3" "0" "x" "1 x" "-d -s" "-S" "-S z" "-V" "-h" "-t -a 1 3" "-w -t -y 2 3")
for s in $(seq $1 $2); do
  D=/tmp/procps-vtc$s; rm -rf $D; python3 $T/gen_vm.py $s $D 4; for f in stat vmstat meminfo uptime diskstats slabinfo; do touch $D/$f; done
  for o in "${OPTS[@]}"; do
    a=$(bash $T/runvm.sh $D $CB $o 2>&1 | sed "s|^$CB:|vmstat:|")
    b=$(bash $T/runvm.sh $D $RB $o 2>&1 | sed "s|^$RB:|vmstat:|")
    if [ "$a" == "$b" ]; then ok=$((ok+1)); else bad=$((bad+1)); echo "DIFERE seed=$s opts='$o'"; diff <(echo "$a") <(echo "$b") | head -6; fi
  done
  rm -rf $D
done
echo "iguais=$ok diferentes=$bad"
