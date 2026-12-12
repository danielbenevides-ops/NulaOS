# confere se cada "Nome+/-" que só o Rust imprimiu existe como "Nome%c" no fonte C 3.14
import re, sys, glob
src = ''.join(open(f).read() for f in glob.glob('/home/user/w/ref3/pciutils-3.14.0/ls-*.c'))
bad = set()
for line in sys.stdin:
    if not line.startswith('>'): continue
    for t in re.findall(r'([A-Za-z0-9_.\-/]+)[+-](?=\s|,|$)', line[1:]):
        if t + '%c' not in src: bad.add(t)
print('tokens sem origem no 3.14:', sorted(bad) if bad else 'nenhum')
