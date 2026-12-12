#!/bin/bash
# uso: teste_acpid_input.sh <acpid>   camada de input simulada: FIFO no lugar de /dev/input/eventN
A=$1; trap "" PIPE
D=$(mktemp -d); cd $D; mkdir ev inp
printf 'event=.*\naction=echo "[%%e]" >> %s/out\n' $D > ev/tudo
mkfifo inp/event0
(sleep 20 > inp/event0 &)
NULA_ACPID_INPUT_DIR=$D/inp "$A" -f -d -l -c ev -S -t > log 2>&1 & AP=$!; sleep 0.5
python3 - inp/event0 <<'PY'
import struct, sys, time
f = open(sys.argv[1], 'wb', buffering=0)
def ev(t, c, v): f.write(struct.pack('qqHHi', 0, 0, t, c, v))
ev(1, 116, 1)   # power
ev(1, 116, 0)   # soltar: não está na tabela
ev(0, 0, 0)     # SYN
ev(5, 0, 1)     # tampa fechada
ev(5, 0, 0)     # tampa aberta
ev(1, 113, 2)   # mute repetido: -t ignora
ev(1, 115, 2)   # volume repetido
time.sleep(0.5)
PY
# dispositivo novo aparece (inotify)
mkfifo inp/event1; (sleep 20 > inp/event1 &); sleep 0.5
python3 -c "import struct;open('inp/event1','wb').write(struct.pack('qqHHi',0,0,1,212,1))"; sleep 0.5
kill -TERM $AP; sleep 0.3
sed -E "s#$D#D#g; s/fd [0-9]+/fd N/; s/inotify (fd|wd): [0-9]+/inotify \1: N/" log; echo ---; cat out
pkill -f "sleep 20"; cd /; rm -rf "$D"
