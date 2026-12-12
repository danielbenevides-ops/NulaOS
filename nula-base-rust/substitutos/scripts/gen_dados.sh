#!/bin/bash
# Gera os dados de teste em /home/user/sub/data (deterministico).
set -e
D=/home/user/sub/data; mkdir -p $D; cd $D
S=/mnt/project-files/nula-base-rust/substitutos/scripts
[ -f text100.txt ] || python3 /mnt/project-files/nula-rust/integra/scripts/gen_text.py text100.txt 100
# codigo C real: todo o /usr/include concatenado (~51 MB)
[ -f code.txt ] || find /usr/include -type f -print0 | sort -z | xargs -0 cat > code.txt
# misto pra bzip2: 50 MB texto + 3x silesia-small + 4 MB binario (libs do sistema)
if [ ! -f mix100.bin ]; then
  head -c 52428800 text100.txt > mix100.bin
  for i in 1 2 3; do cat /home/user/sub/libbzip2-rs/silesia-small.tar >> mix100.bin; done
  cat /usr/lib/x86_64-linux-gnu/libc.so.6 /usr/lib/x86_64-linux-gnu/libstdc++.so.6 | head -c 4194304 >> mix100.bin
fi
# arvores pra diff -r: copia do /usr/include e uma versao editada
if [ ! -d inc1 ]; then
  cp -a /usr/include inc1; cp -a /usr/include inc2
  python3 -I $S/mutar.py inc2
fi
# arquivo grande editado pra diff de arquivo unico
[ -f text100.mod ] || awk 'NR%5000==0{print "MUDOU " $0; next} NR%7777==0{next} {print}' text100.txt > text100.mod
ls -la $D
