# nula-desktop: desktop ultraleve e modo ASCII

Ideia do Dani (12/12/2026): um niri refeito mais leve e um "modo ASCII" que deixa tudo em texto, como o desktop de ~20 MB que ele viu no Reddit.

## O que a medição mostrou

Tudo foi medido numa VM na nuvem: 4 vCPU, **sem GPU**, niri e smithay desenhando por software (llvmpipe) dentro de um Xvfb. No PC de verdade os números do niri mudam (veja "Falta medir").

| Sessão | RAM (PSS) | CPU parado | Acordadas parado |
|---|---|---|---|
| niri (main 87b8944) sozinho | 136 MB | 2 ticks / 60 s | 67 / 60 s |
| niri + terminal foot | 139 + 8 = **147 MB** | 2 ticks / 30 s | 33 / 30 s |
| smallvil (compositor mínimo de exemplo do smithay) | 75 MB | 154% de CPU (redesenha sem parar, é só exemplo) | 162 mil / 60 s |
| **nula-ascii** com 2 janelas de shell | **~3 MB** (RSS 3,0 MB, 0,8 MB próprios) | 2 ticks / 30 s | 15 / 30 s |

De onde vem a RAM do niri nessa VM:
- `libLLVM` 58 MB + `libgallium` 12 MB = **~70 MB só do Mesa** (driver de vídeo).
- heap do niri 47 MB (o smallvil tem 22 MB).
- binário do niri 15 MB.

### O que isso quer dizer

1. **Reescrever o niri "mais leve" ganha pouco.** O niri já é Rust em cima do smithay. A diferença entre ele e o compositor mínimo do smithay é ~25 MB de heap. O grosso é o driver de vídeo (Mesa), que qualquer compositor com GPU carrega.
2. **O que corta de verdade é não carregar a pilha gráfica.** É isso que os desktops de 20 MB fazem. O que o Dani viu provavelmente é o [Watt/CHasm](https://isene.org/watt/): sessão X inteira em assembly x86_64, menos de 1 MB, 2,41 W parado. Outro é o [desktop-tui](https://hn.svelte.dev/item/45167295): desktop sem gráficos dentro do terminal.
3. **ASCII não deixa jogo nem navegador mais leves.** Converter imagem em ASCII gasta CPU, não economiza (o Carbonyl, Chromium no terminal, usa a RAM do Chromium). O ganho é o desktop sumir enquanto você não precisa de gráfico.

## A contrapartida: modo ASCII + jogo direto do tty

Em vez de um niri menor, o NulaOS fica com três degraus:

1. **Modo ASCII (`nula-ascii`)**: desktop em texto no console do Linux, ~3 MB, sem compositor nem GPU. Janelas lado a lado (mestre + pilha), terminal em cada uma, barra com CPU, RAM livre e hora. Pra programar, compilar, ouvir música (mpv/cmus), ler, ssh.
2. **Modo jogo saindo do ASCII**: `Ctrl-a j` desliga o modo texto e roda `$NULA_JOGO` (padrão `gamescope -- steam -gamepadui`) direto no tty, sem desktop nenhum por baixo. Quando o jogo fecha, o modo texto volta como estava. A pesquisa em `nula-ideias/graficos-jogos.md` estima ~0,6 GB a menos que rodar a Steam dentro de um desktop, com o mesmo FPS.
3. **niri** quando precisar de navegador e janelas gráficas, como hoje.

O `nula-auto` (desenho em `nula-ideias/modo-automatico/DESIGN.md`) pode trocar entre os degraus sozinho.

### Teclas do nula-ascii (prefixo Ctrl-a, igual ao screen)

| Tecla | Faz |
|---|---|
| `c` | nova janela |
| `n` / `p` | próxima / anterior |
| `m` | janela atual vira a mestre |
| `h` / `l` | mestre menor / maior |
| `x` | fecha a janela |
| `j` | modo jogo |
| `a` | manda um Ctrl-a pro programa |
| `q` | sai |

Rodar: `nula-ascii` (abre `$SHELL`) ou `nula-ascii htop`.

## Teste

`testes/teste_ascii.py` abre o nula-ascii num pty 40x120, cria 3 janelas, roda comandos com cor, fecha uma, troca o foco, joga 200 mil linhas numa janela e mede RAM e CPU parado. Passou (saída na conversa da tarefa e abaixo):

- 3 janelas renderizadas certo, incluindo cor ANSI.
- `seq 1 200000` numa janela: 0,03 s de CPU do nula-ascii (só redesenha o que mudou).
- Parado 30 s: 2 ticks de CPU, 15 acordadas (a barra atualiza a cada 2 s).

`testes/mede.sh PID SEGUNDOS` mede RSS, PSS, CPU e acordadas de qualquer processo; foi o que mediu o niri.

## Falta medir (no PC do Dani)

- niri com a RX 580 / Vega 7 de verdade (o Mesa real carrega diferente do llvmpipe).
- nula-ascii no console de verdade (fbcon) e o `Ctrl-a j` com gamescope em DRM.
- Não testado no Void ainda.

## Próximos passos possíveis

- Compositor Wayland em Rust com renderizador **pixman** (o smithay tem): sem Mesa no desktop, só os jogos usam GPU. Daria pra medir quanto sobra; o risco é janela de app com GPU (dmabuf) precisar ir direto pro plano do monitor.
- Barra do nula-ascii mostrando o estado do `nula-auto` (eco/jogo).
