#!/bin/bash
# chpst e os apelidos (envdir, setuidgid, softlimit, setlock...): mesma saída que o C?
# Uso: teste_chpst.sh DIR_BIN SAIDA
B=$1; OUT=$2
T=$(mktemp -d); E=$T/env; mkdir -p $E
printf 'bar  \n2a linha\n' > $E/FOO; : > $E/APAGA; printf 'a\0b\n' > $E/NUL; printf 'x' > $E/.oculto
export APAGA=existia
r() { echo "## $*"; "$@" 2>&1 | sed "s#$T#T#g"; echo "rc=${PIPESTATUS[0]}"; }
{
r $B/chpst -u nobody id
r $B/chpst -u nobody:nogroup id
r $B/chpst -u :65534:65534:100 id
r $B/chpst -u naoexiste id
r $B/chpst -U nobody sh -c 'echo UID=$UID GID=$GID'
r $B/chpst -e $E sh -c 'echo "FOO=[$FOO] APAGA=[${APAGA-unset}] NUL=[$NUL] OCULTO=[${.oculto-}]" 2>/dev/null || echo "FOO=[$FOO] APAGA=[${APAGA-unset}]"; printf "%s" "$NUL" | od -c | head -1'
r $B/chpst -b nomefalso sh -c 'echo $0'
r $B/chpst -n 7 sh -c 'cut -d" " -f19 /proc/$$/stat'
r $B/chpst -m 200000000 sh -c 'ulimit -v; ulimit -d; ulimit -s; ulimit -l'
r $B/chpst -o 50 -p 77 -f 1000 -c 0 sh -c 'ulimit -n; ulimit -u; ulimit -f; ulimit -c'
r $B/chpst -P sh -c 'ps -o sid=,pgid= -p $$ | awk "{print (\$1==$$ && \$2==$$) ? \"lider\" : \"nao\"}"'
r $B/chpst -0 sh -c 'cat /proc/self/fdinfo/0 >/dev/null 2>&1 && echo stdin-aberto || echo stdin-fechado'
r $B/chpst -/ / sh -c pwd
r $B/chpst -v true
( exec 9>$T/trava; flock 9; sleep 2 ) & sleep 0.3
r $B/chpst -L $T/trava echo pegou
r $B/chpst -l $T/trava echo pegou-depois-de-esperar
r $B/envdir $E sh -c 'echo "[$FOO]"'
r $B/setuidgid nobody id -u
r $B/softlimit -o 33 sh -c 'ulimit -n'
r $B/pgrphack sh -c 'ps -o sid= -p $$ | tr -d " " | grep -qx $$ && echo lider'
r $B/envuidgid nobody sh -c 'echo $UID:$GID'
r $B/chpst
r $B/chpst -x true
r $B/chpst naoexiste-prog
} > $OUT 2>&1
rm -rf $T
