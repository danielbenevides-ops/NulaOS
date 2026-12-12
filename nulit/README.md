# Nulit

O init do NulaOS, escrito em Rust. Um binário estático de ~530 KB que entra como PID 1,
monta o básico, lê um grafo de serviços já compilado e sobe tudo em paralelo.

**Estado:** protótipo funcionando e medido em máquina virtual. Ainda não foi testado no Void de
verdade nem em hardware. Fica neste branch (`nulit`) e não substitui o runit do NulaOS até
alguém decidir isso.

## Números (resumo)

Tudo medido no QEMU **sem KVM** (emulação TCG, que é bem mais lenta que hardware). Os
números absolutos valem pra comparar os inits entre si, não pro tempo real no seu PC.

Mesmo sistema, mesmos 20 serviços + getty + sysctl, kernel 6.8 sem initramfs, 5 boots de
cada, mediana (mín–máx):

| init | PID 1 → login | PID 1 → tudo de pé | RAM do init (PSS) | RAM usada no sistema |
|---|---|---|---|---|
| **Nulit** | **66 ms** (63–78) | **133 ms** (126–188) | **0,5 MB** | **29,4 MB** |
| s6 (s6-svscan) | 1179 ms | 1511 ms | 4,1 MB | 34,8 MB |
| runit | 1360 ms | 1465 ms | 3,0 MB | 34,4 MB |
| finit | 2076 ms | 2076 ms | 1,4 MB | 30,3 MB |
| systemd | 4389 ms | 5569 ms | 12,5 MB | 48,6 MB |

Com udev (cenário B), o Nulit chega no login em 84 ms; o melhor dos outros (s6) em 2,9 s.
Detalhes em `resultados/tabelas.md`.

Fora de VM (PID namespace + chroot, 200 serviços, sem estágio 1): Nulit sobe tudo em ~24 ms
com 0,6 MB; runit ~147 ms com 18,8 MB; s6 ~132 ms com 27,5 MB (`resultados/nativo-200-servicos.txt`).

### O resto do boot

O init sozinho já não é o gargalo: depois do Nulit, quase todo o tempo é o kernel.

| kernel (com o Nulit) | kernel → PID 1 | login no relógio do host | RAM usada |
|---|---|---|---|
| Ubuntu genérico + initramfs | 5,11 s | 7,63 s | 140 MB |
| Ubuntu genérico sem initramfs | 2,08 s | 4,52 s | 110 MB |
| kernel "nula" (defconfig + guest, tudo embutido) | 1,74 s | 3,83 s | 29,6 MB |
| kernel "slim" (sem tracing, som, USB, DRM, rede sem fio…, LZ4) | **1,01 s** | **2,71 s** | **26,0 MB** |

O kernel slim é só pra VM (não tem SATA, USB nem GPU). Ele mostra o que cortar: no hardware,
a receita é um kernel com os drivers da máquina embutidos, sem initramfs, sem
`BLK_DEV_IO_TRACE`/ftrace, compressão LZ4, e o Nulit como init. Configs em
`bench/kernel-nula.config` e `bench/kernel-slim.config`.

## Por que é mais rápido

1. **Nada de shell no caminho.** runit, s6 e finit passam pelo estágio 1 em shell
   (`mount`, `hostname`, `ip link`, `sysctl`…). O Nulit faz isso com syscalls direto.
2. **Grafo pré-compilado.** `nulit compilar` lê `/etc/nulit/servicos`, resolve dependências,
   caminhos absolutos dos executáveis e usuários, e grava `/etc/nulit/grafo` (binário). No boot
   ele só lê esse arquivo. Se a pasta mudou, ele percebe pela data e lê os textos de novo.
3. **Paralelismo máximo.** Tudo que não depende de nada sobe junto, na ordem de prioridade
   (getty com prioridade 100 sai primeiro).
4. **Pronto de verdade.** Um serviço só libera os dependentes quando avisa que está pronto
   (`fd:N` estilo s6, `notify` estilo systemd, `sai` pra oneshots), sem `sleep`.
5. **Sob demanda.** Com `socket = tcp:22` ou `unix:/run/x.sock` o Nulit abre a porta e só
   sobe o serviço na primeira conexão (`LISTEN_FDS`, compatível com systemd).
6. **Um processo só.** Não tem um supervisor por serviço (runsv, s6-supervise). Por isso a
   RAM fica em ~0,5 MB.

## Usar

```sh
cargo build --release --target x86_64-unknown-linux-musl
cp target/x86_64-unknown-linux-musl/release/nulit /usr/bin/
ln -s nulit /usr/bin/poweroff   # idem reboot, halt
nulit compilar                   # gera /etc/nulit/grafo
# no boot: init=/usr/bin/nulit
```

Comandos:

```sh
nulit status                     # estado de cada serviço
nulit tempos                     # quanto cada um levou no boot
nulit verificar                  # ordem de partida, sem gravar nada
nulit parar|iniciar|reiniciar sshd
nulit desligar | nulit reiniciar
nulit importar-runit /etc/runit/runsvdir/default   # reaproveita os serviços do runit
```

## Formato de um serviço

Um arquivo por serviço em `/etc/nulit/servicos/<nome>`:

```ini
exec = dbus-daemon --system --nofork --print-address=4
pronto = fd:4              # imediato (padrão) | fd:N | notify | sai
depende = udev-dispositivos
tipo = longo               # longo (padrão) | unico (oneshot)
prioridade = 0             # maior sobe antes quando dá empate
reiniciar = sim            # padrão sim pra longo, nao pra unico
socket = tcp:22            # opcional: ativação sob demanda
usuario = nobody           # opcional
dir = /var/lib/x           # opcional
log = console              # console | nulo | /caminho/arquivo
ambiente = CHAVE=valor
```

Exemplos em `exemplos/servicos`. Configuração geral em `/etc/nulit/nulit.conf`
(`exemplos/nulit.conf`).

Um serviço que cai volta sozinho, esperando 100 ms, 200 ms… até 5 s (zera se ficou de pé mais
de 10 s). Se um oneshot falha, quem depende dele não sobe e aparece como falhou no `status`.

## Testes

- `cargo test`: parser, ordem e detecção de ciclo, ida e volta do grafo.
- `testes/integracao.sh <rootfs> <binário>`: sobe o Nulit como PID 1 num namespace e confere 14
  coisas (oneshot, dependência, falha propagada, `fd:N`, `notify`, socket TCP sob demanda,
  reinício, usuário, log em arquivo, comandos, desligar com serviço que ignora TERM). Tudo ok.

## Como foi medido

- `bench/montar_rootfs.sh` monta o mesmo Ubuntu 24.04 (debootstrap) com a mesma carga pra cada
  init; `bench/imagens.sh` gera as imagens; `bench/rodar.sh` roda os boots intercalados;
  `bench/resumo.py` faz as tabelas.
- `bench/t0` grava o instante em que o PID 1 começa; `bench/medidor` espera o getty e todos os
  serviços existirem, lê os tempos e a RAM e desliga a VM.
- QEMU TCG, `-smp 2 -m 1024`, disco virtio em modo snapshot.

## O que não deu pra medir (ainda)

- **Hardware real e KVM:** nada. Só emulação. No seu PC o kernel → PID 1 deve ficar bem abaixo
  de 1 s, e aí a diferença do init pesa ainda mais.
- **dinit e s6-linux-init:** não estavam disponíveis pra instalar aqui. O s6 foi medido como
  estágio 1 em shell + `s6-svscan`.
- **Void:** o runit comparado é o 2.1.2 do Ubuntu, não o 2.3.1 do Void, e o Nulit não rodou no
  Void ainda. O próximo passo é a sessão do Void subir a ISO com `init=/usr/bin/nulit`.
- **udev:** no cenário B o Nulit libera o login sem esperar o `udevadm settle` (quem precisa de
  dispositivo declara `depende = udev-dispositivos`). runit e s6 esperam o settle no estágio 1.
  É uma escolha de projeto, mas entra na conta.
- **Risco do desenho:** como o Nulit supervisiona tudo de dentro do PID 1, um bug nele derruba o
  sistema (kernel panic). runit e s6 isolam isso num processo por serviço. O código é pequeno
  (~1700 linhas, `panic = abort`) e não tem `unwrap` no laço principal, mas precisa de mais
  tempo rodando antes de virar padrão.

## Arquivos

```
src/            código do Nulit (main, pid1, servico, sistema)
testes/         teste de integração
exemplos/       serviços e nulit.conf de exemplo
bench/          scripts de medição, medidor, t0, configs de kernel
resultados/     dados brutos (.jsonl) e tabelas
void/template   receita xbps-src (opcional, não troca o runit)
```
