# NulaOS: pilha gráfica e jogos no 4600G sem placa de vídeo

Pesquisa de 12 dez 2026. Foco: Ryzen 5 4600G **só com a Vega 7** (7 CUs a 1900 MHz, memória dividida com a CPU), NulaOS em Void + niri.

> **Antes de tudo:** o `nula-gamer` e o `nula-jogos` foram escritos pensando na **RX 580** junto com a Vega. Este arquivo vale pro PC **sem** a RX 580. Quando a ideia muda com a RX 580 no PC, aviso no item.

## Como ler

- **Ganho** traz o número e de onde veio. Quando o número é conta minha ou de outra máquina, eu digo.
- **Novo?** compara com `nula-gamer/README.md`, `nula-jogos/*` e `nula-rust-melhorias/RUST-MELHORIAS.md` (procurei por palavra-chave).
- **Void** diz se o pacote existe no `void-packages` (conferido no GitHub em 12 dez 2026).
- Numa APU, quase todo jogo fica preso na GPU e na banda da RAM, não na CPU. Por isso o que tira pixels e o que deixa a RAM mais rápida ganha de longe de qualquer ajuste de sistema.

## Resumo em uma tabela

| # | Ideia | Ganho esperado | Novo? |
|---|---|---|---|
| 1 | 720p + FSR 1 ligado sozinho quando não tem placa de vídeo | +40 a 70% de FPS (estimativa) | Opção já existe; ligar sozinho é novo |
| 2 | Overclock da Vega 7 na BIOS (com a RAM já ajustada) | +5 a 12% (estimativa) | Novo |
| 3 | lsfg-vk 2.0 na Vega, que faz FP16 em dobro | Geração de quadros 2 a 3x mais barata que no 1.x | Ângulo novo |
| 4 | Poupar banda e energia: scanout direto, limitador de FPS, desktop a 60 Hz | A cópia do compositor gasta ~4,7% da banda a 144 Hz | Itens existem; a conta pra APU é nova |
| 5 | nula-gamer sabendo que está numa APU | Evita travar em 30 FPS e o FCLK baixo | Novo |
| 6 | umu-launcher: jogo do Proton sem o cliente da Steam aberto | Centenas de MB de RAM | Novo (não tem no Void) |
| 7 | UMA pequeno + VRAM informada pelo DXVK; GTT sem mexer | Até 1,5 GB de RAM de volta, FPS ~igual | Ângulo novo |
| 8 | Sessão de jogo com gamescope direto do TTY | ~0,6 GB de RAM, FPS igual | Parcialmente novo |
| 9 | OptiScaler pelo Proton-CachyOS | Upscaling melhor que FSR 1 onde o jogo tem DLSS | Novo no Linux |
| 10 | Retreinar o PGO do nula-radv pra Vega (GFX9) | Recuperar os 7,6% medidos na Polaris | Novo |
| 11 | Áudio: quantum pequeno pra tudo e grande só pro Wine | Sem estalo no Proton e o resto continua a 5 ms | Complementa o #119 |
| 12 | `amdgpu.sg_display=0` só se a tela piscar | Estabilidade, não FPS | Novo |

---

## 1. Resolução interna de 720p com FSR 1, ligada sozinha na APU

**O que é:** o `nula-turbo --fsr 720` já existe. A ideia é o `nula-turbo --auto` (ou o nula-gamer) ver que não há placa de vídeo e **usar 720p com FSR 1 por padrão** nos jogos pesados. Se o jogo tem FSR 2 ou 3 próprio, ele vem antes.

**Ganho:** 720p tem 921.600 pixels contra 2.073.600 do 1080p, **44% do trabalho**. Num jogo preso na GPU isso vira algo como **+40 a 70% de FPS** (é a mesma estimativa da camada 6b do `META-50.md`; na Vega 7 o jogo fica ainda mais preso na GPU, então tende a ficar no alto da faixa). O FSR 1 custa pouco: a AMD diz **≤0,5 ms a 1440p numa RX 5700 XT**. A Vega 7 tem uns 1,7 TFLOPS contra 9,75 da 5700 XT, então pela minha conta dá **~1 a 2 ms a 1080p**, uns 5% de um quadro a 30 FPS.

**Custo e risco:** imagem mais mole. Risco baixo, e uma opção depois do `--auto` desfaz.

**Void:** `gamescope` 3.17.1 tem no repositório.

**Novo?** A opção existe. Ligar sozinho quando é só APU é novo.

## 2. Overclock da Vega 7 na BIOS (depois da RAM)

**O que é:** muitas placas AM4 mostram "GFX Clock Frequency" ou "iGPU Frequency" e a tensão do SoC. A Vega 7 do 4600G vem a **1900 MHz**. Suba de 100 em 100 MHz, com a SoC no máximo em 1,15 V, que é o mesmo teto do `RAM-4600G.md`.

**Ganho:** um 4700G foi de ~2,1 para **2,4 GHz** (+300 MHz, ~14% de clock) com DDR4-4400 (Notebookcheck). O Tom's Hardware levou um 4750G a 2400 MHz com DDR4-4000 e disse que **a banda da memória é o limite principal**. Por isso o FPS sobe bem menos que o clock: espero **+5 a 12%**, e só se a RAM já estiver ajustada. Sem a RAM ajustada, o ganho some.

**O que vem antes:** o `RAM-4600G.md` já existe e, sem placa de vídeo, ele vira **o upgrade da GPU**. Num 4750G, a memória sozinha deu **+10 a 30%** nos jogos, de DDR4-2400 a 4000 (iXBT). De DDR4-3200 pra 4000 foi só ~5% no World of Tanks, então o grosso vem de sair de memória lenta ou de canal único.

**Custo e risco:** médio. Se travar, "Load Optimized Defaults" ou limpar o CMOS desfaz. No Linux, o `pp_od_clk_voltage` das APUs só mexe no mínimo e no máximo dentro da faixa de fábrica (`OD_RANGE`), então overclock acima disso é só pela BIOS.

**Void:** nada a instalar.

**Novo?** Sim. Na lista só aparece overclock de RAM pra RX 580, que foi descartado.

## 3. lsfg-vk 2.0: a Vega faz FP16 em dobro e a RX 580 não

**O que é:** o lsfg-vk 2.0 (7 set 2026) ganhou um caminho FP16. A Vega tem "Rapid Packed Math": **FP16 a 2x a taxa de FP32**. A Polaris da RX 580 faz FP16 na mesma velocidade de FP32 (AnandTech). Ou seja, com o 2.0 a geração de quadros ficou bem mais barata **justamente na Vega**.

**Ganho:** segundo o projeto, **2 a 3x mais rápido** que o 1.x nas GPUs com FP16 2:1, e **~70% menos memória** (GamingOnLinux, SteamDeckHQ). Isso é número do projeto; ninguém mediu na Vega 7.

**Custo e risco:** só com a Vega, a geração de quadros come tempo da mesma GPU que desenha o jogo. Então o FPS desenhado cai e a latência sobe. Use só em jogo **não competitivo** que já passa de ~40 FPS. Com FPS base baixo, o próprio SteamDeckHQ diz que continua engasgando. Precisa do Lossless Scaling comprado.

**Void:** o `lsfg-vk` **não tem** no repositório. Precisa de template xbps-src do Nula.

**Novo?** O lsfg-vk já está no nula-turbo. Que o 2.0 favorece a Vega e não a RX 580 é novo. Com a RX 580 no PC, isso também reforça a ideia antiga de gerar os quadros na Vega.

## 4. Banda e energia são divididas: não desperdiçar

**O que é:** na APU, a CPU, a GPU e o compositor usam a mesma RAM (DDR4-3200 em dois canais dá **51,2 GB/s** teóricos) e o mesmo limite de energia do chip. Três coisas que já estão na lista pesam mais aqui:
- **Scanout direto** (#72): jogo em tela cheia sem o niri copiar o quadro.
- **Limitador de FPS** (#114, #304): a GPU para de gastar energia e banda em quadros que a tela não mostra.
- **Desktop a 60 Hz** (#102).

**Ganho:** conta minha: quando o compositor copia um quadro de 1080p, ele lê e escreve 2 × 8,3 MB. A 144 Hz isso dá **2,4 GB/s, ~4,7% da banda**; a 60 Hz, ~1,9%. É banda que o jogo perde. Na prática deve virar **1 a 3% de FPS** e menos latência. O limitador estabiliza o 1% low e devolve energia pra CPU. Ninguém mediu isso num 4600G de mesa; no Steam Deck, o próprio autor de um patch de 2026 conta que CPU e GPU disputam o mesmo orçamento de energia (LWN).

**Custo e risco:** baixo. O scanout direto e as overlay planes do niri vêm desligados por padrão (#72), então dá pra testar e voltar.

**Void:** niri 26.04 tem.

**Novo?** Os itens existem. A justificativa pela banda na APU, com número, é nova. Uma observação: não achei suporte a tearing (o protocolo `tearing-control`) no niri oficial, só um fork no AUR. Pra jogo competitivo, o caminho com tearing hoje é a ideia 8.

## 5. nula-gamer sabendo que está numa APU

**O que é:** hoje o nula-gamer aplica o mesmo tratamento a toda placa que tem `power_dpm_force_performance_level`, e a Vega entra nisso. Sem placa de vídeo, ela também desenha o desktop. Mudanças:
- **Nunca usar `high` numa Renoir.** No Renoir, `high` deixou FCLK e MCLK em **800 MHz em vez de 1333** (drm/amd #1313). Os níveis estavam invertidos.
- **Modo eco:** cuidado com o `POWER_SAVING` com vsync. Num Picasso (APU Vega anterior), o modo `auto` deixou o clock da GPU preso em **200 MHz**, travando jogos em **30 FPS a 60 Hz**. Sem vsync, os mesmos jogos passaram de 100 FPS (drm/amd #1146, sem correção). Como o modo jogo só entra quando o daemon detecta o jogo, um jogo que ele não detecta cai nesse caso.
- **Modo jogo:** `manual` + `3D_FULL_SCREEN`, como já faz. Opcional: subir o **mínimo** do `OD_SCLK` (a doc do kernel mostra que APUs aceitam mínimo e máximo de clock), pra a Vega não cair pro chão entre os quadros.
- **Sem `power1_cap`:** a APU normalmente não tem limite de energia separado. O daemon já pula; só documentar.

**Ganho:** não tem número pro 4600G. É seguro contra dois bugs conhecidos de APUs Vega, que custam até metade do FPS quando aparecem.

**Custo e risco:** baixo. É código no `ajustes.rs`: detectar APU (por exemplo, `mem_info_vram_total` pequeno ou nenhuma outra placa) e escolher outra tabela.

**Novo?** Sim.

## 6. umu-launcher: jogo do Proton sem a Steam aberta

**O que é:** o `umu-run` roda jogos do Windows com o Proton (UMU-Proton ou GE-Proton) e o Steam Runtime. Segundo o README, **não precisa da Steam instalada**. Também aplica as correções por jogo do banco do umu. O Heroic e o Lutris já usam ele por baixo. Pra jogo da Steam sem DRM, ou de GOG e itch, o cliente nem abre.

**Ganho:** a RAM inteira do cliente. A lista já tem ~400 MB pro cliente com o navegador (#116, número antigo de Windows). Numa APU isso pesa mais, porque a RAM livre também é memória de vídeo (ideia 7). Pra FPS, quase nada.

**Custo e risco:** baixo. Jogo com DRM da Steam ainda precisa do cliente. O umu baixa o Steam Runtime pra `~/.local/share/umu` na primeira vez.

**Void:** **não tem.** Precisa de template (o umu usa Python e precisa do cargo pra compilar). Um `nula-jogar` em Rust que chama o `umu-run` com `GAMEID`, `PROTONPATH` e as camadas do nula-turbo encaixa bem.

**Novo?** Sim (0 menções de umu na lista).

## 7. Memória de vídeo numa APU: UMA pequeno, GTT como está, VRAM informada pelo DXVK

**O que é:** a Vega usa duas coisas. A primeira é a **reserva fixa da BIOS** (UMA Frame Buffer, a "VRAM"). A segunda é o **GTT**, a RAM comum que o kernel empresta pra GPU. Três decisões:
1. **UMA em 512 MB, no máximo 1 GB.** Num teste com Raven Ridge, ir de 64 MB pra 2 GB mudou **3% ou menos** na média e **até 9% no 1% low do Battlefield 1**, dentro da margem de erro de ±1 FPS (TechSpot). A banda é a mesma; reservar mais só tira RAM do sistema.
2. **Não mexer no GTT.** O padrão do amdgpu é 3/4 da RAM, mas o TTM começa a tirar memória da GPU a partir de **50%**, então ficam ~8 GB dos 16 GB. O mantenedor (Christian König, mar 2026) chamou mudar esse limite de "NO-GO" porque o sistema fica instável. Num Cezanne, um `gttsize` acima de ~2 GB com 512 MB de VRAM chegou a causar atraso de entrada (relato de 2025, sem causa confirmada). O `amdgpu.gttsize` está obsoleto; o novo é `ttm.pages_limit`.
3. **Jogo que recusa abrir por "pouca VRAM":** em vez de reservar 2 GB pra todo mundo, mentir só pra aquele jogo com `dxgi.maxDeviceMemory` no `dxvk.conf`.

**Ganho:** 512 MB em vez de 2 GB devolve 1,5 GB (~9% de 16 GB, como no #303). O FPS fica praticamente igual.

**Custo e risco:** baixo. A BIOS desfaz.

**Novo?** O #303 fala de UMA no mínimo **com a RX 580 fazendo o trabalho**. O caso só com APU, o limite de 50% do GTT e o truque do DXVK são novos.

## 8. Sessão de jogo com o gamescope direto do TTY

**O que é:** um item no login (ou um `nula-jogo` no TTY2) que sobe `gamescope -e -- steam -gamepadui`, ou um jogo direto, **sem o niri por baixo**. O README do gamescope diz que no modo embutido ele tem "menos cópias e menos latência" que rodando dentro de outro compositor. É aqui que dá pra ter tela cheia com tearing pra jogo competitivo, o que o niri não oferece.

**Ganho:** FPS igual. O que muda é a RAM. O caso parecido mais medido é o "modo Xbox" do Windows 11: **608 MB a menos** de RAM e **FPS idêntico** no Forza Horizon 5 (1% low 108/109, média 123), segundo o LTT via Notebookcheck. Lembrete honesto do #383: dentro do niri, o gamescope já perdeu FPS num relato (57 contra 68 a 70 FPS). Use o gamescope embutido como sessão, não aninhado em todo jogo.

**Custo e risco:** médio. É mais uma sessão pra manter, e o Big Picture puxa o cliente inteiro da Steam (combina com a ideia 6 pra jogo fora da Steam).

**Void:** `gamescope` 3.17.1 e `MangoHud` 0.8.4 têm (dentro do gamescope, use `--mangoapp`).

**Novo?** Parcial. A lista tem o Jay (#38) e o "sem gamescope quando não precisa" (#383), mas não a sessão embutida pra economizar RAM na APU.

## 9. OptiScaler pelo Proton-CachyOS

**O que é:** o Proton-CachyOS 11 (maio 2026) liga o OptiScaler com `PROTON_USE_OPTISCALER=1`. Em jogos que têm DLSS, FSR ou XeSS, ele troca o upscaler, por exemplo **DLSS → FSR 3.1 ou XeSS**, e pode ligar a geração de quadros do FSR 3.

**Ganho:** melhor imagem que o FSR 1 na mesma resolução interna, porque usa os vetores de movimento do jogo. **Ressalva grande:** FSR 2/3 e XeSS têm custo fixo bem maior que o FSR 1. Numa Vega 7 isso pode comer o ganho; não achei medição. O FSR 4 precisa de RDNA 3 ou mais nova, então não serve aqui.

**Custo e risco:** médio. Integração marcada como em desenvolvimento; não usar em jogo com anti-cheat.

**Void:** o Proton-CachyOS é baixado (ProtonUp), não vem do xbps.

**Novo?** O `WINDOWS.md` cita o OptiScaler pro Windows. O caminho no Linux é novo.

## 10. Retreinar o PGO do nula-radv pra Vega (GFX9)

**O que é:** o `mesa-radv-nula` foi treinado com shaders numa **Polaris simulada** (GFX8). Sem a RX 580, quem roda é a Vega, GFX9, e parte do compilador ACO segue outros caminhos. Refazer o treino simulando uma Renoir e incluir no pacote.

**Ganho:** recuperar os **7,6% a menos de tempo de compilação** medidos na Polaris (57,6 → 53,2 ms em 16 pipelines). Isso é menos engasgo na primeira vez que um efeito aparece; o FPS médio não muda. Sem retreinar, o ganho na Vega é desconhecido.

**Custo e risco:** baixo, porque é o mesmo processo que já existe. Também vale lembrar que a AMD encerrou o AMDVLK em set 2025: o RADV é o único driver Vulkan pra AMD daqui pra frente.

**Novo?** Sim.

## 11. Áudio: quantum pequeno pra tudo, grande só pro Wine

**O que é:** o #119 baixa o quantum do PipeWire pra 256 (~5,3 ms) no modo jogo. Só que estalo no som do Wine e do Proton é justamente consequência de quantum pequeno sob carga: o conserto comum é mínimo de **1024**. Numa APU, com CPU e GPU disputando tudo, o estalo é mais provável. A saída é uma regra do `pipewire-pulse` só pros processos do Wine (`node.latency = 1024/48000`), com o resto em 256.

**Ganho:** sem estalo no jogo do Proton, e o resto continua a ~5 ms. Os números são os do #119 e o 1024 vem do guia do NixOS. A regra por processo é sugestão minha, não testada.

**Custo e risco:** baixo.

**Novo?** Complementa o #119.

## 12. `amdgpu.sg_display=0` só se a tela piscar

**O que é:** em APU, o amdgpu pode mostrar a imagem direto da RAM do sistema (scatter/gather). A doc do kernel diz pra usar `sg_display=0` se aparecer tela piscando ou defeito de imagem **com pouca memória livre**, o que é bem a situação de um jogo pesado numa APU com 16 GB.

**Ganho:** estabilidade, não FPS. Não ligue por padrão; deixe como receita no guia.

**Novo?** Sim.

---

## Descartado ou com ganho que não se aplica

- **Patch de "EPP boost por núcleo" do amd-pstate (Meta, jul 2026):** **+31,8% no 1% low** do Civilization VI no Steam Deck. Mas exige CPPC por MSR, e o Zen 2 de mesa usa CPPC por memória compartilhada (como o README do nula-gamer já diz), então **não roda no 4600G**. Ainda é RFC. O mesmo teste ajuda o nula-gamer: pôr o EPP em `performance` em tudo, que é o que ele já faz, deu **+16% no 1% low**.
- **dmemcg / foreground booster (Valve, 2026):** tira de programas de fundo a VRAM que o jogo precisa (o GTT do Cyberpunk caiu de 1,37 GB pra 650 MB numa placa de 8 GB). Numa APU quase tudo já mora no GTT, então não deve ajudar.
- **Subir o GTT acima de 50%:** ver a ideia 7. O mantenedor diz que fica instável.
- **vkBasalt com CAS depois do FSR 1:** o FSR 1 já tem nitidez própria (RCAS), e o gamescope já regula isso. Seria pagar duas vezes pela mesma coisa.
- **VK_AMD_anti_lag do RADV (Mesa 26.3):** já está na lista (#306) e ainda **não tem nenhuma medição publicada**. Ligar quando o DXVK ou o VKD3D usarem, sem esperar número.
- **AMDVLK:** descontinuado pela AMD em set 2025.

## O que medir no PC (pra virar número de verdade)

1. Jogo pesado a 1080p nativo contra `--fsr 720` (MangoHud, média e 1% low).
2. A mesma cena antes e depois da RAM e depois do overclock da Vega.
3. `lsfg-vk-cli benchmark` na Vega com o lsfg-vk 2.0.
4. Niri a 144 Hz contra 60 Hz no desktop, e jogo em tela cheia com e sem scanout direto.
5. `free -m` com a Steam aberta contra só o `umu-run`.

## Fontes

- AMD GPUOpen, custo do FSR 1: https://gpuopen.com/fidelityfx-superresolution/
- Notebookcheck, Vega 8 do 4700G a 2,4 GHz: https://www.notebookcheck.net/AMD-Ryzen-7-4700G-Vega-8-iGPU-overclocked-to-a-stunning-2-4-GHz-nearly-matches-the-NVIDIA-GeForce-GTX-1050-in-3DMark-Fire-Strike.482387.0.html
- Tom's Hardware, 4750G com overclock (iGPU 2400 MHz, DDR4-4000): https://www.tomshardware.com/reviews/amd-ryzen-7-pro-4750g-renoir-review/3
- iXBT, 4750G com memória de 2400 a 4000: https://www.ixbt.com/live/comments/1493088
- Guru3D, especificação do 4650G (Vega 7 a 1900 MHz): https://www.guru3d.com/articles-pages/amd-ryzen-5-pro-4650g-renoir-apu-review,1.html
- GamingOnLinux, lsfg-vk 2.0: https://www.gamingonlinux.com/2026/09/lossless-scalings-frame-generation-for-linux-lsfg-vk-2-0-is-out-now/
- SteamDeckHQ, lsfg-vk 2.0: https://steamdeckhq.com/news/lsfg-vk-lossless-scaling-huge-2-0-0-release/
- AnandTech, FP16 da Vega contra GCN 3/4: https://at-web1.www.anandtech.com/show/11717/the-amd-radeon-rx-vega-64-and-56-review/4
- LWN, patch de EPP boost por núcleo (Steam Deck, CPU e GPU no mesmo orçamento): https://lwn.net/Articles/1085871/
- HotHardware, o mesmo patch: https://hothardware.com/news/amd-linux-patch-dramatically-reduces-game-stutters-on-steam-deck
- drm/amd #1313, Renoir com FCLK/MCLK invertidos: https://gitlab.freedesktop.org/drm/amd/-/issues/1313
- drm/amd #1146, Picasso preso em 200 MHz e 30 FPS: https://gitlab.freedesktop.org/drm/amd/-/issues/1146
- Kernel, controles de energia do amdgpu (OD_SCLK em APU): https://docs.kernel.org/6.10/gpu/amdgpu/thermal.html
- Kernel, parâmetros do amdgpu (gttsize obsoleto, sg_display): https://docs.kernel.org/next/gpu/amdgpu/module-parameters.html
- Patch do GTT em 3/4 da RAM e o limite de 50% do TTM: https://lists.freedesktop.org/archives/amd-gfx/2022-May/079460.html
- amd-gfx, mar 2026, "NO-GO" pra mudar os 50%: https://go.mail-archive.com/amd-gfx@lists.freedesktop.org/msg139734.html
- LKML, gttsize alto causando atraso de entrada num Cezanne: https://lkml.indiana.edu/hypermail/linux/kernel/2503.2/00299.html
- Jeff Geerling, ttm.pages_limit no lugar do gttsize: https://www.jeffgeerling.com/blog/2025/increasing-vram-allocation-on-amd-ai-apus-under-linux/
- TechSpot, tamanho do UMA no Raven Ridge: https://www.techspot.com/article/1578-amd-raven-ridge-reserved-memory-explainer/
- Configuração do DXVK (dxgi.maxDeviceMemory): https://raw.githubusercontent.com/doitsujin/dxvk/master/dxvk.conf
- README do umu-launcher: https://cdn.jsdelivr.net/gh/open-wine-components/umu-launcher@main/README.md
- README do gamescope (embutido x aninhado): https://github.com/ValveSoftware/gamescope
- Notebookcheck, modo Xbox: menos RAM, mesmo FPS: https://www.notebookcheck.net/Windows-11-Xbox-mode-uses-less-RAM-vs-stock-Windows-11-but-it-doesn-t-result-in-more-gaming-performance.1322584.0.html
- GamingOnLinux, Proton-CachyOS 11 com OptiScaler: https://www.gamingonlinux.com/2026/05/proton-cachyos-11-adds-initial-optiscaler-integration-and-lots-of-other-fixes/page=1/
- GamingOnLinux, fim do AMDVLK: https://www.gamingonlinux.com/2025/09/amdvlk-has-been-discontinued-as-amd-are-throwing-their-full-support-behind-radv
- NixOS Discourse, estalo do Wine e quantum do PipeWire: https://discourse.nixos.org/t/fix-for-wine-audio-crackling-on-nixos-pipewire-quantum/73309
- TechSpot, dmemcg / correção de VRAM da Valve: https://www.techspot.com/news/112045-valve-engineer-develops-linux-vram-fix-boosts-gaming.html
- Mixed News, anti-lag no RADV (sem medição): https://mixed-news.com/en/mesa-radv-vk-amd-anti-lag-deletes-implicit-layer/
- niri, issue de tearing (problema local, sem recurso de tearing): https://github.com/niri-wm/niri/issues/2205
- void-packages (gamescope 3.17.1, MangoHud 0.8.4, vkBasalt, scx 1.1.3, mesa 26.2.8, niri 26.04; sem lsfg-vk e umu-launcher): https://github.com/void-linux/void-packages/tree/master/srcpkgs
