#!/bin/bash
# Cenário: um "serviço de fundo" com 2 GiB parado + um programa em uso varrendo 512 MiB.
# Mede RAM devolvida, CPU do kdamond, velocidade do programa em uso e custo de acordar o de fundo.
IDADE=${1:-10}; DUR=${2:-90}; LIGA=${3:-sim}
swapoff /dev/zram0 2>/dev/null; echo 1 > /sys/block/zram0/reset; echo lz4 > /sys/block/zram0/comp_algorithm; echo 6G > /sys/block/zram0/disksize; mkswap /dev/zram0 >/dev/null; swapon -p 100 /dev/zram0
mem(){ awk '/MemAvailable/{a=$2}/MemFree/{f=$2}END{printf "%d %d", f/1024, a/1024}' /proc/meminfo; }
coproc F { exec /tmp/fundo 2048; }; read -u ${F[0]} l; FP=$F_PID
/tmp/ativo 512 $DUR > /tmp/ativo.out & AP=$!
sleep 5; echo "antes: livre/disponivel_MB=$(mem) rss_fundo_MB=$(( $(awk '/VmRSS/{print $2}' /proc/$FP/status)/1024 ))"
if [ $LIGA = sim ]; then KP=$(bash $(dirname $0)/damon-liga.sh $IDADE); t0=$(awk '{print $14+$15}' /proc/$KP/stat); fi
sleep $((DUR-10))
echo "depois: livre/disponivel_MB=$(mem) rss_fundo_MB=$(( $(awk '/VmRSS/{print $2}' /proc/$FP/status)/1024 )) zram: $(awk '{printf "orig=%dMB comprimido=%dMB total_ram_zram=%dMB",$1/1048576,$2/1048576,$3/1048576}' /sys/block/zram0/mm_stat)"
if [ $LIGA = sim ]; then t1=$(awk '{print $14+$15}' /proc/$KP/stat); echo "kdamond CPU: $(( (t1-t0)*10 )) ms em $((DUR-10)) s"; bash $(dirname $0)/damon-desliga.sh; fi
wait $AP; echo "ativo GB/s (primeiros 5 s / últimos 20 s): $(head -5 /tmp/ativo.out | awk '{s+=$1}END{printf "%.2f",s/NR}') / $(tail -20 /tmp/ativo.out | awk '{s+=$1}END{printf "%.2f",s/NR}')"
kill -USR1 $FP; read -u ${F[0]} l; echo "$l"; wait
