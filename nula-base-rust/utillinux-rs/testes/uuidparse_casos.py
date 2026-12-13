#!/usr/bin/env python3
"""uuidparse: compara o Rust com duas referências:
  - o uuidparse 2.39 do sistema (pacote uuid-runtime), com o Rust em NULA_UL_COMPAT=2.39;
  - um uuidparse 2.41.4 montado aqui (misc-utils/uuidparse.c, libuuid/src/uuid_time.c e uuid.h
    do 2.41.4 sobre a árvore 2.39.3; ver PROGRESSO.md), com o Rust no modo normal (2.41).
    Essa montagem usa a libsmartcols 2.39, então ali ficam de fora os casos com -n (no 2.41 a
    largura do cabeçalho não conta com -n).
UUIDs aleatórios (todas as variantes e versões, nil, maiúsculas, inválidos), vários fusos
horários (TZ), argumentos e stdin (scanf " %36[^ \\t\\n]%*c"), -J -r -n -o, erros, e saída num
terminal de verdade (pty) com larguras diferentes.
Uso: python3 testes/uuidparse_casos.py [N]  (N casos aleatórios, padrão 400; NULA_SEMENTE)"""
import fcntl
import os
import pty
import random
import struct
import sys
import termios
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import roda, RS

C239 = "/usr/bin/uuidparse"
C241 = os.environ.get("NULA_UUIDPARSE241", "/tmp/ul-ref/uuidparse241")
rnd = random.Random(int(os.environ.get("NULA_SEMENTE", "777")))
N = int(sys.argv[1]) if len(sys.argv) > 1 else 400
placar = {"2.39": [0, 0], "2.41": [0, 0]}
FUSOS = ["UTC", "America/Sao_Paulo", "Asia/Kolkata", "Pacific/Chatham", "America/St_Johns", "Europe/Amsterdam",
         "Asia/Kathmandu", "Etc/GMT+12", "Pacific/Kiritimati", "", "Nada/Existe", "<-0330>3:30"]


def uuid_aleatorio():
    r = rnd.random()
    if r < 0.05:
        return "00000000-0000-0000-0000-000000000000"
    b = bytearray(rnd.getrandbits(8) for _ in range(16))
    if r < 0.15:
        b[0:6] = bytes(6) if rnd.random() < 0.5 else b"\xff" * 6
    b[6] = (b[6] & 0x0f) | (rnd.randrange(16) << 4)
    b[8] = (b[8] & 0x1f) | rnd.choice([0x00, 0x40, 0x80, 0xa0, 0xc0, 0xe0])
    h = b.hex()
    s = f"{h[0:8]}-{h[8:12]}-{h[12:16]}-{h[16:20]}-{h[20:32]}"
    if rnd.random() < 0.15:
        s = s.upper()
    r = rnd.random()
    if r < 0.05:
        s = s[:-1]
    elif r < 0.1:
        s = s + "a"
    elif r < 0.14:
        i = rnd.randrange(len(s))
        s = s[:i] + rnd.choice("g-Z x.é") + s[i + 1:]
    elif r < 0.17:
        s = s.replace("-", "")
    return s


def entrada():
    toks = [uuid_aleatorio() for _ in range(rnd.randint(0, 6))]
    out = ""
    for t in toks:
        out += rnd.choice(["\n", " ", "\t", "\r\n", "  \n\n", "\v", "\f"]) if out else rnd.choice(["", " ", "\n"])
        out += t
    if rnd.random() < 0.7:
        out += rnd.choice(["\n", " ", "\t"])
    return out.encode()


def compara(ver, ref, args, env_extra, stdin):
    for loc in ("C", "C.UTF-8"):
        env = {"PATH": "/usr/bin:/bin", "LC_ALL": loc}
        env.update(env_extra)
        if ver == "2.39":
            env["NULA_UL_COMPAT"] = "2.39"
        else:
            env["NULA_UTILLINUX_C"] = "/tmp/ul-ref/bin241"
        argv = ["uuidparse"] + args
        rc = roda(ref, argv, env, stdin)
        rr = roda(RS, argv, env, stdin)
        placar[ver][1] += 1
        if rc == rr:
            placar[ver][0] += 1
        else:
            print(f"DIFERENTE ({ver}) [{loc}] {args} env={env_extra} stdin={stdin[:80]!r}")
            for k, n in enumerate(("stdout", "stderr", "saída")):
                if rc[k] != rr[k]:
                    print(f"  {n} C : {rc[k][:400]!r}")
                    print(f"  {n} RS: {rr[k][:400]!r}")


def caso(args, env_extra=None, stdin=b"", so239=False):
    env_extra = env_extra or {}
    compara("2.39", C239, args, env_extra, stdin)
    if not so239 and "-n" not in args and "--noheadings" not in args:
        compara("2.41", C241, args, env_extra, stdin)


OPTS = [[], ["-J"], ["-r"], ["-n"], ["-o", "UUID,TIME"], ["-o", "+TYPE"], ["-o", "time,variant"], ["-J", "-o", "TYPE"],
        ["-r", "-o", "+UUID,TIME"], ["--json", "--noheadings"], ["--raw", "--output", "type"]]
for i in range(N):
    o = rnd.choice(OPTS)
    tz = {"TZ": rnd.choice(FUSOS)}
    if rnd.random() < 0.6:
        caso(o + [uuid_aleatorio() for _ in range(rnd.randint(1, 6))], tz)
    else:
        caso(o, tz, entrada())

# fixos
V = ["c232ab00-9414-11ec-b3c8-9e6bdeced846", "1ec9414c-232a-6b00-b3c8-9e6bdeced846",
     "017f22e2-79b0-7cc3-98c4-dc0c0c07398f", "017f22e2-79b0-8cc3-98c4-dc0c0c07398f",
     "00000000-0000-1000-8000-000000000000", "ffffffff-ffff-6fff-bfff-ffffffffffff", "ffffffff-ffff-7fff-bfff-ffffffffffff"]
for tz in FUSOS:
    caso(V, {"TZ": tz})
    caso(["-J"] + V, {"TZ": tz})
for args in [["-J", "-r", V[0]], ["-r", "-J", V[0]], ["-o", "", V[0]], ["-o", "+", V[0]], ["-o", "FOO", V[0]],
             ["-o", "UUID,FOO,BAR", V[0]], ["-o", "UUID,", V[0]], ["-o", ",UUID", V[0]], ["-o", "UUID,,TIME", V[0]],
             ["-o", "UUID,UUID,UUID,UUID,UUID,UUID,UUID,UUID", V[0]], ["-o", "UUID,UUID,UUID,UUID,UUID,UUID,UUID,UUID,UUID", V[0]],
             ["-o", "+UUID,UUID,UUID,UUID", V[0]], ["-o", "+UUID,UUID,UUID,UUID,UUID", V[0]], ["-x"], ["--nada"], ["-o"],
             ["-o", "uuid", "-o", "+time", V[0]], ["--", "-J"], [""], ["-n", ""], ["a" * 36], ["-" * 36],
             ["c232ab00_9414_11ec_b3c8_9e6bdeced846"], ["-J", "-n", V[1]], ["-r", "-n", V[2]]]:
    caso(args)
for s in [b"", b"\n", b"   ", V[0].encode(), V[0].encode() + b"\n", (V[0] + "\n" + V[1]).encode(),
          ("x" * 80 + "\n").encode(), ("x" * 36 + "y" + V[0] + "\n").encode(), (V[0] + "\0abc\n" + V[1] + "\n").encode(),
          b"\0\n", ("\t".join(V) + "\n").encode(), ("\r".join(V) + "\r\n").encode(), b"a b c d e f g \n"]:
    caso([], None, s)
    caso(["-J"], None, s)


# terminal (pty)
def roda_pty(exe, argv, env, cols):
    pid, fd = pty.fork()
    if pid == 0:
        try:
            os.execve(exe, argv, env)
        finally:
            os._exit(127)
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 24, cols, 0, 0))
    out = b""
    while True:
        try:
            d = os.read(fd, 65536)
        except OSError:
            break
        if not d:
            break
        out += d
    _, st = os.waitpid(pid, 0)
    return out, os.waitstatus_to_exitcode(st)


for cols in [10, 30, 45, 50, 60, 80, 120, 200]:
    for args in [V, ["-o", "UUID,TIME,TYPE,VARIANT,UUID"] + V, ["-r"] + V, ["xyz", "ab"], ["-n"] + V]:
        for ver, ref in (("2.39", C239), ("2.41", C241)):
            if ver == "2.41" and "-n" in args:
                continue
            env = {"PATH": "/usr/bin:/bin", "LC_ALL": "C.UTF-8", "TZ": "UTC"}
            if ver == "2.39":
                env["NULA_UL_COMPAT"] = "2.39"
            else:
                env["NULA_UTILLINUX_C"] = "/tmp/ul-ref/bin241"
            # o pty.fork dá o tamanho depois do exec; espera o filho ler só depois
            a = roda_pty(ref, ["uuidparse"] + args, dict(env, COLUMNS=str(cols)), cols)
            b = roda_pty(RS, ["uuidparse"] + args, dict(env, COLUMNS=str(cols)), cols)
            placar[ver][1] += 1
            if a == b:
                placar[ver][0] += 1
            else:
                print(f"DIFERENTE pty({ver}) cols={cols} {args[:3]}\n  C : {a!r}\n  RS: {b!r}")

tot_i = tot = 0
for v, (i, t) in placar.items():
    print(f"uuidparse contra {v}: {i}/{t} casos iguais")
    tot_i += i
    tot += t
print(f"uuidparse: {tot_i}/{tot} casos iguais ao C")
sys.exit(0 if tot_i == tot else 1)
