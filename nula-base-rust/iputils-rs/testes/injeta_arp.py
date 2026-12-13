#!/usr/bin/env python3
"""Manda pacotes ARP montados à mão por uma interface (só dentro da rede de teste).
Uso: injeta_arp.py IFACE ATRASO_S PACOTE [PACOTE...]
PACOTE = destino_eth,op,sha,spa,tha,tpa  (MACs como aa:bb:..., "bcast", ou o nome de uma interface
pra usar o MAC dela; op 1 = request, 2 = reply; "curto" no lugar do pacote manda 10 bytes)."""
import socket, struct, sys, time


def mac(x):
    if x == "bcast":
        return b"\xff" * 6
    if ":" not in x:
        x = open(f"/sys/class/net/{x}/address").read().strip()
    return bytes(int(h, 16) for h in x.split(":"))


ifc, atraso = sys.argv[1], float(sys.argv[2])
s = socket.socket(socket.AF_PACKET, socket.SOCK_RAW)
s.bind((ifc, 0))
meu = mac(ifc)
time.sleep(atraso)
for p in sys.argv[3:]:
    if p == "curto":
        s.send(b"\xff" * 6 + meu + b"\x08\x06" + b"\x00\x01\x08\x00\x06\x04\x00\x01\x00\x00")
        continue
    dst, op, sha, spa, tha, tpa = p.split(",")
    arp = struct.pack("!HHBBH", 1, 0x0800, 6, 4, int(op)) + mac(sha) + socket.inet_aton(spa) + mac(tha) + socket.inet_aton(tpa)
    s.send(mac(dst) + meu + b"\x08\x06" + arp)
    time.sleep(0.05)
