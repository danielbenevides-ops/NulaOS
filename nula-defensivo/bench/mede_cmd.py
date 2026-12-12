#!/usr/bin/env python3
"""Mede um console num pty: tempo até o primeiro prompt, RAM e tempo de
resposta de um comando (mandar a linha até o prompt voltar)."""
import os, pty, sys, time, json, select, signal, statistics, argparse
ap = argparse.ArgumentParser()
ap.add_argument('--prompt', default='sos> ')
ap.add_argument('--comando', required=True)
ap.add_argument('--n', type=int, default=20)
ap.add_argument('--nome', default='')
ap.add_argument('cmd', nargs=argparse.REMAINDER)
a = ap.parse_args()
P = a.prompt.encode()
t0 = time.perf_counter()
pid, fd = pty.fork()
if pid == 0:
    os.environ['PS1'] = a.prompt
    os.environ['TERM'] = 'dumb'
    os.execvp(a.cmd[0], a.cmd)
def ate_prompt(limite=30, depois_de=b'', ini=None):
    # depois_de: só vale o prompt que vier depois do eco do comando (evita
    # contar um prompt atrasado da rodada anterior). ini: instante de antes do
    # write (se o console tiver prioridade maior, ele responde antes do
    # medidor voltar a rodar, e esse tempo tem que contar).
    buf = b''; ini = ini or time.perf_counter()
    while time.perf_counter() - ini < limite:
        r, _, _ = select.select([fd], [], [], 0.05)
        if r:
            try: buf += os.read(fd, 65536)
            except OSError: return None
            i = buf.find(depois_de) if depois_de else 0
            if i >= 0 and buf[i + len(depois_de):].rstrip(b' ').endswith(P.rstrip(b' ')):
                return time.perf_counter() - ini
    return None
tp = ate_prompt()
t_prompt = time.perf_counter() - t0 if tp is not None else None
time.sleep(1.0); ate_prompt(0.2)
m = {}
for l in open(f'/proc/{pid}/smaps_rollup'):
    k = l.split(':')[0]
    if k in ('Rss', 'Pss', 'Locked'): m[k] = int(l.split()[1])
lat = []
for i in range(a.n):
    t0c = time.perf_counter()
    os.write(fd, a.comando.encode() + b'\n')
    t = ate_prompt(20, a.comando.encode()[-12:] + b'\r\n', t0c)
    lat.append(t if t is not None else 20.0)
    time.sleep(0.1)
os.write(fd, b'exit\n')
time.sleep(0.2)
try: os.kill(pid, signal.SIGKILL); os.waitpid(pid, 0)
except Exception: pass
lat.sort()
ms = lambda x: round(x * 1000, 2)
print(json.dumps({'nome': a.nome or a.cmd[0], 'primeiro_prompt_ms': ms(t_prompt) if t_prompt else None,
    'rss_kib': m.get('Rss'), 'pss_kib': m.get('Pss'), 'travado_kib': m.get('Locked'),
    'comando_mediana_ms': ms(statistics.median(lat)), 'comando_p95_ms': ms(lat[int(len(lat)*.95)-1]),
    'comando_max_ms': ms(lat[-1])}))
