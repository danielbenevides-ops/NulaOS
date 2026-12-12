# Frente "auto": leve e gamer ao mesmo tempo, sem comando

Pergunta: como o NulaOS fica econômico quando dá e cheio quando precisa, **sozinho**, sem lista de jogos
e sem `nula-gamer jogo`?

Resposta curta: trocar os 2 modos fixos por **4 estados com histerese** (ausente, eco, ativo, jogo) e,
dentro do jogo, um **controle de potência da GPU em 4 níveis** guiado pela ocupação real dela. O jogo é
achado **pelo uso de GPU de cada processo** (fdinfo do DRM), não pelo nome, e o daemon **lembra** cada
jogo pra entrar direto no exec da próxima vez.

Protótipo em `prototipo/` (cópia do nula-gamer 0.1; o original não foi tocado). Rust, só `libc`.

> **Medido x estimado.** Tudo que está como "medido" foi rodado nesta máquina de nuvem (Xeon 4 núcleos,
> kernel 6.18, **sem GPU e sem teclado**), contra um sysfs/proc de mentira montado igual ao PC do Dani.
> Consumo em watts, FPS e o comportamento real da RX 580 **não foram medidos**: são estimativa até rodar no PC.

---

## 1. O desenho recomendado

### Estados

| Estado | Quando entra | Quando sai | O que aplica (padrão) |
|---|---|---|---|
| **ausente** | sem teclado/mouse/controle há 300 s **e** sem som **e** CPU e GPU calmas | no primeiro toque (acorda na hora) | EPP `power`, boost **desligado**, GPU `POWER_SAVING` + limite 60% |
| **eco** | padrão | – | EPP `balance_power`, GPU `POWER_SAVING` (igual ao eco de hoje) |
| **ativo** | PSI da CPU ≥ 10% ou GPU ≥ 40% em **2 leituras seguidas** | PSI < 3% e GPU < 15% por **20 s seguidos** | EPP `balance_performance`, GPU no perfil padrão, limite de fábrica |
| **jogo(n)** | jogo detectado (nome, memória ou comportamento) | 10 s depois do último jogo fechar (igual hoje) | CPU sempre cheia (`performance`), scx_lavd, nice/ionice; **GPU por nível** |

Níveis do jogo (só a GPU muda; a CPU fica cheia porque é dela que vêm os picos de frametime):

| Nível | Limite de energia da GPU | Perfil da GPU |
|---|---|---|
| 3 (cheio) | fábrica | `3D_FULL_SCREEN` |
| 2 | 85% | `3D_FULL_SCREEN` |
| 1 | 70% | `BOOTUP_DEFAULT` (deixa o clock cair entre quadros) |
| 0 (leve) | 55% | `BOOTUP_DEFAULT` |

### Histerese (o que impede de ficar oscilando)

- **Subir é rápido, descer é lento.** Eco→ativo: 2 leituras quentes. Ativo→eco: 20 s calmo. Ausente→eco: 1 toque.
- **Faixa morta** entre os limiares de entrada e saída (PSI 10%/3%, GPU 40%/15%). Testado: PSI parado em 6%
  segura o ativo sem pular.
- **Controle de nível no jogo:** GPU ≥ 90% (leitura crua) → nível 3 na hora; ≥ 80% → sobe 1; < 55% (média) por
  15 s → desce 1. Baixar o limite deixa a GPU **mais** ocupada pro mesmo trabalho (clock menor), então isso é
  realimentação negativa: assenta entre 55% e 80% de ocupação e não fica batendo.
- **Jogo esquecido no menu** (ninguém mexe há 10 min, nem no controle): nível mínimo. O primeiro toque devolve.

### Sinais (todos verificados na documentação; custo medido no protótipo)

| Sinal | De onde | Custo | Observação |
|---|---|---|---|
| Ocupação da GPU | `device/gpu_busy_percent` (amdgpu; o SMU calcula) | 1 arquivo por leitura | pega a maior entre as placas (4600G tem iGPU + RX 580) |
| GPU por processo | `/proc/PID/fdinfo/N` do fd de `/dev/dri/*`: `drm-engine-gfx: <ns>` | só varre quando a GPU geral passa de 20% e ainda não tem jogo | Δns/Δt = fatia. Vídeo cai no motor `dec`, não no `gfx`: navegador tocando vídeo não vira jogo |
| Fila de CPU | `/proc/pressure/cpu`, `some avg10` | 1 arquivo | mede espera de verdade, melhor que load average |
| Presença do usuário | `/dev/input/event*` **sem ler tecla** | 1 `poll` com timeout 0 por leitura | ver truque abaixo |
| Som tocando | `/proc/asound/card*/pcm*p/sub*/status` = `RUNNING` | ~4 arquivos | o PipeWire solta o dispositivo uns segundos depois do silêncio, então "música tocando" ≠ ausente |
| Fim do jogo | **pidfd** (`pidfd_open`, kernel 5.3+) | 1 fd por jogo | acorda só quando aquele processo sai |

**Truque da presença sem keylogger.** O evdev dá um buffer próprio pra cada `open`. O daemon abre o
dispositivo, pergunta ao `poll` se chegou algo e, se chegou, **fecha e abre de novo** (buffer zerado).
Nunca chama `read()`, então não sabe qual tecla foi, só que houve uma. Custo fixo: não importa se o mouse
manda 1000 eventos/s, o daemon só olha a cada 2 s. No estado ausente os fds entram no `poll` principal e o
primeiro toque acorda o daemon na hora. Só conta dispositivo com `EV_KEY` ou `EV_REL`
(`/sys/class/input/eventN/device/capabilities/ev`): acelerômetro do DualSense e chave de tampa ficam de fora
porque mandam evento sozinhos.

### Detecção por comportamento (sem lista)

1. A cada leitura, se `gpu_busy_percent` (média) ≥ 20% e não tem jogo: varre os processos com fd de `/dev/dri/*`.
2. Primeira varredura guarda o `drm-engine-gfx` de cada um; as seguintes calculam a fatia.
3. Processo acima de 25% em **2 varreduras seguidas**, que não seja compositor (niri, Xwayland, kwin, sway,
   Hyprland... lista editável) → é jogo. Pega jogo nativo, emulador, Minecraft (java), WebGL, sem nome nenhum.
4. Jogo achado assim que fica 2 min sem usar GPU (< 5%) sai (era um render no Blender, fechou a cena...).
5. Os detectores por nome do original (`.exe`, Steam `reaper SteamLaunch`, gamescope, lista) continuam como
   **caminho rápido**: entram no exec, sem esperar GPU.

### Memória por jogo

Quando um jogo fecha, o daemon grava `chave → nível em que passou mais tempo` em
`/var/lib/nula-gamer/jogos` (texto, até 300 jogos, grava só no fechamento). No exec seguinte, se a chave
bate, entra no modo jogo **na hora e já no nível aprendido**. Chave: `exe:hades.exe` (Wine), `steam:AppId=570`,
`bin:/caminho/do/binário`, e pra interpretador o script/jar (`bin:/usr/lib/jvm/bin/java minecraft.jar`).
`python3` sem script não aprende nada, pra não marcar todo python como jogo.

### Bônus que saiu da medição: filtro no kernel + pidfd

O proc connector manda **todo fork e toda thread** pro daemon. Desde o kernel 6.6 dá pra pedir só alguns
tipos (`struct proc_input { mcast_op, event_type }`). O protótipo pede só `EXEC|COMM` (em kernel < 6.6 cai no
modo antigo sozinho) e troca o evento de saída por pidfd. Resultado medido na seção 3: com um programa
criando threads, **2 a 4 ticks contra 28 a 31** do original. Isso vale levar pro nula-gamer de qualquer jeito,
independente do resto.

---

## 2. As 4 direções pedidas: o que ficou e o que caiu

1. **Comportamento em vez de nome.** Ficou, mas pelo **fdinfo do DRM**, não pelo `/proc/PID/maps`.
   Ter `libvulkan`/`radeonsi` mapeado não diz nada: o niri, o Firefox e qualquer app GTK4 com GL também têm.
   O fdinfo diz **quanto** cada um usa. Tela cheia: o IPC do niri dá o `pid` e `is_focused` de cada janela
   (`niri msg event-stream`, eventos `WindowFocusChanged`/`WindowsChanged`), mas **não tem campo de tela cheia**.
   Ficou como próximo passo (só reforça; o fdinfo já resolve sem compositor).
2. **Estados ativo e ausente.** Ficou, com PSI + toque + som, e histerese. Funciona com qualquer compositor
   (não depende do `ext-idle-notify` do Wayland).
3. **Pressão em vez de modo fixo.** Ficou como os 4 níveis do jogo. **Frametime não dá sem hook**: o daemon
   não vê quadros. Pra isso precisa de camada Vulkan (MangoHud) ou do gamescope; dá pra ler o log do
   MangoHud no futuro, mas não é automático. O controle usa a ocupação da GPU, que é o que dá pra ler sem
   hook. Também não mexe na CPU no jogo, de propósito.
4. **Aprender por jogo.** Ficou. Aprende "é jogo" (pra jogo achado por comportamento entrar no exec da
   segunda vez) e o nível típico.

---

## 3. Resultados medidos (nuvem, sysfs/proc falso)

**Testes**
- `cargo test`: **7/7** (os 3 do original + histerese eco/ativo, ausente e volta, controle de potência, chaves da memória).
- `teste/teste.sh`: **71/71** em 5 rodadas seguidas (último lote). São os 35 testes do original (nada quebrou) +
  36 novos: ausente (EPP, boost, limite 87 W de 145 W, perfil), acelerômetro ignorado, toque devolvendo,
  som segurando, ativo por PSI com faixa morta, niri a 50% não vira jogo, jogo nativo sem lista achado pela GPU,
  níveis 3→2→1 com os limites certos, volta pro 3, CPU cheia o tempo todo, memória gravada, segundo exec
  entrando no nível aprendido, saída limpa.
- Duas correções no **script de teste** (não no daemon): o `reaper` falso fazia `exec sleep` e às vezes o daemon
  lia o processo depois de virar `sleep` (corrida que também existe no teste original); a leitura da tabela de
  perfis pegava o emulador no meio da escrita.

**Tempo de troca** (5 rodadas; o script olha o estado a cada 10 ms, então tem até 10 ms de folga)
| Troca | Tempo |
|---|---|
| eco → jogo, `.exe` do Wine | 22–44 ms (uma rodada fria deu ~150 ms) |
| eco → jogo, jogo que a memória conhece | 24–29 ms |
| ausente → eco no primeiro toque | 27–34 ms, dos quais ~20 ms são o Python do teste abrindo |
| nível 1 → 3 numa cena pesada | 73–112 ms com `amostra = 0.5` do teste; com o padrão (2 s, jogo lê a cada 0,5 s) fica **até ~0,5 s** (estimado) |
| jogo achado pela GPU (1ª vez) | 1,5 s com `amostra = 0.5`; com o padrão, **~6 s** (3 leituras de 2 s, estimado) |

**RAM**: VmRSS **3,5 MB**, quase tudo binário + libc travados na RAM; dados próprios **488–524 KB**
(original: 3,4 MB / 484 KB). Binário release: 584 KB (original: 470 KB).

**CPU por estado** (`teste/medir.sh`, config padrão, 60 s cada; 1 tick = 10 ms)
| Estado | CPU | Acordadas |
|---|---|---|
| eco | 5 ticks = **0,08%** de um núcleo | 4/s* |
| ausente | 3 ticks = 0,05% | 2,6/s* |
| jogo com controle de nível ligado | 12 ticks = **0,2%** | 7,3/s |
| pior caso: GPU a 60% sem jogo, varrendo o /proc real (92 processos) | 8 ticks = 0,13% | 3/s |
| 152 execs/s | 112 ticks = 1,9% | – |

\* Boa parte é ruído da máquina de nuvem e do próprio script (cada processo que abre gera evento).

**Original x protótipo ao mesmo tempo** (`teste/comparar.sh`, mesmo ruído pros dois)
| Situação (60 s) | Original | Protótipo | Protótipo sem filtro do kernel |
|---|---|---|---|
| parado | 1 tick, 212 acordadas | **0 tick, 23 acordadas** | 1 tick, 220 |
| ~200 threads/s (navegador, jogo carregando) | 31 ticks, 15 567 | **2 ticks, 93** | 36 ticks, 15 470 |
| ~190 execs/s (compilação) | 141 ticks, 30 433 | **106 ticks, 11 384** | 168 ticks, 31 227 |

Ou seja: mesmo fazendo bem mais coisa, o protótipo acorda menos que o original, por causa do filtro + pidfd.
Sem o filtro ele custa ~20% a mais por exec (lê o `exe` pra chave da memória).

---

## 4. O que é estimativa e só o PC responde

1. **Economia em watts** de cada estado e de cada nível: nada medido. Precisa do wattímetro (`ROTEIRO-TESTE.md`).
   O limite de 55% é um **teto**; se o jogo já gasta menos que isso, não economiza nada a mais.
2. **`gpu_busy_percent` na RX 580**: a doc do kernel garante o arquivo, mas não diz se o SMU do Polaris lê
   bem com clock baixo. Se oscilar demais, aumentar a média ou o `nivel_desce_apos`.
3. **fdinfo no Polaris**: o código de fdinfo do amdgpu é o mesmo pra todas as gerações (não achei restrição),
   mas precisa conferir: `cat /proc/$(pidof jogo)/fdinfo/*` tem que mostrar `drm-engine-gfx`.
4. **Latência com nível baixo**: em jogo limitado pela CPU ou com FPS travado, o FPS não cai (a GPU tem folga),
   mas cada quadro leva mais tempo na GPU → um pouco mais de latência de entrada. Quem não quiser:
   `nivel_minimo = 2` ou `3`.
5. **Pico de cena** com nível baixo: até ~0,5 s em clock menor antes de voltar pro cheio. Pode dar uma
   engasgada rara. MangoHud no ROTEIRO-TESTE mostra se o 1% low piora; comparar `nivel_minimo = 3` x `0`.
6. Limiares (25% de GPU pra ser jogo, 300 s pra ausente, PSI 10%) são chute razoável, não calibrados.

## 5. Riscos conhecidos

- Programa que faz `EVIOCGRAB` (remapeador tipo keyd/kmonad) esconde o teclado físico. Esses programas criam
  um teclado virtual em `/dev/input`, que o daemon também abre, então deve continuar funcionando. Testar se usar.
- Download grande na Steam sem mexer no PC → vai pra ausente (boost desligado). A rede não sente; a
  descompactação fica um pouco mais lenta. Se incomodar: PSI já segura no ativo quando a CPU enche.
- Blender/render pesado vira "jogo" pelo comportamento. É o efeito certo (precisa de GPU cheia); sai sozinho
  2 min depois de parar de usar GPU.

## 6. Arquivos do protótipo (`prototipo/`)

Novos:
- `src/estado.rs`: máquina de estados pura + controle de nível, com testes de tempo simulado.
- `src/sinais.rs`: GPU, PSI, som, presença por evdev sem `read()`.
- `src/gpuproc.rs`: GPU por processo pelo fdinfo do DRM.
- `src/memoria.rs`: o que aprendeu de cada jogo.
- `teste/gpu_fake.py`, `teste/toque.py`, `teste/comparar.sh`.

Mudados (em relação ao nula-gamer):
- `src/main.rs`: estados, leitura periódica adaptativa (2 s; jogo 0,5 s; ausente 10 s + toque), pidfd, `estado`
  mostra nível, GPU, PSI, som, tempo ocioso e quantos jogos aprendeu.
- `src/ajustes.rs`: `Modo` virou `Ausente | Eco | Ativo | Jogo(nível)`; o plano lê um `Perfil` por modo.
- `src/config.rs`: chaves novas (estados, níveis, limiares, detecção, memória) e `perfil(modo)`.
- `src/detecta.rs`: `exe` no processo e `chave()` estável pra memória.
- `src/netlink.rs`: filtro `EXEC|COMM` no kernel 6.6+ (fallback automático).
- `files/nula-gamer.conf`: chaves novas comentadas. `teste/fake.py`, `teste/teste.sh`, `teste/medir.sh`:
  sinais falsos, caminhos relativos, cenários novos.

Compilar e testar (o `/mnt/project-files` não deixa executar, por isso o target fora):

    cd prototipo && CARGO_TARGET_DIR=/tmp/ngl cargo build --release && cargo test --release
    CARGO_TARGET_DIR=/tmp/ngl bash teste/teste.sh
    CARGO_TARGET_DIR=/tmp/ngl bash teste/medir.sh

O `.xbps` não foi refeito. Falta criar `/var/lib/nula-gamer` no template do pacote.

## 7. Próximos passos

1. Rodar no PC: `nula-gamer estado` jogando um indie travado em 60 FPS e um jogo pesado; ver os níveis andarem
   e o wattímetro.
2. Levar **só o filtro do kernel + pidfd** pro nula-gamer principal já (ganho grande, risco baixo).
3. Foco do niri pelo IPC (pid da janela focada): jogo em segundo plano (alt-tab) desce pro nível 0 sozinho.
4. Ler o log do MangoHud quando existir, pra calibrar o controle por frametime de verdade.

## Fontes

- [DRM client usage stats (kernel)](https://docs.kernel.org/gpu/drm-usage-stats.html): formato `drm-engine-<nome>: <ns>`, `drm-client-id`, contador que pode recuar.
- [amdgpu_fdinfo.c](https://git.zx2c4.com/linux-rng/plain/drivers/gpu/drm/amd/amdgpu/amdgpu_fdinfo.c): nomes `gfx`, `dec`... e `drm-engine-%s: %lld ns`, sem restrição de geração no código.
- [amdgpu: power/thermal (kernel)](https://docs.kernel.org/gpu/amdgpu/thermal.html): `gpu_busy_percent`, `pp_dpm_sclk`, `power1_cap` em microwatts.
- [cn_proc: filtro por tipo de evento (patch, kernel 6.6)](https://lkml.iu.edu/hypermail/linux/kernel/2307.2/05108.html): `struct proc_input`, `cn_filter`, compatibilidade com o pedido antigo de 4 bytes.
- [niri-ipc: struct Window e eventos](https://docs.rs/niri-ipc/25.11.0/src/niri_ipc/lib.rs.html): `pid`, `is_focused`, sem campo de tela cheia.
