#!/usr/bin/env python3
"""look: compara o Rust com o look em C. Gera listas de palavras (ordenadas de vários jeitos e
também fora de ordem), com maiúsculas, espaço, tab, pontuação, bytes altos, byte zero, linha vazia
e sem \\n no fim; procura prefixos que existem e que não existem, com -d -f -t -a, WORDLIST, 1 ou
2 argumentos, arquivos que não existem, vazio, diretório, erros de opção e saída em /dev/full.
Uso: python3 testes/look_casos.py [N]  (N listas aleatórias, padrão 150; NULA_SEMENTE)"""
import os
import random
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import Placar

P = Placar("look")
D = "/tmp/ul-look"
os.makedirs(D, exist_ok=True)
rnd = random.Random(int(os.environ.get("NULA_SEMENTE", "777")))
N = int(sys.argv[1]) if len(sys.argv) > 1 else 150

ALFA = b"abcdefghijABCDEFGxyz0123 \t-_.'"
EXTRA = [b"\xe9", b"\xc3\xa7", b"\x00", b"\xff", b"Z", b"~"]


def palavra(rnd):
    n = rnd.randint(0, 9)
    w = bytearray()
    for _ in range(n):
        if rnd.random() < 0.06:
            w += rnd.choice(EXTRA)
        else:
            w.append(rnd.choice(ALFA))
    return bytes(w)


def chave_d(w):
    return bytes(c for c in w if chr(c).isascii() and (chr(c).isalnum() or c in b" \t"))


def lista(rnd):
    ws = [palavra(rnd) for _ in range(rnd.randint(0, 400))]
    modo = rnd.choice(["byte", "df", "f", "d", "nada"])
    if modo == "byte":
        ws.sort()
    elif modo == "df":
        ws.sort(key=lambda w: chave_d(w).lower())
    elif modo == "f":
        ws.sort(key=lambda w: w.lower())
    elif modo == "d":
        ws.sort(key=chave_d)
    dados = b"\n".join(ws)
    if rnd.random() < 0.8:
        dados += b"\n"
    return dados, ws


def arq(nome, dados):
    p = os.path.join(D, nome)
    with open(p, "wb") as f:
        f.write(dados)
    return p


OPTS = [[], ["-d"], ["-f"], ["-df"], ["-t", "a"], ["-t", "0"], ["-d", "-t", " "], ["--alphanum"], ["--ignore-case"],
        ["--terminate=b"], ["--terminate", "x"], ["-f", "-t", ""], ["--alpha", "--ign"], ["-t", "ab"]]


def bytes_arg(w):
    # argumento não pode ter byte zero
    return w.replace(b"\x00", b"")


for i in range(N):
    dados, ws = lista(rnd)
    f = arq(f"l{i}", dados)
    alvos = []
    for _ in range(4):
        if ws and rnd.random() < 0.75:
            w = rnd.choice(ws)
            alvos.append(bytes_arg(w[:rnd.randint(0, len(w))]))
        else:
            alvos.append(bytes_arg(palavra(rnd)))
    for a in alvos:
        o = rnd.choice(OPTS)
        P.caso("look", o + [a, f])
        if rnd.random() < 0.3:
            P.caso("look", o + [a], env_extra={"WORDLIST": f})

# casos fixos
fixo = arq("fixo", b"Apple\napple\napplesauce\nbanana\nBand\nband aid\nband-aid\ncherry\n")
grande = arq("grande", b"".join(b"a%05d\n" % k for k in range(30000)))
semfim = arq("semfim", b"abc\nabd\nabe")
vazio = arq("vazio", b"")
for args in [["app", fixo], ["App", fixo], ["-f", "app", fixo], ["-d", "banda", fixo], ["-df", "BANDA", fixo],
             ["band", fixo], ["band ", fixo], ["zzz", fixo], ["", fixo], ["-t", "p", "apxyz", fixo],
             ["a0", grande], ["a29999", grande], ["a", grande], ["abe", semfim], ["ab", semfim],
             ["a", vazio], ["a", D], ["a", "/nao/existe"], ["a"], ["-a", "a"], [], ["a", "b", "c"],
             ["-x", "a", fixo], ["--nada", "a", fixo], ["-t"], ["--terminate"], ["--", "-d", fixo],
             ["-d", "--", "--", fixo], ["a", fixo, "-f"]]:
    P.caso("look", args)
    P.caso("look", args, env_extra={"WORDLIST": fixo})
P.caso("look", ["a"], env_extra={"WORDLIST": "/nao/existe"})
P.caso("look", ["a"], env_extra={"WORDLIST": ""})

# saída que falha (/dev/full): o C reclama no putchar e de novo no close_stdout
for args in [["a", grande], ["a0000", grande], ["a", fixo]]:
    for loc in ("C", "C.UTF-8"):
        from comum import roda, RS, C_DIR
        env = {"PATH": "/usr/bin:/bin", "LC_ALL": loc}
        r = []
        for exe in (os.path.join(C_DIR, "look"), RS):
            with open("/dev/full", "wb") as full:
                import subprocess
                p = subprocess.run(["look"] + args, executable=exe, env=env, stdout=full, stderr=subprocess.PIPE)
                r.append((p.stderr, p.returncode))
        P.total += 1
        if r[0] == r[1]:
            P.iguais += 1
        else:
            print("DIFERENTE /dev/full", args, r)

sys.exit(P.fim())
