#!/usr/bin/env python3
# pmap contra o C em todos os processos da máquina (só leitura), roda o C duas vezes e ignora
# os processos que mudaram entre as leituras. Uso: python3 -I compara-reais.py PMAP_C NULA_PROCPS
import os, subprocess, sys
c, r = sys.argv[1], sys.argv[2]
os.makedirs('/tmp/procps-pmb', exist_ok=True)
lnk = '/tmp/procps-pmb/pmap'
def run(b, args, loc):
    if os.path.lexists(lnk): os.unlink(lnk)
    os.symlink(b, lnk)
    p = subprocess.run([lnk] + args, capture_output=True, env={'LC_ALL': loc, 'PATH': '/usr/bin:/bin'})
    return (p.stdout, p.stderr, p.returncode)
pids = sorted(int(x) for x in os.listdir('/proc') if x.isdigit())
tot = ok = inst = 0
for pid in pids:
    for o in [[], ['-x'], ['-d'], ['-q'], ['-p'], ['-k'], ['-x', '-p'], ['-d', '-k']]:
        for loc in ['C', 'C.UTF-8']:
            a = run(c, o + [str(pid)], loc); b = run(r, o + [str(pid)], loc); a2 = run(c, o + [str(pid)], loc)
            if a != a2: inst += 1; continue
            tot += 1
            if a == b: ok += 1
            else: print('DIFERE', pid, o, loc, a[0][:300], b[0][:300])
print('pmap reais: iguais=%d de %d (instáveis ignorados: %d)' % (ok, tot, inst))
