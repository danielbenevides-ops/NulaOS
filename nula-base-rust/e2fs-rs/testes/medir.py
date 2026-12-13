#!/usr/bin/env python3
"""Mede tempo (hyperfine -N, preso só no núcleo 3) e pico de memória (ru_maxrss em 40 rodadas:
menor, mediana e maior) do C e do Rust. Rodar dentro do testes/ns.sh.

Uso: python3 -I testes/medir.py FERRAMENTA 'args1' 'args2' ...
  C = NULA_C_DIR/FERRAMENTA (padrão /tmp/e2-cbin), Rust = NULA_RS_DIR/FERRAMENTA (padrão /tmp/e2-bin).
  NULA_NUCLEO (padrão 3), NULA_RODADAS (padrão 300), NULA_CWD (pasta onde rodar).
  Cada comando roda com stdout em /dev/null. PREPARA='comando sh' roda antes de cada rodada.
"""
import json, os, shlex, statistics, subprocess, sys, tempfile

ferr = sys.argv[1]
casos = sys.argv[2:]
cdir = os.environ.get("NULA_C_DIR", "/tmp/e2-cbin")
rdir = os.environ.get("NULA_RS_DIR", "/tmp/e2-bin")
nucleo = os.environ.get("NULA_NUCLEO", "3")
rod = os.environ.get("NULA_RODADAS", "300")
cwd = os.environ.get("NULA_CWD")
prep = os.environ.get("PREPARA")
MAXRSS = os.environ.get("NULA_MAXRSS", "/tmp/e2-maxrss")


def rss(argv):
    vals = []
    for _ in range(40):
        if prep:
            subprocess.run(prep, shell=True, check=False)
        r = subprocess.run(["taskset", "-c", nucleo, MAXRSS] + argv, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, cwd=cwd)
        vals.append(int(r.stderr.decode().strip().splitlines()[-1]))
    return min(vals), int(statistics.median(vals)), max(vals)


for c in casos:
    a = shlex.split(c)
    cmdc = [os.path.join(cdir, ferr)] + a
    cmdr = [os.path.join(rdir, ferr)] + a
    with tempfile.NamedTemporaryFile(suffix=".json") as j:
        h = ["taskset", "-c", nucleo, "hyperfine", "-N", "-w", "20", "-r", rod, "-i", "--export-json", j.name]
        if prep:
            h += ["--prepare", prep]
        h += [shlex.join(cmdc), shlex.join(cmdr)]
        subprocess.run(h, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=True, cwd=cwd)
        res = json.load(open(j.name))["results"]
    tc, tr = res[0]["mean"] * 1000, res[1]["mean"] * 1000
    sc, sr = res[0]["stddev"] * 1000, res[1]["stddev"] * 1000
    mc, mr = rss(cmdc), rss(cmdr)
    print(f"| {ferr} {c} | C {tc:.2f} ± {sc:.2f} ms | Rust {tr:.2f} ± {sr:.2f} ms | {tc/tr:.2f}x | RSS C {mc[0]}/{mc[1]}/{mc[2]} KB | Rust {mr[0]}/{mr[1]}/{mr[2]} KB |", flush=True)
