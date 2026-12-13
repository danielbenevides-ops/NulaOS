#!/usr/bin/env python3
"""column: compara o Rust com o column em C com entradas aleatórias (palavras de vários tamanhos,
UTF-8, caracteres largos, bytes inválidos, "\\x", tabs, ESC de cor, NUL, \\r, linhas vazias ou só
com espaços, sem \\n no fim) e opções aleatórias: modo colunas, -x, -c, -L, -t, -N, -d, -J, -n,
-l, -s, -o, -m, -R, -T, -E, -H, -O, -r/-i/-p, arquivos (inclusive que não existem e pasta),
COLUMNS, e erros de opção (que vão pro C).
O Rust roda com NULA_UL_COMPAT=2.39 (faz como o 2.39 daqui; o padrão dele é o 2.41 do Void).
Uso: python3 testes/column_casos.py [quantidade_aleatória]   (padrão 2000)
     NULA_SEMENTE muda a semente; NULA_CONTA_C=1 conta quantos casos passaram pro C."""
import os
import random
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import Placar, roda, RS

P = Placar("column")
R = "/tmp/ul-col"
subprocess.run(["rm", "-rf", R])
os.makedirs(R + "/pasta")
ENV = {"NULA_UL_COMPAT": "2.39"}
rnd = random.Random(int(os.environ.get("NULA_SEMENTE", "777")))
CONTA = os.environ.get("NULA_CONTA_C") == "1"
contaC = [0, 0]

PALAVRAS = [b"a", b"bb", b"ccc", b"dddd", b"eeeee", b"comprido_demais_da_conta", b"x" * 40, b"1", b"22",
            "ação".encode(), "漢字".encode(), "é".encode(), b"\xff", b"ab\xc3", b"\\x41", b"q\\xz\xe9",
            b"\x1b[31mvermelho\x1b[0m", b"t\tab", b"cr\r", b"nul\x00resto", b"-", b"0", b"A_B", b"foo-bar",
            "€uro".encode(), b"\x7f", b"\x01ctl", "ｗｉｄｅ".encode(), b"\xed\xa0\x80", b"\xf8\x88\x80\x80\x80"]
SEPS = [b" ", b"  ", b"\t", b" \t ", b":", b",", b";", b"|"]


def linha(sep_fixo=None, ncols=None):
    n = ncols if ncols is not None else rnd.choice([1, 1, 2, 3, 3, 4, 5, 8])
    ws = [rnd.choice(PALAVRAS) if rnd.random() < 0.85 else b"" for _ in range(n)]
    out = b""
    if rnd.random() < 0.1:
        out += rnd.choice([b" ", b"\t", b"  "])
    for k, w in enumerate(ws):
        if k:
            out += sep_fixo if sep_fixo is not None else rnd.choice(SEPS)
        out += w
    if rnd.random() < 0.05:
        out += b" "
    return out


def entrada(sep_fixo=None):
    n = rnd.choice([0, 1, 2, 3, 5, 8, 12, 20, 40, 100])
    ls = []
    for _ in range(n):
        r = rnd.random()
        if r < 0.07:
            ls.append(b"")
        elif r < 0.1:
            ls.append(rnd.choice([b"   ", b"\t", b" \r", b"\x0b"]))
        else:
            ls.append(linha(sep_fixo))
    s = b"\n".join(ls)
    if ls and rnd.random() < 0.85:
        s += b"\n"
    return s


def tabela_arvore():
    n = rnd.choice([1, 2, 4, 7, 12])
    ls = []
    for i in range(1, n + 1):
        pai = str(rnd.randint(1, i - 1)) if i > 1 and rnd.random() < 0.7 else rnd.choice(["0", "-", "x"])
        ls.append(f"{i} {pai} {rnd.choice(['nome', 'outro', 'ação', 'z'])}{i} {rnd.choice(['a', 'bb', 'ccc'])}".encode())
    return b"\n".join(ls) + b"\n"


def caso(a, stdin=b"", env=None):
    e = dict(ENV)
    if env:
        e.update(env)
    P.caso("column", a, env_extra=e, stdin=stdin)
    if CONTA:
        ee = {"PATH": "/usr/bin:/bin", "LC_ALL": "C", "NULA_UTILLINUX_DEBUG": "1"}
        ee.update(e)
        _, err, _ = roda(RS, ["column"] + a, ee, stdin)
        contaC[0] += 1
        contaC[1] += b"passando pro C" in err


# arquivos
ARQS = []
for k in range(6):
    p = f"{R}/arq{k}"
    with open(p, "wb") as f:
        f.write(entrada())
    ARQS.append(p)

# casos fixos
fixos = [[], ["-x"], ["-t"], ["-c", "20"], ["-c", "0"], ["-c", "unlimited"], ["-x", "-c", "30"], ["-L"],
         ["-t", "-L"], ["-t", "-N", "A,B,C"], ["-t", "-N", "A,B,C", "-d"], ["-J", "-N", "a,b,c,d,e,f,g,h"],
         ["-J", "-N", "a,b", "-n", "lista"], ["-t", "-s", ":"], ["-t", "-s", ": "], ["-t", "-o", " | "],
         ["-t", "-o", ""], ["-t", "-m"], ["-t", "-m", "-c", "100"], ["-t", "-R", "1,2"], ["-t", "-R", "0"],
         ["-t", "-T", "1"], ["-t", "-E", "1"], ["-t", "-H", "2"], ["-t", "-H", "-"], ["-t", "-N", "A", "-H", "-"],
         ["-t", "-N", "A,B", "-O", "B,A"], ["-t", "-N", "A,B", "-O", "2"], ["-t", "-l", "2"], ["-t", "-l", "1"],
         ["-t", "-N", "A,B,C", "-R", "-1"], ["-t", "-R", "1-3"], ["-t", "-R", "-2--1"], ["-t", "-N", "X Y,Z", "-O", "X_Y"],
         ["-t", "-N", "A,B", "-R", "C"], ["-t", "-N", "A,B", "-O", "0"], ["-t", "-c", "200"], ["-t", "-c", "10"],
         ["-h"], ["-V"], ["--bad"], ["-c"], ["-c", "x"], ["-l", "0", "-t"], ["-N", "a"], ["-J"], ["-t", "-x"],
         ["-r", "1"], ["-C", "name=a", "-t"], ["-t", "-W", "1"], ["-t", "-e"], ["-S", "2"], ["-t", "-N", "", "-d"],
         ["-t", "-N", ","], ["-t", "--table-columns-limit=3", "-s", " "], ["--fillrows", "--output-width", "50"]]
for a in fixos:
    for _ in range(3):
        caso(a, entrada())
# árvore
for _ in range(25):
    for a in [["-t", "-r", "3", "-i", "1", "-p", "2"], ["-t", "-N", "ID,PAI,NOME,X", "-r", "NOME", "-i", "ID", "-p", "PAI"],
              ["-J", "-N", "id,pai,nome,x", "-r", "nome", "-i", "id", "-p", "pai"],
              ["-t", "-N", "ID,PAI,NOME,X", "-r", "NOME", "-i", "ID", "-p", "PAI", "-H", "PAI"]]:
        caso(a, tabela_arvore())
# arquivos
for a in [[ARQS[0]], [ARQS[0], ARQS[1]], ["/nao/existe"], ["/nao/existe", ARQS[2]], ["-t", ARQS[3], "/nao/existe"],
          [R + "/pasta"], ["-t", ARQS[4], R + "/pasta"], ["/nao/existe", "/nem/essa"], ["-t", "/nao/existe"],
          ["-x", ARQS[5], ARQS[0]], ["-"], ["/dev/null"]]:
    caso(a, entrada())
# COLUMNS
for cv in ["40", "200", "0", "x", "-5", "12abc", "9999999999"]:
    caso([], entrada(), env={"COLUMNS": cv})
    caso(["-t"], entrada(), env={"COLUMNS": cv})

OPC_T = ["-d", "-m", "-L"]


def lista_cols(ncols):
    itens = [str(rnd.randint(-2, ncols + 1)) for _ in range(rnd.randint(1, 3))]
    if rnd.random() < 0.2:
        itens.append(f"{rnd.randint(1, 2)}-{rnd.randint(2, 4)}")
    if rnd.random() < 0.1:
        itens.append("-")
    return ",".join(itens)


N = int(sys.argv[1]) if len(sys.argv) > 1 else 2000
for _ in range(N):
    r = rnd.random()
    a = []
    env = None
    if r < 0.3:
        # modo colunas
        if rnd.random() < 0.4:
            a.append("-x")
        if rnd.random() < 0.5:
            a += ["-c", str(rnd.choice([0, 1, 8, 10, 16, 20, 25, 33, 40, 60, 80, 120, 200]))]
        if rnd.random() < 0.2:
            a.append("-L")
        stdin = entrada()
    else:
        sep = rnd.choice([None, None, b":", b",", b" "])
        modo = "-J" if rnd.random() < 0.15 else "-t"
        a.append(modo)
        if sep is not None:
            a += ["-s", sep.decode()]
        ncols = rnd.choice([1, 2, 3, 4, 6])
        nomes = None
        if modo == "-J" or rnd.random() < 0.5:
            nomes = [rnd.choice(["A", "B", "nome", "X Y", "ç", "id"]) + str(k) for k in range(ncols + rnd.choice([0, 0, 1, 2]))]
            a += ["-N", ",".join(nomes)]
        for o in OPC_T:
            if rnd.random() < 0.15:
                a.append(o)
        if rnd.random() < 0.25:
            a += ["-c", str(rnd.choice([0, 30, 50, 80, 100, 150, 300]))]
        if rnd.random() < 0.15:
            a += ["-o", rnd.choice(["|", " ", "", "  :  ", "→"])]
        if rnd.random() < 0.1:
            a += ["-l", str(rnd.randint(1, 4))]
        if rnd.random() < 0.1 and modo == "-J":
            a += ["-n", rnd.choice(["tab", "ação", "x y"])]
        for o in ["-R", "-T", "-E", "-H"]:
            if rnd.random() < 0.12:
                a += [o, lista_cols(ncols) if rnd.random() < 0.8 or not nomes else rnd.choice(nomes)]
        if rnd.random() < 0.1:
            ordem = list(range(1, ncols + 1))
            rnd.shuffle(ordem)
            a += ["-O", ",".join(map(str, ordem[:rnd.randint(1, ncols)]))]
        stdin = b""
        for _ in range(rnd.choice([0, 1, 2, 4, 8, 15, 30])):
            stdin += linha(sep, rnd.randint(1, ncols + 1)) + b"\n"
        if rnd.random() < 0.05:
            stdin += b"\n\n"
    if rnd.random() < 0.05:
        env = {"COLUMNS": str(rnd.choice([30, 60, 100, 250]))}
    caso(a, stdin, env)

if CONTA:
    print(f"(passaram pro C: {contaC[1]} de {contaC[0]} execuções)")
sys.exit(P.fim())
