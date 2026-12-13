#!/usr/bin/env python3
"""clockdiff: C x Rust. Rodar dentro da rede de teste:  bash testes/rede.sh python3 -I testes/clockdiff_casos.py
Só mede contra o próprio loopback (127.0.0.1 / localhost) do namespace; os outros destinos são erros que
param antes de mandar pacote (nome que não existe, sem rota). A primeira coluna da saída é a hora atual em
segundos (muda entre o C e o Rust), então o filtro troca só esse número por EPOCA."""
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import Placar  # noqa: E402

p = Placar("clockdiff")
A = "clockdiff"


def norm_epoca(x):
    return re.sub(rb"^\d{9,11} ", b"EPOCA ", x, flags=re.M)


erros = [
    [], ["-h"], ["--help"], ["--he"], ["-x"], ["--nada"], ["-V"], ["--version"], ["-V", "x"], ["-hV"], ["-Vh"],
    ["-T"], ["--time-format"], ["-T", "x", "127.0.0.1"], ["--time-format=bad", "127.0.0.1"],
    ["-T", "", "127.0.0.1"], ["a", "b"], ["-o"], ["-1"], ["nada.invalid"], [""], ["-o", "nada.invalid"],
    ["10.200.0.1"], ["-o", "10.200.0.1"], ["-1", "10.200.0.1"], ["-x", "127.0.0.1"], ["--", "-x"],
]
for a in erros:
    p.caso(A, a, filtro=norm_epoca)

rede = [
    ["127.0.0.1"], ["localhost"], ["-o", "127.0.0.1"], ["-o1", "127.0.0.1"], ["-1", "127.0.0.1"],
    ["-1o", "127.0.0.1"], ["-T", "iso", "127.0.0.1"], ["--time-format", "ctime", "127.0.0.1"],
    ["--time-format=iso", "localhost"], ["-I", "127.0.0.1"], ["-I", "-o", "localhost"], ["127.1"],
    ["127.0.0.1", "--"], ["--", "127.0.0.1"],
]
for a in rede:
    p.caso(A, a, filtro=norm_epoca)

# sem permissão (uid 65534): o socket cru falha; -V e --help não precisam dele
for a in (["127.0.0.1"], ["-V"], ["--help"], ["-x"], ["-T", "x", "127.0.0.1"]):
    p.caso(A, a, filtro=norm_epoca, nobody=True)
# Sem caso de sinal: contra o loopback a medida leva poucos ms, mas em ~2,5% das rodadas (no C e no
# Rust, 7/300 e 8/300) uma resposta chega fora da janela e ele espera 1 s; um sinal no meio pegaria
# um e não o outro por sorte, não por diferença de código.
# cano fechado
for a in (["127.0.0.1"], ["-V"], ["-x"]):
    p.caso(A, a, filtro=norm_epoca, modos=("cano",))
# chamado pelo caminho inteiro
for a in (["-x"], ["--help"], ["nada.invalid"], ["-T", "x", "y"]):
    p.caso(A, a, argv0="/usr/sbin/clockdiff")
sys.exit(p.fim())
