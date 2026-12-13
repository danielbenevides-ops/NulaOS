#!/bin/bash
# (bom rodar com TMPDIR num tmpfs, preso num núcleo: taskset -c 3)
# uso: svlogd_vazao.sh ROTULO:DIR ...   (hyperfine com todos juntos, 10 rodadas)
T=$(mktemp -d)
python3 -I -c "
import sys
w=sys.stdout.write
for i in range(1000000): w('servico[%d]: mensagem de log numero %d com algum texto\n'%(i%97,i))" > $T/linhas.txt
mkdir $T/lv; printf 's1000000\nn5\n' > $T/lv/config
args=(); for x in "$@"; do args+=(-n "${x%%:*}" "${x#*:}/svlogd -tt $T/lv"); done
hyperfine -N -r 10 -w 1 -p "rm -rf $T/lv/@* $T/lv/current" --input $T/linhas.txt "${args[@]}" 2>&1 | grep -E "^Benchmark|Time \(mean"

import subprocess,resource,sys
subprocess.run([sys.argv[1],'-tt',sys.argv[2]],stdin=open(sys.argv[3]))
print(sys.argv[4],'maxrss_kB',resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss)" ${x#*:}/svlogd $T/lv $T/linhas.txt ${x%%:*}; done
rm -rf $T
