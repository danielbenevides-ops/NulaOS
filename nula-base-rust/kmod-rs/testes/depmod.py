# Compara depmod C x Rust: stdout, stderr, código de saída e TODOS os arquivos gerados (byte a
# byte, com permissões), em LC_ALL=C e C.UTF-8.
# Cada caso monta uma árvore em /tmp/km-dt/tN/lib/modules/VER com:
#   - módulos reais (cópias de /tmp/raiz-teste: .ko.zst, .ko e .ko.xz) em kernel/, updates/, extra/...
#   - módulos sintéticos (elfgen.py) com ciclos, símbolos fracos/desconhecidos e aliases esquisitos
#   - modules.order / modules.builtin / modules.builtin.modinfo normais, cortados ou com lixo
#   - arquivos quebrados, links, fifo, diretórios build/source
# e configs de depmod.d (search, override, external, exclude, linhas ruins) passadas com -C.
# Uso: python3 -I depmod.py [N_casos]
import os, random, shutil, stat, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import KMOD_C, KMOD_R, LOCAIS, Placar, anota
from elfgen import modulo

RAIZ = os.environ.get("RAIZ", "/tmp/raiz-teste")
KV0 = os.environ.get("KVER", "6.8.0-31-generic")
MD = f"{RAIZ}/lib/modules/{KV0}"
N = int(sys.argv[1]) if len(sys.argv) > 1 else 200
W = "/tmp/km-dt"
rnd = random.Random(2024)
SAIDAS = ["modules.dep", "modules.dep.bin", "modules.alias", "modules.alias.bin", "modules.softdep", "modules.weakdep", "modules.symbols",
          "modules.symbols.bin", "modules.builtin.bin", "modules.builtin.alias.bin", "modules.devname"]

deps = [l.split(":")[0] for l in open(f"{MD}/modules.dep") if l.strip()]
ordem = open(f"{MD}/modules.order", "rb").read().split(b"\n")
builtin = open(f"{MD}/modules.builtin", "rb").read()
bmodinfo = open(f"{MD}/modules.builtin.modinfo", "rb").read()
sysmap = f"{RAIZ}/boot/System.map-{KV0}"
ksyms = [l.split()[2][10:] for l in open(sysmap, "rb") if b" __ksymtab_" in l][:4000]

CACHE = f"{W}/cache"
shutil.rmtree(W, ignore_errors=True)
os.makedirs(CACHE)


def descomprime(rel):
    dst = f"{CACHE}/{rel.replace('/', '_')}"
    if not os.path.exists(dst[:-4]):
        subprocess.run(["zstd", "-q", "-d", "-f", f"{MD}/{rel}", "-o", dst[:-4]], check=True)
    return dst[:-4]


def grava(p, dados, modo="wb"):
    os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, modo) as f:
        f.write(dados)


def sintetico(i, nomes_sint, simbolos):
    """módulo sintético: exporta e importa símbolos de outros sintéticos (pode formar ciclos)"""
    exp = [f"sx{i}_{k}" for k in range(rnd.randint(0, 3))]
    imp = [rnd.choice(simbolos) for _ in range(rnd.randint(0, 3))] if simbolos else []
    imp += [rnd.choice(ksyms).decode() for _ in range(rnd.randint(0, 2))]
    if rnd.random() < 0.3:
        imp.append(f"desconhecido_{rnd.randint(0, 5)}")
    fr = [rnd.choice(simbolos)] if simbolos and rnd.random() < 0.2 else []
    if rnd.random() < 0.15:
        fr.append("fraco_desconhecido")
    mi = [f"license=GPL", f"name={nomes_sint[i]}"]
    for _ in range(rnd.randint(0, 4)):
        mi.append("alias=" + rnd.choice([
            f"pci:v{rnd.randint(0, 0xffff):08X}d*sv*", f"usb-{rnd.randint(0, 99)}-x", "devname:" + rnd.choice(["fuse", "net/tun", "cpu/0/msr", "x"]),
            f"char-major-{rnd.choice(['10', '-1', '99999999999', ' 5', '+3'])}-{rnd.choice(['229', '*', '0', '4294967297'])}",
            f"block-major-{rnd.randint(0, 300)}-{rnd.randint(0, 9)}", "abc[d-e]f", "abc]x", "a[b", "dup-alias", "dup_alias",
            "symbol:" + rnd.choice(exp or ["z"]), "x" * rnd.randint(1, 300)]))
    if rnd.random() < 0.3:
        mi.append("softdep=" + rnd.choice(["pre: a b", "post: c", "pre: x post: y", ""]))
    if rnd.random() < 0.15:
        # weakdep (kmod 33+; o 31 ignora)
        mi.append("weakdep=" + rnd.choice(["a", "b c", "", " x", rnd.choice(nomes_sint)]))
    if rnd.random() < 0.1:
        mi.append("semigual")
    simbolos.extend(exp)
    vers = None
    if rnd.random() < 0.3:
        vers = {s: rnd.randint(0, 2**32) for s in imp[:2]}
        if rnd.random() < 0.5:
            vers["so_em_versions"] = 7
    return modulo(mi, exp, imp, fr, via_crc=rnd.random() < 0.7, versions=vers)


def arvore(t, kv):
    base = f"{W}/t{t}"
    md = f"{base}/lib/modules/{kv}"
    os.makedirs(md)
    escolha = rnd.sample(deps, rnd.choice([0, 5, 30, 120, 300]))
    for rel in escolha:
        sub = rnd.random()
        r = rel[:-4]
        if sub < 0.08:
            r = "updates/" + os.path.basename(r)
        elif sub < 0.12:
            r = "extra/" + os.path.basename(r)
        elif sub < 0.15:
            r = "ubuntu/x/" + os.path.basename(r)
        elif sub < 0.17:
            r = "build/" + os.path.basename(r)
        elif sub < 0.19:
            r = "weird-dir/" + os.path.basename(r)
        fmt = rnd.random()
        dst = f"{md}/{r}"
        os.makedirs(os.path.dirname(dst), exist_ok=True)
        if fmt < 0.6:
            os.link(f"{MD}/{rel}", dst + ".zst")
        elif fmt < 0.9:
            os.link(descomprime(rel), dst)
        else:
            subprocess.run(["xz", "-q", "-k", "-c", "--check=crc32", descomprime(rel)], stdout=open(dst + ".xz", "wb"), check=True)
        if rnd.random() < 0.08:  # mesmo módulo em outro lugar (prioridade)
            alt = f"{md}/{rnd.choice(['updates', 'extra', 'kernel/zz', 'ubuntu', 'built-in'])}/{os.path.basename(r)}"
            os.makedirs(os.path.dirname(alt), exist_ok=True)
            if not os.path.exists(alt + ".zst"):
                os.link(f"{MD}/{rel}", alt + ".zst")
    # sintéticos
    ns = rnd.choice([0, 0, 3, 8, 20])
    nomes_sint = [f"sint{t}-{i}" if rnd.random() < 0.5 else f"sint{t}_{i}" for i in range(ns)]
    simbolos = []
    for i in range(ns):
        grava(f"{md}/{rnd.choice(['kernel/sint', 'updates', 'extra/s'])}/{nomes_sint[i]}.ko", sintetico(i, nomes_sint, simbolos))
    # quebrados e estranhos
    if rnd.random() < 0.3:
        grava(f"{md}/kernel/lixo.ko", bytes(rnd.randrange(256) for _ in range(rnd.choice([0, 3, 100, 3000]))))
    if rnd.random() < 0.2:
        grava(f"{md}/kernel/cortado.ko.zst", open(f"{MD}/{deps[0]}", "rb").read()[:200])
    if rnd.random() < 0.2:
        grava(f"{md}/kernel/LEIAME", b"oi\n")
        grava(f"{md}/kernel/a.ko.bak", b"x")
        grava(f"{md}/.ko", b"x")
    if rnd.random() < 0.15:
        os.makedirs(f"{md}/kernel", exist_ok=True)
        os.symlink("/naoexiste.ko", f"{md}/kernel/quebrado.ko")
    if rnd.random() < 0.15 and escolha:
        os.makedirs(f"{md}/kernel", exist_ok=True)
        os.symlink(f"{MD}/{escolha[0]}", f"{md}/kernel/link-{os.path.basename(escolha[0])}")
    if rnd.random() < 0.1:
        os.makedirs(f"{md}/kernel", exist_ok=True)
        os.mkfifo(f"{md}/kernel/fila.ko")
    if rnd.random() < 0.1:
        os.makedirs(f"{md}/source/x", exist_ok=True)
        grava(f"{md}/source/x/s.ko", b"x")
    # modules.order
    r = rnd.random()
    if r < 0.7:
        linhas = [l for l in ordem if l and rnd.random() < 0.5]
        if rnd.random() < 0.3:
            rnd.shuffle(linhas)
        linhas += [f"kernel/sint/{n}.ko".encode() for n in nomes_sint if rnd.random() < 0.5]
        txt = b"\n".join(linhas) + b"\n"
        if rnd.random() < 0.1:
            txt = txt[:-1]  # sem \n no fim: "corrupted"
        if rnd.random() < 0.05:
            txt = b"\0" + txt
        grava(f"{md}/modules.order", txt)
    # builtin
    r = rnd.random()
    if r < 0.6:
        grava(f"{md}/modules.builtin", builtin)
    elif r < 0.75:
        grava(f"{md}/modules.builtin", builtin[:rnd.randint(0, len(builtin))] + rnd.choice([b"", b"\n9abc\n", b"\n/x\n", b"kernel/semponto\n", b"a/\n"]))
    r = rnd.random()
    if r < 0.6:
        grava(f"{md}/modules.builtin.modinfo", bmodinfo)
    elif r < 0.75:
        x = bmodinfo[:rnd.randint(0, len(bmodinfo))]
        x += rnd.choice([b"", b"foo.alias=a[b\0", b"foo.alias=\0", b"semponto\0", b".alias=x\0", b"m.alias=" + b"y" * 5000 + b"\0", b"m.x" * 2000])
        grava(f"{md}/modules.builtin.modinfo", x)
    return base, md


def config(t, kv):
    d = f"{W}/c{t}"
    os.makedirs(d)
    linhas_poss = [
        "search updates built-in", "search extra updates", "search kernel", "search external built-in", "search ubuntu",
        f"override {rnd.choice(['e1000e', 'sint' + str(t) + '_1', 'snd'])} {rnd.choice(['*', kv, '6\\.8.*', '^1\\.', '[', 'x'])} {rnd.choice(['updates', 'extra', 'kernel/zz', 'kernel/drivers/net/ethernet/intel/e1000e'])}",
        f"external {rnd.choice(['*', kv, '^6', 'nao'])} {rnd.choice([f'{W}/t{t}/ext', '/naoexiste', f'{W}/t{t}/lib/modules/{kv}/extra'])}",
        "exclude weird-dir extra", "exclude kernel", "include foo", "make_map_files", "bobagem x", "override a b", "external x",
        "# comentario", "", "  search \t updates  ", "search updates \\\n  extra",
    ]
    for k in range(rnd.randint(1, 3)):
        nome = rnd.choice(["a.conf", "b.conf", "z.conf", "x.txt", "c.conf"])
        grava(f"{d}/{nome}", ("\n".join(rnd.choice(linhas_poss) for _ in range(rnd.randint(0, 5))) + "\n").encode())
    if rnd.random() < 0.2:
        os.makedirs(f"{d}/sub.conf", exist_ok=True)
    return d


def roda(binario, argv, loc):
    e = dict(os.environ)
    e.pop("KMOD_LOG", None)
    e["LC_ALL"] = loc
    try:
        p = subprocess.run(["bash", "-c", 'b=$1; shift; exec -a depmod "$b" "$@"', "x", binario, *argv], env=e,
                           stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=60)
        return p.returncode, p.stdout, p.stderr
    except subprocess.TimeoutExpired:
        return "timeout", b"", b""


def colhe(outdir, prep_dep):
    """lê e apaga os arquivos gerados (e devolve o modules.dep original para o -A)"""
    r = []
    if os.path.isdir(outdir):
        for n in sorted(os.listdir(outdir)):
            p = f"{outdir}/{n}"
            if n in SAIDAS or n.startswith("modules.") and n.count(".") > 2 and n.split(".")[1] in [s.split(".")[1] for s in SAIDAS]:
                st = os.lstat(p)
                r.append((n, stat.S_IMODE(st.st_mode), open(p, "rb").read()))
                os.unlink(p)
    prep_dep()
    return r


P = Placar("depmod")
P.casos = 0


def caso(argv, outdir, prep_dep=lambda: None):
    P.casos += 1
    for loc in LOCAIS:
        prep_dep()
        c = roda(KMOD_C, argv, loc)
        xc = colhe(outdir, prep_dep)
        r = roda(KMOD_R, argv, loc)
        xr = colhe(outdir, prep_dep)
        if c == r and xc == xr:
            P.ok += 1
        else:
            P.bad += 1
            arqs = [n for n in sorted(set(a[0] for a in xc) | set(a[0] for a in xr))
                    if dict((a[0], a) for a in xc).get(n) != dict((a[0], a) for a in xr).get(n)]
            anota(argv, ((str(c[0]).encode(), str(r[0]).encode()), (c[1], r[1]), (c[2], r[2]),
                         (b"", " ".join(arqs).encode()) if arqs else (b"", b"")))
            if P.mostrados < 12:
                P.mostrados += 1
                print("DIFERENTE", loc, " ".join(argv))
                for n, a, b in zip(("saida", "stdout", "stderr"), c, r):
                    if a != b:
                        print(f"  {n}: C={a[-600:]!r}\n  {n}: R={b[-600:]!r}")
                if xc != xr:
                    dc, dr = dict((x[0], x) for x in xc), dict((x[0], x) for x in xr)
                    for k in sorted(set(dc) | set(dr)):
                        if dc.get(k) != dr.get(k):
                            print("  arquivo diferente:", k, len(dc.get(k, (0, 0, b""))[2]), len(dr.get(k, (0, 0, b""))[2]))
                sys.stdout.flush()


for t in range(N):
    kv = rnd.choice([KV0, "6.8.0-31-generic", "5.10.0", "1.2", "6.1.0-rc1"])
    base, md = arvore(t, kv)
    cfgd = config(t, kv)
    os.makedirs(f"{base}/ext/sub", exist_ok=True)
    if deps and rnd.random() < 0.5:
        os.link(f"{MD}/{rnd.choice(deps)}", f"{base}/ext/sub/{rnd.randint(0, 9)}ext.ko.zst")
    argv = ["-b", base]
    if rnd.random() < 0.8:
        argv += ["-C", rnd.choice([cfgd, f"{cfgd}/a.conf", "/naoexiste", cfgd + "/x.txt"])]
        if rnd.random() < 0.2:
            argv += ["-C", cfgd]
    outdir = md
    if rnd.random() < 0.4:
        argv.append("-n")
    elif rnd.random() < 0.3:
        argv += ["-o", f"{base}/saida"]
        outdir = f"{base}/saida/lib/modules/{kv}"
    for o, p in [("-a", .3), ("-w", .3), ("-v", .15), ("-e", .2), ("-u", .05), ("--quiet", .05), ("-m", .03), ("--map", .03)]:
        if rnd.random() < p:
            argv.append(o)
    r = rnd.random()
    if r < 0.15:
        argv += ["-F", rnd.choice([sysmap, "/naoexiste"])]
    elif r < 0.3:
        sv = f"{W}/symvers{t}"
        linhas = [f"0x{rnd.randint(0, 2**32):08x}\t{s.decode()}\t{rnd.choice(['vmlinux', 'vmlinux', 'drivers/x'])}\tEXPORT_SYMBOL" for s in rnd.sample(ksyms, 500)]
        linhas += rnd.choice([[], ["zz\tbad\tvmlinux\tX"], ["0x12\tcurta"], ["0xffffffffffffffffff\tgrande\tvmlinux"]])
        grava(sv, ("\n".join(linhas) + "\n").encode())
        argv += ["-E", sv]
    if rnd.random() < 0.05:
        argv += ["-P", rnd.choice(["_", "s", "xy"])]
    if rnd.random() < 0.06:
        # -m/--moduledir (kmod 34): a mesma árvore vista em usr/lib/modules
        os.makedirs(f"{base}/usr/lib", exist_ok=True)
        if not os.path.exists(f"{base}/usr/lib/modules"):
            os.symlink("../../lib/modules", f"{base}/usr/lib/modules")
        argv += rnd.choice([["-m", "/usr/lib/modules"], ["--moduledir=usr/lib/modules"], ["-m", "//usr/lib/modules"]])
    prep = lambda: None
    if rnd.random() < 0.15:
        argv.append("-A")
        velho = rnd.random() < 0.5
        def prep(md=md, velho=velho):
            grava(f"{md}/modules.dep", b"original\n")
            os.utime(f"{md}/modules.dep", (1, 1) if velho else (4e9, 4e9))
    argv.append(kv)
    if rnd.random() < 0.1:
        # modo com caminhos explícitos
        kos = [os.path.join(dp, f) for dp, _, fs in os.walk(md) for f in fs if ".ko" in f]
        argv += rnd.sample(kos, min(len(kos), rnd.randint(1, 6))) + rnd.choice([[], ["relativo.ko"], ["/naoexiste.ko"], [kos[0] if kos else "/x.ko"]])
    caso(argv, outdir, prep)

# árvore inteira de verdade (-n e gravando com -o)
shutil.rmtree(f"{W}/full", ignore_errors=True)
caso(["-b", RAIZ, "-n", KV0], f"{W}/naoexiste")
caso(["-b", RAIZ, "-o", f"{W}/full", KV0], f"{W}/full/lib/modules/{KV0}")
caso(["-b", RAIZ, "-o", f"{W}/full", "-e", "-F", sysmap, "-w", KV0], f"{W}/full/lib/modules/{KV0}")
# opções e erros
for a in [["-h"], ["--help"], ["-V"][:0], ["-x"], ["--xyz"], ["-b"], ["-P"], ["-P", "ab"], ["-b", RAIZ, "abc"], ["-b", RAIZ, "6"],
          ["-b", RAIZ, " 6.8"], ["-b", RAIZ, "-1.-2"], ["-b", "/naoexiste", "-n", "1.0"], ["-b", "/naoexiste", "1.0"],
          ["-b", RAIZ, "-n", "-A", KV0], ["-b", RAIZ, "-A", "-o", f"{W}/oa", KV0], ["-b", RAIZ, "-e", "-n", KV0],
          ["--basedir", RAIZ, "--show", "--unresolved-error", "--root", KV0], ["-b", RAIZ, "-n", KV0, "relativo.ko"],
          ["-b", RAIZ, "-n", KV0, "/naoexiste.ko"], ["-b", RAIZ, "-E", "/naoexiste", "-n", KV0], ["-b", RAIZ, "-vn", KV0],
          ["-b", "rel/dir", "-n", "1.0"], ["-qrmun", "-b", RAIZ, KV0], ["-b", RAIZ, "-m", "/naoexiste", "-n", KV0],
          ["-b", RAIZ, "-m", "x" * 5000, "-n", KV0], ["-b", RAIZ, "-o", "/tmp/" + "y" * 5000, KV0], ["-b", RAIZ, "-m"],
          ["-b", RAIZ, "--moduledir", "lib/modules", "-n", KV0], ["-b", RAIZ, "--map", KV0], ["-b", RAIZ, "-u", KV0]]:
    caso(a, f"{W}/naoexiste")
ok = P.fim()
print(f"(casos: {P.casos}; cada caso = 2 locales)")
sys.exit(0 if ok else 1)
