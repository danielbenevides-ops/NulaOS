#!/bin/sh
mount -t proc proc /proc; mount -t sysfs sys /sys; mount -t devtmpfs dev /dev; mount -t tmpfs run /run
depmod
echo "== teste nula-tune =="
# INSTALL post, como o xbps faz (cwd = raiz)
cd / && sh /INSTALL post nula-tune 0.1_1 no no noarch; ls -l /etc/runit/runsvdir/default
# sysctl.d no boot (o core-services do Void faz isso)
sysctl -p /etc/sysctl.d/99-nula-tune.conf
runsvdir -P /etc/runit/runsvdir/default 'log:..........' &
sleep 4
echo "== swaps =="; cat /proc/swaps
echo "== zram =="; cat /sys/block/zram0/comp_algorithm /sys/block/zram0/disksize
sv status /etc/runit/runsvdir/default/*
echo "== pressão de memória =="
hog & H=$!
i=0; while kill -0 $H 2>/dev/null && [ $i -lt 120 ]; do sleep 1; i=$((i+1)); done
kill -0 $H 2>/dev/null && echo "HOG AINDA VIVO" || echo "hog encerrado depois de ${i}s"
cat /proc/swaps; cat /sys/block/zram0/mm_stat
echo "sistema respondendo: $(date)"
echo "== parar o serviço (finish) =="
sv down /etc/runit/runsvdir/default/nula-zram; sleep 2; cat /proc/swaps
echo "== fim =="
poweroff -f
