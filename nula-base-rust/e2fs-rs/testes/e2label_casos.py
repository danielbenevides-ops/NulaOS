"""Casos do e2label (só leitura). Cria imagens pequenas em /tmp/e2-img/rot (cópias do começo
das imagens de teste com o superbloco mexido: nome do volume, checksum, magic, recursos...) e
compara C e Rust. Rodar dentro do testes/ns.sh (aí as 3 imagens grandes estão montadas e o C
usa o ioctl do fs montado; o Rust passa pro C nesse caso).
  bash testes/ns.sh python3 -I testes/e2label_casos.py"""
import os, random, struct, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import Placar

rnd = random.Random(int(os.environ.get("NULA_SEMENTE", "777")))
D = "/tmp/e2-img/rot"
assert D.startswith("/tmp/e2-")
os.makedirs(D, exist_ok=True)
ENV = {"NULA_E2FS_C": os.environ.get("NULA_C_DIR", "/tmp/e2-cbin")}
MK = os.environ.get("NULA_E2_MKE2FS", "/tmp/e2-cbin/mke2fs")
p = Placar("e2label")


def crc32c(crc, data):
    for x in data:
        crc ^= x
        for _ in range(8):
            crc = (crc >> 1) ^ 0x82F63B78 if crc & 1 else crc >> 1
    return crc


def le(buf, off, n):
    return int.from_bytes(buf[off:off + n], "little")


def put(buf, off, n, v):
    buf[off:off + n] = (v % (1 << (8 * n))).to_bytes(n, "little")


bases = {}
# imagens pequenas próprias, de vários tipos (mkfs só em arquivo, em /tmp/e2-img/rot)
for nome, opts, tam in (("ext4", ["-t", "ext4", "-L", "rotulo-ext4"], "8M"), ("ext2", ["-t", "ext2", "-b", "1024", "-L", "r2"], "4M"),
                        ("ext3", ["-t", "ext3", "-L", "dezesseis_bytes!"], "8M"), ("semlabel", ["-t", "ext4"], "8M"),
                        ("64bit", ["-t", "ext4", "-O", "64bit,meta_bg,^resize_inode", "-L", "m"], "16M"),
                        ("bigalloc", ["-t", "ext4", "-O", "bigalloc", "-C", "16384", "-L", "big"], "32M"),
                        ("jdev", ["-O", "journal_dev", "-b", "1024", "-L", "jornal"], "4M"),
                        ("oldrev", ["-t", "ext2", "-r", "0"], "2M"),
                        ("nocsum", ["-t", "ext4", "-O", "^metadata_csum", "-L", "nocsum"], "8M"),
                        ("mmp", ["-t", "ext4", "-O", "mmp", "-L", "mmp"], "8M"),
                        ("inode128", ["-t", "ext4", "-I", "128", "-L", "i128"], "8M")):
    f = f"{D}/{nome}.img"
    if not os.path.exists(f):
        r = subprocess.run([MK, "-q", "-F", "-E", "hash_seed=0e2f0e2f-0000-4000-8000-000000000001", "-U", "0e2f0e2f-0000-4000-8000-0000000000b1"] + opts + [f, tam],
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        if r.returncode != 0:
            continue
    bases[nome] = f


def variante(base, nome, mexe, csum=True):
    with open(base, "rb") as f:
        dados = bytearray(f.read(65536))
    sb = dados[1024:2048]
    mexe(sb)
    if csum and le(sb, 100, 4) & 0x400:
        put(sb, 1020, 4, crc32c(0xFFFFFFFF, bytes(sb[:1020])))
    dados[1024:2048] = sb
    f = f"{D}/{nome}.img"
    with open(f, "wb") as g:
        g.write(dados)
    return f


def nome_vol(v):
    def m(sb):
        sb[120:136] = (v + b"\0" * 16)[:16]
    return m


arqs = list(bases.values())
e4 = bases["ext4"]
for k, v in enumerate([b"", b"a", b"com espaco", "acentuação".encode(), b"\xff\xfe\x80", b"x" * 16, b"tab\there", b"nova\nlinha", b"-V", b"%s%d"]):
    arqs.append(variante(e4, f"nome{k}", nome_vol(v)))
    arqs.append(variante(bases["ext2"], f"nome2_{k}", nome_vol(v)))
# superblocos com problema (o C é quem fala)
arqs.append(variante(e4, "csum_ruim", lambda sb: put(sb, 1020, 4, 12345), csum=False))
arqs.append(variante(e4, "csum_tipo", lambda sb: put(sb, 373, 1, 2)))
arqs.append(variante(e4, "magic", lambda sb: put(sb, 56, 2, 0x1234)))
arqs.append(variante(e4, "rev2", lambda sb: put(sb, 76, 4, 2)))
arqs.append(variante(e4, "incompat", lambda sb: put(sb, 96, 4, le(sb, 96, 4) | 0x1000)))
arqs.append(variante(e4, "compr", lambda sb: put(sb, 96, 4, le(sb, 96, 4) | 0x1)))
arqs.append(variante(e4, "rocompat", lambda sb: put(sb, 100, 4, le(sb, 100, 4) | 0x80000)))
arqs.append(variante(e4, "logbs", lambda sb: (put(sb, 24, 4, 7), put(sb, 28, 4, 7))))
arqs.append(variante(e4, "logcs", lambda sb: put(sb, 28, 4, 5)))
arqs.append(variante(e4, "flex", lambda sb: put(sb, 372, 1, 40)))
arqs.append(variante(e4, "isize", lambda sb: put(sb, 88, 2, 100)))
arqs.append(variante(e4, "isize2", lambda sb: put(sb, 88, 2, 384)))
arqs.append(variante(e4, "isize3", lambda sb: put(sb, 88, 2, 8192)))
arqs.append(variante(e4, "ipg0", lambda sb: put(sb, 40, 4, 0)))
arqs.append(variante(e4, "bpg", lambda sb: (put(sb, 32, 4, 4), put(sb, 36, 4, 4))))
arqs.append(variante(e4, "bpg2", lambda sb: put(sb, 32, 4, 100)))
arqs.append(variante(e4, "first", lambda sb: put(sb, 20, 4, 0xFFFFFFF)))
arqs.append(variante(e4, "icount", lambda sb: put(sb, 0, 4, le(sb, 0, 4) + 1)))
arqs.append(variante(e4, "desc", lambda sb: put(sb, 96, 4, le(sb, 96, 4) | 0x80) or put(sb, 254, 2, 48)))
arqs.append(variante(e4, "desc0", lambda sb: put(sb, 96, 4, le(sb, 96, 4) | 0x80) or put(sb, 254, 2, 0)))
arqs.append(variante(e4, "metabg", lambda sb: put(sb, 96, 4, le(sb, 96, 4) | 0x10) or put(sb, 260, 4, 99)))
arqs.append(variante(e4, "jdevflag", lambda sb: put(sb, 96, 4, le(sb, 96, 4) | 0x8)))
arqs.append(variante(e4, "recover", lambda sb: put(sb, 96, 4, le(sb, 96, 4) | 0x4)))
arqs.append(variante(e4, "casefold", lambda sb: put(sb, 96, 4, le(sb, 96, 4) | 0x20000)))
# aleatórios: um byte do superbloco trocado (com e sem checksum certo)
for k in range(120):
    def m(sb, k=k):
        r = random.Random(k)
        pos = r.choice([0, 4, 20, 24, 28, 32, 36, 40, 56, 57, 76, 88, 96, 97, 98, 100, 101, 120, 125, 135, 254, 260, 336, 372, 373, r.randrange(0, 1020)])
        sb[pos] = r.randrange(256)
    arqs.append(variante(rnd.choice(list(bases.values())), f"aleat{k}", m, csum=(k % 3 != 0)))
# arquivos que não são imagem
with open(f"{D}/curto.img", "wb") as g:
    g.write(b"\0" * 1500)
with open(f"{D}/vazio.img", "wb") as g:
    pass
with open(f"{D}/texto.img", "wb") as g:
    g.write(b"ola\n" * 1000)
arqs += [f"{D}/curto.img", f"{D}/vazio.img", f"{D}/texto.img", f"{D}/nao_existe.img", D, "/dev/null", "/tmp/e2-img/ext4.img",
         "/tmp/e2-img/ext2.img", "/tmp/e2-img/ext4k1.img", "LABEL=nula-ext4", "UUID=0e2f0e2f-0000-4000-8000-0000000000a4",
         f"{e4}?blocksize=1024", "", "-V", "--help", "relativo.img"]

with open(f"{D}/relativo.img", "wb") as g, open(e4, "rb") as h:
    g.write(h.read(65536))
for a in arqs:
    p.caso("e2label", [a], env_extra=ENV, cwd=D)
for a in ([], [e4, "novo"], ["a", "b", "c"], ["-h"]):
    if len(a) == 2:
        continue  # escrever o nome: não testamos aqui (vai pro C sem mudar nada)
    p.caso("e2label", a, env_extra=ENV, cwd=D)
# montado num caminho com o mesmo arquivo (loop): o C usa o ioctl; Rust passa pro C
sys.exit(p.fim())
