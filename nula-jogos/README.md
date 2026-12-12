# nula-jogos

O que dá pra tirar a mais da RX 580 e do Ryzen 5 4600G em jogos, no Windows 11 e no NulaOS. Tudo é opcional e dá pra desfazer.

## O que tem aqui

| Parte | O que faz | Ganho | Medido ou estimado |
|---|---|---|---|
| `windows/bin/nula-win.exe` | Ajustes de registro em 3 níveis, com diário e `desfazer` | 0 a 5% no 1% low | Estimado (não rodei no Windows) |
| `nula-win driver` / `rebar` | Confere o instalador oficial da AMD, corta as tarefas de fundo e liga o ReBar, sem quebrar a assinatura | ReBar de −5 a +10%; o resto é menos coisa de fundo | Estimado. A conferência de assinatura foi testada num pacote assinado real |
| `nula-win msi` / `timer` / `fixar` / `dxvk` | Confere e liga MSI, timer global, afinidade e prioridade por processo (estilo Process Lasso), DXVK 2.6 por jogo | Ver `META-50.md` (camadas 9 a 12) | Estimado |
| `linux/nula-turbo/nula-turbo` | FSR do gamescope, geração de quadros (lsfg-vk), nula-radv, CCX, NTSYNC e MangoHud por jogo | Ver `META-50.md` | Estimado |
| `PERFIS.md` | Quais camadas usar nos jogos populares em PC fraco; no NulaOS, `nula-turbo --auto` aplica sozinho | — | — |
| `nula-win prioridade` | Prioridade fixa por .exe (o Windows aplica a cada abertura) | Pouco; ajuda o 1% low com programa de fundo aberto | Estimado |
| `teste/comparar.py` | Junta as medições e calcula a % contra a base; com `--meta 70` diz quem chegou, e mostra a GPU ocupada se o log tiver | — | Testado com logs de mentira |
| `nula-win memoria` + `RAM-4600G.md` | Diz se a RAM está em dois canais e na velocidade certa; guia pra subir com teste de estabilidade | +5 a 25% em jogo preso na CPU | Estimado |
| `WARZONE.md` | Plano pra 70 FPS em 1440p no Warzone, com roteiro de teste WZ0–WZ6 | 70 desenhados só com FSR Desempenho, e no limite; 70 na tela com geração de quadros | Estimado, com fonte |
| `COMECE-AQUI.md` | O caminho mais curto pra testar de manhã | — | — |
| `DRIVER-NULA.md` | Driver de 3 dez adaptado, comparado com o R-ID | — | — |
| `META-50.md` | Camadas pra chegar a +50%, com ganho de cada uma | — | Estimado, com fonte |
| Undervolt (Windows e Linux) | Menos tensão na RX 580 | Menos calor e watts; FPS igual ou um pouco maior | Estimado |
| `linux/pacote/mesa-radv-nula-*.xbps` | Driver Vulkan com PGO, opt-in por jogo | Compila shaders 7,6% mais rápido: menos engasgo na 1ª vez | **Medido** sem GPU (Polaris simulada) |
| `linux/srcpkgs/mesa-radv-nula/` | Receita xbps-src pro Mesa 26.3.2 com PGO | Igual ao de cima, mais o anti-lag do 26.3 | Não rodada no xbps-src real |
| `ROTEIRO-JOGOS.md` + `teste/engasgos.py` | Como medir no teu PC | — | — |

Guias:
- `WINDOWS.md`: qual driver usar, nula-win, undervolt, timings da memória e por que não tem driver de kernel próprio.
- `LINUX.md`: nula-radv, ppfeaturemask, undervolt.
- `DRIVER-NULA.md`: o driver oficial adaptado, o que fica melhor que o R-ID e o que não dá.
- `META-50.md`: a conta da meta de +50%, separando FPS desenhado, mostrado e latência.
- `FONTES.md`: de onde veio cada coisa, com datas.

## Resumo honesto

- Os drivers da comunidade estão parados: o R-ID desde mar 2025, o NimeZ desde 2022. O oficial da AMD pra Polaris saiu em 3 dez 2026.
- Um driver de kernel próprio não carrega no Windows 11 sem assinatura da Microsoft. O jeito de contornar quebra os anti-cheats. A contrapartida é o `nula-win`, em modo usuário, que faz a parte útil dos drivers da comunidade (os ajustes) e volta atrás com um comando.
- Driver e registro sozinhos mudam pouco o FPS médio, porque a RX 580 é o limite. O ganho deles está no 1% low, nos engasgos e no calor.
- Os +50% vêm de empilhar camadas: upscaling (FSR) pro FPS desenhado e geração de quadros na Vega do 4600G pro FPS mostrado. Está tudo em `META-50.md`.
- **FPS só dá pra medir no teu PC**, com o `ROTEIRO-JOGOS.md`.

## Como foi testado aqui

- `nula-win`: 25 testes automáticos num registro, num agendador de tarefas e em pastas de mentira (aplicar, empilhar, desfazer, falha no meio, tabela de energia, corte de tarefas, ReBar, MSI, timer, CCX, prioridade fixa, leitura da RAM, DXVK, conferência de INF e catálogo). O hash de assinatura (Authenticode) bateu com o do osslsigncode num driver assinado pela Microsoft, e mudar uma linha do INF fez ele sair do catálogo, como esperado. Compila pra Windows (`x86_64-pc-windows-gnu`), mas o Wine do container quebrava em qualquer programa, então o `.exe` não rodou.
- `mesa-radv-nula`: compilado, empacotado, extraído de novo e testado com 16 pipelines (0 falhas).
- Medições de PGO: ver `FONTES.md`.

`nula-win.exe`: 597.504 bytes, sha256 `5f47fa0d204bf5053910606591db7acda31a3fbb7fdce52870c8122cf876f730`.

Compilar o nula-win de novo: `cd windows/nula-win && cargo build --release --target x86_64-pc-windows-gnu`.
