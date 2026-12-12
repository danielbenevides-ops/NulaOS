# nula-engasgo 0.1.0 — o dedo-duro do engasgo

Quando o jogo engasga, o NulaOS anota **quem causou**:

    22:05:59  jogo-falso travou 198 ms (normal 50 ms); culpado: culpado-cpu usando a CPU do jogo (66 ms)
    15:27:33  jogo-falso travou 117 ms (normal 35 ms); culpado: cp usando o disco (34.3 MB); jogo esperou 195 ms

Mostra na hora (notify-send na sessão de quem joga + uma linha pro overlay), guarda histórico e,
se o mesmo culpado aparecer 3 vezes, sugere pausar ele no modo jogo do nula-gamer.
É o diferencial nº 3 do `DIFERENCIAIS.md`.

**Estado:** protótipo funcionando e medido na nuvem (VM de 4 CPUs, kernel 6.18), com um jogo
falso que grava o log no formato do MangoHud. **Ainda não rodou no PC do Dani** (Ryzen 5 4600G,
RX 580, Void) nem com jogo/MangoHud de verdade. Veja "O que falta testar".

Rust puro + libc. Sem aya, sem libbpf: carregador eBPF próprio (~550 linhas em `src/bpf.rs`).

## Comandos

    nula-engasgo historico [N]   # últimos N engasgos (padrão 20) + culpados repetidos e a sugestão
    nula-engasgo estado          # jogo vigiado, de onde lê os quadros, se o eBPF está ligado
    nula-engasgo checar          # testa se o eBPF carrega neste kernel, PSI, notify-send
    nula-engasgo daemon          # o vigia (o serviço runit/Nulit roda isso)

Opções do daemon (pra testar sem o nula-gamer):

    --pid PID          vigia esse processo como jogo (pode repetir)
    --nome NOME        vigia processos com esse nome
    --quadros ARQ|-    lê os tempos de quadro desse CSV (formato MangoHud) ou da entrada
    -o chave=valor     muda uma opção da config
    --sem-bpf          sem eBPF (só disco/memória pelo PSI)
    --teste            imprime cada engasgo numa linha TAB (os testes usam)

Exemplo de `historico`:

    12/12 22:05:59  jogo-falso travou 198 ms (normal 50 ms); culpado: culpado-cpu usando a CPU do jogo (66 ms)

    39 engasgos anotados, 33 com culpado.

    culpados repetidos:
      - kernel: kworker apareceu 16x. É do kernel, não dá pra pausar; veja `nula-engasgo historico` pra saber o tipo (disco? memória?).
      - culpado-cpu apareceu 15x. Não é um serviço runit: feche antes de jogar, ou rode com `nice -n 19`.

Se o culpado é um serviço runit (o daemon sobe a árvore de processos até achar o
`supervise/pid` de algum serviço), a sugestão vira: *"Sugestão: pausar no modo jogo pondo
`syncthing` em pausar_servicos no /etc/nula-gamer.conf"*. Se ele já está lá, avisa pra conferir
se o modo jogo está entrando. **Só sugere**: nunca muda a config do nula-gamer sozinho.

## Instalar e ligar

- Pacote: `srcpkgs/nula-engasgo/template` (+ `INSTALL`/`REMOVE`, que ligam/desligam o serviço).
- runit: `files/sv/nula-engasgo` (`run` + `log/run` com vlogger). Não precisa de `finish`: o
  daemon não muda nada no sistema, e os programas eBPF somem sozinhos quando o processo morre.
- Nulit: `files/nulit/nula-engasgo` (copiar pra `/etc/nulit/servicos/`).
- Config comentada: `files/nula-engasgo.conf` → `/etc/nula-engasgo.conf`.
- MangoHud: copiar o trecho de `files/MangoHud.conf.exemplo` pro `~/.config/MangoHud/MangoHud.conf`
  (`output_folder=/run/nula-engasgo/mangohud`, `autostart_log=1`, `log_interval=0`).

Sem jogo, o daemon fica parado (olha o `/run/nula-gamer/jogos` 1 vez por segundo, tracepoints
desligados). O jogo vem do nula-gamer: uma linha `PID NOME` por jogo (separa no primeiro espaço).

### O .o do eBPF

`bpf/engasgo.bpf.c` é compilado **fora** do build do pacote, com `bpf/gerar.sh`
(`clang -target bpf -mcpu=v3 -O2`). O `.o` (9 KB) fica no repo e o `src/bpf.rs` embute ele no
binário com `include_bytes!`. Resultado: o xbps-src só precisa do cargo, sem clang nem libbpf.
Com clang 18 o `.o` sai igual byte a byte (conferido com `cmp`), então dá pra checar se o `.o`
do repo bate com o `.c` rodando o `gerar.sh` e vendo se o git acusa diferença.

O programa não usa BTF nem CO-RE: o lado Rust lê os offsets dos campos em
`/sys/kernel/tracing/events/<grupo>/<nome>/format` e põe num mapa. Assim o mesmo `.o` serve pra
kernels diferentes. Se o tracefs não estiver montado (o runit do Void não monta), o daemon monta.

## Como funciona

1. **Quadros (MangoHud).** O MangoHud grava uma linha por quadro (`frametime` em ms, `elapsed`
   em ns). O daemon lê o CSV mais novo da pasta ao vivo (a cada 50 ms), usa o `elapsed` pra saber
   *quando* cada quadro aconteceu no relógio monotonic e encurta o arquivo quando passa de 1 MB
   (só nessa pasta, que é tmpfs). Engasgo = quadro acima de **2× a mediana dos últimos 120
   quadros** e acima de **25 ms**; quadros ruins colados viram um engasgo só.
2. **CPU (eBPF `sched_switch`, `sched_wakeup`, `sched_migrate_task`).** Pra cada CPU o programa
   conta quantas threads do jogo estão prontas mas esperando ali. Enquanto esse número for > 0,
   todo o tempo de quem está rodando naquela CPU é "roubado do jogo" e vai pra conta daquele
   processo, em baldes de ~33 ms. Também mede quanto o jogo esperou na fila e quanto cada thread
   dele dormiu em estado D (disco, memória, lock do kernel).
3. **Disco (eBPF `block_bio_queue` + `writeback_dirty_folio`/`_page`).** Bytes mandados pro disco
   por processo, e páginas sujadas nos últimos 5 s (o kernel grava depois, em nome de quem sujou —
   por isso o `cp` aparece e não só o `kworker`).
4. **PSI** (`/proc/pressure/io` e `memory`) e falhas de página maiores do jogo, comparados com
   uma linha de base (mediana dos 5 s antes), pra separar "o sistema estava apertado" de "o jogo
   esperou um lock dele mesmo".
5. **Eleição** (`src/culpa.rs`, função pura com testes): olha 100 ms antes e depois do quadro
   ruim. Se o tempo de CPU roubado explica pelo menos 4 ms e 25% do atraso, o maior ladrão é o
   culpado. Senão, se o jogo ficou em D além do normal e o PSI confirma, é disco (ou memória, se
   o PSI de memória/falhas de página mandam) e o culpado é quem mais escreveu (programa antes de
   kworker). Senão: *"sem culpado de fora (GPU, driver ou o próprio jogo)"*. Quando um kworker
   come a CPU e um programa despejou mais de 64 MB no disco, a frase diz isso.

O daemon roda com nice 10 e `mlockall` (não vira culpado nem vai pro swap no meio do jogo).

Arquivos: histórico em `/var/lib/nula-engasgo/historico` (uma linha TAB por engasgo; passa de
2 MB → fica a metade nova), estado em `/run/nula-engasgo/estado`, última linha curta em
`/run/nula-engasgo/overlay` e `/run/nula-engasgo/ultimo`.

## Números

Tudo medido em 12/12/2026 numa VM na nuvem: **4 vCPUs, kernel 6.18 do host, sem GPU**, com
outros trabalhos rodando na mesma máquina ao mesmo tempo (uma VM QEMU e cópias grandes de
arquivo de outros projetos; load 1,2–2,8). Script: `python3 teste/rodar.py --segundos 45`
(precisa root). Jogo falso: uma thread presa na CPU 1 desenhando quadros de 16,7 ms (~10 ms de
trabalho) e gravando CSV no formato do MangoHud.

### Acerto

| Cenário | O que é | Resultado |
|---|---|---|
| CPU, culpado SCHED_FIFO | `culpado-cpu` ocupa a CPU do jogo 60 ms a cada 3 s | **15/15** culpado certo, 0 errado, 0 rajada perdida |
| CPU, culpado nice −20 | igual, SCHED_OTHER com nice −20 | **15/15** culpado certo, 0 errado, 0 perdida |
| Rodada anterior, máquina mais quieta | SCHED_FIFO | 8/8, nenhum engasgo fora das rajadas |
| Disco | jogo lendo 4 KB O_DIRECT por quadro; `dd` de 512 MB com fsync a cada 4 s | durante o dd: **6/11 e 12/20** com culpado `dd` (2 rodadas); os outros foram outras fontes reais de I/O da máquina (VM QEMU, python de outro projeto) ou "sem culpado" |
| Sem culpado (jogo trava sozinho 60 ms a cada 3 s, carga nice −20 em outras 2 CPUs) | falso positivo | 13/13 picos vistos; **0** acusações da carga das outras CPUs nem do próprio jogo. 4 e 5 picos foram atribuídos à VM QEMU de outro projeto, que de fato tomou 26–425 ms da CPU do jogo naquele momento (o jogo esperou na fila o mesmo tanto) |
| Parado (só o jogo) | falso positivo | 3 engasgos de 33 ms (2 quadros), **0** com culpado |

Fora das rajadas também aparecem engasgos reais causados pelos vizinhos da VM, e o dedo-duro
apontou eles: `kworker` comendo 36–45 ms da CPU do jogo enquanto um `cp` de outro projeto gravava
0,8–2 GB (foi isso que motivou a dica "provavelmente gravando o que cp escreveu"), e a VM QEMU.

### Custo

| Medida | Sem daemon | Com daemon |
|---|---|---|
| Tempo de quadro, média (2 rodadas de 45 s) | 16,70 / 16,67 ms | 16,69 / 16,69 ms |
| Tempo de quadro, p99 | 17,40 / 17,23 ms | 17,64 / 17,40 ms |
| Trabalho do quadro, p99 | 13,59 / 13,06 ms | 12,47 / 12,25 ms |
| CPU do daemon (userspace, jogo aberto) | – | 0,19–0,22% de um núcleo |
| CPU dos programas eBPF (kernel, todas as CPUs somadas, `bpf_stats_enabled`) | – | 0,29–0,40% de um núcleo |
| RAM do daemon | – | RSS 2,6 MB, PSS 1,1 MB |
| Mapas + programas eBPF (memória do kernel, memlock) | – | 4,5 MB |
| Binário release (LTO, strip, opt-level s, panic=abort) | – | 605 KB (com o `.o` de 9 KB embutido) |

Diferença no tempo de quadro com e sem daemon ficou dentro do ruído da VM.

### Testes

- `cargo test`: 27 testes (eleição do culpado, parser do CSV do MangoHud, detector, histórico
  com aparo, formato do tracefs, `.o` embutido tem todos os programas e mapas, config).
- `teste/rodar.py`: ponta a ponta com eBPF de verdade (cenários `cpu-fifo cpu-nice disco limpo
  parado custo`). Nos cenários de CPU ele também testa a integração com o nula-gamer (arquivo
  `PID NOME` gravado de forma atômica) e acha o CSV sozinho na pasta do MangoHud.

## Limites conhecidos

- **Sem MangoHud gravando, não vê engasgo.** Precisa do `autostart_log` e do `output_folder`
  certos. Sem eles o daemon fica em "esperando um CSV do MangoHud".
- **GPU e driver não são investigados.** Quando ninguém de fora explica, a resposta é "sem
  culpado de fora (GPU, driver ou o próprio jogo)". Compilação de shader do próprio jogo cai aí.
- **Disco é menos certeiro que CPU.** Com várias fontes de I/O ao mesmo tempo, ele aponta quem
  mais escreveu na janela, que nem sempre é quem atrasou o jogo (resultado: ~55–60% com o `dd`
  numa máquina com outras cópias rodando).
- **kworker/kswapd** são culpados de verdade, mas não dá pra pausar: o histórico mostra o tipo.
- **Escrita via page cache** é contada por "páginas sujadas"; I/O de rede, FUSE e GPU não.
- Encurtar o CSV assume que o MangoHud abre o arquivo em modo append (o código do MangoHud foi
  lido, não testado). Se não for, desligue com `encurtar_kb = 0`.
- O tempo do quadro vem do `elapsed` do CSV; a margem de 100 ms cobre o atraso da leitura.
- Notificação só sai se o `notify-send` existir e a sessão do jogo tiver `DBUS_SESSION_BUS_ADDRESS`.
- O overlay no MangoHud (`exec=cat /run/nula-engasgo/overlay`) é só uma ideia; não testado.

## O que falta testar no PC do Dani

1. `nula-engasgo checar` no kernel do Void (eBPF carrega? tracefs monta? `writeback_dirty_folio`
   existe?). Aqui só foi testado no 6.18 do host; o kernel 6.8 em `/boot` não foi bootado com ele.
2. **MangoHud de verdade** com o trecho de `files/MangoHud.conf.exemplo`: o CSV aparece em
   `/run/nula-engasgo/mangohud`? `nula-engasgo estado` mostra ele? O encurtar funciona?
3. **Proton/Steam real**: jogo com dezenas de threads (wine, dxvk, vkd3d). O nula-gamer acha o
   PID certo do jogo? As threads do Wine entram todas? O custo do eBPF continua baixo com muito
   mais trocas de contexto?
4. **RX 580**: engasgos de GPU/driver devem cair em "sem culpado de fora" e não acusar ninguém.
5. Provocar culpados conhecidos com um jogo aberto: `nice -n -5 stress` preso na CPU do jogo,
   `dd if=/dev/zero of=~/x bs=1M count=2000 conv=fsync`, um serviço runit (ex.: syncthing) pra ver
   a sugestão de `pausar_servicos` depois de 3 vezes.
6. Notificação aparecendo na sessão gráfica (Wayland/X) e o serviço subindo pelo runit e pelo Nulit.
7. xbps-src de verdade com o template (não testado: mirror do Void bloqueado na nuvem).
