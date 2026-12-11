# Roteiro de teste: Windows 11 x NulaOS

Objetivo: comparar o **mesmo jogo** nos dois sistemas, no mesmo PC (Ryzen 5 4600G, RX 580, 16 GB),
com três números: **FPS médio**, **1% low** e **consumo parado** (watts e RAM).

## O que precisa

| | Windows 11 | NulaOS |
|---|---|---|
| FPS e tempo de quadro | [CapFrameX](https://www.capframex.com/) (usa o PresentMon) | MangoHud com log ligado |
| Consumo na tomada | wattímetro de tomada (o mesmo nos dois) | o mesmo wattímetro |
| RAM parado | Gerenciador de Tarefas, "Em uso" | `free -m`, coluna `used` |
| Resumo dos números | `teste/resumo_fps.py` (roda o mesmo cálculo nos dois) | `teste/resumo_fps.py` |

O wattímetro de tomada (desses de R$ 40 a 80) é o único jeito justo de comparar consumo entre sistemas,
porque cada um lê os sensores de um jeito.

## Regras pra comparação ser justa

1. Mesmo jogo, mesma versão, mesma resolução, mesmas configurações gráficas, V-Sync e limitador de FPS **desligados**.
2. Use o benchmark embutido do jogo quando tiver (Shadow of the Tomb Raider, Forza Horizon 5, Cyberpunk 2077,
   Horizon Zero Dawn). Sem benchmark: um trecho fixo de 60 s, sempre o mesmo caminho.
3. **3 rodadas válidas em cada sistema.** Antes delas, uma rodada de aquecimento que não conta: no Linux a
   primeira vez compila shaders (DXVK/VKD3D) e dá travadinhas que não existem depois.
4. Mesmo estado do PC: nada aberto além do jogo e da Steam, mesmo monitor, PC na mesma temperatura (espere 5 min depois de ligar).
5. Windows: plano de energia "Equilibrado" (o padrão), driver AMD atualizado.
   Nula: `nula-gamer` rodando (`sv status nula-gamer`), Mesa recente, Proton-GE recente.

## Passo a passo

### 1. Consumo parado (os dois sistemas)

1. Liga o PC, faz login, não abre nada. Espera 5 min.
2. Anota o wattímetro a cada 30 s durante 5 min (10 leituras) e tira a média.
3. Anota a RAM em uso.
4. No Nula, confirme `nula-gamer estado` mostrando `modo=eco` antes de medir.

### 2. Jogo no Windows

1. Abre o CapFrameX, tecla de captura em F11, tempo de captura 60 s (ou o tempo do benchmark).
2. Roda o aquecimento, depois 3 capturas.
3. Exporta cada captura como CSV (o CapFrameX salva o CSV do PresentMon junto, com a coluna `MsBetweenPresents`).
4. Anota também o wattímetro no meio de cada rodada.

### 3. Jogo no Nula

1. Na Steam, nas opções de inicialização do jogo:

       MANGOHUD_CONFIG="output_folder=/home/dani/bench,log_duration=60,autostart_log=10" mangohud %command%

   (`autostart_log=10` começa a gravar 10 s depois que o jogo abre; mude pra bater com o início do benchmark.
   Sem isso, Shift+F2 liga e desliga o log.)
2. Confere que entrou no modo jogo: `nula-gamer estado` tem que mostrar `modo=jogo` e o nome do jogo.
3. Aquecimento, depois 3 rodadas. Os CSV ficam em `~/bench`.
4. Wattímetro no meio de cada rodada.

### 4. Resumo

    python3 teste/resumo_fps.py win-1.csv win-2.csv win-3.csv
    python3 teste/resumo_fps.py ~/bench/*.csv

Sai FPS médio, 1% low e 0,1% low de cada arquivo. 1% low aqui é `1000 / percentil 99 do tempo de quadro`,
o mesmo cálculo pros dois sistemas (cada ferramenta tem a sua definição, por isso o script).

### 5. Tabela final

| Teste | Windows 11 | NulaOS | Diferença |
|---|---|---|---|
| Parado: watts | | | |
| Parado: RAM em uso | | | |
| Jogo 1: FPS médio | | | |
| Jogo 1: 1% low | | | |
| Jogo 1: watts jogando | | | |

## Testes extras só no Nula (pra saber o que cada ajuste vale)

Mesmo jogo, 3 rodadas cada, mudando uma coisa por vez:

| Variante | Como fazer |
|---|---|
| Sem nula-gamer | `sv down nula-gamer` |
| Com nula-gamer | `sv up nula-gamer` |
| scx_lavd x escalonador normal | `scx_jogo =` vazio no `/etc/nula-gamer.conf`, depois `sv hup nula-gamer` |
| NTSYNC x fsync | confira se `/dev/ntsync` existe; no Proton-GE, alterne `PROTON_USE_NTSYNC=1` nas opções de inicialização (confira o nome da variável no changelog da versão que você usa) |
| Eco com boost desligado | `cpu_boost_eco = nao` e mede o consumo parado de novo |

Se algum ajuste piorar o 1% low, é só tirar ele da config. Anote tudo na tabela e manda os números
que dá pra ajustar o padrão do Nula em cima do seu PC.
