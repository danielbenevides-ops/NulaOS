#!/usr/bin/env python3
"""ionice: compara o Rust com o ionice em C. Só muda a prioridade de E/S de processos criados
pelo teste: o comando filho (que roda "ionice" em C pra mostrar a própria classe), um "sleep" novo
por rodada (um pro C, outro pro Rust) via -p e -P (grupo próprio), e via -u com um usuário que
só tem esse sleep (uid 54321). Ler (-p 1, -u 0) não muda nada. PIDs na saída viram "N"."""
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import Placar, roda, RS, C_DIR

P = Placar("ionice")
D = "/tmp/ul-ionice"
os.makedirs(D, exist_ok=True)
with open(D + "/semexec", "w") as f:
    f.write("echo x\n")
os.chmod(D + "/semexec", 0o644)
VE = "/usr/bin/ionice"
UID = 54321

CLASSES = ["0", "1", "2", "3", "4", "none", "realtime", "best-effort", "idle", "IDLE", "Best-Effort", "rt", "",
           "-1", "99", "2x", " 2", "+2", "08", "2147483648", "idle "]
DADOS = ["0", "3", "7", "8", "-1", "x", "", "99999999999", "4"]

for c in CLASSES:
    P.caso("ionice", ["-c", c, "sh", "-c", VE])
    P.caso("ionice", ["-t", "-c", c, "sh", "-c", VE])
for c in ["0", "1", "2", "3", "5"]:
    for n in DADOS:
        P.caso("ionice", ["-c", c, "-n", n, "sh", "-c", VE])
        P.caso("ionice", ["-t", "--class", c, "--classdata", n, "sh", "-c", VE])
for n in DADOS:
    P.caso("ionice", ["-n", n, "sh", "-c", VE])
for args in [[], ["-t"], ["-p", "1"], ["-p", "1", "1"], ["-P", "1"], ["-u", "0"], ["-p", "abc"], ["-p", ""],
             ["-p", "999999999"], ["-t", "-p", "999999999"], ["-p", "1", "x"], ["-p", "1", "-p", "2"],
             ["-p", "1", "-u", "0"], ["-P", "0"], ["-p", "0"], ["-u", "abc"], ["-P", "x"], ["-c"], ["-n"],
             ["-c", "2"], ["-n", "3"], ["-x"], ["--nada"], ["sh", "-c", VE], ["/nao/existe"], [D + "/semexec"],
             [D], ["-c", "1", "-p", "999999999"], ["-t", "-c", "1", "-p", "999999999"], ["-c", "idle", "-n", "1"],
             ["--pid=1"], ["--pid", "1", "2", "3"], ["--uid", "0", "1"], ["-u", "-1"], ["-p", "-5"],
             ["--", "sh", "-c", VE], ["sh", "-c", "exit 3"], ["-c", "3", "sh", "-c", "kill -9 $$"],
             ["-c", "9", "-t", "sh", "-c", VE], ["-c", "9", "sh", "-c", VE], ["-p", "1", "--", "1"]]:
    P.caso("ionice", args)


def com_proc(args, grupo=False, usuario=False):
    for loc in ("C", "C.UTF-8"):
        env = {"PATH": "/usr/bin:/bin", "LC_ALL": loc}
        res = []
        for exe in (os.path.join(C_DIR, "ionice"), RS):
            pre = None
            if usuario:
                def pre():
                    os.setgid(UID)
                    os.setuid(UID)
            alvo = subprocess.Popen(["sleep", "60"], start_new_session=grupo, preexec_fn=pre)
            try:
                argv = ["ionice"] + [a.replace("PID", str(alvo.pid)).replace("UID", str(UID)) for a in args]
                r = roda(exe, argv, env)
                depois = subprocess.run([VE, "-p", str(alvo.pid)], stdout=subprocess.PIPE).stdout
                res.append((re.sub(rb"\d{3,}", b"N", r[0]), re.sub(rb"'\d+'", b"'N'", r[1]), r[2], depois))
            finally:
                alvo.kill()
                alvo.wait()
        P.total += 1
        if res[0] == res[1]:
            P.iguais += 1
        else:
            print(f"DIFERENTE [{loc}] {args}\n  C : {res[0]!r}\n  RS: {res[1]!r}")


for c in ["0", "1", "2", "3", "idle", "realtime", "7"]:
    for n in ["", "0", "5", "9"]:
        extra = ["-n", n] if n else []
        com_proc(["-c", c] + extra + ["-p", "PID"])
        com_proc(["-c", c] + extra + ["-P", "PID"], grupo=True)
        com_proc(["-c", c] + extra + ["-u", "UID"], usuario=True)
for args in [["-p", "PID"], ["-p", "PID", "PID"], ["-P", "PID"], ["-n", "2", "-p", "PID"], ["-p", "PID", "x"],
             ["-c", "2", "-n", "1", "-p", "PID", "999999999"], ["-t", "-c", "2", "-n", "1", "-p", "999999999", "PID"]]:
    com_proc(args, grupo=("-P" in args))
com_proc(["-u", "UID"], usuario=True)
com_proc(["-c", "1", "-n", "2", "-u", "UID"], usuario=True)

sys.exit(P.fim())
