#!/usr/bin/env python3
"""Junta os logs dos jobs do workflow nula-perfil-c (linhas RESUMO-BUILD/RESUMO-BENCH)
num JSON só. Uso: resumo.py saida.json job1.log job2.log ...
(os artefatos do run também têm tudo isso em bench.json/build.jsonl)"""
import json, re, sys
saida, logs = sys.argv[1], sys.argv[2:]
tudo = {}
for arq in logs:
    linhas = [re.sub(r'^\S+Z ', '', l.rstrip('\n')) for l in open(arq, errors='replace')]
    builds, bench = [], None
    modo = None
    for l in linhas:
        if l == '=== RESUMO-BUILD ===':
            modo = 'b'; continue
        if l == '=== RESUMO-BENCH ===':
            modo = 'j'; continue
        if modo == 'b':
            if l.startswith('{'):
                builds.append(json.loads(l))
            else:
                modo = None
        elif modo == 'j' and l.startswith('{'):
            bench = json.loads(l); modo = None
    if builds:
        tudo[builds[0]['pacote']] = {'builds': builds, 'bench': bench}
json.dump(tudo, open(saida, 'w'), indent=1, ensure_ascii=False)
print(', '.join(f'{k}: {len(v["builds"])} builds, bench={"sim" if v["bench"] else "não"}' for k, v in tudo.items()))
