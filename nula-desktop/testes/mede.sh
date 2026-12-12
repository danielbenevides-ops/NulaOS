#!/bin/sh
# uso: mede.sh PID SEGUNDOS  -> RSS, PSS, CPU e acordadas no período
p=$1; s=${2:-60}
t() { awk '{print $14+$15}' /proc/$p/stat; }
v() { awk '/^voluntary_ctxt/{print $2}' /proc/$p/status; }
t0=$(t); v0=$(v); sleep $s; t1=$(t); v1=$(v)
rss=$(awk '/^VmRSS/{print $2}' /proc/$p/status)
pss=$(awk '/^Pss:/{print $2}' /proc/$p/smaps_rollup)
echo "pid=$p $(cat /proc/$p/comm): RSS=$((rss/1024)) MB PSS=$((pss/1024)) MB CPU=$((t1-t0)) ticks/${s}s acordou=$((v1-v0))"
