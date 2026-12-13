# Mede tempo (hyperfine no núcleo 3) e pico de memória (ru_maxrss, menor de 5) do kmod C e do
# nula-kmod. O lsmod roda num namespace (unshare -m) com /proc/modules e /sys falsos de tamanho
# realista (o kernel desta máquina não tem módulos).
# Uso (como root): python3 -I medir.py [cenario...]   (sem argumento: todos)
# Resultado: tabela no stdout; JSON do hyperfine em /tmp/km-med/*.json
import json, os, random, shutil, subprocess, sys

KMOD_C = os.environ.get("KMOD_C", "/usr/bin/kmod")
KMOD_R = os.environ.get("KMOD_R", "/tmp/km-target/release/nula-kmod")
RAIZ = "/tmp/raiz-teste"
KV = "6.8.0-31-generic"
MD = f"{RAIZ}/lib/modules/{KV}"
W = os.environ.get("KM_MED", "/tmp/km-med")
RUNS = int(os.environ.get("RUNS", "100"))
rnd = random.Random(99)

shutil.rmtree(W, ignore_errors=True)
os.makedirs(f"{W}/bin")
for lado, alvo in (("c", KMOD_C), ("r", KMOD_R)):
    os.makedirs(f"{W}/bin/{lado}")
    for t in ("lsmod", "modinfo", "depmod", "modprobe"):
        os.symlink(alvo, f"{W}/bin/{lado}/{t}")

nomes = [os.path.basename(l.split(":")[0]).split(".")[0] for l in open(f"{MD}/modules.dep") if l.strip()]


def proc_falso(n):
    d = f"{W}/p{n}"
    os.makedirs(f"{d}/proc")
    os.makedirs(f"{d}/sys/module")
    esc = rnd.sample(nomes, n)
    linhas = []
    for nm in esc:
        hold = rnd.sample(esc, rnd.choice([0, 0, 0, 1, 2, 3]))
        hold = [h for h in hold if h != nm]
        tam = rnd.randint(8192, 900000)
        linhas.append(f"{nm} {tam} {len(hold)} {','.join(hold) + ',' if hold else '-'} Live 0x0000000000000000")
        s = f"{d}/sys/module/{nm}"
        os.makedirs(f"{s}/holders")
        open(f"{s}/refcnt", "w").write(f"{len(hold)}\n")
        open(f"{s}/coresize", "w").write(f"{tam}\n")
        open(f"{s}/initstate", "w").write("live\n")
        for h in hold:
            os.symlink(f"../../{h}", f"{s}/holders/{h}")
    open(f"{d}/proc/modules", "w").write("\n".join(linhas) + "\n")
    return d


P150 = proc_falso(150)
P1500 = proc_falso(1500)
os.makedirs(f"{W}/depout")
btrfs = f"{MD}/kernel/fs/btrfs/btrfs.ko.zst"
muitos = [f"{MD}/{l.split(':')[0]}" for l in rnd.sample(open(f"{MD}/modules.dep").read().splitlines(), 200)]
with open(f"{W}/muitos.txt", "w") as f:
    f.write("\n".join(muitos))

# nome, ns (diretório com proc/sys falsos ou None), argv (sem o nome da ferramenta), ferramenta
CEN = [
    ("lsmod-150", P150, [], "lsmod"),
    ("lsmod-1500", P1500, [], "lsmod"),
    ("modinfo-btrfs-arquivo", None, [btrfs], "modinfo"),
    ("modinfo-nome", None, ["-b", RAIZ, "-k", KV, "nfs"], "modinfo"),
    ("modinfo-F-alias-200", None, ["-F", "alias"] + muitos, "modinfo"),
    ("depmod-arvore-6470", None, ["-b", RAIZ, "-o", f"{W}/depout", KV], "depmod"),
    ("depmod-n-arvore", None, ["-n", "-b", RAIZ, KV], "depmod"),
    ("modprobe-c", None, ["-d", RAIZ, "-S", KV, "-c"], "modprobe"),
    ("modprobe-D-nfs", None, ["-d", RAIZ, "-S", KV, "-D", "nfs"], "modprobe"),
    ("modprobe-n-v-btrfs", None, ["-d", RAIZ, "-S", KV, "-n", "-v", "btrfs"], "modprobe"),
    ("modprobe-R-alias", None, ["-d", RAIZ, "-S", KV, "-R", "pci:v00008086d00001502sv00000000sd00000000bc02sc00i00"], "modprobe"),
]

SH = 'd=$1; shift; mount --bind "$d/proc" /proc && mount --bind "$d/sys" /sys && exec "$@"'


def cmd_ns(ns, cmd):
    return ["unshare", "-m", "bash", "-c", SH, "x", ns, *cmd] if ns else cmd


# pico de RSS medido por um ajudante em C estático (testes/rss.c): fork + exec + wait4. Um
# ajudante pequeno não "suja" o ru_maxrss do filho (com python, o fork herdaria uns 10 MB).
RSS = "/tmp/km-rss/rss"
if not os.path.exists(RSS):
    os.makedirs(os.path.dirname(RSS), exist_ok=True)
    subprocess.run(["gcc", "-O2", "-static", "-o", RSS, os.path.join(os.path.dirname(os.path.abspath(__file__)), "rss.c")], check=True)


def rss(ns, cmd):
    """menor ru_maxrss (KB) de 5 execuções"""
    v = []
    for _ in range(5):
        p = subprocess.run(cmd_ns(ns, [RSS, *cmd]), stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, check=True)
        v.append(int(p.stdout.strip().split(b"\n")[-1]))
    return min(v)


escolhidos = sys.argv[1:]
res = []
for nome, ns, argv, ferr in CEN:
    if escolhidos and nome not in escolhidos:
        continue
    runs = RUNS
    c = [f"{W}/bin/c/{ferr}", *argv]
    r = [f"{W}/bin/r/{ferr}", *argv]
    js = f"{W}/{nome}.json"
    hf = ["taskset", "-c", "3", "hyperfine", "-N", "-w", "10", "-r", str(runs), "--export-json", js,
          " ".join(c), " ".join(r)]
    subprocess.run(cmd_ns(ns, hf), check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    j = json.load(open(js))["results"]
    tc, tr = j[0]["mean"] * 1000, j[1]["mean"] * 1000
    sc, sr = j[0]["stddev"] * 1000, j[1]["stddev"] * 1000
    mc, mr = rss(ns, c), rss(ns, r)
    linha = f"| {nome:24} | C {tc:9.2f} ms ±{sc:6.2f} | Rust {tr:9.2f} ms ±{sr:6.2f} | {tc / tr:5.2f}x | RAM C {mc:6d} KB | Rust {mr:6d} KB |"
    print(linha, flush=True)
    res.append(linha)
