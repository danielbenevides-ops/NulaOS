#!/usr/bin/env python3
"""Gera src/fonte.bin: glifos Latin-1 (32..255) da DejaVu Sans Mono em tons de
cinza (1 byte de alfa por pixel), célula fixa LxA. Rodar uma vez; o .bin vai
junto do código (include_bytes!)."""
from PIL import Image, ImageDraw, ImageFont
import sys
L, A, TAM = 9, 18, 15
f = ImageFont.truetype('/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf', TAM)
out = bytearray()
for c in range(32, 256):
    im = Image.new('L', (L, A), 0)
    d = ImageDraw.Draw(im)
    ch = chr(c) if c < 127 or c >= 160 else ' '
    d.text((0, 0), ch, font=f, fill=255)
    out += im.tobytes()
open(sys.argv[1] if len(sys.argv) > 1 else 'src/fonte.bin', 'wb').write(out)
print(len(out), 'bytes')
