#!/usr/bin/env python3
"""Roda como o usuário de teste, dentro do sway sem tela. Sobe um agente de
senha do polkit registrado pra este processo e pede `pkexec /bin/true` N vezes.

  janela_ms   = do pkexec começar até o pedido de senha aparecer
                (nula-senha: quadro da janela mostrado; pkttyagent: "Password:" no terminal)
  confirma_ms = do fim da digitação da senha até o pkexec sair com sucesso
Uso: agente_teste.py nula|nula-sem-defesa|tty N SENHA"""
import os, sys, time, json, subprocess, pty, select, statistics as st

AG, N, SENHA = sys.argv[1], int(sys.argv[2]), sys.argv[3]
eu = os.getpid()


def mem(pid):
    m = {}
    for l in open(f'/proc/{pid}/smaps_rollup'):
        p = l.split()
        if len(p) >= 3 and p[0].endswith(':'):
            m[p[0][:-1]] = int(p[1])
    return m.get('Rss'), m.get('Pss')


def ler_ate(fd, alvo, limite=15):
    buf, fim = b'', time.monotonic() + limite
    while alvo not in buf:
        r, _, _ = select.select([fd], [], [], max(0, fim - time.monotonic()))
        if not r:
            return None, buf
        try:
            d = os.read(fd, 4096)
        except OSError:
            return None, buf
        if not d:
            return None, buf
        buf += d
    return time.monotonic_ns(), buf


res = {'agente': AG, 'janela_ms': [], 'confirma_ms': [], 'falhas': 0}
if AG.startswith('nula'):
    cmd = ['nula-senha', '--processo', str(eu)] + (['--sem-defesa'] if AG == 'nula-sem-defesa' else [])
    ag = subprocess.Popen(cmd, env=dict(os.environ, NULA_SENHA_MEDIR='1'), stderr=subprocess.PIPE)
    time.sleep(1.5)
    res['rss_kb'], res['pss_kb'] = mem(ag.pid)
    for _ in range(N):
        t0 = time.monotonic_ns()
        pk = subprocess.Popen(['pkexec', '/bin/true'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        t_vis, _ = ler_ate(ag.stderr.fileno(), b'visivel')
        if t_vis is None:
            res['falhas'] += 1; pk.kill(); pk.wait(); continue
        res['janela_ms'].append((t_vis - t0) / 1e6)
        subprocess.run(['wtype', '-s', '300', SENHA, '-k', 'Return'])
        t1 = time.monotonic_ns()
        try:
            rc = pk.wait(timeout=30)
        except subprocess.TimeoutExpired:
            rc = -1
        t2 = time.monotonic_ns()
        if rc != 0:
            res['falhas'] += 1; continue
        res['confirma_ms'].append((t2 - t1) / 1e6)
        # quebra do confirmar: Enter chegou -> ajudante disse SUCCESS -> pkexec saiu
        _, buf = ler_ate(ag.stderr.fileno(), b'sucesso', 2)
        v = {l.split()[1].decode(): int(l.split()[2]) for l in buf.splitlines() if len(l.split()) == 3}
        if 'enter' in v and 'sucesso' in v:
            res.setdefault('pam_ms', []).append((v['sucesso'] - v['enter']) / 1e6)
            res.setdefault('polkit_ms', []).append((t2 - v['sucesso']) / 1e6)
        time.sleep(0.3)
    ag.terminate(); ag.wait()
else:
    pid, fd = pty.fork()
    if pid == 0:
        os.execvp('pkttyagent', ['pkttyagent', '--process', str(eu)])
    time.sleep(1.5)
    res['rss_kb'], res['pss_kb'] = mem(pid)
    for _ in range(N):
        t0 = time.monotonic_ns()
        pk = subprocess.Popen(['pkexec', '/bin/true'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        t_vis, buf = ler_ate(fd, b': ')  # primeiro pedido: identidade ou senha
        if t_vis is None:
            res['falhas'] += 1; pk.kill(); pk.wait(); continue
        res['janela_ms'].append((t_vis - t0) / 1e6)
        if b'Choose identity' in buf:
            # pkttyagent pergunta com qual usuário; o nula-senha escolhe o próprio sozinho
            num = [l.split(b'.')[0].strip() for l in buf.splitlines() if l.strip().endswith(os.environ['USER'].encode())][0]
            os.write(fd, num + b'\n')
            if ler_ate(fd, b'Password:')[0] is None:
                res['falhas'] += 1; pk.kill(); pk.wait(); continue
        t1 = time.monotonic_ns()
        os.write(fd, SENHA.encode() + b'\n')
        try:
            rc = pk.wait(timeout=30)
        except subprocess.TimeoutExpired:
            rc = -1
        if rc != 0:
            res['falhas'] += 1; continue
        res['confirma_ms'].append((time.monotonic_ns() - t1) / 1e6)
        ler_ate(fd, b'AUTHENTICATION COMPLETE', 2)
        time.sleep(0.3)
    os.kill(pid, 15); os.waitpid(pid, 0)

for k in ('janela_ms', 'confirma_ms', 'pam_ms', 'polkit_ms'):
    if k not in res: continue
    v = sorted(res.pop(k))
    res[k] = round(st.median(v), 1) if v else None
    res[k + '_max'] = round(v[-1], 1) if v else None
    if k == 'confirma_ms': res['n'] = len(v)
print(json.dumps(res))
