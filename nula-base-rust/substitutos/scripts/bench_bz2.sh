#!/bin/bash
# bzip2: libbz2 do sistema (C, 1.0.8) x libbz2-rs baseline x libbz2-rs perfil Nula.
# 1) bzrt.c (API em streaming) niveis 9 e 1, 3 rodadas cada, mesmo binario trocando a lib por LD_LIBRARY_PATH
# 2) bzip2 CLI do sistema com hyperfine (comprimir -9 e descomprimir), trocando a lib igual
# 3) compatibilidade cruzada: o que um comprime o outro descomprime (sha256)
set -u
BZ=/home/user/sub/bz; D=/home/user/sub/data/mix100.bin; OUT=/mnt/project-files/nula-base-rust/substitutos/bench
cat $D > /dev/null
: > $OUT/bz2-raw.txt
for lvl in 9 1; do for impl in sistema rs-base rs-nula; do for r in 1 2 3; do
  if [ $impl = sistema ]; then lp=""; else lp=$BZ/$impl; fi
  echo "nivel=$lvl impl=$impl rodada=$r $(LD_LIBRARY_PATH=$lp $BZ/bzrt $D /tmp/bz-$impl.bz2 /tmp/bz-$impl.raw $lvl)" >> $OUT/bz2-raw.txt
done; done; done
sha256sum $D /tmp/bz-*.raw /tmp/bz-*.bz2 >> $OUT/bz2-raw.txt
# CLI
bzip2 -9 -c $D > /tmp/mix.bz2
hyperfine -N --warmup 1 --runs 5 --output=pipe --export-json $OUT/bz2-cli-comprimir.json --export-markdown $OUT/bz2-cli-comprimir.md \
  -n "bzip2 C (sistema)" "bzip2 -9 -c $D" \
  -n "bzip2 + libbz2-rs base" "env LD_LIBRARY_PATH=$BZ/rs-base bzip2 -9 -c $D" \
  -n "bzip2 + libbz2-rs Nula" "env LD_LIBRARY_PATH=$BZ/rs-nula bzip2 -9 -c $D" > $OUT/bz2-cli-comprimir.txt 2>&1
hyperfine -N --warmup 1 --runs 10 --output=pipe --export-json $OUT/bz2-cli-descomprimir.json --export-markdown $OUT/bz2-cli-descomprimir.md \
  -n "bzip2 C (sistema)" "bzip2 -dc /tmp/mix.bz2" \
  -n "bzip2 + libbz2-rs base" "env LD_LIBRARY_PATH=$BZ/rs-base bzip2 -dc /tmp/mix.bz2" \
  -n "bzip2 + libbz2-rs Nula" "env LD_LIBRARY_PATH=$BZ/rs-nula bzip2 -dc /tmp/mix.bz2" > $OUT/bz2-cli-descomprimir.txt 2>&1
# cruzado + RAM
{
echo "== cruzado (CLI)"
LD_LIBRARY_PATH=$BZ/rs-nula bzip2 -9 -c $D > /tmp/rs.bz2
echo "rs comprime, C descomprime: $(bzip2 -dc /tmp/rs.bz2 | sha256sum | cut -c1-16)  original: $(sha256sum < $D | cut -c1-16)"
echo "C comprime, rs descomprime: $(LD_LIBRARY_PATH=$BZ/rs-nula bzip2 -dc /tmp/mix.bz2 | sha256sum | cut -c1-16)"
echo "bzip2 -t (rs) no .bz2 do C: $(LD_LIBRARY_PATH=$BZ/rs-nula bzip2 -t /tmp/mix.bz2 && echo OK)"
echo "tamanho .bz2: C=$(stat -c %s /tmp/mix.bz2) rs=$(stat -c %s /tmp/rs.bz2) identicos=$(cmp -s /tmp/mix.bz2 /tmp/rs.bz2 && echo sim || echo nao)"
echo "== max RSS (KB)"
for impl in sistema rs-nula; do lp=""; [ $impl != sistema ] && lp=$BZ/$impl
  c=$( { LD_LIBRARY_PATH=$lp /usr/bin/time -v bzip2 -9 -c $D > /dev/null; } 2>&1 | awk -F': ' '/Maximum resident/{print $2}')
  d=$( { LD_LIBRARY_PATH=$lp /usr/bin/time -v bzip2 -dc /tmp/mix.bz2 > /dev/null; } 2>&1 | awk -F': ' '/Maximum resident/{print $2}')
  echo "$impl comprimir=$c descomprimir=$d"; done
} > $OUT/bz2-cruzado.txt 2>&1
cat $OUT/bz2-cruzado.txt
