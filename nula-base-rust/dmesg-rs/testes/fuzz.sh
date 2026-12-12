#!/bin/bash
# Compara C e Rust em arquivos aleatórios (dmesg -F). Uso: bash testes/fuzz.sh DMESG_C DMESG_RUST [quantos]
C=${1:?}; R=${2:?}; N=${3:-300}; T=$(dirname "$0"); W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
python3 -I "$T/gen_fuzz.py" "$W/fz" "$N"
ok=0; ruim=0
for f in "$W"/fz/*; do for m in "-t" "-x -t" "-J" "-r" "-L=always -t -x" "-l err+ -t" "-d" "--noescape -t"; do for L in C C.UTF-8; do
	a=$(LANG=$L timeout 5 bash -c 'exec -a dmesg "$0" "$@"' "$C" -F "$f" $m 2>&1; echo "rc=$?")
	b=$(LANG=$L timeout 5 bash -c 'exec -a dmesg "$0" "$@"' "$R" -F "$f" $m 2>&1; echo "rc=$?")
	if [ "$a" = "$b" ]; then ok=$((ok+1)); else ruim=$((ruim+1)); echo "DIFERENTE: $(basename $f) $m $L"; fi
done; done; done
echo "iguais: $ok  diferentes: $ruim"
