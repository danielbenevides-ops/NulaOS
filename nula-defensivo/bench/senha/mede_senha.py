#!/usr/bin/env python3
"""Agente de senha: nula-senha x pkttyagent (e RAM parada do polkit-gnome).
Roda agente_teste.py como o usuário de teste em cada cenário de carga.
Grava bench/resultado-senha.json."""
import subprocess, json, os, sys, time, signal, shutil

D = os.path.dirname(os.path.abspath(__file__))
N = sys.argv[1] if len(sys.argv) > 1 else '10'
SENHA = os.environ.get('SENHA_TESTE', 'senha123')
shutil.copy(os.path.join(D, 'agente_teste.py'), '/tmp/agente_teste.py')
CENARIOS = {
    'sem carga': None,
    'CPU 8 threads em 4 nucleos': ['stress-ng', '--cpu', '8', '--quiet'],
    'aperto de memoria: CPU 8 + ~13,4 GB': ['stress-ng', '--cpu', '8', '--vm', '4', '--vm-bytes', '13400M', '--vm-keep', '--quiet'],
}
res = []
for cen, carga in CENARIOS.items():
    sp = None
    if carga:
        sp = subprocess.Popen(carga, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        time.sleep(20)
    for ag in ('nula', 'nula-sem-defesa', 'tty'):
        o = subprocess.run(['/tmp/como-teste.sh', 'python3', '/tmp/agente_teste.py', ag, N, SENHA],
                           capture_output=True, text=True, timeout=600)
        try:
            r = json.loads(o.stdout.strip().splitlines()[-1])
        except Exception:
            r = {'agente': ag, 'erro': (o.stdout + o.stderr)[-300:]}
        r['agente'] = {'nula': 'nula-senha', 'nula-sem-defesa': 'nula-senha --sem-defesa', 'tty': 'pkttyagent (texto)'}[ag]
        r['cenario'] = cen
        res.append(r); print(json.dumps(r, ensure_ascii=False), flush=True)
    if sp:
        sp.send_signal(signal.SIGINT); sp.wait(); time.sleep(5)
json.dump(res, open(os.path.join(D, '..', 'resultado-senha.json'), 'w'), indent=1, ensure_ascii=False)
