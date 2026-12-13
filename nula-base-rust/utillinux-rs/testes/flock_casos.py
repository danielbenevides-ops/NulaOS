#!/usr/bin/env python3
"""flock: compara o Rust com o flock em C: trava livre e trava presa por outro processo
(exclusiva e compartilhada), -s -x -e -u -n -w -E -o -F -c/--command, --verbose (tempo trocado
por X), descritor de arquivo (via sh: exec 9>arquivo), erros de abertura (pasta que não existe,
diretório, /proc), descritor inválido, comando que falha, morre por sinal ou não existe, SHELL.
Só mexe em arquivos de /tmp/ul-flock."""
import os
import re
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import Placar, roda, RS, C_DIR

P = Placar("flock")
D = "/tmp/ul-flock"
subprocess.run(["rm", "-rf", D])
os.makedirs(D + "/pasta")
os.makedirs(D + "/soleitura")
LIVRE = D + "/livre"
PRESA = D + "/presa"
PRESA_SH = D + "/presa_sh"
for f in (PRESA, PRESA_SH):
    open(f, "w").close()
# donos das travas (o flock em C segurando com sleep)
dono1 = subprocess.Popen(["/usr/bin/flock", "-x", PRESA, "sleep", "600"])
dono2 = subprocess.Popen(["/usr/bin/flock", "-s", PRESA_SH, "sleep", "600"])
time.sleep(0.3)


def filtro(b):
    return re.sub(rb"took \d+\.\d+ seconds", b"took X seconds", b)


def caso(a, env=None):
    e = {"NULA_UL_COMPAT": "2.39"}
    if env:
        e.update(env)
    P.caso("flock", a, env_extra=e, filtro=filtro)


try:
    alvos = [LIVRE, PRESA, PRESA_SH, D + "/pasta", "/nao/existe/x", "/proc/naopode", D + "/novo"]
    for alvo in alvos:
        # numa trava presa, só casos que não esperam pra sempre (-n, -w, ou -s na compartilhada)
        presa = alvo in (PRESA, PRESA_SH)
        espera = ["-n"] if presa else []
        for o in [[], ["-s"], ["-x"], ["-e"], ["-u"], ["-n"], ["-s", "-n"], ["-w", "0"], ["-w", "0.2"], ["-n", "-E", "9"],
                  ["-w", "0.1", "-E", "0"], ["--verbose", "-n"], ["--nb", "--shared"], ["-o"], ["-F"], ["--timeout=0.15"]]:
            if presa and not any(x in ("-n", "--nb", "-w", "--timeout=0.15", "-u") for x in o):
                if not (alvo == PRESA_SH and o in (["-s"],)):
                    continue
            caso(o + [alvo, "echo", "rodou"])
        caso(espera + [alvo, "-c", "echo via sh; exit 3"])
        caso(["--verbose"] + espera + [alvo, "--command", "echo $0"])
        caso(espera + [alvo, "-c", "a", "b"])
        caso(espera + [alvo, "-c"])
        caso(espera + [alvo, "sh", "-c", "kill -9 $$"])
        caso(espera + [alvo, "sh", "-c", "exit 42"])
        caso(espera + [alvo, "/nao/existe/cmd"])
        caso(["-F"] + espera + [alvo, "/nao/existe/cmd"])
        caso(["--verbose", "-F"] + espera + [alvo, "echo", "sem fork"])
        caso(["-o"] + espera + [alvo, "sh", "-c", "echo fechado"])
        caso(espera + [alvo])
    for a in [[], ["-n"], ["-x"], ["-F", "-o", LIVRE, "true"], ["-E", "300", LIVRE, "true"], ["-E", "-1", LIVRE, "true"],
              ["-E", "255", LIVRE, "true"], ["-E", "abc", LIVRE, "true"], ["-w", "abc", LIVRE, "true"], ["-w", "-1", LIVRE, "true"],
              ["-w", "1e-9", PRESA, "true"], ["-w", " 0.1", PRESA, "true"], ["-w", "0.000001", PRESA, "true"], ["-z"], ["--bad", LIVRE], ["-?"], ["-h"], ["-V"],
              ["--fcntl", LIVRE, "true"], ["99"], ["abc"], ["-1"], ["0"], ["-u", "1"], ["--", LIVRE, "echo", "-n"],
              [LIVRE, "echo", "-x"], ["-n", "--", "-n"], ["--wait", "0", PRESA, "true"], ["-s", "-n", PRESA_SH, "true"], ["--conflict-exit-code", "5", "-n", PRESA, "true"],
              ["--exclusive", "--unlock", LIVRE, "true"], ["--close", "--no-fork", LIVRE, "true"], ["--help"], ["--version"]]:
        caso(a)
    for sh in [None, "", "/bin/bash", "/nao/existe/sh"]:
        caso([LIVRE, "-c", "echo $0"], env={"SHELL": sh} if sh is not None else None)
    # descritor de arquivo, por um sh
    for loc in ("C", "C.UTF-8"):
        env = {"PATH": "/usr/bin:/bin", "LC_ALL": loc, "NULA_UL_COMPAT": "2.39"}
        for alvo in (LIVRE, PRESA, PRESA_SH):
            for o in ["-n", "-s -n", "-u", "-w 0.1", "-n -E 4", "--verbose -n", "-x -n 9 extra"] + ([""] if alvo == LIVRE else []):
                for redir in ("9>>", "9<"):
                    script = f'exec {redir}"{alvo}"; "$0" {o} 9; echo "saiu=$?"'
                    rc = roda("/bin/sh", ["sh", "-c", script, os.path.join(C_DIR, "flock")], env)
                    rr = roda("/bin/sh", ["sh", "-c", script, "/tmp/ul-bin/flock"], env)
                    rc = (filtro(rc[0]), filtro(rc[1]).replace(os.path.join(C_DIR, "flock").encode(), b"FLOCK"), rc[2])
                    rr = (filtro(rr[0]), filtro(rr[1]).replace(b"/tmp/ul-bin/flock", b"FLOCK"), rr[2])
                    P.total += 1
                    if rc == rr:
                        P.iguais += 1
                    else:
                        print(f"DIFERENTE (fd) [{loc}] {script}\n  C : {rc!r}\n  RS: {rr!r}")
finally:
    dono1.kill()
    dono2.kill()
sys.exit(P.fim())
