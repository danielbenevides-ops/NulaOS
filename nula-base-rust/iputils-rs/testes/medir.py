#!/usr/bin/env python3
"""Mede tempo (taskset -c 2 hyperfine -N; mediana e média) e pico de memória (ru_maxrss em 40 rodadas: menor e
mediana) do C e do Rust. Rodar dentro da rede de teste quando o caso usa a rede:
  bash testes/rede.sh python3 -I testes/medir.py FERRAMENTA 'args1' 'args2' ...
C: NULA_C_DIR/FERRAMENTA (padrão /tmp/ip-c). Rust: NULA_RS_DIR/FERRAMENTA (padrão /tmp/ip-rs,
links pro nula-iputils). NULA_RODADAS (padrão 200), NULA_NUCLEO (padrão 2).
O ajudante de RAM é testes/maxrss.c (gcc -O2 -o /tmp/ip-maxrss testes/maxrss.c)."""
import json, os, shlex, statistics, subprocess, sys, tempfile

ferr = sys.argv[1]
casos = sys.argv[2:]
cdir = os.environ.get("NULA_C_DIR", "/tmp/ip-c")
rdir = os.environ.get("NULA_RS_DIR", "/tmp/ip-rs")
nucleo = os.environ.get("NULA_NUCLEO", "2")
rod = os.environ.get("NULA_RODADAS", "200")
MAXRSS = os.environ.get("NULA_MAXRSS", "/tmp/ip-maxrss")


def rss(argv):
    v = []
    for _ in range(40):
        r = subprocess.run(["taskset", "-c", nucleo, MAXRSS] + argv, stdin=subprocess.DEVNULL,
                           stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
        v.append(int(r.stderr.decode().strip().splitlines()[-1]))
    return min(v), int(statistics.median(v))


for c in casos:
    a = shlex.split(c)
    cmdc = [os.path.join(cdir, ferr)] + a
    cmdr = [os.path.join(rdir, ferr)] + a
    with tempfile.NamedTemporaryFile(suffix=".json") as j:
        h = ["taskset", "-c", nucleo, "hyperfine", "-N", "-w", "10", "-r", rod, "-i", "--export-json", j.name,
             shlex.join(cmdc), shlex.join(cmdr)]
        subprocess.run(h, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=True)
        res = json.load(open(j.name))["results"]
    tc, tr = res[0]["median"] * 1000, res[1]["median"] * 1000
    sc, sr = res[0]["mean"] * 1000, res[1]["mean"] * 1000
    (mc, mdc), (mr, mdr) = rss(cmdc), rss(cmdr)
    print(f"| {ferr} {c} | C {tc:.3f} ms (média {sc:.3f}) | Rust {tr:.3f} ms (média {sr:.3f}) | {tc/tr:.2f}x | "
          f"RSS C {mc} (med {mdc}) KB | Rust {mr} (med {mdr}) KB |", flush=True)
