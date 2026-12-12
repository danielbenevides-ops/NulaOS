#!/bin/bash
# uso: compara-vmstat.sh SEMENTE_INI SEMENTE_FIM  -> compara /usr/bin/vmstat com /tmp/vmstat (Rust) em /proc falso
T=/home/user/w/vmtest; ok=0; bad=0
OPTS=("" "-a" "-w" "-a -w" "-n 1 3" "1 4" "2 3" "-y 1 3" "-a -w 3 3" "-t 1 2" "-S M" "-S m 1 2" "-S k -a" "-S B 1 2" "-S b -w" "-s" "-s -S M" "-s -S m" "-S kb -s" "-f" "-d" "-d 1 2" "-d -n 1 3" "-d -w" "-d -t" "-D" "-p vda" "-p /dev/vda1 1 3" "-p sda2 -n 2 2" "-p nope" "-p vda -w" "-m" "-m 1 3" "-m -n 1 2" "-m -w" "1 0" "-y 1 0" "-d 1 0" "-x" "1 2 3" "0" "x" "1 x" "-d -s" "-S" "-S z" "-V" "-h" "-t -a 1 3" "-w -t -y 2 3")
for s in $(seq $1 $2); do
  D=/tmp/vtc$s; rm -rf $D; python3 $T/gen_vm.py $s $D 4; for f in stat vmstat meminfo uptime diskstats slabinfo; do touch $D/$f; done
  for o in "${OPTS[@]}"; do
    a=$($T/runvm.sh $D /usr/bin/vmstat $o 2>&1)
    b=$($T/runvm.sh $D /tmp/vmstat $o 2>&1 | sed "s|^/tmp/vmstat:|/usr/bin/vmstat:|")
    if [ "$a" == "$b" ]; then ok=$((ok+1)); else bad=$((bad+1)); echo "DIFERE seed=$s opts='$o'"; diff <(echo "$a") <(echo "$b") | head -6; fi
  done
  rm -rf $D
done
echo "iguais=$ok diferentes=$bad"
