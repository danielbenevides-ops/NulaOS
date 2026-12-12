#!/bin/bash
# halt/reboot/poweroff (registros wtmp/utmp e reboot forçado), vlogger (syslog) e pause.
# Uso: teste_voidtools.sh DIR_BIN SAIDA
B=$1; OUT=$2; T=$(mktemp -d)
{
echo "## halt -w e -B (wtmp/utmp, sem o carimbo de hora)"
: > $T/wtmp; : > $T/utmp
unshare -m sh -c "touch /var/log/wtmp /run/utmp; mount --bind $T/wtmp /var/log/wtmp && mount --bind $T/utmp /run/utmp && $B/halt -w && $B/reboot -B"
for f in wtmp utmp; do echo "$f: $(stat -c %s $T/$f) bytes"; python3 -I -c "
import sys; d=open(sys.argv[1],'rb').read()
for i in range(0,len(d),384):
  r=bytearray(d[i:i+384]); r[340:348]=b'\0'*8; print(r.hex()[:120], r[76:108].rstrip(b'\0'))" $T/$f; done
echo "## reboot -f dentro de um namespace de PID"
unshare --pid --fork sh -c "$B/reboot -f -n -d; sleep 5"; echo "rc=$?"
echo "## poweroff sem runit-init"
$B/poweroff -n -d 2>&1 | sed 's/^[^:]*poweroff/poweroff/'; echo "rc=${PIPESTATUS[0]}"
echo "## halt com opção errada"
$B/halt -z 2>&1 | sed 's/^[^:]*halt/halt/'; echo "rc=${PIPESTATUS[0]}"
echo "## pause: TERM faz sair com 0, HUP é ignorado"
$B/pause & P=$!; sleep 0.3; kill -HUP $P; sleep 0.3; kill -0 $P && echo "vivo depois do HUP"; kill -TERM $P; wait $P; echo "rc=$?"
echo "## vlogger"
rm -f /dev/log
python3 -I -c "
import socket,sys
s=socket.socket(socket.AF_UNIX,socket.SOCK_DGRAM); s.bind('/dev/log'); s.settimeout(3)
f=open(sys.argv[1],'w')
try:
  while True: f.write(s.recv(4096).decode(errors='replace')+'\n'); f.flush()
except Exception: pass" $T/syslog &
LP=$!; sleep 0.5
$B/vlogger -t tagA -p daemon.err "duas palavras" e mais
printf 'linha1\nlinha2\n' | $B/vlogger -t tagB -p local3.info
$B/vlogger -i -t tagC -p kern.warn com-pid
python3 -I -c "print('x'*1500)" | $B/vlogger -t longa
mkdir -p $T/svc/meuservico/log; (cd $T/svc/meuservico/log && echo via-run | $B/vlogger 2>/dev/null; cp $B/vlogger ./run 2>/dev/null; echo via-run | ./run)
$B/logger -t comologger "via logger"
$B/vlogger -q 2>&1 | sed 's/^/  erro: /'
sleep 0.5; kill $LP 2>/dev/null; wait $LP 2>/dev/null
sed -E 's/^(<[0-9]+>)[A-Z][a-z]{2} [ 0-9]{2} [0-9:]{8} /\1DATA /; s/\[[0-9]+\]/[PID]/' $T/syslog | awk '{ if (length($0)>80) print substr($0,1,60) "...(" length($0) " chars)"; else print }'
rm -f /dev/log
} > $OUT 2>&1
rm -rf $T
