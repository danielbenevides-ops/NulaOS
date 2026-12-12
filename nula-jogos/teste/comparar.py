#!/usr/bin/env python3
"""Junta as medições do roteiro numa tabela, com % contra a base.

uso: python3 comparar.py [--base W0] arquivos...
Lê CSV do MangoHud ou do PresentMon e JSON do CapFrameX.
A variante sai do começo do nome do arquivo, até o primeiro "-" ou "_":
  W0-1.csv, W0-2.csv, W0-3.csv -> W0 (3 rodadas, vale a mediana)
FPS médio = 1000 / tempo médio do quadro. 1% low = 1000 / percentil 99 do tempo do quadro.
Isso é o FPS desenhado. O mostrado (com geração de quadros) se anota à mão.
"""
import csv, json, os, re, statistics, sys

COLUNAS = ["frametime", "MsBetweenPresents", "FrameTime", "msBetweenPresents"]

def de_csv(caminho):
    with open(caminho, newline="", encoding="utf-8", errors="replace") as f:
        linhas = list(csv.reader(f))
    for i, l in enumerate(linhas):
        cab = [c.strip() for c in l]
        for nome in COLUNAS:
            if nome in cab:
                j = cab.index(nome)
                out = []
                for r in linhas[i + 1:]:
                    try:
                        v = float(r[j])
                    except (ValueError, IndexError):
                        continue
                    if v > 0:
                        out.append(v)
                return out
    raise ValueError("não achei coluna de tempo de quadro")

def achar_lista(o):
    if isinstance(o, dict):
        for k, v in o.items():
            if k in ("MsBetweenPresents", "FrameTimes") and isinstance(v, list) and v and isinstance(v[0], (int, float)):
                return v
        for v in o.values():
            r = achar_lista(v)
            if r:
                return r
    elif isinstance(o, list):
        for v in o:
            r = achar_lista(v)
            if r:
                return r
    return None

def de_json(caminho):
    with open(caminho, encoding="utf-8-sig") as f:
        v = achar_lista(json.load(f))
    if not v:
        raise ValueError("não achei MsBetweenPresents no JSON")
    return [float(x) for x in v if x > 0]

def medir(caminho):
    ms = de_json(caminho) if caminho.lower().endswith(".json") else de_csv(caminho)
    if len(ms) < 100:
        raise ValueError(f"só {len(ms)} quadros; grave pelo menos uns 30 s")
    o = sorted(ms)
    p99 = o[min(len(o) - 1, int(len(o) * 0.99))]
    return 1000 / statistics.fmean(ms), 1000 / p99

def variante(caminho):
    return re.split(r"[-_]", os.path.basename(caminho), maxsplit=1)[0]

def pct(v, b):
    return f"{(v / b - 1) * 100:+.1f}%" if b else "—"

def main(args):
    base = None
    if args[:1] == ["--base"]:
        base, args = args[1], args[2:]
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
    res = {k: (statistics.median([x[0] for x in v]), statistics.median([x[1] for x in v]), len(v)) for k, v in grupos.items()}
    bm, bl, _ = res[base]
    print(f"| Variante | Rodadas | FPS médio | vs {base} | 1% low | vs {base} |")
    print("|---|---|---|---|---|---|")
    for k, (m, l, n) in res.items():
        print(f"| {k} | {n} | {m:.1f} | {pct(m, bm)} | {l:.1f} | {pct(l, bl)} |")
    pouco = [k for k, (_, _, n) in res.items() if n < 3]
    if pouco:
        print(f"\nPoucas rodadas (o roteiro pede 3): {', '.join(pouco)}")
    for e in erros:
        print(f"ignorei {e}", file=sys.stderr)
    return 0

if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
