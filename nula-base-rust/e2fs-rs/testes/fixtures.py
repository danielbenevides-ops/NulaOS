"""Cria os arquivos de teste dentro das imagens montadas por testes/ns.sh (rodar dentro dele).
Idempotente: cria o que falta e põe de novo os atributos (+i, +a, +d...) com o chattr em C de
referência, porque o ns.sh tira +i/+a de tudo ao sair. Só mexe em /tmp/e2-mnt/*/t."""
import os, socket, subprocess, sys

M = "/tmp/e2-mnt"
CH = os.environ.get("NULA_E2_CHATTR_C", "/tmp/e2-cbin/chattr")
assert os.path.ismount(M + "/ext4"), "rode dentro do testes/ns.sh"


def ch(*a):
    subprocess.run([CH, *a], check=False, stderr=subprocess.DEVNULL)


def arq(p, dados=b"", modo=None):
    if not os.path.lexists(p):
        with open(p, "wb") as f:
            f.write(dados)
    if modo is not None:
        os.chmod(p, modo)


def pasta(p, modo=None):
    os.makedirs(p, exist_ok=True)
    if modo is not None:
        os.chmod(p, modo)


def link(alvo, p):
    if not os.path.lexists(p):
        os.symlink(alvo, p)


def esparso(p, blocos, passo, bs):
    """um bloco escrito a cada `passo` blocos: um extent por bloco escrito"""
    if os.path.exists(p):
        return
    with open(p, "wb") as f:
        for k in range(blocos):
            f.seek(k * passo * bs)
            f.write(bytes([65 + k % 26]) * bs)


def intercalado(pa, pb, n, bs):
    """dois arquivos escritos em pedaços alternados com fsync: ficam fragmentados"""
    if os.path.exists(pa):
        return
    with open(pa, "wb") as a, open(pb, "wb") as b:
        for k in range(n):
            a.write(b"a" * bs); a.flush(); os.fsync(a.fileno())
            b.write(b"b" * bs); b.flush(); os.fsync(b.fileno())


def arvore(base, bs, cheio=True):
    pasta(base)
    arq(base + "/a.txt", b"ola\n")
    arq(base + "/vazio")
    arq(base + "/com espaco", b"x")
    arq(base + "/acentuação-ç", b"y")
    arq(base + "/linha\nquebrada", b"z")
    arq(base + "/.oculto", b"o")
    arq(base + "/-comeca-com-traco", b"t")
    arq(base + "/" + "n" * 255, b"longo")
    pasta(base + "/d1/d2/d3")
    arq(base + "/d1/f1", b"1")
    arq(base + "/d1/d2/f2", b"2")
    arq(base + "/d1/d2/d3/f3", b"3")
    pasta(base + "/d1/.escondida")
    arq(base + "/d1/.escondida/x", b"x")
    pasta(base + "/pasta_vazia")
    link("a.txt", base + "/link_arq")
    link("d1", base + "/link_pasta")
    link("nao_existe", base + "/link_quebrado")
    link("link_ciclo", base + "/link_ciclo")
    if not os.path.lexists(base + "/fifo"):
        os.mkfifo(base + "/fifo")
    if not os.path.lexists(base + "/sock"):
        s = socket.socket(socket.AF_UNIX); s.bind(base + "/sock"); s.close()
    if not os.path.lexists(base + "/chardev"):
        try:
            os.mknod(base + "/chardev", 0o20644, os.makedev(1, 3))
        except OSError:
            pass
    if not os.path.lexists(base + "/hard"):
        os.link(base + "/a.txt", base + "/hard")
    arq(base + "/sem_perm", b"s", 0o000)
    pasta(base + "/pasta_fechada", 0o755)
    arq(base + "/pasta_fechada/dentro", b"d")
    os.chmod(base + "/pasta_fechada", 0o000)
    pasta(base + "/pasta_so_x", 0o711)
    arq(base + "/pasta_so_x/f", b"f")
    for nome in ("imut", "apnd", "nodump", "noatime", "sync", "dirsync_arq", "varias", "jdata", "secrm", "topo"):
        arq(base + "/" + nome, nome.encode())
    pasta(base + "/dir_dirsync")
    pasta(base + "/dir_topo")
    pasta(base + "/dir_imut")
    arq(base + "/dir_imut/dentro", b"d")
    if cheio:
        pasta(base + "/muitos")
        for k in range(600):
            arq(base + "/muitos/arquivo_%04d" % k, b"m")
        pasta(base + "/fundo")
        p = base + "/fundo"
        for k in range(40):
            p += "/nivel%02d" % k
            pasta(p)
        arq(p + "/folha", b"f")
        esparso(base + "/esparso", 400, 2, bs)
        esparso(base + "/esparso_pouco", 5, 7, bs)
        intercalado(base + "/frag_a", base + "/frag_b", 40, bs)
        if not os.path.exists(base + "/grande"):
            with open(base + "/grande", "wb") as f:
                f.write(os.urandom(4 * 1024 * 1024))
        if not os.path.exists(base + "/fallocado"):
            fd = os.open(base + "/fallocado", os.O_CREAT | os.O_WRONLY)
            os.posix_fallocate(fd, 0, 256 * 1024)
            os.close(fd)
        if not os.path.exists(base + "/meio_fallocado"):
            fd = os.open(base + "/meio_fallocado", os.O_CREAT | os.O_WRONLY)
            os.posix_fallocate(fd, 0, 64 * 1024)
            os.pwrite(fd, b"q" * 8192, 16384)
            os.close(fd)
        if not os.path.exists(base + "/com_xattr"):
            arq(base + "/com_xattr", b"xa")
            try:
                os.setxattr(base + "/com_xattr", "user.grande", b"v" * 3000)
            except OSError:
                pass
        if not os.path.exists(base + "/buraco_fim"):
            with open(base + "/buraco_fim", "wb") as f:
                f.write(b"c" * 5000)
                f.truncate(10 * 1024 * 1024)
    # atributos (de novo a cada vez)
    ch("+i", base + "/imut")
    ch("+a", base + "/apnd")
    ch("+d", base + "/nodump")
    ch("+A", base + "/noatime")
    ch("+S", base + "/sync")
    ch("+D", base + "/dir_dirsync")
    ch("+T", base + "/dir_topo")
    ch("+dAS", base + "/varias")
    ch("+j", base + "/jdata")
    ch("+s", base + "/secrm")
    ch("+i", base + "/dir_imut")
    ch("+d", base + "/d1/d2")


for fs, bs in (("ext4", 4096), ("ext2", 1024), ("ext4k1", 1024)):
    arvore(f"{M}/{fs}/t", bs)
    if fs == "ext2" and not os.path.exists(f"{M}/ext2/t/indireto"):
        # passa dos 12 blocos diretos e do indireto simples (256 por bloco de 1k): duplo indireto
        with open(f"{M}/ext2/t/indireto", "wb") as f:
            f.write(os.urandom(400 * 1024))
        intercalado(f"{M}/ext2/t/ind_a", f"{M}/ext2/t/ind_b", 300, 1024)
arvore(f"{M}/tmpfs/t", 4096, cheio=False)
arvore(f"{M}/ramfs/t", 4096, cheio=False)
if not os.path.exists(f"{M}/ext4/t/pequeno_inline"):
    arq(f"{M}/ext4/t/pequeno_inline", b"cabe no inode\n")
os.sync()
print("fixtures prontas")
