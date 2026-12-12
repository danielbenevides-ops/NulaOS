#!/bin/bash
# compara /usr/bin/pwdx com /tmp/pwdx (Rust): stdout, stderr, juntos e código de saída
T=$(mktemp -d /tmp/pwdxt.XXXX); ok=0; bad=0
mkdir -p "$T/com espaço" "$T/$(printf 'nova\nlinha')" "$T/ação_ü" "$T/x"
L="$T/x"; for i in $(seq 1 60); do L="$L/diretorio_bem_comprido_$i"; done; mkdir -p "$L"
P=()
for d in "$T/com espaço" "$T/$(printf 'nova\nlinha')" "$T/ação_ü" "$L" /; do (cd "$d" && exec sleep 300) & P+=($!); done
(cd "$T/x" && exec sleep 300) & DEL=$!; sleep 0.2; rmdir "$T/x" 2>/dev/null
Z=$(bash -c 'sleep 0 & echo $!; sleep 1' & sleep 0.3); 
CASOS=("${P[0]}" "${P[1]}" "${P[2]}" "${P[3]}" "${P[4]}" "$$" "1" "2" "999999" "0" "-1" "abc" "1x" "/proc/${P[0]}" "/proc/self" "/proc/" "/proc/$$x"
 " ${P[0]}" "+${P[0]}" "${P[0]} ${P[1]}" "99999999999999999999" "9223372036854775807" "-V" "-h" "--help" "--version" "--vers" "--he" "-x" "" "--" "-- -1"
 "${P[0]} abc ${P[1]}" "999999 ${P[2]} 1" "${P[0]} -V" "${P[1]} -x" "$DEL" "/proc/0${P[0]}" "0${P[0]}" "${P[0]} ${P[0]} ${P[0]}" "--help=x" "-hV" "-Vh")
for c in "${CASOS[@]}"; do
  for modo in sep junto full; do
    case $modo in
      sep) a="$(/usr/bin/pwdx $c 2>/tmp/ea; echo rc=$?)$(cat /tmp/ea)"; b="$(/tmp/pwdx $c 2>/tmp/eb; echo rc=$?)$(cat /tmp/eb | sed 's|^/tmp/pwdx:|/usr/bin/pwdx:|')";;
      junto) a="$(/usr/bin/pwdx $c 2>&1 | cat; echo rc=${PIPESTATUS[0]})"; b="$(/tmp/pwdx $c 2>&1 | sed 's|^/tmp/pwdx:|/usr/bin/pwdx:|'; echo rc=${PIPESTATUS[0]})";;
      full) a="$(/usr/bin/pwdx $c 2>&1 >/dev/full; echo rc=$?)"; b="$(/tmp/pwdx $c 2>&1 >/dev/full | sed 's|^/tmp/pwdx:|/usr/bin/pwdx:|'; echo rc=${PIPESTATUS[0]})";;
    esac
    if [ "$a" == "$b" ]; then ok=$((ok+1)); else bad=$((bad+1)); echo "DIFERE caso='$c' modo=$modo"; diff <(echo "$a") <(echo "$b") | head -8; fi
  done
done
kill "${P[@]}" $DEL 2>/dev/null; wait 2>/dev/null; rm -rf "$T"
echo "iguais=$ok diferentes=$bad"
