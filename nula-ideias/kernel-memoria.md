# NulaOS: kernel, agendador, memória e I/O (pesquisa de 12 dez 2026)

Foco: deixar o Nula leve parado e bom em jogo, no Ryzen 5 4600G jogando na Vega 7 (APU, sem placa de vídeo).
Já li o `nula-gamer`, o `nula-tune`, o `nula-jogos` e dei grep no `RUST-MELHORIAS.md`, então nada daqui repete
o que já está lá (scx_lavd/bpfland/cosmos/flash/loader, THP defer+madvise, zram lz4+recompressão, NVMe sem escalonador,
RCU_LAZY, autogroup desligado, HZ, mitigations=off, KSM, DAMON_RECLAIM etc.). Quando uma ideia mexe em algo já feito, eu aviso.

> **Aviso importante antes de tudo:** os READMEs do `nula-gamer` e do `nula-jogos` foram escritos pra **RX 580**.
> Se o PC agora joga só na Vega 7, a parte de GPU do `nula-gamer` (limite em `power1_cap`, tabela de perfis do Polaris)
> precisa de um caminho pra APU, e o item 303 da lista (UMA no mínimo) fica errado. Ver ideia 6.

## Descoberta que muda tudo: o kernel padrão do Void não tem sched_ext

Baixei os `.config` oficiais do void-packages (master, 12 dez 2026):

| Pacote | Versão | `SCHED_CLASS_EXT` | `NTSYNC` | Preempção | `LRU_GEN` | `CGROUP_DMEM` | `UCLAMP_TASK` |
|---|---|---|---|---|---|---|---|
| `linux` (meta, o padrão) → `linux6.18` | 6.18.67 | **não** | sim | voluntary (dinâmica) | sim, ligado | não | não |
| `linux7.3` | 7.3.8 | **sim** | sim | full (dinâmica) | sim, ligado | não | não |

Ou seja: hoje, com o kernel padrão, o `scx_lavd --performance` do modo jogo **não carrega** (o `nula-gamer checar` deve
mostrar isso). O Void já empacota o `scx` 1.1.3 (com serviço de core do runit pra montar o que o sched_ext precisa).

---

## Ranking (ganho ÷ risco)

### 1. Trocar o kernel padrão do Nula pro `linux7.3` do Void
- **O que é:** o NulaOS depender de `linux7.3` em vez do meta `linux` (que aponta pro 6.18). Guardar o 6.18 como reserva no boot.
- **Ganho:** destrava o sched_ext (sem ele, o modo jogo do `nula-gamer` fica só no EEVDF) e traz as mudanças de agendador do 7.3
  ("flatten the pick", de Peter Zijlstra). No teste dele, i7-2600K + RX 580, Shadows: Awakening pelo Proton, com 8 loops
  de CPU rodando junto e a fatia do jogo encurtada: **FPS mínimo 3,8 → 20,6, médio 48 → 57,2, pior quadro 107,4 → 37,2 ms**.
  Também traz a melhoria de VRAM da Valve no TTM (ver ideia 10).
- **Custo/risco:** baixo. É pacote oficial do Void, sem compilar nada. Risco de regressão de driver em kernel novo, por isso a reserva.
- **Empacotar:** no meta-pacote do Nula, `depends="linux7.3 scx"`; o `nula-gamer checar` já diz se o sched_ext subiu.
- **Novo?** Sim. O README do `nula-gamer` supõe "kernel com sched_ext", mas o padrão do Void não tem.
- **Honestidade:** o número grande é com carga pesada artificial e fatia curta junto (ideia 2). Sem carga de fundo, a diferença tende a ser pequena.

### 2. Fatia curta pro jogo no EEVDF (`sched_setattr` com `sched_runtime`)
- **O que é:** desde o 6.12, um processo comum (SCHED_OTHER) pode pedir uma fatia menor de CPU pelo `sched_attr.sched_runtime`
  (limite de 0,1 a 100 ms). Fatia menor = o jogo é atendido mais cedo quando acorda. O `nula-gamer` já mexe em todas as threads
  do jogo (nice -5, ionice); dá pra somar um `sched_setattr` com ~0,3 ms (um décimo da fatia base, que num 6c/12t fica perto de 3 ms).
- **Ganho:** é exatamente o teste da ideia 1 (min 3,8 → 20,6 FPS; média de quadro 34,5 → 19,5 ms). É o maior ganho comprovado
  desta lista pra **1% low com coisa rodando no fundo** (Steam baixando, navegador, compilação).
- **Custo/risco:** baixo a médio. Mais preempções = um pouco mais de troca de contexto. O próprio commit avisa que fatia pequena
  demais causa "preempções indevidas". Só vale com o EEVDF; com sched_ext carregado quem decide é o scx.
- **Empacotar:** código Rust no `nula-gamer` (`libc::syscall(SYS_sched_setattr, …)`), configurável em `/etc/nula-gamer.conf`
  (`fatia_jogo_us = 300`, 0 desliga). O valor original volta no `restaurar` (passar `sched_runtime = 0` devolve o padrão).
- **Novo?** Sim (0 ocorrências de slice/sched_runtime na lista).
- **Honestidade:** medido no kernel com o "flatten the pick" (7.3). Num 6.18 o efeito da fatia sozinha não foi medido.

### 3. Escolher o agendador do modo jogo medindo, não por fama (EEVDF+fatia × scx_lavd)
- **O que é:** o `nula-gamer` hoje liga `scx_lavd --performance` no modo jogo. Os números de 2025–2026 se contradizem:
  - LPC 2024 (Steam Deck, Tomb Raider): lavd gastou **16% menos energia** que o EEVDF, com FPS igual ou melhor.
  - Fórum do CachyOS (Ryzen 7 7700X, 165 Hz, vkmark com `stress-ng --cpu 32`): quadros perdidos por 1000:
    **BORE ligado 0,607**, kernel normal 5,268, BORE desligado 8,318. O `scx_lavd` melhorou a latência de acordar (p99 de 1658 → 138 µs)
    mas deixou o ritmo de quadros **16 vezes pior** que o normal. FPS médio igual em todos (164,7 × 164,8): o contador de FPS não mostra isso.
  - LPC 2025: o autor do lavd diz que ele só entende travas de futex, **não as do NTSYNC**, e que isso ainda é problema em jogo do Windows.
    O `nula-gamer` liga NTSYNC e lavd juntos.
- **Proposta:** um `nula-gamer bench` que roda o mesmo teste (vkmark ou o jogo com MangoHud) em EEVDF+fatia e em lavd, com e sem carga,
  e grava qual ganhou em `/etc/nula-gamer.conf`. Padrão sugerido até medir: **EEVDF + fatia curta** pros jogos com NTSYNC.
- **Custo/risco:** baixo (é teste); a troca de agendador já existe no daemon.
- **Novo?** O lavd já é item; o conflito lavd × NTSYNC e o dado do BORE são novos.
- **Honestidade:** o dado do fórum é de um usuário só, num teste sintético. Mas é o único com ritmo de quadros sob carga em desktop.

### 4. lavd em "autopilot" fixo: eco e jogo ao mesmo tempo, sem trocar de modo
- **O que é:** o modo padrão do `scx_lavd` (sem opção nenhuma) é o *autopilot*: ele escolhe sozinho entre economia, equilíbrio e
  desempenho pela carga, e faz "core compaction" (usa menos núcleos quando a carga é baixa). Isso é o "ser os dois ao mesmo tempo
  sem comando" que o Dani pediu, só que no agendador. Existe também `--autopower`, que segue o perfil de energia do sistema.
- **Ganho:** a fonte de energia é a mesma do item 3 (−16% no Tomb Raider). Não achei número de consumo parado em desktop.
- **Custo/risco:** médio. Se o teste do item 3 mostrar ritmo de quadros pior, não vale. Precisa do kernel da ideia 1.
- **Empacotar:** serviço runit `scx` rodando `scx_lavd` sem opções o tempo todo; o `nula-gamer` deixa de trocar de agendador
  e só mexe em EPP, GPU e prioridade.
- **Novo?** Sim (autopilot/autopower não aparecem na lista).

### 5. MGLRU com proteção contra travar (`min_ttl_ms = 1000`)
- **O que é:** o MGLRU já vem ligado no kernel do Void, mas a proteção contra *thrashing* fica em 0. Com
  `echo 1000 > /sys/kernel/mm/lru_gen/min_ttl_ms`, o kernel não joga fora o que foi usado no último 1 s; se não couber, chama o OOM.
- **Ganho:** o autor do MGLRU diz que N=1000 "normalmente elimina travadas intoleráveis por thrashing" (lag humano perceptível ~100 ms).
  O MGLRU em si (já ligado) deu no ChromeOS **−92% de CPU do kswapd e −47% no tempo de abrir apps**.
- **Custo/risco:** baixo. Pode matar processo um pouco antes; o earlyoom do `nula-tune` já está lá. Valor 3000 esconde mais lag,
  com mais risco de OOM cedo.
- **Empacotar:** uma linha no `run` do `/etc/sv/nula-zram` (não é sysctl, é sysfs) e opção em `/etc/nula-tune.conf`.
- **Novo?** Sim (0 ocorrências de MGLRU/lru_gen).

### 6. APU: memória de vídeo reservada (UMA) em 1–2 GB, não no mínimo, e caminho de GPU pra APU no `nula-gamer`
- **O que é:** o item 303 da lista manda pôr o UMA em 512 MB porque supunha os jogos na RX 580. Jogando na Vega 7, a AMD sugere
  1 a 2 GB. No Linux o resto vem do GTT (RAM comum), então FPS muda pouco, mas jogo que olha o tamanho da "VRAM" baixa textura:
  num 2200G, com 64 MB o jogo pôs textura no mínimo e com 256 MB ficou normal (comentário no Phoronix).
  O kernel novo expõe `uma/carveout` no sysfs do amdgpu pra trocar pelo sistema, se a BIOS suportar.
- **Ganho:** compatibilidade e textura certa; FPS igual ou pouco melhor. Custa 1–2 GB de RAM sempre (de 16 GB).
- **Custo/risco:** baixo, mas é BIOS. A parte de GPU do `nula-gamer` (power cap, perfis do Polaris) precisa de um teste no Renoir:
  o APU tem outra tabela de perfis e pode não ter `power1_cap`.
- **Novo?** Corrige o item 303 pro caso só-APU.
- **Honestidade:** não achei benchmark moderno de tamanho de UMA no Linux. É recomendação da AMD + relato.

### 7. Preempção: deixar `full` no Nula (não ir pro `lazy`)
- **O que é:** no Linux 7.0+ só sobram `full` e `lazy` no x86; o `linux7.3` do Void vem em `full` e aceita `preempt=lazy` no boot.
  O `lazy` é o recomendado pra servidor (mais vazão), o `full` responde mais rápido.
- **Ganho:** nenhum número de jogo publicado. Num teste de rede em VM, o `lazy` derrubou a vazão em até 50% em certos casos.
- **Proposta:** manter `full` (já é o padrão do 7.3) e não pôr `preempt=` na linha do kernel. Se quiser testar, usar o `nula-gamer bench`.
- **Novo?** Parcial (a lista sugeria testar `preempt=full`; no 7.3 ele já é o padrão).

### 8. Kernel próprio "linux-nula" só com um fragmento de config (quando valer a pena)
- **O que é:** compilar o `linux7.3` do Void com poucas mudanças em vez de um kernel tipo CachyOS inteiro:
  `CONFIG_CGROUP_DMEM=y` (ideia 10), `CONFIG_UCLAMP_TASK=y` (deixa dar piso/teto de clock por processo: jogo com piso alto,
  fundo com teto baixo, os dois ao mesmo tempo) e, opcional, o patch BORE.
- **Ganho:** BORE: ver números do item 3 (0,6 × 5,3 quadros perdidos por mil, com CPU sobrecarregada). AutoFDO+ThinLTO+Propeller
  no kernel deram 2,2–10,6% em testes que vivem no kernel (rede, UnixBench); jogo passa quase todo o tempo fora do kernel, então espere ~0.
- **Custo/risco:** alto. Compilar e manter um kernel a cada atualização; perde as correções rápidas do Void.
- **Novo?** O BORE e o uclamp são novos; kernel próprio já era sugestão vaga no README do gamer.
- **Honestidade:** só faça depois de medir as ideias 1–3. Se EEVDF+fatia resolver, o BORE sobra.

### 9. I/O: manter NVMe sem escalonador; Kyber só se engasgar com download
- **O que é:** o CachyOS trocou o padrão do NVMe de `none` pra Kyber em abril de 2026 "pra responder melhor", sem publicar número.
  Um usuário viu a escrita sequencial cair de ~12 GB/s pra menos de 4 GB/s com Kyber.
- **Proposta:** manter o item 121 (`none`). Se o jogo engasgar com a Steam baixando, testar `kyber` só naquele disco.
- **Novo?** Só o aviso sobre a mudança do CachyOS.

### 10. Memória de vídeo da Valve (cgroup `dmem`) num daemon Rust pro runit
- **O que é:** a Valve fez o kernel dar prioridade de VRAM ao jogo em primeiro plano (cgroup `dmem` + mudança no TTM, no 7.3).
  O ajudante deles (dmemcg-booster) e o do KDE dependem do systemd. O `nula-gamer` poderia criar o cgroup do jogo e escrever
  `dmem.min`/`dmem.low` sozinho.
- **Ganho:** numa RX 6500 XT de 4 GB: Alan Wake II **14 → 41 FPS** (1% low 12 → 28), RE Requiem 1% low 36 → 56; Cyberpunk, Hogwarts
  e Death Stranding 2 quase iguais. **Em iGPU, ganho mínimo**: a VRAM e o GTT moram na mesma RAM (PC Gamer, sobre o Steam Deck).
- **Custo/risco:** alto pra pouco ganho no 4600G: precisa de kernel próprio (o Void não liga `CGROUP_DMEM`) e de cgroup v2 montado no runit.
- **Novo?** Sim. Só vale de verdade se voltar a ter placa de vídeo com pouca VRAM.

### 11. Nada de zswap: o zram do `nula-tune` já está certo
- **O que é:** o artigo de 2026 do Chris Down (Meta) diz "na dúvida, zswap", mas deixa o zram pra quem não tem swap em disco e usa um
  daemon de OOM, que é o caso do Nula. Ele também confirma o `page-cluster = 0` do `nula-tune` (o padrão lê 8 páginas à toa no zram).
  Detalhe: o kernel do Void vem com `lzo` como padrão do zram; o `nula-tune` já troca pra zstd.
- **Ganho:** nenhum a mais; é confirmação. Não ponha swap em disco atrás do zram (já está no "não vale" da lista).

---

## De olho (ainda sem número pra entrar)
- **scx_cake** (1.4.3): novo agendador sched_ext "feito pra jogo e bom no uso normal". Não publica benchmark no README. Testar no `nula-gamer bench` quando sair no pacote `scx` do Void.
- **Proxy execution e travas do NTSYNC no lavd:** o autor do lavd colocou como trabalho futuro. Se sair, o conflito do item 3 some.

## Resumo dos números
| # | Ideia | Número principal | Risco |
|---|---|---|---|
| 1 | Kernel `linux7.3` | destrava o sched_ext; min FPS 3,8 → 20,6 sob carga (com 2) | baixo |
| 2 | Fatia curta pro jogo | quadro médio 34,5 → 19,5 ms, pior 107 → 37 ms | baixo–médio |
| 3 | Escolher agendador medindo | BORE 0,6 × lavd 16x pior em ritmo de quadros; lavd −16% energia | baixo |
| 4 | lavd autopilot fixo | −16% energia (Steam Deck) | médio |
| 5 | MGLRU min_ttl 1000 | "elimina lag intolerável"; MGLRU −92% kswapd | baixo |
| 6 | UMA 1–2 GB na APU | textura certa; sem FPS medido | baixo |
| 7 | Preempção full | sem número de jogo | nenhum |
| 8 | Kernel com fragmento | BORE; AutoFDO ~0 em jogo | alto |
| 9 | NVMe `none` | Kyber derrubou 12 → <4 GB/s num relato | nenhum |
| 10 | dmem da Valve | 14 → 41 FPS em placa de 4 GB; ~0 em iGPU | alto |
| 11 | Manter zram | confirmação | nenhum |

## Fontes
- Config do kernel do Void (6.18 e 7.3) e template do scx: https://raw.githubusercontent.com/void-linux/void-packages/master/srcpkgs/linux6.18/files/x86_64-dotconfig , https://raw.githubusercontent.com/void-linux/void-packages/master/srcpkgs/linux7.3/files/x86_64-dotconfig , https://raw.githubusercontent.com/void-linux/void-packages/master/srcpkgs/scx/template
- Phoronix, agendador do Linux 7.3: https://www.phoronix.com/news/Linux-7.3-Scheduler
- Teste do "flatten the pick" com fatia curta: https://www.webpronews.com/peter-zijlstras-scheduler-patches-aim-to-fix-linux-gaming-stutters-on-aging-hardware/ e https://itsfoss.com/news/linux-scheduler-patch-gaming-old-hardware.md
- Notebookcheck (min 4 → 29, média 47,5 → 59,2): https://www.notebookcheck.net/Linux-7-3-patch-brings-7x-higher-minimum-FPS-in-games-running-on-old-hardware.1373432.0.html
- Commit da fatia por tarefa (sched_runtime, 0,1–100 ms): https://lkml.rescloud.iu.edu/2408.2/02021.html
- Fórum CachyOS, BORE × lavd com vkmark: https://discuss.cachyos.org/t/kernels-trying-to-understand/24023
- LPC 2024, scx_lavd: https://lpc.events/event/18/contributions/1713/attachments/1425/3058/scx_lavd-lpc-mc-24.pdf
- LPC 2025, lavd e NTSYNC: https://lpc.events/event/19/contributions/2150/attachments/1951/4162/Steps_Towards_a_Gaming_Optimized_Schedule-lpc2025.pdf e https://lwn.net/SubscriberLink/1051430/0c4c1ec3066db987/
- Opções do scx_lavd (autopilot, autopower, core compaction): https://docs.rs/crate/scx_lavd/1.0.17/source/src/main.rs e https://www.igalia.com/downloads/slides/ChangwooMin-TheCurrentStatusAndFutureDirectionOfTheLAVDScheduler.pdf
- scx_cake: https://docs.rs/crate/scx_cake/latest/source/README.md
- Preempção no 7.0: https://phoronix.com/news/linux-restrict-preempt-modes ; lazy × full: https://lkml.iu.edu/2602.3/01155.html ; parâmetro `preempt=`: https://raw.githubusercontent.com/torvalds/linux/master/Documentation/admin-guide/kernel-parameters.txt
- MGLRU min_ttl_ms: https://lore.kernel.org/linux-mm/20220918080010.2920238-12-yuzhao@google.com/ ; números do ChromeOS: https://www.collabora.com/news-and-blog/news-and-events/kernel-61-multi-generational-improvements.html
- zram × zswap: https://chrisdown.name/2026/03/24/zswap-vs-zram-when-to-use-what.html
- UMA/carveout no amdgpu: https://www.kernel.org/doc/html/v7.4-rc2/gpu/amdgpu/driver-misc.html ; discussão do 2200G: https://www.phoronix.com/forums/forum/hardware/processors-memory/1008725-ryzen-3-2200g-video-memory-size-testing-on-linux?p=1008839
- Kyber no CachyOS: https://phoronix.com/news/cachyos-april-2026 , https://discuss.cachyos.org/t/nvme-kyber-performance/33388 , https://discuss.cachyos.org/t/adios-plus-kyber/28613
- AutoFDO/Propeller no kernel: https://discourse.llvm.org/t/optimizing-the-linux-kernel-with-autofdo-including-thinlto-and-propeller/79108 e https://www.cachyos.org/blog/2411-kernel-autofdo
- VRAM da Valve: https://tomshardware.com/software/linux/valve-vram-hack-may-improve-gaming-on-4gb-gpus-testing-showed-mixed-results-in-select-titles-with-fps-almost-tripling-in-certain-games , https://www.pcgamer.com/software/operating-systems/the-latest-steamos-beta-update-includes-a-performance-boost-for-gpus-with-limited-vram-though-devices-with-igpus-probably-wont-see-any-gains/ , https://www.phoronix.com/news/Linux-7.3-Improving-vRAM-Mgmt , https://phoronix.com/news/More-Aggressive-TTM-Linux-7.3 , https://itsfoss.com/news/linux-amd-gpu-vram-fix/
- amd-pstate (prefcore, EPP dinâmico): https://docs.kernel.org/7.3/admin-guide/pm/amd-pstate.html
