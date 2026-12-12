#!/bin/bash
# Compara o tempo de compilação de shaders pra RX 580 entre builds do RADV, alternando a ordem.
# Uso: comparar.sh LISTA REPETICOES RODADAS nome1=lib1.so nome2=lib2.so ...
set -u
LISTA=$1 REP=$2 ROD=$3; shift 3
BIN=${RADV_COMPILA:-radv-compila}; TMP=$(mktemp -d)
export RADV_FORCE_FAMILY=polaris10 MESA_SHADER_CACHE_DISABLE=true RADV_DEBUG=nocache
for kv in "$@"; do n=${kv%%=*} so=${kv#*=}
  printf '{"file_format_version":"1.0.1","ICD":{"library_path":"%s","api_version":"1.4.0"}}\n' "$so" > "$TMP/$n.json"; done
for r in $(seq "$REP"); do
  for kv in "$@"; do n=${kv%%=*}
    t=$(VK_DRIVER_FILES="$TMP/$n.json" taskset -c 1 "$BIN" "$LISTA" "$ROD" 2>/dev/null | awk '/^TOTAL/{print $2}')
    echo "$r $n $t"; done
done | tee "$TMP/res"
echo "--- mediana do total (us) por build"
for kv in "$@"; do n=${kv%%=*}; awk -v n="$n" '$2==n{print $3}' "$TMP/res" | sort -n | awk -v n="$n" '{a[NR]=$1} END{printf "%-8s %8d  (min %d, max %d, %d medidas)\n", n, a[int((NR+1)/2)], a[1], a[NR], NR}'; done
