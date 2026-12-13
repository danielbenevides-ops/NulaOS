"""Comparação byte a byte entre o binário em C e o nula-utillinux.

Cada caso roda os dois com o mesmo argv[0], o mesmo ambiente e a mesma entrada, e compara
stdout, stderr e o código de saída. Uso pelos scripts testes/*_casos.py.

Variáveis de ambiente:
  NULA_C_DIR    pasta dos binários em C (padrão /usr/bin)
  NULA_RS       caminho do nula-utillinux (padrão /tmp/ul-target/x86_64-unknown-linux-gnu/release/nula-utillinux)
  NULA_VERBOSO  1 = mostra cada diferença inteira
"""
import os
import subprocess
import sys

C_DIR = os.environ.get("NULA_C_DIR", "/usr/bin")
RS = os.environ.get("NULA_RS", "/tmp/ul-target/x86_64-unknown-linux-gnu/release/nula-utillinux")
VERBOSO = os.environ.get("NULA_VERBOSO") == "1"


def b(x):
    return x if isinstance(x, bytes) else x.encode()


def roda(exe, argv, env, stdin=b"", cwd=None, timeout=20):
    try:
        p = subprocess.run([b(a) for a in argv], executable=exe, env=env, input=stdin,
                           stdout=subprocess.PIPE, stderr=subprocess.PIPE, cwd=cwd, timeout=timeout)
        return p.stdout, p.stderr, p.returncode
    except subprocess.TimeoutExpired:
        return b"", b"TIMEOUT", -999


class Placar:
    def __init__(self, nome):
        self.nome = nome
        self.iguais = 0
        self.total = 0
        self.difs = []

    def caso(self, ferramenta, args, env_extra=None, stdin=b"", locales=("C", "C.UTF-8"),
             argv0=None, cwd=None, c_exe=None, filtro=None):
        """Roda um caso em cada locale. filtro(bytes)->bytes pode limpar algo que muda entre
        execuções (por exemplo um PID)."""
        for loc in locales:
            env = {"PATH": "/usr/bin:/bin", "LC_ALL": loc}
            if env_extra:
                env.update(env_extra)
            a0 = argv0 if argv0 is not None else ferramenta
            argv = [a0] + list(args)
            rc = roda(c_exe or os.path.join(C_DIR, ferramenta), argv, env, stdin, cwd)
            rr = roda(RS, argv, env, stdin, cwd)
            if filtro:
                rc = (filtro(rc[0]), filtro(rc[1]), rc[2])
                rr = (filtro(rr[0]), filtro(rr[1]), rr[2])
            self.total += 1
            if rc == rr:
                self.iguais += 1
            else:
                self.difs.append((loc, argv, env_extra, rc, rr))
                if VERBOSO or len(self.difs) <= 15:
                    print(f"DIFERENTE [{loc}] {argv!r} env={env_extra!r}")
                    for k, n in enumerate(("stdout", "stderr", "saída")):
                        if rc[k] != rr[k]:
                            print(f"  {n} C : {rc[k]!r}"[:600])
                            print(f"  {n} RS: {rr[k]!r}"[:600])

    def fim(self):
        print(f"{self.nome}: {self.iguais}/{self.total} casos iguais ao C")
        return 0 if self.iguais == self.total else 1
