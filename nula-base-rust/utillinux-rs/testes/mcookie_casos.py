#!/usr/bin/env python3
"""mcookie: o cookie é aleatório, então compara o stderr e o código de saída do C e do Rust, e
confere que o stdout dos dois tem o mesmo formato (32 dígitos hexa e \\n, ou vazio). A conta do
MD5 em si é conferida à parte com testes/md5_confere.sh (contra o md5sum).
Arquivos vazios, pequenos, maiores que 4096, diretório, inexistente, stdin (-f -), -m com e sem
sufixo, -v, erros de opção e saída em /dev/full."""
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import roda, RS, C_DIR

D = "/tmp/ul-mcookie"
os.makedirs(D, exist_ok=True)
for nome, tam in [("vazio", 0), ("um", 1), ("peq", 100), ("q4096", 4096), ("q4097", 4097), ("grande", 300000)]:
    with open(f"{D}/{nome}", "wb") as f:
        f.write(os.urandom(tam))
iguais = total = 0


def forma(b):
    return re.sub(rb"^[0-9a-f]{32}\n$", b"COOKIE\n", b)


def caso(args, stdin=b""):
    global iguais, total
    for loc in ("C", "C.UTF-8"):
        env = {"PATH": "/usr/bin:/bin", "LC_ALL": loc}
        argv = ["mcookie"] + args
        rc = roda(os.path.join(C_DIR, "mcookie"), argv, env, stdin)
        rr = roda(RS, argv, env, stdin)
        rc = (forma(rc[0]), rc[1], rc[2])
        rr = (forma(rr[0]), rr[1], rr[2])
        total += 1
        if rc == rr:
            iguais += 1
        else:
            print(f"DIFERENTE [{loc}] {args}\n  C : {rc!r}\n  RS: {rr!r}")


ARQ = ["vazio", "um", "peq", "q4096", "q4097", "grande", "/nao/existe", D, "/dev/null", "-"]
MS = [None, "0", "1", "100", "4096", "4097", "5000", "1000000", "1K", "2KiB", "1M", "x", "-1", "010", "08", "",
      "99999999999999999999999", "1.5K", " 12", "12 "]
for a in ARQ:
    f = a if a.startswith("/") or a == "-" else f"{D}/{a}"
    for m in MS:
        extra = [] if m is None else ["-m", m]
        caso(["-v", "-f", f] + extra, b"x" * 5000)
        caso(["-f", f] + extra, b"abc")
caso(["-v", "-f", f"{D}/peq", "-f", f"{D}/grande", "-f", "-", "-f", "/nao", "-f", f"{D}/um"], b"entrada\n")
caso(["-v", "-f", "-", "-f", "-"], b"y" * 9000)
caso(["-v", "-m", "100"])
caso(["-m", "1K"])
caso(["-m", "x"])
for args in [[], ["-v"], ["--verbose"], ["-x"], ["--nada"], ["-f"], ["-m"], ["--file=" + D + "/peq", "-v"],
             ["--max-size", "10", "--file", D + "/grande", "-v"], ["extra"], ["-v", "extra", "-f", D + "/um"]]:
    caso(args)

# /dev/full
for args in [[], ["-v", "-f", D + "/peq"]]:
    r = []
    for exe in (os.path.join(C_DIR, "mcookie"), RS):
        with open("/dev/full", "wb") as full:
            p = subprocess.run(["mcookie"] + args, executable=exe, stdout=full, stderr=subprocess.PIPE,
                               env={"PATH": "/usr/bin:/bin", "LC_ALL": "C"})
            r.append((p.stderr, p.returncode))
    total += 1
    if r[0] == r[1]:
        iguais += 1
    else:
        print("DIFERENTE /dev/full", args, r)

print(f"mcookie: {iguais}/{total} casos iguais ao C")
sys.exit(0 if iguais == total else 1)
