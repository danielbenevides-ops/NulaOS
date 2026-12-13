#!/bin/bash
# Compara free e uptime (C x Rust) com /proc/meminfo, /proc/uptime e /proc/loadavg falsos,
# montados só dentro de um namespace de montagem próprio (unshare -m). Uso:
#   compara-free.sh FREE_C UPTIME_C BIN_RUST N [UPTIME_RUST]
# (BIN_RUST roda como free e como uptime pelo nome; com UPTIME_RUST os casos do uptime vão pra ele,
#  pra testar os binários pequenos nula-free e nula-uptime)
C="$1"; UC="$2"; R="$3"; N="${4:-300}"; RU="${5:-$3}"
T=$(dirname "$0")
W=$(mktemp -d -p /dev/shm)
cp /proc/meminfo "$W/meminfo"; cp /proc/uptime "$W/uptime"; cp /proc/loadavg "$W/loadavg"
cat > "$W/run.sh" <<'IN'
W="$1"; C="$2"; UC="$3"; R="$4"; N="$5"; T="$6"; RU="$7"
mount --bind "$W/meminfo" /proc/meminfo || exit 9
mount --bind "$W/uptime" /proc/uptime || exit 9
mount --bind "$W/loadavg" /proc/loadavg || exit 9
ok=0; bad=0
cmp1() { # nome-C binC args
  local nm="$1" b="$2"; shift 2
  local i
  for i in 1 2 3; do
    (exec -a "$nm" "$b" "$@") >"$W/co" 2>"$W/ce"; echo $? >>"$W/co"
    local r="$R"; case "$nm" in *uptime*) r="$RU";; esac
    (exec -a "$nm" "$r" "$@") >"$W/ro" 2>"$W/re"; echo $? >>"$W/ro"
    if cmp -s "$W/co" "$W/ro" && cmp -s "$W/ce" "$W/re"; then ok=$((ok+1)); return; fi
  done
  bad=$((bad+1)); echo "DIFERENTE: $nm $* ($(head -c 60 /proc/meminfo | tr '\n' ' '))"
  diff "$W/co" "$W/ro" | head -6; diff "$W/ce" "$W/re" | head -4
}
OPTS=("" "-h" "-h --si" "--si" "-b" "-k" "-m" "-g" "--tebi" "--pebi" "--kilo" "--mega" "--giga" "--tera" "--peta"
      "-w" "-l" "-t" "-v" "-L" "-h -L" "-w -l -t -v" "-h -w -l -t -v" "-b -w -t -v" "-g --si -l" "--human --wide --total --committed --lohi")
for s in $(seq 1 "$N"); do
  python3 -I "$T/gen_meminfo.py" "$s" > "$W/meminfo.new"; cat "$W/meminfo.new" > "$W/meminfo"
  for o in "${OPTS[@]}"; do cmp1 free "$C" $o; done
done
# opções, erros e repetição
cp /proc/self/fd/0 /dev/null 2>/dev/null
python3 -I "$T/gen_meminfo.py" 7 > "$W/meminfo"
for a in "x" "-C" "--help" "--hel" "-b -k" "--kilo -m" "-c 0" "-c abc" "-c ''" "-c -3" "-c 2x" "-c 99999999999999999999" \
         "-s abc -c 1" "-s 0 -c 1" "-s '' -c 1" "-s 0.0000001 -c 1" "-s 1e3 -c 1" "-s .01 -c 2" "-s 0,01 -c 2" "-s - -c 1" \
         "-s 1.2.3 -c 1" "-s ' 0.01' -c 3" "-c 3 -s 0.01 -L" "-c 1 -L" "-c 2 -s 0.01 -h -w" "--count=2 --seconds=0.01" "--seconds" "--count" \
         "--line --si" "-s -1 -c 1" "-s +0.01 -c 2" "--peta --pebi" "-h -h" "--wid" "--l"; do
  eval "cmp1 free \"\$C\" $a"
done
cmp1 /usr/bin/free "$C" -c 0
# uptime: tempos de 0 s a 30 anos e cargas variadas
for up in 0.00 0.99 59.99 60.00 61.5 3599.9 3600.0 3660.0 86399.0 86400.0 90061.5 172800.0 604800.0 694861.0 \
          31535999.0 31536000.0 315360000.0 400000000.0 999999999.99 2147483647.0 12345.67; do
  for la in "0.00 0.00 0.00" "1.00 2.50 10.00" "0.005 0.015 0.025" "123.45 99.99 1000.00"; do
    echo "$up 1.00" > "$W/uptime"; echo "$la 1/100 123" > "$W/loadavg"
    cmp1 uptime "$UC"; cmp1 uptime "$UC" -p
    TZ=America/Sao_Paulo cmp1 uptime "$UC"
  done
  cmp1 uptime "$UC" -s
done
for a in "x" "-z" "-h" "--help" "-V" "-ps" "-sp" "-s x" "-s -z" "-p x" "--pretty" "--since" "--pr" "--s" "-p -p"; do
  eval "cmp1 uptime \"\$UC\" $a"
done
# 4.0.6: -r/--raw, -c/--container, PROCPS_CONTAINER, e /proc/uptime e /proc/loadavg estranhos
for up in 0.00 60.5 120.0 3600.5 7200.0 86400.5 90000.0 1500000000.0 3000000000.0 -5.0 1e3 0x10 "  42.5   7"; do
  echo "$up 1.00" > "$W/uptime"; echo "1.00 2.50 10.00 1/100 123" > "$W/loadavg"
  for a in "" "-p" "-r" "--raw" "-r x" "-c" "-c -p" "--container --pretty" "-pc" "-cs" "-rc" "-p -r" "x -r" "--ra" "--c" "--co"; do
    eval "cmp1 uptime \"\$UC\" $a"
  done
  PROCPS_CONTAINER=1 cmp1 uptime "$UC"; PROCPS_CONTAINER= cmp1 uptime "$UC" -p; PROCPS_CONTAINER=1 cmp1 uptime "$UC" -r
done
for uf in "abc" "" "5" "1e3 2" "5 x" "nan 1" "inf 1"; do
  for lf in "1 2 3" "" "5" "abc" "1e300 1 1" "1 2" "nan inf -inf" "99999999999999999999 1 1"; do
    printf '%s\n' "$uf" > "$W/uptime"; printf '%s\n' "$lf" > "$W/loadavg"
    for a in "" "-p" "-r" "-s" "-c" "-c -s" "-ps"; do
      for L in C C.UTF-8; do LC_ALL=$L eval "cmp1 uptime \"\$UC\" $a"; done
    done
  done
done
echo "iguais: $ok  diferentes: $bad"
IN
unshare -m bash "$W/run.sh" "$W" "$C" "$UC" "$R" "$N" "$T" "$RU"
rm -rf "$W"
