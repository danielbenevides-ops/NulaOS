#!/usr/bin/env python3
"""Tira os tempos dos logs do rodar.py.  resumo.py <pasta de logs>"""
import glob, re, statistics as st, sys

def linhas(f):
    for l in open(f):
        m = re.match(r'\s*([\d.]+) (.*)', l)
        if m:
            yield float(m.group(1)), m.group(2)

def kts(txt):
    m = re.match(r'\[\s*([\d.]+)\]', txt)
    return float(m.group(1)) if m else None

def ciclos(f):
    """Pra cada reinício: (desligar, pulo até o kernel novo começar, kernel+init até o teste rodar, total)."""
    L = list(linhas(f)); res = []
    for i, (t, x) in enumerate(L):
        if 'TESTE reiniciando' not in x:
            continue
        fim_velho = ini = pronto = None
        for t2, x2 in L[i + 1:]:
            if fim_velho is None and ('Starting new kernel' in x2 or 'reboot: Restarting system' in x2):
                fim_velho = t2
            if 'PID 1 entrou' in x2 and kts(x2) is not None and kts(x2) < 60:
                ini = t2 - kts(x2)
            if 'TESTE boot' in x2:
                pronto = t2; break
        if None not in (fim_velho, ini, pronto):
            res.append((fim_velho - t, ini - fim_velho, pronto - ini, pronto - t))
    return res

def med(v):
    return f'{st.median(v):.2f} s ({min(v):.2f}–{max(v):.2f})'

d = sys.argv[1]
for nome in ('kexec', 'kexec-cedo', 'placa'):
    c = ciclos(f'{d}/{nome}.log')
    if not c:
        continue
    print(f'## reinício {nome} ({len(c)} ciclos, mediana (mín–máx))')
    for j, rot in enumerate(['desligar (até o último suspiro do kernel velho)', 'pulo até o kernel novo começar',
                             'kernel novo + Nulit até o sistema de pé', 'TOTAL do reboot ao sistema de pé']):
        print(f'- {rot}: {med([x[j] for x in c])}')
for tipo in ('uki', 'grub0', 'grub5'):
    fw, tot = [], []
    for f in sorted(glob.glob(f'{d}/frio-{tipo}-*.log')):
        ini = pronto = None
        for t, x in linhas(f):
            if 'PID 1 entrou' in x and ini is None:
                ini = t - kts(x)
            if 'TESTE boot 1' in x:
                pronto = t
        if ini and pronto:
            fw.append(ini); tot.append(pronto)
    if fw:
        print(f'## ligar a frio com {tipo} ({len(fw)}x): firmware+carregador até o kernel começar {med(fw)}; até o sistema de pé {med(tot)}')
try:
    L = list(linhas(f'{d}/suspender.log'))
    ida, volta, i = [], [], 0
    while i < len(L):
        t, x = L[i]
        if x.startswith('HOST botao'):
            for t2, x2 in L[i:]:
                if x2.startswith('HOST suspenso'):
                    ida.append(t2 - t); break
        if x.startswith('HOST acordar'):
            for t2, x2 in L[i:]:
                if 'TESTE acordou' in x2:
                    volta.append(t2 - t); break
        i += 1
    if volta:
        print(f'## suspender ({len(volta)}x): botão até suspenso {med(ida)} (o host confere o estado a cada ~5 ms); acordar até o sistema responder {med(volta)}')
except FileNotFoundError:
    pass
