# Gera módulos ELF64 mínimos (sintéticos) para testar o depmod/modprobe com dependências
# escolhidas à mão: ciclos, símbolos fracos, símbolos desconhecidos, aliases esquisitos.
import struct


def modulo(modinfo, exporta=(), importa=(), fracos=(), via_crc=True, versions=None, ksymtab_extra=b""):
    """modinfo: lista de strings "chave=valor"; exporta: nomes; importa/fracos: nomes indefinidos.
    via_crc=True exporta com __crc_<nome> (com crc); False usa __ksymtab_strings.
    versions: dict nome->crc para a seção __versions (ou None)."""
    shstr = b"\0"
    nomes = {}

    def sh(n):
        nonlocal shstr
        nomes[n] = len(shstr)
        shstr += n + b"\0"

    secs = [b".modinfo", b".symtab", b".strtab", b".shstrtab"]
    if not via_crc:
        secs.insert(1, b"__ksymtab_strings")
    if versions is not None:
        secs.insert(1, b"__versions")
    for s in secs:
        sh(s)
    modinfo_b = b"".join(x.encode() + b"\0" for x in modinfo)
    strtab = b"\0"
    syms = [b"\0" * 24]

    def addsym(nome, info, shndx, valor):
        nonlocal strtab
        off = len(strtab)
        strtab += nome + b"\0"
        syms.append(struct.pack("<IBBHQQ", off, info, 0, shndx, valor, 0))

    ksym = b""
    for i, e in enumerate(exporta):
        if via_crc:
            addsym(b"__crc_" + e.encode(), (1 << 4) | 0, 0xFFF1, (0x1000 + i * 7919) & 0xFFFFFFFF)
        else:
            ksym += e.encode() + b"\0"
    ksym += ksymtab_extra
    for e in importa:
        addsym(e.encode(), (1 << 4), 0, 0)
    for e in fracos:
        addsym(e.encode(), (2 << 4), 0, 0)
    vers = b""
    if versions is not None:
        for n, c in versions.items():
            nb = n.encode()[:55]
            vers += struct.pack("<Q", c) + nb + b"\0" * (56 - len(nb))
    conteudo = {b".modinfo": modinfo_b, b"__ksymtab_strings": ksym, b"__versions": vers, b".symtab": b"".join(syms),
                b".strtab": strtab, b".shstrtab": shstr}
    corpo = b""
    offs = {}
    base = 64
    for s in secs:
        while (base + len(corpo)) % 8:
            corpo += b"\0"
        offs[s] = base + len(corpo)
        corpo += conteudo[s]
    while (base + len(corpo)) % 8:
        corpo += b"\0"
    shoff = base + len(corpo)
    idx = {s: i + 1 for i, s in enumerate(secs)}
    shdrs = b"\0" * 64
    for s in secs:
        tipo = {b".symtab": 2, b".strtab": 3, b".shstrtab": 3}.get(s, 1)
        link = idx[b".strtab"] if s == b".symtab" else 0
        ent = 24 if s == b".symtab" else 0
        shdrs += struct.pack("<IIQQQQIIQQ", nomes[s], tipo, 0, 0, offs[s], len(conteudo[s]), link, 1 if s == b".symtab" else 0, 8, ent)
    ehdr = b"\x7fELF" + bytes([2, 1, 1, 0]) + b"\0" * 8
    ehdr += struct.pack("<HHIQQQIHHHHHH", 1, 62, 1, 0, 0, shoff, 0, 64, 0, 0, 64, len(secs) + 1, idx[b".shstrtab"])
    return ehdr + corpo + shdrs
