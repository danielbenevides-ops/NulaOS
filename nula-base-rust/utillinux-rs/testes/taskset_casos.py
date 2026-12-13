#!/usr/bin/env python3
"""taskset: compara o Rust com o taskset em C. Só mexe em processos do próprio teste: o comando
filho (que mostra a própria afinidade em /proc/self/status) e um "sleep" novo pra cada rodada
de -p (um pro C e outro pro Rust, os dois começando com a mesma afinidade). Máscaras e listas
válidas e inválidas, -a com processo de várias threads, erros de PID, de uso e de exec.
Os números de PID na saída viram "N"."""
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import Placar, roda, RS, C_DIR

P = Placar("taskset")
D = "/tmp/ul-taskset"
os.makedirs(D, exist_ok=True)
with open(D + "/semexec", "w") as f:
    f.write("echo x\n")
os.chmod(D + "/semexec", 0o644)
TODAS = sorted(os.sched_getaffinity(0))
VE = "grep -E 'Cpus_allowed(_list)?:' /proc/self/status"


def filtro(b):
    return re.sub(rb"pid -?\d+'s", b"pid N's", b)


MASCARAS = ["1", "2", "3", "f", "F", "0x3", "0X3", "0", "10", "ff", "1,0", "0,1", ",1", "1,", ",", "0x", "0x,",
            "", "g", "ffffffffffffffffffff", "-1", "0x0001", "00000000000000000000000000000001", "1 ", " 1",
            "a", "5", "0x5", "1,,0"]
LISTAS = ["0", "1-2", "0-3:2", "0,2", "3-1", "1-", "0-3:0", "a", "", "0,,1", "1x,2", "1-3x", "0-2:1:5", "0-63",
          "64", "2-1000", "4294967296", "99999999999999999999", " 1", "+1", "0-1,3", "3,0", "1:2", "0-3:4",
          "1-1", "0-", ",0", "0,", "1-3,2-3", "0-100000:7", "2:", "0-3:"]

for loc in ("C", "C.UTF-8"):
    pass

# modo comando: o filho mostra a afinidade que ganhou
for m in MASCARAS:
    P.caso("taskset", [m, "sh", "-c", VE], filtro=filtro)
for l in LISTAS:
    P.caso("taskset", ["-c", l, "sh", "-c", VE], filtro=filtro)
    P.caso("taskset", ["--cpu-list", l, "sh", "-c", VE], filtro=filtro)

# erros de uso, opção, exec
for args in [[], ["1"], ["-c"], ["-x", "1", "true"], ["--nada", "1", "true"], ["--pid=3", "1"], ["-a", "1"],
             ["1", "/nao/existe"], ["1", D + "/semexec"], ["1", D], ["-p"], ["-p", "abc"], ["-p", "99999999999"],
             ["-p", ""], ["-p", "-1"], ["-p", "999999999"], ["-p", "0"], ["-p", "3", "0"], ["-p", "1", "2", "3"],
             ["-p", "1x"], ["-p", " 12"], ["-p", "+0"], ["-ap", "999999999"], ["-pa", "-7"], ["--", "1", "true"],
             ["-c", "--", "0", "true"], ["1", "--", "true"], ["-p", "-2147483649"], ["-p", "2147483648"],
             ["1", "sh", "-c", "exit 5"], ["1", "sh", "-c", "kill -9 $$"], ["-cp", "0x1"], ["-p", "0x10"]]:
    P.caso("taskset", args, filtro=filtro)


def com_sleep(args_fn, threads=False):
    """roda o caso num processo novo pra cada binário (C e Rust)"""
    for loc in ("C", "C.UTF-8"):
        env = {"PATH": "/usr/bin:/bin", "LC_ALL": loc}
        res = []
        for exe in (os.path.join(C_DIR, "taskset"), RS):
            if threads:
                alvo = subprocess.Popen(["python3", "-c",
                                         "import threading,time\n"
                                         "for _ in range(3): threading.Thread(target=time.sleep, args=(60,), daemon=True).start()\n"
                                         "time.sleep(60)"])
                import time
                time.sleep(0.15)
            else:
                alvo = subprocess.Popen(["sleep", "60"])
            try:
                os.sched_setaffinity(alvo.pid, TODAS)
                argv = ["taskset"] + [a.replace("PID", str(alvo.pid)) for a in args_fn]
                r = roda(exe, argv, env)
                depois = sorted(os.sched_getaffinity(alvo.pid))
                res.append((filtro(r[0]), filtro(r[1]), r[2], depois))
            finally:
                alvo.kill()
                alvo.wait()
        P.total += 1
        if res[0] == res[1]:
            P.iguais += 1
        else:
            print(f"DIFERENTE [{loc}] {args_fn}\n  C : {res[0]!r}\n  RS: {res[1]!r}")


for args in [["-p", "PID"], ["-cp", "PID"], ["-pc", "PID"], ["--pid", "PID"], ["-p", "--cpu-list", "PID"],
             ["-a", "-p", "PID"], ["-acp", "PID"]]:
    com_sleep(args)
for m in MASCARAS[:20]:
    com_sleep(["-p", m, "PID"])
for l in LISTAS[:24]:
    com_sleep(["-cp", l, "PID"])
for args in [["-a", "-p", "PID"], ["-a", "-p", "1", "PID"], ["-a", "-c", "-p", "0,2", "PID"], ["-acp", "PID"],
             ["-a", "-p", "40", "PID"]]:
    com_sleep(args, threads=True)

sys.exit(P.fim())
