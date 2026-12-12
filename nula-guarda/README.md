# nula-guarda — atualização que não pode piorar

O `volta` já tira um ponto de volta (snapshot btrfs) antes de cada
`xbps-install`. O nula-guarda é o passo de **depois**: no primeiro boot depois
da atualização ele mede o boot, a RAM parada e 3 microtestes, compara com os
boots anteriores e, se piorou além do limite, **volta sozinho pro ponto de
antes** e conta o porquê:

```
nula-guarda: Depois de atualizar mesa e linux6.6, a RAM parada subiu 78 MB (605 MB → 683 MB, +13%; limite +30 MB).
             Voltei pro ponto 2 (de antes da atualização). Reinicie pra entrar nele.
             O que tinha mudado: mesa (24.0.1_1 → 24.1_1); linux6.6 (6.6.30_1 → 6.6.31_1)
             Pra ficar com a atualização mesmo assim: nula-guarda manter
```

Não fica rodando: mede uma vez por boot e sai. Binário estático (musl) de
~625 KiB, sem dependências de crates.

## Comandos

```
nula-guarda estado        base atual, última medição, atualização pendente, último aviso
nula-guarda historico     tabela das medições de cada boot e o que o nula-guarda fez
nula-guarda medir         mede agora e mostra (--gravar guarda no histórico)
nula-guarda manter        fica com a atualização mesmo assim; a medição nova vira a base
nula-guarda ciente        apaga o aviso que aparece no login
nula-guarda servico       o que roda no boot (runit/Nulit): espera, mede, julga, volta
nula-guarda gancho        o que o gancho 20-guarda do xbps-install chama
```

Opção `--raiz <dir>` em todos (padrão `/`). Config em `/etc/nula-guarda.conf`.
`NULA_GUARDA=0 xbps-install …` pula o nula-guarda numa atualização só.

`manter` funciona em qualquer momento:
- **antes de reiniciar**, depois de uma volta: desfaz a volta (a raiz da
  atualização volta a ser a `@`);
- **depois** da volta: na próxima vez que você instalar o pacote, a medição é
  aceita como base, sem julgar;
- **sem volta nenhuma**: a medição mais recente vira a base.

## Como funciona

```
xbps-install -Su
  ├─ gancho 10-volta   → volta cria o ponto N (snapshot da raiz)
  ├─ gancho 20-guarda  → nula-guarda gancho: anota "ponto N + pacotes" em /var/lib/nula-guarda/pendente
  └─ instala
reboot
  └─ serviço nula-guarda (runit ou Nulit)
       ├─ espera todos os serviços ficarem de pé (boot = hora do último) e mais espera_s
       ├─ espera a CPU ficar quieta (jogo aberto não conta)
       ├─ mede RAM parada (3 leituras) e os microtestes (mediana de 5)
       ├─ compara com a base (mediana das últimas 5 medições boas)
       └─ piorou? → volta voltar N --sim, leva histórico/aviso pra raiz nova, avisa
```

O que é medido:

| medida | como | por quê |
|---|---|---|
| boot | hora em que o **último** serviço ficou de pé: `supervise/status` do runit ou `/run/nulit/tempos` do Nulit | é o que você sente; não depende de quando o nula-guarda começou |
| RAM parada | `MemTotal − MemAvailable`, menos o PSS dos processos da sua sessão (uid ≥ 1000), mediana de 3 leituras com 2 s entre elas | um serviço novo, um módulo do kernel inchado ou um tmpfs aparecem aqui; abrir o navegador antes da medição não |
| CPU | 64 milhões de passos de um hash fixo | pega mitigação nova do kernel, governor trocado, microcódigo |
| arquivos | cria, lê e apaga 3000 arquivos de 4 KiB em `/var/tmp` (sem fsync) | pega regressão do sistema de arquivos / VFS, não do disco |
| processos | fork+exec de `/bin/true` 200 vezes | pega regressão do kernel, da libc e do loader |

## Como decide

Limites padrão (`/etc/nula-guarda.conf`). Uma piora só conta se passar do
limite em % **e** do mínimo absoluto:

| medida | limite | por quê |
|---|---|---|
| RAM parada | +5% e no mínimo +20 MB | 10 medições seguidas aqui variaram de 414 a 452 MB (mediana 427): 5% de 427 é 21 MB; o mínimo de 20 MB impede que um PC com 300 MB parados volte por causa de 15 MB |
| boot | +10% e no mínimo +0,5 s | o boot varia mais que tudo (no QEMU: 3,3 a 4,9 s); abaixo de meio segundo ninguém sente |
| CPU | +10% | o mais estável: 181 a 185 ms (±1%) |
| arquivos | +20% | 50 a 60 ms de um boot pro outro (±10%) |
| processos | +20% | 224 a 269 ms (±10%) |

Contra o **ruído**:
- a base é a **mediana** das últimas 5 medições boas, métrica por métrica (uma
  medição esquisita não puxa a base);
- piora **grande** (mais que 2× o limite) volta na hora; piora **pequena** mede
  de novo no boot seguinte e só volta se piorar **nas duas** (vale o melhor
  valor das duas medições). `remedir=nao` volta direto;
- medição com o PC ocupado (CPU acima de 30% por até 10 min) é marcada
  `ocupado` e não vale nem pra base nem pra julgar.

**Histórico curto**: com menos de 3 medições boas (logo depois de instalar o
sistema) nenhuma atualização é julgada; ela só vira mais uma medição.

**Boot falhando**: o contador de tentativas sobe no começo do serviço e zera
quando todos os serviços ficam de pé. Se 2 boots seguidos depois da
atualização não chegam lá (`tentativas_boot`), volta. Um serviço que subia
antes e agora não sobe também conta como piora.

**Sem loop**:
- a medição que fez voltar fica marcada `ruim` e nunca entra na base;
- o estado (histórico, eventos, recusados, aviso) é copiado pra raiz nova, sem
  o `pendente`: a raiz do ponto sobe, mede (fica `boa`) e não julga nada;
- se o sistema subir de novo na raiz da atualização (fstab errado), ele só
  avisa e não tenta voltar de novo;
- pacote recusado fica em `recusados`: instalar de novo avisa no gancho, mede
  de novo e, se piorar, volta de novo; `nula-guarda manter` aceita;
- se o próprio `nula-guarda` vier na atualização, os microtestes não são
  comparados (o código deles pode ter mudado), só boot e RAM;
- sem ponto de volta (raiz não é btrfs, `NULA_VOLTA=0`) ele só avisa e a
  medição nova vira a base.

## Integração

- **volta**: o gancho `/usr/libexec/xbps-ganchos/antes/20-guarda` roda depois
  do `10-volta` (o xbps-install em Rust do NulaOS roda os ganchos em ordem) e
  pergunta `volta ultimo` qual ponto acabou de nascer (tem que ser `auto` e de
  menos de 10 min). Pra voltar, chama `volta --raiz / voltar N --sim` e
  `volta mudou N` pro "o que tinha mudado". Nunca impede a instalação.
- **runit**: `/etc/sv/nula-guarda` (com log no `vlogger`). Mede, depois fica
  num `pause`/`sleep` parado (o runit reiniciaria um serviço que sai).
  `ln -s /etc/sv/nula-guarda /var/service/`.
- **Nulit**: `/etc/nulit/servicos/nula-guarda`, `tipo = unico`, log em
  `/var/log/nula-guarda.log`. Ninguém depende dele, então não atrasa o boot.
- **Aviso**: `/etc/profile.d/nula-guarda.sh` mostra o recado no login; se
  houver sessão gráfica com `notify-send`, sai uma notificação também.
- `reiniciar_sozinho=sim` reinicia logo depois de voltar (padrão: avisa e espera
  você).

Estado em `/var/lib/nula-guarda/`: `historico` (uma linha por boot),
`eventos`, `pendente`, `recusados`, `aviso`.

## Números medidos

| o quê | resultado | onde / como |
|---|---|---|
| binário | 639 536 bytes (~625 KiB), estático musl, `opt-level=s`, LTO fat, strip, `panic=abort` | `cargo build --release --target x86_64-unknown-linux-musl` |
| `nula-guarda medir` | 6,7 a 6,9 s de relógio, dos quais 4 s são as esperas entre as leituras de RAM; ~2,8 s de CPU (os microtestes, 6× cada, contando os 1200 `/bin/true`) | máquina de teste (4 núcleos), 5 rodadas |
| pico de RAM do processo | **584 a 656 KiB** (VmHWM) | lendo `/proc/<pid>/status` a cada 50 ms durante o `medir` |
| ruído entre medições (sem mudar nada) | RAM 414–452 MB, CPU 181–185 ms, arquivos 50–60 ms, processos 224–269 ms | 10× `nula-guarda medir` na mesma máquina, quieta (com outros programas compilando ao lado a RAM pulou de 736 pra 1240 MB: por isso o serviço espera a CPU ficar quieta) |
| teste ponta a ponta | 31 de 31 | `teste/guarda-teste.sh`: btrfs de verdade num loop, `volta` e ganchos de verdade, medições injetadas |
| boot de verdade no QEMU | 10 de 10: voltou sozinho no boot 6 e o boot 7 subiu no ponto | `teste/qemu-teste.sh` (abaixo) |
| `cargo test` | 21 de 21 | decisão (todos os casos acima), config, histórico, runit |

O pico de RAM que `getrusage` mostra (11,5 MiB) não é do nula-guarda: é o
processo filho do Python logo depois do `fork`, antes do `exec`. O VmHWM é o
número certo.

### O boot de verdade no QEMU

`teste/qemu-teste.sh` monta um disco btrfs com `@`, busybox, Nulit como init,
`volta` e `nula-guarda` estáticos, e um initramfs mínimo; sobe com o kernel
6.8 em `qemu-system-x86_64 -m 1024 -smp 2` **sem KVM** (TCG, ~50 s por boot).
Roteiro:

1. boots 1–4: medições normais;
2. boot 5: o "xbps-install" roda os ganchos `10-volta` e `20-guarda` de
   verdade e instala um pacote `pesado` (um serviço que prende 80 MB num tmpfs);
3. boot 6: o pesado sobe; o nula-guarda mede, vê a RAM parada subir, chama
   `volta voltar 1` e reinicia sozinho;
4. boot 7: sobe no ponto, sem o pesado, mede de novo (boa) e mostra o aviso.

Resultado (7 boots, ~50 s cada no relógio do host):

| boot | tipo | boot medido | RAM parada |
|---|---|---|---|
| 1–5 | boa | 3,83 / 4,60 / 4,62 / 4,14 / 3,89 s | 125 a 128 MB |
| 6 (com o pesado) | **ruim** → voltou pro ponto 1 e reiniciou | 4,11 s | **197 MB** (+69 MB; limite +20 MB, piora grande: volta na hora) |
| 7 (no ponto) | boa | 3,92 s | 126 MB |

O boot vem do `/run/nulit/tempos` (do kernel até o último serviço de pé), não
é 0. Os 80 MB do tmpfs aparecem como +69 MB (a conta é MemTotal −
MemAvailable, não o tamanho do arquivo). O serial do boot 6 termina em `reboot: Restarting
system` (foi o nula-guarda), os outros em `Power down` (o script do teste).
Já o `nula-guarda medir` fora de runit/Nulit (como na máquina de teste) mostra
boot 0,00 s, porque não há serviços pra olhar.

No TCG tudo é ~10× mais lento (arquivos 2,8–5,8 s, processos 0,9–1,2 s), por
isso o teste usa `espera_s=10`, `repeticoes=3`, `ocupado_cpu_pct=80`; o resto é
o padrão.

## Gerar o pacote

```
CARGO_TARGET_DIR=/tmp/guarda-target cargo build --release --target x86_64-unknown-linux-musl
pacote/fazer_xbps.sh /caminho/do/xbps-create
```

Ou pelo xbps-src com `srcpkgs/nula-guarda/template` (depende de `nula-volta`).

## O que falta testar no PC real

- **runit de verdade**: aqui o boot pelo runit foi testado só com
  `supervise/status` falsos (`cargo test`); o QEMU usou o Nulit. Falta ver o
  tempo de boot com runsvdir, sddm/greetd e rede de verdade.
- **Ruído no Ryzen 5 4600G + RX 580**: os limites vieram de uma máquina de teste.
  Rode `nula-guarda medir` umas 10 vezes depois do login e veja se a RAM
  parada varia menos de 5%; se variar mais, suba `ram_pct`.
- **Sessão gráfica**: a RAM da sessão (KDE/Hyprland, navegador) fica fora da
  conta, mas a parte do sistema que a sessão puxa (Xwayland, pipewire do
  sistema) não. Ver se `espera_s=60` basta pro sistema assentar.
- **Notificação** via `notify-send` com a sessão aberta.
- **Atualização de verdade** pelo xbps-install em Rust do NulaOS (o QEMU
  simula a ordem dos ganchos com um script), e o template no xbps-src.
- **Jogo aberto no boot** (Steam começando sozinha): conferir que a medição sai
  `ocupado` e não vira base.
- **fstab** do NulaOS com `subvol=@`, sem `subvolid=` (o volta troca a `@` de
  lugar; com `subvolid` o boot seguinte subiria na raiz antiga).
