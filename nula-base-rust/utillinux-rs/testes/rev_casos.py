#!/usr/bin/env python3
"""rev: compara com o rev do util-linux. Onde o rev 2.39 trava ou reclama de multibyte inválido (sequência
multibyte inválida, diretório), compara com testes/ref/rev241.c (o laço do 2.41), compilado em /tmp/ul-rev241.
Uso: python3 testes/rev_casos.py [quantidade_aleatória]   (padrão 600)"""
import os
import random
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import C_DIR, RS, roda

REF241 = os.environ.get("NULA_REV241", "/tmp/ul-rev241")
if not os.path.exists(REF241):
    subprocess.run(["gcc", "-O2", "-o", REF241, os.path.join(os.path.dirname(__file__), "ref", "rev241.c")], check=True)

D = "/tmp/ul-rev"
os.makedirs(D, exist_ok=True)
iguais = total = travou = 0
difs = 0


def caso(args, stdin=b"", loc="C.UTF-8"):
    global iguais, total, travou, difs
    env = {"PATH": "/usr/bin:/bin", "LC_ALL": loc}
    argv = ["rev"] + args
    rc = roda(os.path.join(C_DIR, "rev"), argv, env, stdin, timeout=1.5)
    ref = "2.39"
    # onde o 2.39 trava ou reclama de multibyte inválido, o 2.41 (fgetwc_or_err) é a referência
    if rc[1] == b"TIMEOUT" or b"Invalid or incomplete multibyte" in rc[1]:
        travou += 1
        rc = roda(REF241, argv, env, stdin)
        rc = (rc[0], rc[1].replace(b"ul-rev241:", b"rev:"), rc[2])
        ref = "2.41"
    rr = roda(RS, argv, env, stdin)
    total += 1
    if rc == rr:
        iguais += 1
    else:
        difs += 1
        if difs <= 12:
            print(f"DIFERENTE ({ref}) [{loc}] {argv!r} stdin={stdin[:60]!r}...")
            for k, n in enumerate(("stdout", "stderr", "saída")):
                if rc[k] != rr[k]:
                    print(f"  {n} C : {rc[k][:300]!r}")
                    print(f"  {n} RS: {rr[k][:300]!r}")


def arq(nome, dados):
    p = os.path.join(D, nome)
    with open(p, "wb") as f:
        f.write(dados)
    return p


fixos = {
    "vazio": b"", "nl": b"\n", "nls": b"\n\n\n", "sem_nl": b"abc", "ascii": b"hello world\nfoo bar\n",
    "utf8": "ação\nçãõé 日本語 😀\nx\n".encode(), "nul": b"a\0b\nc\0\0d\n", "cr": b"ab\r\ncd\r\n",
    "tab": b"a\tb\t\n", "longa": b"x" * 20000 + b"y\n" + b"z" * 9000, "longa_utf8": "é".encode() * 9000 + b"\n",
    "corte_fim": b"ab\xe9", "corte_fim2": b"abc\n\xc3", "so_corte": b"\xc3", "invalido": b"ok\na\xe9b\nxyz\n",
    "invalido_fim": b"ok\n\xff", "seis_bytes": b"\xf8\x88\x80\x80\x80x\n\xfd\xbf\xbf\xbf\xbf\xbfy\n",
    "surrogate": b"a\xed\xa0\x80b\n", "overlong": b"a\xc0\x80b\n", "limite4096": b"a" * 4095 + "é".encode() + b"\n",
    "limite4096b": b"a" * 4095 + b"\xc3", "limite4096c": b"a" * 4096 + b"\xc3", "limite4096d": b"a" * 4094 + b"\xe2\x82",
    "limite8192": b"a" * 8191 + "é".encode() + b"\nfim",
}
paths = {k: arq(k, v) for k, v in fixos.items()}
for loc in ("C", "C.UTF-8"):
    for k, p in paths.items():
        caso([p], loc=loc)
        caso([], stdin=fixos[k], loc=loc)
        caso(["-0", p], loc=loc)
    for args in [[], ["-h"], ["--help"], ["-x"], ["--zero", paths["nul"]], ["--zer", paths["nul"]], ["--bogus"],
                 ["/nao/existe"], ["/nao/existe", paths["ascii"]], [paths["ascii"], "/nao/existe"],
                 [paths["ascii"], paths["utf8"], paths["sem_nl"]], ["/tmp"], [paths["ascii"], "/tmp", paths["utf8"]],
                 ["-"], ["--", "-0"], ["-0", "-0", paths["nul"]], ["-h0"], ["-0h"]]:
        caso(args, loc=loc)

rnd = random.Random(1212)
N = int(sys.argv[1]) if len(sys.argv) > 1 else 600
pool_ok = [b"a", b"b", b" ", b"\n", b"\n", b"\0", "é".encode(), "ç".encode(), "日".encode(), "😀".encode(), b"\t", b"\xf8\x88\x80\x80\x80"]
pool_bad = [b"\x80", b"\xff", b"\xc0\x80", b"\xe2\x82", b"\xc3", b"\xed\xa0\x80"]
for i in range(N):
    parts = []
    tam = rnd.choice([10, 100, 4000, 4100, 9000, 17000])
    ruim = rnd.random() < 0.25
    n = 0
    while n < tam:
        if rnd.random() < 0.3:
            p = b"x" * rnd.randint(1, 300)
        else:
            p = rnd.choice(pool_ok)
        parts.append(p)
        n += len(p)
    dados = b"".join(parts)
    if ruim:
        pos = rnd.randint(0, len(dados))
        dados = dados[:pos] + rnd.choice(pool_bad) + dados[pos:]
    if rnd.random() < 0.15:
        dados += rnd.choice([b"\xc3", b"\xe2\x82", b"\xf0\x9f\x98"])
    loc = rnd.choice(["C", "C.UTF-8", "C.UTF-8"])
    zero = ["-0"] if rnd.random() < 0.2 else []
    if rnd.random() < 0.5:
        caso(zero, stdin=dados, loc=loc)
    else:
        caso(zero + [arq("r%d" % (i % 20), dados)], loc=loc)

print(f"rev: {iguais}/{total} casos iguais ({travou} em que o rev 2.39 travou e a referência foi o laço do 2.41)")
sys.exit(0 if iguais == total else 1)
