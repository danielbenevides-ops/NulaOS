#!/usr/bin/env python3
"""FPS médio e 1% low a partir de logs do MangoHud (Linux) ou PresentMon/CapFrameX (Windows).

uso: python3 resumo_fps.py arquivo.csv [mais.csv ...]
1% low aqui = 1000 / (percentil 99 do tempo de quadro em ms). Mesmo cálculo nos dois sistemas.
"""
import csv, sys

COLUNAS = ["frametime", "MsBetweenPresents", "FrameTime", "msBetweenPresents"]

def tempos(caminho):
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
    raise SystemExit(f"{caminho}: não achei coluna de tempo de quadro ({', '.join(COLUNAS)})")

def resumo(ms):
    ms_ord = sorted(ms)
    p99 = ms_ord[min(len(ms_ord) - 1, int(len(ms_ord) * 0.99))]
    p999 = ms_ord[min(len(ms_ord) - 1, int(len(ms_ord) * 0.999))]
    media = len(ms) / (sum(ms) / 1000)
    return media, 1000 / p99, 1000 / p999, len(ms)

if __name__ == "__main__":
    if len(sys.argv) < 2:
        print(__doc__)
        sys.exit(2)
    print(f"{'arquivo':40} {'FPS médio':>10} {'1% low':>8} {'0.1% low':>9} {'quadros':>8}")
    for a in sys.argv[1:]:
        m, l1, l01, n = resumo(tempos(a))
        print(f"{a[-40:]:40} {m:10.1f} {l1:8.1f} {l01:9.1f} {n:8d}")
