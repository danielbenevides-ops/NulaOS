#!/bin/bash
# build2.sh <recon> <out> <tgt> <modo: fixo|enxuto> <mimalloc: on|off>
R=$1; OUT=$2; T=$3; MODO=$4; MI=$5; NB=/home/user/w/tgt-nb/release/nula-build; mkdir -p $OUT
for d in $R/xbps-*/rust_faithful; do
  n=$(basename $(dirname $d)); F=()
  if [ "$MI" = off ]; then F=(--no-default-features); [ $n = xbps-rindex ] && F+=(--features use-xbps-ffi); fi
  E=(); [ $MODO = enxuto ] && E=(--enxuto)
  ( cd $d && CARGO_TARGET_DIR=$T/$n $NB "${E[@]}" -- -q "${F[@]}" 2>&1 | grep -E "^error|falhou" | head -3 )
  rd=$T/$n/release; [ $MODO = enxuto ] && rd=$T/$n/x86_64-unknown-linux-gnu/release
  for b in $rd/xbps-*; do [ -f "$b" ] && [ -x "$b" ] && cp "$b" $OUT/; done
done
echo "$OUT: $(ls $OUT | wc -l) binários"
