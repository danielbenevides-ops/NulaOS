# Peças comuns dos testes: roda o C e o Rust com o mesmo argv[0] e compara
# stdout, stderr e código de saída, em LC_ALL=C e LC_ALL=C.UTF-8.
import os, subprocess, sys

KMOD_C = os.environ.get("KMOD_C", "/usr/bin/kmod")
KMOD_R = os.environ.get("KMOD_R", "/tmp/km-target/release/nula-kmod")
LOCAIS = ["C", "C.UTF-8"]


class Placar:
    def __init__(self, nome):
        self.nome = nome
        self.ok = 0
        self.bad = 0
        self.mostrados = 0

    def fim(self):
        print(f"{self.nome}: iguais {self.ok} / total {self.ok + self.bad}")
        return self.bad == 0


def roda(binario, argv, env=None, cwd=None, stdin=None, timeout=120):
    e = dict(os.environ)
    e.pop("KMOD_LOG", None)
    e.pop("MODPROBE_OPTIONS", None)
    if env:
        e.update(env)
    p = subprocess.run(argv, executable=binario, env=e, cwd=cwd, stdin=subprocess.DEVNULL if stdin is None else stdin,
                       stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=timeout)
    return p.returncode, p.stdout, p.stderr


def anota(argv, pares):
    """Com KM_DIFS=arquivo, grava um resumo de cada diferença (a primeira linha que muda),
    pra agrupar depois (ex.: ao comparar com outra versão do kmod)."""
    if not os.environ.get("KM_DIFS"):
        return
    with open(os.environ["KM_DIFS"], "a", encoding="latin1") as f:
        for nome, (a, b) in zip(("saida", "stdout", "stderr", "extra"), pares):
            if a != b:
                la, lb = a.split(b"\n"), b.split(b"\n")
                i = next((k for k in range(min(len(la), len(lb))) if la[k] != lb[k]), min(len(la), len(lb)))
                ca = la[i] if i < len(la) else b"<fim>"
                cb = lb[i] if i < len(lb) else b"<fim>"
                cmd = " ".join(x if isinstance(x, str) else x.decode("latin1") for x in argv)[:200]
                f.write(f"{cmd}\t{nome}\tC={ca[:160].decode('latin1')}\tR={cb[:160].decode('latin1')}\n")
                return


def compara(placar, argv, env=None, cwd=None, depois=None, rotulo=None, locais=LOCAIS):
    """Roda C e Rust com o mesmo argv (argv[0] decide a ferramenta). `depois(lado)` pode
    devolver bytes extras a comparar (por exemplo, arquivos gerados)."""
    for loc in locais:
        en = dict(env or {})
        en["LC_ALL"] = loc
        rc = roda(KMOD_C, argv, en, cwd)
        xc = depois("c") if depois else b""
        rr = roda(KMOD_R, argv, en, cwd)
        xr = depois("r") if depois else b""
        if rc == rr and xc == xr:
            placar.ok += 1
        else:
            placar.bad += 1
            anota(argv, ((str(rc[0]).encode(), str(rr[0]).encode()), (rc[1], rr[1]), (rc[2], rr[2]), (xc, xr)))
            if placar.mostrados < 15:
                placar.mostrados += 1
                print(f"DIFERENTE [{loc}] {rotulo or ' '.join(a if isinstance(a, str) else a.decode('latin1') for a in argv)}")
                for nome, a, b in (("saida", rc[0], rr[0]), ("stdout", rc[1], rr[1]), ("stderr", rc[2], rr[2]), ("extra", xc, xr)):
                    if a != b:
                        print(f"  {nome}: C={str(a)[:300]}")
                        print(f"  {nome}: R={str(b)[:300]}")
                sys.stdout.flush()
