#!/bin/bash
# Compila cada candidato 2x: perfil Nula (nula-env.sh) e baseline (cargo build --release puro).
# Codigo em /home/user/sub/<proj>, target em /home/user/sub/target/<proj>-{nula,base}.
# Uso: build_all.sh [nula|base] [proj...]
set -u
SUB=/home/user/sub
LOG=/mnt/project-files/nula-base-rust/substitutos/logs
modo=${1:-nula}; shift || true
projs=${*:-"findutils diffutils sed grep procps libbzip2-rs"}
for p in $projs; do
  (
    cd $SUB/$p || exit 1
    if [ "$modo" = nula ]; then
      source /mnt/project-files/nula-rust/perfil/nula-env.sh
      # ACHADO: o -flto=auto do CFLAGS faz o crate `cc` gerar objetos so com GIMPLE (LTO do GCC),
      # que o rust-lld (linker padrao do Rust 1.9x) nao entende -> "undefined symbol" (ex.: onig no findutils).
      # -ffat-lto-objects poe codigo de maquina junto e resolve sem perder o LTO do lado C.
      export CFLAGS="$CFLAGS -ffat-lto-objects"; export CXXFLAGS="$CFLAGS"
    fi
    export CARGO_TARGET_DIR=$SUB/target/$p-$modo
    extra=""
    case $p in
      libbzip2-rs) # staticlib pra linkar com version script/soname (igual zlib-rs)
        cmd="cargo rustc --release --manifest-path libbz2-rs-sys-cdylib/Cargo.toml --crate-type staticlib" ;;
      procps) cmd="cargo build --release" ;;  # tag 0.0.1 so tem pwdx free w watch pmap
      *) cmd="cargo build --release" ;;
    esac
    echo "== $p ($modo): $cmd"; start=$(date +%s)
    $cmd > $LOG/build-$p-$modo.log 2>&1; rc=$?
    echo "== $p ($modo) rc=$rc em $(( $(date +%s)-start ))s" | tee -a $LOG/build-$p-$modo.log
  )
done
