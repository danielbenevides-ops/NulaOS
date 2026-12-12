#!/usr/bin/env python3
"""Converte o PPM (P6) do screendump do QEMU em PNG, sem bibliotecas extras."""
import struct
import sys
import zlib


def ler_ppm(caminho):
    with open(caminho, "rb") as f:
        dados = f.read()
    partes = []
    i = 0
    while len(partes) < 4:
        while dados[i:i + 1].isspace():
            i += 1
        if dados[i:i + 1] == b"#":
            while dados[i:i + 1] not in (b"\n", b""):
                i += 1
            continue
        j = i
        while not dados[j:j + 1].isspace():
            j += 1
        partes.append(dados[i:j])
        i = j
    i += 1
    if partes[0] != b"P6":
        raise SystemExit("não é PPM P6")
    largura, altura = int(partes[1]), int(partes[2])
    return largura, altura, dados[i:i + largura * altura * 3]


def bloco(tipo, corpo):
    return struct.pack(">I", len(corpo)) + tipo + corpo + struct.pack(">I", zlib.crc32(tipo + corpo) & 0xFFFFFFFF)


def main():
    largura, altura, px = ler_ppm(sys.argv[1])
    linhas = b"".join(b"\x00" + px[y * largura * 3:(y + 1) * largura * 3] for y in range(altura))
    png = b"\x89PNG\r\n\x1a\n"
    png += bloco(b"IHDR", struct.pack(">IIBBBBB", largura, altura, 8, 2, 0, 0, 0))
    png += bloco(b"IDAT", zlib.compress(linhas, 9))
    png += bloco(b"IEND", b"")
    with open(sys.argv[2], "wb") as f:
        f.write(png)


if __name__ == "__main__":
    main()
