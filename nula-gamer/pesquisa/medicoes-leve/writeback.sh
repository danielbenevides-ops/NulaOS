#!/bin/bash
# Um "log" escrevendo uma linha por segundo (sem fsync) num ext4 de teste. Conta quantas escritas chegam ao disco.
T=${T:-90}
truncate -s 1G /tmp/wb.img; mkfs.ext4 -q -F /tmp/wb.img; mkdir -p /tmp/wb
L=$(losetup -f --show /tmp/wb.img); D=$(basename $L)
for combo in "500 5" "1500 5" "500 60" "1500 60"; do set -- $combo
  sysctl -q -w vm.dirty_writeback_centisecs=$1; mount -o commit=$2 $L /tmp/wb
  ( for i in $(seq $T); do echo "$(date) linha de log $i" >> /tmp/wb/log.txt; sleep 1; done ) &
  sleep 3; a=$(awk -v d=$D '$3==d{print $8}' /proc/diskstats); sleep $((T-5)); b=$(awk -v d=$D '$3==d{print $8}' /proc/diskstats); wait
  echo "dirty_writeback=$1 commit=$2: $(( b-a )) escritas em $((T-5)) s ($(awk -v x=$((b-a)) -v t=$((T-5)) 'BEGIN{printf "%.1f", x*60/t}') por minuto)"
  umount /tmp/wb; done
losetup -d $L; rm /tmp/wb.img; sysctl -q -w vm.dirty_writeback_centisecs=500
