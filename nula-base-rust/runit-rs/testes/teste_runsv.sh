#!/bin/bash
# Teste do runsv + sv: roda o mesmo roteiro com a implementação C e a Rust.
# Uso: teste_runsv.sh DIR_BIN_RUNSV DIR_BIN_SV SAIDA
# Imprime uma linha por passo, com pid e segundos normalizados, pra dar diff entre C e Rust.
RUNSV_BIN=$1; SV_BIN=$2; OUT=$3
T=$(mktemp -d); S=$T/svc
mkdir -p $S/log $S/control
cat > $S/run <<'EOF'
#!/bin/sh
echo "run args=$# pid=$$ sid=$(cut -d' ' -f6 /proc/$$/stat)"
trap 'echo got-HUP' HUP
trap 'echo got-USR1' USR1
trap 'echo got-TERM; exit 7' TERM
while :; do sleep 0.1; done
EOF
cat > $S/finish <<'EOF'
#!/bin/sh
echo "finish $1 $2"
EOF
cat > $S/log/run <<'EOF'
#!/bin/sh
exec cat > ../logfile
EOF
chmod +x $S/run $S/finish $S/log/run
norm() { sed -E 's/\(pid [0-9]+\)/(pid N)/g; s/ [0-9]+s/ Ns/g; s/pid=[0-9]+/pid=N/; s/sid=[0-9]+/sid=N/' ; }
sv() { (cd $T && $SV_BIN/sv "$@" 2>&1) | sed "s#$T/##g" | norm; }
step() { echo "## $*"; }
waitlog() { for i in $(seq 1 50); do grep -q -- "$1" $S/logfile 2>/dev/null && return 0; sleep 0.1; done; echo "TIMEOUT esperando '$1'"; }
{
step inicio; $RUNSV_BIN/runsv $S 2>$T/runsv.err & RP=$!
sleep 0.6; waitlog "run args=0"
sv status ./svc; echo "stat=$(cat $S/supervise/stat) logstat=$(cat $S/log/supervise/stat)"
[ -s $S/supervise/pid ] && echo "pidfile ok"
step hup; sv hup ./svc; waitlog got-HUP; echo ok
step usr1; sv 1 ./svc; waitlog got-USR1; echo ok
step pause; sv pause ./svc; sleep 0.3; sv status ./svc; grep State: /proc/$(cat $S/supervise/pid)/status | awk '{print $2}'
step cont; sv cont ./svc; sleep 0.3; sv status ./svc
step down; sv -w 5 down ./svc; waitlog "finish 7 0"; sv status ./svc; echo "stat=$(cat $S/supervise/stat)"
step up; sv -w 5 up ./svc; sv status ./svc
step kill; sv k ./svc; waitlog "finish -1 9"; sleep 1.3; sv status ./svc
step restart; sv -w 5 restart ./svc
step once; sv -w 5 down ./svc >/dev/null; sv once ./svc; sleep 0.5; sv status ./svc
step custom-t; sv -w 5 down ./svc >/dev/null; printf '#!/bin/sh\necho custom-t\nexit 1\n' > $S/control/t; chmod +x $S/control/t; sv -w 5 up ./svc >/dev/null; sv down ./svc; waitlog custom-t; sleep 0.5; sv status ./svc; rm $S/control/t
step normalmente-down; touch $S/down; sv status ./svc; sv -w 5 up ./svc; rm $S/down
step check; printf '#!/bin/sh\nexit 0\n' > $S/check; chmod +x $S/check; sv check ./svc; rm $S/check
step lock-duplo; $RUNSV_BIN/runsv $S 2>&1 | sed "s#$T/##g" ; echo "rc=$?"
step status-sem-runsv; mkdir -p $T/nada; sv status ./nada; echo "rc=$?"
step dir-inexistente; sv status ./naoexiste; echo "rc=$?"
step exit; sv -w 5 exit ./svc; sleep 0.5; kill -0 $RP 2>/dev/null && echo "runsv ainda vivo" || echo "runsv saiu"; wait $RP; echo "runsv rc=$?"
step log; norm < $S/logfile
step stderr-runsv; sed "s#$T/##g" $T/runsv.err
} > $OUT 2>&1
rm -rf $T
