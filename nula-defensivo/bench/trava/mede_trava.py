#!/usr/bin/env python3
"""Tela de bloqueio: nula-trava x swaylock dentro de um sway sem tela.

Pra cada travador e cenário, N vezes:
  - trava: tempo até o comando `-f` voltar (a tela já está travada nesse ponto)
  - RAM do travador parado (RSS, PSS, parte que é framebuffer compartilhado, Locked)
  - destrava: digita a senha com wtype (espera fixa de 0,4 s + digitação) e mede
    até o processo sair: destrava_ms conta do fim do wtype (0 = já tinha saído),
    destrava_total_ms do começo do wtype (a parte fixa é igual pra todos)

Precisa: sway rodando como `teste` em wayland-1, /tmp/como-teste.sh, wtype.
Grava bench/resultado-trava.json."""
import subprocess, json, os, sys, time, signal, statistics as st

D = os.path.dirname(os.path.abspath(__file__))
REP = int(sys.argv[1]) if len(sys.argv) > 1 else 5
COMO = '/tmp/como-teste.sh'
TRAVAS = {
    'nula-trava': (['nula-trava', '-f'], 'nula-trava'),
    'nula-trava --sem-defesa': (['nula-trava', '-f', '--sem-defesa'], 'nula-trava'),
    'swaylock': (['swaylock', '-f', '-c', '050505'], 'swaylock'),
}
CENARIOS = {
    'sem carga': None,
    'CPU 8 threads em 4 nucleos': ['stress-ng', '--cpu', '8', '--quiet'],
    'aperto de memoria: CPU 8 + ~13,4 GB': ['stress-ng', '--cpu', '8', '--vm', '4', '--vm-bytes', '13400M', '--vm-keep', '--quiet'],
}


def pid_de(comm):
    o = subprocess.run(['pgrep', '-u', 'teste', '-n', '-x', comm], capture_output=True, text=True).stdout.split()
    for p in o:
        if estado(int(p)) not in ('Z', None):
            return int(p)
    return None


def estado(pid):
    try:
        s = open(f'/proc/{pid}/stat').read()
        return s[s.rindex(')') + 2]
    except OSError:
        return None


def memoria(pid):
    m = {}
    for l in open(f'/proc/{pid}/smaps_rollup'):
        p = l.split()
        if len(p) >= 3 and p[0].endswith(':'):
            m[p[0][:-1]] = int(p[1])
    return {'rss_kb': m.get('Rss'), 'pss_kb': m.get('Pss'), 'pss_shmem_kb': m.get('Pss_Shmem', 0),
            'locked_kb': m.get('Locked'), 'pss_sem_framebuffer_kb': m.get('Pss', 0) - m.get('Pss_Shmem', 0)}


def uma(cmd, comm):
    t0 = time.monotonic()
    # saída pra arquivo, não pipe: o processo que fica travando herda o fd
    with open('/tmp/trava-err.txt', 'w+') as err:
        r = subprocess.run([COMO] + cmd, stdout=subprocess.DEVNULL, stderr=err, timeout=60)
        err.seek(0); r.stderr = err.read()
    trava_ms = (time.monotonic() - t0) * 1000
    pid = pid_de(comm)
    if r.returncode != 0 or not pid:
        return {'erro': f'saida {r.returncode} pid {pid} {r.stderr[-200:]}'}
    time.sleep(1.0)
    mem = memoria(pid)
    t0 = time.monotonic()
    subprocess.run([COMO, 'wtype', '-s', '400', 'senha123', '-k', 'Return'], timeout=30)
    t1 = time.monotonic()
    if estado(pid) in ('Z', None):  # já saiu antes do wtype terminar
        return {'trava_ms': trava_ms, 'destrava_ms': 0.0, 'destrava_total_ms': (t1 - t0) * 1000, **mem}
    while estado(pid) not in ('Z', None):
        if time.monotonic() - t1 > 20:
            os.kill(pid, signal.SIGKILL)
            return {'erro': 'nao destravou', **mem}
        time.sleep(0.0005)
    t2 = time.monotonic()
    time.sleep(0.5)
    return {'trava_ms': trava_ms, 'destrava_ms': (t2 - t1) * 1000, 'destrava_total_ms': (t2 - t0) * 1000, **mem}


def med(v):
    v = [x for x in v if x is not None]
    return round(st.median(v), 1) if v else None


res = []
for cen, carga in CENARIOS.items():
    sp = None
    if carga:
        sp = subprocess.Popen(carga, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        time.sleep(20)
    for nome, (cmd, comm) in TRAVAS.items():
        rs = [uma(cmd, comm) for _ in range(REP)]
        ok = [r for r in rs if 'erro' not in r]
        out = {'travador': nome, 'cenario': cen, 'n': len(ok), 'erros': [r['erro'] for r in rs if 'erro' in r]}
        for k in ('trava_ms', 'destrava_ms', 'destrava_total_ms', 'rss_kb', 'pss_kb', 'pss_sem_framebuffer_kb', 'pss_shmem_kb', 'locked_kb'):
            out[k] = med([r.get(k) for r in ok])
        out['trava_ms_max'] = round(max((r['trava_ms'] for r in ok), default=0), 1)
        res.append(out)
        print(json.dumps(out, ensure_ascii=False), flush=True)
    if sp:
        sp.send_signal(signal.SIGINT); sp.wait(); time.sleep(5)
json.dump(res, open(os.path.join(D, '..', 'resultado-trava.json'), 'w'), indent=1, ensure_ascii=False)
