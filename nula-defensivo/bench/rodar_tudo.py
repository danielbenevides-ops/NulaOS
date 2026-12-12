#!/usr/bin/env python3
"""Bateria completa: monitores (nula-top x top x htop) e consoles (nula-sos x
bash) em 4 cenários. Grava resultado-interativos.json."""
import subprocess, json, os, sys, time, signal
D = os.path.dirname(os.path.abspath(__file__))
B = sys.argv[1]  # pasta dos binários nula-*
REP = int(sys.argv[2]) if len(sys.argv) > 2 else 2
TUIS = {'nula-top': [B + '/nula-top'], 'nula-top --sem-defesa': [B + '/nula-top', '--sem-defesa'],
        'top': ['top'], 'htop': ['htop']}
CONSOLES = {'nula-sos (ps)': ('ps', [B + '/nula-sos']),
            'nula-sos --sem-defesa (ps)': ('ps', [B + '/nula-sos', '--sem-defesa']),
            'bash (ps | head)': ('ps -eo pid,stat,rss,comm --sort=-rss | head -16', ['bash', '--norc', '--noprofile', '-i'])}
CENARIOS = {
    'sem carga': None,
    'cache frio': 'drop',
    'CPU 8 threads em 4 nucleos': ['stress-ng', '--cpu', '8', '--quiet'],
    'CPU 8 + memoria ~12,5 GB (limite 13,4 GiB)': ['stress-ng', '--cpu', '8', '--vm', '4', '--vm-bytes', '12500M', '--vm-keep', '--quiet'],
}
SO = os.environ.get('SO')  # 'tuis' ou 'consoles' pra rodar só um grupo
CEN = os.environ.get('CEN')  # lista de cenários separada por |
SAIDA = os.environ.get('SAIDA', 'resultado-interativos.json')
CENARIOS['aperto de memoria: CPU 8 + ~13,4 GB (perto do limite, despeja cache)'] = ['stress-ng', '--cpu', '8', '--vm', '4', '--vm-bytes', '13400M', '--vm-keep', '--quiet']
if CEN: CENARIOS = {k: v for k, v in CENARIOS.items() if any(k.startswith(c) for c in CEN.split('|'))}
if SO == 'tuis': CONSOLES = {}
if SO == 'consoles': TUIS = {}
res = []
for cen, carga in CENARIOS.items():
    st = None
    if isinstance(carga, list):
        st = subprocess.Popen(carga, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        time.sleep(20)
    for rep in range(REP):
        for nome, cmd in TUIS.items():
            if carga == 'drop': open('/proc/sys/vm/drop_caches', 'w').write('3')
            o = subprocess.run(['python3', D + '/mede_tui.py', '--n', '30', '--nome', nome] + cmd, capture_output=True, text=True)
            r = json.loads(o.stdout); r['cenario'] = cen; res.append(r); print(json.dumps(r), flush=True)
        for nome, (c, cmd) in CONSOLES.items():
            if carga == 'drop': open('/proc/sys/vm/drop_caches', 'w').write('3')
            o = subprocess.run(['python3', D + '/mede_cmd.py', '--n', '20', '--comando', c, '--nome', nome] + cmd, capture_output=True, text=True)
            r = json.loads(o.stdout); r['cenario'] = cen; res.append(r); print(json.dumps(r), flush=True)
    if st:
        st.send_signal(signal.SIGINT); st.wait(); time.sleep(3)
json.dump(res, open(D + '/' + SAIDA, 'w'), indent=1, ensure_ascii=False)
