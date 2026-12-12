#!/usr/bin/env python3
"""Junta as medições do roteiro numa tabela, com % contra a base.

uso: python3 comparar.py [--base W0] [--meta 70] arquivos...
Lê CSV do MangoHud ou do PresentMon e JSON do CapFrameX.
A variante sai do começo do nome do arquivo, até o primeiro "-" ou "_":
  W0-1.csv, W0-2.csv, W0-3.csv -> W0 (3 rodadas, vale a mediana)
FPS médio = 1000 / tempo médio do quadro. 1% low = 1000 / percentil 99 do tempo do quadro.
Isso é o FPS desenhado. O mostrado (com geração de quadros) se anota à mão.
GPU ocupada: só sai se o log tiver a coluna MsGPUBusy (PresentMon 2). Perto de 100%
quer dizer que a placa é o limite; abaixo de ~85%, o limite é a CPU ou a memória.
--meta N marca quais variantes chegam a N FPS de média.
"""
import csv, json, os, re, statistics, sys

COLUNAS = ["frametime", "MsBetweenPresents", "FrameTime", "msBetweenPresents"]
OCUPADA = ["MsGPUBusy", "GPUBusy", "msGPUBusy"]

def numeros(linhas, j):
    out = []
    for r in linhas:
        try:
            v = float(r[j])
        except (ValueError, IndexError):
            continue
        if v > 0:
            out.append(v)
    return out

def de_csv(caminho):
    with open(caminho, newline="", encoding="utf-8", errors="replace") as f:
        linhas = list(csv.reader(f))
    for i, l in enumerate(linhas):
        cab = [c.strip() for c in l]
        for nome in COLUNAS:
            if nome in cab:
                ms = numeros(linhas[i + 1:], cab.index(nome))
                busy = next((numeros(linhas[i + 1:], cab.index(b)) for b in OCUPADA if b in cab), None)
                return ms, busy
    raise ValueError("não achei coluna de tempo de quadro")

def achar_lista(o, chaves=("MsBetweenPresents", "FrameTimes")):
    if isinstance(o, dict):
        for k, v in o.items():
            if k in chaves and isinstance(v, list) and v and isinstance(v[0], (int, float)):
                return v
        for v in o.values():
            r = achar_lista(v, chaves)
            if r:
                return r
    elif isinstance(o, list):
        for v in o:
            r = achar_lista(v, chaves)
            if r:
                return r
    return None

def de_json(caminho):
    with open(caminho, encoding="utf-8-sig") as f:
        dados = json.load(f)
    v = achar_lista(dados)
    if not v:
        raise ValueError("não achei MsBetweenPresents no JSON")
    b = achar_lista(dados, ("MsGPUBusy", "GpuBusy"))
    return [float(x) for x in v if x > 0], ([float(x) for x in b if x > 0] if b else None)

def medir(caminho):
    ms, busy = de_json(caminho) if caminho.lower().endswith(".json") else de_csv(caminho)
    if len(ms) < 100:
        raise ValueError(f"só {len(ms)} quadros; grave pelo menos uns 30 s")
    o = sorted(ms)
    p99 = o[min(len(o) - 1, int(len(o) * 0.99))]
    ocup = min(100.0, sum(busy) / sum(ms) * 100) if busy else None
    return 1000 / statistics.fmean(ms), 1000 / p99, ocup

def variante(caminho):
    return re.split(r"[-_]", os.path.basename(caminho), maxsplit=1)[0]

def pct(v, b):
    return f"{(v / b - 1) * 100:+.1f}%" if b else "—"

def main(args):
    base = meta = None
    while args[:1] in (["--base"], ["--meta"]):
        if len(args) < 2:
            print(__doc__); return 2
        if args[0] == "--base":
            base = args[1]
        else:
            try:
                meta = float(args[1])
            except ValueError:
                print("--meta precisa de um número"); return 2
        args = args[2:]
    if not args:
        print(__doc__); return 1
    grupos, erros = {}, []
    for a in args:
        try:
            r = medir(a)
            grupos.setdefault(variante(a), []).append(r)
        except (OSError, ValueError) as e:
            erros.append(f"{a}: {e}")
    if not grupos:
        print("\n".join(erros)); return 1
    base = base if base in grupos else next(iter(grupos))
    def mediana_ocup(v):
        o = [x[2] for x in v if x[2] is not None]
        return statistics.median(o) if o else None
    res = {k: (statistics.median([x[0] for x in v]), statistics.median([x[1] for x in v]), len(v), mediana_ocup(v)) for k, v in grupos.items()}
    bm, bl, _, _ = res[base]
    tem_ocup = any(r[3] is not None for r in res.values())
    cab = f"| Variante | Rodadas | FPS médio | vs {base} | 1% low | vs {base} |"
    sep = "|---|---|---|---|---|---|"
    if tem_ocup:
        cab, sep = cab + " GPU ocupada |", sep + "---|"
    if meta:
        cab, sep = cab + f" Meta {meta:g} |", sep + "---|"
    print(cab); print(sep)
    for k, (m, l, n, oc) in res.items():
        linha = f"| {k} | {n} | {m:.1f} | {pct(m, bm)} | {l:.1f} | {pct(l, bl)} |"
        if tem_ocup:
            linha += f" {oc:.0f}% |" if oc is not None else " — |"
        if meta:
            linha += (" sim |" if m >= meta else f" falta {meta - m:.1f} |")
        print(linha)
    pouco = [k for k, (_, _, n, _) in res.items() if n < 3]
    if pouco:
        print(f"\nPoucas rodadas (o roteiro pede 3): {', '.join(pouco)}")
    for e in erros:
        print(f"ignorei {e}", file=sys.stderr)
    return 0

if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
