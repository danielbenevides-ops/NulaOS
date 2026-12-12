#!/bin/bash
# uso: teste_svlogd.sh <svlogd> <saida>
S=$1; OUT=$2; T=$(mktemp -d); exec >$OUT 2>&1
norm(){ sed -E 's/@[0-9a-f]{24}/@TAI/g; s/[0-9]{4}-[0-9]{2}-[0-9]{2}[_T][0-9:.]+/DATA/g'; }
lst(){ (cd $1; for f in $(ls | sed -E 's/@[0-9a-f]{24}/@TAI/' | sort); do echo "$f"; done) ; }
echo "== basico"; mkdir $T/a; printf 'um\ndois\ntres' | $S $T/a; echo rc=$?; lst $T/a; cat $T/a/current; stat -c %a $T/a/current
echo "== -t"; mkdir $T/b; printf 'x\ny\n' | $S -t $T/b; norm < $T/b/current
echo "== -tt"; mkdir $T/c; printf 'x\n' | $S -tt $T/c; norm < $T/c/current
echo "== -ttt"; mkdir $T/c3; printf 'x\n' | $S -ttt $T/c3; norm < $T/c3/current
echo "== -r -R"; mkdir $T/d; printf 'a\tb\x01c-d\n' | $S -r . -R - $T/d; cat $T/d/current
echo "== -l"; mkdir $T/e; python3 -c "print('A'*60)" | $S -l 30 $T/e; cat $T/e/current
echo "== rotacao s"; mkdir $T/f; echo s2048 > $T/f/config; echo n3 >> $T/f/config
python3 -c "
for i in range(600): print('linha %05d abcdefghij'%i)" | $S $T/f; lst $T/f; wc -c < $T/f/current; cat $T/f/@*.s | head -2
echo "== padroes"; mkdir $T/g; printf -- '-*\n+*erro*\ne*fatal*\n' > $T/g/config; printf 'ok\num erro aqui\nfatal geral\nfatal erro\n' | $S $T/g 2>$T/g.err; cat $T/g/current; echo stderr:; cat $T/g.err
echo "== dois dirs"; mkdir $T/h1 $T/h2; echo '-x*' > $T/h2/config; printf 'xa\nb\n' | $S $T/h1 $T/h2; cat $T/h1/current; echo --; cat $T/h2/current
echo "== processador"; mkdir $T/p; printf 's2048\n!tr a-z A-Z\n' > $T/p/config
python3 -c "
for i in range(150): print('linha %05d abc'%i)" | $S $T/p; lst $T/p; cat $T/p/@*.s | head -2
echo "== sem dir"; echo x | $S $T/naoexiste; echo rc=$?
echo "== uso"; $S; echo rc=$?
echo "== sigalrm"; mkdir $T/i; (echo antes; sleep 0.5; kill -ALRM $(pgrep -n -f "$S $T/i"); sleep 0.5; echo depois) | $S $T/i; lst $T/i; cat $T/i/@*.s; cat $T/i/current
echo "== lock"; mkdir $T/j; (sleep 1) | $S $T/j & sleep 0.3; echo y | timeout 2 $S $T/j; echo rc=$?; wait
rm -rf $T
