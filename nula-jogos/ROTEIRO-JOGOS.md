# Roteiro de teste: o que o nula-jogos ganha no teu PC

Usa as mesmas regras e ferramentas de `nula-gamer/ROTEIRO-TESTE.md`:
- mesmo jogo e configuração;
- 1 rodada de aquecimento e depois 3 rodadas;
- CapFrameX no Windows e MangoHud no NulaOS;
- `resumo_fps.py` pros números.

Aqui só entram os testes novos. **Mude uma coisa por vez.**

Escolha 2 jogos: um com benchmark embutido (ex.: Shadow of the Tomb Raider) e o que você mais joga.

## Windows

| # | Variante | Como |
|---|---|---|
| W0 | Base | driver oficial 26.12.1, nada do nula-win (`nula-win checar` mostra "nenhum ajuste aplicado") |
| W1 | nula-win seguro | `nula-win aplicar seguro`, reiniciar |
| W2 | nula-win forte | `nula-win aplicar forte`, reiniciar |
| W3 | Undervolt | W2 + undervolt no Adrenalin (WINDOWS.md, seção 3) |
| W4 | Driver R-ID (opcional) | só se o instalador não pedir modo de teste; volta pro oficial depois |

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

## O que esperar (estimativa, não medida)

- **nula-win seguro/forte:** FPS médio quase igual. O ganho, se vier, aparece no 1% low (menos travadinhas), na faixa de 0 a 5%.
- **Undervolt:** FPS igual ou um pouco maior, se a placa parava de subir o clock por calor. Menos watts e menos barulho com certeza.
- **nula-radv:** FPS médio igual. Medido aqui: compila shaders 7,6% mais rápido, então menos engasgos na primeira vez de cada efeito.
- **R-ID x oficial:** sem estimativa. Os relatos variam muito de jogo pra jogo.

## Tabela pra preencher

| Variante | Jogo | FPS médio | 1% low | Watts | Temp. GPU | Engasgos (1ª vez) |
|---|---|---|---|---|---|---|
| W0 | | | | | | |
| W1 | | | | | | |
| W2 | | | | | | |
| W3 | | | | | | |
| L0 | | | | | | |
| L1 | | | | | | |
| L2 | | | | | | |

Me manda a tabela que eu deixo o padrão do Nula em cima do que ganhou de verdade.
