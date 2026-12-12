#!/bin/bash
# Repete: 10 s de base (sem processos) + 20 s com 150 processos de fundo e a folga dada. Saída: LOC/s acima da base.
N=150; T=20
loc(){ awk '/LOC:/{s=0;for(i=2;i<=NF;i++) if($i~/^[0-9]+$/) s+=$i; print s}' /proc/interrupts; }
for rep in 1 2 3; do for SL in 50000 1000000 5000000 20000000; do
  a=$(loc); sleep 10; b=$(loc); base=$(( (b-a)/10 ))
  /tmp/folga $N $((T+3)) > /tmp/folga.out & sleep 2
  for p in $(cat /tmp/folga.pids); do echo $SL > /proc/$p/timerslack_ns; done
  sleep 1; a=$(loc); sleep $T; b=$(loc); wait
  echo "rep=$rep folga_ns=$SL base=$base com=$(( (b-a)/T )) extra=$(( (b-a)/T - base )) $(cat /tmp/folga.out)"
done; done
