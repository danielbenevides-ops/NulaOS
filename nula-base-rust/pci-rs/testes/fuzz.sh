#!/bin/bash
# Fuzz: N dumps aleatórios (8 dispositivos com capabilities montadas) contra o nula-lspci.
# Procura pane/travamento; com LSPCI_C, também compara com o C.
# Uso: bash testes/fuzz.sh LSPCI_RUST [N] [LSPCI_C]
R=${1:?lspci em Rust}; N=${2:-200}; C=${3:-}
T=$(cd "$(dirname "$0")" && pwd); W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
pane=0; igual=0; dif=0
for s in $(seq 1 $N); do
	python3 -I "$T/gen_fuzz.py" $s > $W/d
	timeout 10 "$R" -F $W/d -vvv >$W/r 2>&1; e=$?
	if [ $e -gt 1 ]; then pane=$((pane+1)); echo "semente $s: saída $e"; fi
	if [ -n "$C" ]; then
		timeout 10 "$C" -F $W/d -vvv >$W/c 2>&1
		if cmp -s $W/c $W/r; then igual=$((igual+1)); else dif=$((dif+1)); fi
	fi
done
echo "dumps: $N  panes: $pane  iguais ao C: $igual  diferentes: $dif"
