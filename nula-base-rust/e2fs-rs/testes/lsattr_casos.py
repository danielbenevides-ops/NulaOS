"""Casos do lsattr: rodar dentro do testes/ns.sh (as imagens montadas).
  bash testes/ns.sh python3 -I testes/lsattr_casos.py      (NULA_SEMENTE muda a semente)"""
import itertools, os, random, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import Placar, NOBODY

subprocess.run([sys.executable, "-I", os.path.join(os.path.dirname(os.path.abspath(__file__)), "fixtures.py")], check=True)
rnd = random.Random(int(os.environ.get("NULA_SEMENTE", "777")))
M = "/tmp/e2-mnt"
ENV = {"NULA_E2FS_C": os.environ.get("NULA_C_DIR", "/tmp/e2-cbin")}
p = Placar("lsattr")

def c(args, **kw):
    e = dict(ENV); e.update(kw.pop("env", {}))
    p.caso("lsattr", args, env_extra=e, **kw)

entradas = []
for fs in ("ext4", "ext2", "ext4k1", "tmpfs", "ramfs"):
    base = f"{M}/{fs}/t"
    for n in sorted(os.listdir(base)):
        if n in ("muitos", "fundo") and fs != "ext4":
            continue
        entradas.append(f"{base}/{n}")
    entradas.append(base)
    entradas.append(base + "/")
entradas += ["/proc/version", "/dev/null", "/proc/self", "/nao/existe", "", "/tmp/e2-mnt/ext4/t/a.txt/", "/proc/sys/fs/binfmt_misc", "/tmp/e2-mnt/ext4/t/d1//f1", "/tmp/e2-mnt/ext4/t/link_pasta/", "/tmp/e2-mnt/ext4/lost+found", "/tmp/e2-mnt/ext4/t/pasta_fechada/dentro"]

opcoes = ["", "-R", "-a", "-d", "-l", "-v", "-p", "-Ra", "-aR", "-Rd", "-dv", "-lv", "-lp", "-vp", "-Rlv", "-Rap", "-adlpv", "-Radlpv", "-R -a", "-l -d", "-a -l -v -p", "-p -v"]

# 1) cada entrada com algumas opções
for e in entradas:
    for o in ["", "-d", "-a", "-l", "-vp", "-dlvp"]:
        c(o.split() + [e])
# 2) combinações aleatórias de opções e várias entradas
for _ in range(220):
    o = rnd.choice(opcoes).split()
    es = rnd.sample(entradas, rnd.randint(1, 4))
    args = o + es
    if rnd.random() < 0.3:
        rnd.shuffle(args)  # o getopt da glibc permuta
    c(args)
# 3) sem argumento (pasta atual), recursivo em árvores inteiras
for fs in ("ext4", "ext2", "ext4k1", "tmpfs", "ramfs"):
    for o in ([], ["-a"], ["-R"], ["-Ra"], ["-Rd"], ["-Rlvp"], ["-d"], ["-l"]):
        c(o, cwd=f"{M}/{fs}/t")
        c(o + ["."], cwd=f"{M}/{fs}/t")
    c(["-R", "t"], cwd=f"{M}/{fs}")
    c(["-Ra", f"{M}/{fs}/t/d1"])
c(["-R", "."], cwd=f"{M}/ext4")
c(["-aR", "/tmp/e2-mnt/ext4/t/fundo"])
# 4) erros de opção, "--", POSIXLY_CORRECT, -V (vai pro C)
for a in (["-x"], ["-Z", "a"], ["-"], ["--"], ["--", "-R"], ["-R", "--", "-comeca-com-traco"], ["--help"], ["-V"], ["-Vd", "."],
          ["-dV", "a.txt"], ["a.txt", "-d"], ["-?"], ["-R", "-x", "d1"], ["-comeca-com-traco"], ["--", "-comeca-com-traco"],
          ["-dl", "nao", "a.txt", "nao2"], ["-p", "-p", "a.txt"]):
    c(a, cwd=f"{M}/ext4/t")
    c(a, cwd=f"{M}/ext4/t", env={"POSIXLY_CORRECT": "1"})
# 5) argv[0] diferente
for a0 in ("/usr/bin/lsattr", "./lsattr", "lsattr"):
    c(["-x"], argv0=a0)
    c(["/nao/existe"], argv0=a0)
# 6) sem permissão (usuário nobody)
for fs in ("ext4", "tmpfs", "ext2"):
    base = f"{M}/{fs}/t"
    for a in ([base], ["-R", base], ["-a", base + "/pasta_fechada"], [base + "/pasta_fechada/dentro"], [base + "/sem_perm"],
              ["-v", base + "/a.txt"], ["-p", base + "/sem_perm"], ["-d", base + "/pasta_so_x"], [base + "/pasta_so_x"],
              [base + "/pasta_so_x/f"], ["-Rd", base + "/d1"]):
        c(a, wrapper=NOBODY)
sys.exit(p.fim())
