# nula-defensivo

Arquitetura defensiva mínima pros componentes do NulaOS, no estilo do Gerenciador de
Tarefas do Windows como o Dave Plummer descreve: a ferramenta que você abre quando o
sistema engasga tem que ser a última coisa a engasgar.

- `COMPONENTES.md`: quais partes do Nula ganham com isso e por quê (10 listadas).
- `RESULTADOS.md`: as medições (tabelas geradas por `bench/resumir.py`).
- `SEGURANCA.md`: o que a tela de bloqueio, o agente de senha e os atalhos fazem com a senha e o teclado, e os riscos.

## O que tem aqui

| Pasta | O que é |
|---|---|
| `nula-defensivo/` | A biblioteca (Rust, só depende da `libc`). 9 módulos pequenos e independentes. |
| `nula-top/` | Monitor de processos (setas, P/M ordena, k = TERM, 9 = KILL, q sai). |
| `nula-oom/` | Matador de OOM (mesma ideia do earlyoom). Serviço runit em `pacote/`. |
| `nula-sos/` | Console de emergência: `ps`, `top`, `mem`, `matar`, `maior`, `cache`, `reiniciar`... sem criar processo. |
| `nula-tela/` | Biblioteca de tela Wayland mínima (protocolo escrito à mão, sem libwayland): memória compartilhada, fonte embutida, desenho, teclado via xkbcommon. |
| `nula-trava/` | Tela de bloqueio (`nula-trava -f` trava e volta). PAM padrão, falha fechada. |
| `nula-senha/` | Agente de senha do polkit (a janelinha do pkexec/"digite a senha"). D-Bus escrito à mão, sem GTK. |
| `nula-atalhos/` | Atalhos globais lidos do teclado (evdev), config no estilo do sxhkd. Funciona em qualquer compositor e no console. |
| `bench/` | Scripts de medição e os JSON brutos. |
| `pacote/` | Template xbps-src + serviço runit, e o `.xbps` pronto. |

### Os padrões da biblioteca

| Módulo | Padrão |
|---|---|
| `unica` | Instância única por socket Unix abstrato: sem arquivo de trava, some sozinho se o processo morrer. A 2ª chamada manda "mostrar" pra 1ª. |
| `fixar` | `mlockall` (páginas na RAM, nada de reler o binário do disco com a memória apertada) + pilha pré-tocada. |
| `prioridade` | nice, SCHED_RR leve (com RESET_ON_FORK), E/S em tempo real, oom_score_adj, cgroup reservado (v2, ou cpu do v1 no modo híbrido). Melhor esforço, com relatório do que pegou. |
| `quadro` | Terminal que só redesenha as linhas que mudaram, num write só, com buffers alocados uma vez. |
| `leitor` | /proc lido por `pread` num fd aberto uma vez, buffer fixo, sem alocar. |
| `sinais` | signalfd: sinais entram no mesmo `poll` do resto. |
| `laco` | poll + timerfd: dorme de verdade entre eventos. |
| `falha` | Pânico restaura o terminal, escreve uma linha com write(2) e sai (panic=abort). |
| `segredo` | Buffer de senha fixo, preso na RAM (mlock), fora de core dump, zerado com escrita volátil. |

Ordem que importa: `blindar()` faz a parte barata (prioridade) antes da primeira tela;
`completar()` faz a parte cara (mlock + cgroup, 1 a 20 ms) depois. Serviços que sobem
antes do aperto (nula-oom) chamam as duas logo de cara.

Os binários são estáticos (musl) de propósito: ferramenta de emergência não pode
depender de libc.so/ld.so. Isso também derruba a RAM: ~1 MB de RSS cada. Exceções:
`nula-trava` e `nula-senha` usam a glibc, porque o PAM carrega módulos com `dlopen` e o
teclado usa a libxkbcommon. Pra compensar, eles travam as próprias páginas na RAM logo
depois de abrir.

## Compilar

    cargo build --release --target x86_64-unknown-linux-musl
    # perfil Nula: RUSTFLAGS="-C target-cpu=x86-64-v3" (LTO fat, cgu=1, panic=abort já estão no Cargo.toml)

`nice` negativo, tempo real, mlock sem limite e cgroup precisam de root ou de
`setcap cap_sys_nice,cap_ipc_lock+ep`. Sem isso tudo roda do mesmo jeito, só sem a parte
que não pegou (a linha "defesa:" do nula-top mostra o que pegou).

## Pacote

Quatro pacotes em `pacote/`, feitos com o xbps-create em Rust do Nula (templates
xbps-src em `pacote/srcpkgs/`):

- `nula-trava`: `/usr/bin/nula-trava` e `/etc/pam.d/nula-trava`. Depende de pam e libxkbcommon.
  No niri: `bind "Super+L" { spawn "nula-trava" "-f"; }` ou pelo nula-atalhos.
- `nula-senha`: `/usr/bin/nula-senha`. Depende de polkit e libxkbcommon. Subir junto com
  a sessão (niri: `spawn-at-startup "nula-senha"`) no lugar do polkit-gnome/lxpolkit.
- `nula-atalhos`: `/usr/bin/nula-atalhos` e o exemplo `/etc/nula/atalhos`. Leia a parte
  do grupo `input` em `SEGURANCA.md` antes de ligar.

E o primeiro, `pacote/nula-defensivo-0.1.0_1.x86_64.xbps`:
Instala `/usr/bin/nula-{top,oom,sos}` e `/etc/sv/nula-oom` (**não liga nada sozinho**).
Pra trocar o earlyoom pelo nula-oom:

    rm /var/service/earlyoom && ln -s /etc/sv/nula-oom /var/service/

Desde o revision 2 o nula-tune liga o nula-oom no lugar do earlyoom (decidido com o
nula-bench, ver `nula-bench/MEMORIA.md`). Mudanças no nula-oom que saíram desses testes:

- Depois de matar, espera o processo sumir (pidfd) e a memória voltar antes de olhar de
  novo. Antes ele matava um segundo processo (o jogo) uns 80 ms depois do primeiro,
  porque a memória ainda não tinha voltado.
- Com zram a swap só acaba quando a RAM já acabou, então esperar "RAM e swap no fim"
  atrasava demais. Agora também mata se a RAM livre está abaixo do limite e a pressão
  total (PSI full) fica em 25% ou mais por 10 segundos seguidos (`-p`, `--psi-janela`).
  Encher a memória de uma vez dá picos de 70 a 90% por uns 6 s e não mata ninguém;
  um vazamento de verdade fica em 35 a 50% sem parar.
- Padrão do serviço: `-m 15 -s 15`.

O `nula-sos` não vem como serviço no tty12 de propósito: sem pedir senha, seria um
terminal root pra qualquer um com o teclado. Próximo passo: autenticação PAM dentro dele.

## O que não foi testado

Tudo foi medido num Ubuntu 24.04 (kernel 6.18) na nuvem, porque daqui não dá pra
baixar do mirror do Void. Falta:

- Rodar no Void de verdade (runit, `vsv`, xbps-install do `.xbps`).
- Gatilho PSI do nula-oom: a sandbox não deixou registrar (psi=false); no Void como root deve pegar.
- `oom_score_adj` negativo e `memory.min` foram negados pelo container.
- O cgroup v2 com controladores (aqui era híbrido; usou `cpu.shares` do v1).
- Terminal real (as medições usam um pty controlado por script).
- O template xbps-src não foi rodado (falta xbps-src e o rust-std musl do Void).
- `nula-trava` e `nula-senha` foram testados no sway sem tela, não no niri; o teclado
  veio do wtype. `nula-atalhos` leu eventos de um FIFO (a VM não tem `/dev/input`).
- O `polkit-gnome` só subiu com um elogind falso (a VM não tem sessão de login) e a
  janela dele não abriu, então dele só tem a RAM parada.
