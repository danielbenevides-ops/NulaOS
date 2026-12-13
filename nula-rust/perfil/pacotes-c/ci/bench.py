#!/usr/bin/env python3
"""Bench do perfil C Nula: mesma máquina, variantes intercaladas, mediana de N repetições.
Uso: bench.py <pacote> <pasta com uma raiz por variante> <saida> <reps> <pasta de dados>"""
import hashlib, json, os, re, shutil, statistics, struct, subprocess, sys, time

PKG, RAIZES, SAIDA, REPS, DADOS = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4]), sys.argv[5]
os.makedirs(DADOS, exist_ok=True)
cpu = open(os.path.join(SAIDA, 'cpu.txt')).read()
zen2 = 'znver2 roda aqui: 1' in cpu
v3 = 'x86-64-v3 roda aqui: 1' in cpu
ordem = ['padrao', 'gcc-base-pgo', 'clang-base-pgo', 'gcc-v3', 'gcc-v3-pgo', 'clang-v3', 'clang-v3-pgo', 'clang-znver2-pgo', 'clang-znver2']
VARS = []
for v in ordem:
    if not os.path.isdir(os.path.join(RAIZES, v, 'usr')):
        continue
    if 'znver2' in v and not zen2:
        continue
    if ('v3' in v or 'znver2' in v) and not v3:
        continue
    VARS.append(v)
print('variantes medidas:', VARS, flush=True)
PIN = ['taskset', '-c', '1'] if shutil.which('taskset') and os.cpu_count() > 1 else []

def env(v):
    e = dict(os.environ)
    e['LD_LIBRARY_PATH'] = os.path.join(RAIZES, v, 'usr/lib')
    e['OPENSSL_CONF'] = '/dev/null'
    e['LC_ALL'] = 'C'
    return e

def binp(v, nome):
    return os.path.join(RAIZES, v, 'usr/bin', nome)

def roda(v, cmd, entrada=None, saida=subprocess.DEVNULL):
    t = time.perf_counter()
    r = subprocess.run(PIN + cmd, env=env(v), stdin=entrada, stdout=saida, stderr=subprocess.PIPE)
    dt = time.perf_counter() - t
    if r.returncode != 0:
        raise RuntimeError(f'{v}: {cmd} rc={r.returncode} {r.stderr[-300:]!r}')
    return dt

def saida_de(v, cmd, entrada=None):
    r = subprocess.run(PIN + cmd, env=env(v), stdin=entrada, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    return r.returncode, r.stdout

def sha(b):
    return hashlib.sha256(b).hexdigest()[:16]

def comentario_elf(caminho):
    """Lê a seção .comment (quem compilou) sem depender do readelf."""
    try:
        d = open(caminho, 'rb').read()
        shoff, = struct.unpack_from('<Q', d, 0x28)
        shentsize, shnum, shstrndx = struct.unpack_from('<HHH', d, 0x3A)
        secs = [struct.unpack_from('<IIQQQQIIQQ', d, shoff + i * shentsize) for i in range(shnum)]
        strtab = secs[shstrndx]
        for s in secs:
            n = d[strtab[4] + s[0]:].split(b'\0', 1)[0]
            if n == b'.comment':
                txt = d[s[4]:s[4] + s[5]].split(b'\0')
                return ' | '.join(sorted({t.decode(errors='replace') for t in txt if t}))
    except Exception as e:
        return f'? ({e})'
    return ''

# ---------- dados fixos (diferentes do treino do PGO) ----------
corpus = os.path.join(DADOS, 'corpus.tar')
if not os.path.exists(corpus):
    with open(corpus, 'wb') as f:
        p = subprocess.Popen('tar -cf - /usr/lib /usr/share /usr/include 2>/dev/null', shell=True, stdout=subprocess.PIPE)
        restam = 150 * 1024 * 1024
        while restam > 0:
            b = p.stdout.read(min(restam, 1 << 20))
            if not b:
                break
            f.write(b); restam -= len(b)
        p.kill()
def fatia(mb):
    c = os.path.join(DADOS, f'corpus{mb}')
    if not os.path.exists(c):
        with open(corpus, 'rb') as a, open(c, 'wb') as b:
            b.write(a.read(mb * 1024 * 1024))
    return c
print('corpus:', os.path.getsize(corpus), 'bytes', flush=True)

# metricas[nome] = (unidade, maior_melhor, funcao(v) -> valor)
metricas = {}
checagem = {}

if PKG == 'zstd':
    def zb(v, nivel, arq, i):
        rc, out = saida_de(v, [binp(v, 'zstd'), f'-b{nivel}', f'-i{i}', arq])
        txt = out.decode(errors='replace').replace('\r', '\n')
        nums = re.findall(r'([\d.]+)\s*MB/s', txt)
        if rc != 0 or len(nums) < 2:
            raise RuntimeError(f'zstd -b falhou: {txt[-300:]}')
        return float(nums[-2]), float(nums[-1])
    # comp e decomp saem da mesma chamada; pra não rodar 2x, memoriza por rodada
    ult = {}
    def zpar(nivel, arq, i, qual):
        def f(v):
            k = (v, nivel)
            if qual == 0 or k not in ult:
                ult[k] = zb(v, nivel, arq, i)
            r = ult[k][qual]
            if qual == 1:
                ult.pop(k, None)
            return r
        return f
    for n in (1, 3, 9):
        metricas[f'zstd -{n} compressão'] = ('MB/s', True, zpar(n, corpus, 2, 0))
        metricas[f'zstd -{n} descompressão'] = ('MB/s', True, zpar(n, corpus, 2, 1))
    c16 = fatia(16)
    metricas['zstd -19 compressão (16 MB)'] = ('MB/s', True, zpar(19, c16, 1, 0))
    metricas['zstd -19 descompressão (16 MB)'] = ('MB/s', True, zpar(19, c16, 1, 1))
    for v in VARS:
        rc, z = saida_de(v, [binp(v, 'zstd'), '-q', '-T1', '-3', '-c', c16])
        tmp = os.path.join(DADOS, f'z-{v}.zst'); open(tmp, 'wb').write(z)
        rc2, d = saida_de(VARS[0], [binp(VARS[0], 'zstd'), '-q', '-d', '-c', tmp])
        checagem[v] = {'saida_zst': sha(z), 'ida_e_volta_ok': rc == 0 and rc2 == 0 and d == open(c16, 'rb').read()}

elif PKG == 'xz':
    c20, c60 = fatia(20), fatia(40)
    cx = os.path.join(DADOS, 'corpus.tar.xz')
    if not os.path.exists(cx):
        subprocess.run(f'xz -T0 -6 -c {corpus} > {cx}', shell=True, check=True)
    metricas['xz -6 compressão (20 MB), tempo'] = ('s', False, lambda v: roda(v, [binp(v, 'xz'), '-T1', '-6', '-c', c20]))
    metricas['xz -1 compressão (40 MB), tempo'] = ('s', False, lambda v: roda(v, [binp(v, 'xz'), '-T1', '-1', '-c', c60]))
    metricas['xz descompressão (150 MB), tempo'] = ('s', False, lambda v: roda(v, [binp(v, 'xz'), '-T1', '-d', '-c', cx]))
    for v in VARS:
        rc, z = saida_de(v, [binp(v, 'xz'), '-T1', '-6', '-c', c20])
        tmp = os.path.join(DADOS, f'x-{v}.xz'); open(tmp, 'wb').write(z)
        rc2, d = saida_de(VARS[0], [binp(VARS[0], 'xz'), '-d', '-c', tmp])
        checagem[v] = {'saida_xz': sha(z), 'ida_e_volta_ok': rc == 0 and rc2 == 0 and d == open(c20, 'rb').read()}

elif PKG == 'bash':
    scripts = {
        'bash aritmética (laço 400k)': 's=0; for ((i=0;i<400000;i++)); do if (( i % 3 == 0 )); then ((s+=i*2)); else ((s^=i)); fi; done; echo $s',
        'bash strings (60k)': 's=""; for ((i=0;i<60000;i++)); do s+="${i: -1}"; done; t=${s//7/x}; u=${t^^}; c=0; for ((i=0;i<${#u};i+=97)); do [[ ${u:i:3} == *X* ]] && ((c++)); done; echo ${#s} $c',
        'bash arrays e funções (100k)': 'declare -A h; a=(); f(){ h[$1]=$(( ${h[$1]:-0} + $2 )); }; for ((i=0;i<100000;i++)); do f k$((i%1013)) $i; a[i%5000]=$i; done; n=0; for k in "${!h[@]}"; do ((n+=h[$k]%7)); done; echo $n ${#a[@]}',
        'bash recursão (fib 21)': 'r=0; fib(){ local n=$1; if ((n<2)); then ((r+=n)); return; fi; fib $((n-1)); fib $((n-2)); }; fib 21; echo $r',
    }
    for nome, sc in scripts.items():
        metricas[nome + ', tempo'] = ('s', False, (lambda sc: lambda v: roda(v, [binp(v, 'bash'), '--norc', '--noprofile', '-c', sc]))(sc))
    for v in VARS:
        outs = []
        for sc in scripts.values():
            rc, o = saida_de(v, [binp(v, 'bash'), '--norc', '--noprofile', '-c', sc]); outs.append(o)
        checagem[v] = {'saidas': sha(b''.join(outs))}

elif PKG == 'openssl':
    def speed(v, args):
        rc, out = saida_de(v, [binp(v, 'openssl'), 'speed', '-mr', '-seconds', '1'] + args)
        txt = out.decode(errors='replace')
        res = {}
        for l in txt.splitlines():
            if l.startswith('+F:'):
                p = l.split(':'); res[('sim', p[2])] = [float(x) for x in p[3:]]
            elif re.match(r'^\+F\d+:', l):
                p = l.split(':'); res[('asim', p[0])] = [float(x) for x in p[3:] if re.fullmatch(r'[\d.eE+-]+', x)]
        if rc != 0 or not res:
            raise RuntimeError(f'openssl speed {args} falhou: {txt[-300:]}')
        return res
    def sim(alg, nbytes):
        def f(v):
            r = speed(v, ['-bytes', str(nbytes), '-evp', alg])
            vals = [x for (k, n), x in r.items() if k == 'sim'][0]
            return vals[-1] / 1e6
        return f
    for alg in ('sha256', 'sha512', 'aes-256-gcm', 'chacha20-poly1305'):
        metricas[f'openssl {alg} 16 KB'] = ('MB/s', True, sim(alg, 16384))
        metricas[f'openssl {alg} 64 B'] = ('MB/s', True, sim(alg, 64))
    ultimo = {}
    def asim(alg, pos):
        def f(v):
            if pos == 0 or (v, alg) not in ultimo:
                r = speed(v, [alg])
                ultimo[(v, alg)] = [x for (k, n), x in r.items() if k == 'asim'][0]
            return ultimo[(v, alg)][pos]
        return f
    metricas['openssl rsa2048 assinatura'] = ('op/s', True, asim('rsa2048', 0))
    metricas['openssl rsa2048 verificação'] = ('op/s', True, asim('rsa2048', 1))
    metricas['openssl ecdsap256 assinatura'] = ('op/s', True, asim('ecdsap256', 0))
    metricas['openssl ecdsap256 verificação'] = ('op/s', True, asim('ecdsap256', 1))
    metricas['openssl ecdsap384 assinatura'] = ('op/s', True, asim('ecdsap384', 0))
    metricas['openssl ed25519 assinatura'] = ('op/s', True, asim('ed25519', 0))
    for v in VARS:
        rc, h = saida_de(v, [binp(v, 'openssl'), 'dgst', '-sha256', '-r', corpus])
        rc2, e = saida_de(v, [binp(v, 'openssl'), 'enc', '-chacha20', '-K', '00' * 32, '-iv', '00' * 16, '-in', fatia(16)])
        checagem[v] = {'sha256': h.split()[0].decode() if rc == 0 else f'rc={rc}', 'chacha20': sha(e)}

for v in VARS:
    alvo = {'zstd': 'usr/lib/libzstd.so.1', 'xz': 'usr/lib/liblzma.so.5', 'bash': 'usr/bin/bash', 'openssl': 'usr/lib/libcrypto.so.3'}[PKG]
    checagem.setdefault(v, {})['compilador'] = comentario_elf(os.path.realpath(os.path.join(RAIZES, v, alvo)))

# ---------- rodadas intercaladas ----------
brutos = {m: {v: [] for v in VARS} for m in metricas}
erros = {}
for rep in range(REPS):
    for m, (_, _, f) in metricas.items():
        for v in (VARS if rep % 2 == 0 else list(reversed(VARS))):
            try:
                brutos[m][v].append(f(v))
            except Exception as e:
                erros.setdefault(f'{m} / {v}', str(e)[:300])
    print(f'rodada {rep + 1}/{REPS} ok', flush=True)

res = {'pacote': PKG, 'cpu': cpu, 'reps': REPS, 'variantes': VARS, 'metricas': {}, 'checagem': checagem, 'erros': erros}
for m, (un, maior, _) in metricas.items():
    med = {v: (statistics.median(x) if x else None) for v, x in brutos[m].items()}
    res['metricas'][m] = {'unidade': un, 'maior_melhor': maior, 'mediana': med, 'brutos': brutos[m]}
json.dump(res, open(os.path.join(SAIDA, 'bench.json'), 'w'), indent=1, ensure_ascii=False)

# ---------- tabela ----------
def ganho(m, v):
    b, x = res['metricas'][m]['mediana'].get('padrao'), res['metricas'][m]['mediana'].get(v)
    if not b or not x:
        return None
    return (x / b - 1) * 100 if res['metricas'][m]['maior_melhor'] else (b / x - 1) * 100
linhas = [f'### {PKG}', '', f'CPU: {cpu.splitlines()[0].split(":")[-1].strip()} ({REPS} rodadas, mediana)', '',
          '| métrica | ' + ' | '.join(VARS) + ' |', '|---|' + '---:|' * len(VARS)]
for m in metricas:
    un = res['metricas'][m]['unidade']; cel = []
    for v in VARS:
        x = res['metricas'][m]['mediana'][v]
        if x is None:
            cel.append('—'); continue
        s = f'{x:.3f} {un}' if un == 's' else f'{x:,.1f} {un}'
        g = ganho(m, v)
        if v != 'padrao' and g is not None:
            s += f' ({g:+.1f}%)'
        cel.append(s)
    linhas.append(f'| {m} | ' + ' | '.join(cel) + ' |')
linhas += ['', 'checagem: ' + json.dumps(checagem, ensure_ascii=False)]
if erros:
    linhas += ['', 'erros: ' + json.dumps(erros, ensure_ascii=False)]
open(os.path.join(SAIDA, 'bench.md'), 'w').write('\n'.join(linhas) + '\n')
print('\n'.join(linhas))
