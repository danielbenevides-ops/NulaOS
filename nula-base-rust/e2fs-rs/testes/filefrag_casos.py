"""Casos do filefrag: rodar dentro do testes/ns.sh (as imagens montadas). Só lê (o -s faz
fsync, que não muda nada que se veja).
  bash testes/ns.sh python3 -I testes/filefrag_casos.py      (NULA_SEMENTE muda a semente)"""
import os, random, shlex, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import Placar, NOBODY

subprocess.run([sys.executable, "-I", os.path.join(os.path.dirname(os.path.abspath(__file__)), "fixtures.py")], check=True)
os.sync()
rnd = random.Random(int(os.environ.get("NULA_SEMENTE", "777")))
M = "/tmp/e2-mnt"
ENV = {"NULA_E2FS_C": os.environ.get("NULA_C_DIR", "/tmp/e2-cbin")}
p = Placar("filefrag")


def c(args, **kw):
    e = dict(ENV); e.update(kw.pop("env", {}))
    p.caso("filefrag", args, env_extra=e, **kw)


arqs = []
for fs in ("ext4", "ext2", "ext4k1", "tmpfs", "ramfs"):
    base = f"{M}/{fs}/t"
    for n in ("a.txt", "vazio", "esparso", "esparso_pouco", "frag_a", "frag_b", "grande", "fallocado", "meio_fallocado",
              "com_xattr", "buraco_fim", "d1", "muitos", "imut", "pequeno_inline", "indireto", "ind_a", "ind_b",
              "link_arq", "link_quebrado", "link_pasta", "fifo_nao", "sem_perm", "chardev", "nao_existe", "com espaco"):
        if os.path.lexists(f"{base}/{n}") or n == "nao_existe":
            arqs.append(f"{base}/{n}")
    arqs.append(base)
arqs += ["/proc/version", "/dev/null", "", "/tmp/e2-mnt/ext4/t/a.txt/"]

opcoes = ["", "-v", "-e", "-E", "-x", "-s", "-k", "-b512", "-b4096", "-b1k", "-b2K", "-b1M", "-b", "-X", "-ve", "-vX", "-eX",
          "-B", "-Bv", "-Be", "-BX", "-Bk", "-Bb512", "-P", "-vP", "-xv", "-sv", "-ek", "-e -b8192", "-v -v", "-b0", "-bk",
          "-b1g", "-b3", "-b4095", "-Bs", "-EX", "-e -k -X"]

# 1) cada arquivo com cada opção
for a in arqs:
    for o in opcoes:
        c(shlex.split(o) + [a])
# 2) vários arquivos de uma vez (as larguras e o "Filesystem type" dependem dos anteriores)
for _ in range(300):
    o = shlex.split(rnd.choice(opcoes))
    if rnd.random() < 0.3:
        o += shlex.split(rnd.choice(opcoes))
    es = rnd.sample(arqs, rnd.randint(2, 6))
    args = o + es
    if rnd.random() < 0.2:
        rnd.shuffle(args)
    c(args)
# 3) erros de opção, -b grande, sem arquivo, -V (vai pro C), POSIXLY_CORRECT
al = f"{M}/ext4/t/esparso"
for a in (["-Z", al], [], ["-v"], ["-b2G", al], ["-b2g", al], ["-b1025M", al], ["-b-1", al], ["-b99999999999999999999", al],
          ["-b1073741824", al], ["-b1073741825", al], ["-b 4096", al], ["-b", "4096", al], ["-V"], ["-Vv"], ["-vV", al], ["-V", al],
          ["--", al], ["--", "-v"], [al, "-v"], ["-?"], ["--help"], ["-bxyz", al], ["-b0x400", al], ["-b010", al]):
    c(a)
    c(a, env={"POSIXLY_CORRECT": "1"})
for a0 in ("/usr/sbin/filefrag", "./filefrag", "filefrag"):
    c(["-Z"], argv0=a0)
    c(["-b2G", al], argv0=a0)
# 4) usuário nobody (FIBMAP pede root; sem permissão de leitura)
for fs in ("ext4", "ext2", "tmpfs"):
    b = f"{M}/{fs}/t"
    for a in ([b + "/a.txt"], ["-B", b + "/a.txt"], ["-Bv", b + "/esparso"], ["-v", b + "/sem_perm"], ["-e", b + "/esparso_pouco"],
              ["-E", b + "/esparso_pouco"], ["-x", b + "/com_xattr"]):
        if os.path.lexists(a[-1]):
            c(a, wrapper=NOBODY)
sys.exit(p.fim())
