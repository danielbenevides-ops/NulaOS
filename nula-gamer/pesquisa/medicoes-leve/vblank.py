#!/usr/bin/env python3
"""Calcula o tempo de blanking vertical de um modo de vídeo e diz se a RX 580 consegue baixar o clock
da memória com ele. Regra tirada do driver (smu7_hwmgr.c, smu7_vblank_too_short): Polaris "kicker"
(RX 470/570/580 de 2017 em diante, Polaris 20) com GDDR5 precisa de pelo menos 450 µs.
Também gera um modo CVT-RB (reduced blanking v1), que por definição tem blanking >= 460 µs.
uso: vblank.py <hdisp> <vdisp> <hz> [pclk_MHz htotal vtotal]"""
import sys, math
LIMITE_US = 450
def vblank_us(pclk_mhz, htotal, vtotal, vdisp):
    return (vtotal - vdisp) * htotal / pclk_mhz
def cvt_rb(h, v, hz):
    hper = (1e6 / hz - 460) / v                      # período de linha estimado (µs)
    vbi = max(math.floor(460 / hper) + 1, 3 + 5 + 6)  # linhas de blanking (mín. 460 µs)
    vt, ht = v + vbi, h + 160
    pclk = 0.25 * math.floor(hz * vt * ht / 1e6 / 0.25)
    # modeline: clock hdisp hss hse htot vdisp vss vse vtot
    ml = f'modeline {pclk:.2f} {h} {h+48} {h+80} {ht} {v} {v+3} {v+8} {vt} "+hsync" "-vsync"'
    return pclk, ht, vt, ml
if __name__ == "__main__":
    h, v, hz = int(sys.argv[1]), int(sys.argv[2]), float(sys.argv[3])
    if len(sys.argv) > 4:
        pclk, ht, vt = float(sys.argv[4]), int(sys.argv[5]), int(sys.argv[6])
        us = vblank_us(pclk, ht, vt, v)
        print(f"modo atual: {us:.0f} µs de blanking -> {'MCLK PRESO no máximo' if us < LIMITE_US else 'ok, MCLK pode baixar'}")
    pclk, ht, vt, ml = cvt_rb(h, v, hz)
    us = vblank_us(pclk, ht, vt, v)
    print(f"CVT-RB {h}x{v}@{hz:g}: pclk {pclk:.2f} MHz, blanking {us:.0f} µs ({'ok' if us >= LIMITE_US else 'curto'})")
    print("niri:", ml)
