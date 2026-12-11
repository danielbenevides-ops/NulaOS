#!/bin/bash
# Benchmark GNU vs uutils (baseline) vs uutils (perfil Nula) com hyperfine.
set -e
F=/home/user/build/integra/data/text150.txt
BASE=/home/user/build/integra/target/uutils-base/release/coreutils
NULA=/home/user/build/integra/target/uutils-nula/release/coreutils
OUT=/home/user/build/integra/bench
export LC_ALL=C
for spec in "sort|$F|5" "wc|-l $F|10" "base64|$F|10" "sha256sum|$F|10" "cat|$F|10"; do
  IFS='|' read -r u args runs <<<"$spec"
  hyperfine --warmup 2 --runs "$runs" -N --output=pipe \
    --export-json "$OUT/$u.json" --export-markdown "$OUT/$u.md" \
    -n "GNU $u" "/usr/bin/$u $args" \
    -n "uutils-base $u" "$BASE $u $args" \
    -n "uutils-nula $u" "$NULA $u $args"
done
