#!/bin/bash
# Compara o dmesg do C (util-linux) com o nula-dmesg, byte a byte (saída, erros e código de saída).
# Uso: bash testes/compara.sh /usr/bin/dmesg /usr/lib/nula/util-linux/bin/dmesg
# Só lê: nunca usa -C, -c, -D, -E, -n (limpar buffer / mexer no console) nem -w/-W (ficam esperando).
# Precisa de root (ou kernel.dmesg_restrict=0) pros modos que leem /dev/kmsg e o syslog(2).
C=${1:?dmesg do C}; R=${2:?dmesg em Rust}
A=$(cd "$(dirname "$0")" && pwd)/arquivos
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
ok=0; ruim=0
# horário (-T, iso, ctime) depende de uma conta feita no instante da execução e varia ±2 µs;
# por isso os segundos e micros são mascarados nesses modos
norm() { sed -E 's/:[0-9]{2},[0-9]{6}\+/:SS,UUUUUU+/; s/:[0-9]{2} ([0-9]{4})\]/:SS \1]/; s/:[0-9]{2} ([0-9]{4}) </:SS \1 </'; }
um() {
	(exec -a dmesg "$C" "$@") >$W/c.out 2>$W/c.err </dev/null; ce=$?
	(exec -a dmesg "$R" "$@") >$W/r.out 2>$W/r.err </dev/null; re=$?
	case " $* " in *" -T "*|*iso*|*ctime*|*" -e "*|*reltime*|*-H*) norm <$W/c.out >$W/c.n; norm <$W/r.out >$W/r.n ;;
		*) cp $W/c.out $W/c.n; cp $W/r.out $W/r.n ;; esac
	if cmp -s $W/c.n $W/r.n && cmp -s $W/c.err $W/r.err && [ $ce = $re ]; then ok=$((ok+1))
	else ruim=$((ruim+1)); echo "DIFERENTE: dmesg $* (saída $ce/$re)"; diff $W/c.n $W/r.n | head -4; diff $W/c.err $W/r.err | head -3; fi
}
MODOS=( "" -x -r -t -d -e -T "--time-format iso" "--time-format ctime" "--time-format delta"
	"--time-format notime" "--time-format reltime" -L=always "-L=always -x -d" "-L=always -e" "-l err+"
	"-l +err" "-l warn,err" "-f user,daemon" "-f kern" -k -u -J "-J -x" "-J -l info" -p "-x -t" "-d -t"
	"--noescape" "--force-prefix" "--force-prefix -x" "-r -x" "-s 4096" "-H" )
# 1) buffer do kernel ao vivo (/dev/kmsg) e pelo syslog(2) (-S)
for m in "${MODOS[@]}"; do um $m; um -S $m; done
# 2) arquivos (-F), em dois locales
for L in C C.UTF-8; do for f in "$A"/*; do for m in "${MODOS[@]}"; do LANG=$L um -F "$f" $m; done; done; done
# 3) datas
for d in "--since -1h" "--until now" "--since today" "--since yesterday" "--until tomorrow" "--since 2000-01-01" "--since 20000101000000" "--since xyz"; do um -F "$A/t1" $d; done
# 4) erros e uso
for e in -h -z --x --x=3 --fo --foll=1 --h --no --nopager=1 -F "-F /nao/existe" "-F /tmp" -L -L=ALWAYS --color= "-l foo" "-l err,foo" "-f foo" "-f 12" "--time-format x" "-T -r" "-d -r" "-e -r" "-r -t" "-r -l err" "-x extra" "-s abc" "-s -5" "-s 4294967296" "--since 99:99"; do um $e; done
echo "iguais: $ok  diferentes: $ruim"
[ $ruim = 0 ]
