#!/usr/bin/env python3
"""Compara o pidof do procps-ng (C) com o nula-procps (Rust) dentro de um pid namespace próprio
(`unshare -p -f --mount-proc`), com processos de teste criados aqui. Nenhum sinal é mandado pra
fora do namespace. Uso (root):  python3 -I compara-pidof.py PIDOF_C PIDOF_RUST [semente] [n]
"""
import ctypes, json, os, random, shutil, signal, subprocess, sys, tempfile, threading, time

libc = ctypes.CDLL(None)
PID_FIXO = 30000  # o pidof roda sempre com este pid (ns_last_pid), nos dois lados


def fixture(d):
    """Processos de teste. Devolve quando todos estão de pé."""
    bind = os.path.join(d, 'bin')
    os.makedirs(bind, exist_ok=True)
    for n in ['meuprog', 'outro', 'apagado', 'com espaco', 'ação']:
        shutil.copy('/bin/sleep', os.path.join(bind, n))
    with open(os.path.join(d, 'meuscript.sh'), 'w') as f:
        f.write('#!/bin/sh\nsleep 100000\n')
    os.chmod(os.path.join(d, 'meuscript.sh'), 0o755)
    with open(os.path.join(d, 'script-direto'), 'w') as f:
        f.write('#!/bin/sh\nexec sleep 100000 &\nwait\n')
    os.chmod(os.path.join(d, 'script-direto'), 0o755)
    shutil.copy(os.path.join(d, 'meuscript.sh'), os.path.join(d, 'script-com-nome-bem-longo'))
    kids = []

    def ex(path, argv, chdir=None):
        p = os.fork()
        if p == 0:
            try:
                if chdir:
                    os.chroot(chdir)
                os.execv(path, argv)
            finally:
                os._exit(1)
        kids.append(p)

    def py(comm=None, threads=(), root=None, uid=None):
        p = os.fork()
        if p == 0:
            try:
                if root:
                    os.chroot(root)
                if uid:
                    os.setuid(uid)
                for n in threads:
                    def f(n=n):
                        libc.prctl(15, n, 0, 0, 0)
                        time.sleep(10 ** 6)
                    threading.Thread(target=f, daemon=True).start()
                if comm:
                    libc.prctl(15, comm, 0, 0, 0)
                while True:
                    time.sleep(10 ** 6)
            finally:
                os._exit(1)
        kids.append(p)

    b = lambda n: os.path.join(bind, n).encode()
    ex(b('meuprog'), [b'meuprog', b'100000'])
    ex(b('meuprog'), [b(('meuprog')), b'100000'])
    ex(b('meuprog'), [b'-meuprog', b'100000'])                # "login shell"
    ex(b('meuprog'), [b'rel/meuprog', b'100000'])
    ex(b('outro'), [b'nome-falso', b'100000'])                # só o exe casa
    ex(b('outro'), [b'nome com espaco', b'100000'])           # setproctitle: compara com comm
    ex(b('com espaco'), [b'com espaco', b'100000'])
    ex(b('ação'), [b'a\xc3\xa7\xc3\xa3o', b'100000'])
    ex(b('ação'), [b'lin\nha', b'100000'])                    # \n separa argumentos
    ex(b'/bin/sleep', [b'sleep', b'100000'])
    ex(b'/bin/sleep', [b'/usr/bin/sleep', b'100000'])
    ex(b'/bin/sleep', [b'', b'100000'])
    ex(b'/bin/sleep', [b'-', b'100000'])
    ex(b'/bin/sleep', [b'x' * 300, b'100000'])
    ex(b'/bin/sh', [b'sh', os.path.join(d, 'meuscript.sh').encode()])
    ex(os.path.join(d, 'meuscript.sh').encode(), [b'meuscript.sh', b'arg'])
    ex(os.path.join(d, 'script-com-nome-bem-longo').encode(), [b'script-com-nome-bem-longo'])
    ex(os.path.join(d, 'script-direto').encode(), [b'script-direto'])
    ex(b'/bin/sh', [b'sh', b'-c', b'sleep 100000; :'])
    py(comm=b'trabalhador')
    py(comm=b'com espaco')
    py(comm=b'a\xc3\xa7\xc3\xa3o z')
    py(comm=b'thr-pai', threads=[b'thr-a', b'thr-b'])
    py(comm=b'enjaulado', root=d)
    py(comm=b'ninguem', uid=65534)
    # zumbi: filho que morre sem ser esperado (o pai dorme)
    p = os.fork()
    if p == 0:
        if os.fork() == 0:
            libc.prctl(15, b'zumbi', 0, 0, 0)
            os._exit(0)
        os.execv(b('meuprog'), [b'pai-de-zumbi', b'100000'])
    kids.append(p)
    # exe apagado
    ex(b('apagado'), [b'apagado', b'100000'])
    time.sleep(0.5)
    os.unlink(os.path.join(bind, 'apagado'))
    return kids


def run(binario, args, env, modo):
    with open('/proc/sys/kernel/ns_last_pid', 'w') as f:
        f.write(str(PID_FIXO - 1))
    ro, wo = os.pipe()
    re_, we = os.pipe()
    p = os.fork()
    if p == 0:
        try:
            if modo == 'junto':
                os.dup2(wo, 1); os.dup2(wo, 2)
            elif modo == 'full':
                fd = os.open('/dev/full', os.O_WRONLY); os.dup2(fd, 1); os.dup2(we, 2)
            elif modo == 'fechado':
                os.close(1); os.dup2(we, 2)
            else:
                os.dup2(wo, 1); os.dup2(we, 2)
            os.execve(binario, ['pidof'] + args, env)
        finally:
            os._exit(127)
    os.close(wo); os.close(we)
    out = b''.join(iter(lambda: os.read(ro, 65536), b''))
    err = b''.join(iter(lambda: os.read(re_, 65536), b''))
    os.close(ro); os.close(re_)
    _, st = os.waitpid(p, 0)
    return p, out, err, os.waitstatus_to_exitcode(st)


PROGS = ['meuprog', '/x/meuprog', 'rel/meuprog', 'nome-falso', 'outro', 'nome com espaco', 'com espaco', 'ação', 'lin', 'ha',
         'sleep', '/usr/bin/sleep', '/bin/sleep', '', '-', 'x' * 300, 'sh', 'meuscript.sh', '/nao/meuscript.sh', 'script-direto',
         'trabalhador', 'script-com-nome-bem-longo', 'script-com-nome', 'script-com-nome-bem-longo.sh', 'python3', 'thr-a', 'thr-pai', 'enjaulado', 'ninguem', 'zumbi', 'pai-de-zumbi', 'apagado',
         'apagado (deleted)', 'pidof', 'nada', 'a\xe7\xe3o z', 'ação z', 'meuprog ', 'MEUPROG', 'init', 'sleep 100000']
OPTS = [[], ['-s'], ['-q'], ['-w'], ['-x'], ['-t'], ['-c'], ['-n'], ['-m'], ['-S', ','], ['-S', ''], ['-S', ' -- '], ['-S,'],
        ['--separator=;'], ['-o', '1'], ['-o', '%PPID'], ['-o', '1,2;3:4'], ['-o', 'x'], ['-o', '1x,,2'], ['-o', ' 5'],
        ['-o', '-1'], ['-o', '99999999999999999999'], ['-o', '%PPIDx'], ['--omit-pid=3'], ['--single-shot'], ['--quiet'],
        ['--with-workers'], ['--lightweight'], ['--check-root'], ['-sx'], ['-wt'], ['-qt'], ['-xw'], ['-tx'], ['-cx'], ['-ct']]
ESPECIAIS = [[], ['-h'], ['--help'], ['-V'], ['--version'], ['-?'], ['-Z'], ['--nada'], ['-o'], ['-S'], ['--sep'], ['--s'],
             ['--', '-s'], ['-d', 'x'], ['-h', '-V'], ['-V', '-h'], ['-o', '1', '-Z'], ['meuprog', '-Z'], ['-hZ'], ['--omit'],
             ['--help=1'], ['--quiet=x'], ['-s', '-q', 'meuprog', 'sleep'], ['meuprog', 'sleep', 'outro'], ['', '', 'meuprog']]


def casos(semente, n):
    rnd = random.Random(semente)
    L = list(ESPECIAIS)
    for o in OPTS:
        for p in PROGS:
            L.append(o + [p])
    for _ in range(n):
        a = []
        for _ in range(rnd.randint(0, 3)):
            a += rnd.choice(OPTS)
        a += rnd.sample(PROGS, rnd.randint(1, 4))
        rnd.shuffle(a) if rnd.random() < 0.1 else None
        L.append(a)
    return L


def dentro(c, r, semente, n):
    os.setsid()
    d = tempfile.mkdtemp(prefix='procps-pidof-', dir='/tmp')
    os.chmod(d, 0o755)
    kids = fixture(d)
    time.sleep(0.3)
    ok = tot = 0
    for args in casos(semente, n):
        for loc in ['C', 'C.UTF-8']:
            for modo in (['sep', 'junto', 'full', 'fechado'] if loc == 'C' else ['sep']):
                if modo in ('full', 'fechado') and len(args) > 2 and tot % 3:
                    continue
                env = {'PATH': '/usr/bin:/bin', 'LC_ALL': loc}
                for t in range(3):
                    a = run(c, args, env, modo)
                    b = run(r, args, env, modo)
                    if a == b:
                        break
                tot += 1
                if a == b:
                    ok += 1
                elif any(x in ('-V', '--version') for x in args) and a[3] == b[3] and a[2] == b[2]:
                    ok += 1
                else:
                    print('DIFERE', loc, modo, json.dumps(args, ensure_ascii=False))
                    print('   C:', a)
                    print('   R:', b)
    for k in kids:
        try:
            os.kill(k, signal.SIGKILL)
        except ProcessLookupError:
            pass
    shutil.rmtree(d, ignore_errors=True)
    print('pidof: iguais=%d de %d' % (ok, tot))


if __name__ == '__main__':
    if sys.argv[1] == 'dentro':
        dentro(sys.argv[2], sys.argv[3], int(sys.argv[4]), int(sys.argv[5]))
    else:
        c, r = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
        sem = sys.argv[3] if len(sys.argv) > 3 else '1'
        n = sys.argv[4] if len(sys.argv) > 4 else '500'
        subprocess.run(['unshare', '-p', '-f', '--mount-proc', 'python3', '-I', os.path.abspath(__file__), 'dentro', c, r, sem, n])
