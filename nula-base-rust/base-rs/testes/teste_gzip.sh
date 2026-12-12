#!/bin/bash
# uso: teste_gzip.sh <gzip>   roda os casos e imprime saídas normalizadas
G=$1
D=$(mktemp -d); cd $D
seq 1 2000 > a; printf 'abc' > n3; head -c 300000 /dev/urandom > rnd; : > vazio
run(){ echo "== $*"; "$@" 2>err; echo "rc=$?"; sed "s#$G#gzip#g" err; }
G2(){ "$G" "$@"; }
export -f G2 2>/dev/null
echo "-- comprimir -k -v"; cp a a1; run $G -kv a1; ls a1*; od -An -tx1 -N4 a1.gz
echo "-- nome no cabeçalho"; od -An -c -j10 -N3 a1.gz
echo "-- -n"; cp a a2; $G -n a2; od -An -tx1 -N10 a2.gz
echo "-- -9 xfl"; cp a a3; $G -9 a3; od -An -tx1 -j8 -N2 a3.gz
echo "-- -1 xfl"; cp a a4; $G -1 a4; od -An -tx1 -j8 -N2 a4.gz
echo "-- pipe mtime"; cat a | $G | od -An -tx1 -N10
echo "-- stdin -v"; cat a | $G -v >/dev/null 2>e; cat e
echo "-- ida e volta"; for f in a n3 rnd vazio; do $G -c $f | $G -dc | cmp - $f && echo ok $f; done
echo "-- -d -v"; run $G -dv a1.gz; ls a1*
echo "-- já existe"; cp a b; touch b.gz; run $G b
echo "-- sem arquivo"; run $G -d nada.txt
echo "-- sufixo desconhecido"; echo x > p.txt; run $G -d p.txt
echo "-- -t ok"; $G -c a > t.gz; run $G -tv t.gz
echo "-- lixo no fim"; { cat t.gz; echo lixo; } > q.gz; run $G -t q.gz
echo "-- truncado"; head -c 100 t.gz > s.gz; run $G -t s.gz
echo "-- não gzip"; echo oi > u.gz; run $G -t u.gz
echo "-- zeros no fim"; { cat t.gz; head -c 50 /dev/zero; } > z.gz; run $G -t z.gz
echo "-- multi membro"; { $G -c n3; $G -c a; } > m.gz; $G -dc m.gz | md5sum; cat n3 a | md5sum
echo "-- -dcf passa direto"; run $G -dcf p.txt
echo "-- stdin não gzip"; echo oi | $G -d >/dev/null 2>e; echo rc=$?; sed "s#$G#gzip#" e
echo "-- diretório"; mkdir dd; run $G dd
echo "-- link"; echo l > p2; ln p2 p3; run $G p2
echo "-- -l"; cp a la; $G la; $G -c n3 > lb.gz; run $G -l la.gz lb.gz
echo "-- -lv"; $G -lv la.gz | sed 's/ [A-Z][a-z][a-z] [ 0-9][0-9] [0-9:]*/ DATA/'
echo "-- -l sem nome"; $G -cn n3 > ln.gz; run $G -l ln.gz
echo "-- -dN restaura nome"; cp a ax; $G ax; mv ax.gz y.gz; run $G -dN y.gz; ls ax y* 2>&1
echo "-- mtime preservado"; touch -d '2020-01-02 03:04:05' mt; $G mt; $G -d mt.gz; stat -c %Y mt
echo "-- -r"; mkdir r; seq 10 > r/x; seq 20 > r/y; run $G -r r; ls r
echo "-- crc ruim"; $G -c a > cr.gz; printf '\x00' | dd of=cr.gz bs=1 seek=$(( $(stat -c %s cr.gz) - 8 )) conv=notrunc 2>/dev/null; run $G -t cr.gz
cd /; rm -rf $D
