#!/usr/bin/env python3
"""hexdump e hd: compara o Rust com o hexdump do util-linux em C.

- 2.41.4 (o do Void): compilado aqui em /tmp/ul2-ref/src241 (padrão do Rust);
- 2.39.3: o /usr/bin/hexdump do Ubuntu, contra o Rust com NULA_UL_COMPAT=2.39.

Compara stdout, stderr e código de saída em LC_ALL=C e C.UTF-8, com stdout/stderr normais,
cheios (/dev/full) e fechados. Entra: todas as opções (-b -X -c -C -d -o -x -e -f -n -s -v),
formatos -e sorteados (conversões d i o u x X c e f g E G s _a _A _c _p _u, flags, largura,
precisão, contagens, textos com escapes, formatos errados), arquivos aleatórios, repetidos
(linhas "*"), grandes, vazios, faltando, diretório, stdin por cano e por arquivo.

Variáveis: NULA_HD_C241, NULA_HD_C239, NULA_RS, NULA_SEMENTE (padrão 2222), NULA_N (formatos
sorteados, padrão 400), NULA_VERBOSO=1.
"""
import os
import random
import struct
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import RS

W = "/tmp/ul2-hd"
C241 = os.environ.get("NULA_HD_C241", "/tmp/ul2-ref/src241/hexdump")
C239 = os.environ.get("NULA_HD_C239", "/usr/bin/hexdump")
VERBOSO = os.environ.get("NULA_VERBOSO") == "1"
random.seed(int(os.environ.get("NULA_SEMENTE", "2222")))
N = int(os.environ.get("NULA_N", "400"))

# pastas com "hexdump" e "hd" de cada um (o C escolhe o formato pelo nome)
for d, alvo in (("rs", RS), ("c241", C241), ("c239", C239)):
    os.makedirs(f"{W}/{d}", exist_ok=True)
    for nome in ("hexdump", "hd"):
        l = f"{W}/{d}/{nome}"
        if os.path.lexists(l):
            os.unlink(l)
        os.symlink(alvo, l)

D = f"{W}/dados"
os.makedirs(D, exist_ok=True)


def grava(nome, dados):
    p = f"{D}/{nome}"
    with open(p, "wb") as f:
        f.write(dados)
    return p


r = random.Random(7)
ARQ = {}
for n in (0, 1, 2, 3, 4, 7, 8, 15, 16, 17, 31, 32, 33, 63, 100, 255, 1000, 4103):
    ARQ[f"al{n}"] = grava(f"al{n}", bytes(r.randrange(256) for _ in range(n)))
ARQ["todos"] = grava("todos", bytes(range(256)) * 2)
ARQ["zeros"] = grava("zeros", bytes(1000))
ARQ["rep"] = grava("rep", (b"abcdefghijklmnop" * 10) + b"xyz" + (b"abcdefghijklmnop" * 5) + bytes(16) * 4 + b"fim\n")
ARQ["rep32"] = grava("rep32", bytes(r.randrange(256) for _ in range(16)) * 40)
ARQ["texto"] = grava("texto", b"Linha um\nlinha\tdois\r\n\x00\x07\x08\x0c\x0b\x7f\x1b fim\n" * 3)
ARQ["dbl"] = grava("dbl", b"".join(struct.pack("<d", x) for x in (
    0.0, -0.0, 1.0, -1.5, 3.141592653589793, 1e300, -1e-300, 5e-324, 1e16, 123456789.125, 0.5, 2.5,
    float("inf"), float("-inf"), float("nan"), 1e-5, 9.9999999e-5, 123.456e10, 1e21, 6.02214076e23)))
ARQ["flt"] = grava("flt", b"".join(struct.pack("<f", x) for x in (
    0.0, 1.0, -2.5, 3.14159, 1e30, -1e-30, float("inf"), float("nan"), 0.1, 100000.0)))
ARQ["grande"] = grava("grande", bytes(r.randrange(256) for _ in range(300000)))
ARQ["grande_rep"] = grava("grande_rep", (bytes(r.randrange(256) for _ in range(64)) * 4000) + b"x")
ARQ["fmt1"] = grava("fmt1", b'# comentario\n\n  "%07.7_Ax\\n"\n"%07.7_ax " 8/2 "%04x " "\\n"\n')
ARQ["fmt2"] = grava("fmt2", b'"%08.8_ax  " 8/1 "%02x " "  " 8/1 "%02x "\n"  |" 16/1 "%_p" "|\\n"\n')
ARQ["fmt3"] = grava("fmt3", b'4/1 "%3d" "\\n\n')
ARQ["fmt4"] = grava("fmt4", b'"%x"\n"%c"\n\t# outro\n"%_u "\n')
FALTA = f"{D}/nao-existe"
DIR = D


def roda(exe, argv, env, stdin, modo):
    """stdin: bytes (cano) ou caminho (arquivo)."""
    kw = {}
    if isinstance(stdin, str):
        fin = open(stdin, "rb")
        kw["stdin"] = fin
    else:
        fin = None
        kw["input"] = stdin
    sai_out = subprocess.PIPE
    sai_err = subprocess.PIPE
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
    elif modo == "fecha0":
        pre = lambda: os.close(0)
    try:
        p = subprocess.run(argv, executable=exe, env=env, stdout=sai_out, stderr=sai_err,
                           preexec_fn=pre, timeout=30, **kw)
        return p.stdout, p.stderr, p.returncode
    except subprocess.TimeoutExpired:
        return b"", b"TIMEOUT", -999
    finally:
        if fin:
            fin.close()
        if full:
            full.close()


iguais = total = 0
difs = 0
instaveis = 0   # o próprio C muda de uma execução pra outra (lê memória fora da string)


def caso(args, stdin=b"", nome="hexdump", modos=("normal",), versoes=("241", "239")):
    global iguais, total, difs, instaveis
    for ver in versoes:
        cdir = f"{W}/c{ver}"
        if ver == "239" and "-X" in args:
            pass  # o 2.39 não tem -X: os dois têm de dar o mesmo erro
        for loc in ("C", "C.UTF-8"):
            for modo in modos:
                env = {"PATH": "/usr/bin:/bin", "LC_ALL": loc, "NULA_UTILLINUX_C": cdir}
                if ver == "239":
                    env["NULA_UL_COMPAT"] = "2.39"
                argv = [nome] + list(args)
                rc = roda(f"{cdir}/{nome}", argv, env, stdin, modo)
                rr = roda(f"{W}/rs/{nome}", argv, env, stdin, modo)
                if rc != rr:
                    outras = [roda(f"{cdir}/{nome}", argv, env, stdin, modo) for _ in range(3)]
                    if any(o != rc for o in outras):
                        instaveis += 1
                        continue
                total += 1
                if rc == rr:
                    iguais += 1
                else:
                    difs += 1
                    if VERBOSO or difs <= 25:
                        print(f"DIFERENTE [{ver} {loc} {modo}] {argv!r} stdin={stdin if isinstance(stdin, str) else len(stdin)}")
                        for k, n in enumerate(("stdout", "stderr", "saída")):
                            if rc[k] != rr[k]:
                                print(f"  {n} C : {rc[k]!r}"[:400])
                                print(f"  {n} RS: {rr[k]!r}"[:400])


TODOS = ("normal", "full1", "full2", "fecha1", "fecha2")
PEQ = [ARQ[k] for k in ("al0", "al1", "al3", "al15", "al16", "al17", "al33", "al100", "todos", "rep", "texto")]

# 1. opções prontas sobre vários arquivos
OPCS = [[], ["-b"], ["-X"], ["-c"], ["-C"], ["-d"], ["-o"], ["-x"], ["-v"], ["-C", "-v"], ["-b", "-c"],
        ["-x", "-C"], ["-X", "-d", "-o"], ["--canonical"], ["--one-byte-hex"], ["--one-byte-octal"],
        ["--two-bytes-decimal", "--no-squeezing"], ["--one-byte-char"], ["--two-bytes-octal"],
        ["--two-bytes-hex"]]
for o in OPCS:
    for a in PEQ:
        caso(o + [a])
    caso(o, stdin=open(ARQ["texto"], "rb").read())
    for nome in ("hd",):
        caso(o + [ARQ["rep"]], nome=nome)
        caso(o + [ARQ["al17"]], nome=nome)
for a in (ARQ["zeros"], ARQ["rep32"], ARQ["al1000"], ARQ["al4103"]):
    for o in ([], ["-C"], ["-v"], ["-c"], ["-C", "-v"]):
        caso(o + [a])
        caso(o + [a], nome="hd")

# 2. -n e -s
NUMS = ["0", "1", "5", "15", "16", "17", "100", "1K", "0x10", "010", "1KiB", "1KB", "1kb", "1.5K",
        "0.5K", "1.05K", "1.K", "1.", "abc", "-1", "", " 5", "+7", "18446744073709551615",
        "18446744073709551616", "99999999999999999999", "1E", "1ZiB", "2YB", "1 K", "0x", "08",
        "1.0K", "3.25M", "1Q", "1KiBx", "0.0001G", "12b", "5Mi"]
for n in NUMS:
    caso(["-n", n, ARQ["al100"]])
    caso(["-s", n, ARQ["al100"]])
    caso(["-C", "-s", n, "-n", "20", ARQ["al1000"]])
    caso([f"--length={n}", "-C", ARQ["rep"]])
for s in ("0", "1", "16", "17", "99", "100", "101", "150", "250"):
    caso(["-C", "-s", s, ARQ["al100"], ARQ["al33"], ARQ["al17"]])
    caso(["-s", s, "-n", "40", ARQ["al100"], FALTA, ARQ["al33"]])
    caso(["-C", "-s", s], stdin=ARQ["al100"])          # stdin é arquivo: fseek funciona
    caso(["-C", "-s", s], stdin=open(ARQ["al100"], "rb").read())  # cano: Illegal seek
    caso(["-c", "-s", s, "-n", "3"], stdin=ARQ["al100"])

# 3. arquivos que falham, diretório, vários
for args in ([FALTA], [FALTA, FALTA], [FALTA, ARQ["al17"]], [ARQ["al17"], FALTA], [DIR], [DIR, ARQ["al3"]],
             ["-C", DIR], ["-s", "4", FALTA], ["-s", "4", FALTA, FALTA], ["-"], ["-C", "--", "-x"],
             [ARQ["al0"], ARQ["al0"]], [ARQ["al3"], ARQ["al3"], ARQ["al3"]], ["-C", ARQ["al7"], ARQ["al8"], ARQ["al1"]],
             ["-n", "5", ARQ["al3"], ARQ["al3"], ARQ["al3"]], [ARQ["al15"], "-C", ARQ["al17"]],
             ["-z"], ["--nada"], ["-e"], ["-n"], ["-s"], ["-f"], ["--length"], ["-f", FALTA], ["-f", DIR],
             ["--format"], ["-e", ""], ["-e", " "], ["--colo"], ["--canon", ARQ["al3"]], ["--le=5", ARQ["al17"]],
             ["-Cv", ARQ["al3"]], ["-vn3", ARQ["al17"]], ["-n3s2", ARQ["al17"]]):
    caso(args)
    caso(args, nome="hd")
caso([], stdin=b"")
caso(["-C"], stdin=b"")
caso([], stdin=b"x" * 5000)

# 4. -f
for f in ("fmt1", "fmt2", "fmt3", "fmt4"):
    caso(["-f", ARQ[f], ARQ["al33"]])
    caso(["-f", ARQ[f], "-C", ARQ["texto"]])
    caso(["-e", '"x"', "-f", ARQ[f], ARQ["al3"]])

# 5. formatos -e fixos (bons e ruins)
FIXOS = [
    '"%07.7_Ax\\n"', '"%07.7_ax " 16/1 "%02x" "\\n"', '"%_ad: " 4/1 "%3u" "\\n"', '"%_Ao\\n" "%_ao "',
    '4/1 "%c" "\\n"', '"%x"', '"%d"', '"%i "', '"%o"', '"%X|"', '1/1 "%d "', '1/2 "%d "', '1/4 "%d "',
    '1/8 "%d "', '1/8 "%x "', '1/2 "%u "', '1/1 "%o "', '1/4 "%e\\n"', '1/8 "%e\\n"', '"%f\\n"',
    '"%g\\n"', '"%E\\n"', '"%G\\n"', '1/4 "%f\\n"', '1/4 "%g\\n"', '"%.3s|"', '1/5 "%5s|"', '1/3 "%.3s"',
    '"%_c "', '"%_p"', '"%_u "', '"%4_c"', '"%-4_u|"', '"%_A"', '"%_Ad"', '"%_a"', '"%_aq"', '"%_q"',
    '"%q"', '"%"', '"%5"', '"abc\\', '"%_"', '"x"', '"\\n"', '"\\a\\b\\f\\n\\r\\t\\v\\q\\\\"', '3/1 "x"',
    '2/1 "%x %x"', '1/3 "%c"', '1/3 "%d"', '1/3 "%e"', '1/2 "%_c"', '1/2 "%_p"', '"%s"', '"%5s"', '"%.s"',
    '"%.0s|"', '5', '5/', '/', '"a" 2', '4 "%x"', '4/2', '"abc', 'abc', '"%x"x', '9999999999999999999/1 "%x"',
    '2147483648/1 "%x"', '1/99999999999999999999 "%x"', '"%.99999999999999999999s"', '"%-08x|"',
    '"%+d "', '"% d "', '"%#x "', '"%#o "', '"%#X "', '"%08.3d "', '"%-+8d|"', '"%#.0o "', '"%.0d "',
    '"%+.3e "', '"%#g "', '"%#.0f "', '"%010.4f "', '"%-12.5G|"', '"% .2E "', '"%+f "', '"%05c|"',
    '"%-3c|"', '"%5.2c|"', '"%#c"', '"%+s"', '1/1 "%#5_u|"', '"%07_c|"', '"%.3_p"', '"%_Lx"', '"%x_L[red]"',
    '"%5.3.2d"', '"%..3d"', '"%3$d"', '"%*d"', '"%hd"', '"%ld"', '"%lld"', '"%n"', '"%p"', '"%a"',
    '"%%"', '"100%% "', '"%x%%"', '"%x\\"%x"', '0 "%x"', '0/4 "%x"', '"%_Ax" "%x"', '"%x" "%_Ax\\n"',
    '"%_Ad\\n" "%_Ao\\n"', '1/4 "%s"', '1/4 "%.2s|"', '1/2 "%.5s"', '"%.3s%.2s|"', '"%3.3s|" "%-5.2s|"',
    '2 "%x " "\\n"', '2/2 "%04x " "\\n"', '"%x " 3 "%c"', '16/1 "%02x " "\\n"', '8/2 " %d" "|\\n"',
    '"%07.7_ax " 8/2 "%04x " "\\n"', '"%08.8_ax  " 8/1 "%02x " "  " 8/1 "%02x "',
]
for f in FIXOS:
    for a in (ARQ["al17"], ARQ["texto"], ARQ["dbl"]):
        caso(["-e", f, a])
    caso(["-e", f, "-e", '"%_Ax\\n"', ARQ["al3"]])
    caso(["-v", "-e", f, ARQ["rep"]])
for a in (ARQ["dbl"], ARQ["flt"]):
    for f in ('"%e\\n"', '"%.17g\\n"', '"%f\\n"', '"%.0f\\n"', '"%40.30e\\n"', '"%#G\\n"', '"%.1g\\n"',
              '1/4 "%e\\n"', '1/4 "%.9g\\n"', '1/4 "%a\\n"', '"%-+20.3E|\\n"', '"%020f\\n"', '"%.300f\\n"',
              '"% 015.3g|\\n"', '"%+08.0f|\\n"', '"%.10e\\n"', '"%g\\n"', '"%.20G\\n"'):
        caso(["-e", f, a])

# 6. formatos sorteados
CONVS = ["d", "i", "o", "u", "x", "X", "c", "e", "f", "g", "E", "G", "s", "_ad", "_ao", "_ax", "_Ad", "_Ax",
         "_c", "_p", "_u"]
TEXTOS = ["", " ", "  ", ":", "|", "\\n", "\\t", "abc", " - ", "%%", "\\\\"]


def sorteia_conv():
    c = random.choice(CONVS)
    flags = "".join(random.choice("-+ #0") for _ in range(random.choice((0, 0, 1, 2))))
    larg = random.choice(["", "", "1", "3", "8", "12"])
    prec = random.choice(["", "", "", ".0", ".1", ".3", ".8"])
    if c == "s" and not prec:
        prec = random.choice([".1", ".2", ".4"])
    return "%" + flags + larg + prec + c


def sorteia_unidade():
    corpo = random.choice(TEXTOS) + sorteia_conv() + random.choice(TEXTOS)
    if random.random() < 0.3:
        corpo += sorteia_conv() + random.choice(TEXTOS)
    pre = ""
    x = random.random()
    if x < 0.3:
        pre = f"{random.choice((1, 2, 3, 4, 8, 16))}/{random.choice((1, 2, 4, 8))} "
    elif x < 0.45:
        pre = f"{random.choice((1, 2, 3, 4, 8))} "
    elif x < 0.55:
        pre = f"/{random.choice((1, 2, 4, 8))} "
    return pre + '"' + corpo + '"'


arqs_sorteio = [ARQ[k] for k in ("al0", "al1", "al7", "al17", "al33", "al100", "texto", "dbl", "rep", "rep32")]
for _ in range(N):
    args = []
    for _ in range(random.choice((1, 1, 2, 3))):
        args += ["-e", " ".join(sorteia_unidade() for _ in range(random.choice((1, 2, 3))))]
    if random.random() < 0.2:
        args.insert(0, "-v")
    if random.random() < 0.15:
        args += ["-n", str(random.choice((0, 1, 5, 20, 50)))]
    if random.random() < 0.15:
        args += ["-s", str(random.choice((1, 3, 16, 40)))]
    if random.random() < 0.1:
        args.insert(0, random.choice(("-C", "-x", "-c", "-b")))
    caso(args + [random.choice(arqs_sorteio)])

# 7. grandes (só 2.41: o resultado é o mesmo código nas duas)
for o in ([], ["-C"], ["-v", "-C"], ["-x"], ["-e", '16/1 "%02x" "\\n"'], ["-c"], ["-v", "-d"]):
    caso(o + [ARQ["grande"]], versoes=("241",))
    caso(o + [ARQ["grande_rep"]], versoes=("241",))
caso(["-C"], stdin=open(ARQ["grande"], "rb").read(), versoes=("241",))

# 8. saída cheia ou fechada
for args, entrada in (([ARQ["al17"]], b""), (["-C", ARQ["al100"]], b""), (["-C"], b"abc"), ([], b""),
                      (["-z"], b""), ([FALTA], b""), (["-e", '"%"'], b""), (["-e", '1/3 "%c"'], b""),
                      (["-n", "x"], b""), (["-C", ARQ["grande"]], b""), (["-s", "3"], b"abcdef"),
                      ([DIR], b""), (["-f", FALTA], b"")):
    caso(args, stdin=entrada, modos=TODOS)
    caso(args, stdin=entrada, modos=TODOS, nome="hd")
# stdin fechado
caso([], modos=("fecha0",))
caso(["-C", "-n", "4"], modos=("fecha0",))
caso(["-s", "1"], modos=("fecha0",))
caso([ARQ["al3"]], modos=("fecha0",))

print(f"hexdump: {iguais}/{total} casos iguais ao C ({instaveis} fora da conta: o C dá saída diferente a cada execução)")
sys.exit(0 if iguais == total else 1)
