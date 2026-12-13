#!/usr/bin/env python3
"""tracepath: C x Rust. Rodar dentro da rede de teste:  bash testes/rede.sh python3 -I testes/tracepath_casos.py
O IPv6 está desligado no kernel desta máquina (ipv6.disable=1): -6 e ::1 só testam o caminho de erro."""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import Placar, norm_tempo  # noqa: E402

p = Placar("tracepath")
T = "tracepath"
rapidos = [
    # destinos e resolução de nomes
    ["127.0.0.1"], ["-n", "127.0.0.1"], ["-b", "127.0.0.1"], ["-b", "-n", "127.0.0.1"], ["localhost"],
    ["-4", "127.0.0.1"], ["-4", "localhost"], ["10.9.0.2"], ["vizinho"], ["-n", "vizinho"], ["-b", "vizinho"],
    ["10.1.0.2"], ["roteador"], ["-b", "10.1.0.2"], ["10.2.0.2"], ["-n", "10.2.0.2"], ["-b", "longe"],
    ["longe.teste"], ["10.7.0.2"], ["-n", "maislonge"], ["-b", "10.7.0.2"], ["10.2.0.1"], ["-b", "10.2.0.1"],
    ["10.3.0.1"], ["-n", "10.3.0.9"], ["-b", "10.4.0.1"], ["10.5.0.1"], ["-n", "10.5.0.1"],
    # tamanho do pacote (-l)
    ["-l", "29", "127.0.0.1"], ["-l", "1000", "10.7.0.2"], ["-n", "-l", "1500", "10.2.0.2"], ["-l", "1300", "maislonge"],
    ["-l", "65535", "127.0.0.1"], ["-l", "65536", "127.0.0.1"], ["-l", "100000", "127.0.0.1"], ["-l", "0", "127.0.0.1"],
    ["-l", "28", "127.0.0.1"], ["-l", "10", "127.0.0.1"], ["-l", "-1", "127.0.0.1"], ["-l", "abc", "127.0.0.1"],
    ["-l", "", "127.0.0.1"], ["-l", "2147483648", "127.0.0.1"], ["-l", "99999999999999999999", "127.0.0.1"],
    ["-l", "12x", "127.0.0.1"], ["-l", " 50", "127.0.0.1"], ["-l50", "127.0.0.1"],
    # saltos (-m)
    ["-m", "0", "127.0.0.1"], ["-m", "1", "127.0.0.1"], ["-m", "1", "10.7.0.2"], ["-m", "2", "10.7.0.2"],
    ["-n", "-m", "2", "10.2.0.2"], ["-m", "255", "127.0.0.1"], ["-m", "256", "127.0.0.1"], ["-m", "-1", "127.0.0.1"],
    ["-m", "x", "127.0.0.1"],
    # porta (-p e destino/porta)
    ["-p", "33434", "127.0.0.1"], ["-p", "0", "127.0.0.1"], ["-p", "65535", "127.0.0.1"], ["-p", "65535", "10.7.0.2"],
    ["-p", "65536", "127.0.0.1"], ["-p", "-2", "127.0.0.1"], ["127.0.0.1/5000"], ["127.0.0.1/"], ["127.0.0.1/abc"],
    ["127.0.0.1/70000"], ["-p", "6000", "127.0.0.1/5000"], ["-n", "10.7.0.2/40000"],
    # família
    ["-6", "::1"], ["::1"], ["-6", "127.0.0.1"], ["-4", "::1"], ["-4", "-6", "127.0.0.1"], ["-6", "-4", "127.0.0.1"],
    ["-4", "-4", "127.0.0.1"], ["-6", "localhost"], ["::ffff:127.0.0.1"], ["-n", "::ffff:10.2.0.2"],
    # erros de uso e de nome
    [], ["a", "b"], ["-h"], ["-?"], ["-x"], ["--help"], ["-l"], ["-m"], ["-p"], ["-V"], ["-Vn"], ["-n", "-V", "x"],
    ["nada.invalid"], ["-n", "nada.invalid"], [""], ["999.1.1.1"], ["127.0.0.1", "-n"], ["--", "-n"],
    ["-n", "--", "127.0.0.1"],
]
for a in rapidos:
    p.caso(T, a, filtro=norm_tempo)
# chamado como tracepath4 / tracepath6 / caminho inteiro
for a0, a in (("tracepath4", ["127.0.0.1"]), ("tracepath6", ["127.0.0.1"]), ("tracepath6", ["::1"]),
              ("tracepath4", ["-6", "x"]), ("/usr/bin/tracepath", ["-x"]), ("tracepath", ["-n", "127.0.0.1"])):
    p.caso(T, a, argv0=a0, filtro=norm_tempo)
# com o stdout num cano fechado (morre por SIGPIPE nos dois)
for a in (["127.0.0.1"], ["-V"], ["-x"], ["-n", "10.7.0.2"]):
    p.caso(T, a, modos=("cano",), filtro=norm_tempo)
# lentos: salto que não responde (blackhole), 3 s por salto
for a in (["-m", "2", "10.6.0.1"], ["-n", "-m", "3", "10.6.0.1"]):
    p.caso(T, a, modos=("normal", ">/dev/full", ">&-"), filtro=norm_tempo)
sys.exit(p.fim())
