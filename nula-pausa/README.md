# nula-pausa 0.1.0

**Pausa que devolve a RAM** (item 1 do `DIFERENCIAIS.md`). Um atalho congela o jogo (ou
qualquer programa), manda a memória dele pro zram e mostra quanto liberou. Você abre o
navegador, o Blender ou outro jogo; quando aperta de novo, o jogo continua **do mesmo quadro**.

    Super+Shift+P   →  pausei Jogo.exe (PID 4321, 3 processo(s)) por cgroup: liberou 3,1 GB
    Super+Shift+P   →  voltou Jogo.exe (PID 4321): rodando de novo em 900 ms

A VRAM da placa **não** é liberada nesta versão (o que o jogo pôs na RX 580 fica lá).

## Comandos

    nula-pausa alternar                 # pausa o jogo aberto, ou volta o que está pausado (pro atalho)
    nula-pausa pausar [PID|nome]        # sem nada: o jogo do nula-gamer; senão a janela em foco do niri
    nula-pausa pausar --mesmo-assim X   # jogo da lista "online"
    nula-pausa voltar [PID|nome]        # sem nada: a pausa mais recente
    nula-pausa voltar --tudo            # solta tudo (o finish do serviço usa)
    nula-pausa estado                   # método, swap livre, o que está pausado
    nula-pausa rodar COMANDO...         # abre o programa já num cgroup só dele (ex.: opção de inicialização da Steam: nula-pausa rodar %command%)
    sv hup nula-pausa                   # relê /etc/nula-pausa.conf

Avisa por `notify-send` (se existir) e no terminal.

## Como funciona

Quem pausa é um daemon pequeno (serviço, root). A CLI só pede pelo socket
`/run/nula-pausa/ctl`; o daemon confere quem pediu (`SO_PEERCRED`) e **só mexe em processo do
mesmo usuário** (uid real e efetivo; root pode tudo). Nada de setuid. Recusa: PID 1, o próprio
daemon, thread do kernel, um pai de quem pediu, e qualquer coisa da lista `nunca` (niri,
Xwayland, pipewire, dbus..., que congelariam a tela ou o som).

**Pausar:**
1. Confere o swap. **Sem swap/zram ele avisa e não pausa** (a RAM não teria pra onde ir).
2. Anota a pausa em `/run/nula-pausa/pausados/<PID>` **antes** de congelar.
3. Congela o processo e todos os filhos:
   - **cgroup v2** (padrão quando tem): põe a árvore em `/sys/fs/cgroup/nula-pausa/<PID>`,
     `cgroup.freeze=1` e espera `cgroup.events` dizer `frozen 1`. O jogo não recebe sinal nenhum.
   - **sinal** (sem cgroup v2): `SIGSTOP` em cada processo e espera todos ficarem em `T`.
4. Manda a memória embora: `memory.reclaim` (se o cgroup tem a memória do jogo) e depois
   `process_madvise(MADV_PAGEOUT)` em todas as faixas de `/proc/PID/maps`, em 4 threads, em
   lotes de 1024 `iovec` (o zram comprime na thread que manda, então mais threads = mais rápido).
   Pula `/dev/*` (memória da GPU, o kernel recusa) e faixas sem acesso.
5. Mede `MemAvailable` antes/depois (é o "liberou"), o RSS do jogo e quanto o zram ocupou.

**Voltar:** lê cada página de volta com `process_vm_readv` (1 byte por página, 4 threads) e só
então descongela (`cgroup.freeze=0` ou `SIGCONT`). O jogo volta liso, sem engasgo.

### O que mudou em relação ao plano

- **Mover o jogo pro cgroup na hora da pausa não basta.** No cgroup v2 a memória já alocada
  continua contada no cgroup antigo: o `memory.current` do cgroup novo fica perto de 0 e o
  `memory.reclaim` não devolve nada (medido na VM, caso 2 abaixo). Por isso:
  - o daemon **adota** cada jogo que aparece em `/run/nula-gamer/jogos` (inotify) assim que ele
    abre, e `nula-pausa rodar` põe o programa no cgroup antes do `exec`. Aí o `memory.reclaim`
    pega tudo (631 MB → 2 MB na VM);
  - e o `process_madvise` roda sempre depois, então até um programa não adotado é esvaziado.
- **Pré-carga lendo as páginas, não com `MADV_WILLNEED`.** O WILLNEED traz a página mas deixa a
  cópia comprimida no zram: depois de voltar, os 2 GB do zram continuavam ocupados (RAM dobrada
  até o kernel apertar). Ler a página é igual a uma falta de página do próprio jogo: o kernel
  traz e solta a cópia do zram (0 MB depois de voltar). Medido abaixo.
- **Pré-carga antes de soltar.** Soltar primeiro mostra um quadro antes (~160 ms), mas o jogo
  roda engasgando (quadros de 150 ms) até a memória voltar; trazer antes custa quase o mesmo
  tempo total e volta sem nenhum quadro ruim. Dá pra trocar no conf (`pre_carga_quando = junto`).
- Sem `pre_carga` (`nao`) a volta é instantânea, mas o jogo engasga uns 4 s puxando a
  memória sozinho, e o kernel faz isso com uma thread só.

### Defensivo

- Nunca fica processo congelado se o daemon cair: a pausa é anotada antes de congelar, e
  `voltar --tudo` roda no `finish` do runit, na partida do daemon e quando ele recebe TERM.
  Também descongela qualquer `nula-pausa/*` congelado sem anotação. Root sem daemon faz direto.
- Uma instância só (`flock`), `mlockall` (o daemon não vai pro zram), sem pânico (`panic=abort`
  e nenhum `unwrap` em caminho de pedido), pedido com tempo limite de 2 s no socket.
- Jogos **online** (lista editável no conf) não pausam sem `--mesmo-assim`: a partida cai por
  tempo esgotado. Os que não estão nem na lista `offline` pausam com um aviso.
- Cgroup de jogo que fechou é apagado sozinho.

## Instalar

    xbps-install -R pacote nula-pausa              # ou pacote/fazer_xbps.sh pra gerar o .xbps
    ln -s /etc/sv/nula-pausa /var/service/         # o INSTALL já liga na primeira instalação

Com o **Nulit**: `/etc/nulit/servicos/nula-pausa` já vem no pacote (`exec = nula-pausa daemon`).
O Nulit monta o cgroup2 unificado, então lá o caminho é o principal (cgroup + memory.reclaim).
No Void com runit puro (cgroup híbrido, memory no v1) vai pelo cgroup v2 sem memory (congela pelo
cgroup, devolve com `process_madvise`) ou por sinal.

**Precisa de zram (ou swap).** No Void: `xbps-install zramen && ln -s /etc/sv/zramen /var/service/`
(`ZRAM_COMP_ALGORITHM=lz4` em `/etc/zramen.conf`). Na mão:

    modprobe zram && echo lz4 > /sys/block/zram0/comp_algorithm
    echo 8G > /sys/block/zram0/disksize && mkswap /dev/zram0 && swapon -p 100 /dev/zram0

`lz4`/`lzo-rle` = pausa rápida; `zstd` = libera ~25% mais RAM, mas pausa ~3,5× mais devagar
(números abaixo).

**Atalho:** `files/atalhos/niri.kdl` (vai em `/usr/share/nula-pausa/`) tem o bloco pro
`binds {}` do niri (Super+Shift+P → `nula-pausa alternar`); `files/atalhos/nula-atalhos` tem o
mesmo pro `nula-atalhos` (funciona no modo ASCII e na TTY). Botão no modo ASCII: o `nula-ascii`
só precisa rodar `nula-pausa alternar` (não mexi no `nula-desktop`).

## Números (12 dez 2026)

### Na nuvem, máquina de verdade (caminho reserva: sinal)

Ubuntu 24.04, kernel 6.18, 4 vCPU, 16 GB, cgroup híbrido (o memory do v1 é da nuvem, então o teste
força `metodo = sinal` e não toca em cgroup). zram de 8 GB com **lz4**. Jogo falso de **3 GB**
(`examples/jogo_falso.rs`: zeros, malhas em float, texturas com ruído, texto repetido e 1/8
aleatório; cada quadro de 16 ms lê 64 MB "quentes" e um pedaço que dá a volta na memória toda a
cada 2 s). Script: `teste/host.sh`. **46/46 ok** (permissões, online, PID 1, sem swap, queda do
daemon, TERM, dados do jogo intactos depois de 8 pausas).

| pré-carga | pausar | liberou (MemAvailable) | zram depois de voltar | voltar até o 1º quadro | ritmo normal (30 quadros < 20 ms) | pior quadro depois |
|---|---|---|---|---|---|---|
| **ler, antes, 4 threads (padrão)** | **1,5 s** | **+1,02 GB** | **0** | **0,92 s** | **0,92 s** | **2 ms** |
| ler, junto, 4 threads | 1,6 s | +0,93 GB | 0 | 0,16 s | 1,0 s | 162 ms |
| willneed, antes, 4 threads | 1,8 s | +0,94 GB | **2,0 GB presos** | 1,6 s | 1,6 s | 22 ms |
| nao | 0,3 s* | — | 0 | 0,15 s | 4,1 s | 147 ms |
| ler, antes, 1 thread | 5,5 s | +1,27 GB | 0 | 2,8 s | 2,8 s | 4 ms |

\* a rodada `nao` veio depois da `willneed`, que deixou as cópias no zram: a pausa só jogou fora as
páginas, por isso foi rápida e "liberou" 2,73 GB. Não vale como número.

- O jogo parou em 3 ms, o RSS foi de 3,22 GB pra 0, e o quadro seguinte à volta é sempre o
  número seguinte (nenhum quadro some nem anda enquanto pausado). Saídas completas em `teste/resultados/`.
- **Liberou ~1 GB de 3,2 GB** porque esses dados comprimem só 1,6× no lz4 (3,22 GB → 1,98 GB:
  o jogo falso é pessimista, 1/8 aleatório e texturas com ruído). Liberado = RAM do jogo − o
  que o zram ocupa. Jogo de verdade costuma comprimir mais; no PC, medir (abaixo).
- Daemon parado: **788 KB de RAM** (VmRSS, com `mlockall`), binário estático musl de **603 KB**
  (release, LTO, strip, `opt-level = "s"`). 0 CPU parado (fica em `poll`).

### VM (caminho principal: cgroup v2 com memory)

QEMU **sem KVM (TCG, ~8× mais lento)**, `-m 2048 -smp 2`, kernel 6.8 + initramfs com busybox,
`zram.ko` e os binários estáticos; cgroup2 montado com `nsdelegate` e `+memory`. Jogo falso de
600 MB, 2 threads. Script: `teste/qemu.sh` (usa `teste/vm-init.sh` como `/init`). **35/35 ok**.

| caso | zram (original/comprimido) | liberou | pausar | voltar até o 1º quadro (já no ritmo) | pior quadro |
|---|---|---|---|---|---|
| adotado no `rodar`, lzo-rle | 600 / 350 MB | +208 MB | 5,2 s | 3,3 s | 8 ms |
| adotado, lz4 | 600 / 369 MB | +189 MB | 5,6 s | 3,4 s | 8 ms |
| adotado, **zstd** | 600 / **281 MB** | **+272 MB** | 17,5 s | 7,0 s | 9 ms |
| movido só na pausa | 600 / 350 MB | +203 MB | 5,5 s | 3,9 s | 7 ms |
| sinal (mesma VM) | 600 / 350 MB | +202 MB | 4,9 s | 4,6 s | 9 ms |

- Adotado: `memory.current` do cgroup **631 MB → 2 MB** com o `memory.reclaim`.
  Movido na pausa: `memory.current` do cgroup novo ~0 (a memória ficou contada na raiz) e quem
  esvaziou foi o `process_madvise` — por isso a adoção.
- Congelou em 22–40 ms (`cgroup.events` → `frozen 1`). Daemon caiu com `kill -9` e o jogo
  congelado: o daemon novo descongelou e devolveu o processo pro cgroup de origem.
- Adoção pelo `/run/nula-gamer/jogos` (inotify): o processo vai pro cgroup dele na hora; o cgroup
  vazio some quando o jogo fecha.
- RAM do daemon parado na VM: 756 KB.
- Tempo em TCG não vale pro PC; a proporção entre os casos vale.

## Testes

    export CARGO_TARGET_DIR=/tmp/pausa-target
    cargo test --release                                   # 6 testes (listas, /proc, process_madvise, leitura)
    cargo build --release --target x86_64-unknown-linux-musl
    cargo build --release --target x86_64-unknown-linux-musl --example jogo_falso
    sudo bash teste/host.sh 3072    # liga zram0 (8G), roda e desliga no fim; não mexe em cgroup
    bash teste/qemu.sh              # precisa de qemu-system-x86_64, /boot/vmlinuz-6.8 e os módulos

## Falta medir no PC do Dani (Ryzen 5 4600G, RX 580, 16 GB)

- Jogo de verdade pelo Proton/RADV: quanto comprime (lz4 vs zstd), quanto tempo pausa e volta, se
  o áudio (pipewire) e a janela no niri voltam direito, e se o jogo estranha o relógio pulando.
- O `wineserver` não é filho do `.exe` e fica de fora (só espera). Ver se algum jogo reclama.
- Cgroup v2 com memory no Void + Nulit (aqui só deu pra testar na VM).
- Anti-cheat e launchers que vigiam o processo (EAC, Battle.net) podem não gostar: por isso a
  lista online.
- VRAM: fica pra próxima versão (o amdgpu não tem um "devolva a VRAM deste processo").

## Arquivos

    src/main.rs      CLI, daemon (socket, SO_PEERCRED, inotify, sinais)
    src/pausa.rs     pausar/voltar, registro em /run, adoção, limpeza
    src/cg.rs        cgroup v2: criar, mover, freeze, memory.reclaim
    src/madv.rs      process_madvise (PAGEOUT/WILLNEED) e pré-carga com process_vm_readv
    src/sistema.rs   /proc: árvore, uid, RSS, meminfo, zram
    src/config.rs    /etc/nula-pausa.conf
    examples/jogo_falso.rs   jogo falso dos testes
    files/           conf, serviço runit (run/finish/log), serviço Nulit, atalhos
    srcpkgs/nula-pausa/      template do xbps-src (+ INSTALL/REMOVE)
    pacote/          fazer_xbps.sh e o .xbps gerado
    teste/           host.sh, qemu.sh, vm-init.sh, analisar.awk
