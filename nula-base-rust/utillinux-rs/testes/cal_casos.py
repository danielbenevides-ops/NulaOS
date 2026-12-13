#!/usr/bin/env python3
"""cal: compara o Rust com duas referências compiladas aqui (o Ubuntu não traz o cal do
util-linux, o /usr/bin/cal dele é do BSD):
  - /tmp/ul-ref/bin239/cal: misc-utils/cal.c do 2.39.3, com o Rust em NULA_UL_COMPAT=2.39;
  - /tmp/ul-ref/bin241/cal: cal.c do 2.41.4 sobre a árvore 2.39.3 (ver PROGRESSO.md), com o
    Rust no modo normal (2.41).
O que o Rust passa pro C vai pra mesma referência (NULA_UTILLINUX_C). Os casos sem data usam o
mês de hoje: os dois rodam no mesmo segundo, só daria diferença na virada da meia-noite.
Uso: python3 testes/cal_casos.py [N]   (N = casos sorteados, padrão 600; semente NULA_SEMENTE)"""
import os
import random
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import roda, RS

REF = {"2.39": "/tmp/ul-ref/bin239", "2.41": "/tmp/ul-ref/bin241"}
placar = {"2.39": [0, 0], "2.41": [0, 0]}
difs = 0


def caso(args, locs=("C", "C.UTF-8"), extra=None):
    global difs
    for ver, d in REF.items():
        for loc in locs:
            env = {"PATH": "/usr/bin:/bin", "LC_ALL": loc, "NULA_UTILLINUX_C": d, "TZ": "UTC"}
            if ver == "2.39":
                env["NULA_UL_COMPAT"] = "2.39"
            if extra:
                env.update(extra)
            r = [roda(exe, ["cal"] + args, env) for exe in (d + "/cal", RS)]
            placar[ver][1] += 1
            if r[0] == r[1]:
                placar[ver][0] += 1
            else:
                difs += 1
                if difs <= 20:
                    print(f"DIFERENTE ({ver}) [{loc}] {args}\n  C : {r[0]!r}\n  RS: {r[1]!r}")


# casos fixos
FIXOS = [
    [], ["1", "2024"], ["-3"], ["-y"], ["-y", "2024"], ["-Y"], ["-j", "2", "2024"], ["-jy", "1999"],
    ["-w", "2024"], ["-wm", "2021"], ["-v"], ["-vy", "2024"], ["-vjw", "3", "2023"], ["9", "1752"],
    ["-j", "9", "1752"], ["-y", "1752"], ["--reform=gregorian", "9", "1752"], ["--reform", "julian", "-y", "2000"],
    ["--reform", "JULIAN", "-y", "2147483646"], ["--reform", "x"], ["--reform="], ["--iso", "-w", "1", "2021"],
    ["-n", "7", "-S", "1", "2024"], ["-c", "2", "-n", "5"], ["-c", "0", "-y"], ["--week=53", "2020"],
    ["--week==10", "2024"], ["--week=60"], ["--week=0"], ["--week=x"], ["--week="], ["--week=10"],
    ["--week=1", "-m"], ["--week=53", "-m", "2010"], ["--week=53", "2010"], ["--week=54", "2000"],
    ["march"], ["MAY"], ["dec"], ["Feb", "2023"], ["feb", "2023", "x"], ["-3", "1", "1"], ["-n", "26", "-S", "1", "1"],
    ["-n", "24", "-S", "1", "1"], ["-n", "25", "-S", "1", "1"], ["-n", "13", "-S", "1", "1"],
    ["15", "13", "2024"], ["32", "1", "2024"], ["30", "2", "2024"], ["29", "2", "2024"], ["29", "2", "1900"],
    ["29", "2", "1700"], ["0"], ["-1"], ["-1", "-y", "-n", "3"], ["-y", "-n", "3"], ["-Y", "-y"], ["-y", "-y"],
    ["-n", "3", "-n", "4"], ["x", "y", "z", "w"], ["2", "30", "x"], ["-Q"], ["--nada"], ["--color=never", "-y"],
    ["--color=always"], ["--color"], ["--color=auto", "-3"], ["--color=xx"], ["--week=53", "2021"],
    ["-m", "--week=53", "2021"], ["-mw", "2010"], ["-n", "100", "-c", "7", "1", "1"], ["abc"], ["now"],
    ["2024-01-15"], ["+3d"], [""], ["", "2024"], ["1", "", "2024"], ["-n", "x"], ["-n", "-1"], ["-n", ""],
    ["-n", "4294967295"], ["-n", "4294967296"], ["-n", "0"], ["-n", "10001"], ["-c", "x"], ["-c", "1K"],
    ["-c", "010"], ["-c", "auto", "-y"], ["-c", "1", "-y"], ["-c", "12", "-y"], ["-c", "13", "-y"],
    ["-c", "100", "-y"], ["-c", "1001", "-y"], ["2147483647"], ["2147483646"], ["-y", "2147483646"],
    ["2147483648"], ["99999999999"], ["+5"], [" 5"], ["-3", "12", "2147483646"], ["1", "1"], ["12", "9999"],
    ["-S", "-n", "12", "6", "2020"], ["-jS", "-n", "4", "1", "2020"], ["-vS", "-n", "4", "1", "2020"],
    ["-vy", "-c", "2", "2020"], ["-vjy", "1752"], ["-wvy", "1752"], ["-wjy", "1752"], ["-wmjy", "2024"],
    ["--iso", "-y", "1752"], ["--reform=iso", "-wy", "1"], ["-y", "1"], ["-3", "1", "1"], ["-w", "1", "1"],
    ["-wm", "1", "1"], ["--twelve", "2", "2024"], ["--three", "--vertical"], ["--span", "-n", "6"],
    ["--julian", "--monday", "--week"], ["--sunday", "--year", "2000"], ["--months=2"], ["--months"],
    ["--columns=2", "-n", "6"], ["--one"], ["--one", "--three"], ["-h"], ["--help"], ["-V"], ["--version"],
    ["--", "2024"], ["-", "2024"],
]
for a in FIXOS:
    caso(a)
for loc in ("pt_BR.UTF-8", "en_US.UTF-8", "POSIX"):
    caso(["-y", "2024"], locs=(loc,))
caso(["-y"], extra={"LC_ALL": "", "LC_TIME": "C", "LANG": "C.UTF-8"})
caso(["-y"], extra={"TERMINAL_COLORS_DEBUG": "all"})

# sorteados
N = int(sys.argv[1]) if len(sys.argv) > 1 else 600
rnd = random.Random(int(os.environ.get("NULA_SEMENTE", "4242")))
OPTS = [["-1"], ["-3"], ["-y"], ["-Y"], ["-j"], ["-m"], ["-s"], ["-w"], ["-v"], ["-S"], ["--iso"],
        ["--reform=1752"], ["--reform=gregorian"], ["--reform=julian"], ["--color=never"]]
ANOS = ["1", "2", "100", "1000", "1582", "1751", "1752", "1753", "1800", "1900", "1999", "2000", "2004",
        "2010", "2020", "2021", "2024", "2025", "2100", "9999", "10000", "123456", "2147483646"]
for _ in range(N):
    args = []
    for _ in range(rnd.randint(0, 4)):
        args += rnd.choice(OPTS)
    r = rnd.random()
    if r < 0.15:
        args += ["-n", str(rnd.randint(0, 40))]
    elif r < 0.25:
        args += ["--week=" + str(rnd.randint(1, 54))]
    if rnd.random() < 0.15:
        args += ["-c", str(rnd.randint(0, 8))]
    k = rnd.choice([0, 1, 1, 2, 2, 3])
    if k >= 3:
        args.append(str(rnd.randint(1, 31)))
    if k >= 2:
        args.append(str(rnd.randint(1, 12)) if rnd.random() < 0.8 else rnd.choice(["jan", "September", "Oct"]))
    if k >= 1:
        args.append(rnd.choice(ANOS))
    caso(args)

tot_i = tot = 0
for v, (i, t) in placar.items():
    print(f"cal contra {v}: {i}/{t} casos iguais")
    tot_i += i
    tot += t
print(f"cal: {tot_i}/{tot} casos iguais ao C")
sys.exit(0 if tot_i == tot else 1)
