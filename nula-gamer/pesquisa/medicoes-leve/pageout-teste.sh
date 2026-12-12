#!/bin/bash
# Serviço de fundo com 2 GiB parado + programa em uso; o "daemon" faz pageout só do de fundo.
swapoff /dev/zram0 2>/dev/null; echo 1 > /sys/block/zram0/reset; echo ${ALG:-lz4} > /sys/block/zram0/comp_algorithm; echo 6G > /sys/block/zram0/disksize; mkswap /dev/zram0 >/dev/null; swapon -p 100 /dev/zram0
mem(){ awk '/MemAvailable/{a=$2}/MemFree/{f=$2}END{printf "livre=%dMB disponivel=%dMB", f/1024, a/1024}' /proc/meminfo; }
coproc F { exec /tmp/fundo 2048; }; read -u ${F[0]} l; FP=$F_PID
/tmp/ativo 512 25 > /tmp/ativo.out & AP=$!
sleep 5; echo "antes: $(mem) rss_fundo=$(( $(awk '/VmRSS/{print $2}' /proc/$FP/status)/1024 ))MB"
c0=$(awk '/^cpu /{print $2+$3+$4+$7+$8}' /proc/stat)
/tmp/pageout $FP
c1=$(awk '/^cpu /{print $2+$3+$4+$7+$8}' /proc/stat); echo "cpu do sistema durante o pageout: $(( (c1-c0)*10 )) ms"
sleep 2; echo "depois: $(mem) rss_fundo=$(( $(awk '/VmRSS/{print $2}' /proc/$FP/status)/1024 ))MB zram: $(awk '{printf "orig=%dMB na_ram=%dMB",$1/1048576,$3/1048576}' /sys/block/zram0/mm_stat)"
wait $AP; echo "ativo GB/s seg 1-5 / 6-12 (pageout no seg ~6) / 13-25: $(sed -n 1,5p /tmp/ativo.out|awk '{s+=$1}END{printf "%.2f",s/NR}') / $(sed -n 6,12p /tmp/ativo.out|awk '{s+=$1}END{printf "%.2f",s/NR}') / $(sed -n 13,25p /tmp/ativo.out|awk '{s+=$1}END{printf "%.2f",s/NR}')"
kill -USR1 $FP; read -u ${F[0]} l; echo "acordar o de fundo (tocar 2 GiB): $l"; wait
