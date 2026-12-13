#!/usr/bin/env python3
"""namei: monta uma árvore de teste em /tmp/ul-namei (links relativos, absolutos, em cadeia,
quebrados, em laço, mais de 256 links, nomes com espaço/acento/quebra de linha, donos
diferentes, arquivos especiais) e, dentro de um `unshare -m`, um tmpfs e um bind pra testar -x.
Compara todas as combinações de -l -m -o -n -v -x com o namei em C.
Uso (como root): python3 testes/namei_casos.py"""
import itertools
import os
import subprocess
import sys

if os.environ.get("NULA_NS") != "1":
    os.environ["NULA_NS"] = "1"
    sys.exit(subprocess.call(["unshare", "-m", "--propagation", "private", sys.executable] + sys.argv))

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import Placar

P = Placar("namei")
R = "/tmp/ul-namei"
subprocess.run(["rm", "-rf", R])
os.makedirs(R + "/a/b/c")
os.makedirs(R + "/d/e")
os.makedirs(R + "/com espaço/ação")
open(R + "/a/b/c/arq", "w").close()
open(R + "/com espaço/ação/f\nnl", "w").close()
os.symlink("b/c", R + "/a/rel")
os.symlink(R + "/a/b", R + "/abs")
os.symlink("../a/rel/arq", R + "/d/updot")
os.symlink("nao-existe", R + "/quebrado")
os.symlink("laco2", R + "/laco1")
os.symlink("laco1", R + "/laco2")
os.symlink("/", R + "/raiz")
os.symlink("///a//b", R + "/barras")
os.symlink("d/e/../../a", R + "/meio")
os.symlink("arq", R + "/a/b/c/irmao")
os.makedirs(R + "/cadeia")
for i in range(300):
    os.symlink(f"l{i+1}", R + f"/cadeia/l{i}")
open(R + "/cadeia/l300", "w").close()
os.symlink("cadeia/l40", R + "/meia")
os.mkfifo(R + "/fifo")
import socket
s = socket.socket(socket.AF_UNIX)
s.bind(R + "/sock")
os.symlink("/dev/null", R + "/devnull")
os.symlink(R + "/com espaço/ação", R + "/acento")
os.chown(R + "/d", 1234, 5678)
os.chown(R + "/d/e", 65534, 65534)
os.chmod(R + "/a/b/c/arq", 0o4755)
os.chmod(R + "/a/b", 0o2750)
os.chmod(R + "/d/e", 0o1777)
os.chmod(R + "/a/b/c", 0o6644)
os.chmod(R + "/com espaço", 0o1700)
# pontos de montagem (só dentro deste namespace)
os.makedirs(R + "/mnt/t")
os.makedirs(R + "/mnt/bind")
subprocess.run(["mount", "-t", "tmpfs", "tmpfs", R + "/mnt/t"], check=True)
os.makedirs(R + "/mnt/t/dentro")
os.symlink("../bind", R + "/mnt/t/volta")
subprocess.run(["mount", "--bind", R + "/a", R + "/mnt/bind"], check=True)
os.symlink(R + "/mnt/t/dentro", R + "/paramnt")

caminhos = [R, R + "/a/b/c/arq", R + "/a/rel/arq", R + "/abs/c/irmao", R + "/d/updot", R + "/quebrado",
            R + "/laco1", R + "/raiz", R + "/barras/c", R + "/meio/rel", R + "/cadeia/l0", R + "/meia",
            R + "/fifo", R + "/sock", R + "/devnull", R + "/acento/f\nnl", R + "/com espaço", R + "/mnt/t/volta/c",
            R + "/mnt/bind/rel", R + "/paramnt", R + "//a///b//", "/", "///", "", ".", "..", "a/rel", "abs", "quebrado/x",
            R + "/a/b/c/arq/naodir", R + "/nada/mais/fundo",
            "x" * 300, R + "/" + "y" * 300 + "/z", "/etc/../etc/./hostname", "~", "-", "a/rel/../rel/arq"]
opcoes = ["-l", "-m", "-o", "-n", "-v", "-x"]
combos = [[]]
for k in range(1, 7):
    combos += [list(c) for c in itertools.combinations(opcoes, k)]
for cmb in combos:
    for c in caminhos:
        P.caso("namei", cmb + [c], cwd=R, locales=("C",))
    P.caso("namei", cmb + caminhos[:12], cwd=R, locales=("C",))
for loc in ("C", "C.UTF-8"):
    for args in [[], ["-h"], ["--help"], ["-q"], ["--modes", "--owners", "--long", "--vertical", "--mountpoints", "--nolinks", R],
                 ["--mod", R + "/a/rel"], ["--no", R + "/abs"], ["--", "-l"], ["-lmonvx", R + "/acento/f\nnl"],
                 ["-o", R + "/d/e", R + "/d/updot", "/tmp"], ["--bogus", "x"]]:
        P.caso("namei", args, cwd=R, locales=(loc,))
# /proc/self muda de PID entre um processo e outro: troca os números por N
import re
tira = lambda b: re.sub(rb"[0-9]+", b"N", b)
for c in ["/proc/self/root/tmp", "/proc/self/cwd", "/dev/stdin", "/proc/self/fd/1"]:
    for cmb in [[], ["-l"], ["-x"], ["-mov"], ["-n"]]:
        P.caso("namei", cmb + [c], cwd=R, filtro=tira)
sys.exit(P.fim())
