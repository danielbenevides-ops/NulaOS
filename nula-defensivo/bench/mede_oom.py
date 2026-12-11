#!/usr/bin/env python3
"""Compara matadores de OOM: RAM do matador e tempo de reação (do primeiro
instante com RAM livre abaixo de 10% até o processo comilão morrer), com e
sem carga pesada de CPU."""
import subprocess, time, os, json, sys, signal, statistics
D = os.path.dirname(os.path.abspath(__file__))
NULA = sys.argv[1]
LIM = '20'  # a sandbox tem limite de cgroup em ~91% da RAM; 20% cai antes dele
MATADORES = {
    'nula-oom': [NULA, '-m', LIM, '-s', LIM],
    'nula-oom --sem-defesa': [NULA, '-m', LIM, '-s', LIM, '--sem-defesa'],
    'earlyoom': ['earlyoom', '-m', LIM, '-s', LIM],
    'earlyoom -p': ['earlyoom', '-m', LIM, '-s', LIM, '-p'],
}
SO = os.environ.get('SO')
if SO: MATADORES = {k: v for k, v in MATADORES.items() if k == SO}
SAIDA = os.environ.get('SAIDA', 'resultado-oom.json')
REP = int(sys.argv[2]) if len(sys.argv) > 2 else 3
def mem(p):
    d = {}
    for l in open(f'/proc/{p}/smaps_rollup'):
        k = l.split(':')[0]
        if k in ('Rss', 'Pss'): d[k] = int(l.split()[1])
    return d
res = []
tot = int(open('/proc/meminfo').readline().split()[1])
for carga in ('sem carga', 'cpu 8x'):
    for taxa in (0, 2000):
        for nome, cmd in MATADORES.items():
            for r in range(REP):
                k = subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=open('/tmp/matador.log', 'a'))
                time.sleep(0.7)
                m = mem(k.pid)
                st = None
                if carga != 'sem carga':
                    st = subprocess.Popen(['stress-ng', '--cpu', '8', '--quiet'], stdout=subprocess.DEVNULL)
                    time.sleep(1)
                log = '/tmp/hog.log'
                kern0 = subprocess.run(['dmesg'], capture_output=True, text=True).stdout.count('Killed process')
                h = subprocess.Popen([D + '/hog', str(taxa), log])
                h.wait(timeout=120)
                t_morte = time.monotonic_ns()
                linhas = open(log).read().split('\n')
                kern = subprocess.run(['dmesg'], capture_output=True, text=True).stdout.count('Killed process') > kern0
                escapou = 'ESCAPOU' in linhas or kern
                t_cruza = next((int(l.split()[0]) for l in linhas if l and l[0].isdigit() and int(l.split()[1]) * 100 < tot * int(LIM)), None)
                vivos = [int(l.split()[0]) for l in linhas if l and l[0].isdigit()]
                # Se morreu antes de registrar um bloco abaixo do limite, usa o
                # último registro (limite superior da reação).
                base = t_cruza or (vivos[-1] if vivos else None)
                reacao = round((t_morte - base) / 1e6, 1) if base and not escapou else None
                if st: st.send_signal(signal.SIGINT); st.wait()
                k.terminate(); k.wait()
                time.sleep(1.5)
                res.append({'matador': nome, 'carga': carga, 'taxa_mib_s': taxa or 'max', 'rss_kib': m.get('Rss'),
                            'pss_kib': m.get('Pss'), 'reacao_ms': reacao, 'cruzou_registrado': bool(t_cruza), 'escapou': escapou, 'oom_do_kernel': kern, 'sinal': h.returncode})
                print(json.dumps(res[-1]), flush=True)
json.dump(res, open(D + '/' + SAIDA, 'w'), indent=1)
