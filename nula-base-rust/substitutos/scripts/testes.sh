#!/bin/bash
# Roda a suite de testes de cada projeto (cargo test, perfil de teste padrao), como root.
set -u
SUB=/home/user/sub; LOG=/mnt/project-files/nula-base-rust/substitutos/logs
for p in ${*:-findutils diffutils sed grep procps libbzip2-rs}; do
  cd $SUB/$p
  export CARGO_TARGET_DIR=$SUB/target/$p-test
  case $p in
    libbzip2-rs) args="--workspace" ;;
    *) args="" ;;
  esac
  start=$(date +%s)
  cargo test $args --no-fail-fast > $LOG/test-$p.log 2>&1; rc=$?
  echo "== $p testes rc=$rc em $(( $(date +%s)-start ))s" | tee -a $LOG/test-$p.log
done
