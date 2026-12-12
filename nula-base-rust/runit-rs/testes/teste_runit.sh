#!/bin/bash
# runit como PID 1 dentro de um namespace de PID (o "desligar" do kernel vira um sinal no init).
# Uso: teste_runit.sh BIN_RUNIT SAIDA
RUNIT=$1; OUT=$2
INIT=/home/user/w/t/rs/bin/runit-init
mkdir -p /etc/runit
cenario() { # nome, conteúdo do 1, do 2, do 3, extra
  local nome=$1; T=$(mktemp -d); E=$T/etc; mkdir -p $E; L=$T/log
  printf '#!/bin/sh\n%s\n' "$2" > $E/1; printf '#!/bin/sh\n%s\n' "$3" > $E/2; printf '#!/bin/sh\n%s\n' "$4" > $E/3
  printf '#!/bin/sh\necho ctrlaltdel >> %s\n%s 0\n' "$L" "$INIT" > $E/ctrlaltdel
  chmod +x $E/1 $E/2 $E/3 $E/ctrlaltdel
  [ -n "$5" ] && eval "$5"
  export L INIT
  timeout 30 unshare --pid --fork --mount --mount-proc sh -c "mount --bind $E /etc/runit && exec $RUNIT" > $T/console 2>&1
  local rc=$?
  echo "## $nome"; cat $L 2>/dev/null; echo "saída do unshare=$rc"
  sed -E 's/\$Id[^$]*\$/ID/' $T/console | grep -v '^$' | sed 's/^/  console: /'
  rm -rf $T
}
{
cenario normal 'echo 1 >> $L' 'echo 2 >> $L; (sleep 1; $INIT 0) & exec sleep 100' 'echo 3 >> $L'
cenario reboot 'echo 1 >> $L' 'echo 2 >> $L; (sleep 1; $INIT 6) & exec sleep 100' 'echo 3 >> $L'
cenario estagio1-100 'echo 1 >> $L; exit 100' 'echo 2 >> $L' 'echo 3 >> $L'
cenario estagio2-crash 'echo 1 >> $L' 'echo 2 >> $L; n=$(cat /tmp/runit-n 2>/dev/null || echo 0); echo $((n+1)) > /tmp/runit-n; [ $n -lt 1 ] && exit 111; (sleep 1; $INIT 0) & exec sleep 100' 'echo 3 >> $L; rm -f /tmp/runit-n'
cenario ctrlaltdel 'echo 1 >> $L' 'echo 2 >> $L; (sleep 1; kill -INT 1) & exec sleep 100' 'echo 3 >> $L'
cenario orfaos 'echo 1 >> $L' 'echo 2 >> $L; for i in 1 2 3 4 5; do sh -c "sleep 0.2 &"; done; sleep 1.5; echo "zumbis=$(grep -l "^State:.*Z" /proc/[0-9]*/status 2>/dev/null | wc -l)" >> $L; $INIT 0; exec sleep 100' 'echo 3 >> $L'
cenario stopit-ignorado 'echo 1 >> $L' 'echo 2 >> $L; (sleep 0.5; kill -CONT 1; sleep 1; echo ainda-no-2 >> $L; $INIT 0) & exec sleep 100' 'echo 3 >> $L'
} > $OUT 2>&1
