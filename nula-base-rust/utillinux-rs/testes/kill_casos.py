#!/usr/bin/env python3
"""kill: compara o Rust com o kill do util-linux em C (2.41.4 e 2.39.3 compilados aqui; o Ubuntu e
o Void usam o kill do procps). SÓ roda dentro de namespaces novos: cada execução é um
`unshare -p -f --mount-proc` com o testes/kill_ninho.c como PID 1, que cria as próprias vítimas
(PIDs 2 a 6), roda o kill como PID 7 e depois conta o que cada vítima recebeu. Nenhum sinal sai
do namespace (o ninho também abre sessão própria, então "kill 0" fica lá dentro).

Compara stdout, stderr, código de saída e o relatório das vítimas, em LC_ALL=C e C.UTF-8, com
stdout/stderr normais, cheios (/dev/full) e fechados.

Variáveis: NULA_KILL_C241 / NULA_KILL_C239 (binários em C), NULA_RS, NULA_SEMENTE, NULA_N.
"""
import os
import random
import subprocess
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import RS

AQUI = os.path.dirname(os.path.abspath(__file__))
W = "/tmp/ul2-kill"
C241 = os.environ.get("NULA_KILL_C241", "/tmp/ul2-ref/src241/kill")
C239 = os.environ.get("NULA_KILL_C239", "/tmp/ul2-ref/src239/kill")
os.makedirs(W + "/rs", exist_ok=True)
os.makedirs(W + "/c241", exist_ok=True)
os.makedirs(W + "/c239", exist_ok=True)
subprocess.run(["gcc", "-O2", "-o", W + "/ninho", os.path.join(AQUI, "kill_ninho.c")], check=True,
               stderr=subprocess.DEVNULL)
# o nome do processo (comm) vem do nome do arquivo: os três se chamam "kill"
for d, alvo in (("rs", RS), ("c241", C241), ("c239", C239)):
    l = f"{W}/{d}/kill"
    if os.path.lexists(l):
        os.unlink(l)
    os.symlink(alvo, l)

VERBOSO = os.environ.get("NULA_VERBOSO") == "1"
random.seed(int(os.environ.get("NULA_SEMENTE", "1111")))
iguais = total = 0
difs = 0


def roda(prog, args, env, modo, argv0="kill"):
    with tempfile.TemporaryFile() as rel:
        try:
            p = subprocess.run(["unshare", "-p", "-f", "--mount-proc", W + "/ninho", modo, prog, argv0] + args,
                               env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=20,
                               preexec_fn=lambda: os.dup2(rel.fileno(), 3), start_new_session=True)
            rel.seek(0)
            return p.stdout, p.stderr, p.returncode, rel.read()
        except subprocess.TimeoutExpired:
            return b"", b"TIMEOUT", -999, b""


def caso(args, env_extra=None, modos=("normal",), argv0="kill", versoes=("241", "239")):
    global iguais, total, difs
    args = [a if isinstance(a, str) else a for a in args]
    for ver in versoes:
        for loc in ("C", "C.UTF-8"):
            for modo in modos:
                env = {"PATH": "/usr/bin:/bin", "LC_ALL": loc}
                if env_extra:
                    env.update(env_extra)
                envr = dict(env)
                if ver == "239":
                    envr["NULA_UL_COMPAT"] = "2.39"
                rc = roda(f"{W}/c{ver}/kill", args, env, modo, argv0)
                rr = roda(f"{W}/rs/kill", args, envr, modo, argv0)
                total += 1
                if rc == rr:
                    iguais += 1
                else:
                    difs += 1
                    if VERBOSO or difs <= 20:
                        print(f"DIFERENTE [{ver} {loc} {modo}] {args!r} env={env_extra!r}")
                        for k, n in enumerate(("stdout", "stderr", "saída", "vítimas")):
                            if rc[k] != rr[k]:
                                print(f"  {n} C : {rc[k]!r}"[:700])
                                print(f"  {n} RS: {rr[k]!r}"[:700])


TODOS = ("normal", "full1", "full2", "fecha1", "fecha2")

SINAIS = ["HUP", "hup", "SIGHUP", "sigterm", "SigUsr1", "9", "0", "1", "31", "32", "33", "34", "64", "65",
          "128", "129", "137", "191", "192", "193", "255", "256", "4294967305", "2147483649", "99999999999999999999",
          "RT0", "rt1", "RTMIN", "RTMIN+1", "rtmin+0", "rtmax-1", "RTMAX-0", "RTMIN+30", "RTMIN+31", "RTMAX-30",
          "RTMAX-31", "RT31", "RT30", "rt5abc", "RT-1", "RT+1", "RTMIN-1", "RTMAX+1", "RT2147483648", "RT4294967296",
          "rt", "sig", "SIG", "SIGRT3", "IOT", "CLD", "POLL", "UNUSED", "EMT", "INFO", "LOST", "STKFLT", "1x", "", " 5",
          "+5", "-5", "0x10", "010", "08", "x", "KILL", "STOP", "CONT", "TSTP", "INT", "USR2", "é", "TERM ",
          "MIN+1", "SIGSIGHUP", "SYS", "PWR", "WINCH", "ALRM", "PIPE", "rTmAx-2"]

# -l / --list
caso(["-l"], modos=TODOS)
caso(["--list"])
caso(["-l", "1", "2"])
caso(["-l", "-l"])
for s in SINAIS:
    caso(["-l", s])
    caso(["--list=" + s])
    caso(["-l=" + s])
for _ in range(int(os.environ.get("NULA_N", "60"))):
    m = random.getrandbits(random.choice([4, 8, 16, 32, 40, 64]))
    caso(["-l", "0x%x" % m])
    caso(["--list=0x%X" % m])
for m in ["0x", "0xg", "0x-1", "0x+5", "0xFFFFFFFFFFFFFFFF", "0x10000000000000000", "0x0", "0x0x5", "0X10", "0x 5",
          "0x5 ", "0x8000000000000000", "0x00000000000000001"]:
    caso(["-l", m])
    caso(["-l=" + m])
caso(["-l", "0x3"], modos=TODOS)
caso(["-L"], modos=TODOS)
caso(["--table"])
for c in ["1", "2", "10", "11", "12", "21", "22", "23", "33", "40", "72", "73", "74", "80", "200", "0", "-5",
          "abc", "80x", " 80", "2147483647", "2147483648", ""]:
    caso(["-L"], {"COLUMNS": c})
    caso(["-s", "NADA", "2"], {"COLUMNS": c})
# ajuda e versão (o -V pode diferir: só o -h)
caso(["-h"], modos=TODOS)
caso(["--help"])
caso(["-a", "-h"])
caso(["-h"], argv0="matador")
caso(["-l"], argv0="/x/y/matador")
# erros de argumentos
for a in (["-s"], ["--signal"], ["-q"], ["--queue"], ["--timeout"], ["-p", "-s", "HUP", "2"], ["-s", "HUP", "-p", "2"],
          ["-q", "5", "-p", "2"], ["-p", "-q", "5", "2"], ["-HUP", "-p", "2"], ["-p", "-HUP", "2"], [], ["-a"], ["-r"],
          ["--verbose"], ["-s", "HUP"], ["--"], ["-", "2"], ["--bla", "2"], ["-q", "x", "2"], ["-q", "", "2"],
          ["-q", "2147483648", "2"], ["-q", "-2147483649", "2"], ["-q", "99999999999999999999", "2"],
          ["--timeout", "x", "KILL", "2"], ["--timeout", "10", "NADA", "2"], ["--timeout", "99999999999", "KILL", "2"],
          ["-d"], ["-d", "2", "3"], ["-d", "0"], ["-d", "-1"], ["-d", "x"], ["-d", "2147483648"], ["-d", "999"],
          ["-d="], ["-d=x"], ["--show-process-state"], ["--show-process-state=0"], ["-d=99999999999999999999"],
          ["-dd", "2"], ["--show-process-statex=2"], ["-d", "", "x"], ["-l", "x", "y"], ["--list", "HUP"],
          ["-s", "HUP", "-s", "INT", "2"], ["-HUP", "-INT", "2"], ["-9", "-2"], ["-s", "9", "--", "-2"]):
    caso(a, modos=TODOS if len(a) < 2 else ("normal",))
# -d: estado de sinais das vítimas (inclusive com sinais pendentes na 5)
for pid in ["1", "2", "3", "4", "5", "6", "7", " 2", "+2", "02", "2x"]:
    caso(["-d", pid])
    caso(["--show-process-state=" + pid])
caso(["-d", "5"], modos=TODOS)
# mandar sinais de verdade (só pras vítimas do namespace)
ALVOS = [["2"], ["3"], ["4"], ["5"], ["6"], ["7"], ["1"], ["99"], ["2", "3", "4"], ["2", "99"], ["99", "98"],
         ["vitima"], ["dorme"], ["outro"], ["a) b(c"], ["a"], ["kill"], ["ninho"], ["vitima", "dorme", "nada"],
         ["0"], ["-0"], ["--", "-1"], ["--", "-2"], ["4294967298"], ["-4294967294"], [" 3"], ["+3"], ["3 "],
         ["03"], ["0x3"], [""], ["99999999999999999999"], ["2147483650"], ["vitimaa"], ["VITIMA"], ["unshare"],
         ["sh"], ["kill_ninho"]]
OPC = [[], ["-s", "USR1"], ["-HUP"], ["-9"], ["-s", "0"], ["-0"], ["-s", "RTMIN+1"], ["-s", "STOP"], ["-s", "INT"],
       ["-SIGUSR2"], ["-p"], ["--pid"], ["-a"], ["-r"], ["-r", "-s", "USR1"], ["-r", "-s", "INT"],
       ["-r", "-s", "0"], ["-r", "-s", "TERM"], ["--verbose"], ["--verbose", "-s", "USR2"],
       ["--verbose", "-r", "-s", "HUP"], ["--verbose", "-r"], ["-q", "77", "-s", "USR1"], ["-q", "-5", "-HUP"],
       ["--queue", "0"], ["-a", "-s", "USR1"], ["-a", "-p"], ["--require-handler", "--verbose", "-s", "RT1"],
       ["-r", "-0"], ["--verbose", "-p"], ["-s", "CONT"], ["-s", "KILL"], ["-s", "RTMAX"], ["-s", "64"]]
for o in OPC:
    for alvo in ALVOS:
        caso(o + alvo, versoes=("241",) if random.random() < 0.6 else ("241", "239"))
for o in [[], ["-s", "USR1"], ["--verbose", "-s", "USR1"], ["-p"], ["--verbose", "-r", "-s", "HUP"]]:
    caso(o + ["2", "vitima", "99"], modos=TODOS)
# --timeout (pidfd): vítima 2 bloqueia USR1 -> depois de 30 ms vai o KILL; a 4 morre com TERM antes
for a in (["--timeout", "30", "KILL", "-s", "USR1", "2"], ["--verbose", "--timeout", "30", "KILL", "-s", "USR1", "2"],
          ["--verbose", "--timeout", "30", "USR2", "--timeout", "20", "9", "-s", "USR1", "3"],
          ["--verbose", "--timeout", "200", "KILL", "4"], ["--timeout", "30", "KILL", "99"],
          ["--verbose", "--timeout", "30", "KILL", "-q", "9", "-s", "USR1", "2"],
          ["--timeout", "30", "KILL", "-p", "2"], ["--verbose", "--timeout", "30", "HUP", "dorme"],
          ["--timeout", "30", "KILL", "--", "-2"], ["--timeout", "10", "KILL", "0"],
          ["--timeout", "30", "KILL", "vitima", "nada"]):
    caso(a, versoes=("241", "239"))
caso(["--timeout", "30"], versoes=("241",))
caso(["--timeout", "30", "KILL", "-s", "USR1", "2"], modos=TODOS, versoes=("241",))

print(f"kill: {iguais}/{total} casos iguais ao C")
sys.exit(0 if iguais == total else 1)
