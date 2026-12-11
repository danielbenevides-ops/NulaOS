#!/bin/bash
set -e
U=/home/user/build/integra/src/uutils
NB=/home/user/build/nula-build/target/release/nula-build
T=/home/user/build/pgo/treino.txt
CARGA='S=$NULA_BIN/sort; T=/home/user/build/pgo/treino.txt; $S $T >/dev/null; $S -n -k2 $T >/dev/null; $S -u $T >/dev/null; $S -r -t" " -k3,3 $T >/dev/null; $S -g -k4 $T >/dev/null'
cd $U
log() { echo "=== $(date +%T) $*"; }
log base;  CARGO_TARGET_DIR=/home/user/build/pgo/t-base cargo build --release -p uu_sort 2>&1 | tail -1
log nula;  CARGO_TARGET_DIR=/home/user/build/pgo/t-nula $NB -- -p uu_sort 2>&1 | tail -1
log pgo;   CARGO_TARGET_DIR=/home/user/build/pgo/t-pgo $NB --pgo "$CARGA" -- -p uu_sort 2>&1 | grep -E "nula-build|Finished|error" 
log bolt;  CARGO_TARGET_DIR=/home/user/build/pgo/t-bolt $NB --pgo "$CARGA" --bolt --bins sort -- -p uu_sort 2>&1 | grep -E "nula-build|Finished|error|BOLT-ERROR|BOLT-WARNING" | head -40
log fim
