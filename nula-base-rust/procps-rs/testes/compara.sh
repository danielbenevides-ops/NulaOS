#!/bin/bash
# Compara pgrep C (procps-ng) x Rust. Uso: compara.sh PGREP_C PGREP_RUST DIR_FIXTURE
# Nunca roda pkill nem pidwait.
C="$1"; R="$2"; D="$3"
read FP FS TP PG < "$D/info"
TTY=$(ps -o tty= -p "$TP" | tr -d ' ')
OUT=$(mktemp -d -p /dev/shm)
ok=0; bad=0
run() { # bin, args...
  local b="$1"; shift
  (cd /tmp && exec -a pgrep "$b" "$@") >"$OUT/o" 2>"$OUT/e"; echo $? >"$OUT/rc"
}
caso() {
  local tries=0
  while :; do
    run "$C" "$@"; cp "$OUT/o" "$OUT/co"; cp "$OUT/e" "$OUT/ce"; cp "$OUT/rc" "$OUT/crc"
    run "$R" "$@"
    if cmp -s "$OUT/o" "$OUT/co" && cmp -s "$OUT/e" "$OUT/ce" && cmp -s "$OUT/rc" "$OUT/crc"; then ok=$((ok+1)); return; fi
    tries=$((tries+1)); [ $tries -ge 3 ] && break
    sleep 0.2
  done
  bad=$((bad+1)); echo "DIFERENTE: pgrep $*"
  diff <(cat "$OUT/co"; echo "rc=$(cat $OUT/crc)"; cat "$OUT/ce") <(cat "$OUT/o"; echo "rc=$(cat $OUT/rc)"; cat "$OUT/e") | head -8
}
S="-s $FS"
# --- uso e erros
caso; caso -h; caso --help; caso --hel; caso --l; caso --n zz; caso --nonexist; caso -z; caso -d; caso -Z x
caso x y; caso -L x; caso -F /nao/existe; caso -L -F "$D/pidfile"; caso -n -o x; caso -v -n x; caso -o -v x; caso -n -n x
caso "a(" ; caso -x "a("; caso -i "[[:alpha:"; caso -e x; caso -q 1 x; caso --echo -c alpha; caso --queue=3 -c alpha
caso --signal FOO x; caso --signal=-1 x; caso --signal 94 -c alpha; caso --signal sigterm -c alpha; caso --signal "" x
caso --signal 4294967295 -c alpha; caso --signal "RTMIN+3" -c alpha; caso --signal " 7" -c alpha; caso --signal 3x x
caso -u nadaaa x; caso -G nadaaa x; caso -P abc x; caso -P 1,abc x; caso -g abc x; caso -s abc x; caso -t "" x; caso --cgroup "" x
caso -P "" x; caso -U , -c; caso -u 99999 -c; caso -U nobody -c; caso -G nogroup -c $S; caso -G 100 -l $S; caso -u 65534 -l $S
caso --nslist foo x; caso --nslist pid_for_children -c; caso --nslist "" -c; caso --nslist pid -c; caso --ns abc -c
caso --help=x; caso --count=1 x; caso --delimiter; caso -V; caso --versio
caso aaaaaaaaaaaaaaaa; caso -c aaaaaaaaaaaaaaaaaa; caso 'aaaaaaaaaaaaaaa|b'; caso 'aaaaaaaaaaaaaaa[ab]'; caso -f aaaaaaaaaaaaaaaaa
caso -x aaaaaaaaaaaaaaaa; caso -i aaaaaaaaaaaaaaaaaa; caso -v -c aaaaaaaaaaaaaaaaa
# --- seleção no conjunto controlado
for base in "-l" "-a" "" "-c" "-d, -l" "-d ::" "-a -l" "-w -l" "-w -a" "-w"; do
  for pat in "" alpha Gamma gamma "^a" '.' 'é' 'bad' 'sh' 'sleep' 'python' 'worker' 'zomb' 'c.om' 'ok' '€' '\?' 'abcdefghijklmno' 'longprocess' 'x{5}' 'XXX' '^$'; do
    for mod in "" "-i" "-x" "-f" "-f -x" "-v" "-i -x" "-f -i"; do
      caso $base $mod $S ${pat:+"$pat"}
    done
  done
done
for pat in alpha sh "tab" "nl x" "tr$" "--flag" '\[zomb\]' 'defunct' 'y{4000}' 'é' $'\t' '\?ctl' 'fixture' "sp ace -c" 'sh$'; do
  caso -f -a $S "$pat"; caso -f -l $S "$pat"; caso -f -c $S "$pat"
done
caso -P $FP -l; caso -P $FP,1 -a; caso -P "$FP,,0" -c; caso -g $PG -l; caso -g $FS,$PG -c; caso -g 0 -c; caso -s 0 -c; caso $S -c
caso -t "$TTY" -l; caso -t "$TTY,tty1" -a; caso -t "/dev/$TTY" -c; caso -t "?" -c; caso -t pts/999 -c
caso -r Z -l $S; caso -r S -c $S; caso -r SZ -c $S; caso -r R -c $S; caso -r "" -c $S
caso --cgroup / -c $S; caso --cgroup /,/x -c $S; caso --cgroup /x -c
caso -n $S -l; caso -o $S -l; caso -n -l alpha; caso -o -a $S alpha; caso -n -w $S -l; caso -o -w -l $S; caso -n -c $S
caso -O 1 -c $S; caso -O 100000 -c $S; caso -O abc -c $S; caso -O -5 -c $S; caso -O 100000 -c
caso -F "$D/pidfile" -l; caso -F "$D/pidfile2" -l; caso -F "$D/pidfile3" -l; caso -F "$D/pidfile" -L -l; caso -F /dev/null -l
caso -F "$D" -l; caso -F "$D/pidfile" -l sleep; caso -F "$D/pidfile" -l -v $S
caso -H -l $S; caso -H --signal USR1 -l $S; caso -H --signal HUP -l $S; caso -H --signal 0 -c $S; caso -H --signal 64 -c $S
caso --ns $FP -c $S; caso --ns 0 -c; caso --ns -1 -c; caso --ns 0 -v -c $S; caso --ns 1 -c; caso --ns " 3x" -c; caso --ns $FP --nslist net,mnt -c $S; caso --ns 1 -c $S; caso --ns 999999 -c $S
caso -A -l $S; caso -v -l -x zzzzz; caso -v -c -x zzzzz; caso -l kthreadd; caso -a kthreadd; caso -f -x '\[kthreadd\]' -l
caso -c -w kthreadd; caso -l -x 'kworker/.*'; caso -c ''; caso -l ''; caso -u root -c; caso -U 0 -c sleep; caso -c -l -a sh
caso -- -l; caso -l -- alpha; caso $S -l alpha --; caso $S alpha -l; caso $S -d $'\n\n' alpha; caso $S -ld, alpha; caso $S -lad, alpha
caso --list-name $S alpha; caso --list-f $S alpha; caso --lightweight $S -c; caso --inverse -c $S alpha; caso --exact -c $S alph
echo "iguais: $ok  diferentes: $bad"
rm -rf "$OUT"
