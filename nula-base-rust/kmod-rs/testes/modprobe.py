# Compara modprobe C x Rust SÓ em modos que não carregam nada (-c, -D, -n, -R, -r -n,
# --show-modversions, --show-exports, erros de opção). Nada é carregado nem removido: todo
# comando gerado tem -n ou -D (ou só consulta), e a função seguro() confere isso antes de rodar.
# Cada caso roda dentro de "unshare -m" com /sys e /proc/cmdline falsos (mount --bind):
#   /sys/module/<nome>/{initstate,refcnt,holders/} escolhidos ao acaso
# e configs de modprobe.d falsas passadas com -C (arquivos e diretórios).
# Árvores de módulos: a do Ubuntu em /tmp/raiz-teste e uma sintética (elfgen.py + depmod em C)
# com dependências, softdeps, aliases e índices quebrados.
# Uso (como root): python3 -I modprobe.py [N_casos]
import os, random, re, shutil, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import KMOD_C, KMOD_R, LOCAIS, Placar, anota
from elfgen import modulo

RAIZ = os.environ.get("RAIZ", "/tmp/raiz-teste")
KV0 = os.environ.get("KVER", "6.8.0-31-generic")
MD0 = f"{RAIZ}/lib/modules/{KV0}"
N = int(sys.argv[1]) if len(sys.argv) > 1 else 300
W = "/tmp/km-mp"
rnd = random.Random(4242)
KVS = "9.9.9-sint"

SH = ('d=$1; b=$2; a0=$3; shift 3; mount --bind "$d/sys" /sys && mount --bind "$d/cmdline" /proc/cmdline && '
      'exec -a "$a0" "$b" "$@"')


def roda(binario, d, argv, env, cwd):
    e = dict(os.environ)
    for k in ("KMOD_LOG", "MODPROBE_OPTIONS"):
        e.pop(k, None)
    e.update(env)
    cmd = ["unshare", "-m", "bash", "-c", SH, "x", d, binario, *argv]
    p = subprocess.run(cmd, env=e, cwd=cwd, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                       timeout=300)
    # com -vv ou mais o C (para onde o Rust repassa) imprime endereços que mudam a cada execução
    return p.returncode, p.stdout, re.sub(rb"0x[0-9a-f]{8,}", b"0xENDERECO", p.stderr)


def seguro(argv, env):
    """Confere que o C (que roda de verdade) não vai carregar nem remover nada."""
    todos = list(argv[1:])
    if "MODPROBE_OPTIONS" in env:
        todos += env["MODPROBE_OPTIONS"].split()
    curtas = "".join(a[1:] for a in todos if a.startswith("-") and not a.startswith("--"))
    longas = [a for a in todos if a.startswith("--")]
    consulta = "c" in curtas or any(x.startswith(("--showc", "--show-c", "--show-m", "--dump", "--show-e")) for x in longas)
    seco = "n" in curtas or "D" in curtas or any(x in ("--dry-run", "--show", "--show-depends") for x in longas)
    if consulta or seco:
        return True
    if "r" in curtas or "--remove" in longas:
        return False
    return "R" in curtas or "--resolve-alias" in longas


P = Placar("modprobe")


C_QUEBROU = []


def caso(d, argv, env=None, cwd=None, sem_alvo=False):
    env = env or {}
    # sem_alvo: só para linhas sem nome de módulo (o C para em "missing parameters")
    assert sem_alvo or seguro(argv, env), argv
    for loc in LOCAIS:
        en = dict(env)
        en["LC_ALL"] = loc
        c = roda(KMOD_C, d, argv, en, cwd)
        r = roda(KMOD_R, d, argv, en, cwd)
        if c[0] < 0:
            # o C morreu com sinal (índice estragado lido sem conferir limites): não conta
            C_QUEBROU.append((argv, c[0]))
            continue
        if c == r:
            P.ok += 1
        else:
            P.bad += 1
            anota(argv, ((str(c[0]).encode(), str(r[0]).encode()), (c[1], r[1]), (c[2], r[2])))
            if P.mostrados < 12:
                P.mostrados += 1
                print(f"DIFERENTE [{loc}] {argv} env={env} sys={d}")
                for nome, a, b in (("saida", c[0], r[0]), ("stdout", c[1], r[1]), ("stderr", c[2], r[2])):
                    if a != b:
                        print(f"  {nome}: C={str(a)[:400]}")
                        print(f"  {nome}: R={str(b)[:400]}")
                sys.stdout.flush()


# ------------------------------------------------------------------ dados da árvore real
def linhas(f):
    with open(f, "rb") as fh:
        return [l.decode("latin1") for l in fh.read().split(b"\n") if l]


deps0 = linhas(f"{MD0}/modules.dep")
nomes0 = [os.path.basename(l.split(":")[0]).split(".")[0] for l in deps0]
aliases0 = [l.split(" ")[1] for l in linhas(f"{MD0}/modules.alias") if l.startswith("alias ")]
simb0 = [l.split(" ")[1] for l in linhas(f"{MD0}/modules.symbols") if l.startswith("alias ")]
builtin0 = [os.path.basename(l).split(".")[0] for l in linhas(f"{MD0}/modules.builtin")]

shutil.rmtree(W, ignore_errors=True)
os.makedirs(W)

# ------------------------------------------------------------------ árvore sintética
RS = f"{W}/raiz"
MDS = f"{RS}/lib/modules/{KVS}"
os.makedirs(f"{MDS}/kernel/sint")
NS = 40
nomes_s = [f"s{i}" + rnd.choice(["", "_a", "-b", "_x_y"]) for i in range(NS)]
simbs = []
for i in range(NS):
    exp = [f"sym{i}_{k}" for k in range(rnd.randint(0, 3))]
    imp = [rnd.choice(simbs) for _ in range(rnd.randint(0, 3))] if simbs else []
    mi = ["license=GPL", f"name={nomes_s[i].replace('-', '_')}"]
    for _ in range(rnd.randint(0, 3)):
        mi.append("alias=" + rnd.choice([f"pci:v0000{rnd.randint(1000, 1100):04X}d*", f"sint-{rnd.randint(0, 9)}", "comum", f"usb:v{i}p*",
                                          "devname:sint" + str(i), f"char-major-{200 + i}-{i}"]))
    if rnd.random() < 0.3:
        mi.append("softdep=" + rnd.choice([f"pre: {rnd.choice(nomes_s)}", f"post: {rnd.choice(nomes_s)} naoexiste", f"pre: x post: {rnd.choice(nomes_s)}"]))
    if rnd.random() < 0.2:
        mi.append("parm=p" + str(i) + ":um parametro")
    simbs.extend(exp)
    vers = {s: rnd.randint(0, 2**32 - 1) for s in imp[:2]} if rnd.random() < 0.5 else None
    with open(f"{MDS}/kernel/sint/{nomes_s[i]}.ko", "wb") as f:
        f.write(modulo(mi, exp, imp, [], via_crc=rnd.random() < 0.6, versions=vers))
# alguns módulos reais também (dependências entre eles)
reais = rnd.sample([l for l in deps0 if l.count(" ") >= 1], 15)
for l in reais:
    for p in [l.split(":")[0]] + l.split(":")[1].split():
        dst = f"{MDS}/{p}"
        if not os.path.exists(dst):
            os.makedirs(os.path.dirname(dst), exist_ok=True)
            os.link(f"{MD0}/{p}", dst)
shutil.copy(f"{MD0}/modules.builtin", f"{MDS}/modules.builtin")
shutil.copy(f"{MD0}/modules.builtin.modinfo", f"{MDS}/modules.builtin.modinfo")
subprocess.run(["/sbin/depmod", "-b", RS, KVS], check=True, env={"PATH": "/usr/bin:/bin", "LC_ALL": "C"})
# modules.weakdep (kmod 33+; o 31 não lê)
with open(f"{MDS}/modules.weakdep", "w") as f:
    f.write("# Weak dependencies extracted from modules themselves.\nweakdep s1_a s2\nweakdep s3   s4 s5\nweakdep\nlixo\n")
nomes_r = [os.path.basename(l.split(":")[0]).split(".")[0] for l in reais]

# variantes da árvore sintética com índices faltando ou estragados
VARS = {}
for v, estrago in enumerate(["sem_alias", "sem_dep", "dep_lixo", "sem_builtin_alias", "alias_curto", "magic", "versao", "sem_symbols"]):
    kv = f"{KVS}{v}"
    md = f"{RS}/lib/modules/{kv}"
    shutil.copytree(MDS, md, copy_function=os.link)
    def tira(n):
        os.unlink(f"{md}/{n}")
    def troca(n, dados):
        os.unlink(f"{md}/{n}")
        with open(f"{md}/{n}", "wb") as f:
            f.write(dados)
    if estrago == "sem_alias":
        tira("modules.alias.bin")
    elif estrago == "sem_dep":
        tira("modules.dep.bin")
    elif estrago == "dep_lixo":
        troca("modules.dep.bin", b"\xb0\x07\xf4\x57\x00\x02\x00\x01" + bytes(rnd.randrange(256) for _ in range(30)))
    elif estrago == "sem_builtin_alias":
        tira("modules.builtin.alias.bin")
    elif estrago == "alias_curto":
        troca("modules.alias.bin", open(f"{MDS}/modules.alias.bin", "rb").read()[:6])
    elif estrago == "magic":
        troca("modules.symbols.bin", b"\x00" * 64)
    elif estrago == "versao":
        troca("modules.alias.bin", b"\xb0\x07\xf4\x57\x00\x03\x00\x01" + open(f"{MDS}/modules.alias.bin", "rb").read()[8:])
    elif estrago == "sem_symbols":
        tira("modules.symbols.bin")
    VARS[kv] = estrago

aliases_s = [l.split(" ")[1] for l in linhas(f"{MDS}/modules.alias") if l.startswith("alias ")]
simb_s = [l.split(" ")[1] for l in linhas(f"{MDS}/modules.symbols") if l.startswith("alias ")]

# arquivos de módulo para --show-modversions/--show-exports e caminhos diretos
ARQS = [f"{MDS}/kernel/sint/{n}.ko" for n in nomes_s[:10]] + [f"{MD0}/{l.split(':')[0]}" for l in rnd.sample(deps0, 15)]
os.makedirs(f"{W}/ruins")
for nome, dados in [("vazio.ko", b""), ("lixo.ko", bytes(rnd.randrange(256) for _ in range(3000))), ("curto.ko", b"\x7fELF"),
                    ("trunc.ko.zst", open(ARQS[-1], "rb").read()[:500])]:
    with open(f"{W}/ruins/{nome}", "wb") as f:
        f.write(dados)
    ARQS.append(f"{W}/ruins/{nome}")
ARQS += [f"{W}/naoexiste.ko", f"{W}/ruins", "/dev/null"]

# ------------------------------------------------------------------ configs falsas
todos_nomes = nomes_s + nomes_r + rnd.sample(nomes0, 30)


def um_nome():
    n = rnd.choice(todos_nomes)
    if rnd.random() < 0.3:
        n = n.replace("_", "-") if rnd.random() < 0.5 else n.replace("-", "_")
    return n


def linha_conf():
    t = rnd.random()
    n = um_nome()
    if t < 0.15:
        return f"alias {rnd.choice(['meu-' + str(rnd.randint(0, 5)), 'curinga*', 'pci:v00001234d*', 'comum', 'sint-?', n])} {um_nome()}"
    if t < 0.3:
        return f"options {rnd.choice([n, 'meu-1', 'comum'])}{rnd.choice([' ', chr(9)])}{rnd.choice(['a=1', 'b=2 c=3', 'x=' + chr(34) + 'u v' + chr(34), 'p=1' + chr(9) + 'q=2', ''])}"
    if t < 0.42:
        return f"install {rnd.choice([n, 's1*', 'meu-2'])} {rnd.choice(['/bin/true', 'echo oi $CMDLINE_OPTS', '/sbin/modprobe --ignore-install ' + n + ' $CMDLINE_OPTS', '$CMDLINE$CMDLINE_OPTS_OPTS x'])}"
    if t < 0.52:
        return f"remove {rnd.choice([n, 's2*'])} {rnd.choice(['/bin/false', 'echo tchau $CMDLINE_OPTS'])}"
    if t < 0.67:
        partes = []
        for _ in range(rnd.randint(0, 3)):
            partes.append(rnd.choice(["pre:", "post:"]))
            partes += [um_nome() if rnd.random() < 0.8 else "naoexiste" for _ in range(rnd.randint(0, 3))]
        return f"softdep {n} " + " ".join(partes) + rnd.choice(["", " ", "  "])
    if t < 0.74:
        return f"blacklist {n}"
    if t < 0.8:
        return f"weakdep {n}" + rnd.choice(["", " ", "  " + um_nome(), " " + um_nome() + chr(9) + um_nome() + " ", " naoexiste"])
    return rnd.choice(["# comentario", "", "include /etc/x", "config y", "lixo aqui", "alias", "options semvalor", "alias a b c",
                       "softdep", "install x", "blacklist", "options a-b\\\n  c=1", "  alias espaco x"])


def config(i):
    d = f"{W}/c{i}"
    os.makedirs(d)
    paths = []
    for k in range(rnd.randint(1, 4)):
        nome = rnd.choice([f"{k}.conf", f"z{k}.conf", f"{k}.txt", f".oculto{k}.conf", f"a{k}.conf", f"m{k}.alias", f"{k}.conf"])
        with open(f"{d}/{nome}", "w") as f:
            f.write("\n".join(linha_conf() for _ in range(rnd.randint(0, 25))) + "\n")
    if rnd.random() < 0.1:
        os.makedirs(f"{d}/pasta.conf", exist_ok=True)
    if rnd.random() < 0.05:
        os.symlink("/naoexiste", f"{d}/quebrado.conf")
    paths.append(d)
    if rnd.random() < 0.3:
        f2 = f"{W}/c{i}.conf"
        with open(f2, "w") as f:
            f.write("\n".join(linha_conf() for _ in range(rnd.randint(0, 10))) + "\n")
        paths.append(f2)
    if rnd.random() < 0.1:
        paths.append(f"{W}/naoexiste{i}")
    return paths


# ------------------------------------------------------------------ /sys e /proc/cmdline falsos
CMDLINES = [open("/proc/cmdline", "rb").read(), b"", b"quiet\n", b"modprobe.blacklist=s1_a,s2 s3.p=1\n",
            b"ext4.x=1 \"s1.y=a b\" s5.z=\"q w\" .x=1 a.=2 b..c=3 s4-b.k=v\n", b"modprobe.blacklist=\n"]


def sysfalso(i, nomes):
    d = f"{W}/s{i}"
    os.makedirs(f"{d}/sys/module")
    for n in nomes:
        if rnd.random() < 0.25:
            m = f"{d}/sys/module/{n.replace('-', '_')}"
            os.makedirs(f"{m}/holders", exist_ok=True)
            st = rnd.choice(["live\n", "live\n", "coming\n", "going\n", "xyz\n", None])
            if st is not None:
                with open(f"{m}/initstate", "w") as f:
                    f.write(st)
            if rnd.random() < 0.9:
                with open(f"{m}/refcnt", "w") as f:
                    f.write(rnd.choice(["0\n", "0\n", "1\n", "3\n", "lixo\n", ""]))
            for _ in range(rnd.randint(0, 2)):
                h = rnd.choice(nomes).replace("-", "_")
                os.makedirs(f"{m}/holders/{h}", exist_ok=True)
    with open(f"{d}/cmdline", "wb") as f:
        f.write(rnd.choice(CMDLINES))
    return d


# ------------------------------------------------------------------ geração dos casos
def alvo(kv):
    t = rnd.random()
    if kv == KV0:
        if t < 0.35:
            return rnd.choice(nomes0)
        if t < 0.55:
            return rnd.choice(aliases0)
        if t < 0.65:
            return "symbol:" + rnd.choice(simb0)
        if t < 0.75:
            return rnd.choice(builtin0)
    else:
        if t < 0.35:
            return rnd.choice(nomes_s + nomes_r)
        if t < 0.55:
            return rnd.choice(aliases_s)
        if t < 0.65:
            return "symbol:" + rnd.choice(simb_s)
        if t < 0.72:
            return rnd.choice(builtin0)
    if t < 0.82:
        return um_nome()
    return rnd.choice(["naoexiste", "meu-1", "meu-3", "comum", "curinga-x", "", "a" * 300, "pci:v00001234d00000001sv*",
                       "sint-3", "char-major-205-5", rnd.choice(ARQS), "./s0.ko", "s1*", "symbol:"])


def base_argv(kv):
    a = ["modprobe"]
    if rnd.random() < 0.5:
        a += ["-d", RAIZ if kv == KV0 else RS, "-S", kv]
    else:
        a += [f"--dirname={RAIZ if kv == KV0 else RS}", "--set-version", kv]
    return a


def opcoes_c(paths):
    a = []
    for p in paths:
        a += rnd.choice([["-C", p], [f"--config={p}"]])
    return a


MODOS = ["-c", "-D", "-n", "-nv", "-R", "-na", "-rn", "-rnv", "-mv", "-exp", "-Dr", "-nvi", "-nvb", "-nfirst", "-nq", "-rnholders", "-rnfirst",
         "-Rq", "-nva", "-Dv", "-erro", "-rnw"]


def gera(i):
    kv = rnd.choice([KV0, KVS, KVS, KVS] + list(VARS))
    paths = config(i)
    nomes_sys = (nomes0[:0] if kv == KV0 else []) + (rnd.sample(nomes0, 60) if kv == KV0 else nomes_s + nomes_r)
    d = sysfalso(i, nomes_sys)
    argv = base_argv(kv) + opcoes_c(paths)
    modo = rnd.choice(MODOS)
    env = {}
    cwd = None
    if modo == "-c":
        argv += [rnd.choice(["-c", "--showconfig", "--show-config", "-c"])]
        if rnd.random() < 0.2:
            argv += ["algo"]
    elif modo in ("-mv", "-exp"):
        argv += [rnd.choice(["--show-modversions", "--dump-modversions"]) if modo == "-mv" else "--show-exports", rnd.choice(ARQS)]
        if rnd.random() < 0.2:
            argv += ["-q"]
    elif modo == "-erro":
        argv += ["-n"] + rnd.choice([["-x"], ["--naoexiste"], ["--show-"], ["-w"], ["-n"], ["-n", "-w", "abc", "x"], ["--wait=", "-n", "x"],
                            ["-h"], ["-V"], ["--rem", "-n", "x"], ["--remove-", "-n", "x"], ["--ignore-", "-n", "x"], ["--dry-run=1", "x"],
                            ["-n", "--", "-x"], ["--s", "-n"], ["-nvvv", "x"], ["-n", "-s", "x"], ["--syslog", "-c"]])
    else:
        fl = {"-D": ["-D"], "-n": ["-n"], "-nv": ["-n", "-v"], "-R": ["-R"], "-na": ["-n", "-a"], "-rn": ["-r", "-n"], "-rnv": ["-r", "-n", "-v"],
              "-Dr": ["-D", "-r"], "-nvi": ["-n", "-v", "-i"], "-nvb": ["-nvb"], "-nfirst": ["-n", "-v", "--first-time"], "-nq": ["-n", "-q"],
              "-rnholders": ["-r", "-n", "-v", "--remove-holders"], "-rnfirst": ["-rnv", "--first-time"], "-Rq": ["-R", "-q"],
              "-nva": ["-n", "-v", "-a"], "-Dv": ["--show-depends", "-v"], "-rnw": ["-r", "-n", "-v", "-w", rnd.choice(["100", "0x10", "010", " 5"])]}[modo]
        argv += fl
        ks = [alvo(kv) for _ in range(rnd.randint(1, 3) if "a" in modo else 1)]
        if ks[0] == "./s0.ko":
            cwd = f"{MDS}/kernel/sint"
        argv += ks
        if "a" not in modo and rnd.random() < 0.3:
            argv += rnd.sample(["p=1", "q=a b", "r='x y'", "s=", "t", "u=\"1 2\""], rnd.randint(1, 3))
        rnd.shuffle(argv[1:]) if rnd.random() < 0.1 else None
    if rnd.random() < 0.15:
        env["MODPROBE_OPTIONS"] = rnd.choice(["-v", "-q", "-v  -q", "'-v'", "\"-C\" /naoexiste", "-i -b", "-n", "--first-time"])
    return d, argv, env, cwd


for i in range(N):
    d, argv, env, cwd = gera(i)
    if not seguro(argv, env):
        continue
    caso(d, argv, env, cwd)

# alguns fixos: árvore real inteira com -c, e sem -d (usa uname -r, que não existe aqui)
d = sysfalso(N + 1, rnd.sample(nomes0, 100))
caso(d, ["modprobe", "-d", RAIZ, "-S", KV0, "-c"])
caso(d, ["modprobe", "-c"])
caso(d, ["modprobe", "-n", "-v", "ext4"])
caso(d, ["modprobe"], sem_alvo=True)
caso(d, ["modprobe", "-q"], sem_alvo=True)
for n in rnd.sample(nomes0, 40):
    caso(d, ["modprobe", "-d", RAIZ, "-S", KV0, "--show-depends", n])
ok = P.fim()
if C_QUEBROU:
    print(f"(fora da conta: {len(C_QUEBROU)} execuções em que o kmod C morreu com sinal, ex.: {C_QUEBROU[0]})")
sys.exit(0 if ok else 1)
