#!/usr/bin/env python3
"""rename: compara o Rust com o rename do util-linux em C.

- 2.41.4 (o do Void): rename.c do v2.41.4 compilado em /tmp/ul2-ref/src241 (com o ul_basename);
- 2.39.3: /usr/bin/rename.ul do Ubuntu, contra o Rust com NULA_UL_COMPAT=2.39.

Cada execução ganha uma pasta nova em /tmp/ul2-ren (arquivos, pasta, links bons e quebrados) e
roda lá dentro; compara stdout, stderr, código de saída E o estado da pasta depois (nomes, tipos e
alvos dos links). LC_ALL=C e C.UTF-8; normal, >/dev/full, 2>/dev/full, >&-, 2>&- e <&- (com -i).

Variáveis: NULA_REN_C241, NULA_REN_C239, NULA_RS, NULA_SEMENTE (3333), NULA_N (600), NULA_VERBOSO.
"""
import os
import random
import shutil
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import RS

W = "/tmp/ul2-ren"
C241 = os.environ.get("NULA_REN_C241", "/tmp/ul2-ref/src241/rename")
C239 = os.environ.get("NULA_REN_C239", "/usr/bin/rename.ul")
VERBOSO = os.environ.get("NULA_VERBOSO") == "1"
random.seed(int(os.environ.get("NULA_SEMENTE", "3333")))
N = int(os.environ.get("NULA_N", "600"))

for d, alvo in (("rs", RS), ("c241", C241), ("c239", C239)):
    os.makedirs(f"{W}/{d}", exist_ok=True)
    for nome in ("rename", "rename.ul"):
        l = f"{W}/{d}/{nome}"
        if os.path.lexists(l):
            os.unlink(l)
        os.symlink(alvo, l)

ARQS = ["foo", "foo.txt", "foofoo", "bar", "a.b.c", "fofoo", "com espaço", "foo.foo.foo", "x"]


def monta(base):
    if os.path.exists(base):
        shutil.rmtree(base)
    os.makedirs(base + "/dir/sub")
    os.makedirs(base + "/vazia")
    os.makedirs(base + "/foodir")
    for a in ARQS:
        with open(f"{base}/{a}", "w") as f:
            f.write(a)
    for a in ("foo", "bar", "foo.txt"):
        with open(f"{base}/dir/{a}", "w") as f:
            f.write(a)
    with open(f"{base}/foodir/foo", "w") as f:
        f.write("z")
    os.symlink("foo", base + "/link1")
    os.symlink("dir/foo", base + "/link2")
    os.symlink("nao-existe", base + "/link3")
    os.symlink("dir/", base + "/dirlink")
    os.symlink("foo.foo.foo", base + "/linkfoo")
    os.symlink("/tmp/ul2-ren/fora/foo", base + "/linkabs")
    os.symlink("dir//", base + "/link4")


def estado(base):
    r = []
    for raiz, ds, fs in os.walk(base):
        ds.sort()
        for n in sorted(ds + fs):
            p = os.path.join(raiz, n)
            rel = os.path.relpath(p, base)
            if os.path.islink(p):
                r.append(f"L {rel} -> {os.readlink(p)}")
            elif os.path.isdir(p):
                r.append(f"D {rel}")
            else:
                r.append(f"F {rel} {open(p, 'rb').read()!r}")
    return "\n".join(r).encode()


def roda(exe, argv, env, stdin, modo, cwd):
    sai_out = sai_err = subprocess.PIPE
    full = None
    pre = None
    if modo == "full1":
        full = open("/dev/full", "wb")
        sai_out = full
    elif modo == "full2":
        full = open("/dev/full", "wb")
        sai_err = full
    elif modo == "fecha1":
        pre = lambda: os.close(1)
    elif modo == "fecha2":
        pre = lambda: os.close(2)
    elif modo == "fecha0":
        pre = lambda: os.close(0)
    try:
        p = subprocess.run(argv, executable=exe, env=env, input=stdin, stdout=sai_out, stderr=sai_err,
                           preexec_fn=pre, timeout=20, cwd=cwd)
        return p.stdout, p.stderr, p.returncode
    except subprocess.TimeoutExpired:
        return b"", b"TIMEOUT", -999
    finally:
        if full:
            full.close()


iguais = total = difs = 0


def caso(args, stdin=b"", nome="rename", modos=("normal",), versoes=("241", "239")):
    global iguais, total, difs
    for ver in versoes:
        for loc in ("C", "C.UTF-8"):
            for modo in modos:
                env = {"PATH": "/usr/bin:/bin", "LC_ALL": loc, "NULA_UTILLINUX_C": f"{W}/c{ver}"}
                if ver == "239":
                    env["NULA_UL_COMPAT"] = "2.39"
                argv = [nome] + list(args)
                res = []
                for quem in (f"c{ver}", "rs"):
                    base = f"{W}/t_{quem}"
                    monta(base)
                    r = roda(f"{W}/{quem}/{nome}", argv, env, stdin, modo, base)
                    res.append(r + (estado(base),))
                rc, rr = res
                total += 1
                if rc == rr:
                    iguais += 1
                else:
                    difs += 1
                    if VERBOSO or difs <= 20:
                        print(f"DIFERENTE [{ver} {loc} {modo}] {argv!r} stdin={stdin!r}")
                        for k, n in enumerate(("stdout", "stderr", "saída", "pasta")):
                            if rc[k] != rr[k]:
                                print(f"  {n} C : {rc[k]!r}"[:700])
                                print(f"  {n} RS: {rr[k]!r}"[:700])


PARES = [("foo", "bar"), ("o", "0"), ("", "X"), ("foo", ""), (".", "_"), ("f", "F"), ("zz", "y"),
         ("foo", "foo"), ("/", "_"), ("dir/", "d2/"), ("dir", "pasta"), ("oo", "o"), ("fo", "fofo"),
         ("foo", "dir/foo"), ("x", "foo"), ("foo.", "a."), ("bar", "foo"), ("foo", "foodir"),
         ("foofoo", "vazia"), ("dir", "foodir"), ("txt", "TXT"), ("nao", "sim"), ("link", "elo"), ("e", "")]
ALVOS = [["foo"], ["foo.txt"], ["foofoo", "fofoo", "foo.foo.foo"], ["dir/"], ["dir//"], ["dir"],
         ["dir/foo"], ["nao-existe"], [""], ["link1"], ["link3"], ["dirlink"], ["./foo"], ["dir/../foo"],
         ["com espaço"], ["foo", "bar", "x"], ["foodir/"], ["link4"], ["x", "nao-existe", "foo"],
         ["dir/sub/"], ["a.b.c"], ["linkfoo", "link2", "linkabs"], ["vazia"], ["foodir"]]
OPCS = [[], ["-v"], ["-n"], ["-a"], ["-l"], ["-o"], ["-v", "-n"], ["-v", "-a"], ["-v", "-l"], ["-v", "-o"],
        ["-s"], ["-s", "-v"], ["-s", "-v", "-n"], ["-s", "-v", "-a"], ["-s", "-v", "-l"], ["-s", "-v", "-o"],
        ["-vna"], ["-vnl"], ["--verbose", "--no-act", "--all"], ["--last", "-v"], ["--symlink", "--no-overwrite", "-v"]]

# 1. sorteio de opção x par x alvos
for _ in range(N):
    o = random.choice(OPCS)
    f, t = random.choice(PARES)
    a = random.choice(ALVOS)
    caso(o + [f, t] + a)

# 2. todos os pares com -v e com -v -s, nos alvos mais variados
for f, t in PARES:
    caso(["-v", f, t, "foo", "dir/", "foo.foo.foo", "link1", "nao-existe"])
    caso(["-v", "-a", f, t, "foo.foo.foo", "dir//", "a.b.c"])
    caso(["-v", "-l", f, t, "foo.foo.foo", "foodir/", "com espaço"])
    caso(["-v", "-s", f, t, "link1", "link2", "link3", "linkfoo", "foo", "dirlink", "link4", "linkabs"])
    caso(["-v", "-s", "-a", f, t, "linkfoo", "link4"])

# 3. interativo (stdin não é terminal) e respostas
for resp in (b"", b"y\n", b"n\n", b"Y\n", b"yes\nno\n", b"no\nyes\ny\n", b"y", b"\n\ny\n", b"sim\n", b"y\ny\ny\ny\n"):
    caso(["-i", "-v", "foo", "bar", "foo", "foo.txt", "foofoo"], stdin=resp)
    caso(["-i", "foo", "bar", "foo"], stdin=resp)
    caso(["-i", "-v", "-n", "foo", "bar", "foo"], stdin=resp)
    caso(["-i", "-v", "-s", "foo", "bar", "link1", "linkfoo"], stdin=resp)
    caso(["-i", "-v", "x", "foo", "x"], stdin=resp)
    caso(["-i", "-v", "-a", "o", "0", "foo", "fofoo"], stdin=resp)
caso(["-i", "-v", "foo", "bar", "foo"], modos=("fecha0",))
caso(["-i", "foo", "bar", "foo", "foo.txt"], modos=("fecha0",))

# 4. erros e opções
for args in ([], ["foo"], ["foo", "bar"], ["-z", "a", "b", "c"], ["--nada"], ["-a", "-l", "f", "F", "foo"],
             ["-l", "-a", "f", "F", "foo"], ["-i", "-o", "f", "F", "foo"], ["-o", "-i", "f", "F", "foo"],
             ["-aa", "o", "0", "foo"], ["-oo", "-v", "foo", "bar", "foo"], ["--all", "--last", "a", "b", "c"],
             ["--", "-v", "x", "foo"], ["foo", "bar", "--", "foo"], ["-v", "foo", "bar", "-n", "foo"],
             ["--verb", "foo", "bar", "foo"], ["--no", "a", "b", "c"], ["-s", "foo", "bar", "foo"],
             ["-s", "-v", "foo", "bar", "nao-existe", "dir"], ["-v", "dir", "foo", "dir"],
             ["-v", "foo", "dir", "foo"], ["-v", "foo.txt", "vazia", "foo.txt"], ["-v", "dir", "vazia", "dir"],
             ["-v", "foodir", "dir", "foodir"], ["-v", "foo", "dir/sub/foo", "foo"], ["-v", "foo", "naodir/foo", "foo"]):
    caso(args)
    caso(args, nome="rename.ul", versoes=("239",))

# 5. saída cheia ou fechada
TODOS = ("normal", "full1", "full2", "fecha1", "fecha2")
for args, entrada in ((["-v", "foo", "bar", "foo"], b""), (["-v", "-n", "o", "0", "foo", "fofoo"], b""),
                      (["foo", "bar", "nao-existe"], b""), (["-z"], b""), (["a", "b"], b""),
                      (["-i", "-v", "foo", "bar", "foo"], b"y\n"), (["-i", "foo", "bar", "foo"], b"n\n"),
                      (["-v", "-s", "foo", "bar", "link1", "link3"], b""), (["x", "y", "foo"], b""),
                      (["-a", "-l", "a", "b", "c"], b"")):
    caso(args, stdin=entrada, modos=TODOS)

print(f"rename: {iguais}/{total} casos iguais ao C")
sys.exit(0 if iguais == total else 1)
