#!/usr/bin/env python3
"""Atalhos globais: nula-atalhos x sxhkd.

Mede do instante em que a tecla é injetada até o comando do atalho rodar
(o comando é `marca`, que grava o relógio monotônico). nula-atalhos lê eventos
evdev de um FIFO (a VM não tem /dev/input); sxhkd recebe as teclas do Xvfb via
XTest. Também mede a RAM do daemon parado. Grava bench/resultado-atalhos.json."""
import subprocess, json, os, sys, time, signal, struct, statistics as st

D = os.path.dirname(os.path.abspath(__file__))
N = int(sys.argv[1]) if len(sys.argv) > 1 else 50
B = sys.argv[2] if len(sys.argv) > 2 else '/usr/local/bin'
MARCA = os.path.join(D, 'marca')
TMP = '/tmp/bench-atalhos'
os.makedirs(TMP, exist_ok=True)
CENARIOS = {
    'sem carga': None,
    'CPU 8 threads em 4 nucleos': ['stress-ng', '--cpu', '8', '--quiet'],
    'aperto de memoria: CPU 8 + ~13,4 GB': ['stress-ng', '--cpu', '8', '--vm', '4', '--vm-bytes', '13400M', '--vm-keep', '--quiet'],
}


def mem(pid):
    m = {}
    for l in open(f'/proc/{pid}/smaps_rollup'):
        p = l.split()
        if len(p) >= 3 and p[0].endswith(':'):
            m[p[0][:-1]] = int(p[1])
    return m.get('Rss'), m.get('Pss')


def ev(t, c, v):
    return struct.pack('qqHHi', 0, 0, t, c, v)


def latencias(inj, marca):
    a = [int(x) for x in open(inj).read().split()]
    b = [int(x) for x in open(marca).read().split()] if os.path.exists(marca) else []
    return a, b, [(y - x) / 1e6 for x, y in zip(a, b)]


def roda_nula(extra):
    fifo, cfg, inj, mk = (f'{TMP}/{n}' for n in ('fifo', 'nula.cfg', 'inj-nula', 'marca-nula'))
    for f in (fifo, inj, mk):
        if os.path.exists(f): os.unlink(f)
    os.mkfifo(fifo)
    open(cfg, 'w').write(f'super + Return\n    {MARCA} {mk}\n')
    p = subprocess.Popen([B + '/nula-atalhos', '-c', cfg, '--dispositivo', fifo] + extra,
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(1.5)
    rss, pss = mem(p.pid)
    w = os.open(fifo, os.O_WRONLY)
    with open(inj, 'w') as fi:
        for _ in range(N):
            os.write(w, ev(1, 125, 1) + ev(0, 0, 0))
            t = time.monotonic_ns()
            os.write(w, ev(1, 28, 1) + ev(0, 0, 0))
            fi.write(f'{t}\n'); fi.flush()
            os.write(w, ev(1, 28, 0) + ev(1, 125, 0) + ev(0, 0, 0))
            time.sleep(0.1)
    time.sleep(1)
    os.close(w)
    p.terminate(); p.wait()
    return rss, pss, latencias(inj, mk)


def roda_sxhkd():
    cfg, inj, mk = (f'{TMP}/{n}' for n in ('sxhkd.cfg', 'inj-sx', 'marca-sx'))
    for f in (inj, mk):
        if os.path.exists(f): os.unlink(f)
    open(cfg, 'w').write(f'super + Return\n\t{MARCA} {mk}\n')
    env = dict(os.environ, DISPLAY=':5', SHELL='/bin/sh')
    x = subprocess.Popen(['Xvfb', ':5', '-nolisten', 'tcp'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(1.5)
    p = subprocess.Popen(['sxhkd', '-c', cfg], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(1.5)
    rss, pss = mem(p.pid)
    subprocess.run([os.path.join(D, 'injeta_x'), str(N), '100', inj], env=env)
    time.sleep(1)
    p.terminate(); p.wait(); x.terminate(); x.wait()
    return rss, pss, latencias(inj, mk)


def resumo(nome, cen, r):
    rss, pss, (a, b, lat) = r
    lat.sort()
    o = {'daemon': nome, 'cenario': cen, 'injetadas': len(a), 'disparos': len(b), 'rss_kb': rss, 'pss_kb': pss}
    if lat:
        o.update(lat_med_ms=round(st.median(lat), 3), lat_p95_ms=round(lat[int(len(lat) * .95) - 1], 3),
                 lat_max_ms=round(lat[-1], 3))
    print(json.dumps(o, ensure_ascii=False), flush=True)
    return o


res = []
for cen, carga in CENARIOS.items():
    sp = None
    if carga:
        sp = subprocess.Popen(carga, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        time.sleep(20)
    res.append(resumo('nula-atalhos', cen, roda_nula([])))
    res.append(resumo('nula-atalhos --sem-defesa', cen, roda_nula(['--sem-defesa'])))
    res.append(resumo('sxhkd (X11, via sh -c)', cen, roda_sxhkd()))
    if sp:
        sp.send_signal(signal.SIGINT); sp.wait(); time.sleep(5)
json.dump(res, open(os.path.join(D, '..', 'resultado-atalhos.json'), 'w'), indent=1, ensure_ascii=False)
