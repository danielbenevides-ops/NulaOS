#!/usr/bin/env python3
# Resume um .jsonl do rodar.sh: mediana (mín–máx) por init e cenário.
import json, sys, statistics as st
dados = {}
for l in open(sys.argv[1]):
    d = json.loads(l); r = d['res']
    if 'getty_ms' not in r: dados.setdefault((d['cenario'], d['init']), []).append(None); continue
    p1 = int(r['pid1_ms'])
    dados.setdefault((d['cenario'], d['init']), []).append({
        'kernel→PID1 (ms)': p1,
        'PID1→login (ms)': int(r['getty_ms']) - p1,
        'PID1→tudo de pé (ms)': int(r['todos_ms']) - p1,
        'login no relógio do host (s)': float(r['t_login_host']),
        'RAM do init, PSS (KB)': int(r['pss_init_kb']),
        'RAM usada no sistema (MB)': round(int(r['ram_usada_kb']) / 1024, 1),
    })
ordem = ['nulit', 'runit', 's6', 'finit', 'systemd']
for cen in sorted({c for c, _ in dados}):
    print(f"\n### Cenário {cen}\n")
    cols = list(next(x for x in dados[(cen, 'nulit')] if x).keys())
    print('| init | ' + ' | '.join(cols) + ' | boots ok |')
    print('|---' * (len(cols) + 2) + '|')
    for n in ordem:
        v = [x for x in dados.get((cen, n), []) if x]
        if not v: continue
        cel = []
        for c in cols:
            xs = [x[c] for x in v]
            m = st.median(xs)
            fmt = (lambda y: f"{y:.2f}") if isinstance(xs[0], float) else (lambda y: f"{y:.0f}" if float(y).is_integer() or isinstance(y, int) else f"{y:.1f}")
            cel.append(f"{fmt(m)} ({fmt(min(xs))}–{fmt(max(xs))})")
        print(f"| {n} | " + ' | '.join(cel) + f" | {len(v)}/{len(dados[(cen, n)])} |")
