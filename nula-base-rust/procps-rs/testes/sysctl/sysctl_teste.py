#!/usr/bin/env python3
"""Testes do sysctl: compara o do procps-ng (C) com o nula-procps (Rust).

Tudo que grava roda dentro de namespaces descartáveis:
- modo "falso": `unshare -m` com um tmpfs por cima de /proc/sys (árvore inventada) e por cima das
  pastas do --system (/etc/sysctl.d, /run, /usr/lib/sysctl.d, /usr/local/lib, /etc/sysctl.conf).
  Nada do sistema de verdade é lido nem gravado.
- modo "real": /proc/sys de verdade, mas cada caso roda num `unshare -n -u -i` novo; só se grava
  chave de rede (net.*), de UTS (kernel.hostname/domainname) e de IPC (kernel.msg*/shm*), que
  pertencem ao namespace e somem com ele.

Uso (como root):
  python3 -I sysctl_teste.py tudo SYSCTL_C SYSCTL_RUST [semente] [n_aleatorios]
"""
import json, os, random, subprocess, sys, shutil, tempfile

AQUI = os.path.dirname(os.path.abspath(__file__))
W = None  # pasta de trabalho


# ---------------------------------------------------------------- árvore falsa de /proc/sys
def arvore(base):
    def f(rel, data, mode=0o644):
        p = os.path.join(base, rel)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, 'wb') as fh:
            fh.write(data if isinstance(data, bytes) else data.encode())
        os.chmod(p, mode)
    f('kernel/hostname', 'fakehost\n')
    f('kernel/domainname', '(none)\n')
    f('kernel/ostype', 'Linux\n', 0o444)
    f('kernel/printk', '4\t4\t1\t7\n')
    f('kernel/random/uuid', 'c0ffee00-1111-2222-3333-444455556666\n', 0o444)
    f('kernel/random/entropy_avail', '256\n', 0o444)
    f('kernel/msgmax', '8192\n')
    f('kernel/stat_refresh', '1\n')
    for i in ['all', 'default', 'lo', 'eth0', 'eth0.100', 'wl p', 'x..y']:
        for k, v in [('forwarding', '0'), ('rp_filter', '2'), ('accept_redirects', '1')]:
            f('net/ipv4/conf/%s/%s' % (i, k), v + '\n')
    f('net/ipv4/ip_forward', '0\n')
    f('net/ipv4/tcp_rmem', '4096\t131072\t6291456\n')
    for i in ['default', 'eth0']:
        for k in ['base_reachable_time', 'base_reachable_time_ms', 'retrans_time', 'retrans_time_ms']:
            f('net/ipv6/neigh/%s/%s' % (i, k), '30\n')
    f('net/core/somaxconn', '4096\n')
    f('vm/stat_refresh', '0\n')
    f('vm/swappiness', '60\n')
    f('vm/compact_memory', '', 0o200)
    f('vm/drop_caches', '0\n', 0o200)
    f('dev/cdrom/info', 'CD-ROM information, Id: cdrom.c 3.20 2003/12/17\n\ndrive name:\t\tsr0\ndrive speed:\t\t1\n\n')
    f('dev/x/noeol', 'abc')
    f('dev/x/empty', '')
    f('dev/x/nul', b'a\x00b\nsegunda\n')
    f('dev/x/nul2', b'linha\n\x00escondido\nfim')
    f('dev/x/blank', '\n')
    f('dev/x/multi', 'a\nb\nc\n')
    f('dev/x/big', ''.join('linha %05d com texto\n' % i for i in range(600)))
    f('dev/x/huge', 'z' * 20000 + '\n')
    f('dev/x/exato', 'q' * 8191 + '\n')
    f('dev/x/zero', '0\n', 0o000)
    f('dev/x/secret', 's3\n', 0o600)
    f('dev/x/tab', '1\t2\t3\n')
    f('dev/x/utf', 'ação ü\n')
    f('dev/x/alto', b'\xff\xfe\x80\n')
    f('dev/x/sp', '  lead and trail  \n')
    f('dev/x/dot..x', 'dd\n')
    f('dev/x/x.', 'xd\n')
    f('dev/x/.hidden', 'h\n')
    f('dev/x/a=b', 'igual\n')
    f('dev/x/crlf', 'win\r\n')
    os.makedirs(os.path.join(base, 'dev/vazio'), exist_ok=True)
    os.makedirs(os.path.join(base, 'dev/fechado'), exist_ok=True)
    f('dev/fechado/dentro', '1\n')
    os.chmod(os.path.join(base, 'dev/fechado'), 0o700)
    os.symlink('/etc/hostname', os.path.join(base, 'fs/fora') if os.path.isdir(os.path.join(base, 'fs')) else os.path.join(base, 'dev/x/fora'))
    os.symlink('../../kernel/ostype', os.path.join(base, 'dev/x/dentro'))
    os.symlink('/nao/existe', os.path.join(base, 'dev/x/quebrado'))
    f('fs/file-max', '9223372036854775807\n')
    f('abi/vsyscall32', '1\n')


# ---------------------------------------------------------------- arquivos de configuração
CONFS = {
    'c1.conf': b"""# comentario
; outro comentario

kernel.hostname = um-host
  net.ipv4.ip_forward=1
\tvm.swappiness\t=\t10\t
-nao.existe = 5
nao.existe2 = 5
kernel.ostype = MeuOS
net.ipv4.conf.*.rp_filter = 1
-net.ipv4.conf.lo.rp_filter
net.ipv4.conf.eth0.rp_filter = 0
net.ipv4.conf.eth0/100.forwarding = 1
kernel/domainname = barra
linha invalida
x
-dev.x.secret = 9
dev.vazio = 1
net.ipv4.tcp_rmem = 4096 87380 6291456
""",
    'c2.conf': b"net.core.somaxconn = 1024\r\nkernel.printk = 3 4 1 3\nvm.swappiness = 20 \n-net.ipv4.conf.*.accept_redirects\nnet.ipv4.conf.*.accept_redirects = 0\nkernel.hostname = semfim",
    'c3.conf': b"dev.x.nul = a\x00b\n=  \n = 3\n-=4\n--kernel.domainname = duplo\nkernel..hostname = rep\nkernel.hostname==2\nkernel.hostname = " + b"v" * 5000 + b"\n" + b"#" * 3 + b"\n",
    'c4.conf': b"net.ipv4.conf.*.forwarding = 1\n-net.ipv4.conf.eth*.forwarding\nnet.ipv4.conf.[ae]*.accept_redirects = 7\nnet.ipv4.conf.?ll.rp_filter = 5\nnet.ipv6.neigh.*.retrans_time = 9\n",
    'c5.conf': b"kernel.ostype = ro\nvm.compact_memory = 1\nvm.drop_caches = 3\ndev.x = diretorio\nnet.ipv4 = dir2\ndev.x.fora = escapa\ndev.x.dentro = link\n",
    'vazio.conf': b"",
    'so_comentarios.conf': b"# a\n# b\n;c\n",
}
STDIN = b"kernel.domainname = do-stdin\nnet.ipv4.ip_forward = 2\n"

SISTEMA = {
    '/etc/sysctl.d': {'10-a.conf': b"kernel.hostname = etc-10\n", '99-z.conf': b"vm.swappiness = 99\n-net.ipv4.conf.*.forwarding = 1\n",
                      'README': b"nada\n", 'x.conf.bak': b"kernel.hostname = bak\n", '20-ruim.conf': b"isso nao vale\nnet.ipv4.ip_forward=1\n"},
    '/run/sysctl.d': {'10-a.conf': b"kernel.hostname = run-10-ignorado\n", '50-run.conf': b"kernel.domainname = do-run\n"},
    '/usr/local/lib/sysctl.d': {'30-l.conf': b"net.core.somaxconn = 30\n"},
    '/usr/lib/sysctl.d': {'50-pid.conf': b"kernel.msgmax = 4096\n", '05-first.conf': b"kernel.printk = 1 1 1 1\n", '.conf': b"vm.swappiness = 5\n"},
}
SYSCONF = b"# sysctl.conf\nnet.ipv4.ip_forward = 3\nkernel.ostype = nao\n"


def prepara_falso(tpl):
    """Dentro do unshare -m: tmpfs em /proc/sys e nas pastas do --system."""
    sh = []
    for d in ['/etc/sysctl.d', '/usr/lib/sysctl.d']:
        sh.append('mount -t tmpfs none %s' % d)
    sh.append('mount -t tmpfs none /run && mkdir /run/sysctl.d')
    sh.append('mount -t tmpfs none /usr/local/lib && mkdir /usr/local/lib/sysctl.d')
    subprocess.run(' && '.join(sh), shell=True, check=True)
    for d, fs in SISTEMA.items():
        for n, c in fs.items():
            with open(os.path.join(d, n), 'wb') as fh:
                fh.write(c)
    with open(os.path.join(tpl, '..', 'sysctl.conf'), 'wb') as fh:
        fh.write(SYSCONF)
    subprocess.run(['mount', '--bind', os.path.join(tpl, '..', 'sysctl.conf'), '/etc/sysctl.conf'], check=True)


def reseta_proc(tpl):
    subprocess.run('umount /proc/sys 2>/dev/null; mount -t tmpfs none /proc/sys && cp -a %s/. /proc/sys/' % tpl, shell=True, check=True)


def despeja(base):
    """Conteúdo de todos os arquivos da árvore (pra ver o que foi gravado)."""
    out = []
    for r, ds, fs in os.walk(base):
        ds.sort()
        for n in sorted(fs):
            p = os.path.join(r, n)
            if os.path.islink(p):
                continue
            try:
                with open(p, 'rb') as fh:
                    out.append('%s=%s' % (p[len(base):], fh.read()[:200].hex()))
            except OSError as e:
                out.append('%s:%s' % (p[len(base):], e.errno))
    return '\n'.join(out)


REAL_CHAVES = ['net.ipv4.ip_forward', 'net.ipv4.conf.all.forwarding', 'net.ipv4.conf.lo.forwarding',
               'net.ipv4.conf.all.rp_filter', 'net.ipv4.conf.lo.rp_filter', 'net.ipv4.conf.default.rp_filter',
               'net.core.somaxconn', 'net.ipv4.tcp_syncookies', 'net.ipv4.ping_group_range',
               'kernel.hostname', 'kernel.domainname', 'kernel.msgmax', 'kernel.msgmnb', 'kernel.shmmax',
               'kernel.shmall', 'kernel.sem', 'net.ipv4.ip_local_port_range', 'net.ipv6.conf.lo.disable_ipv6']


def roda1(binario, caso, falso, tpl):
    args, loc, modo, uid = caso['args'], caso['loc'], caso['modo'], caso.get('uid', 0)
    env = {'PATH': os.path.dirname(binario) + ':/usr/bin:/bin', 'LC_ALL': loc, 'HOME': W}
    binario = 'sysctl'  # mesmo argv[0] nos dois lados
    pre = None
    if uid:
        def pre():
            os.setgid(65534); os.setgroups([]); os.setuid(65534)
    est = os.path.join(W, 'estado')
    if falso:
        reseta_proc(tpl)
        cmd = [binario] + args
    else:
        # namespace novo por caso; no fim despeja as chaves (com o sysctl do sistema) num arquivo
        pre = None
        roda = ('setpriv --reuid=65534 --regid=65534 --clear-groups ' if uid else '') + '"$@"'
        cmd = ['unshare', '-n', '-u', '-i', 'sh', '-c',
               roda + '; r=$?; echo "rc=$r" > "$E"; /usr/sbin/sysctl -n ' + ' '.join(REAL_CHAVES) + ' >> "$E" 2>&1; exit $r',
               'x', binario] + args
        env['E'] = est
    res = {}
    kw = dict(input=STDIN, env=env, cwd=W, preexec_fn=pre, timeout=30)
    if modo == 'sep':
        p = subprocess.run(cmd, capture_output=True, **kw)
        res['out'], res['err'], res['rc'] = p.stdout.hex(), p.stderr.hex(), p.returncode
    elif modo == 'junto':
        p = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, **kw)
        res['out'], res['rc'] = p.stdout.hex(), p.returncode
    elif modo == 'full':
        with open('/dev/full', 'wb') as full:
            p = subprocess.run(cmd, stdout=full, stderr=subprocess.PIPE, **kw)
        res['err'], res['rc'] = p.stderr.hex(), p.returncode
    elif modo == 'fechado':
        def pre2():
            os.close(1)
            if pre:
                pre()
        kw['preexec_fn'] = pre2
        p = subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, **kw)
        res['err'], res['rc'] = p.stderr.hex(), p.returncode
    elif modo == 'pipe1':
        # pipe já sem leitor: a primeira escrita dá EPIPE; o C morre de SIGPIPE (rc -13)
        r, w = os.pipe()
        os.close(r)
        p = subprocess.run(cmd, stdout=w, stderr=subprocess.PIPE, **kw)
        os.close(w)
        res['err'], res['rc'] = p.stderr.hex(), p.returncode
    if not falso:
        res['estado'] = open(est, errors='replace').read()
        return res
    res['estado'] = despeja('/proc/sys')
    return res


def runner(binario, casos_f, saida_f, falso):
    global W
    tpl = os.path.join(W, 'tpl')
    if falso:
        prepara_falso(tpl)
    casos = json.load(open(casos_f))
    res = [roda1(binario, c, falso, tpl) for c in casos]
    json.dump(res, open(saida_f, 'w'))


# ---------------------------------------------------------------- casos
CHAVES_F = ['kernel.hostname', 'kernel/hostname', 'kernel', 'kernel.random', 'net.ipv4.conf.eth0/100.forwarding',
            'net/ipv4/conf/eth0.100/forwarding', 'net.ipv4.conf.eth0.100.forwarding', 'net.ipv4.conf.wl p.rp_filter',
            'net.ipv4.conf', 'dev.cdrom.info', 'dev.x.noeol', 'dev.x.empty', 'dev.x.nul', 'dev.x.nul2', 'dev.x.blank',
            'dev.x.multi', 'dev.x.big', 'dev.x.huge', 'dev.x.exato', 'dev.x.zero', 'dev.x.secret', 'dev.x.tab',
            'dev.x.utf', 'dev.x.alto', 'dev.x.sp', 'dev.x.dot..x', 'dev.x.x.', 'dev.x..hidden', 'dev.x', 'dev', 'dev.vazio',
            'dev.fechado', 'dev.fechado.dentro', 'dev.x.fora', 'dev.x.dentro', 'dev.x.quebrado', 'vm.compact_memory', 'vm.drop_caches',
            'vm.stat_refresh', 'kernel.stat_refresh', 'nao.existe', 'nao', '', '.', '..', '/', 'kernel.', '.kernel', 'kernel..hostname',
            'kernel//hostname', '../../etc/passwd', 'net.ipv6.neigh', 'net.ipv6.neigh.eth0.retrans_time', 'kernel.hostname/',
            'dev.x.crlf', 'fs', 'abi', 'net.ipv4.conf.x..y.forwarding', 'dev/x/a=b', 'kernel.ostype']
ATRIB = ['kernel.hostname=novo', 'kernel.hostname = espaco', '-kernel.hostname=ign', 'kernel.ostype=ro', '-kernel.ostype=ro',
         'nao.existe=1', '-nao.existe=1', 'dev.x=dir', 'kernel.hostname=', 'kernel.hostname==x', '=x', '-=x', 'k=v',
         'net.ipv4.conf.*.forwarding=1', 'net/ipv4/ip_forward=5', 'net.ipv4.conf.eth0/100.rp_filter=0', '#kernel.hostname=x',
         ';x=1', 'kernel..hostname=r', 'dev.x.fora=x', 'dev.x.dentro=x', 'vm.compact_memory=1', 'kernel.domainname=a b  c',
         'kernel.hostname=ação', 'dev.x.secret=1', '--kernel.hostname=2', ' kernel.hostname=lead', 'dev.x.zero=7']
OPCOES = ['-a', '-A', '-X', '-n', '-N', '-b', '-e', '-q', '-w', '--deprecated', '--dry-run', '-o', '-x', '--all', '--values',
          '--names', '--binary', '--ignore', '--quiet', '--write', '-bn', '-ne', '-Ne', '-qw', '-nq', '--dry', '--depr', '--va']
PATS = ['host', '^kernel', 'forwarding$', 'eth0\\.100', 'ação', '.', '[', 'x|y', '^net\\.ipv4\\.conf\\.(all|lo)\\.', '= *1']
LOADS = ['c1.conf', 'c2.conf', 'c3.conf', 'c4.conf', 'c5.conf', 'vazio.conf', 'so_comentarios.conf', 'c*.conf', '{c1,c4}.conf',
         'nao.conf', 'd', '-', '~/c2.conf', 'c[12].conf', '/dev/null']


def casos_fixos():
    L = []
    for a in [[], ['-h'], ['-d'], ['--help'], ['-V'], ['--version'], ['-Z'], ['--bogus'], ['--d'], ['-r'], ['--pattern'], ['-a', '-Z', '-V'],
              ['-h', '-V'], ['-V', '-h'], ['-N', '-q', 'kernel.hostname'], ['-q', '-N'], ['-n'], ['-w'], ['--'], ['--', '-a'],
              ['-a', 'kernel.hostname'], ['-aN'], ['-an'], ['-ab'], ['-a', '--deprecated'], ['-ae'], ['-a', '-r', 'eth'], ['-aNr', 'x'],
              ['-p'], ['-f'], ['--load'], ['--system'], ['--system', '-q'], ['--system', 'kernel.hostname'], ['--system', '-N'],
              ['--system', '--dry-run'], ['--system', '-n'], ['--system', '-r', 'host'], ['-p', '--system'], ['--system', 'a=b'],
              ['-pc1.conf'], ['-p', 'c1.conf'], ['--load=c1.conf'], ['--load', 'c1.conf'], ['-p', 'c1.conf', 'c2.conf'],
              ['-pc1.conf', 'c2.conf'], ['-p', '-', '-'], ['-p-'], ['-p', 'c*.conf'], ['-q', '-p', 'c1.conf'], ['-N', '-p', 'c1.conf'],
              ['-n', '-p', 'c1.conf'], ['-b', '-p', 'c1.conf'], ['--dry-run', '-p', 'c1.conf'], ['-e', '-p', 'c1.conf'],
              ['-p', 'c4.conf'], ['-p', 'c5.conf'], ['-p', 'c3.conf'], ['-p', 'nao.conf', 'c1.conf'], ['-p', 'c1.conf', 'nao.conf'],
              ['-r', 'host', '-p', 'c1.conf'], ['-r', '^-', '-p', 'c1.conf'], ['-w', 'kernel.hostname'], ['-w', '-kernel.hostname'],
              ['-w', 'kernel.hostname=a', 'kernel.domainname=b'], ['-w', 'x'], ['-w', '#x'], ['kernel.hostname=a', 'kernel.ostype', 'nao.x'],
              ['nao.a', 'nao.b', 'nao.c'], ['-e', 'nao.a', 'nao.b'], ['', '', ''], ['.', '.', '.'], ['-N', 'kernel', 'net'],
              ['-b', 'kernel.hostname', 'kernel.ostype'], ['-n', 'dev.cdrom.info'], ['-b', 'dev.cdrom.info'], ['-N', 'dev.x.secret'],
              ['-q', 'kernel.hostname=q'], ['-qn', 'kernel.hostname=q'], ['-qN', 'kernel.hostname'], ['-N', 'kernel.hostname=n'],
              ['--dry-run', 'kernel.hostname=dry'], ['--dry-run', '-q', 'kernel.ostype=dry'], ['--dry-run', '-N', 'nao.x=1'],
              ['-e', 'nao.x=1'], ['-r', 'host', 'kernel.hostname=x', 'kernel.domainname=y'], ['-r', 'host', 'kernel'],
              ['-o', '-x', 'kernel.hostname'], ['-A'], ['-X'], ['-p', 'd'], ['-p', '/dev/null'], ['-p', '~/c2.conf'],
              ['-p', '{c1,c4}.conf'], ['-p', 'c[12].conf'], ['-p', '/etc/sysctl.d/*.conf']]:
            L.append(a)
    for k in CHAVES_F:
        for o in [[], ['-n'], ['-N'], ['-b'], ['-e'], ['--deprecated'], ['-r', 'x']]:
            L.append(o + [k])
    for a in ATRIB:
        for o in [[], ['-w'], ['-q'], ['-n'], ['-N'], ['-e'], ['--dry-run'], ['-b']]:
            L.append(o + [a])
    for p in LOADS:
        for o in [['-p'], ['-q', '-p'], ['-N', '-p'], ['--dry-run', '-p'], ['-e', '-p'], ['-r', 'ip', '-p']]:
            L.append(o + [p])
    return L


def casos_aleat(n, rnd):
    L = []
    for _ in range(n):
        a = []
        for _ in range(rnd.randint(1, 5)):
            t = rnd.random()
            if t < 0.3:
                a.append(rnd.choice(OPCOES))
            elif t < 0.5:
                a.append(rnd.choice(CHAVES_F))
            elif t < 0.65:
                a.append(rnd.choice(ATRIB))
            elif t < 0.75:
                a += ['-r', rnd.choice(PATS)]
            elif t < 0.85:
                a += [rnd.choice(['-p', '-f', '--load']), rnd.choice(LOADS)]
            elif t < 0.9:
                a.append('-p' + rnd.choice(LOADS))
            elif t < 0.95:
                a.append('--system')
            else:
                a.append(rnd.choice(['-a', '-V', '-h', '-Q', '--x', '--sys', '--names=1', '--pattern=host']))
        L.append(a)
    return L


REAL = [
    ['net.ipv4.ip_forward'], ['-w', 'net.ipv4.ip_forward=1'], ['net.ipv4.ip_forward=1', 'net.ipv4.conf.all.forwarding'],
    ['net.ipv4.ip_forward=abc'], ['net.ipv4.ip_forward=7'], ['-e', 'net.ipv4.ip_forward=x'], ['-q', 'net.ipv4.ip_forward=1'],
    ['net.core.somaxconn=1024'], ['net.core.somaxconn=-5'], ['net.core.somaxconn=99999999999999'],
    ['net.ipv4.ip_local_port_range=2000 3000'], ['net.ipv4.ip_local_port_range=3000 2000'], ['net.ipv4.ping_group_range=0 0'],
    ['kernel.hostname=nula-teste'], ['kernel.hostname=' + 'h' * 64], ['kernel.hostname=' + 'h' * 65], ['kernel.domainname=dom'],
    ['kernel.hostname='], ['kernel.msgmax=65536'], ['kernel.msgmax=abc'], ['kernel.msgmax=-1'], ['kernel.msgmnb=1,2'],
    ['kernel.shmmax=1048576'], ['kernel.shmall=12345'], ['kernel.sem=250 32000 32 128'], ['kernel.sem=1 2'],
    ['kernel.sem=' + ','.join(['1'] * 2000)], ['kernel.hostname=' + ','.join(['a'] * 3000)],
    ['kernel.ostype=x'], ['fs.file-nr=1'], ['kernel.random.uuid=x'], ['net.ipv4.conf.lo.forwarding=1', 'net.ipv4.conf.lo.rp_filter=2'],
    ['net.ipv6.conf.all.stable_secret'], ['-n', 'net.ipv6.conf.lo.stable_secret'], ['-e', 'net.ipv6.conf.all.stable_secret'],
    ['net.ipv6.conf.lo.stable_secret=zz'], ['net.ipv4.conf.lo'], ['-N', 'net.ipv4.conf.lo'], ['-n', 'kernel.hostname', 'kernel.ostype'],
    ['kernel.hostname', 'kernel.domainname'], ['-b', 'kernel.sem'], ['vm.compact_memory'], ['-N', 'vm.compact_memory'],
    ['vm.drop_caches'], ['net.ipv4.route.flush'], ['net.ipv4.route'], ['-a', '-r', '^net\\.ipv4\\.conf\\.lo\\.'],
    ['-aN', '-r', 'conf\\.lo'], ['kernel.hostname=x', 'net.ipv4.ip_forward=1', 'kernel.msgmax=100'], ['--dry-run', 'net.ipv4.ip_forward=1'],
    ['net.ipv4.conf.lo.forwarding=1', 'net.ipv4.conf.lo/forwarding'], ['user.max_net_namespaces'], ['net.ipv4.tcp_congestion_control=nao'],
    ['net.ipv4.tcp_congestion_control=cubic'], ['net.ipv4.ip_forward=1\n2'], ['net.ipv4.ip_forward= 1 '],
]
REAL_NOBODY = [['kernel.hostname=x'], ['-kernel.hostname=x'], ['net.ipv4.ip_forward=1'], ['kernel.hostname'], ['kernel.ostype=a'],
               ['-e', 'kernel.hostname=x'], ['-q', 'kernel.hostname=x'], ['net.ipv6.conf.all.stable_secret'], ['kernel.msgmax=5'],
               ['fs.protected_regular'], ['kernel.cad_pid'], ['-N', 'kernel.cad_pid'], ['kernel.usermodehelper.bset'],
               ['net.ipv4.conf.lo'], ['-w', 'kernel.hostname'], ['dev.tty'], ['vm.mmap_min_addr']]
REAL_LEITURA = [['kernel.ostype'], ['-n', 'kernel.osrelease'], ['kernel'], ['-N', 'vm'], ['-a', '-r', 'vm\\.'], ['-aN'],
                ['-ab', '-r', '^kernel\\.(ostype|osrelease)$'], ['-a', '--deprecated', '-r', 'neigh.lo'], ['-a', '-r', 'neigh.lo'],
                ['-n', 'net.ipv4.tcp_rmem'], ['dev.cdrom'], ['fs.binfmt_misc'], ['-N', 'fs.binfmt_misc'], ['kernel.random.boot_id'],
                ['-e', 'kernel.nao_tem'], ['kernel.nao_tem'], ['net.ipv4.conf.lo.forwarding', 'net/ipv4/conf/lo/forwarding'],
                ['-N', 'net.ipv6.neigh.lo'], ['-N', '--deprecated', 'net.ipv6.neigh.lo'], ['vm.stat_refresh'], ['-N', 'vm.stat_refresh']]


def gera(semente, n):
    rnd = random.Random(semente)
    fixos = casos_fixos()
    aleat = casos_aleat(n, rnd)
    casos = []
    for a in fixos + aleat:
        for loc in ['C', 'C.UTF-8']:
            casos.append({'args': a, 'loc': loc, 'modo': 'sep'})
        casos.append({'args': a, 'loc': 'C', 'modo': 'junto'})
    for a in fixos[:120]:
        casos.append({'args': a, 'loc': 'C', 'modo': 'full'})
        casos.append({'args': a, 'loc': 'C', 'modo': 'fechado'})
    for a in [['dev.x.big'], ['-p', 'c1.conf'], ['kernel.hostname'], ['dev.x.huge', 'dev.x.big'], ['-a'], ['-N', 'dev']]:
        casos.append({'args': a, 'loc': 'C', 'modo': 'pipe1'})
        casos.append({'args': a, 'loc': 'C', 'modo': 'full'})
        casos.append({'args': a, 'loc': 'C', 'modo': 'fechado'})
    # como nobody: chaves 0600 e gravação negada (EACCES no open)
    for a in [['dev.x.secret'], ['-e', 'dev.x.secret'], ['-n', 'dev.x.secret'], ['dev.fechado'], ['dev'], ['-a'], ['kernel.hostname=x'],
              ['-kernel.hostname=x'], ['-p', 'c1.conf'], ['-e', '-p', 'c1.conf'], ['--system'], ['-q', '--system'], ['dev.fechado.dentro'],
              ['-N', 'dev.fechado.dentro'], ['kernel.ostype=x'], ['dev.x.zero'], ['-N', 'dev.x']]:
        casos.append({'args': a, 'loc': 'C', 'modo': 'sep', 'uid': 65534})
        casos.append({'args': a, 'loc': 'C', 'modo': 'junto', 'uid': 65534})
    reais = []
    for a in REAL + REAL_LEITURA:
        for loc in ['C', 'C.UTF-8']:
            reais.append({'args': a, 'loc': loc, 'modo': 'sep'})
        reais.append({'args': a, 'loc': 'C', 'modo': 'junto'})
    for a in REAL_NOBODY:
        reais.append({'args': a, 'loc': 'C', 'modo': 'sep', 'uid': 65534})
    return casos, reais


VOLATEIS = [b'fs.dentry-state', b'fs.file-nr', b'fs.inode-nr', b'fs.inode-state', b'kernel.ns_last_pid', b'kernel.random.uuid',
            b'kernel.random.entropy_avail', b'fs.quota.', b'kernel.pty.nr', b'fs.aio-nr', b'vm.nr_', b'kernel.tainted']


def mascara(hexs):
    b = bytes.fromhex(hexs)
    return b'\n'.join(l for l in b.split(b'\n') if not any(l.startswith(v) for v in VOLATEIS)).hex()


def tudo(c, r, semente=1, n=1500):
    global W
    W = tempfile.mkdtemp(prefix='procps-sysctl-', dir='/tmp')
    os.chmod(W, 0o755)
    for nome, conteudo in CONFS.items():
        with open(os.path.join(W, nome), 'wb') as fh:
            fh.write(conteudo)
    os.makedirs(os.path.join(W, 'd'))
    arvore(os.path.join(W, 'tpl'))
    for lado, b in [('c', c), ('r', r)]:
        os.makedirs(os.path.join(W, lado))
        os.symlink(os.path.abspath(b), os.path.join(W, lado, 'sysctl'))
    casos, reais = gera(semente, n)
    json.dump(casos, open(os.path.join(W, 'casos.json'), 'w'))
    json.dump(reais, open(os.path.join(W, 'reais.json'), 'w'))
    me = os.path.abspath(__file__)
    for lado in ['c', 'r']:
        subprocess.run(['unshare', '-m', 'python3', '-I', me, 'runner', W, os.path.join(W, lado, 'sysctl'),
                        os.path.join(W, 'casos.json'), os.path.join(W, lado + '.json'), 'falso'], check=True)
        subprocess.run(['python3', '-I', me, 'runner', W, os.path.join(W, lado, 'sysctl'),
                        os.path.join(W, 'reais.json'), os.path.join(W, lado + '-real.json'), 'real'], check=True)
    tot = ok = 0
    for nome, cs in [('', casos), ('-real', reais)]:
        a = json.load(open(os.path.join(W, 'c' + nome + '.json')))
        b = json.load(open(os.path.join(W, 'r' + nome + '.json')))
        for caso, x, y in zip(cs, a, b):
            if nome and 'out' in x:
                x['out'], y['out'] = mascara(x['out']), mascara(y['out'])
            tot += 1
            if x == y:
                ok += 1
            elif caso['args'] in (['-V'], ['--version']) or any(t in ('-V', '--version') for t in caso['args']):
                if x.get('rc') == y.get('rc') and x.get('err') == y.get('err'):
                    ok += 1
                else:
                    print('DIFERE', json.dumps(caso, ensure_ascii=False))
            else:
                print('DIFERE', json.dumps(caso, ensure_ascii=False))
                for k in x:
                    if x[k] != y.get(k):
                        xv, yv = x[k], y.get(k)
                        if isinstance(xv, str) and k != 'estado':
                            try:
                                xv, yv = bytes.fromhex(xv), bytes.fromhex(yv)
                            except ValueError:
                                pass
                        print('  ', k, 'C:', repr(xv)[:600])
                        print('  ', k, 'R:', repr(yv)[:600])
    print('sysctl: iguais=%d de %d' % (ok, tot))
    shutil.rmtree(W, ignore_errors=True)


if __name__ == '__main__':
    if sys.argv[1] == 'runner':
        W = sys.argv[2]
        runner(sys.argv[3], sys.argv[4], sys.argv[5], sys.argv[6] == 'falso')
    else:
        tudo(sys.argv[2], sys.argv[3], int(sys.argv[4]) if len(sys.argv) > 4 else 1, int(sys.argv[5]) if len(sys.argv) > 5 else 1500)
