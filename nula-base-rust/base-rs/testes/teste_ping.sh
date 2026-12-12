#!/bin/bash
# uso: teste_ping.sh <ping> <raw|dgram>   roda num namespace de rede isolado (só loopback)
B=$1; MODO=$2; LO=$(cd "$(dirname "$0")" && pwd)/lo_up.py
exec unshare -n bash -s "$B" "$MODO" "$LO" <<'IN'
B=$1; MODO=$2; LO=$3; cd $(mktemp -d)
python3 "$LO"
[ "$MODO" = dgram ] && echo '0 2147483647' > /proc/sys/net/ipv4/ping_group_range
norm(){ sed -E "s#$B#ping#g; s/time=[0-9.]+ ms/time=T ms/; s/time [0-9]+ms/time Nms/; s#= [0-9./]+ ms#= R ms#; s/^\[[0-9.]+\]/[TS]/; s#ipg/ewma [0-9./]+#ipg/ewma X#"; }
c(){ echo "== $*"; timeout -s INT 4 "$B" "$@" > o 2> e; echo "rc=$?"; norm < o; norm < e; }
c -c3 -i0.2 127.0.0.1
c -q -c3 -i0.2 127.0.0.1
c -c2 -i0.2 -s 0 127.0.0.1
c -c2 -i0.2 -s 8 127.0.0.1
c -c2 -i0.2 -s 1000 127.0.0.1
c -c2 -i0.2 -p ff00 127.0.0.1
c -c2 -i0.2 -t 5 127.0.0.1
c -w 1 -i 0.3 127.0.0.1
c -c2 -i0.2 localhost
c -n -c2 -i0.2 localhost
c -D -c2 -i0.2 127.0.0.1
c -O -c2 -i0.2 127.0.0.1
c -c 0 127.0.0.1
c -c1 -s 70000 127.0.0.1
c -t 300 127.0.0.1
c -c1 10.1.1.1
c -c1 nada.invalid
c -c3 -l 3 127.0.0.1
c -f -c 50 127.0.0.1
c -X 127.0.0.1
echo "== SIGINT"; "$B" -i 0.2 127.0.0.1 > o 2>e & sleep 0.5; kill -INT $!; wait $!; echo rc=$?; norm < o
IN
