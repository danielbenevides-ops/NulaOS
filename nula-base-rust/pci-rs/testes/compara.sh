#!/bin/bash
# Compara um lspci em C com o nula-lspci: mesma entrada, stdout + stderr + código de saída.
# Uso: bash testes/compara.sh LSPCI_C LSPCI_RUST [ARQ_PCI_IDS]
#   Ex. no Void:  bash testes/compara.sh /usr/bin/lspci /usr/lib/nula/pciutils/bin/lspci
# Roda os modos na máquina real e os dumps de testes/dumps (tirados do pciutils 3.14).
C=${1:?lspci em C}; R=${2:?lspci em Rust}; IDS=${3:-}
T=$(cd "$(dirname "$0")" && pwd); W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
I=(); [ -n "$IDS" ] && I=(-i "$IDS")
ok=0; ruim=0
um() {
	"$C" "${I[@]}" "$@" >$W/c.out 2>$W/c.err; ce=$?
	"$R" "${I[@]}" "$@" >$W/r.out 2>$W/r.err; re=$?
	if cmp -s $W/c.out $W/r.out && cmp -s $W/c.err $W/r.err && [ $ce = $re ]; then
		ok=$((ok+1)); echo "OK   $*"
	else
		ruim=$((ruim+1)); echo "DIFF $* (saída $ce/$re)"
		diff $W/c.out $W/r.out | head -${N:-10}; diff $W/c.err $W/r.err | head -4
	fi
}
for m in "" -n -nn -t -tv -tn -tvv -m -mm -mn -D -x -xxx -b -P -PP -M -v -vv -vvv -nvv -xxxv \
         "-vv -k" -k -tvvv -vmm -vvmm; do um $m; done
for f in "$T"/dumps/*; do for m in "" -v -vv -vvv -vvvnn; do um -F "$f" $m; done; done
echo "iguais: $ok  diferentes: $ruim"
