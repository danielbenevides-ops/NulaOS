#!/usr/bin/env python3
"""arping: C x Rust. Rodar dentro da rede de teste:  bash testes/rede.sh python3 -I testes/arping_casos.py
Tudo acontece nos pares veth dos namespaces do rede.sh (va0<->r, vx0<->vx1, vd0 desligado, vn0 sem ARP).
O C roda como root sem capacidades no arquivo (igual ao pacote do Void, que só dá cap_net_raw ao ping);
os casos "nobody" rodam como uid 65534."""
import os
import signal
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import Placar, norm_tempo  # noqa: E402

AQUI = os.path.dirname(os.path.abspath(__file__))
INJ = ["python3", "-I", os.path.join(AQUI, "injeta_arp.py")]
p = Placar("arping")
A = "arping"

# ---- uso, opções e erros (sem esperar a rede) ----
erros = [
    [], ["-h"], ["-?"], ["-x"], ["--help"], ["-V"], ["-Vq"], ["-q", "-V", "x"], ["a", "b"], ["-c"], ["-w"], ["-i"],
    ["-I"], ["-s"], ["-c", "0", "x"], ["-c", "abc", "x"], ["-c", "-1", "x"], ["-c", "2147483648", "x"], ["-c", "", "x"],
    ["-w", "-1", "x"], ["-w", "1x", "x"], ["-i", "x", "x"], ["-i", "-5", "x"], ["-i", "99999999999999999999", "x"],
    ["-I", "nada", "10.1.0.2"], ["-I", "vd0", "1.2.3.4"], ["-q", "-I", "vd0", "1.2.3.4"], ["-D", "-I", "vd0", "1.2.3.4"],
    ["-I", "vn0", "10.8.0.5"], ["-D", "-I", "vn0", "10.8.0.5"], ["-q", "-I", "vn0", "10.8.0.5"],
    ["-I", "lo", "127.0.0.1"], ["-D", "-I", "lo", "127.0.0.1"], ["127.0.0.1"], ["10.9.0.2"], ["localhost"],
    ["10.200.0.1"], ["-D", "10.200.0.1"], ["nada.invalid"], ["-I", "va0", "nada.invalid"], [""], ["-I", "va0", ""],
    ["-s", "abc", "-I", "va0", "10.1.0.2"], ["-s", "10.1.0.99", "-I", "va0", "10.1.0.2"],
    ["-s", "", "-I", "va0", "10.1.0.2"], ["-D", "-s", "10.1.0.99", "-I", "va0", "10.1.0.2"],
    ["-U", "-I", "va0", "0.0.0.0"], ["-c", "1", "-w", "1", "-I", "va0", "0.0.0.0"],
    ["-c", "1", "-w", "1", "-I", "vx1", "10.9.0.1"],
]
for a in erros:
    p.caso(A, a, filtro=norm_tempo)
# sem permissão (uid 65534, sem capacidades): o socket de pacote falha
for a in (["-I", "va0", "10.1.0.2"], ["-V"], ["-x"], ["-D", "-I", "va0", "10.1.0.2"]):
    p.caso(A, a, filtro=norm_tempo, nobody=True)

# ---- com a rede (respostas de verdade do namespace r e do outro lado do par vx) ----
rede = [
    ["-c", "1", "-w", "2", "-I", "va0", "10.1.0.2"], ["-f", "-I", "va0", "10.1.0.2"], ["-f", "roteador"],
    ["-f", "10.1.0.2"], ["-q", "-f", "-I", "va0", "10.1.0.2"], ["-b", "-f", "-I", "va0", "10.1.0.2"],
    ["-c", "2", "-I", "va0", "10.1.0.2"], ["-b", "-c", "2", "-I", "va0", "10.1.0.2"],
    ["-c", "3", "-i", "0", "-w", "1", "-I", "va0", "10.1.0.2"], ["-c", "2", "-w", "3", "-I", "va0", "10.1.0.2"],
    ["-D", "-I", "va0", "10.1.0.2"], ["-q", "-D", "-I", "va0", "10.1.0.2"], ["-D", "-c", "1", "-I", "va0", "10.1.0.77"],
    ["-D", "-w", "1", "-I", "va0", "10.1.0.77"], ["-D", "-s", "10.1.0.1", "-c", "1", "-w", "1", "-I", "va0", "10.1.0.2"],
    ["-U", "-c", "1", "-I", "va0", "10.1.0.1"], ["-A", "-c", "1", "-I", "va0", "10.1.0.1"],
    ["-U", "-c", "2", "-I", "vx0", "10.9.0.1"], ["-U", "-s", "10.9.0.1", "-c", "1", "-I", "vx0", "10.9.0.1"],
    ["-A", "-q", "-c", "1", "-I", "vx0", "10.9.0.1"], ["-w", "1", "-I", "va0", "10.1.0.77"],
    ["-c", "1", "-I", "va0", "10.2.0.2"], ["-s", "10.1.0.1", "-c", "1", "-w", "1", "-I", "va0", "10.1.0.2"],
    ["-c", "1", "-w", "1", "-I", "vx0", "10.9.0.2"], ["-c", "1", "-w", "2", "-s", "10.9.0.1", "-I", "vx0", "10.9.0.2"],
    ["-f", "-I", "", "10.1.0.2"], ["-c", "1", "-w", "1", "-I", "va0", "roteador"],
]
for a in rede:
    p.caso(A, a, filtro=norm_tempo)

# ---- pacotes montados à mão chegando no vx0 (vindos do vx1) ----
# pedido em broadcast de 10.9.0.2 pra 10.9.0.1 (conta como "request" e "broadcast"); pedido unicast;
# respostas que o filtro tem que jogar fora (op errado, pacote curto, IP errado)
inj = INJ + ["vx1", "0.3",
             "bcast,1,vx1,10.9.0.2,vx0,10.9.0.1", "vx0,1,vx1,10.9.0.2,vx0,10.9.0.1", "curto",
             "vx0,3,vx1,10.9.0.2,vx0,10.9.0.1", "vx0,2,vx1,10.9.0.99,vx0,10.9.0.1"]
for a in (["-b", "-w", "1", "-I", "vx0", "10.9.0.2"], ["-w", "1", "-c", "5", "-I", "vx0", "10.9.0.2"],
          ["-q", "-w", "1", "-I", "vx0", "10.9.0.2"]):
    p.caso(A, a, filtro=norm_tempo, antes=inj, modos=("normal", ">/dev/full", ">&-", "2>&-"))
# DAD de um endereço livre (10.9.0.50) e alguém respondendo por ele com outro destino ("for ...")
inj2 = INJ + ["vx1", "0.3", "vx0,2,vx1,10.9.0.50,11:22:33:44:55:66,10.9.0.7"]
for a in (["-D", "-w", "1", "-I", "vx0", "10.9.0.50"], ["-D", "-s", "10.9.0.1", "-w", "1", "-I", "vx0", "10.9.0.50"]):
    p.caso(A, a, filtro=norm_tempo, antes=inj2, modos=("normal", ">/dev/full", ">&-"))
inj3 = INJ + ["vx1", "0.3", "bcast,1,vx1,10.9.0.50,00:00:00:00:00:00,10.9.0.50"]
p.caso(A, ["-D", "-w", "1", "-I", "vx0", "10.9.0.50"], filtro=norm_tempo, antes=inj3, modos=("normal",))

# ---- parar com sinal (SIGINT/SIGTERM/SIGQUIT no meio) ----
for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGQUIT):
    p.caso(A, ["-I", "va0", "10.1.0.2"], filtro=norm_tempo, sinal=(1.5, sig), modos=("normal", ">/dev/full"))
p.caso(A, ["-q", "-I", "va0", "10.1.0.77"], filtro=norm_tempo, sinal=(0.5, signal.SIGINT), modos=("normal",))
# cano fechado
for a in (["-f", "-I", "va0", "10.1.0.2"], ["-V"], ["-x"]):
    p.caso(A, a, filtro=norm_tempo, modos=("cano",))
# chamado pelo caminho inteiro
p.caso(A, ["-x"], argv0="/usr/bin/arping")
p.caso(A, ["-I", "nada", "1.2.3.4"], argv0="/usr/sbin/arping")
sys.exit(p.fim())
