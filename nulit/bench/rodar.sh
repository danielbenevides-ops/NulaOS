#!/bin/bash
# Roda RODADAS boots de cada init em cada cenário, intercalados (pra ruído do host cair igual em todos).
# uso: rodar.sh <kernel> <saída.jsonl> [rodadas] [cenários]
cd "$(dirname $0)/.."
K=$1; OUT=$2; RODADAS=${3:-5}; CENS=${4:-"A B"}
declare -A INIT=( [nulit]=/usr/local/sbin/nulit [runit]=/usr/sbin/runit [s6]=/etc/s6/init [finit]=/sbin/finit [systemd]=/usr/lib/systemd/systemd )
for r in $(seq 1 $RODADAS); do
  for c in $CENS; do
    for n in nulit runit s6 finit systemd; do
      res=$(python3 bench/boot.py $K img-$c.ext4 ${INIT[$n]} --timeout 120)
      echo "{\"init\": \"$n\", \"cenario\": \"$c\", \"rodada\": $r, \"res\": $(echo "$res" | sed "s/'/\"/g")}" >> $OUT
    done
  done
done
echo FIM >> $OUT.fim
