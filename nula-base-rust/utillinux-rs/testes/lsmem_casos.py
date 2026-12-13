#!/usr/bin/env python3
"""lsmem: compara o Rust com o lsmem do util-linux em C, no /sys de verdade e em árvores falsas.

- 2.39.3: /usr/bin/lsmem do Ubuntu, contra o Rust com NULA_UL_COMPAT=2.39;
- 2.41.4: sys-utils/lsmem.c do v2.41.4 compilado na árvore 2.39 (/tmp/ul2-mem/lsmem241). A
  libsmartcols dele é a 2.39, então o Rust roda com NULA_UL_SCOLS=2.39 (só a tabela como a 2.39;
  o resto como a 2.41: resumo com 32 colunas, nó procurado em todos os blocos).

Árvores falsas em /tmp/ul2-mem/raizN/sys/devices/system/memory (block_size_bytes, memoryN/ com
state, removable, valid_zones e nodeN, nomes estranhos, arquivos no lugar de pastas, números
enormes), usadas com --sysroot. Alguns casos usam a árvore falsa montada por cima do caminho de
verdade, dentro de `unshare -m` (o script se reexecuta lá dentro). LC_ALL=C e C.UTF-8; normal,
>/dev/full, 2>/dev/full, >&-, 2>&-.

Variáveis: NULA_MEM_C241, NULA_MEM_C239, NULA_RS, NULA_SEMENTE (5555), NULA_N (500), NULA_VERBOSO.
"""
import os
import random
import shutil
import subprocess
import sys

if os.environ.get("NULA_MEM_NS") != "1":
    os.environ["NULA_MEM_NS"] = "1"
    os.execvp("unshare", ["unshare", "-m", "--propagation", "private", sys.executable] + sys.argv)

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import RS

W = "/tmp/ul2-mem"
C241 = os.environ.get("NULA_MEM_C241", "/tmp/ul2-mem/lsmem241")
C239 = os.environ.get("NULA_MEM_C239", "/usr/bin/lsmem")
VERBOSO = os.environ.get("NULA_VERBOSO") == "1"
rnd = random.Random(int(os.environ.get("NULA_SEMENTE", "5555")))
N = int(os.environ.get("NULA_N", "500"))

for d, alvo in (("rs", RS), ("c241", C241), ("c239", C239)):
    os.makedirs(f"{W}/{d}", exist_ok=True)
    l = f"{W}/{d}/lsmem"
    if os.path.lexists(l):
        os.unlink(l)
    os.symlink(alvo, l)

SUB = "sys/devices/system/memory"


def escreve(p, txt):
    with open(p, "w") as f:
        f.write(txt)


def arvore(k, blocos=None, bs="8000000\n", zonas0=True):
    raiz = f"{W}/raiz{k}"
    if os.path.exists(raiz):
        shutil.rmtree(raiz)
    m = f"{raiz}/{SUB}"
    os.makedirs(m)
    if bs is not None:
        escreve(f"{m}/block_size_bytes", bs)
    escreve(f"{m}/auto_online_blocks", "online\n")
    if blocos is None:
        blocos = gera_blocos()
    for nome, attrs in blocos:
        p = f"{m}/{nome}"
        if attrs == "arquivo":
            escreve(p, "x")
            continue
        os.makedirs(p)
        for a, v in attrs.items():
            if a == "nos":
                for n in v:
                    os.makedirs(f"{p}/{n}", exist_ok=True)
            elif v is not None:
                escreve(f"{p}/{a}", v)
    return raiz


ESTADOS = ["online\n"] * 6 + ["offline\n"] * 3 + ["going-offline\n", "online", "foo\n", "", "online\n\n", None,
                                                    "offline\x00x\n"]
REMOV = ["1\n"] * 5 + ["0\n"] * 3 + [None, "", "2\n", " 1", "x", "-1\n", "+1\n", "01\n", "99999999999999999999\n",
                                      "4294967297\n"]
ZONAS = ["Normal\n"] * 4 + ["DMA32\n", "DMA DMA32 Normal\n", "None\n", "Movable Normal\n", "normal\n", "foo\n", "",
                            None, "Normal  Movable\n", "Normal Movable\n", "a b c d e f g h i j\n", "Device\n",
                            "Highmem\n", "Unknown\n", "Normal\nMovable\n"]
NOS = [["node0"]] * 5 + [["node1"]] * 3 + [[], ["node"], ["nodex"], ["node2", "node3"], ["node007"],
                                         ["node99999999999999999999"], ["node4294967297"], ["xnode1"]]


def gera_blocos():
    n = rnd.choice([1, 2, 3, 5, 8, 12, 20, 40])
    idx = 0
    r = []
    uniforme = rnd.random() < 0.5
    base = {"state": "online\n", "removable": "1\n", "valid_zones": "Normal\n", "nos": ["node0"]}
    for _ in range(n):
        if uniforme and rnd.random() < 0.8:
            attrs = dict(base)
        else:
            attrs = {"state": rnd.choice(ESTADOS), "removable": rnd.choice(REMOV), "valid_zones": rnd.choice(ZONAS),
                     "nos": rnd.choice(NOS)}
        r.append((f"memory{idx}", attrs))
        idx += rnd.choice([1, 1, 1, 1, 2, 5])
    if rnd.random() < 0.15:
        r.append((rnd.choice(["memory", "memoryx", "memory1a", "Memory3", "memory-1", "mem5"]), dict(base)))
    if rnd.random() < 0.1:
        r.append(("memory0" + str(idx + 1), dict(base)))
    if rnd.random() < 0.05:
        r.append(("memory99999999999999999999", dict(base)))
    return r


def roda(exe, argv, env, modo):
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
    try:
        p = subprocess.run(argv, executable=exe, env=env, stdin=subprocess.DEVNULL, stdout=sai_out,
                           stderr=sai_err, preexec_fn=pre, timeout=20)
        return p.stdout, p.stderr, p.returncode
    except subprocess.TimeoutExpired:
        return b"", b"TIMEOUT", -999
    finally:
        if full:
            full.close()


iguais = total = difs = 0


def caso(args, modos=("normal",), versoes=("241", "239")):
    global iguais, total, difs
    for ver in versoes:
        for loc in ("C", "C.UTF-8"):
            for modo in modos:
                env = {"PATH": "/usr/bin:/bin", "LC_ALL": loc, "NULA_UTILLINUX_C": f"{W}/c{ver}"}
                if ver == "239":
                    env["NULA_UL_COMPAT"] = "2.39"
                else:
                    env["NULA_UL_SCOLS"] = "2.39"
                argv = ["lsmem"] + list(args)
                rc = roda(f"{W}/c{ver}/lsmem", argv, env, modo)
                rr = roda(f"{W}/rs/lsmem", argv, env, modo)
                total += 1
                if rc == rr:
                    iguais += 1
                else:
                    difs += 1
                    if VERBOSO or difs <= 15:
                        print(f"DIFERENTE [{ver} {loc} {modo}] {argv!r}")
                        for k, n in enumerate(("stdout", "stderr", "saída")):
                            if rc[k] != rr[k]:
                                print(f"  {n} C : {rc[k]!r}"[:1500])
                                print(f"  {n} RS: {rr[k]!r}"[:1500])


OPCS = [[], ["-a"], ["-b"], ["-n"], ["-J"], ["-P"], ["-r"], ["-J", "-b"], ["-P", "-b"], ["-r", "-n"], ["-a", "-b"],
        ["-o", "+NODE"], ["-o", "+ZONES"], ["-o", "+NODE,ZONES"], ["--output-all"], ["--output-all", "-J"],
        ["--output-all", "-a", "-b"], ["-o", "RANGE,SIZE"], ["-o", "block,state,node"], ["-o", "ZONES,ZONES,NODE"],
        ["-S", "none"], ["-S", "NONE", "-o", "+NODE"], ["-S", "state"], ["-S", "removable,zones"], ["-S", "node"],
        ["-S", "+node"], ["--split=zones", "-o", "+ZONES"], ["--summary"], ["--summary=only"], ["--summary=always", "-b"],
        ["--summary=never"], ["--summary=only", "-b"], ["-n", "-o", "REMOVABLE,BLOCK"], ["-J", "-o", "+NODE,ZONES", "-b"],
        ["-P", "--output-all"], ["-r", "-o", "STATE,REMOVABLE"], ["-a", "-o", "+NODE,ZONES"], ["-J", "-a"],
        ["-b", "-o", "SIZE,RANGE"], ["--json", "--bytes", "--all"], ["--pairs", "--noheadings"], ["--raw", "--all"]]

# 1. árvores sorteadas
for k in range(N):
    raiz = arvore(k % 50)
    caso(rnd.choice(OPCS) + ["-s", raiz])
    if k % 5 == 0:
        caso(rnd.choice(OPCS) + ["--sysroot=" + raiz])

# 2. cada opção numa árvore fixa com nós, zonas e estados variados
fixa = arvore("F", blocos=[(f"memory{i}", {"state": ["online\n", "offline\n"][i % 7 == 3], "removable": ["1\n", "0\n"][i % 5 == 1],
                                           "valid_zones": ["Normal\n", "Movable\n", "DMA32\n"][i // 10 % 3],
                                           "nos": [["node0"], ["node1"]][i // 15 % 2]}) for i in list(range(0, 40)) + [45, 46, 50]])
for o in OPCS:
    caso(o + ["-s", fixa])
caso(["-s", fixa], modos=("normal", "full1", "full2", "fecha1", "fecha2"))
caso(["-s", fixa, "--summary=only"], modos=("normal", "full1", "full2", "fecha1", "fecha2"))
caso(["-s", fixa, "-J", "-a"], modos=("full1", "fecha1"))

# 3. block_size_bytes estranhos
for bs in ["8000000\n", "8000000", "0x8000000\n", "40000000\n", "1\n", "0\n", "ffffffffffffffff\n", "10000000000000000\n",
           "zz\n", " 8000000\n", "-1\n", "8000000\n\n", "1000\n", "3\n", "fffffff\n", "80000000000\n", "8000000x\n"]:
    r = arvore("B", bs=bs, blocos=[("memory0", {"state": "online\n", "removable": "1\n"}),
                                   ("memory1", {"state": "online\n", "removable": "1\n"}),
                                   ("memory7", {"state": "offline\n"})])
    for o in ([], ["-b"], ["--summary"], ["-J", "-b"], ["-a", "-b", "--summary=always"]):
        caso(o + ["-s", r])

# 4. erros
sem_bs = arvore("E1", bs=None)
vazia = f"{W}/raizE2"
shutil.rmtree(vazia, ignore_errors=True)
os.makedirs(f"{vazia}/{SUB}")
escreve(f"{vazia}/{SUB}/block_size_bytes", "8000000\n")
arq = arvore("E3", blocos=[("memory0", {"state": "online\n", "nos": ["node0"]}), ("memory1", "arquivo"),
                           ("memory2", {"state": "online\n"})])
arq0 = arvore("E4", blocos=[("memory0", "arquivo"), ("memory1", {"state": "online\n", "nos": ["node0"]})])
naodir = f"{W}/raizE5"
shutil.rmtree(naodir, ignore_errors=True)
os.makedirs(f"{naodir}/sys/devices/system")
escreve(f"{naodir}/{SUB}", "x")
bsvazio = arvore("E6", bs="")
for r in (sem_bs, vazia, arq, arq0, naodir, bsvazio, f"{W}/nao-existe", "", "/", W):
    for o in ([], ["--summary"], ["-a", "-J"]):
        caso(o + ["-s", r])
for args in (["-z"], ["x"], ["-J", "-P"], ["-P", "-r"], ["-r", "-J"], ["-S", "state", "-a"], ["-a", "-S", "node"],
             ["--summary=x"], ["--summary=only", "-J"], ["-r", "--summary=only"], ["--summary=only", "-P"],
             ["-o", "foo"], ["-o", "RANGE,foo"], ["-o", "foo,RANGE"], ["-o", ""], ["-o", ","], ["-o", "RANGE,"],
             ["-o", "+"], ["-o", "RANGE,,SIZE"], ["-S", "foo"], ["-S", ""], ["-S", "range"], ["-S", "state,state,state,state,state,state,state,state"],
             ["-o", "RANGE,SIZE,STATE,REMOVABLE,BLOCK,NODE,ZONES,RANGE,SIZE,STATE,REMOVABLE,BLOCK,NODE,ZONES,RANGE"],
             ["-o", "RANGE,SIZE,STATE,REMOVABLE,BLOCK,NODE,ZONES,RANGE,SIZE,STATE,REMOVABLE,BLOCK,NODE,ZONES"],
             ["--output-all", "-o", "+RANGE,SIZE,STATE,REMOVABLE,BLOCK,NODE,ZONES,RANGE"], ["--output-all", "-o", "+RANGE"],
             ["--sum"], ["--s"], ["--raw", "--summary"], ["--json", "--summary=never"], ["-s"], ["--split"]):
    caso(args + ["-s", fixa] if args not in (["-s"], ["--split"]) else args)
    caso(args)

# 5. o /sys de verdade (sem e com --sysroot /)
for o in OPCS:
    caso(o)
    caso(o + ["-s", "/"])

# 6. árvore falsa montada por cima do caminho de verdade (unshare -m)
for k in range(min(20, N // 10 + 1)):
    raiz = arvore("M", blocos=gera_blocos())
    subprocess.run(["mount", "--bind", f"{raiz}/{SUB}", f"/{SUB}"], check=True)
    for o in rnd.sample(OPCS, 4):
        caso(o)
    subprocess.run(["umount", f"/{SUB}"], check=True)

print(f"lsmem: {iguais}/{total} casos iguais ao C")
sys.exit(0 if iguais == total else 1)
