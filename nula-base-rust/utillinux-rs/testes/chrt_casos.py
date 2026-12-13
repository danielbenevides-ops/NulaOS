#!/usr/bin/env python3
"""chrt: compara o Rust com duas referências:
  - o chrt 2.39 do sistema (/usr/bin/chrt), com o Rust em NULA_UL_COMPAT=2.39;
  - um chrt 2.41.4 compilado aqui (schedutils/chrt.c e sched_attr.h do 2.41.4 sobre a árvore
    2.39.3 configurada; ver PROGRESSO.md), com o Rust no modo normal (2.41).
Só mexe em processos criados pelo teste: o comando filho (que mostra a própria política com o
mesmo chrt da referência) e um "sleep" (ou um python com 3 threads, pro -a) novo por rodada.
Números de 3 dígitos ou mais (PIDs) viram "N".
Uso: python3 testes/chrt_casos.py"""
import os
import re
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import roda, RS

C239 = os.environ.get("NULA_CHRT239", "/usr/bin/chrt")
C241 = os.environ.get("NULA_CHRT241", "/tmp/ul-ref/chrt241")
D = "/tmp/ul-chrt"
os.makedirs(D, exist_ok=True)
with open(D + "/semexec", "w") as f:
    f.write("echo x\n")
os.chmod(D + "/semexec", 0o644)
placar = {"2.39": [0, 0], "2.41": [0, 0]}


def filtro(b):
    return re.sub(rb"\d{3,}", b"N", b)


def novo_alvo(tipo):
    if tipo == "t":
        p = subprocess.Popen(["python3", "-c",
                              "import threading,time\n"
                              "for _ in range(3): threading.Thread(target=time.sleep, args=(60,), daemon=True).start()\n"
                              "time.sleep(60)"])
        time.sleep(0.15)
        return p
    return subprocess.Popen(["sleep", "60"])


def caso(args, alvo=None):
    for ver, ref in (("2.39", C239), ("2.41", C241)):
        for loc in ("C", "C.UTF-8"):
            env = {"PATH": "/usr/bin:/bin", "LC_ALL": loc}
            if ver == "2.39":
                env["NULA_UL_COMPAT"] = "2.39"
            else:
                # o que o Rust passa pro C tem que ir pro chrt 2.41 também
                env["NULA_UTILLINUX_C"] = os.path.dirname(C241) + "/bin241"
            res = []
            for exe in (ref, RS):
                proc = novo_alvo(alvo) if alvo else None
                try:
                    pid = str(proc.pid) if proc else "999999999"
                    argv = ["chrt"] + [a.replace("PID", pid).replace("REF", ref) for a in args]
                    r = roda(exe, argv, env)
                    depois = subprocess.run([ref, "-a", "-p", pid], stdout=subprocess.PIPE).stdout if proc else b""
                    res.append((filtro(r[0]), filtro(r[1]), r[2], filtro(depois)))
                finally:
                    if proc:
                        proc.kill()
                        proc.wait()
            placar[ver][1] += 1
            if res[0] == res[1]:
                placar[ver][0] += 1
            else:
                print(f"DIFERENTE ({ver}) [{loc}] {args} alvo={alvo}\n  C : {res[0]!r}\n  RS: {res[1]!r}")


VE = ["sh", "-c", "REF -p $$"]
POL = [[], ["-o"], ["-f"], ["-r"], ["-b"], ["-i"], ["-d"], ["--other"], ["--fifo"], ["--rr"], ["--batch"],
       ["--idle"], ["--deadline"]]
PRI = ["0", "1", "50", "99", "100", "-1", "x", "", "+5", " 5", "2147483648"]

# modo comando
for p in POL:
    for pr in PRI:
        caso(p + [pr] + VE)
    caso(p + ["-R", "0"] + VE)
    caso(p + ["-R", "1"] + VE)
    caso(p + ["-v", "1"] + VE)
for args in [["-T", "1000000", "0"], ["-P", "1000000", "0"], ["-D", "1000000", "0"], ["-T", "x", "0"],
             ["-T", "-1", "0"], ["-T", "", "0"], ["-T", "99999999999999999999", "0"], ["-T", "0", "0"],
             ["--sched-runtime", "500000", "0"], ["--sched-runtime=3000000", "0"], ["-T", "1000000", "-P", "5", "0"]]:
    for p in [[], ["-o"], ["-b"], ["-i"], ["-f"], ["-d"]]:
        caso(p + args + VE)
for args in [["-d", "-T", "1000000", "-P", "10000000", "0"], ["-d", "-T", "1000000", "-D", "5000000", "-P", "10000000", "0"],
             ["-d", "-P", "10000000", "0"], ["-d", "-T", "20000000", "-P", "10000000", "0"], ["-d", "-v", "-P", "10000000", "0"],
             ["-d", "-R", "-P", "10000000", "0"]]:
    caso(args + VE)

# erros e casos de uso
for args in [[], ["1"], ["-p"], ["-p", "abc"], ["-p", "99999999999"], ["-p", "999999999"], ["-p", "1", "999999999"],
             ["-x", "1", "true"], ["--nada"], ["-m"], ["--max"], ["-m", "-x"], ["-x", "-m"], ["-o", "-m"],
             ["-T", "x", "-m"], ["-m", "-T", "x"], ["1", "/nao/existe"], ["1", D + "/semexec"], ["1", D],
             ["-o", "0", "--", "sh", "-c", "exit 4"], ["1", "--", "sh", "-c", "exit 4"], ["-o", "0", "--"],
             ["-o", "0", "sh", "-c", "kill -9 $$"], ["-p", "--", "-5"], ["-p", "--", "-1"], ["-p", "0"],
             ["-o", "-p", "0", "0"], ["-a", "-o", "0", "true"], ["-a", "-p", "0"], ["-v", "-o", "0", "true"],
             ["-v", "-o", "0", "/nao/existe"], ["--pid=1"], ["-p", "1", "2", "3"], ["-p", " 1"], ["-p", "+1"],
             ["-p", "1x"], ["-T"], ["--sched-period"], ["-o", "1", "true"], ["-f", "0", "true"], ["-d", "1", "true"],
             ["-i", "0", "-p", "999999999"], ["-a", "-p", "999999999"], ["-a", "-o", "-p", "0", "999999999"]]:
    caso(args)

# processos próprios por PID
for args in [["-p", "PID"], ["--pid", "PID"], ["-v", "-p", "PID"], ["-a", "-p", "PID"]]:
    caso(args, "p")
for p in POL:
    for pr in ["0", "1", "99", "100"]:
        caso(p + ["-p", pr, "PID"], "p")
    caso(p + ["-v", "-p", "1", "PID"], "p")
    caso(p + ["-R", "-p", "0", "PID"], "p")
for args in [["-a", "-p", "PID"], ["-a", "-f", "-p", "10", "PID"], ["-a", "-v", "-o", "-p", "0", "PID"],
             ["-a", "-b", "-p", "0", "PID"], ["-a", "-r", "-v", "-p", "3", "PID"], ["-a", "-i", "-R", "-p", "0", "PID"],
             ["-a", "-d", "-P", "10000000", "-T", "1000000", "-p", "0", "PID"], ["-a", "-o", "-T", "500000", "-p", "0", "PID"]]:
    caso(args, "t")
for args in [["-o", "-T", "1500000", "-p", "0", "PID"], ["-b", "-T", "800000", "-v", "-p", "0", "PID"],
             ["-d", "-T", "1000000", "-P", "10000000", "-p", "0", "PID"], ["-d", "-v", "-P", "10000000", "-p", "0", "PID"]]:
    caso(args, "p")

tot_i = tot = 0
for v, (i, t) in placar.items():
    print(f"chrt contra {v}: {i}/{t} casos iguais")
    tot_i += i
    tot += t
print(f"chrt: {tot_i}/{tot} casos iguais ao C")
sys.exit(0 if tot_i == tot else 1)
