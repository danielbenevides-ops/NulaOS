# Compara modinfo C x Rust sobre os módulos extraídos (raiz de teste em RAIZ, versão KVER).
# Gera cópias .ko / .ko.xz, arquivos quebrados e assinaturas alteradas em /tmp/km-mi.
# Uso: python3 -I modinfo.py [N_modulos]
import os, random, shutil, struct, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import Placar, compara, KMOD_C

RAIZ = os.environ.get("RAIZ", "/tmp/raiz-teste")
KVER = os.environ.get("KVER", "6.8.0-31-generic")
N = int(sys.argv[1]) if len(sys.argv) > 1 else 400
MD = f"{RAIZ}/lib/modules/{KVER}"
W = "/tmp/km-mi"
rnd = random.Random(31)

def linhas(f):
    with open(f, "rb") as fh:
        return fh.read().split(b"\n")

deps = [l.split(b":")[0].decode() for l in linhas(f"{MD}/modules.dep") if l]
nomes = [os.path.basename(p).split(".")[0] for p in deps]
aliases = [l.split(b" ")[1].decode() for l in linhas(f"{MD}/modules.alias") if l.startswith(b"alias ")]
builtins = [os.path.basename(l.decode()).split(".")[0] for l in linhas(f"{MD}/modules.builtin") if l]
simbolos = [l.split(b" ")[1].decode() for l in linhas(f"{MD}/modules.symbols") if l.startswith(b"alias ")]

# .ko.gz só quando o kmod em C tem zlib (o do Void tem; o do Ubuntu 24.04, não)
GZ = b"+ZLIB" in subprocess.run(["kmod", "-V"], executable=KMOD_C, capture_output=True).stdout
shutil.rmtree(W, ignore_errors=True)
os.makedirs(W)
# cópias descompactadas e em xz
amostra = rnd.sample(deps, 60)
kos = []
for i, p in enumerate(amostra):
    src = f"{MD}/{p}"
    base = os.path.basename(p)[:-4]  # tira .zst
    ko = f"{W}/{base}"
    subprocess.run(["zstd", "-q", "-d", "-f", src, "-o", ko], check=True)
    kos.append(ko)
    if i < 20:
        subprocess.run(["xz", "-k", "-f", "--check=crc32", "--lzma2=dict=1MiB", ko], check=True)
        os.rename(ko + ".xz", f"{W}/x{i}-{base}.xz")
        kos.append(f"{W}/x{i}-{base}.xz")
    if i < 10 and GZ:
        subprocess.run(["gzip", "-k", "-f", "-n", ko], check=True)
        os.rename(ko + ".gz", f"{W}/g{i}-{base}.gz")
        kos.append(f"{W}/g{i}-{base}.gz")
    if i < 10:
        shutil.copy(src, f"{W}/z{i}-{os.path.basename(p)}")
        kos.append(f"{W}/z{i}-{os.path.basename(p)}")

# arquivos quebrados
ruins = []
def grava(nome, dados):
    with open(f"{W}/{nome}", "wb") as fh:
        fh.write(dados)
    ruins.append(f"{W}/{nome}")

zst0 = open(f"{MD}/{amostra[0]}", "rb").read()
ko0 = open(kos[0], "rb").read()
xz0 = open([k for k in kos if k.endswith(".xz")][0], "rb").read()
grava("vazio.ko", b"")
grava("curto.ko", b"abc")
grava("cinco.ko", b"abcde")
grava("seis.ko", b"abcdef")
grava("lixo.ko", bytes(rnd.randrange(256) for _ in range(5000)))
grava("txt.ko", b"isto nao e um modulo\n" * 20)
grava("trunc1.ko.zst", zst0[:len(zst0) // 2])
grava("trunc2.ko.zst", zst0[:10])
grava("zstlixo.ko.zst", zst0[:4] + bytes(rnd.randrange(256) for _ in range(3000)))
grava("trunc.ko.xz", xz0[:len(xz0) // 2])
grava("trunc2.ko.xz", xz0[:20])
grava("xzlixo.ko.xz", xz0[:6] + bytes(rnd.randrange(256) for _ in range(3000)))
if GZ:
    gz0 = open([k for k in kos if k.endswith(".gz")][0], "rb").read()
    grava("trunc.ko.gz", gz0[:len(gz0) // 2])
    grava("trunc2.ko.gz", gz0[:12])
    grava("gzlixo.ko.gz", gz0[:10] + bytes(rnd.randrange(256) for _ in range(3000)))
    grava("gzcrc.ko.gz", gz0[:-8] + bytes(8))
    grava("gzdois.ko.gz", gz0 + gz0)
grava("elfcurto.ko", b"\x7fELF\x02\x01\x01" + b"\0" * 9)
grava("elf32ruim.ko", b"\x7fELF\x01\x01\x01" + b"\0" * 60)
grava("elfclasse.ko", b"\x7fELF\x07\x01\x01" + b"\0" * 100)
grava("elfend.ko", b"\x7fELF\x02\x07\x01" + b"\0" * 100)
grava("elfvazio.ko", b"\x7fELF\x02\x01\x01" + b"\0" * 100)
# sem assinatura: corta no começo da assinatura
MAGIC = b"~Module signature appended~\n"
def sem_assinatura(d):
    if not d.endswith(MAGIC):
        return d
    ms = d[-len(MAGIC) - 12:-len(MAGIC)]
    sl = struct.unpack(">I", ms[8:12])[0]
    return d[:len(d) - len(MAGIC) - 12 - sl - ms[3] - ms[4]]
grava("semassin.ko", sem_assinatura(ko0))
# assinatura PGP/X509 (caminho sem OpenSSL)
def troca(d, algo=None, hash_=None, idt=None, signer_len=None, key_len=None, sig_len=None):
    i = len(d) - len(MAGIC) - 12
    ms = bytearray(d[i:i + 12])
    if algo is not None: ms[0] = algo
    if hash_ is not None: ms[1] = hash_
    if idt is not None: ms[2] = idt
    if signer_len is not None: ms[3] = signer_len
    if key_len is not None: ms[4] = key_len
    if sig_len is not None: ms[8:12] = struct.pack(">I", sig_len)
    return d[:i] + bytes(ms) + d[i + 12:]
grava("pgp.ko", troca(ko0, idt=0, signer_len=5, key_len=8))
grava("x509.ko", troca(ko0, idt=1, hash_=4, signer_len=10, key_len=20, algo=1))
grava("algoruim.ko", troca(ko0, algo=5))
grava("hashruim.ko", troca(ko0, hash_=9))
grava("idruim.ko", troca(ko0, idt=3))
grava("siglen0.ko", troca(ko0, sig_len=0))
grava("siglengrande.ko", troca(ko0, sig_len=0x7fffffff))
grava("pkcs7lixo.ko", troca(ko0[:len(ko0) - len(MAGIC) - 12 - 400] + bytes(rnd.randrange(256) for _ in range(400)) + ko0[-len(MAGIC) - 12:], idt=2))
grava("somente-magia.ko", MAGIC)
grava("magia-curta.ko", b"\0" * 5 + MAGIC)
grava("sem-modinfo.ko", ko0.replace(b".modinfo", b".modinfX"))
grava("sem-strtab.ko", ko0.replace(b".shstrtab", b".shstrtaX"))

P = Placar("modinfo")
B = ["-b", RAIZ, "-k", KVER]
def caso(*a, **kw):
    compara(P, ["modinfo", *a], **kw)

campos = ["author", "description", "license", "parm", "filename", "alias", "depends", "vermagic", "name",
          "sig_key", "signer", "signature", "sig_hashalgo", "sig_id", "intree", "retpoline", "srcversion", "firmware",
          "import_ns", "softdep", "version", "nada", ""]
opts = [[], ["-a"], ["-d"], ["-l"], ["-p"], ["-n"], ["-0"], ["-0", "-p"], ["-F", "alias"], ["--field=parm"], ["-0", "-F", "parm"]]

for nm in rnd.sample(nomes, min(N, len(nomes))):
    o = rnd.choice(opts)
    v = nm if rnd.random() < 0.7 else nm.replace("_", "-")
    caso(*B, *o, v)
for nm in rnd.sample(nomes, min(N // 4, len(nomes))):
    caso(*B, "-F", rnd.choice(campos), nm)
    caso(*B, "-m", nm)
for p in rnd.sample(deps, min(N // 4, len(deps))):
    caso(*B, rnd.choice(opts and ["-a", "-n", "-F", "vermagic"][:1] or []), f"{MD}/{p}")
for a in rnd.sample(aliases, min(N // 2, len(aliases))):
    caso(*B, rnd.choice(opts)[:1] and "-F" or "-n", "alias" if rnd.random() < .5 else "name", a) if False else caso(*B, a)
for s in rnd.sample(simbolos, min(N // 8, len(simbolos))):
    caso(*B, "-F", "name", s)
for b in builtins[:: max(1, len(builtins) // 120)]:
    caso(*B, b)
    caso(*B, "-F", "name", b)
    caso(*B, "-n", b)
    caso(*B, "-m", b)
for k in kos:
    for o in opts:
        caso(*B, *o, k)
for k in ruins:
    caso(*B, k)
    caso(*B, "-F", "signer", k)
# vários módulos de uma vez, com e sem erro no meio
for _ in range(max(10, N // 10)):
    v = rnd.sample(nomes, 3) + rnd.sample(aliases, 1) + (["naoexiste"] if rnd.random() < .5 else []) + rnd.sample(kos, 1)
    rnd.shuffle(v)
    caso(*B, *rnd.choice(opts), *v)
# opções e erros
for a in [[], ["-h"], ["--help"], ["-x"], ["--xyz"], ["-F"], ["--field"], ["-k"], ["-b"], ["--fi", "alias", "e1000e"],
          ["--auth", "e1000e"], ["-k", "naoexiste", "e1000e"], ["-b", "/naoexiste", "e1000e"], ["-b", RAIZ, "e1000e"],
          ["-k", KVER, "e1000e"], ["-b", RAIZ, "-k", KVER], ["e1000e"], ["-m", "naoexiste"], ["*"], ["e1000e", "--", "-a"],
          [*B, "pci:v*"], [*B, "usb:*"], [*B, "abc]"], [*B, "a[b"], [*B, "symbol:naoexiste"], [*B, "e1000e:x"],
          [*B, "e1000e.ko"], [*B, "./e1000e.ko.zst"], [*B, "-F", "parm", "-p", "e1000e"], [*B, "-p", "-F", "alias", "e1000e"],
          [*B, "-0", "-0", "e1000e"], [*B, "--null", "--modname", "e1000e"], [*B, "--basedir", RAIZ, "e1000e"],
          [*B, "--set-version=" + KVER, "e1000e"], [*B, "-mpae1000e"]]:
    caso(*a)
# módulo sintético com chaves compridas (mais de 15 letras), sem "=", vazias e parm esquisitos
from elfgen import modulo
for i, mi in enumerate([
        ["chave_bem_comprida_mesmo=1", "exatamente15ccc=x", "dezesseis_chars=y", "semigual", "=sochave", "", "license=GPL"],
        ["parm=a:int", "parm=b:", "parm=:x", "parmtype=a:int", "parmtype=c:charp", "parm=semdoispontos", "parmtype=zz"],
        ["alias=" + "x" * 300, "author=" + "\xc3\xa9" * 3, "description=tem\ttab", "name=nome_diferente", "depends=a,b,,c"]]):
    with open(f"{W}/sint{i}.ko", "wb") as fh:
        fh.write(modulo(mi))
    for o in [[], ["-0"], ["-F", "chave_bem_comprida_mesmo"], ["-p"], ["-a", "-0"], ["-F", "parm"], ["-F", "name"], ["-n"]]:
        caso(*B, *o, f"{W}/sint{i}.ko")
# caminho relativo e diretório de trabalho
caso(*B, os.path.basename(kos[1]), cwd=W)
caso(*B, "./" + os.path.basename(kos[1]), cwd=W)
caso("-b", os.path.relpath(RAIZ, W), "-k", KVER, "e1000e", cwd=W)
ok = P.fim()
sys.exit(0 if ok else 1)
