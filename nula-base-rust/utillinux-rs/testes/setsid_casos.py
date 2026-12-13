#!/usr/bin/env python3
"""setsid: compara o Rust com o setsid em C: -c -f -w, --, opções depois do programa, código de
saída do filho, filho morto por sinal, programa que não existe, sem permissão, script sem #!,
sessão nova (o filho confere se virou líder), e também rodando como líder de grupo (aí o setsid
faz fork mesmo sem -f). Os números de PID nas mensagens são trocados por "N"."""
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import Placar, roda, RS, C_DIR

P = Placar("setsid")
D = "/tmp/ul-setsid"
os.makedirs(D, exist_ok=True)
with open(D + "/semshebang", "w") as f:
    f.write("echo rodou sem shebang $1\nexit 4\n")
os.chmod(D + "/semshebang", 0o755)
with open(D + "/semexec", "w") as f:
    f.write("echo x\n")
os.chmod(D + "/semexec", 0o644)
LIDER = D + "/lider.py"
with open(LIDER, "w") as f:
    f.write("import os, sys\nos.setpgid(0, 0)\nos.execv(sys.argv[1], sys.argv[2:])\n")


def filtro(b):
    return re.sub(rb"child \d+", b"child N", b)


LIDERCHK = "s=$(cut -d' ' -f6 /proc/$$/stat); g=$(cut -d' ' -f5 /proc/$$/stat); [ $s = $$ ] && echo lider-sessao; [ $g = $$ ] && echo lider-grupo; echo fim"
casos = [
    ["true"], ["false"], ["-w", "false"], ["-f", "-w", "false"], ["-w", "sh", "-c", "exit 7"],
    ["-f", "-w", "sh", "-c", "exit 300"], ["-f", "-w", "sh", "-c", "kill -9 $$"], ["-f", "-w", "sh", "-c", "kill -15 $$"],
    ["-f", "-w", "sh", "-c", "kill -6 $$"], ["sh", "-c", LIDERCHK], ["-w", "sh", "-c", LIDERCHK], ["-f", "-w", "sh", "-c", LIDERCHK],
    ["/nao/existe"], ["naoexiste-comando"], ["-w", "/nao/existe"], ["-f", "-w", "/nao/existe"], [D + "/semexec"],
    ["-f", "-w", D + "/semexec"], [D + "/semshebang", "arg"], ["-f", "-w", D + "/semshebang", "a b"], ["-c", "true"],
    ["-c", "-f", "-w", "true"], ["--ctty", "--fork", "--wait", "echo", "oi"], ["--", "echo", "-w"], ["echo", "-f", "-x"],
    ["-x"], ["--bad"], [], ["-w"], ["--"], ["-h"], ["--help"], ["-V"], ["--version"], ["--wai", "echo", "abrev"],
    ["--w", "echo", "x"], ["-fw", "sh", "-c", "echo $0", "zero"], ["-wf", "printf", "%s\\n", "a", "b"], [""], ["-w", ""],
    ["-f", "-w", "sh", "-c", "echo erro >&2; exit 2"], ["/"], ["-w", "/tmp"],
]
for a in casos:
    P.caso("setsid", a, filtro=filtro)
    # como líder de grupo (o C faz fork sozinho)
    for loc in ("C", "C.UTF-8"):
        env = {"PATH": "/usr/bin:/bin", "LC_ALL": loc}
        rc = roda("/usr/bin/python3", ["python3", LIDER, os.path.join(C_DIR, "setsid"), "setsid"] + a, env)
        rr = roda("/usr/bin/python3", ["python3", LIDER, RS, "setsid"] + a, env)
        rc = (filtro(rc[0]), filtro(rc[1]), rc[2])
        rr = (filtro(rr[0]), filtro(rr[1]), rr[2])
        P.total += 1
        if rc == rr:
            P.iguais += 1
        else:
            print(f"DIFERENTE (líder) [{loc}] {a!r}\n  C : {rc!r}\n  RS: {rr!r}")
sys.exit(P.fim())
