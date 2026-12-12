#!/bin/bash
# Harness de comparacao de SAIDA: roda cada caso com o GNU e com o Rust, compara stdout e codigo de saida.
# Uso: compara.sh <arquivo-de-casos> <GNU> <RUST> <saida.tsv>
# Arquivo de casos: uma linha por caso, "rotulo<TAB>comando", com @B@ no lugar do binario.
# Se o rotulo terminar com ~sort, o stdout e ordenado antes de comparar (ordem do readdir/paralelismo).
# stderr NAO conta pra "igual" (mensagens de erro mudam de texto), mas fica salvo pra consulta.
CASOS=$1; GNU=$2; RUST=$3; OUT=$4
W=$(mktemp -d); export LC_ALL=${LC_ALL:-C}
cd /home/user/sub/data
ok=0; dif=0
printf 'caso\tresultado\trc_gnu\trc_rust\tdetalhe\n' > "$OUT"
while IFS=$'\t' read -r rot cmd; do
  [ -z "$rot" ] && continue; case $rot in \#*) continue;; esac
  for lado in gnu rust; do
    [ $lado = gnu ] && b=$GNU || b=$RUST
    c=${cmd//@B@/$b}
    [ -n "${PREP:-}" ] && eval "$PREP"
    timeout 120 bash -c "$c" > $W/$lado.out 2> $W/$lado.err; echo $? > $W/$lado.rc
    [ -n "${POS:-}" ] && eval "$POS" >> $W/$lado.out
  done
  if [[ $rot == *~sort ]]; then sort -o $W/gnu.out $W/gnu.out; sort -o $W/rust.out $W/rust.out; fi
  rg=$(cat $W/gnu.rc); rr=$(cat $W/rust.rc)
  if cmp -s $W/gnu.out $W/rust.out && [ "$rg" = "$rr" ]; then
    r=IGUAL; ok=$((ok+1)); det=""
  else
    r=DIFERENTE; dif=$((dif+1))
    det=$(diff $W/gnu.out $W/rust.out 2>/dev/null | head -4 | tr '\t\n' '  ' | cut -c1-220)
    [ "$rg" != "$rr" ] && det="rc difere; $det; err_rust: $(head -c 150 $W/rust.err | tr '\n' ' ')"
  fi
  printf '%s\t%s\t%s\t%s\t%s\n' "$rot" "$r" "$rg" "$rr" "$det" >> "$OUT"
done < "$CASOS"
echo "TOTAL igual=$ok diferente=$dif" | tee -a "$OUT"
rm -rf $W
