#!/bin/sh
# Regenera o programa eBPF embutido no binário (src/bpf.rs usa include_bytes!).
# Precisa de clang com alvo bpf (no Void: xbps-install clang). Rode depois de mexer no .c
# e confira com `cargo test` (o teste confere se o .o tem todos os programas e mapas).
# Com clang 18 o .o sai igual byte a byte (conferido com cmp), então dá pra checar se o
# .o do repo bate com o .c: ./gerar.sh && git diff --stat engasgo.bpf.o
set -e
cd "$(dirname "$0")"
clang -target bpf -mcpu=v3 -O2 -c engasgo.bpf.c -o engasgo.bpf.o
ls -l engasgo.bpf.o
