"""Comparação byte a byte entre o iputils 20250605 em C e o nula-iputils.

Cada caso roda os dois com o mesmo argv[0], o mesmo ambiente e os mesmos argumentos, em
LC_ALL=C e LC_ALL=C.UTF-8, e compara stdout, stderr e o código de saída. Cada caso roda também
nos modos de saída com erro: >/dev/full, 2>/dev/full, >&- e 2>&- (e, se pedido, com o cano do
stdout fechado, que mata por SIGPIPE).

Onde há tempo de ida e volta, o filtro troca só os números de tempo por X (ver norm_tempo).

Variáveis de ambiente:
  NULA_C_DIR   pasta dos binários em C (padrão /tmp/ip-c)
  NULA_RS      caminho do nula-iputils (padrão /tmp/ip-rs/nula-iputils)
  NULA_VERBOSO 1 = mostra cada diferença inteira
"""
import os
import re
import subprocess

C_DIR = os.environ.get("NULA_C_DIR", "/tmp/ip-c")
RS = os.environ.get("NULA_RS", "/tmp/ip-rs/nula-iputils")
VERBOSO = os.environ.get("NULA_VERBOSO") == "1"

MODOS_TODOS = ("normal", ">/dev/full", "2>/dev/full", ">&-", "2>&-")


def b(x):
    return x if isinstance(x, bytes) else x.encode()


def norm_tempo(x):
    """troca só os números de tempo ("  0.031ms", "12.5 ms" etc.) por X."""
    x = re.sub(rb" *\d+\.\d{3}ms", b" Xms", x)
    return x


def _como_nobody():
    os.setgroups([])
    os.setgid(65534)
    os.setuid(65534)


def roda(exe, argv, env, modo, timeout=60, antes=None, nobody=False, sinal=None):
    """antes: comando (lista) que roda em segundo plano junto (ex.: injetar pacotes);
    nobody: roda como uid/gid 65534; sinal: (segundos, sinal) manda o sinal depois de tanto tempo."""
    import signal as _s
    import time as _t
    out = subprocess.PIPE
    err = subprocess.PIPE
    pre = None
    fechar = []
    if modo == ">/dev/full":
        out = open("/dev/full", "wb")
        fechar.append(out)
    elif modo == "2>/dev/full":
        err = open("/dev/full", "wb")
        fechar.append(err)
    elif modo == ">&-":
        out = subprocess.DEVNULL
        pre = lambda: os.close(1)
    elif modo == "2>&-":
        err = subprocess.DEVNULL
        pre = lambda: os.close(2)
    elif modo == "cano":
        r, w = os.pipe()
        os.close(r)
        out = w
        fechar.append(w)
    if nobody:
        pre0 = pre
        def pre():
            if pre0:
                pre0()
            _como_nobody()
    bg = subprocess.Popen(antes, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL) if antes else None
    try:
        p = subprocess.Popen([b(a) for a in argv], executable=exe, env=env, stdin=subprocess.DEVNULL,
                             stdout=out, stderr=err, preexec_fn=pre)
        if sinal:
            _t.sleep(sinal[0])
            p.send_signal(sinal[1])
        o, e = p.communicate(timeout=timeout)
        r = (o or b"", e or b"", p.returncode)
    except subprocess.TimeoutExpired:
        p.kill()
        p.communicate()
        r = (b"", b"TIMEOUT", -999)
    if bg:
        bg.wait()
    for f in fechar:
        if isinstance(f, int):
            os.close(f)
        else:
            f.close()
    return r


class Placar:
    def __init__(self, nome):
        self.nome = nome
        self.iguais = 0
        self.total = 0
        self.difs = []

    def caso(self, ferramenta, args, modos=MODOS_TODOS, locales=("C", "C.UTF-8"), argv0=None,
             filtro=None, env_extra=None, timeout=60, antes=None, nobody=False, sinal=None):
        for loc in locales:
            for modo in modos:
                env = {"PATH": "/usr/bin:/bin:/usr/sbin:/sbin", "LC_ALL": loc}
                if env_extra:
                    env.update(env_extra)
                a0 = argv0 if argv0 is not None else ferramenta
                argv = [a0] + list(args)
                rc = roda(os.path.join(C_DIR, ferramenta), argv, env, modo, timeout, antes, nobody, sinal)
                rr = roda(RS, argv, env, modo, timeout, antes, nobody, sinal)
                if filtro:
                    rc = (filtro(rc[0]), filtro(rc[1]), rc[2])
                    rr = (filtro(rr[0]), filtro(rr[1]), rr[2])
                self.total += 1
                if rc == rr:
                    self.iguais += 1
                else:
                    self.difs.append((loc, modo, argv, rc, rr))
                    if VERBOSO or len(self.difs) <= 15:
                        print(f"DIFERENTE [{loc}] [{modo}] {argv!r}")
                        for k, n in enumerate(("stdout", "stderr", "saída")):
                            if rc[k] != rr[k]:
                                print(f"  {n} C : {rc[k]!r}"[:900])
                                print(f"  {n} RS: {rr[k]!r}"[:900])

    def fim(self):
        print(f"{self.nome}: {self.iguais}/{self.total} casos iguais ao C")
        return 0 if self.iguais == self.total else 1
