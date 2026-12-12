#!/bin/bash
# uso: teste_acpid.sh <acpid> <acpi_listen>   eventos por FIFO (-e), regras, socket, lockfile, SIGHUP
A=$1; L=$2
trap "" PIPE
D=$(mktemp -d); cd $D; mkdir ev
cat > ev/power <<'R'
# comentario
event=button/power.*
action=/bin/echo "POWER %e" >> OUT
R
cat > ev/lid <<'R'
  event=button/lid LID (open|close)
action=/bin/sh -c 'echo LID "$1" >> OUT; exit 3' x %e
R
printf 'event=video/.*\naction=<drop>\n' > ev/drop
printf 'event=x\n' > ev/incompleto; printf 'x\n' > ev/bad.name; printf 'foo=bar\nevent=^jack/[[:alpha:]]+ \naction=echo "J %%e %%%% %%q" >> OUT\n' > ev/opt
printf 'event=^fim\naction=kill -TERM $PPID; sleep 0.2; echo sobreviveu >> OUT\n' > ev/sinal
sed -i "s#OUT#$D/out#" ev/*
mkfifo fifo
norm(){ sed -E "s#$A#acpid#g; s#$D#D#g; s/connected from [0-9]+\[/connected from P[/; s/client [0-9]+\[/client P[/; /END HANDLER MESSAGES/d"; }
(sleep 30 > fifo &)
"$A" -f -d -d -l -e fifo -c ev -s $D/sock -L $D/lock > log 2>&1 & AP=$!
for k in 1 2 3 4 5 6 7 8 9 10; do [ -S sock ] && break; sleep 0.1; done
"$L" -s $D/sock -c 4 > lst 2>&1 & LP=$!; sleep 0.3
exec 7>fifo
for e in "button/power PBTN 00000080 00000001" "button/lid LID close" "video/brightnessup BRTUP 00000086 00000000" "jack/headphone HEADPHONE plug" "ac_adapter ACPI0003:00 00000080 00000001"; do echo "$e" >&7; sleep 0.3; done
touch lock; echo "button/power X 1 2" >&7; sleep 0.3; rm lock
printf 'event=battery\naction=echo BAT >> %s/out\n' $D > ev/novo
kill -HUP $AP; sleep 0.3; echo "battery PNP0C0A:00 00000080 00000001" >&7; sleep 0.3
echo "fim agora" >&7; sleep 0.6; exec 7>&-; wait $LP; echo "listen rc=$?"
echo "--- log (ordenado: ordem do readdir pode variar)"; norm < log | sort
echo "--- out"; cat out
echo "--- acpi_listen"; cat lst
echo "--- socket"; stat -c '%A' sock
echo "--- opções"; "$A" -v; "$L" -v; "$A" -x > o 2>&1; echo rc=$?; norm < o | head -2; "$L" -s $D/nada > o 2>&1; echo rc=$?; norm < o
pkill -f "sleep 30" ; cd /; rm -rf "$D"
