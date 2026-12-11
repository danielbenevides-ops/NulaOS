#!/usr/bin/env python3
"""Mede um programa de terminal num pty: tempo até a primeira tela (marca),
RAM (RSS/PSS) e latência de tecla (tempo entre mandar a tecla e o primeiro
byte de resposta). Saída: uma linha JSON."""
import os, pty, sys, time, json, select, signal, struct, fcntl, termios, statistics, argparse

ap = argparse.ArgumentParser()
ap.add_argument('--marca', default='PID')
ap.add_argument('--teclas', default='MP')
ap.add_argument('--n', type=int, default=30)
ap.add_argument('--fim', default='q')
ap.add_argument('--nome', default='')
ap.add_argument('cmd', nargs=argparse.REMAINDER)
a = ap.parse_args()

def ms(t): return round(t * 1000, 2)

t0 = time.perf_counter()
pid, fd = pty.fork()
if pid == 0:
    os.environ['TERM'] = 'xterm-256color'
    os.environ.setdefault('LANG', 'C.UTF-8')
    os.execvp(a.cmd[0], a.cmd)
fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack('HHHH', 40, 120, 0, 0))
buf = b''
t_primeira = None
while time.perf_counter() - t0 < 30:
    r, _, _ = select.select([fd], [], [], 0.05)
    if r:
        try: d = os.read(fd, 65536)
        except OSError: break
        buf += d
        if a.marca.encode() in buf:
            t_primeira = time.perf_counter() - t0
            break

def drenar(seg):
    fim = time.perf_counter() + seg
    while time.perf_counter() < fim:
        r, _, _ = select.select([fd], [], [], max(0, fim - time.perf_counter()))
        if r:
            try: os.read(fd, 65536)
            except OSError: return

drenar(1.5)
def mem(p):
    try:
        d = {}
        for l in open(f'/proc/{p}/smaps_rollup'):
            k = l.split(':')[0]
            if k in ('Rss', 'Pss', 'Locked'): d[k] = int(l.split()[1])
        return d
    except Exception: return {}
m = mem(pid)

lat = []
for i in range(a.n):
    k = a.teclas[i % len(a.teclas)].encode()
    drenar(0.05)
    t = time.perf_counter()
    os.write(fd, k)
    r, _, _ = select.select([fd], [], [], 10)
    if r:
        lat.append(time.perf_counter() - t)
        try: os.read(fd, 65536)
        except OSError: break
    else:
        lat.append(10.0)
    drenar(0.25)

os.write(fd, a.fim.encode())
try:
    for _ in range(50):
        p, st = os.waitpid(pid, os.WNOHANG)
        if p: break
        drenar(0.05)
    else:
        os.kill(pid, signal.SIGKILL); os.waitpid(pid, 0)
except ChildProcessError: pass
lat.sort()
out = {'nome': a.nome or a.cmd[0], 'primeira_tela_ms': ms(t_primeira) if t_primeira else None,
       'rss_kib': m.get('Rss'), 'pss_kib': m.get('Pss'), 'travado_kib': m.get('Locked'),
       'tecla_mediana_ms': ms(statistics.median(lat)) if lat else None,
       'tecla_p95_ms': ms(lat[int(len(lat) * 0.95) - 1]) if lat else None,
       'tecla_max_ms': ms(lat[-1]) if lat else None}
print(json.dumps(out))
