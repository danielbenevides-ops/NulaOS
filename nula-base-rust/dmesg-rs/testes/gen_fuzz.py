# Gera arquivos aleatórios no formato do buffer do kernel (pra dmesg -F) em DIR.
# Uso: python3 -I gen_fuzz.py DIR [quantos] [semente]
import os, random, sys
d = sys.argv[1]; n = int(sys.argv[2]) if len(sys.argv) > 2 else 300; random.seed(int(sys.argv[3]) if len(sys.argv) > 3 else 7)
pedacos = [b'<', b'>', b'[', b']', b' ', b'\n', b'.', b'0', b'1', b'6', b'12', b'999999999999', b'-', b'\x01', b'\x7f',
           b'\xc3\xa7', b'\xe2\x82', b'\xff', b'\t', b'segfault at ', b'abc: ', b'<6>', b'[    1.5]', b'<102>', b'<-1>',
           b'<999999999999999999999>', b'\\x41']
os.makedirs(d, exist_ok=True)
for i in range(n):
    with open(os.path.join(d, 'f%d' % i), 'wb') as f:
        f.write(b''.join(random.choice(pedacos) for _ in range(random.randint(1, 40))))
