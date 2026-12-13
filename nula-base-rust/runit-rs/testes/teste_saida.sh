#!/bin/bash
# Saída com stdout/stderr cheios (/dev/full) ou fechados (>&-, 2>&-).
# Com panic=immediate-abort, um print! que falha vira SIGILL (rc=132) em vez de erro; aqui a
# gente compara código de saída e o texto do outro canal com o C.
# Uso (como root, dentro do rodar_em_ns.sh): teste_saida.sh DIR_BIN SAIDA
B=$1; OUT=$2; T=$(mktemp -d); exec >$OUT 2>&1
ulimit -c 0
export PATH=$B:$PATH
# serviço de pé, serviço parado (down) e um que não existe
mkdir -p $T/svc $T/parado $T/lg $T/lge $T/env $T/morto/supervise
mkfifo $T/morto/supervise/ok $T/morto/supervise/control   # serviço cujo runsv já saiu
printf '#!/bin/sh\nexec sleep 100000\n' > $T/svc/run; cp $T/svc/run $T/parado/run; touch $T/parado/down
chmod +x $T/svc/run $T/parado/run; echo 1 > $T/env/X
printf -- '-*\ne*\n' > $T/lge/config      # svlogd: toda linha vai pro stderr
mkdir -p $T/lgr; printf 's2048\nn2\n' > $T/lgr/config   # svlogd: gira e apaga
runsv $T/svc 2>/dev/null & R1=$!; runsv $T/parado 2>/dev/null & R2=$!
for i in $(seq 1 50); do [ -s $T/svc/supervise/pid ] && [ -e $T/parado/supervise/ok ] && break; sleep 0.1; done
sleep 1.2   # "run: ... (pid N) 1s"
norm() { sed -E "s#$T/##g; s#$B/##g; s/\(pid [0-9]+\)/(pid N)/g; s/ [0-9]+s/ Ns/g; s/@[0-9a-f]{24}/@TAI/g; s/^.*line [0-9]+: +[0-9]+ .*$/(aviso do bash)/" | grep -v '^(aviso do bash)$'; }
caso() { # nome, comando (sh -c), entrada opcional
  local n=$1 c=$2 in=${3:-/dev/null} m rc
  for m in normal out_full err_full out_closed err_closed; do
    : > $T/o; : > $T/e
    case $m in
      normal)     sh -c "$c" <$in >$T/o 2>$T/e; rc=$? ;;
      out_full)   sh -c "$c" <$in >/dev/full 2>$T/e; rc=$? ;;
      err_full)   sh -c "$c" <$in >$T/o 2>/dev/full; rc=$? ;;
      out_closed) sh -c "$c" <$in >&- 2>$T/e; rc=$? ;;
      err_closed) sh -c "$c" <$in >$T/o 2>&-; rc=$? ;;
    esac
    echo "[$n | $m] rc=$rc"
    [ -s $T/o ] && sed 's/^/  out: /' $T/o | norm
    [ -s $T/e ] && sed 's/^/  err: /' $T/e | norm
  done
}
printf 'linha um\nlinha dois\n' > $T/entrada
for i in $(seq 1 200); do echo "linha numero $i com um texto de tamanho medio pra girar"; done > $T/entrada2
cd $T
caso sv-status        "sv status $T/svc"
caso sv-status-2      "sv status $T/svc $T/parado $T/nada"
caso sv-status-svdir  "SVDIR=$T sv status svc"
caso sv-check         "sv check $T/svc"
caso sv-v-up          "sv -v -w 2 up $T/svc"
caso sv-down-nada     "sv -w 1 down $T/nada"
caso sv-uso           "sv"
caso sv-cmd-ruim      "sv qqq $T/svc"
caso sv-exit-morto    "sv exit $T/morto"
caso sv-down-morto    "sv down $T/morto"
caso sv-status-morto  "sv status $T/morto"
caso chpst-uso        "chpst"
caso chpst-user-ruim  "chpst -u naoexiste_xyz true"
caso chpst-env-ruim   "chpst -e $T/nada true"
caso chpst-ok         "chpst -e $T/env -n 1 true"
caso envdir-uso       "envdir"
caso setlock-uso      "setlock"
caso softlimit-uso    "softlimit"
caso setuidgid-uso    "setuidgid"
caso svlogd-uso       "svlogd"
caso svlogd-dir-ruim  "svlogd -tt $T/nada/x" $T/entrada
caso svlogd-v         "svlogd -v $T/lg" $T/entrada
caso svlogd-v-gira    "svlogd -v $T/lgr" $T/entrada2
caso svlogd-e         "svlogd $T/lge" $T/entrada
caso runsv-uso        "runsv"
caso runsv-dir-ruim   "runsv $T/nada"
caso runsvdir-uso     "runsvdir"
caso runsvchdir-uso   "runsvchdir"
caso utmpset-uso      "utmpset"
caso utmpset-ok       "utmpset -w pts/99"
caso halt-ruim        "halt -x"
caso runit-nao-pid1   "runit"
caso runit-init-uso   "runit-init"
caso vlogger-s        "vlogger -s -t teste" $T/entrada
sv exit $T/svc $T/parado >/dev/null 2>&1; wait $R1 $R2 2>/dev/null; pkill -x sleep 2>/dev/null
cd /; rm -rf $T
