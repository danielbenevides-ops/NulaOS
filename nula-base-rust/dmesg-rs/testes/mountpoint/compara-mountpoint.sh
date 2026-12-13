#!/bin/bash
# uso: compara-mountpoint.sh C RUST  -> compara com e sem /proc (sem /proc o C cai no jeito antigo)
D=$(cd "$(dirname "$0")" && pwd)
echo "== com /proc/self/mountinfo"; unshare -m bash $D/dentro.sh /tmp/mpcena "$1" "$2"
echo "== sem /proc (tmpfs por cima)"; unshare -m bash -c 'mount -t tmpfs semproc /proc && bash "$0" /tmp/mpcena "$1" "$2"' $D/dentro.sh "$1" "$2"
