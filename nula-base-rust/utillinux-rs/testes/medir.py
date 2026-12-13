#!/usr/bin/env python3
"""Mede tempo (hyperfine -N -w 20 -r 300, preso no núcleo 2) e pico de memória (ru_maxrss,
menor de 5 rodadas) do C e do Rust para uma lista de comandos.

Uso: python3 testes/medir.py FERRAMENTA 'args1' 'args2' ...
  O C é /usr/bin/FERRAMENTA (ou NULA_C_DIR); o Rust é NULA_RS_DIR/FERRAMENTA (padrão /tmp/ul-bin,
  com links pro nula-utillinux). Variáveis: NULA_NUCLEO (padrão 2), NULA_RODADAS (300).
  STDIN=arquivo usa o arquivo como entrada padrão.
"""
import json, os, resource, shlex, subprocess, sys, tempfile

ferr = sys.argv[1]
casos = sys.argv[2:]
cdir = os.environ.get("NULA_C_DIR", "/usr/bin")
rdir = os.environ.get("NULA_RS_DIR", "/tmp/ul-bin")
nucleo = os.environ.get("NULA_NUCLEO", "2")
rod = os.environ.get("NULA_RODADAS", "300")
stdin = os.environ.get("STDIN")


MAXRSS = os.environ.get("NULA_MAXRSS", "/tmp/ul-maxrss")  # gcc -O2 -o /tmp/ul-maxrss testes/maxrss.c


def rss(argv):
    """menor ru_maxrss de 5 rodadas, medido pelo ajudante em C (testes/maxrss.c)."""
    best = None
    for _ in range(5):
        fi = open(stdin, "rb") if stdin else subprocess.DEVNULL
        r = subprocess.run([MAXRSS] + argv, stdin=fi, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
        v = int(r.stderr.decode().strip().splitlines()[-1])
        best = v if best is None else min(best, v)
    return best


for c in casos:
    a = shlex.split(c)
    cmdc = [os.path.join(cdir, ferr)] + a
    cmdr = [os.path.join(rdir, ferr)] + a
    with tempfile.NamedTemporaryFile(suffix=".json") as j:
        h = ["taskset", "-c", nucleo, "hyperfine", "-N", "-w", "20", "-r", rod, "-i", "--export-json", j.name]
        if stdin:
            h += ["--input", stdin]
        h += [shlex.join(cmdc), shlex.join(cmdr)]
        subprocess.run(h, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=True)
        res = json.load(open(j.name))["results"]
    tc, tr = res[0]["mean"] * 1000, res[1]["mean"] * 1000
    sc, sr = res[0]["stddev"] * 1000, res[1]["stddev"] * 1000
    mc, mr = rss(cmdc), rss(cmdr)
    print(f"| {ferr} {c} | C {tc:.2f} ± {sc:.2f} ms | Rust {tr:.2f} ± {sr:.2f} ms | {tc/tr:.2f}x | RSS C {mc} KB | Rust {mr} KB |")
