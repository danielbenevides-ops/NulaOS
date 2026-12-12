# Edita ~5% dos arquivos de uma arvore de forma deterministica (seed 7): troca, apaga e insere linhas;
# apaga alguns arquivos e cria outros. Serve pra testar diff -r.
import os, random, sys
root = sys.argv[1]; rnd = random.Random(7)
files = sorted(os.path.join(d, f) for d, _, fs in os.walk(root) for f in fs if not os.path.islink(os.path.join(d, f)))
for p in files:
    r = rnd.random()
    if r < 0.005: os.remove(p); continue
    if r < 0.05:
        with open(p, 'rb') as f: lines = f.read().split(b'\n')
        for _ in range(rnd.randint(1, 6)):
            if not lines: break
            i = rnd.randrange(len(lines)); op = rnd.random()
            if op < 0.4: lines[i] = lines[i] + b' /* nula */'
            elif op < 0.7: del lines[i]
            else: lines.insert(i, b'#define NULA_%d 1' % rnd.randint(0, 99999))
        with open(p, 'wb') as f: f.write(b'\n'.join(lines))
for i in range(20):
    with open(os.path.join(root, 'nula_novo_%d.h' % i), 'w') as f: f.write('int nula%d;\n' % i)
