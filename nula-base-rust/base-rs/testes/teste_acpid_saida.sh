#!/bin/bash
# uso: teste_acpid_saida.sh <pasta do acpid C> <pasta do acpi_listen C> <pasta do Rust>
# opções simples com stdout/stderr normais, cheios (/dev/full), fechados e jogados fora.
CS=$1; CB=$2; RS=$3; ok=0; tot=0
for m in "" ">/dev/full" "2>/dev/full" ">&-" "2>&-" "2>/dev/null" ">/dev/null"; do
 for a in "-v" "-h" "-x" "--foo" "-c" "--version"; do
  for pr in acpid acpi_listen; do d=$CS; [ $pr = acpi_listen ] && d=$CB
   c=$(eval "$d/$pr $a $m" 2>&1; echo rc=$?); r=$(eval "$RS/$pr $a $m" 2>&1; echo rc=$?); tot=$((tot+1))
   [ "$(echo "$c"|sed "s#$d/##g")" = "$(echo "$r"|sed "s#$RS/##g")" ] && ok=$((ok+1)) || echo "DIF $pr $a $m"
  done; done; done; echo "iguais: $ok/$tot"
