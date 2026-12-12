#!/bin/bash
# Compara configurações de memória e matadores de OOM com o nula-bench.
# Uso (root): rodar-memoria.sh SAIDA.jsonl REPETICOES "mems" "matadores" "cenarios"
#   mems: nada zram zswap zramdisco zswapgrande
#     zramdisco   = zram + swapfile do tamanho da RAM atrás (o que o `nula-sb hibernacao` deixa ligado)
#     zswapgrande = zswap + swapfile do tamanho da RAM (o mesmo swapfile serviria pra hibernar)
#    matadores: kernel earlyoom nula-oom    cenarios: aperto vazamento
# Escala pensada pra 16 GB de RAM (com ~14 GB de limite útil na nuvem).
set -u
B=${NULA_BENCH:-nula-bench}
OOM=${NULA_OOM:-nula-oom}
SAIDA=$1; REP=${2:-3}; MEMS=${3:-"zram zswap"}; MATS=${4:-"kernel earlyoom nula-oom"}; CENS=${5:-"aperto vazamento"}
LIM=${LIMIAR:-15}          # % de RAM disponível e de swap livre pros dois matadores
SWAPFILE=${SWAPFILE:-/var/nula-swapfile}
SWAPGRANDE=${SWAPGRANDE:-/var/nula-swapfile-grande}
TOTAL_K=$(awk '/^MemTotal:/{print $2}' /proc/meminfo)
METADE_K=$((TOTAL_K / 2))

limpa_mem() {
	swapoff -a 2>/dev/null
	echo N > /sys/module/zswap/parameters/enabled
	[ -e /sys/block/zram0 ] && echo 1 > /sys/block/zram0/reset
	sync; echo 3 > /proc/sys/vm/drop_caches
}
ajustes_comuns() {   # os mesmos do nula-tune
	sysctl -q vm.page-cluster=0 vm.watermark_boost_factor=0 vm.watermark_scale_factor=125
}
cfg_nada()  { limpa_mem; sysctl -q vm.swappiness=60; ajustes_comuns; }
cfg_zram()  {
	limpa_mem
	echo "${ZRAM_ALG:-lz4}" > /sys/block/zram0/comp_algorithm
	echo "${METADE_K}K" > /sys/block/zram0/disksize
	mkswap /dev/zram0 >/dev/null && swapon -p 100 /dev/zram0
	sysctl -q vm.swappiness=180; ajustes_comuns
}
cfg_zramdisco() {
	cfg_zram
	grande
	swapon -p -2 "$SWAPGRANDE"
}
grande() {
	if [ ! -e "$SWAPGRANDE" ]; then
		fallocate -l "${TOTAL_K}K" "$SWAPGRANDE" && chmod 600 "$SWAPGRANDE" && mkswap "$SWAPGRANDE" >/dev/null
	fi
}
cfg_zswapgrande() {
	SWAPFILE_ORIG=$SWAPFILE; grande; SWAPFILE=$SWAPGRANDE; cfg_zswap; SWAPFILE=$SWAPFILE_ORIG
}
cfg_zswap() {
	limpa_mem
	if [ ! -e "$SWAPFILE" ]; then
		fallocate -l "${METADE_K}K" "$SWAPFILE" && chmod 600 "$SWAPFILE" && mkswap "$SWAPFILE" >/dev/null
	fi
	echo "${ZSWAP_ALG:-lz4}" > /sys/module/zswap/parameters/compressor
	echo "${ZSWAP_POOL:-20}" > /sys/module/zswap/parameters/max_pool_percent
	echo Y > /sys/module/zswap/parameters/shrinker_enabled
	echo Y > /sys/module/zswap/parameters/enabled
	swapon "$SWAPFILE"
	sysctl -q vm.swappiness=${ZSWAP_SWAPPINESS:-100}; ajustes_comuns
}
sobe_matador() {
	case $1 in
		kernel) MPID= ;;
		earlyoom) earlyoom -m "$LIM" -s "$LIM" -r 0 >>/tmp/matador-earlyoom.log 2>&1 & MPID=$! ;;
		nula-oom) "$OOM" -m "$LIM" -s "$LIM" >>/tmp/matador-nula-oom.log 2>&1 & MPID=$! ;;
		nula-oom-antigo) nula-oom-antigo -m "$LIM" -s "$LIM" >>/tmp/matador-antigo.log 2>&1 & MPID=$! ;;
	esac
	sleep 1
}
desce_matador() { [ -n "${MPID:-}" ] && kill "$MPID" 2>/dev/null && wait "$MPID" 2>/dev/null; MPID=; }

limpa_restos() {   # filhos de uma rodada que abortou continuariam comendo memória
	pkill -f "nula-bench _" 2>/dev/null; sleep 1
	pkill -9 -f "nula-bench _" 2>/dev/null
	rm -rf /dev/shm/nula-bench-* 2>/dev/null
}

for r in $(seq 1 "$REP"); do
for cen in $CENS; do
for mem in $MEMS; do
for mat in $MATS; do
	limpa_restos
	cfg_$mem
	sobe_matador "$mat"
	if [ "$cen" = aperto ]; then
		ARGS="--jogo ${JOGO:-4096} --fundo ${FUNDO_APERTO:-12288} --apps 3 --duracao ${DURACAO:-45}"
	else
		ARGS="--jogo ${JOGO:-4096} --fundo ${FUNDO_VAZ:-6144} --apps 3 --comilao ${TAXA:-400} --limite ${LIMITE:-150}"
	fi
	echo "== rep $r  $cen  $mem  $mat" >&2
	"$B" pressao $ARGS --limiar-mem "$LIM" --limiar-swap "$LIM" --rotulo "$mem + $mat" --saida "$SAIDA" >/dev/null 2>>/tmp/nula-bench.err
	echo "   rc=$? $(tail -1 "$SAIDA" | python3 -c 'import sys,json;d=json.loads(sys.stdin.read());print("q99",d["quadro_p99_ms"],"max",d["quadro_max_ms"],"abrir99",d["abrir_p99_ms"],"pico",d["comilao_pico_mib"],"reacao",d["reacao_ms"],"mortes",[m["quem"] for m in d["mortes"]],"trav",d["travou"],"taxa",d["taxa_compressao"])' 2>/dev/null)" >&2
	desce_matador
done; done; done; done
limpa_mem
