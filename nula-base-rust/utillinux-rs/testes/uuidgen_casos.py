#!/usr/bin/env python3
"""uuidgen: compara o Rust com o uuidgen do util-linux em C.

- 2.41.4: uuidgen.c do v2.41.4 compilado em /tmp/ul2-ref/src241 (com o uuid_generate_time_v7 e o
  str2unum_or_err do 2.41 colados, porque a libuuid/libcommon 2.39 da árvore não têm);
- 2.39.3: /usr/bin/uuidgen do Ubuntu, contra o Rust com NULA_UL_COMPAT=2.39.

-m/-s (versões 3 e 5) são determinísticos: comparados byte a byte. Aleatórios (padrão, -r, -7) e
os que vão pro C (-t, -6): cada UUID vira "<UUID vN varX>" antes de comparar (mesma quantidade de
linhas, mesma versão e variante); à parte, confere que os do Rust são todos diferentes e que o
tempo do -7 é o de agora. LC_ALL=C e C.UTF-8; normal, >/dev/full, 2>/dev/full, >&-, 2>&-.

Variáveis: NULA_UUID_C241, NULA_UUID_C239, NULA_RS, NULA_SEMENTE (4444), NULA_N (500), NULA_VERBOSO.
"""
import os
import random
import re
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import RS

# -t e -6 (no C) gravam o relógio em /var/lib/libuuid/clock.txt: o teste roda num namespace de
# montagem próprio com um tmpfs por cima dessa pasta, pra não mexer no arquivo de verdade.
if os.environ.get("NULA_UUID_NS") != "1":
    os.execvp("unshare", ["unshare", "-m", "--propagation", "private", "sh", "-c",
                          'mount -t tmpfs tmpfs /var/lib/libuuid && NULA_UUID_NS=1 exec python3 "$0" "$@"',
                          os.path.abspath(sys.argv[0])] + sys.argv[1:])

W = "/tmp/ul2-uuid"
C241 = os.environ.get("NULA_UUID_C241", "/tmp/ul2-ref/src241/uuidgen")
C239 = os.environ.get("NULA_UUID_C239", "/usr/bin/uuidgen")
VERBOSO = os.environ.get("NULA_VERBOSO") == "1"
random.seed(int(os.environ.get("NULA_SEMENTE", "4444")))
N = int(os.environ.get("NULA_N", "500"))

for d, alvo in (("rs", RS), ("c241", C241), ("c239", C239)):
    os.makedirs(f"{W}/{d}", exist_ok=True)
    l = f"{W}/{d}/uuidgen"
    if os.path.lexists(l):
        os.unlink(l)
    os.symlink(alvo, l)

UU = re.compile(rb"[0-9a-f]{8}-[0-9a-f]{4}-([0-9a-f])[0-9a-f]{3}-([0-9a-f])[0-9a-f]{3}-[0-9a-f]{12}")


def normaliza(b):
    if b is None:
        return b
    return UU.sub(lambda m: b"<UUID v" + m.group(1) + b" var" + bytes([b"0123456789abcdef"[int(m.group(2), 16) >> 2]]) + b">", b)


def roda(exe, argv, env, modo):
    sai_out = sai_err = subprocess.PIPE
    full = None
    pre = None
    if modo == "full1":
        full = open("/dev/full", "wb")
        sai_out = full
    elif modo == "full2":
        full = open("/dev/full", "wb")
        sai_err = full
    elif modo == "fecha1":
        pre = lambda: os.close(1)
    elif modo == "fecha2":
        pre = lambda: os.close(2)
    try:
        p = subprocess.run(argv, executable=exe, env=env, stdin=subprocess.DEVNULL, stdout=sai_out,
                           stderr=sai_err, preexec_fn=pre, timeout=60)
        return p.stdout, p.stderr, p.returncode
    except subprocess.TimeoutExpired:
        return b"", b"TIMEOUT", -999
    finally:
        if full:
            full.close()


iguais = total = difs = 0
problemas = 0


def confere_rs(args, saida):
    """Rust: UUIDs aleatórios todos diferentes; -7 com o tempo de agora."""
    global problemas
    us = UU.findall(saida)
    toks = re.findall(rb"[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}", saida)
    if len(set(toks)) != len(toks) and not any(a in ("-m", "-s", "--md5", "--sha1") for a in args):
        problemas += 1
        print("REPETIDO", args)
    if "-7" in args or "--time-v7" in args:
        agora = time.time() * 1000
        for t in toks:
            ms = int(t[:8] + t[9:13], 16)
            if abs(ms - agora) > 10000:
                problemas += 1
                print("TEMPO ERRADO", args, t)


def caso(args, modos=("normal",), versoes=("241", "239"), normalizar=None):
    global iguais, total, difs
    determinista = any(a in ("-m", "-s", "--md5", "--sha1") for a in args) and not any(
        a in ("-r", "-t", "-6", "-7", "--random", "--time") for a in args)
    if normalizar is None:
        normalizar = not determinista
    for ver in versoes:
        for loc in ("C", "C.UTF-8"):
            for modo in modos:
                env = {"PATH": "/usr/bin:/bin", "LC_ALL": loc, "NULA_UTILLINUX_C": f"{W}/c{ver}"}
                if ver == "239":
                    env["NULA_UL_COMPAT"] = "2.39"
                argv = ["uuidgen"] + list(args)
                rc = roda(f"{W}/c{ver}/uuidgen", argv, env, modo)
                rr = roda(f"{W}/rs/uuidgen", argv, env, modo)
                if modo in ("normal", "full2", "fecha2"):
                    confere_rs(args, rr[0])
                if normalizar:
                    rc = (normaliza(rc[0]), rc[1], rc[2])
                    rr = (normaliza(rr[0]), rr[1], rr[2])
                total += 1
                if rc == rr:
                    iguais += 1
                else:
                    difs += 1
                    if VERBOSO or difs <= 20:
                        print(f"DIFERENTE [{ver} {loc} {modo}] {argv!r}")
                        for k, n in enumerate(("stdout", "stderr", "saída")):
                            if rc[k] != rr[k]:
                                print(f"  {n} C : {rc[k]!r}"[:500])
                                print(f"  {n} RS: {rr[k]!r}"[:500])


NS = ["@dns", "@url", "@oid", "@x500", "@x.500", "@", "@foo", "@DNS", "@dnsx", "",
      "6ba7b810-9dad-11d1-80b4-00c04fd430c8", "6BA7B810-9DAD-11D1-80B4-00C04FD430C8",
      "00000000-0000-0000-0000-000000000000", "ffffffff-ffff-ffff-ffff-ffffffffffff",
      "6ba7b810-9dad-11d1-80b4-00c04fd430c", "6ba7b810-9dad-11d1-80b4-00c04fd430c88",
      "6ba7b810-9dad-11d1-80b4-00c04fd430cg", "6ba7b8109-dad-11d1-80b4-00c04fd430c8",
      "6ba7b810 9dad 11d1 80b4 00c04fd430c8", "{6ba7b810-9dad-11d1-80b4-00c04fd430c8}",
      " 6ba7b810-9dad-11d1-80b4-00c04fd430c", "6ba7b810-9dad-11d1-80b4-00c04fd430cé"[:-1] + "é",
      "0x6ba7b8-9dad-11d1-80b4-00c04fd430c8", "+6ba7b81-9dad-11d1-80b4-00c04fd430c8", "dns", "url"]
NOMES = ["", "a", "www.example.com", "http://exemplo.com/a b", "çãé", "x" * 300, "\t\n", "-", "0", "--md5"]
HEXES = ["", "00", "0", "abc", "AbCd", "6162", "zz", "616", "ffFF00", "0x61", "61 62", "g1", "dead beef",
         "00" * 40, "7f80c3a9"]

# 1. -m / -s determinísticos
for t in ("-m", "-s", "--md5", "--sha1"):
    for ns in NS:
        for nome in NOMES:
            caso([t, "-n", ns, "-N", nome])
    for h in HEXES:
        for ns in ("@dns", "@oid", "6ba7b810-9dad-11d1-80b4-00c04fd430c8"):
            caso([t, "-x", "-n", ns, "-N", h])
            caso([t, "--hex", f"--namespace={ns}", f"--name={h}"])

# 2. sorteio de combinações de opções (inclui as que se excluem)
OPCS = ["-r", "-t", "-m", "-s", "-x", "-6", "-7", "--random", "--time", "--md5", "--sha1", "--hex",
        "--time-v6", "--time-v7"]
for _ in range(N):
    a = []
    for _ in range(random.choice((0, 1, 1, 2, 2, 3))):
        a.append(random.choice(OPCS))
    if random.random() < 0.5:
        a += ["-n", random.choice(NS)]
    if random.random() < 0.5:
        a += ["-N", random.choice(NOMES + HEXES)]
    if random.random() < 0.4:
        a += ["-C", random.choice(("0", "1", "2", "5", "x", "-1", "", "4294967296", "0x10", " 3", "+2", "010"))]
    random.shuffle(a) if random.random() < 0.2 else None
    caso(a)

# 3. contagem, aleatórios, tempo
for c in ("0", "1", "2", "7", "100", "1000", "x", "-1", "", "4294967295x", "4294967296", "18446744073709551616",
          "0x10", " 3", "+2", "010", "3 "):
    for t in ([], ["-r"], ["-7"], ["--time-v7"], ["--random"]):
        caso(t + ["-C", c])
        caso(t + [f"--count={c}"], versoes=("241",))
for t in ([], ["-r"], ["-t"], ["-6"], ["-7"], ["-t", "-C", "3"], ["-6", "-C", "3"], ["-r", "-r"], ["-7", "-7"],
          ["-r", "-t"], ["-t", "-r"], ["-m", "-s"], ["-6", "-7"], ["-C", "2", "-C", "3"], ["-h"], ["-V"],
          ["--help"], ["--version"], ["-z"], ["--nada"], ["-n"], ["-N"], ["-C"], ["extra"], ["-r", "extra"],
          ["--rand"], ["--time-v"], ["--na", "@dns"], ["-n", "@dns"], ["-N", "a"], ["-m"], ["-s"],
          ["-r", "-n", "@dns", "-N", "a"], ["-t", "-N", "a"], ["-m", "-N", "a"], ["-m", "-n", "@dns"],
          ["-x", "-m", "-n", "@dns", "-N", "abc"], ["-x"], ["-x", "-r"], ["-C", "2", "-m", "-n", "@dns", "-N", "a"]):
    caso(t)

# 4. saída cheia ou fechada
TODOS = ("normal", "full1", "full2", "fecha1", "fecha2")
for a in ([], ["-r", "-C", "3"], ["-m", "-n", "@dns", "-N", "x"], ["-s", "-n", "@url", "-N", "y"], ["-7"],
          ["-t"], ["-z"], ["-m"], ["-C", "x"], ["-r", "-t"], ["-C", "5000"], ["-m", "-n", "@q", "-N", "a"],
          ["-x", "-s", "-n", "@dns", "-N", "0"]):
    caso(a, modos=TODOS)

print(f"uuidgen: {iguais}/{total} casos iguais ao C" + (f"; {problemas} problemas nos UUIDs do Rust" if problemas else ""))
sys.exit(0 if iguais == total and not problemas else 1)
