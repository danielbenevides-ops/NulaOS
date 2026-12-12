#!/usr/bin/env python3
"""Junta os JSON da bateria em tabelas Markdown (mediana entre repetições)."""
import json, os, statistics as st, sys
D = os.path.dirname(os.path.abspath(__file__))
def med(v):
    v = [x for x in v if x is not None]
    return round(st.median(v), 2) if v else None
def carrega(n):
    p = os.path.join(D, n)
    return json.load(open(p)) if os.path.exists(p) else []
out = ['# Resultados (Ubuntu 24.04, kernel 6.18, 4 núcleos, 16 GB, sem swap; mediana das repetições)\n']
tuis = carrega('resultado-interativos.json') + carrega('resultado-tuis-aperto.json')
tuis = [r for r in tuis if 'tecla_mediana_ms' in r]
cons = carrega('resultado-consoles.json')
def tabela(titulo, rows, cols):
    out.append(f'\n## {titulo}\n')
    grupos = {}
    for r in rows: grupos.setdefault((r['cenario'], r['nome']), []).append(r)
    out.append('| cenário | programa | ' + ' | '.join(c[1] for c in cols) + ' |')
    out.append('|' + '---|' * (len(cols) + 2))
    for (cen, nome), rs in grupos.items():
        out.append(f'| {cen} | {nome} | ' + ' | '.join(str(med([r.get(c[0]) for r in rs])) for c in cols) + ' |')
tabela('Monitores: nula-top x top x htop', tuis, [('primeira_tela_ms', 'abrir (ms)'), ('rss_kib', 'RSS (KiB)'), ('pss_kib', 'PSS (KiB)'), ('tecla_mediana_ms', 'tecla mediana (ms)'), ('tecla_p95_ms', 'tecla p95 (ms)'), ('tecla_max_ms', 'tecla máx (ms)')])
tabela('Consoles: nula-sos x bash (comando ps)', cons, [('primeiro_prompt_ms', 'abrir (ms)'), ('rss_kib', 'RSS (KiB)'), ('pss_kib', 'PSS (KiB)'), ('comando_mediana_ms', 'ps mediana (ms)'), ('comando_p95_ms', 'ps p95 (ms)'), ('comando_max_ms', 'ps máx (ms)')])
oom = carrega('resultado-oom.json')
if oom:
    out.append('\n## Matador de OOM: nula-oom x earlyoom (limite 20% de RAM livre)\n')
    out.append('Reação = do primeiro instante abaixo de 20% até o comilão morrer e devolver a memória.\n')
    out.append('| carga | comilão (MiB/s) | matador | RSS (KiB) | PSS (KiB) | reação mediana (ms) | reação máx (ms) | escapou |')
    out.append('|---|---|---|---|---|---|---|---|')
    g = {}
    for r in oom: g.setdefault((r['carga'], str(r['taxa_mib_s']), r['matador']), []).append(r)
    for (c, t, m), rs in g.items():
        re = [r['reacao_ms'] for r in rs if r['reacao_ms'] is not None]
        out.append(f"| {c} | {t} | {m} | {med([r['rss_kib'] for r in rs])} | {med([r['pss_kib'] for r in rs])} | {med(re)} | {max(re) if re else None} | {sum(r['escapou'] for r in rs)}/{len(rs)} |")
def simples(titulo, nota, rows, chave, cols):
    if not rows: return
    out.append(f'\n## {titulo}\n')
    if nota: out.append(nota + '\n')
    out.append('| cenário | programa | ' + ' | '.join(c[1] for c in cols) + ' |')
    out.append('|' + '---|' * (len(cols) + 2))
    for r in rows:
        out.append(f"| {r['cenario']} | {r[chave]} | " + ' | '.join('—' if r.get(c[0]) is None else str(r.get(c[0])) for c in cols) + ' |')
simples('Tela de bloqueio: nula-trava x swaylock (sway sem tela, 5 repetições)',
        'Travar = até o `-f` voltar com a tela já travada. Destravar = quanto o processo ainda leva depois que o wtype termina de digitar a senha e o Enter (0 = já tinha saído). '
        'RAM sem framebuffer = PSS menos a imagem da tela (memória compartilhada com o compositor, igual pra todos). Travada = páginas presas na RAM (mlock).',
        carrega('resultado-trava.json'), 'travador',
        [('trava_ms', 'travar (ms)'), ('trava_ms_max', 'travar máx (ms)'), ('destrava_ms', 'destravar após Enter (ms)'), ('destrava_total_ms', 'digitar+destravar (ms)'),
         ('rss_kb', 'RSS (KiB)'), ('pss_sem_framebuffer_kb', 'PSS sem framebuffer (KiB)'), ('locked_kb', 'travada (KiB)')])
simples('Agente de senha: nula-senha x pkttyagent (pkexec /bin/true, 10 repetições)',
        'Janela = do pkexec começar até o pedido de senha aparecer (nula-senha: quadro mostrado pelo compositor; pkttyagent: "Password:" no terminal). '
        'Confirmar = do fim da digitação até o pkexec sair com sucesso (inclui o PAM do polkit, igual pra todos). '
        'No nula-senha o confirmar se divide em PAM (Enter até o ajudante dizer SUCCESS; é o hash da senha) e polkit (dali até o pkexec sair). '
        'Antes de dar sessão própria (autogroup) ao agente e ao ajudante, com CPU 8 o confirmar dava 142 ms (PAM 117 ms): o hash dividia a CPU com a carga da mesma sessão. '
        'O pkttyagent pergunta antes com qual usuário entrar; o nula-senha escolhe você sozinho. '
        'polkit-gnome parado: 16280 KiB RSS / 10043 KiB PSS (a janela GTK não abriu no sway sem tela, então ficou sem tempo).',
        carrega('resultado-senha.json'), 'agente',
        [('janela_ms', 'janela (ms)'), ('janela_ms_max', 'janela máx (ms)'), ('confirma_ms', 'confirmar (ms)'), ('confirma_ms_max', 'confirmar máx (ms)'), ('pam_ms', 'PAM (ms)'), ('polkit_ms', 'polkit (ms)'),
         ('rss_kb', 'RSS (KiB)'), ('pss_kb', 'PSS (KiB)'), ('falhas', 'falhas')])
simples('Atalhos globais: nula-atalhos x sxhkd (Super+Return, 50 vezes)',
        'Latência = da tecla injetada até o comando do atalho rodar (o comando grava o relógio). nula-atalhos lê eventos evdev de um FIFO (a VM não tem /dev/input) e roda o comando direto; '
        'sxhkd recebe do Xvfb via XTest e roda por `sh -c`. O sxhkd só funciona no X: no Wayland (niri) ele nem é opção.',
        carrega('resultado-atalhos.json'), 'daemon',
        [('lat_med_ms', 'mediana (ms)'), ('lat_p95_ms', 'p95 (ms)'), ('lat_max_ms', 'máx (ms)'), ('disparos', 'disparou'), ('rss_kb', 'RSS (KiB)'), ('pss_kb', 'PSS (KiB)')])
open(os.path.join(D, '..', 'RESULTADOS.md'), 'w').write('\n'.join(out) + '\n')
print('\n'.join(out))
