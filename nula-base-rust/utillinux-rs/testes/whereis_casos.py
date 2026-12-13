#!/usr/bin/env python3
"""whereis: monta uma árvore falsa em /tmp/ul-whereis (bin/, man/man1, man/man8, src/, info) e
compara com o whereis em C: -b -m -s -u -B -M -S -f -g -l, PATH e MANPATH diferentes, nomes
com caminho, sufixos (.gz, .1, .c, ,v), globs e erros. Também roda alguns casos com as pastas
reais do sistema (/usr/bin etc.).
O nome vazio ("") fica de fora: no 2.39 o C imprime lixo da pilha (patbuf sem iniciar, defeito
corrigido no 2.41, que zera o patbuf); o Rust segue o 2.41.
Uso: python3 testes/whereis_casos.py [quantidade_aleatória]   (padrão 1500)"""
import os
import random
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import Placar

P = Placar("whereis")
R = "/tmp/ul-whereis"
subprocess.run(["rm", "-rf", R])
for d in ["bin", "sbin", "man/man1", "man/man8", "man/man3", "src/proj", "src/outro", "info", "vazio",
          "bin2", "link_alvo"]:
    os.makedirs(os.path.join(R, d))
arqs = {
    "bin": ["ls", "cat", "foo", "foo.sh", "foo-bar", "x", "ls.old", "LS", "ação", "com espaço"],
    "sbin": ["foo", "mount", "fsck.ext4"],
    "bin2": ["foo", "cat"],
    "man/man1": ["ls.1", "ls.1.gz", "foo.1", "foo.1.bz2", "cat.1", "x.1x", "ação.1"],
    "man/man8": ["mount.8", "foo.8.gz", "fsck.ext4.8"],
    "man/man3": ["printf.3", "foo.3p"],
    "src/proj": ["foo.c", "foo.h", "foo,v", "ls.c"],
    "src/outro": ["cat.c", "mount.c"],
    "info": ["foo.info", "foo.info.gz", "ls.info-1"],
}
for d, nomes in arqs.items():
    for n in nomes:
        open(os.path.join(R, d, n), "w").close()
os.chmod(os.path.join(R, "bin", "ls"), 0o755)
os.symlink(os.path.join(R, "bin"), os.path.join(R, "binlink"))

B = [R + "/bin", R + "/sbin", R + "/bin2", R + "/binlink", R + "/vazio", R + "/nao-existe", R + "/bin/ls"]
M = [R + "/man", R + "/man/man1", R + "/man/*", R + "/info", R + "/vazio"]
S = [R + "/src", R + "/src/*", R + "/src/proj", R + "/vazio"]
NOMES = ["ls", "cat", "foo", "foo.sh", "x", "mount", "fsck.ext4", "printf", "nada", "ação", "com espaço",
         "/usr/bin/ls", "./foo", "foo.c", "ls.1", "fo*", "*", "?s", "[cf]*", "LS", "foo,v", "-", "s.c"]

ENV = {"PATH": f"{R}/bin:{R}/sbin:/usr/bin:/bin", "MANPATH": f"{R}/man:{R}/info"}

fixos = [
    [], ["-h"], ["--help"], ["-V"], ["-x"], ["--bogus"], ["-l"], ["-b", "-l"], ["-m", "-l"], ["-s", "-l"],
    ["-B"], ["-M"], ["-S"], ["-f"], ["-B", "-f"], ["-B", R + "/bin", "-f"], ["-bm", "ls"], ["-bms", "ls"],
    ["-u", "ls"], ["-u", "-b", "foo"], ["-B", R + "/bin", "-f", "ls", "foo"], ["-B", R + "/bin", R + "/sbin", "-f", "foo"],
    ["-M", R + "/man/man1", "-f", "ls"], ["-S", R + "/src/proj", "-f", "foo"], ["-l", "-B", R + "/bin", "-f"],
    ["-B", R + "/bin", "-M", R + "/man/man1", "-S", R + "/src/proj", "-f", "foo"],
    ["-B", R + "/bin", "-l"], ["-g", "fo*"], ["-g", "-B", R + "/bin", "-f", "f*"], ["-g", "-b", "-B", R + "/bin", "-f", "[lc]*"],
    ["-hb"], ["-bh"], ["-bV"], ["-Vb"], ["-lb", "ls"], ["-B", R + "/bin", "-l", "-f", "ls"], ["ls", "-B", R + "/bin", "-f", "cat"],
    ["ls", "-b", "cat"], ["-b", "ls", "-m", "cat"], ["-", "ls"], ["--", "ls"], ["-B", R + "/nao-existe", "-f", "ls"],
    ["-B" + R + "/bin", "-f", "ls"], ["-uBf", "ls"],
]
for a in fixos:
    P.caso("whereis", a, env_extra=ENV)
    P.caso("whereis", a, env_extra={"PATH": "/usr/bin:/bin"})

# com as pastas de verdade do sistema
for nome in ["ls", "bash", "sh", "mount", "getopt", "passwd", "printf", "libc.so.6", "python3", "zzz-nada", "gcc"]:
    for op in [[], ["-b"], ["-m"], ["-s"], ["-u"], ["-bm"]]:
        P.caso("whereis", op + [nome])
P.caso("whereis", ["-l"])
P.caso("whereis", ["-l"], env_extra={"MANPATH": "/usr/share/man:/nao/existe::/usr/local/man"})

rnd = random.Random(4242)
N = int(sys.argv[1]) if len(sys.argv) > 1 else 1500
for _ in range(N):
    args = []
    for _ in range(rnd.randint(0, 3)):
        args.append(rnd.choice(["-b", "-m", "-s", "-u", "-g", "-l", "-bm", "-ms", "-bu"]))
    for flag, pool in (("-B", B), ("-M", M), ("-S", S)):
        if rnd.random() < 0.4:
            args.append(flag)
            args += rnd.sample(pool, rnd.randint(0, 3))
            if rnd.random() < 0.8:
                args.append("-f")
    args += rnd.sample(NOMES, rnd.randint(0, 3))
    if rnd.random() < 0.1:
        rnd.shuffle(args)
    env = dict(ENV)
    if rnd.random() < 0.2:
        env["PATH"] = rnd.choice([f"{R}/bin2:{R}/binlink", "", f"::{R}/bin:/nao", f"{R}/bin/ls"])
    if rnd.random() < 0.2:
        env["MANPATH"] = rnd.choice(["", ":", f"{R}/man/man8", f"{R}/man:{R}/man"])
    P.caso("whereis", args, env_extra=env, locales=(rnd.choice(["C", "C.UTF-8"]),))

sys.exit(P.fim())
