#!/usr/bin/env python3
"""Compara o pmap do procps-ng (C) com o nula-procps (Rust): stdout, stderr, código de saída e os
arquivos que -n/-N criam. Só lê /proc; os processos de teste são criados aqui e mortos no fim.

Os alvos são estáticos (testes/pmap/alvo.c compilado com gcc -static), pra não dividirem páginas
com o próprio pmap: o Pss dos -X/-XX depende de quantos processos usam cada página, e o pmap do C
(com libproc2) e o do Rust mapeiam bibliotecas diferentes.

Uso (root):  python3 -I compara-pmap.py PMAP_C PMAP_RUST ALVO_ESTATICO [semente] [n_aleatorios]
"""
import json, os, random, shutil, signal, subprocess, sys, tempfile, time

W = None


def prepara(alvo_bin):
    """Arquivos a mapear e processos de teste. Devolve dict nome -> pid."""
    d = os.path.join(W, 'mapas')
    os.makedirs(d)
    nomes = [b'simples', b'com espaco', 'ação'.encode(), b'inv\xff\xfebytes', b'tab\tnome', b'nl\nnome',
             b'[falso]', b'x (deleted)', b'ponto.so.1', b'SYSV00000000']
    for n in nomes:
        with open(os.path.join(d.encode(), n), 'wb') as f:
            f.write(b'z' * 8192)
    # caminho longo: a linha do maps passa de 1024 bytes
    longo = W
    while len(longo) < 1150:
        longo = os.path.join(longo, 'pasta_com_nome_comprido_' + str(len(longo)))
    os.makedirs(longo)
    longo = os.path.join(longo, 'arquivo_final')
    with open(longo, 'wb') as f:
        f.write(b'y' * 4096)
    env = dict(os.environ, ALVO_LONGO=longo)
    pids = {}
    procs = []

    def sobe(nome, argv, extra_env=None, exe=alvo_bin):
        r, w = os.pipe()
        p = subprocess.Popen(argv, executable=exe, stdout=w, env=dict(env, **(extra_env or {})))
        os.close(w)
        os.read(r, 3)
        os.close(r)
        procs.append(p)
        pids[nome] = p.pid
        return p

    sobe('normal', ['alvo', d])
    sobe('thread', ['alvo', d, 'thread'])
    tid = [int(t) for t in os.listdir('/proc/%d/task' % pids['thread']) if int(t) != pids['thread']]
    pids['tid'] = tid[0]
    # cmdline "\0" (argv[0] vazio): a libproc2 mostra "-"
    sobe('vazio', ['bash', '-c', 'exec -a "" "$0" "$1"', alvo_bin, d], exe='/bin/bash')
    sobe('estranho', ['alvo\x01\x7f\tx', d, 'ação', 'a\nb'])
    sobe('alto', [b'alvo\xff\xfe', d.encode()])
    # zumbi: filho que sai e não é colhido
    pz = os.fork()
    if pz == 0:
        os._exit(0)
    time.sleep(0.2)
    pids['zumbi'] = pz
    return pids, procs


def rc_files():
    rc = {
        'rc1': '# teste\n[Fields Display]\nRss\nPss  # comentario\nPerm\nOffset\nVmFlags\nMapping\n\n[Mapping]\nShowPath\n',
        'rc2': '[Fields Display] Size\nInode extra\n[Desconhecida]\nRss\n[sem fim\nlixo antes\n  \t# só comentário\n[Mapping] ShowPath\nShowPath\nShowPath\n' + 'Swap' + 'x' * 1100 + '\nLocked\n',
        'rc3': '',
        'rc4': '[Fields Display]\nDevice\nInode\nSize\nKernelPageSize\n',
        'rc5': '[Mapping]\nShowPath\n',
        'rc6': '[Fields Display]\nNomeDeCampoMuitoMuitoMuitoMuitoLongoDemais\nRss\n',
    }
    for k, v in rc.items():
        with open(os.path.join(W, k), 'w') as f:
            f.write(v)
    home = os.path.join(W, 'home_tpl')
    os.makedirs(home)
    with open(os.path.join(home, '.pmaprc'), 'w') as f:
        f.write(rc['rc1'])
    os.makedirs(os.path.join(W, 'home_vazio_tpl'))


OPCOES = [[], ['-x'], ['-X'], ['-XX'], ['-d'], ['-q'], ['-p'], ['-k'], ['-x', '-q'], ['-X', '-q'], ['-XX', '-q'],
          ['-d', '-q'], ['-x', '-p'], ['-d', '-p'], ['-X', '-p'], ['-XX', '-p'], ['-k', '-p'], ['-x', '-k'], ['-d', '-k'],
          ['--extended'], ['--device'], ['--quiet'], ['--show-path'], ['--use-kernel-name'], ['--ext'], ['--dev', '--qu'],
          ['-XXX'], ['-r'], ['-r', '-x'], ['-c'], ['-C', 'RC1'], ['-C', 'RC2'], ['-C', 'RC3'], ['-C', 'RC4'], ['-C', 'RC5'],
          ['-C', 'RC6'], ['-C', 'nao_existe'], ['--read-rc'], ['--read-rc-from=RC1'], ['-c', '-q'], ['-C', 'RC2', '-p'],
          ['-C', 'RC1', '-q'], ['-x', '-X'], ['-c', '-d'], ['-x', '-d'], ['-X', '-XX'], ['-n'], ['-N', 'NOVO'], ['-n', '-q'],
          ['-N', 'NOVO', '-p'], ['-N', 'RC1'], ['-n', '-x'], ['-A', '0,ffffffffffff'], ['-A', '400000'], ['-A', ',7f0000000000'],
          ['-A', '7f0000000000,'], ['-A', 'zz'], ['-A', '1,zz'], ['-A', ''], ['-A', ','], ['--range=1000,2000'], ['-x', '-A', '7f0000000000'],
          ['-d', '-A', '0,500000'], ['-X', '-A', '7f0000000000'], ['-A', '10', '-A', ',20'], ['-h'], ['--help'], ['-V'],
          ['-a'], ['-F'], ['--bogus'], ['-A'], ['-C'], ['-N'], ['-x', '-h']]
PIDSETS = [['normal'], ['thread'], ['tid'], ['vazio'], ['estranho'], ['alto'], ['zumbi'], ['2'], ['normal', 'thread'],
           ['normal', 'normal'], ['999999999'], ['4194304'], ['0'], ['-1'], ['abc'], ['1x'], ['/proc/self'], ['/proc/NORMAL'],
           ['/proc/abc', 'normal'], ['HEX'], ['OCT'], ['normal', '999999999'], [], ['/proc/'], ['2147483648'], ['zumbi', 'normal', 'tid'],
           ['  12'], ['+NORMAL']]


def resolve(pset, pids):
    out = []
    for x in pset:
        if x in pids:
            out.append(str(pids[x]))
        elif x == '/proc/NORMAL':
            out.append('/proc/%d' % pids['normal'])
        elif x == 'HEX':
            out.append(hex(pids['normal']))
        elif x == 'OCT':
            out.append('0' + oct(pids['normal'])[2:])
        elif x == '+NORMAL':
            out.append('+%d' % pids['normal'])
        else:
            out.append(x)
    return out


def args_de(opts):
    m = {'RC1': os.path.join(W, 'rc1'), 'RC2': os.path.join(W, 'rc2'), 'RC3': os.path.join(W, 'rc3'), 'RC4': os.path.join(W, 'rc4'),
         'RC5': os.path.join(W, 'rc5'), 'RC6': os.path.join(W, 'rc6'), 'NOVO': 'HOMEDIR/novo.rc'}
    r = []
    for o in opts:
        for k, v in m.items():
            o = o.replace(k, v)
        r.append(o)
    return r


def roda(binario, caso, pids):
    lado_home = os.path.join(W, 'home_run')
    shutil.rmtree(lado_home, ignore_errors=True)
    tpl = {'tpl': 'home_tpl', 'vazio': 'home_vazio_tpl'}.get(caso.get('home', 'tpl'))
    if tpl:
        shutil.copytree(os.path.join(W, tpl), lado_home)
    args = [a.replace('HOMEDIR', lado_home) for a in args_de(caso['opts'])] + resolve(caso['pids'], pids)
    env = {'PATH': '/usr/bin:/bin', 'LC_ALL': caso['loc']}
    if tpl:
        env['HOME'] = lado_home
    if caso.get('hide'):
        env['LIBPROC_HIDE_KERNEL'] = '1'
    pre = None
    if caso.get('uid'):
        def pre():
            os.setgid(65534); os.setgroups([]); os.setuid(65534)
    # o mesmo caminho nos dois lados (as mensagens do getopt usam o argv[0] inteiro)
    lnk = os.path.join(W, 'bin', 'pmap')
    if os.path.lexists(lnk):
        os.unlink(lnk)
    os.symlink(os.readlink(os.path.join(W, binario, 'pmap')), lnk)
    cmd = [lnk] + args
    cwd = os.path.join(W, 'cwd_run')
    shutil.rmtree(cwd, ignore_errors=True)
    os.makedirs(cwd)
    os.chmod(cwd, 0o777)
    kw = dict(env=env, cwd=cwd, preexec_fn=pre, timeout=20)
    res = {}
    modo = caso['modo']
    if modo == 'sep':
        p = subprocess.run(cmd, capture_output=True, **kw)
        res['out'], res['err'], res['rc'] = p.stdout.decode('latin1'), p.stderr.decode('latin1'), p.returncode
    elif modo == 'junto':
        p = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, **kw)
        res['out'], res['rc'] = p.stdout.decode('latin1'), p.returncode
    elif modo == 'full':
        with open('/dev/full', 'wb') as full:
            p = subprocess.run(cmd, stdout=full, stderr=subprocess.PIPE, **kw)
        res['err'], res['rc'] = p.stderr.decode('latin1'), p.returncode
    elif modo == 'fechado':
        def pre2():
            os.close(1)
            if pre:
                pre()
        kw['preexec_fn'] = pre2
        p = subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, **kw)
        res['err'], res['rc'] = p.stderr.decode('latin1'), p.returncode
    res['cwd'] = {f: open(os.path.join(cwd, f), 'rb').read().decode('latin1') for f in sorted(os.listdir(cwd))}
    if os.path.isdir(lado_home):
        res['home'] = {f: open(os.path.join(lado_home, f), 'rb').read().decode('latin1') for f in sorted(os.listdir(lado_home))}
    return res


def casos(semente, n):
    rnd = random.Random(semente)
    L = []
    for o in OPCOES:
        for ps in [['normal'], ['zumbi', 'normal', 'tid']]:
            for loc in ['C', 'C.UTF-8']:
                L.append({'opts': o, 'pids': ps, 'loc': loc, 'modo': 'sep'})
    for ps in PIDSETS:
        for o in [[], ['-x'], ['-XX'], ['-d'], ['-q']]:
            L.append({'opts': o, 'pids': ps, 'loc': rnd.choice(['C', 'C.UTF-8']), 'modo': 'sep'})
    for o in [[], ['-x'], ['-X'], ['-d'], ['-h'], ['-n'], ['zz']]:
        for modo in ['junto', 'full', 'fechado']:
            L.append({'opts': o, 'pids': ['normal', 'thread'], 'loc': 'C', 'modo': modo})
    for o in [[], ['-x'], ['-XX'], ['-d'], ['-c'], ['-n']]:
        for home in ['tpl', 'vazio', 'nenhum']:
            L.append({'opts': o, 'pids': ['normal'], 'loc': 'C', 'modo': 'sep', 'home': home})
    for o in [[], ['-x'], ['-d']]:
        L.append({'opts': o, 'pids': ['2', 'normal'], 'loc': 'C', 'modo': 'sep', 'hide': True})
        L.append({'opts': o, 'pids': ['normal', '1'], 'loc': 'C', 'modo': 'sep', 'uid': True})
    for _ in range(n):
        o = []
        for _ in range(rnd.randint(0, 3)):
            o += rnd.choice(OPCOES)
        ps = []
        for _ in range(rnd.randint(1, 3)):
            ps += rnd.choice(PIDSETS)
        L.append({'opts': o, 'pids': ps, 'loc': rnd.choice(['C', 'C.UTF-8']), 'modo': rnd.choice(['sep', 'sep', 'sep', 'junto', 'full']),
                  'home': rnd.choice(['tpl', 'tpl', 'vazio', 'nenhum'])})
    return L


def main():
    global W
    c, r, alvo = sys.argv[1], sys.argv[2], sys.argv[3]
    semente = int(sys.argv[4]) if len(sys.argv) > 4 else 1
    n = int(sys.argv[5]) if len(sys.argv) > 5 else 300
    W = tempfile.mkdtemp(prefix='procps-pmap-', dir='/tmp')
    os.chmod(W, 0o755)
    for lado, b in [('c', c), ('r', r)]:
        os.makedirs(os.path.join(W, lado))
        os.symlink(os.path.abspath(b), os.path.join(W, lado, 'pmap'))
    os.makedirs(os.path.join(W, 'bin'))
    rc_files()
    pids, procs = prepara(alvo)
    tot = ok = 0
    try:
        for caso in casos(semente, n):
            a = roda('c', caso, pids)
            b = roda('r', caso, pids)
            tot += 1
            if a == b:
                ok += 1
                continue
            if '-V' in caso['opts'] and a.get('rc') == b.get('rc') and a.get('err') == b.get('err'):
                ok += 1
                continue
            print('DIFERE', json.dumps(caso, ensure_ascii=False))
            for k in a:
                x, y = a[k], b.get(k)
                if x != y:
                    i = 0
                    if isinstance(x, str) and isinstance(y, str):
                        while i < min(len(x), len(y)) and x[i] == y[i]:
                            i += 1
                        i = max(0, i - 150)
                    print('   ', k, 'C:', repr(x[i:] if isinstance(x, str) else x)[:500])
                    print('   ', k, 'R:', repr(y[i:] if isinstance(y, str) else y)[:500])
    finally:
        for p in procs:
            p.kill()
            p.wait()
        try:
            os.waitpid(pids['zumbi'], 0)
        except OSError:
            pass
        shutil.rmtree(W, ignore_errors=True)
    print('pmap: iguais=%d de %d' % (ok, tot))


if __name__ == '__main__':
    main()
