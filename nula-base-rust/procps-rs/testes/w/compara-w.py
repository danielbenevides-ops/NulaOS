#!/usr/bin/env python3
"""Compara o w em Rust com o do C (procps-ng 4.0.6), byte a byte (stdout, stderr e código de saída).

Tudo roda num namespace descartável (`unshare -m -p -f --mount-proc`): um utmp falso em /run
(tmpfs só do namespace), um /etc/passwd falso, uma instância nova do devpts (os terminais de
teste), /proc/uptime e /proc/loadavg falsos e processos de teste próprios (o dorme.c), com
sessões, terminais de controle, grupos em primeiro plano, outros uids e CPU gasta. O time() é
trocado pelo tempo.so (LD_PRELOAD) pra IDLE e LOGIN@ não dependerem do segundo da execução.
Nenhum sinal é mandado; tudo morre junto com o namespace.

Uso (root):
  gcc -O2 -static -o /tmp/dorme testes/w/dorme.c
  gcc -O2 -shared -fPIC -o /tmp/tempo.so testes/w/tempo.c
  python3 -I testes/w/compara-w.py W_C NULA_PROCPS /tmp/dorme /tmp/tempo.so [semente] [rodadas] [casos]
"""
import fcntl
import os
import random
import signal
import struct
import subprocess
import sys
import termios

USUARIOS = [('root', 0), ('daemon', 1), ('bin', 2), ('nobody', 65534), ('ana', 1000),
            ('usuario-com-nome-bem-comprido-32', 1001), ('joão', 1002), ('zé', 1003)]


def montar(base, rnd):
    def m(*a):
        subprocess.run(['mount'] + list(a), check=True)
    m('-t', 'tmpfs', 'tmpfs', '/run')
    open('/run/utmp', 'wb').close()
    pw = open('/etc/passwd', 'rb').read()
    extra = b''
    for nome, uid in USUARIOS:
        if uid >= 1000:
            extra += ('%s:x:%d:%d::/tmp:/bin/sh\n' % (nome, uid, uid)).encode()
    open(base + '/passwd', 'wb').write(pw + extra)
    m('--bind', base + '/passwd', '/etc/passwd')
    m('-t', 'devpts', '-o', 'newinstance,ptmxmode=0666,mode=620', 'devpts', '/dev/pts')
    m('--bind', '/dev/pts/ptmx', '/dev/ptmx')
    up = rnd.choice(['50.31 10.00', '3599.99 1.0', '3700.5 2.0', '86399.0 1', '90061.7 3',
                     '1209600.0 5', '31536000.4 9', '7260.0 1', '61.0 0.5', '', 'abc', '12'])
    open(base + '/uptime', 'w').write(up + '\n')
    la = rnd.choice(['0.00 0.01 0.05 1/90 123', '1.50 12.25 99.99 2/3 4', '100.00 0.00 3.14 1/1 1'])
    open(base + '/loadavg', 'w').write(la + '\n')
    m('--bind', base + '/uptime', '/proc/uptime')
    m('--bind', base + '/loadavg', '/proc/loadavg')


ARGVS = [
    ['-bash'], ['bash'], ['vim', 'arquivo.txt'], ['sshd: ana [priv]'], ['login', '--', 'root'],
    ['top'], ['python3', 'roda.py', '--com', 'muitos', 'argumentos'], ['x' * 600],
    ['ação', 'maçã'], ['tab\tna', 'linha\nquebrada'], ['-'], ['zsh', ''],
    ['less', '/var/log/um arquivo com espaço.log'], ['\x01\x7f\xff'.encode('latin-1').decode('latin-1')],
]


def novo_no(rnd, prof):
    no = {
        'argv': rnd.choice(ARGVS),
        'uid': rnd.choice([None, None, None, (65534, 65534), (1000, 1000), (1000, 0), (0, 1001), (1, 1)]),
        'queima': rnd.choice([0, 0, 0, 30, 120, 260]),
        'pgrp': rnd.random() < 0.5,
        'fg': rnd.random() < 0.6,
        'espera': rnd.choice([0, 0, 0.012, 0.03]),
        'filhos': [],
    }
    if prof < 2:
        for _ in range(rnd.choice([0, 1, 1, 1, 2, 3])):
            no['filhos'].append(novo_no(rnd, prof + 1))
    return no


def lanca(no, dorme, w_ok, w_pid, tty, faz_setsid, toma_tty):
    """fork de um processo de teste (e dos filhos dele). Devolve no pai; o filho vira o dorme."""
    pid = os.fork()
    if pid:
        return pid
    try:
        signal.signal(signal.SIGTTOU, signal.SIG_IGN)
        signal.signal(signal.SIGTTIN, signal.SIG_IGN)
        if faz_setsid:
            os.setsid()
        if toma_tty and tty:
            fd = os.open(tty, os.O_RDWR)
            try:
                fcntl.ioctl(fd, termios.TIOCSCTTY, 0)
            except OSError:
                pass
            os.close(fd)
        if no['pgrp'] and not faz_setsid:
            try:
                os.setpgid(0, 0)
            except OSError:
                pass
        if no['fg'] and tty:
            try:
                fd = os.open('/dev/tty', os.O_RDWR)
                os.tcsetpgrp(fd, os.getpgrp())
                os.close(fd)
            except OSError:
                pass
        for f in no['filhos']:
            if no['espera']:
                os.sched_yield()
            lanca(f, dorme, w_ok, w_pid, tty if (toma_tty or not faz_setsid) else tty, False, False)
        if no['uid']:
            r, e = no['uid']
            os.setresgid(r if r else 0, e if e else 0, 0)
            os.setresuid(r, e, 0)
        os.write(w_pid, b'%d\n' % os.getpid())
        os.dup2(w_ok, 1)
        env = {'QUEIMA_MS': str(no['queima'])} if no['queima'] else {}
        if no['espera']:
            import time
            time.sleep(no['espera'])
        os.execve(dorme, no['argv'], env)
    finally:
        os._exit(99)


def conta(no):
    return 1 + sum(conta(f) for f in no['filhos'])


def utmp_rec(tipo, pid, line, user, host, tv, addr):
    def b(s, n):
        if isinstance(s, str):
            s = s.encode('utf-8', 'surrogateescape')
        return s[:n].ljust(n, b'\0')
    return struct.pack('<hhi32s4s32s256shhiii16s20s', tipo, 0, pid, b(line, 32), b'ab01', b(user, 32),
                       b(host, 256), 0, 0, 0, tv, 0, addr, b'\0' * 20)


def cenario(rnd, dorme, base):
    agora = 1797045333 + rnd.randrange(-10 ** 7, 10 ** 7)
    r_ok, w_ok = os.pipe()
    r_pid, w_pid = os.pipe()
    mestres = []
    sessoes = []
    total = 0
    for _ in range(rnd.randint(3, 8)):
        m, s = os.openpty()
        tty = os.ttyname(s)
        os.close(s)
        mestres.append((m, tty))
        tipo = rnd.choice(['sshd', 'login', 'login', 'sozinho'])
        no = novo_no(rnd, 0)
        if tipo == 'sshd':
            # líder sem terminal; o filho abre a sessão com o terminal
            no['filhos'] = no['filhos'] or [novo_no(rnd, 1)]
            pid = lanca_sshd(no, dorme, w_ok, w_pid, tty)
        elif tipo == 'login':
            pid = lanca(no, dorme, w_ok, w_pid, tty, True, True)
        else:
            no['filhos'] = []
            pid = lanca(no, dorme, w_ok, w_pid, None, True, False)
        total += conta(no)
        sessoes.append((pid, tty))
    # espera todos ficarem prontos (CPU já gasta)
    lidos = 0
    while lidos < total:
        lidos += len(os.read(r_ok, 4096))
    pids = [int(x) for x in os.read(r_pid, 65536).split()]
    # utmp
    recs = []
    for pid, tty in sessoes:
        user = rnd.choice([u for u, _ in USUARIOS] + ['naoexiste', 'x' * 32, ''])
        line = rnd.choice([tty[5:], tty[5:], ':0', '', 'pts/99', 'ttyç'])
        host = rnd.choice(['', 'maquina.exemplo', '10.0.0.7', ':0', ':0.0', 'host:10.0', 'fe80::1%eth0',
                           'com espaço', 'acentuação', '\x01ruim', 'h' * 300, '2001:db8::1:2',
                           'x:y:z', 'a' * 20 + ':1'])
        addr = rnd.choice([b'\0' * 16, bytes([10, 0, 0, 9]) + b'\0' * 12,
                           b'\0' * 10 + b'\xff\xff' + bytes([192, 168, 1, 77]),
                           bytes.fromhex('20010db8000000000000000000000001'),
                           bytes.fromhex('fe800000000000000000000000000abc'),
                           bytes([200, 100, 50, 25]) + b'\0' * 12])
        delta = rnd.choice([0, 59, 600, 3600, 13 * 3600, 30 * 3600, 5 * 86400, 7 * 86400, 400 * 86400, -3600])
        tv = agora - delta
        if rnd.random() < 0.05:
            tv = -2 ** 31
        alvo = pid if rnd.random() < 0.85 else rnd.choice(pids + [99999])
        recs.append(utmp_rec(7, alvo, line, user, host, tv, addr))
    for _ in range(rnd.randint(1, 4)):
        recs.insert(rnd.randrange(len(recs) + 1), utmp_rec(rnd.choice([6, 8, 7, 7, 2]), rnd.choice(pids + [123456]),
                    'pts/0', rnd.choice(['', 'root', 'LOGIN', 'ana']), 'velho', agora - 99, b'\0' * 16))
    open('/run/utmp', 'wb').write(b''.join(recs))
    # dono e último acesso dos terminais
    for m, tty in mestres:
        try:
            os.chown(tty, rnd.choice([0, 1000, 65534, 4242, 1001]), 5)
            idle = rnd.choice([0, 5, 59, 61, 600, 3599, 3600, 7322, 48 * 3600, 400000, -100])
            os.utime(tty, (agora - idle, agora - idle))
        except OSError:
            pass
    return agora, mestres


def lanca_sshd(no, dorme, w_ok, w_pid, tty):
    pid = os.fork()
    if pid:
        return pid
    try:
        os.setsid()
        for f in no['filhos']:
            lanca(f, dorme, w_ok, w_pid, tty, True, True)
        os.write(w_pid, b'%d\n' % os.getpid())
        os.dup2(w_ok, 1)
        env = {'QUEIMA_MS': str(no['queima'])} if no['queima'] else {}
        os.execve(dorme, no['argv'], env)
    finally:
        os._exit(99)


def opcoes(rnd, users):
    curtas = ['-h', '-u', '-s', '-t', '-f', '-o', '-i', '-p']
    a = []
    for _ in range(rnd.randint(0, 4)):
        x = rnd.random()
        if x < 0.6:
            a.append(rnd.choice(curtas))
        elif x < 0.8:
            a.append('-' + ''.join(rnd.sample('husfoip', rnd.randint(2, 4))))
        elif x < 0.95:
            a.append(rnd.choice(['--no-header', '--no-current', '--short', '--terminal', '--from', '--old-style',
                                 '--ip-addr', '--pids', '--short', '--ip', '--no']))
        else:
            a.append(rnd.choice(['-x', '--help', '--bogus', '-V']))
    if rnd.random() < 0.06:
        a.append('-c')
    if rnd.random() < 0.3:
        a.insert(rnd.randrange(len(a) + 1), rnd.choice(users + ['naoexiste', 'ro', 'x' * 32, 'x' * 40]))
    return a


def dentro(wc, rs, dorme, tempo, sem, ncasos):
    rnd = random.Random(sem)
    base = subprocess.run(['mktemp', '-d', '/tmp/procps-wns.XXXXXX'], capture_output=True, text=True).stdout.strip()
    montar(base, rnd)
    agora, mestres = cenario(rnd, dorme, base)
    users = [u for u, _ in USUARIOS]
    iguais = 0
    if os.environ.get('W_MEDE'):
        # tempo (hyperfine) e RAM com as sessões de teste montadas
        env = {'PATH': '/usr/bin:/bin', 'LC_ALL': 'C', 'TZ': 'UTC0'}
        for o in ('', ' -t', ' -s -h', ' -i -p'):
            subprocess.run(['taskset', '-c', '1', 'hyperfine', '-N', '-w', '20', '-r', '300', '--style', 'none',
                            '--export-json', base + '/hf.json', wc + o, os.path.dirname(rs) + '/w' + o],
                           env=env, capture_output=True)
            import json
            r = json.load(open(base + '/hf.json'))['results']
            ram = [subprocess.run([os.environ['W_MEDE'], '30', 'w', x] + o.split(), env=env, capture_output=True,
                                  text=True).stdout.strip() for x in (wc, rs)]
            print('MEDE w%s: tempo C %.2f ms, Rust %.2f ms; RAM (min med) C %s, Rust %s' %
                  (o, r[0]['mean'] * 1000, r[1]['mean'] * 1000, ram[0], ram[1]))
        return
    for k in range(ncasos):
        argv = ['w'] + opcoes(rnd, users)
        env = {'PATH': '/usr/bin:/bin', 'LC_ALL': rnd.choice(['C', 'C.UTF-8']),
               'TZ': rnd.choice(['UTC0', 'America/Sao_Paulo', 'Asia/Kolkata', '<-14>14']),
               'FAKE_NOW': str(agora), 'LD_PRELOAD': tempo}
        if rnd.random() < 0.4:
            env['COLUMNS'] = rnd.choice(['20', '60', '80', '132', '200', '700', 'abc', '-5'])
        if rnd.random() < 0.2:
            env['PROCPS_USERLEN'] = rnd.choice(['8', '12', '32', '5', '33', 'x', ' 20'])
        if rnd.random() < 0.2:
            env['PROCPS_FROMLEN'] = rnd.choice(['8', '10', '30', '256', '300', '7'])
        if rnd.random() < 0.03:
            env['PROCPS_CONTAINER'] = '1'
        res = []
        for exe in (wc, rs):
            p = subprocess.run(argv, executable=exe, env=env, capture_output=True, timeout=20)
            res.append((p.stdout, p.stderr, p.returncode))
        if os.environ.get('W_MOSTRA') and k < 6:
            print('CASO', argv, env.get('COLUMNS'), env['LC_ALL'])
            print(res[0][0].decode('utf-8', 'replace') + res[0][1].decode('utf-8', 'replace'))
        if res[0] == res[1] or (res[0][2] == res[1][2] == 0 and '-V' in argv):
            iguais += 1
        else:
            print('DIFERENTE', sem, k, argv, {x: env[x] for x in env if x not in ('PATH', 'LD_PRELOAD', 'FAKE_NOW')})
            for nome, a, b in (('stdout', res[0][0], res[1][0]), ('stderr', res[0][1], res[1][1])):
                if a != b:
                    print('  ' + nome + ' C   :', a[:1500])
                    print('  ' + nome + ' Rust:', b[:1500])
            if res[0][2] != res[1][2]:
                print('  rc', res[0][2], res[1][2])
    # casos especiais: stdout em /dev/full, stdout fechado e stdout num terminal com largura
    extra = 0
    for k in range(12):
        argv = ['w'] + opcoes(rnd, users)
        env = {'PATH': '/usr/bin:/bin', 'LC_ALL': rnd.choice(['C', 'C.UTF-8']), 'TZ': 'UTC0',
               'FAKE_NOW': str(agora), 'LD_PRELOAD': tempo}
        modo = k % 3
        res = []
        for exe in (wc, rs):
            if modo == 0:
                with open('/dev/full', 'wb') as full:
                    p = subprocess.run(argv, executable=exe, env=env, stdout=full, stderr=subprocess.PIPE, timeout=20)
                res.append((b'', p.stderr, p.returncode))
            elif modo == 1:
                p = subprocess.run(argv, executable=exe, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE,
                                   timeout=20, preexec_fn=lambda: os.close(1))
                res.append((b'', p.stderr, p.returncode))
            else:
                m, sl = os.openpty()
                larg = 40 + 17 * k
                fcntl.ioctl(sl, termios.TIOCSWINSZ, struct.pack('HHHH', 30, larg, 0, 0))
                p = subprocess.Popen(argv, executable=exe, env=env, stdout=sl, stderr=subprocess.PIPE)
                os.close(sl)
                saida = b''
                while True:
                    try:
                        d = os.read(m, 65536)
                    except OSError:
                        break
                    if not d:
                        break
                    saida += d
                err = p.stderr.read()
                p.wait()
                os.close(m)
                res.append((saida, err, p.returncode))
        extra += 1
        if res[0] == res[1] or (res[0][2] == res[1][2] == 0 and '-V' in argv):
            iguais += 1
        else:
            print('DIFERENTE (especial %d)' % modo, sem, k, argv, res)
    ncasos += extra
    print('RODADA %d: iguais=%d de %d' % (sem, iguais, ncasos), flush=True)
    for m, _ in mestres:
        os.close(m)


def main():
    if sys.argv[1] == '--dentro':
        wc, rs, dorme, tempo, sem, n = sys.argv[2:8]
        dentro(wc, rs, dorme, tempo, int(sem), int(n))
        return
    wc, rs, dorme, tempo = sys.argv[1:5]
    sem = int(sys.argv[5]) if len(sys.argv) > 5 else 1
    rodadas = int(sys.argv[6]) if len(sys.argv) > 6 else 10
    n = int(sys.argv[7]) if len(sys.argv) > 7 else 100
    tot = ig = 0
    for s in range(sem, sem + rodadas):
        p = subprocess.run(['unshare', '-m', '-p', '-f', '--mount-proc', sys.executable, '-I', os.path.abspath(__file__),
                            '--dentro', wc, rs, dorme, tempo, str(s), str(n)], capture_output=True, text=True,
                           errors='replace')
        sys.stdout.write(p.stdout)
        sys.stdout.write(p.stderr[-3000:])
        subprocess.run('rm -rf /tmp/procps-wns.*', shell=True)
        for l in p.stdout.splitlines():
            if l.startswith('RODADA'):
                a = l.split('iguais=')[1].split()
                ig += int(a[0])
                tot += int(a[2])
    print('w: iguais=%d de %d' % (ig, tot))


if __name__ == '__main__':
    main()
