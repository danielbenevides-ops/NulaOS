"""Casos do chattr: rodar dentro do testes/ns.sh. Só mexe em /tmp/e2-mnt/*/c (árvore criada aqui,
dentro das imagens de teste, do tmpfs e do ramfs do namespace). Antes de cada execução (C e
Rust) a árvore é apagada e criada de novo, igual; depois de cada uma, o estado (atributos,
versão mudou?, projeto) de tudo é comparado junto com stdout, stderr e código de saída.
  bash testes/ns.sh python3 -I testes/chattr_casos.py     (NULA_SEMENTE muda a semente)"""
import fcntl, os, random, shutil, socket, stat, struct, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from comum import Placar, NOBODY

M = "/tmp/e2-mnt"
assert os.path.ismount(M + "/ext4"), "rode dentro do testes/ns.sh"
rnd = random.Random(int(os.environ.get("NULA_SEMENTE", "777")))
ENV = {"NULA_E2FS_C": os.environ.get("NULA_C_DIR", "/tmp/e2-cbin")}
GETFLAGS, SETFLAGS, GETVER = 0x80086601, 0x40086602, 0x80087601
FSGETX = 0x801c581f
FS = ("ext4", "ext2", "tmpfs", "ramfs")


def abre(p):
    return os.open(p, os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW)


def getflags(p):
    fd = abre(p)
    try:
        return struct.unpack("i", fcntl.ioctl(fd, GETFLAGS, b"\0" * 8)[:4])[0]
    except OSError as e:
        return "erro%d" % e.errno
    finally:
        os.close(fd)


def setflags(p, f):
    fd = abre(p)
    try:
        fcntl.ioctl(fd, SETFLAGS, struct.pack("i", f) + b"\0" * 4)
    except OSError:
        pass
    finally:
        os.close(fd)


def outro(p, cmd, fmt):
    try:
        fd = abre(p)
    except OSError as e:
        return "erro%d" % e.errno
    try:
        r = fcntl.ioctl(fd, cmd, b"\0" * 28)
        return struct.unpack(fmt, r[:struct.calcsize(fmt)])
    except OSError as e:
        return "erro%d" % e.errno
    finally:
        os.close(fd)


def destrava(base):
    """tira i/a de tudo (pra poder apagar)"""
    for raiz, dirs, arqs in os.walk(base):
        for n in [raiz] + [os.path.join(raiz, x) for x in dirs + arqs]:
            try:
                st = os.lstat(n)
                if stat.S_ISREG(st.st_mode) or stat.S_ISDIR(st.st_mode):
                    f = getflags(n)
                    if isinstance(f, int) and f & 0x30:
                        setflags(n, f & ~0x30)
            except OSError:
                pass


def cria(fs):
    base = f"{M}/{fs}/c"
    if os.path.lexists(base):
        destrava(base)
        for raiz, dirs, arqs in os.walk(base):
            for d in dirs:
                try:
                    os.chmod(os.path.join(raiz, d), 0o755)
                except OSError:
                    pass
        shutil.rmtree(base)
    os.mkdir(base)
    def arq(n, dados=b"x"):
        with open(f"{base}/{n}", "wb") as f:
            f.write(dados)
    for n in ("a", "b", "imut", "apnd", "nodump", "-traco", "com espaco", "acentuação", "sem_perm", "grande"):
        arq(n, b"g" * 70000 if n == "grande" else n.encode())
    os.makedirs(f"{base}/d/sub/sub2")
    arq("d/f1"); arq("d/sub/f2"); arq("d/sub/sub2/f3"); arq("d/.oculto")
    os.mkdir(f"{base}/d_imut"); arq("d_imut/f")
    os.mkdir(f"{base}/d_dirsync")
    os.mkdir(f"{base}/vazia")
    os.mkdir(f"{base}/fechada"); arq("fechada/f")
    os.symlink("a", f"{base}/link_arq")
    os.symlink("d", f"{base}/link_pasta")
    os.symlink("nada", f"{base}/link_quebrado")
    os.mkfifo(f"{base}/fifo")
    s = socket.socket(socket.AF_UNIX); s.bind(f"{base}/sock"); s.close()
    try:
        os.mknod(f"{base}/chardev", 0o20644, os.makedev(1, 3))
    except OSError:
        pass
    os.chmod(f"{base}/sem_perm", 0)
    os.chmod(f"{base}/fechada", 0)
    for n, fl in (("imut", 0x10), ("apnd", 0x20), ("nodump", 0x40), ("d_imut", 0x10), ("d_dirsync", 0x10000)):
        f = getflags(f"{base}/{n}")
        if isinstance(f, int):
            setflags(f"{base}/{n}", f | fl)


class Arvore:
    def __init__(self, fss):
        self.fss = fss
        self.base_ver = {}

    def prepara(self):
        for fs in self.fss:
            cria(fs)
        self.base_ver = self.versoes()

    def entradas(self):
        r = []
        for fs in self.fss:
            for raiz, dirs, arqs in os.walk(f"{M}/{fs}/c"):
                dirs.sort()
                r.append(raiz)
                r += [os.path.join(raiz, x) for x in sorted(dirs + arqs)]
        return r

    def versoes(self):
        v = {}
        for n in self.entradas():
            st = os.lstat(n)
            if stat.S_ISREG(st.st_mode) or stat.S_ISDIR(st.st_mode):
                v[n] = outro(n, GETVER, "I")
        return v

    def estado(self):
        r = []
        for n in self.entradas():
            st = os.lstat(n)
            if stat.S_ISREG(st.st_mode) or stat.S_ISDIR(st.st_mode):
                ver = outro(n, GETVER, "I")
                ver = "mesma" if ver == self.base_ver.get(n) else ver
                proj = outro(n, FSGETX, "IIII")
                proj = proj[3] if isinstance(proj, tuple) else proj
                r.append((n, oct(st.st_mode), getflags(n), ver, proj))
            else:
                r.append((n, oct(st.st_mode)))
        return r


p = Placar("chattr")


def c(args, fss, **kw):
    a = Arvore(fss)
    e = dict(ENV); e.update(kw.pop("env", {}))
    p.caso("chattr", args, env_extra=e, prepara=a.prepara, estado=a.estado, **kw)


mods = ["+i", "-i", "+a", "-a", "+A", "-A", "+d", "-d", "+S", "+D", "-D", "+T", "+j", "+s", "+u", "+c", "+m", "+e", "-e",
        "+C", "+x", "+F", "+P", "+t", "=", "=i", "=ad", "=e", "=dA", "+iad", "-ia", "+dA", "-dA", "+e -i", "+d +A", "-a -i",
        "-R +d", "-R -i", "-R -ia", "-Rf +i", "-fR -a", "-R =d", "-v 5", "-v 0x10", "-v 010", "-v -1", "-v 4294967297",
        "-v 99999999999999999999999", "-p 0", "-p 1", "-p 0x0", "-v 7 +d", "-R -v 3", "-f -v 9 +d", "-pv 0 12", "-Rf",
        "-f", "-R", "+", "-", "=", "-v ''", "-p ''"]
erros = ["+i -i", "-a +a", "=a +i", "-i =d", "+Z", "-Z", "+V", "+E", "=N", "-v", "-p", "-v abc", "-v 12x", "-p 1x",
         "-v ' 5'", "-v '5 '", "-p ' '", "-v 08", "-v 0x", "-v -", "-pv 1", "-R"]


def alvos(fs):
    b = f"{M}/{fs}/c"
    return [b + "/" + n for n in ("a", "b", "imut", "apnd", "nodump", "d", "d/", "d/sub", "d_imut", "d_dirsync", "vazia", "link_arq",
            "link_pasta", "link_quebrado", "fifo", "sock", "chardev", "sem_perm", "fechada", "grande", "nao_existe",
            "com espaco", "acentuação", "d/sub/sub2/f3", "d/.oculto", "fechada/f", "d/sub/../f1")] + [b, b + "/"]


import shlex
# 1) cada modificação em cada alvo, em cada fs
for fs in FS:
    for m in mods:
        for al in rnd.sample(alvos(fs), 5):
            c(shlex.split(m) + [al], [fs])
# 2) modificações e vários alvos, sorteados
for _ in range(250):
    fs = rnd.choice(FS)
    m = shlex.split(rnd.choice(mods))
    if rnd.random() < 0.3:
        m += shlex.split(rnd.choice(mods))
    al = rnd.sample(alvos(fs), rnd.randint(1, 4))
    c(m + al, [fs])
# 3) -R na árvore inteira, nos 4 fs juntos
for m in ("-R +d", "-R -d", "-R +i", "-R -i", "-R +A", "-Rf +d", "-R =", "-R -v 77", "-R -p 0", "-R +a", "-R =A"):
    c(shlex.split(m) + [f"{M}/{fs}/c" for fs in FS], list(FS))
# 4) erros e casos de argumentos
for fs in ("ext4",):
    al = f"{M}/{fs}/c/a"
    for e in erros:
        c(shlex.split(e) + [al], [fs])
        c(shlex.split(e), [fs])
    for a in (["--", "+i", al], ["+i", "--", al], ["--", al], ["+d", "--", "-traco"], ["+d", "-traco"], ["-V", "+d", al],
              ["+d", "-V", al], ["-RV", "+d", al], ["+dV", al], [], ["-"], ["+"], ["+d"], ["-f"], ["+d", ""], ["+d", al, ""],
              ["-v", "1", "-p", "0", "+d", al], ["-v", "1", "+d", "-p", "0", al], ["+d", "+A", "-i", al]):
        c(a, [fs], cwd=f"{M}/{fs}/c")
for a0 in ("/usr/bin/chattr", "./chattr", "/x/y/chattr"):
    c(["+Z", "a"], ["ext4"], argv0=a0)
    c(["+d", "nao"], ["ext4"], argv0=a0, cwd=f"{M}/ext4/c")
# 5) usuário nobody (sem permissão)
for fs in ("ext4", "tmpfs", "ext2"):
    b = f"{M}/{fs}/c"
    for a in (["+i", b + "/a"], ["-i", b + "/imut"], ["+d", b + "/a"], ["-R", "+d", b], ["+d", b + "/sem_perm"], ["+d", b + "/fechada/f"],
              ["-v", "3", b + "/a"], ["-p", "1", b + "/a"], ["-f", "+i", b + "/a"], ["=", b + "/a"], ["=", b + "/sem_perm"]):
        c(a, [fs], wrapper=NOBODY)
sys.exit(p.fim())
