#!/usr/bin/env python3
"""NulaOS: gera o papel de parede padrão (floresta de pinheiros na neblina).

Tudo desenhado aqui, sem foto de ninguém: camadas de pinheiros do fundo pra
frente, cada uma mais escura e nítida, com neblina subindo do vale entre elas.
Uso: python3 fundo-floresta.py saida.jpg [largura altura semente]
"""
import sys
import numpy as np
from PIL import Image, ImageDraw, ImageFilter

saida = sys.argv[1] if len(sys.argv) > 1 else "fundo.jpg"
W = int(sys.argv[2]) if len(sys.argv) > 2 else 2560
H = int(sys.argv[3]) if len(sys.argv) > 3 else 1440
rng = np.random.default_rng(int(sys.argv[4]) if len(sys.argv) > 4 else 7)
SS = 2  # desenha em 2x e reduz (borda suave)

NEBLINA = np.array([128, 132, 121], float)   # cinza-esverdeado da névoa
VERDE = np.array([22, 30, 22], float)        # pinheiro perto
MARROM = np.array([46, 38, 25], float)       # tom de folha seca

def suave(n, escala):
    """ruído 1D suave (soma de senos) com n pontos"""
    x = np.linspace(0, 1, n)
    y = np.zeros(n)
    for k in range(1, 6):
        y += rng.normal() / k * np.sin(2 * np.pi * (k * escala * x + rng.random()))
    return y / 2

def pinheiro(d, cx, base, alt, larg):
    """contorno de pinheiro: topo fino, galhos em camadas caídas até a base"""
    n = int(10 + alt / 18)
    esq, dir_ = [], []
    for j in range(n + 1):
        t = j / n
        y = base - alt + t * alt
        w = larg * (0.04 + 0.96 * t ** 0.85) / 2
        # cada camada de galho: ponta pra fora e um pouco pra baixo, volta pra dentro
        fora = 0.75 + 0.35 * rng.random()
        dentro = 0.45 + 0.2 * rng.random()
        k = fora if j % 2 else dentro
        cai = (alt / n) * (0.35 if j % 2 else 0)
        esq.append((cx - w * k, y + cai))
        dir_.append((cx + w * (k * (0.85 + 0.3 * rng.random())), y + cai * (0.6 + 0.8 * rng.random())))
    pts = [(cx + rng.normal() * 1.5, base - alt * 1.04)] + dir_ + esq[::-1]
    d.polygon(pts, fill=255)

# céu/neblina de fundo: claro no alto, um pouco mais escuro embaixo
yy = np.linspace(0, 1, H)[:, None]
img = np.empty((H, W, 3))
img[:] = NEBLINA * (1.05 - 0.25 * yy)[..., None]

L = 8
for k in range(L):
    d = k / (L - 1)                       # 0 = longe, 1 = perto
    topo = H * (0.18 + 0.70 * d ** 1.15)  # linha do morro dessa camada
    alt = H * (0.06 + 0.42 * d ** 1.7)    # altura das árvores
    larg = alt * (0.30 + 0.05 * rng.random())
    linha = topo + suave(W * SS, 1.5 + 2 * rng.random()) * H * 0.05 * (1 - 0.5 * d)

    m = Image.new("L", (W * SS, H * SS), 0)
    tom = Image.new("L", (W * SS, H * SS), 0)   # 0 verde .. 255 marrom
    dm, dt = ImageDraw.Draw(m), ImageDraw.Draw(tom)
    x = -larg * SS
    while x < (W + larg) * SS:
        xi = int(min(max(x, 0), W * SS - 1))
        base = linha[xi] * SS + alt * SS * (0.1 + 0.8 * rng.random())
        a = alt * SS * (0.55 + 0.6 * rng.random())
        lw = larg * SS * (0.8 + 0.4 * rng.random())
        pinheiro(dm, x, base, a, lw)
        mt = Image.new("L", m.size, 0)
        pinheiro(ImageDraw.Draw(mt), x, base, a, lw)
        dt.bitmap((0, 0), mt, fill=int(255 * rng.beta(1.2, 3)))
        x += lw * (0.22 + 0.3 * rng.random())
    # o morro em si, por baixo das árvores
    dm.polygon([(0, H * SS)] + [(i, linha[i] * SS + alt * SS * 0.95)
                                for i in range(0, W * SS, 8)] + [(W * SS, H * SS)], fill=255)
    m = m.resize((W, H), Image.LANCZOS)
    tom = tom.resize((W, H), Image.LANCZOS)
    r = 3.0 * (1 - d) ** 1.5
    if r > 0.3:
        m, tom = m.filter(ImageFilter.GaussianBlur(r)), tom.filter(ImageFilter.GaussianBlur(r))
    m = np.asarray(m, float) / 255
    tom = np.asarray(tom, float)[..., None] / 255

    cor = VERDE * (1 - tom) + MARROM * tom
    # quanto mais longe, mais a cor some na neblina
    perto = 0.18 + 0.82 * d ** 0.9
    cor = NEBLINA * (1 - perto) + cor * perto
    # névoa subindo do pé das árvores (menos na camada da frente)
    ini = topo - alt * 0.15
    nevoa = np.clip((np.arange(H)[:, None] - ini) / (alt * 1.4 + 40), 0, 1) ** 1.3
    nevoa = (nevoa * (0.75 - 0.55 * d))[..., None]
    cor = cor * (1 - nevoa) + NEBLINA * 0.85 * nevoa
    a = m[..., None]
    img = img * (1 - a) + cor * a

    # faixa de neblina solta na frente dessa camada
    if k < L - 1:
        bolha = Image.fromarray((rng.random((H // 16, W // 16)) * 255).astype(np.uint8))
        bolha = bolha.resize((W, H), Image.BICUBIC).filter(ImageFilter.GaussianBlur(90))
        b = (np.asarray(bolha, float) / 255 - 0.35).clip(0, 1) * 1.6
        faixa = np.exp(-((np.arange(H)[:, None] - (topo + alt * 0.5)) / (alt * 0.9 + 30)) ** 2)
        b = (b * faixa * 0.55 * (1 - d * 0.6))[..., None]
        img = img * (1 - b) + NEBLINA * b

# véu de neblina no alto (como foto tirada de cima, na névoa)
veu = np.clip(1 - yy / 0.38, 0, 1) ** 2 * 0.55
img = img * (1 - veu[..., None]) + NEBLINA * 1.08 * veu[..., None]

# vinheta leve e grão de filme
cx, cy = np.meshgrid(np.linspace(-1, 1, W), np.linspace(-1, 1, H))
img *= (1 - 0.28 * (cx ** 2 * 0.6 + cy ** 2 * 0.8))[..., None]
img += rng.normal(0, 2.2, (H, W, 1))
img = np.clip(img * 0.86, 0, 255).astype(np.uint8)  # um pouco mais apagado
Image.fromarray(img).save(saida, quality=90, optimize=True, progressive=True)
print(saida, W, H)
