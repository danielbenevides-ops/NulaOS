# Compara lsmod C x Rust com /proc/modules e /sys/module falsos (unshare -m + mount --bind).
# Cada cenário é um diretório com proc/modules e sys/module/<nome>/{refcnt,coresize,holders/}.
# Também roda uma vez com o /proc e o /sys reais da máquina.
# Uso (como root): python3 -I lsmod.py [N_cenarios]
import os, random, shutil, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import Placar, KMOD_C, KMOD_R, LOCAIS, anota

N = int(sys.argv[1]) if len(sys.argv) > 1 else 300
W = "/tmp/km-lsm"
rnd = random.Random(7)
# monta os falsos e executa com o argv[0] pedido (bash: exec -a)
SH = 'd=$1; b=$2; a0=$3; shift 3; mount --bind "$d/proc" /proc && mount --bind "$d/sys" /sys && exec -a "$a0" "$b" "$@"'


def roda(binario, d, argv, loc):
    e = dict(os.environ)
    e.pop("KMOD_LOG", None)
    e["LC_ALL"] = loc
    if d is None:
        cmd = ["bash", "-c", 'b=$1; a0=$2; shift 2; exec -a "$a0" "$b" "$@"', "x", binario, *argv]
    else:
        cmd = ["unshare", "-m", "bash", "-c", SH, "x", d, binario, *argv]
    p = subprocess.run(cmd, env=e, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    return p.returncode, p.stdout, p.stderr


P = Placar("lsmod")


def caso(d, argv=("lsmod",)):
    for loc in LOCAIS:
        c = roda(KMOD_C, d, list(argv), loc)
        r = roda(KMOD_R, d, list(argv), loc)
        if c == r:
            P.ok += 1
        else:
            P.bad += 1
            anota(list(argv), ((str(c[0]).encode(), str(r[0]).encode()), (c[1], r[1]), (c[2], r[2])))
            if P.mostrados < 10:
                P.mostrados += 1
                print(f"DIFERENTE [{loc}] {d} {argv}")
                for n, a, b in zip(("saida", "stdout", "stderr"), c, r):
                    if a != b:
                        print(f"  {n}: C={a[:400]!r}\n  {n}: R={b[:400]!r}")


LETRAS = "abcdefghijklmnopqrstuvwxyz0123456789_-"


def nome():
    n = "".join(rnd.choice(LETRAS) for _ in range(rnd.randint(1, 30)))
    return n


def cenario(i):
    d = f"{W}/s{i}"
    os.makedirs(f"{d}/proc")
    os.makedirs(f"{d}/sys/module")
    if rnd.random() < 0.03:
        return d  # sem /proc/modules
    n = rnd.choice([0, 1, 2, 5, 20, 80, 200])
    nomes = list(dict.fromkeys(nome() for _ in range(n)))
    linhas = []
    for nm in nomes:
        tam = rnd.choice([0, 4096, 16384, rnd.randint(0, 99999999), rnd.randint(0, 2**40)])
        ref = rnd.choice([0, 1, 2, 17, -1, rnd.randint(0, 9999)])
        hold = rnd.sample(nomes, min(len(nomes), rnd.choice([0, 0, 1, 2, 4])))
        estado = rnd.choice(["Live", "Live", "Loading", "Unloading"])
        usado = ",".join(hold) + "," if hold else "-"
        l = f"{nm} {tam} {ref} {usado} {estado} 0x{rnd.randint(0, 2**64 - 1):016x}"
        if rnd.random() < 0.1:
            l += " (" + rnd.choice(["O", "OE", "P", "POE", "F", "C"]) + ")"
        r = rnd.random()
        if r < 0.02:
            l = nm  # linha só com o nome
        elif r < 0.04:
            l = f"{nm} abc"
        elif r < 0.05:
            l = f"{nm} {tam}"
        elif r < 0.06:
            l = nm + " " + "x" * rnd.randint(4000, 9000)  # maior que o buffer do fgets
        elif r < 0.07:
            l = ""
        linhas.append(l)
        s = f"{d}/sys/module/{nm}"
        if rnd.random() < 0.9:
            os.makedirs(s)
            if rnd.random() < 0.9:
                open(f"{s}/refcnt", "w").write(rnd.choice([f"{ref}\n", f"{ref}", "abc\n", "", f"{rnd.randint(0, 99)}\n"]))
            if rnd.random() < 0.8:
                open(f"{s}/coresize", "w").write(rnd.choice([f"{tam}\n", f"{tam}", "x\n", "", f"{rnd.randint(0, 2**33)}\n"]))
            if rnd.random() < 0.85:
                os.makedirs(f"{s}/holders")
                for h in hold:
                    if rnd.random() < 0.9:
                        open(f"{s}/holders/{h}", "w").close()
            if rnd.random() < 0.3:
                open(f"{s}/initstate", "w").write(rnd.choice(["live\n", "coming\n", "going\n"]))
    fim = "\n" if rnd.random() < 0.9 else ""
    open(f"{d}/proc/modules", "w").write("\n".join(linhas) + (fim if linhas else ""))
    return d


shutil.rmtree(W, ignore_errors=True)
os.makedirs(W)
ARGS = [["lsmod"]] * 6 + [["lsmod", "-v"], ["lsmod", "-vv"], ["lsmod", "--verbose"], ["lsmod", "-v", "-v"]]
for i in range(N):
    caso(cenario(i), random.Random(i).choice(ARGS))
d0 = cenario(N + 1)
for a in [["lsmod", "-h"], ["lsmod", "x"], ["lsmod", "--help"], ["lsmod", "a", "b"], ["lsmod", "-V"], ["lsmod", "--version"],
          ["lsmod", "-x"], ["lsmod", "--hel"], ["lsmod", "--verb"], ["lsmod", "--ver"], ["lsmod", "-v", "x"], ["lsmod", "--", "x"],
          ["lsmod", "--"], ["lsmod", "-hv"], ["lsmod", "-vh"], ["lsmod", "--help=1"], ["lsmod", "-"], ["lsmod", "x", "-v"]]:
    caso(d0, a)
caso(None)  # /proc e /sys reais
ok = P.fim()
sys.exit(0 if ok else 1)
