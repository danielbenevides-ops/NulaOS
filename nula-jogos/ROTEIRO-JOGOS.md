# Roteiro de teste: o que o nula-jogos ganha no teu PC

Usa as mesmas regras do roteiro do nula-gamer (`nula-gamer/ROTEIRO-TESTE.md`, na pasta irmã):
- mesmo jogo e configuração;
- 1 rodada de aquecimento e depois 3 rodadas;
- CapFrameX no Windows e MangoHud no NulaOS;
- `teste/comparar.py` pros números (FPS médio e 1% low com % contra a base).

Aqui só entram os testes novos. **Mude uma coisa por vez.**

Começando do zero? Siga o `COMECE-AQUI.md`, que é o caminho mais curto por este roteiro. Pro Warzone, o roteiro próprio (WZ0–WZ6) está no `WARZONE.md`.

Escolha 2 jogos: um com benchmark embutido (ex.: Shadow of the Tomb Raider) e o que você mais joga.

## Windows

| # | Variante | Como |
|---|---|---|
| W0 | Base | driver oficial 26.12.1, nada do nula-win (`nula-win checar` mostra "nenhum ajuste aplicado") |
| W1 | nula-win seguro | `nula-win aplicar seguro`, reiniciar |
| W2 | nula-win forte | `nula-win aplicar forte`, reiniciar |
| W3 | Undervolt | W2 + undervolt no Adrenalin (WINDOWS.md, seção 3) |
| W4 | Driver Nula | `nula-win driver conferir ARQ`, instalar em "Mínima", `nula-win driver depois forte` (DRIVER-NULA.md) |
| W5 | ReBar | W4 + `nula-win rebar` + Above 4G e Re-Size BAR na BIOS. Se travar ou piorar: `nula-win desfazer` e desliga na BIOS |
| W6 | RAM | W5 + dois pentes e XMP/DOCP na BIOS (META-50.md). Rode o MemTest antes de jogar |

Pra cada variante, anote: **FPS médio, 1% low, watts jogando** (wattímetro) e **temperatura máxima da GPU** (CapFrameX ou Adrenalin).

Depois do teste: `nula-win desfazer tudo` se não quiser manter.

## NulaOS

| # | Variante | Como |
|---|---|---|
| L0 | Base | jogo normal, Mesa do sistema |
| L1 | nula-radv | `nula-radv %command%` (junto com o MangoHud: `nula-radv mangohud %command%`) |
| L2 | Undervolt | L1 + undervolt (LINUX.md, seção 4) |

**Teste de engasgo na primeira vez** (é onde o nula-radv deve aparecer):
1. Desligue o "Shader Pre-Caching" da Steam pra esse jogo.
2. Use um cache vazio a cada rodada, pra simular a primeira vez:
   ```
   MESA_SHADER_CACHE_DIR=/tmp/cache-$RANDOM mangohud %command%           # L0
   MESA_SHADER_CACHE_DIR=/tmp/cache-$RANDOM nula-radv mangohud %command%  # L1
   ```
3. Grave os primeiros 60 s depois de entrar no jogo, 3 vezes cada.
4. Compare:
   ```
   python3 teste/engasgos.py ~/bench/L0-*.csv
   python3 teste/engasgos.py ~/bench/L1-*.csv
   ```
   Menos engasgos e menos "ms perdidos" no L1 = o PGO ajudou no teu PC.

## Camadas da meta de +50% (META-50.md)

Aqui entram três números diferentes. **Anote os três sempre:**
- **Desenhado:** quadros que a RX 580 faz de verdade. É o que o CapFrameX (Windows) e o MangoHud (NulaOS) mostram do jogo.
- **Mostrado:** quadros que chegam no monitor. No Lossless Scaling, ligue "Draw FPS" e anote o segundo número. No lsfg-vk, é o desenhado × multiplicador, até a taxa do monitor.
- **Latência:** tempo do clique até a tela mudar. Grave a tela e o mouse juntos em câmera lenta no celular (240 fps se tiver), clique 10 vezes num tiro ou pulo e conte os quadros do vídeo entre o clique e a mudança. Cada quadro de vídeo a 240 fps vale 4,2 ms.

| # | Variante | Como | Espera (estimativa) |
|---|---|---|---|
| C0 | Base da meta | a melhor variante W de cima, jogo em 1080p nativo | — |
| C1 | FSR 900p | jogo em 1600x900 com FSR 1 no menu do jogo (ou Lossless Scaling em "FSR") | desenhado +20 a 35% |
| C2 | FSR 720p | igual, em 1280x720 | desenhado +40 a 70%, imagem mais mole |
| C3 | Quadros na Vega x2 | C0 + monitor na placa-mãe + Lossless Scaling, LSFG 3, x2, GPU preferida = Vega | mostrado +80 a 100%, latência +1 quadro +3 a 5 ms |
| C4 | Tudo junto | C1 + C3 | mostrado +130 a 200% em AAA |

No NulaOS, as mesmas camadas com o nula-turbo:

| # | Opções na Steam | Espera |
|---|---|---|
| T0 | `mangohud %command%` | — |
| T1 | `nula-turbo --fsr 900 --mango %command%` | desenhado +20 a 35% |
| T2 | `nula-turbo --gq 2 --mango %command%` | desenhado cai 10 a 25%, mostrado +50 a 80% |
| T3 | `nula-turbo --fsr 900 --gq 2 --radv --mango %command%` | o melhor dos dois |

Camadas extras (uma por vez, em cima da melhor W):

| # | Variante | Como | Espera (estimativa) |
|---|---|---|---|
| X1 | MSI | `nula-win msi`. Se a RX 580 já mostra 1, pule. Se não, `nula-win msi ligar` e reinicie | ~0; talvez 1% low um pouco melhor |
| X2 | Timer | `nula-win timer`, reiniciar | ~0; só muda se o jogo travava em 64 FPS |
| X3 | Fundo no CCX 1 | com o Discord e o navegador abertos: `nula-win fixar discord.exe --ccx 1 --prioridade abaixo` (o mesmo pro navegador) | 1% low um pouco melhor |
| X4 | Jogo no CCX 0 | `nula-win fixar JOGO.exe --ccx 0 --esperar`, depois abra o jogo | −15 a +5%; teste só pra ver |
| X5 | DXVK (só DX9 antigo e offline) | `nula-win dxvk por "C:\...\GTAIV.exe" C:\dxvk-2.6.x`; tirar: `nula-win dxvk tirar "C:\...\pasta"` | 0 a +50% e menos engasgo |
| X6 | Prioridade fixa | `nula-win prioridade discord.exe abaixo` (e o navegador); tirar: `nula-win prioridade discord.exe tirar` | igual ao X3, sem precisar rodar nada |
| T4 | NTSYNC (NulaOS) | `nula-turbo --ntsync --mango %command%` (precisa de `/dev/ntsync`) | FPS quase igual; anote o tempo de carregamento |

| T5 | Perfil automático + agendador | `nula-turbo --auto --mango %command%`, depois repita com `sudo scx_lavd --performance` rodando num terminal | 1% low igual ou melhor com o scx_lavd |

**Pra montar a tabela sozinho:** salve os logs com o nome da variante na frente (`W0-1.csv`, `W0-2.csv`, `C3-1.json`...) e rode:
```
python3 teste/comparar.py --base W0 pasta-dos-logs/*
```
Ele lê CSV do MangoHud e do PresentMon e JSON do CapFrameX, tira a mediana das 3 rodadas e mostra FPS médio e 1% low com % contra a base. O FPS mostrado (com geração de quadros) e a latência ainda vão à mão.

Regra pra dizer se bateu a meta: **+50% no mostrado com latência até 1 quadro a mais** conta pra jogo single-player. Em jogo competitivo, só vale o desenhado (C1, C2, W6), porque geração de quadros piora a resposta.

Se a Vega não der conta no C3 (o "Draw FPS" mostra o mostrado menor que 2× o desenhado), baixe o "Flow scale" pra 50% ou ligue o modo desempenho do LSFG.

## O que esperar (estimativa, não medida)

- **nula-win seguro/forte:** FPS médio quase igual. O ganho, se vier, aparece no 1% low (menos travadinhas), na faixa de 0 a 5%.
- **Undervolt:** FPS igual ou um pouco maior, se a placa parava de subir o clock por calor. Menos watts e menos barulho com certeza.
- **nula-radv:** FPS médio igual. Medido aqui: compila shaders 7,6% mais rápido, então menos engasgos na primeira vez de cada efeito.
- **Driver Nula x oficial puro:** FPS igual. Ganho em menos coisa rodando de fundo.
- **ReBar:** de −5 a +10%, depende do jogo. É o item mais incerto em Polaris.
- **RAM em dois pentes/XMP:** de 5 a 25% em jogo que segura na CPU. Quase nada quando a RX 580 é o limite.

## Tabela pra preencher

| Variante | Jogo | Desenhado (médio) | 1% low | Mostrado | Latência (ms) | Watts | Temp. GPU | Engasgos (1ª vez) |
|---|---|---|---|---|---|---|---|---|
| W0 | | | | | | | | |
| W1 | | | | | | | | |
| W2 | | | | | | | | |
| W3 | | | | | | | | |
| W4 | | | | | | | | |
| W5 | | | | | | | | |
| W6 | | | | | | | | |
| C1 | | | | | | | | |
| C2 | | | | | | | | |
| C3 | | | | | | | | |
| C4 | | | | | | | | |
| L0 | | | | | | | | |
| L1 | | | | | | | | |
| L2 | | | | | | | | |
| T1 | | | | | | | | |
| T2 | | | | | | | | |
| T3 | | | | | | | | |
| T4 | | | | | | | | |
| T5 | | | | | | | | |
| X6 | | | | | | | | |
| X1 | | | | | | | | |
| X2 | | | | | | | | |
| X3 | | | | | | | | |
| X4 | | | | | | | | |
| X5 | | | | | | | | |

Me manda a tabela que eu deixo o padrão do Nula em cima do que ganhou de verdade.
