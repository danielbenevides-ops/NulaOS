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
  (cd /tmp && { [ -z "$XENV" ] || export "$XENV"; } && exec -a "${NOME:-pgrep}" "$b" "$@") <"${IN:-/dev/null}" >"$OUT/o" 2>"$OUT/e"; echo $? >"$OUT/rc"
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

# --- novidades do 4.0.6 (--env, -p, -Q, --quiet, pidfile novo, sinais novos)
env -i NULATESTE=sim NULA2=x /bin/sleep 100001 & EP=$!
printf 'sleep 1\n' > "$OUT/q1"; sleep 0.3
caso --env NULATESTE -l; caso --env NULATESTE=sim -l; caso --env NULATESTE=nao -c; caso --env NULATES -l; caso --env "NULA2=x,NULATESTE=nao" -l
caso --env "" -c; caso --env , -c; caso --env PATH -c $S; caso --env - -c; caso --env NULATESTE -v -c -P $$; caso --env=NULA2 -a
caso -p $EP -l; caso -p $EP,1 -a; caso -p abc -c; caso -p "" -c; caso --pid=$EP -Q -a; caso -p $EP -F "$D/pidfile"; caso -F "$D/pidfile" -p $EP
caso -p ,$EP -l; caso -p -$EP -c; caso -p +$EP -l; caso -p $EP -v -c $S
caso -Q -a $S; caso -Q -l $S; caso -Q $S; caso -Q -a -w $S; caso -Q -a $S sh; caso --shell-quote -a -f $S tab; caso -Q -l -w $S; caso -Q -a -f $S "sp ace"
caso -Q -a -x kthreadd; caso -Q -a -p 1,2,$EP; caso -Q -d: -a $S; caso -Q -c $S; caso -lQ $S; caso -aQ $S
caso --quiet $S; caso --quiet -l $S; caso --quiet -a $S; caso --quiet -c $S; caso --quiet $S zzzz; caso --quiet -v $S alpha; caso --qui $S
caso -i -i x; caso -i -c -i x; caso -ii x; caso --ignore-case -i x
caso --echo -c $S; caso --mrelease -c $S; caso --queue=7 -c $S; caso -q 1 x; caso -e x; caso -m x; caso --queue -c
caso --signal RTMAX-2 -H -c $S; caso --signal rtmin+40 -c x; caso --signal rtmin+30 -H -c $S; caso --signal SIGcld -H -c $S; caso --signal EXIT -c x
caso --signal NULL -c x; caso --signal 2147483648 -c x; caso --signal " +3" -H -c $S; caso --signal 0 -H -v -c $S; caso -H -v -l $S; caso -H -c
caso --signal RTMAX -H -c $S; caso --signal RTMAX-0 -c x; caso --signal RTMAX- -c x; caso --signal rtmin+ -c x; caso --signal RTMIN+1x -c x; caso --signal IO -H -l $S
caso --signal iot -c x; caso --signal sigpwr -H -c $S; caso --signal 99 -H -c $S; caso --signal 65 -H -c $S; caso --signal 64 -H -c $S
caso --ns 0 -r S -c $S; caso -r S --ns 0 -c $S; caso --ns 00 -c $S; caso --ns $$ --nslist uts,user -c $S; caso --ns $$ --nslist time -c $S
for f in "-5" "0" "  $FP" "$FP abc" "${FP}x" "99999999999999999999999" "" "+$FP" "$FP"$'\t'"x" "$FP" "-0"; do
  printf '%s\n' "$f" > "$OUT/pf"; caso -F "$OUT/pf" -l; caso -F "$OUT/pf" -c -v $S
done
printf '%s' "$FP" > "$OUT/pf"; caso -F "$OUT/pf" -l
head -c 300 /dev/zero | tr '\0' 1 > "$OUT/pf"; caso -F "$OUT/pf" -l
printf '%s\n' "$FP" > "$OUT/pf"; IN="$OUT/pf" caso -F - -l; IN="$OUT/pf" caso -F - -L -l; IN=/dev/null caso -F - -l; IN="$OUT/q1" caso -F - -c
caso -F /tmp -l; caso -F /proc/self/nada -l; caso -L -F /nao/existe; caso -F "" -l; caso --pidfile "$D/pidfile" --logpidfile -l
flock "$OUT/pf" sleep 30 & FL=$!; sleep 0.3; caso -L -F "$OUT/pf" -l; caso -F "$OUT/pf" -L -c; kill $FL 2>/dev/null
XENV=LIBPROC_HIDE_KERNEL=1 caso -c; XENV=LIBPROC_HIDE_KERNEL=1 caso -l kthreadd; XENV=LIBPROC_HIDE_KERNEL=1 caso -w -c; XENV=LIBPROC_HIDE_KERNEL= caso -l kworker
NOME=xpgrep caso -l $S; NOME=lt-pkill caso -h; NOME=lt-pidwait caso -h; NOME=pkill caso -h; NOME=pidwait caso --help; NOME=pkill caso -V
kill $EP 2>/dev/null
echo "iguais: $ok  diferentes: $bad"
rm -rf "$OUT"
