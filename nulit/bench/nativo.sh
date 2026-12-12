#!/bin/bash
# Sem VM: cada init vira PID 1 num namespace novo (pid, mount, uts, net) dentro de um chroot
# com 200 serviços. Mede só a supervisão (o estágio 1 do runit é vazio aqui).
# uso: nativo.sh <rootfs> <init...> -> imprime a linha NULIT-MED (o medidor grava em /medidor.txt)
R=$1; shift
rm -f $R/medidor.txt
timeout 60 unshare -fpmun sh -c "mount -t proc proc $R/proc; exec chroot $R /usr/local/bin/t0 -- $*" >/dev/null 2>&1 </dev/null
cat $R/medidor.txt 2>/dev/null || echo "NULIT-MED erro"
