# Frente gamer: o que falta pro NulaOS ficar mais gamer

Alvo: Ryzen 5 4600G (Zen 2, 2 CCX de 3 núcleos, 8 MB de L3), RX 580 8 GB (Polaris, RADV), 16 GB.
Feito em 12 dez 2026, por cima do que já existe no `nula-gamer`, no `nula-jogos` (nula-turbo, META-50, PERFIS) e nos 505 itens do `RUST-MELHORIAS.md`. Nada aqui repete esses itens: onde um tema já estava coberto, eu só aponto o número do item.

**Onde medi:** máquina de nuvem, Xeon de 4 vCPUs em KVM, kernel 6.18, sem GPU. Tudo que diz "medido" foi medido **aqui**, e é um modelo do problema, não o jogo no teu PC. A VM tem ruído do host e a tradução de memória em dois níveis (EPT), então os números absolutos não valem pro 4600G; a direção e a ordem de grandeza valem. Os códigos estão em `frente-gamer-medicoes/`.

## Resumo em ordem de ganho por esforço

| # | Ideia | Onde entra | Ganho | Medido? | Esforço | Risco |
|---|---|---|---|---|---|---|
| 1 | Núcleo do barulho: sistema num núcleo, jogo nos outros 5 | nula-gamer, sozinho | quadro médio −36%, p99 −45% (modelo) | medido (modelo) | médio | baixo |
| 2 | Folga de timer 1 ns nas threads do jogo | nula-gamer, sozinho | acordar −45 µs no p50 (−24%) | medido | baixo | baixo |
| 3 | Fila de quadros 1 no DXVK nos competitivos | nula-turbo, por jogo | até −2 quadros de atraso preso na GPU (−33 ms a 60 FPS) | estimado | baixo | baixo |
| 4 | MGLRU com proteção de 1 s + kswapd mais cedo | nula-gamer, sozinho | some a travada de vários segundos quando a RAM enche | estimado | baixo | baixo |
| 5 | Pré-carga aprendida dos arquivos do jogo | nula-gamer, sozinho | carregamento −30% (modelo) | medido (modelo) | alto | baixo |
| 6 | Páginas grandes só no jogo (MADV_COLLAPSE de fora) | nula-gamer, sozinho | leitura aleatória −29% (modelo) | medido (modelo) | médio | médio |
| 7 | GPU em `high` nos jogos com limite de FPS | nula-gamer, por jogo | frametime reto em carga baixa | estimado | baixo | médio (energia) |
| 8 | Sem CC6 durante o jogo (PM QoS) | nula-gamer, opt-in | corta atrasos de até 500 µs com tudo parado | estimado | baixo | médio |
| 9 | `WINE_CPU_TOPOLOGY` casando com o núcleo do barulho | nula-turbo | o jogo não cria thread pra núcleo que não vai ganhar | estimado | baixo | baixo |
| 10 | `vm.stat_interval=10` no jogo | nula-gamer, sozinho | menos acordadas do kernel em todo núcleo | estimado | trivial | baixo |
| — | Fatia curta do EEVDF nas threads do jogo | — | **sem ganho** | medido | — | descartada |

---

## 1. Núcleo do barulho (a forma certa de usar os CCX)

**Veredito sobre prender o jogo num CCX:** já está no META-50 (camada 11, −15 a +5%) e no item 384. Não repito. No Renoir, cortar o jogo pra 3 núcleos custa mais do que a troca entre CCX. O que funciona é o contrário: **tirar o barulho de perto do jogo**.

**O que fazer:** no modo jogo, o nula-gamer escolhe o último núcleo físico (no 4600G, normalmente as CPUs `5,11`; ler de `cpu*/topology/thread_siblings_list`, nunca supor) e:
- jogo (todas as threads): afinidade em todas as outras CPUs (`0-4,6-10`);
- processos do usuário que não são jogo (navegador, Discord, Steam e `steamwebhelper`, compilação, sincronização): afinidade `5,11`. Ficam de fora: o niri, o PipeWire e o próprio daemon;
- workqueues sem dono do kernel (escrita em disco, compressão do Btrfs): `/sys/devices/virtual/workqueue/cpumask = 820` (bits 5 e 11);
- interrupções do NVMe/SATA: `/proc/irq/<n>/smp_affinity_list = 5,11`. **A GPU e o USB (mouse) ficam onde estão**, perto do jogo: a interrupção da GPU é o que acorda a thread de render e a do USB traz o clique.

Tudo volta ao sair do modo jogo (o diário de originais do daemon já serve).

**Medido aqui (modelo de jogo):** 3 threads que trabalham 2 ms por quadro e esperam a mais lenta (como um sistema de jobs de motor de jogo), com barulho de fundo (2 processos de CPU a 40% e 1 de memória), 4 rodadas de 1500 quadros:

| arranjo | quadro médio | p99 |
|---|---|---|
| jogo e barulho soltos | 3,55 a 3,72 ms | 7,87 a 7,94 ms |
| jogo em 0-2, barulho só na CPU 3 | **2,29 a 2,37 ms** | **4,24 a 4,42 ms** |
| barulho preso na CPU 3, mas jogo solto | 2,39 a 3,94 ms | 4,65 a 7,80 ms |

A última linha é a lição: **prender só o barulho não basta**. Se o jogo continua podendo cair no núcleo do barulho, uma thread do jogo fica presa lá e o quadro inteiro espera por ela. Tem que separar os dois lados.

**No 4600G (estimativa):** o barulho real de desktop é bem mais leve que esse modelo, então o ganho deve ficar no 1% low (alguns por cento), quase nada no FPS médio. Perde-se 1 núcleo de 6 pro jogo: jogo que usa os 12 threads a 100% pode perder até ~8%. Por isso o daemon deve ter a opção por jogo e começar ligado só quando há processo pesado de fundo (ex.: CPU de fundo acima de 5% nos últimos 10 s).

**Fontes:** [kernel: afinidade de IRQ](https://docs.kernel.org/7.0/core-api/irq/irq-affinity.html), [kernel: workqueue](https://docs.kernel.org/_sources/core-api/workqueue.rst.txt). O arquivo `workqueue/cpumask` existe no 6.18 (conferido aqui).

**Risco:** baixo. Anti-cheat pode reclamar de afinidade mexida no processo do jogo (o nula-win já avisa disso no Windows); no Linux, o jogo nativo com VAC não liga. Com o scx_lavd, a afinidade é respeitada.

## 2. Folga de timer de 1 ns nas threads do jogo

**O problema:** todo processo normal no Linux tem 50 µs de "folga de timer": o kernel pode atrasar um `sleep` em até 50 µs pra juntar acordadas e economizar energia. Limitador de FPS do jogo, do DXVK e do Wine dorme até a hora do próximo quadro, então cada quadro sai um pouco atrasado e com variação.

**O que fazer:** quando o jogo é detectado, o nula-gamer escreve `1` em `/proc/<tid>/timerslack_ns` **de cada thread** (lista em `/proc/<pid>/task/`). Conferido aqui:
- escrever em `/proc/<pid>/timerslack_ns` muda **só a thread principal**; as outras continuam em 50000;
- thread nova herda o valor de quem a criou; as que nascem de outras threads o daemon pega pelo aviso de fork do netlink, que ele já escuta;
- precisa de CAP_SYS_NICE (o daemon roda como root).

**Medido aqui:** limitador de 144 FPS (acorda em hora marcada a cada 6,94 ms), 1500 quadros, 3 rodadas:

| folga | atraso médio | p50 | p99 |
|---|---|---|---|
| 50 µs (padrão) | 215 a 272 µs | 192 a 201 µs | 1.026 a 1.453 µs |
| 1 ns | 168 a 184 µs | 144 a 157 µs | 597 a 837 µs |

O p50 cai ~45 µs, exatamente a folga. O resto do atraso aqui é da VM; num PC de verdade a base é bem menor e a folga pesa mais na conta.

**No 4600G (estimativa):** não muda FPS médio. Deixa o ritmo dos quadros mais regular em jogo com limite de FPS (que é o recomendado com FreeSync, item 304). Gasto de energia desprezível, porque só vale pras threads do jogo.

**Fonte:** [man proc_pid_timerslack_ns](https://man7.org/linux/man-pages/man5/proc_pid_timerslack_ns.5.html), [man PR_SET_TIMERSLACK](https://www.man7.org/linux/man-pages/man2/PR_SET_TIMERSLACK.2const.html).
**Risco:** baixo. Threads em tempo real (SCHED_FIFO/RR) ignoram a folga.

## 3. Fila de quadros 1 no DXVK nos jogos competitivos

**O que fazer:** nos jogos D3D9/10/11 competitivos que ficam presos na RX 580, abrir com
`DXVK_CONFIG="dxgi.maxFrameLatency = 1; d3d9.maxFrameLatency = 1"`.
Por padrão o D3D deixa a CPU preparar até 3 quadros à frente da GPU. Preso na GPU, cada quadro na fila é um quadro de atraso entre o clique e a tela.

**Onde entra:** variável de ambiente só pega quando o jogo abre, então é no **nula-turbo** (opção nova `--latencia`, e no `--auto` dos jogos competitivos que rodam pelo Proton). O daemon não consegue fazer depois.

**Ganho (estimativa):** de 3 pra 1 na fila, até 2 quadros a menos de atraso quando a GPU é o limite: até ~33 ms a 60 FPS, ~17 ms a 120 FPS. Preso na CPU (CS2 com tudo no mínimo), quase nada muda. Pode custar uns poucos por cento de FPS, porque CPU e GPU trabalham menos em paralelo.

**Fonte:** [Microsoft: SetMaximumFrameLatency, padrão 3](https://learn.microsoft.com/en-us/windows/win32/api/DXGI/nf-dxgi-idxgidevice1-setmaximumframelatency), [guia de opções do dxvk.conf (fork dxvk-gplall)](https://github.com/Digger1955/dxvk-gplall/wiki/dxvk.conf-Options-Guide).
**Não confundir** com o fork de baixa latência do DXVK (item 360) nem com LatencyFleX (item 306): isso aqui é opção do DXVK oficial, sem instalar nada. Jogo DX12 controla a própria fila; não se aplica. Com FreeSync e limite de FPS abaixo do teto (item 304), a fila já fica quase vazia e o ganho some.
**Risco:** baixo. Se o FPS cair muito num jogo, tirar.

**De olho:** o DXVK 3.2 (26 nov 2026) trouxe `VK_EXT_present_timing` pra ritmar melhor os quadros, e o Mesa tem o lado do driver desde o 26.1 ([Phoronix: DXVK 3.2](https://phoronix.com/news/DXVK-3.2-Released), [Phoronix: present timing no Mesa](https://www.phoronix.com/news/Mesa-VK_EXT_present_timing)). Falta o niri anunciar o protocolo de tempo de commit do Wayland. Quando tiver, vale medir.

## 4. MGLRU com proteção de 1 s e kswapd acordando mais cedo

**O problema:** 16 GB com jogo pesado + navegador + Discord enche a RAM. Quando enche, o kernel começa a jogar fora páginas que o jogo vai usar de novo logo em seguida (thrashing) e a thread do jogo para pra liberar memória ela mesma. Isso é a travada de 1 a 5 s no meio da partida.

**O que fazer no modo jogo** (o nula-gamer já tem `arquivos_jogo` e `sysctl_jogo`, então é só config):
- `/sys/kernel/mm/lru_gen/min_ttl_ms = 1000`: o que foi usado no último 1 s não é despejado; se não couber, o OOM mata alguém em vez de travar tudo;
- `vm.watermark_scale_factor = 200` (padrão 10): o kswapd começa a liberar memória em segundo plano com folga maior, antes que a thread do jogo tenha que fazer isso.

**Ganho (estimativa):** a doc do kernel diz que `N=1000` "costuma eliminar as travadas intoleráveis por thrashing". Não muda FPS com RAM sobrando; só age quando ela acaba.
**Fonte:** [kernel: Multi-Gen LRU, prevenção de thrashing](https://docs.kernel.org/7.0/admin-guide/mm/multigen_lru.html), [kernel: sysctl vm](https://docs.kernel.org/admin-guide/sysctl/vm.html).
**Não medi aqui:** o kernel da nuvem veio sem MGLRU (`/sys/kernel/mm/lru_gen` não existe). O daemon deve conferir se o arquivo existe e se `enabled` não é 0.
**Risco:** baixo, com um cuidado: com OOM mais cedo, quem morre tem que ser o navegador e não o jogo. Combinar com o nula-oom/bustd dando `oom_score_adj` negativo pro jogo. Não ir acima de 1000.

**Sobre "desligar a compressão do zram no jogo":** não dá. O algoritmo do zram só troca com o dispositivo vazio. O caminho é o item 209 (lz4 primeiro, zstd depois) mais esta proteção.

## 5. Pré-carga aprendida dos arquivos do jogo

**O que fazer:** na primeira vez que o jogo abre, o nula-gamer grava **quais pedaços de quais arquivos** entraram no cache durante os primeiros ~90 s (tracepoint `mm_filemap_add_to_page_cache`, filtrado pelos PIDs do jogo, ou `mincore` nos arquivos que o jogo abriu). Inclui o cache de shader do Mesa e o `shadercache/<appid>` da Steam. Nas próximas vezes, assim que o exec do jogo chega pelo netlink, ele dispara `posix_fadvise(WILLNEED)` desses pedaços em 8 threads, na ordem gravada.

É o que o ChromeOS e o Android fazem no boot, e o do Android é um daemon em Rust.

**Medido aqui (modelo):** 300 arquivos de 64 KB a 16 MB, jogo lendo pedaços de 16 KB espalhados (como um .pak), um de cada vez, cache frio, 4 rodadas:

| | tempo |
|---|---|
| sem pré-carga | 0,42 a 0,55 s |
| pré-carga dos **pedaços gravados**, 8 threads | **0,32 a 0,38 s (−30%)** |
| pré-carga dos **arquivos inteiros** | 0,51 a 0,61 s (sem ganho) |
| leitura sequencial de 3,6 GB, sem e com pré-carga do arquivo inteiro | 3,71 a 4,35 s contra 3,85 a 4,15 s (sem ganho) |

Conclusão: arquivo inteiro não adianta, porque o readahead do kernel já dá conta do sequencial e ler o que o jogo não usa só ocupa o disco. O ganho vem de gravar **os pedaços exatos** e pedir em paralelo, enchendo a fila do disco que o jogo usa um pedido por vez.

**No 4600G (estimativa):** no NVMe, 10 a 30% menos tempo nas telas de carregamento que leem muitos pedaços espalhados; quase nada em jogo que lê arquivos grandes em sequência. Em SSD SATA ou HD, mais. Na referência, o ureadahead deu ~20% de boot mais rápido no ChromeOS e o prefetch do Android de 6 a 8%.
**Fonte:** [LPC 2025: prefetch no boot do Android](https://lpc.events/event/19/contributions/2154/attachments/1777/3850/LPC%20Presentation%20-%20Prefetch%20-%20Android%20boot.pdf).
**Risco:** baixo. Gasta RAM de cache (que o kernel solta sozinho). Não pré-carregar se a RAM livre estiver abaixo de ~2 GB. Regravar a lista quando o jogo atualizar.

## 6. Páginas grandes só no jogo, aplicadas de fora

**O contexto:** THP em `always` foi descartado no RUST-MELHORIAS (−3% em alguns testes e desperdício de memória), e o item 176 só deixa a compactação mais leve. Jogo do Wine não pede página grande, então no modo `madvise` ele nunca ganha.

**O que fazer:** ~60 s depois do jogo abrir (carregamento terminado), o nula-gamer lê `/proc/<pid>/smaps`, pega as regiões anônimas grandes que já estão quase todas na RAM (RSS ≥ 90% do tamanho, pra não inflar memória) e chama `process_madvise(pidfd, regiões, MADV_COLLAPSE)`. O kernel junta essas regiões em páginas de 2 MB. Isso funciona mesmo com THP em `madvise` ou `never` e não deixa o jogo esperando compactação, porque quem faz o trabalho é o daemon.

**Medido aqui:** um processo com 1 GiB de memória, outro processo (no papel do daemon) mandou juntar:
- `process_madvise(MADV_COLLAPSE)` levou **517 ms** de CPU do daemon pra 1 GiB, e `AnonHugePages` foi de 0 para 1.048.576 kB;
- leitura aleatória no 1 GiB: **21,2 a 21,7 ns** por leitura antes, **13,4 a 16,5 ns** depois (**−29%**).

**No 4600G (estimativa):** na VM a falta no TLB custa mais (tradução em dois níveis), então o ganho de verdade é menor. O Zen 2 tem 2048 entradas no TLB de segundo nível: com página de 4 KB elas cobrem 8 MB; com 2 MB, cobrem 4 GB. Em jogo preso na CPU com muita memória (simuladores, mundo aberto, Factorio, Minecraft com mods), espero de 0 a 5% no FPS. Preso na RX 580, nada.
**Fonte:** [kernel: Transparent Hugepage, MADV_COLLAPSE ignora o sysfs](https://docs.kernel.org/7.0/admin-guide/mm/transhuge.html).
**Risco:** médio. Os 0,5 s por GiB têm que rodar com o daemon em prioridade baixa e longe dos núcleos do jogo (no núcleo do barulho da ideia 1). Juntar exige memória livre em blocos de 2 MB; se faltar, o kernel só desiste daquela região. Por jogo, desligável.

## 7. GPU em `high` nos jogos com limite de FPS

**O problema:** com limite de FPS (o recomendado com FreeSync), a RX 580 fica em carga baixa, desce o clock e demora pra subir quando vem um quadro pesado. Resultado: frametime em serrote. No issue do drm/amd (numa RX 6800, mas o mecanismo é o mesmo), `high` deixou o gráfico de frametime reto.

**Atenção, achado novo:** prender estados com `pp_dpm_sclk` está **quebrado na Polaris** em kernel recente (7.0): a escrita "dá certo", mas o SMU recusa e a placa ignora. Então o caminho não é escolher estados, é `high`.

**O que fazer:** opção por jogo no nula-gamer, `gpu_nivel_jogo = high` (no lugar de `manual` + `3D_FULL_SCREEN`), só pros jogos com limite de FPS onde o MangoHud mostra a GPU abaixo de ~70%.
**Ganho (estimativa):** 1% low melhor nesses jogos; FPS médio igual. Sem número publicado.
**Fontes:** [drm/amd #1500](https://gitlab.freedesktop.org/drm/amd/-/issues/1500), [CachyOS: pp_dpm_sclk falha na Polaris](https://discuss.cachyos.org/t/amdgpu-pp-dpm-sclk-state-masking-silently-fails-on-polaris-gfx8-smu-returns-ret-255/30115) (relato de 21 mai 2026, sem confirmação de desenvolvedor).
**Risco:** médio. Mais watts e calor parado no menu. Combina mal com o undervolt agressivo: testar os dois juntos. Nunca global.

## 8. Sem CC6 durante o jogo (PM QoS)

**O que fazer (opt-in, pra testar):** no modo jogo, o daemon abre `/dev/cpu_dma_latency`, escreve um valor um pouco abaixo da latência do estado mais fundo (ler `/sys/devices/system/cpu/cpu0/cpuidle/state*/latency`; no Ryzen o `C2` do Linux é o CC6) e segura o arquivo aberto. Fechou, volta ao normal. Diferente de `idle=poll` (descartado) e do governador teo (item 180): só vale no jogo e só tira o sono mais fundo.
**Ganho (estimativa):** num Ryzen 5800X, uma interrupção externa chegou a atrasar mais de 500 µs quando **todos** os núcleos estavam em CC6. No jogo isso é raro (sempre tem alguém acordado), mas acontece em jogo leve com limite de FPS. Fonte: [lista do FreeBSD, Ryzen 5000](https://lists.freebsd.org/archives/cu/2021-December/001294.html).
**Não deu pra medir aqui:** a VM não expõe cpuidle.
**Risco:** médio. Mais consumo parado no jogo, e núcleos acordados podem tirar um pouco do boost dos outros. Medir com o turbostat e o MangoHud antes de ligar por padrão.

## 9. `WINE_CPU_TOPOLOGY` casando com o núcleo do barulho

Quando a ideia 1 está ligada, o jogo do Proton ainda acha que tem 12 threads e cria workers pra todas. No `nula-turbo`, junto com a ideia 1: `WINE_CPU_TOPOLOGY=10:0,1,2,3,4,6,7,8,9,10`. É ajuste de compatibilidade que o Proton já usa pra jogos que quebram com muitos núcleos ([GamingOnLinux](https://www.gamingonlinux.com/2024/03/proton-experimental-updated-for-the-finals-red-alert-2-deals-with-high-core-count-cpus/page=1/)).
**Ganho:** estimado, pequeno. **Risco:** baixo. Tem que ir junto com a afinidade, senão sobra núcleo sem uso.

## 10. `vm.stat_interval = 10` no modo jogo

O kernel atualiza as estatísticas de memória de cada CPU a cada 1 s, acordando todos os núcleos. Durante o jogo, 10 s basta. É ajuste comum em sistema de baixa latência, ganho pequeno e sem risco (as ferramentas de memória só ficam 10 s atrasadas). Entra no `sysctl_jogo`. [kernel: sysctl vm](https://docs.kernel.org/admin-guide/sysctl/vm.html).

## Descartada depois de medir: fatia curta do EEVDF

O kernel 6.12+ deixa cada thread pedir uma fatia menor (`sched_attr.sched_runtime`), o que devia fazer ela acordar mais rápido quando divide o núcleo com outro processo. Medi aqui com uma thread "de jogo" (acorda a cada 2 ms, trabalha 0,3 ms) presa no mesmo núcleo de um processo que gira sem parar, 2 rodadas:

| | p50 | p99 |
|---|---|---|
| padrão | 78 a 84 µs | 193 a 1.309 µs |
| **nice −5 (o que o nula-gamer já faz)** | 70 a 79 µs | **134 a 342 µs** |
| fatia 1 ms | 71 a 79 µs | 181 a 662 µs |
| fatia 0,3 ms | 78 a 81 µs | 830 a 875 µs |
| fatia 0,1 ms | 81 a 97 µs | 566 a 2.447 µs |

Fatia curta **piorou** o p99: a thread do jogo também é cortada mais cedo e perde o núcleo no meio do trabalho. O `nice -5` que já existe é o que funciona. Fica fora.

## Outras direções que você pediu pra conferir

- **RADV_PERFTEST na Polaris:** nada novo. `gpl` já é padrão, `nggc` e `emulate_rt` só existem no GFX10+, e a camada anti-lag do Mesa não mostrou ganho (lista de descartados do RUST-MELHORIAS). O que serve na RX 580 já está nos itens 109, 110, 305 e 378.
- **Cache de shader, Fossilize, DXVK/VKD3D GPL e async:** cobertos (110, 111, 112, 287, 378, dxvk-async descartado). A única coisa nova é pré-carregar o cache de shader do jogo junto com a ideia 5.
- **mitigations e preempt:** `mitigations=off`, `retbleed=ibpb` e `spec_rstack_overflow=ibpb` já descartados com número; `preempt=full` já está como sugestão no README do nula-gamer.
- **irqbalance:** item 294 (sem irqbalance). A ideia 1 só acrescenta onde pôr as interrupções.
- **Readahead e escalonador de I/O:** escalonador no item 121. Subir `read_ahead_kb` não entrou: a medida sequencial aqui não mostrou gargalo, o kernel já acompanha.

## O que o nula-gamer aplicaria sozinho quando o jogo abre

Já dá com a config de hoje (`sysctl_jogo` e `arquivos_jogo`):
```
sysctl_jogo = vm.compaction_proactiveness=0 vm.watermark_scale_factor=200 vm.stat_interval=10
arquivos_jogo = /sys/kernel/mm/lru_gen/min_ttl_ms=1000
```

Precisa de código novo no daemon (proposta de chaves):
```
timerslack_jogo = 1          # /proc/<tid>/timerslack_ns = 1 em cada thread do jogo, e nas novas pelo fork do netlink
nucleo_ruido = auto          # último núcleo físico (5,11 no 4600G):
                             #   jogo: afinidade 0-4,6-10
                             #   processos de fundo do usuário: afinidade 5,11 (menos niri, pipewire e o daemon)
                             #   /sys/devices/virtual/workqueue/cpumask = 820
                             #   /proc/irq/<nvme|ahci>/smp_affinity_list = 5,11 (GPU e USB ficam)
paginas_grandes = 60         # 60 s depois: process_madvise(MADV_COLLAPSE) nas regiões com RSS >= 90%
pre_carga = sim              # grava os pedaços lidos nos 90 s iniciais; nas próximas, WILLNEED em 8 threads
gpu_nivel_jogo_limitado = high   # só pros jogos listados (com limite de FPS)
latencia_cpu = nao           # opt-in: segura /dev/cpu_dma_latency abaixo da latência do CC6
```

No nula-turbo (variável que só pega na abertura do jogo):
```
--latencia   ->  DXVK_CONFIG="dxgi.maxFrameLatency = 1; d3d9.maxFrameLatency = 1"
--sem-ruido  ->  WINE_CPU_TOPOLOGY=10:0,1,2,3,4,6,7,8,9,10 (junto com nucleo_ruido)
```

## Como conferir no PC do Dani

Com o `ROTEIRO-JOGOS.md` e o MangoHud, ligando uma ideia por vez:
1. Ideia 1: CS2 ou Valorant com o navegador tocando vídeo e o Discord abertos. Olhar o 1% low.
2. Ideia 2: qualquer jogo com limite de FPS. Olhar o gráfico de frametime.
3. Ideia 3: jogo DX11 preso na GPU. Latência dá pra medir com a câmera lenta do celular (240 FPS) filmando mouse e tela.
4. Ideia 4: jogo pesado com 30 abas abertas. Contar as travadas.
5. Ideia 5: cronometrar a tela de carregamento na 2ª abertura depois de reiniciar o PC (cache frio).
6. Ideia 6: `grep AnonHugePages /proc/<pid>/smaps_rollup` e o FPS num jogo preso na CPU.
