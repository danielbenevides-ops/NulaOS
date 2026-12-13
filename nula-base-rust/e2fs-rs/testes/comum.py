"""Comparação byte a byte entre o e2fsprogs 1.47.2 em C e o nula-e2fs.

Cada caso roda os dois com o mesmo argv[0], o mesmo ambiente e a mesma entrada, e compara
stdout, stderr e o código de saída (e, se pedido, o estado dos arquivos depois). Também roda
cada caso com >/dev/full, 2>/dev/full, >&- e 2>&- (NULA_REDIR=0 desliga).

Variáveis de ambiente:
  NULA_C_DIR    pasta dos binários em C (padrão /tmp/e2-cbin)
  NULA_RS       caminho do nula-e2fs (padrão /tmp/e2-target/x86_64-unknown-linux-gnu/release/nula-e2fs)
  NULA_VERBOSO  1 = mostra cada diferença inteira
"""
import os
import subprocess

C_DIR = os.environ.get("NULA_C_DIR", "/tmp/e2-cbin")
RS = os.environ.get("NULA_RS", "/tmp/e2-target/x86_64-unknown-linux-gnu/release/nula-e2fs")
VERBOSO = os.environ.get("NULA_VERBOSO") == "1"
REDIR = os.environ.get("NULA_REDIR", "1") == "1"
NOBODY = ["setpriv", "--reuid=65534", "--regid=65534", "--clear-groups", "--"]


def b(x):
    return x if isinstance(x, bytes) else x.encode()


def roda(exe, argv, env, stdin=b"", cwd=None, timeout=60, redir=None, wrapper=None):
    """redir: None, 'full1' (>/dev/full), 'full2' (2>/dev/full), 'fecha1' (>&-), 'fecha2' (2>&-)"""
    out = subprocess.PIPE
    err = subprocess.PIPE
    pre = None
    abertos = []
    if redir == "full1":
        out = open("/dev/full", "wb"); abertos.append(out)
    elif redir == "full2":
        err = open("/dev/full", "wb"); abertos.append(err)
    elif redir == "fecha1":
        pre = lambda: os.close(1)
    elif redir == "fecha2":
        pre = lambda: os.close(2)
    args = [b(a) for a in argv]
    if wrapper:
        # o wrapper (setpriv) roda o programa com o mesmo argv[0]: exec -a do bash
        args = [b(w) for w in wrapper] + [b"/bin/bash", b"-c", b'exec -a "$0" "$@"', args[0], b(exe)] + args[1:]
        exe_real = None
    else:
        exe_real = exe
    try:
        p = subprocess.run(args, executable=exe_real, env=env, input=stdin, stdout=out, stderr=err,
                           cwd=cwd, timeout=timeout, preexec_fn=pre)
        so = p.stdout if p.stdout is not None else b""
        se = p.stderr if p.stderr is not None else b""
        return so, se, p.returncode
    except subprocess.TimeoutExpired:
        return b"", b"TIMEOUT", -999
    finally:
        for f in abertos:
            f.close()


class Placar:
    def __init__(self, nome):
        self.nome = nome
        self.iguais = 0
        self.total = 0
        self.difs = []

    def caso(self, ferramenta, args, env_extra=None, stdin=b"", locales=("C", "C.UTF-8"),
             argv0=None, cwd=None, wrapper=None, prepara=None, estado=None, redirs=None, filtro=None):
        """prepara(): chamado antes de cada execução (deixa os arquivos como no começo).
        estado(): devolve algo comparável que descreve os arquivos depois da execução."""
        if redirs is None:
            redirs = [None] + (["full1", "full2", "fecha1", "fecha2"] if REDIR else [])
        for loc in locales:
            for rd in redirs:
                env = {"PATH": "/usr/bin:/bin", "LC_ALL": loc}
                if env_extra:
                    env.update(env_extra)
                a0 = argv0 if argv0 is not None else ferramenta
                argv = [a0] + list(args)
                res = []
                for exe in (os.path.join(C_DIR, ferramenta), RS):
                    if prepara:
                        prepara()
                    r = roda(exe, argv, env, stdin, cwd, redir=rd, wrapper=wrapper)
                    if filtro:
                        r = (filtro(r[0]), filtro(r[1]), r[2])
                    if estado:
                        r = r + (estado(),)
                    res.append(r)
                rc, rr = res
                self.total += 1
                if rc == rr:
                    self.iguais += 1
                else:
                    self.difs.append((loc, rd, argv))
                    if VERBOSO or len(self.difs) <= 15:
                        print(f"DIFERENTE [{loc}] [{rd}] {argv!r} env={env_extra!r} wrapper={bool(wrapper)}")
                        for k, n in enumerate(("stdout", "stderr", "saída", "estado")):
                            if k < len(rc) and rc[k] != rr[k]:
                                print(f"  {n} C : {rc[k]!r}"[:700])
                                print(f"  {n} RS: {rr[k]!r}"[:700])

    def fim(self):
        print(f"{self.nome}: {self.iguais}/{self.total} casos iguais ao C")
        return 0 if self.iguais == self.total else 1
