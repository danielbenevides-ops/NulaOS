#!/usr/bin/env python3
"""renice: compara o Rust com o renice em C, mexendo só em processos criados pelo teste: um
"sleep" novo por rodada (um pro C, outro pro Rust), por PID, por grupo (sessão própria) e por
usuário (o sleep roda como uid 54321, que não tem outro processo). Usuários por nome (daemon,
bin...) não têm processos aqui: o renice só tenta ler e falha (ESRCH), sem mudar nada.
Os números de PID viram "N"."""
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import roda, RS, C_DIR

UID = 54321
iguais = total = 0


def filtro(b):
    return re.sub(rb"\d{3,}", b"N", b)


def caso(args, alvo=None, posix=False):
    """alvo: None (sem processo), 'p' (sleep), 'g' (sleep em grupo novo), 'u' (sleep como UID)"""
    global iguais, total
    for loc in ("C", "C.UTF-8"):
        env = {"PATH": "/usr/bin:/bin", "LC_ALL": loc}
        if posix:
            env["POSIXLY_CORRECT"] = "1"
        res = []
        for exe in (os.path.join(C_DIR, "renice"), RS):
            proc = None
            if alvo:
                pre = None
                if alvo == "u":
                    def pre():
                        os.setgid(UID)
                        os.setuid(UID)
                proc = subprocess.Popen(["sleep", "60"], start_new_session=(alvo == "g"), preexec_fn=pre)
                os.setpriority(os.PRIO_PROCESS, proc.pid, 3)
            try:
                pid = str(proc.pid) if proc else "999999999"
                argv = ["renice"] + [a.replace("PID", pid).replace("UID", str(UID)) for a in args]
                r = roda(exe, argv, env)
                depois = os.getpriority(os.PRIO_PROCESS, proc.pid) if proc else None
                res.append((filtro(r[0]), filtro(r[1]), r[2], depois))
            finally:
                if proc:
                    proc.kill()
                    proc.wait()
        total += 1
        if res[0] == res[1]:
            iguais += 1
        else:
            print(f"DIFERENTE [{loc}] {args} alvo={alvo} posix={posix}\n  C : {res[0]!r}\n  RS: {res[1]!r}")


PRIOS = ["0", "5", "19", "20", "-5", "-20", "-21", "+4", " 7", "7 ", "", "x", "1x", "99999999999", "4294967301",
         "-4294967291", "99999999999999999999999", "010"]
for p in PRIOS:
    caso([p, "PID"], "p")
    caso(["-n", p, "PID"], "p")
    caso(["-n", p, "-p", "PID"], "p", posix=True)
    caso(["--relative", p, "--pid", "PID"], "p")
    caso(["--priority", p, "-g", "PID"], "g")
    caso([p, "-u", "UID"], "u")
for args in [["5", "-p", "PID", "PID"], ["5", "PID", "-g", "PID"], ["5", "-u", "UID", "-p", "PID"],
             ["5", "-u", "daemon"], ["5", "--user", "bin", "nao_existe_usuario"], ["5", "-u", "-1"],
             ["5", "-u", "x1", "daemon"], ["5", "-u", "1x", "sys"], ["5", "abc", "PID"],
             ["5", "-1", "PID"], ["5", "", "PID"], ["5", "PID", "999999999"],
             ["5", "-g", "999999999"], ["5", "-u", "999999999"], ["5", "4294967296"], ["5", "-p"], ["5", "-x", "PID"],
             ["-n", "-p", "PID"], ["5", "--", "PID"], ["5", "PIDx"], ["5", " PID"], ["5", "+PID"]]:
    caso(args, "u" if "UID" in args else ("g" if "-g" in args else "p"))
for args in [[], ["5"], ["-n"], ["-n", "5"], ["--relative"], ["--priority", "3"], ["x", "1"], ["-n", "x", "1"],
             ["-p", "1"], ["-g"], ["5", "-u"], ["--nada", "5", "999999999"], ["-h", "x"], ["-V", "1"],
             ["5", "999999999", "-g", "999999999", "-u", "999999999"], ["-n", "5", "-n", "999999999"]]:
    caso(args)
caso(["5", "-g", "PID"], "g", posix=True)
caso(["-n", "2", "-g", "PID"], "g", posix=True)
caso(["-n", "-2", "-u", "UID"], "u", posix=True)

print(f"renice: {iguais}/{total} casos iguais ao C")
sys.exit(0 if iguais == total else 1)
