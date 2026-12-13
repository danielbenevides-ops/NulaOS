#!/usr/bin/env python3
"""getopt: casos escritos à mão + combinações aleatórias (semente fixa) comparados com o C.
Uso: python3 testes/getopt_casos.py [quantidade_aleatória]   (padrão 1500)"""
import os
import random
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import Placar

P = Placar("getopt")
T = "getopt"

fixos = [
    [], ["-T"], ["-h"], ["--help"], ["-q"], ["--"], ["-o"], ["-o", "ab"], ["ab"], ["ab", "-a", "x"],
    ["-o", "ab:c::", "--", "-a", "-b", "x", "-cfoo", "-c", "y", "z"],
    ["-o", "ab:", "-l", "alpha,beta:,gamma::", "--", "--alpha", "--beta=1", "--beta", "2", "--gamma", "--gamma=3", "--al", "--be", "x", "--gam=9"],
    ["-o", "a", "-l", "alpha,alpine", "--", "--al"],
    ["-o", "a", "-l", "alpha,alpine", "--", "--alp"],
    ["-o", "a", "-l", "alpha,alpine", "--", "--alpi=3"],
    ["-o", "a", "-l", "foo", "--", "--foo=1"],
    ["-o", "a", "-l", "foo:", "--", "--foo"],
    ["-o", "a", "--", "-b"],
    ["-o", "a:", "--", "-a"],
    ["-o", ":a:", "--", "-a"],
    ["-o", "-ab", "--", "x", "-a", "y", "-b", "--", "z"],
    ["-o", "+ab", "--", "-a", "x", "-b"],
    ["-o", "ab", "--", "-a", "x", "-b"],
    ["-o", "ab", "--", "-a", "x", "-b", "--", "-a"],
    ["-o", "W;a", "-l", "foo,bar:", "--", "-W", "foo", "-Wbar=1", "-W", "bar", "z", "-W"],
    ["-o", "W;", "-l", "foo", "--", "-W", "nao"],
    ["-a", "-o", "ab", "-l", "alpha,beta:", "--", "-alpha", "-beta", "x", "-a", "-ab", "-al"],
    ["-a", "-o", "a", "-l", "abc,abd", "--", "-ab"],
    ["-n", "meuscript", "-o", "a", "--", "-x"],
    ["-n", "", "-o", "a", "--", "-x"],
    ["-q", "-o", "a", "--", "-x", "--zz"],
    ["-Q", "-o", "a", "--", "-a", "-x"],
    ["-u", "-o", "a:", "--", "-a", "com espaço", "x y"],
    ["-s", "tcsh", "-o", "a:", "--", "-a", "it's! a\tb\nc\\d", "e f"],
    ["-s", "csh", "-o", "a:", "--", "-a", "!!"],
    ["-s", "sh", "-o", "a:", "--", "-a", "'"],
    ["-s", "zsh", "-o", "a"],
    ["-s"],
    ["-l", ":", "-o", "a"], ["-l", "::", "-o", "a"], ["-l", "a::", "-o", "a", "--", "--a", "--a=1"],
    ["-l", "a:::", "-o", "x", "--", "--a:", "--a:=2"],
    ["-l", ",,, ,\t,\n", "-o", "a"], ["-l", "x,:", "-o", "a"], ["-l", "x, :", "-o", "a"],
    ["-l", "a=b", "-o", "x", "--", "--a=b", "--a"],
    ["-l", "foo,foo", "-o", "x", "--", "--fo", "--foo"],
    ["-o", "a", "--", "--=x"], ["-l", "only:", "-o", "x", "--", "--=v"],
    ["-o", "aé", "--", "-é", "-a", "ação", "--", "çã"],
    ["-o", "a\xff", "--", "-\xff", "x", "-a"],
    ["-o", "?a", "--", "-?"], ["-o", ":a", "--", "-:"], ["-o", "a;", "--", "-;"],
    ["-o", "", "--", "-a"], ["-o", "a", "--", "-"], ["-o", "a", "--", "-", "--", "-"],
    ["--options=ab", "--longoptions=x:", "--name=n", "--", "-ab", "--x", "1"],
    ["--opt", "a", "--long", "x", "--", "--x"], ["--o", "a"], ["--qu", "-o", "a"],
    ["--nope"], ["-x"], ["-o", "a", "-x"], ["--alternative", "-o", "a", "--", "-a"],
    ["-o", "a", "-a", "--", "-a"], ["-o", "a", "-T"], ["--test"], ["-oa", "-lb", "--", "-a", "--b"],
    ["-oab:", "-a", "-b"], ["-o", "a", "-n"], ["-o", "a", "-l"],
    ["--shell=bash", "-o", "a", "--", "-a"], ["--unquoted", "-o", "a:", "--", "-a", "''"],
    ["--quiet-output", "-o", "a"], ["--version"],
]
for args in fixos:
    P.caso(T, args)
    P.caso(T, args, argv0="/usr/bin/getopt")

# ambiente
for args in [["-o", "ab", "--", "x", "-a", "y"], ["-o", "+ab", "--", "x", "-a"], ["-o", "-ab", "--", "x", "-a"]]:
    P.caso(T, args, env_extra={"POSIXLY_CORRECT": "1"})
for args in [[], ["ab"], ["-ab", "-a", "x"], ["+-ab", "-b"], ["-o", "a", "--", "-a"], ["--", "x"]]:
    P.caso(T, args, env_extra={"GETOPT_COMPATIBLE": "1"})

# saída com erro de escrita
import subprocess
for args in [["-o", "a", "--", "-a"], ["a", "-a"]]:
    for redir in ["/dev/full"]:
        res = []
        for exe in ["/usr/bin/getopt", os.environ.get("NULA_RS", "/tmp/ul-target/x86_64-unknown-linux-gnu/release/nula-utillinux")]:
            with open(redir, "wb") as f:
                p = subprocess.run(["getopt"] + args, executable=exe, stdout=f, stderr=subprocess.PIPE, env={"LC_ALL": "C"})
            res.append((p.stderr, p.returncode))
        P.total += 1
        if res[0] == res[1]:
            P.iguais += 1
        else:
            print("DIFERENTE /dev/full", args, res)
# stdout fechado
for args in [["-o", "a", "--", "-a"], ["-o", "a", "--"] + ["x" * 50] * 300]:
    res = []
    for exe in ["/usr/bin/getopt", os.environ.get("NULA_RS", "/tmp/ul-target/x86_64-unknown-linux-gnu/release/nula-utillinux")]:
        p = subprocess.run(["getopt"] + args, executable=exe, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE,
                           env={"LC_ALL": "C"}, pass_fds=(), preexec_fn=lambda: os.close(1))
        res.append((p.stderr, p.returncode))
    P.total += 1
    if res[0] == res[1]:
        P.iguais += 1
    else:
        print("DIFERENTE stdout fechado", len(args), res)

# aleatórios
N = int(sys.argv[1]) if len(sys.argv) > 1 else 1500
rnd = random.Random(20261212)
letras = "abcdefxyzW0?:;-+é\xff"
palavras = ["alpha", "alpine", "beta", "be", "gamma", "help", "x", "a=b", "foo", "fo", "ação", "ü"]
valores = ["", "x", "com espaço", "it's", "a'b'c", "!", "!x!", "tab\there", "nl\nnl", "\\", "ação", "-", "--", "-a", "--alpha", "=", "\x01", "  ", "$HOME", "`ls`", "\"q\""]


def optstring():
    s = rnd.choice(["", "", "+", "-", ":", "+:", "-:"])
    for _ in range(rnd.randint(0, 6)):
        s += rnd.choice(letras) + rnd.choice(["", "", ":", "::"])
    return s


def longs():
    ws = rnd.sample(palavras, rnd.randint(1, 5))
    return rnd.choice([",", " ", ", ", "\t"]).join(w + rnd.choice(["", "", ":", "::"]) for w in ws)


for i in range(N):
    args = []
    if rnd.random() < 0.08:
        # modo compatível (primeiro argumento não começa com -)
        args.append(optstring().lstrip("-") or "ab")
    else:
        for _ in range(rnd.randint(0, 3)):
            args += rnd.choice([["-a"], ["-q"], ["-Q"], ["-u"], ["-s", rnd.choice(["sh", "bash", "tcsh", "csh", "ksh"])],
                                ["-n", rnd.choice(["prog", "meu script", ""])], ["--alternative"], ["-qu"], ["-uQ"]])
        if rnd.random() < 0.9:
            o = optstring()
            args += rnd.choice([["-o", o], ["-o" + o] if o else ["-o", o], ["--options=" + o], ["--options", o]])
        if rnd.random() < 0.6:
            l = longs()
            args += rnd.choice([["-l", l], ["--longoptions=" + l], ["--long", l]])
        if rnd.random() < 0.85:
            args.append("--")
    for _ in range(rnd.randint(0, 8)):
        k = rnd.random()
        if k < 0.35:
            args.append("-" + "".join(rnd.choice(letras) for _ in range(rnd.randint(1, 3))))
        elif k < 0.6:
            w = rnd.choice(palavras)
            w = w[:rnd.randint(1, len(w))]
            pre = rnd.choice(["--", "--", "-"])
            if rnd.random() < 0.3:
                w += "=" + rnd.choice(valores)
            args.append(pre + w)
        elif k < 0.67:
            args.append("--")
        else:
            args.append(rnd.choice(valores + ["arquivo", "x y z"]))
    env = None
    r = rnd.random()
    if r < 0.05:
        env = {"POSIXLY_CORRECT": "1"}
    elif r < 0.08:
        env = {"GETOPT_COMPATIBLE": "1"}
    P.caso(T, args, env_extra=env)

sys.exit(P.fim())
