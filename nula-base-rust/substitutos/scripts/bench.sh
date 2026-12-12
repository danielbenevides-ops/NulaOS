#!/bin/bash
# Benchmarks GNU (C) x Rust baseline x Rust perfil Nula, com hyperfine -N (sem shell), dados no page cache.
# Saida crua: bench/<nome>.json / .md ; RAM (max RSS): bench/ram.tsv
set -u
export LC_ALL=C
T=/home/user/sub/target; D=/home/user/sub/data; OUT=/mnt/project-files/nula-base-rust/substitutos/bench
cd $D
RUNS=${RUNS:-10}
declare -A RB=( [find]=$T/findutils-base/release/find [xargs]=$T/findutils-base/release/xargs
  [grep]=$T/grep-base/release/grep [sed]=$T/sed-base/release/sed [diff]=$T/diffutils-base/release/diffutils [cmp]=$T/diffutils-base/release/diffutils )
declare -A RN=( [find]=$T/findutils-nula/release/find [xargs]=$T/findutils-nula/release/xargs
  [grep]=$T/grep-nula/release/grep [sed]=$T/sed-nula/release/sed [diff]=$T/diffutils-nula/release/diffutils [cmp]=$T/diffutils-nula/release/diffutils )
# diffutils e multicall: decide pelo nome (argv[0]); por isso uso symlinks com o nome certo
mkdir -p /home/user/sub/rb /home/user/sub/rn
for u in find xargs grep sed diff cmp; do ln -sf ${RB[$u]} /home/user/sub/rb/$u; ln -sf ${RN[$u]} /home/user/sub/rn/$u; done
# aquece o page cache
cat text100.txt text100.mod code.txt > /dev/null; find /usr inc1 inc2 > /dev/null
find /usr/share -type f > /tmp/lista.txt
cp text100.txt /tmp/text100.copia
CASOS=(
 "find-usr-name|find|/usr -name '*.so*'"
 "find-usr-type-size|find|/usr -type f -size +100k"
 "find-inc-regex|find|inc1 -regex '.*/s[a-z]*\.h'"
 "find-usr-newer|find|/usr -newer ref.stamp"
 "xargs-n500-true|xargs|-a /tmp/lista.txt -d '\n' -n 500 true"
 "grep-fixo-text100|grep|-c abcde text100.txt"
 "grep-i-code|grep|-ic define code.txt"
 "grep-E-code|grep|-Ec '^#(define|include) +[A-Z_]+' code.txt"
 "grep-F-code|grep|-Fc struct code.txt"
 "grep-v-text100|grep|-vc a text100.txt"
 "grep-w-code|grep|-wc void code.txt"
 "grep-o-text100|grep|-oE '[0-9]{6}' text100.txt"
 "grep-r-inc2|grep|-rl NULA_ inc2"
 "sed-s-g-text100|sed|'s/a/A/g' text100.txt"
 "sed-E-grupo-text100|sed|-E 's/([0-9]+) ([a-z]+)/\2:\1/' text100.txt"
 "sed-d-text100|sed|'/^0/d' text100.txt"
 "sed-n-p-text100|sed|-n '/^00/p' text100.txt"
 "cmp-text100-mod|cmp|text100.txt text100.mod"
 "cmp-text100-igual|cmp|text100.txt /tmp/text100.copia"
 "diff-u-20k|diff|-u /tmp/t1 /tmp/t2"
)
head -20000 text100.txt > /tmp/t1; head -20000 text100.mod > /tmp/t2
for c in "${CASOS[@]}"; do
  IFS='|' read -r nome u args <<<"$c"
  gnu=/usr/bin/$u
  hyperfine -N --warmup 2 --runs $RUNS --output=pipe -i \
    --export-json $OUT/$nome.json --export-markdown $OUT/$nome.md \
    -n "GNU $u" "$gnu $args" -n "Rust-base $u" "/home/user/sub/rb/$u $args" -n "Rust-Nula $u" "/home/user/sub/rn/$u $args" \
    > $OUT/$nome.txt 2>&1
  echo "$nome ok"
done
# RAM: max RSS (KB) de 1 execucao de cada
printf 'caso\tGNU_maxRSS_KB\tRustNula_maxRSS_KB\n' > $OUT/ram.tsv
for c in "${CASOS[@]}"; do
  IFS='|' read -r nome u args <<<"$c"
  g=$( { eval "/usr/bin/time -v /usr/bin/$u $args" > /dev/null; } 2>&1 | awk -F': ' '/Maximum resident/{print $2}')
  r=$( { eval "/usr/bin/time -v /home/user/sub/rn/$u $args" > /dev/null; } 2>&1 | awk -F': ' '/Maximum resident/{print $2}')
  printf '%s\t%s\t%s\n' "$nome" "$g" "$r" >> $OUT/ram.tsv
done
