#!/usr/bin/env python3
"""clockdiff no modo interativo (stdin e stdout num terminal): roda C e Rust num pty, TZ=UTC, LC_ALL=C,
e compara a saída trocando só a hora HH:MM:SS. Rodar com: bash testes/rede.sh python3 -I testes/clockdiff_tty.py"""
import pty, os, sys, re
def run(argv):
    pid, fd = pty.fork()
    if pid == 0:
        os.environ["LC_ALL"] = "C"; os.environ["TZ"] = "UTC"
        os.execv(argv[0], argv)
    out = b""
    while True:
        try: d = os.read(fd, 4096)
        except OSError: break
        if not d: break
        out += d
    _, st = os.waitpid(pid, 0)
    return out, st
for args in (["127.0.0.1"], ["-I", "localhost"], ["-o", "127.0.0.1"]):
    c = run([os.environ.get("NULA_C_DIR", "/tmp/ip-c") + "/clockdiff"] + args)
    r = run([os.environ.get("NULA_RS_DIR", "/tmp/ip-rs") + "/clockdiff"] + args)
    f = lambda x: re.sub(rb"\d\d:\d\d:\d\d", b"HH:MM:SS", x)
    print(args, f(c[0]) == f(r[0]) and c[1] == r[1], c[0], r[0])
