#!/bin/bash
# Monta uma rede de teste dentro de namespaces próprios e roda o comando dado lá dentro.
# Nada sai da máquina: o namespace de fora (A) só tem lo e pares veth pros namespaces r, b, c.
#
#   A (testes) va0 10.1.0.1 ── ra0 10.1.0.2  r (roteador, ttl padrão 100 = "asymm")
#                                rb0 10.2.0.1 ── vb0 10.2.0.2  b (mtu 1400, roteador)
#                                                 bc0 10.7.0.1 ── vc0 10.7.0.2  c (mtu 1300)
#   A: vx0 10.9.0.1 ── vx1 10.9.0.2 (as duas pontas em A); vd0─vd1 desligados; vn0 (10.8.0.1, sem ARP)─vn1
#   rotas de A via r: 10.2/24, 10.7/24, 10.3/24 (r: unreachable = !H), 10.4/24 (r: prohibit = !A),
#   10.5/24 (r sem rota = !N), 10.6/24 (r: blackhole = sem resposta)
# /etc/hosts e /etc/resolv.conf trocados só neste namespace de montagem (DNS em 127.0.0.1, onde
# ninguém escuta: a consulta falha na hora e nada sai).
# Uso: rede.sh COMANDO ARGS...
D=$(cd "$(dirname "$0")" && pwd)
exec unshare -n -m --propagation private bash -s "$D" "$@" <<'IN'
set -e
D=$1; shift
mkdir -p /run/netns; mount -t tmpfs nula-netns /run/netns
T=$(mktemp -d /tmp/ip-rede.XXXX)
cat > $T/hosts <<H
127.0.0.1 localhost
10.1.0.1 aqui
10.1.0.2 roteador
10.2.0.2 longe longe.teste
10.7.0.2 maislonge
10.9.0.2 vizinho
10.2.0.1 um-nome-bem-comprido-pra-passar-da-coluna-de-cinquenta-e-dois.teste
H
printf 'nameserver 127.0.0.1\noptions timeout:1 attempts:1\n' > $T/resolv.conf
mount --bind $T/hosts /etc/hosts; mount --bind $T/resolv.conf /etc/resolv.conf
ip link set lo up
for n in r b c; do ip netns add $n; ip -n $n link set lo up; done
ip link add va0 type veth peer name ra0 netns r
ip -n r link add rb0 type veth peer name vb0 netns b
ip -n b link add bc0 type veth peer name vc0 netns c
ip link add vx0 type veth peer name vx1
# pros erros do arping: um par desligado (vd0) e um com ARP desligado (vn0)
ip link add vd0 type veth peer name vd1
ip link add vn0 type veth peer name vn1; ip link set vn0 arp off; ip link set vn0 up; ip link set vn1 up
ip addr add 10.8.0.1/24 dev vn0
ip addr add 10.1.0.1/24 dev va0; ip link set va0 up
ip addr add 10.9.0.1/24 dev vx0; ip addr add 10.9.0.2/24 dev vx1; ip link set vx0 up; ip link set vx1 up
ip -n r addr add 10.1.0.2/24 dev ra0; ip -n r addr add 10.2.0.1/24 dev rb0
ip -n r link set ra0 up; ip -n r link set rb0 up mtu 1400
ip -n b addr add 10.2.0.2/24 dev vb0; ip -n b addr add 10.7.0.1/24 dev bc0
ip -n b link set vb0 up mtu 1400; ip -n b link set bc0 up mtu 1300
ip -n c addr add 10.7.0.2/24 dev vc0; ip -n c link set vc0 up mtu 1300
for p in 2 3 4 5 6 7; do ip route add 10.$p.0.0/24 via 10.1.0.2; done
ip -n r route add 10.7.0.0/24 via 10.2.0.2
ip -n r route add unreachable 10.3.0.0/24
ip -n r route add prohibit 10.4.0.0/24
ip -n r route add blackhole 10.6.0.0/24
ip -n b route add default via 10.2.0.1
ip -n c route add default via 10.7.0.1
ip netns exec r sh -c 'echo 1 > /proc/sys/net/ipv4/ip_forward; echo 100 > /proc/sys/net/ipv4/ip_default_ttl'
ip netns exec b sh -c 'echo 1 > /proc/sys/net/ipv4/ip_forward'
# sem limite de ICMP (senão as respostas somem em testes seguidos)
for n in r b c; do ip netns exec $n sh -c 'echo 0 > /proc/sys/net/ipv4/icmp_ratelimit'; done
echo 0 > /proc/sys/net/ipv4/icmp_ratelimit
set +e
"$@"
IN
