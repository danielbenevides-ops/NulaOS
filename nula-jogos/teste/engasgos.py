#!/usr/bin/env python3
"""Conta engasgos (quadros lentos) em logs do MangoHud ou PresentMon/CapFrameX.

uso: python3 engasgos.py [--limite 50] arquivo.csv [mais.csv ...]
Engasgo = quadro que levou mais que o limite (padrão 50 ms, uns 3 quadros a 60 FPS).
Serve pra comparar a primeira rodada de um jogo (shaders compilando) com e sem nula-radv.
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

def main(args):
    limite = 50.0
    if args[:1] == ["--limite"]:
        limite = float(args[1]); args = args[2:]
    if not args:
        print(__doc__); return 1
    print(f"{'arquivo':40} {'engasgos':>9} {'ms perdidos':>12} {'pior (ms)':>10} {'quadros':>8}")
    for a in args:
        ms = tempos(a)
        lentos = [v for v in ms if v > limite]
        print(f"{a[-40:]:40} {len(lentos):9d} {sum(lentos):12.0f} {max(ms):10.1f} {len(ms):8d}")
    return 0

if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
