# procps-rs: parte do procps-ng em Rust (nula-procps 0.5.0)

Parte do procps-ng reescrita em Rust (crate `nula-procps`), com a mesma saída byte a byte:
stdout, stderr e código de saída, nos locales C e C.UTF-8. Licença GPL-2.0-or-later, a mesma do
procps-ng, porque segue o comportamento dele. São quatro binários, todos do mesmo código-fonte:
- `nula-procps`: um binário só que vira `pgrep`, `pkill`, `pidwait`, `pidof`, `pmap`, `ps`,
  `vmstat`, `w`, `free`, `uptime`, `sysctl` ou `pwdx` pelo nome com que é chamado;
- `nula-free`, `nula-uptime`, `nula-pwdx`: uma ferramenta só cada (src/so/). No binário grande o
  código todo fica residente na memória, e nessas três isso deixava o pico de RAM acima do C.
  Sozinhas (o LTO tira o resto) ficam abaixo do C.

A referência é o **procps-ng 4.0.6** (a versão do Void), compilado aqui sem systemd, como no
Void. Até a 0.3.0 a referência era o 4.0.4 do Ubuntu; contra o 4.0.4 a saída já não é igual.

Desde a 0.5.0 tudo é compilado com o **perfil enxuto** (`../perfil/nula-enxuto.sh`): a std do
Rust é recompilada junto (`-Zbuild-std`), com opt-level "s" e panic=immediate-abort. O
`nula-procps` caiu de 667 KB pra 358 KB. Junto vieram consertos de erro de escrita que a 0.4.0
tinha (stderr cheio dava panic; `free`, `uptime` e `vmstat` com stdout cheio ou fechado não
avisavam "write error"); o teste novo `testes/compara-escrita.sh` cobre isso (236 de 236; a 0.4.0
dava 149).

Números da Leva 10 (13/12/2026; tempo: média do hyperfine, 300 rodadas, só o núcleo 1; RAM: menor
pico de 5 rodadas, ru_maxrss):

| ferramenta | igual ao C 4.0.6 | tempo C → Rust | pico de RAM C → Rust | link no pacote |
|---|---|---|---|---|
| pgrep | 4150 de 4156 (os 6 são `-V`) | 5,5 → 2,0 ms | 3036 → 2184 KB | sim |
| pkill, pidwait | 1040 de 1044 (os 4 são `-V`) | 5,8 → 2,1 ms | 2952 → 2120 KB | sim |
| pidof | 8213 de 8213 | 2,2 → 1,5 ms | 2304 → 2192 KB | sim |
| pmap | 1985 de 1985 + 2494 de 2494 (processos reais) | 1,23 → 1,11 ms | 2444 → 2064 KB | sim |
| ps | 640 de 640 | `ps -ef` 5,5 → 2,7 ms | 4976 → 2384 KB | sim |
| vmstat | 490 de 500 (os 10 são `-V`) | 1,22 → 0,93 ms | 2212 → 1996 KB | sim |
| w | 1120 de 1120 + 336 de 336 | 2,8 → 2,1 ms | 2696 → 2128 KB | sim |
| free (`nula-free`) | free + uptime: 9154 de 9155 (só o `-V`) | 0,96 → 0,87 ms | 2068 → 1760 KB | sim (novo) |
| uptime (`nula-uptime`) | (junto com o free) | 0,98 → 0,88 ms | 2136 → 1820 KB | sim (novo) |
| pwdx (`nula-pwdx`) | 119 de 129 (os 10 são `-V`) | 0,85 → 0,86 ms (empate*) | 1892 → 1728 KB | sim (novo) |
| sysctl | 7530 de 7530 | 0,85 → 0,87 ms | 1848 → 2072 KB | **não** (RAM) |

\* pwdx: em 3 rodadas extras de 1000 execuções o Rust ficou de 0,2% mais lento a 1,8% mais rápido.

Regra do projeto: só ganha link o que não ficou pior que o C em tempo nem em RAM. O sysctl está
no `nula-procps` mas sem link: mesmo sozinho num binário pequeno ele ainda gasta ~40 KB a mais
que o do C (que só usa a libc). Pra usar mesmo assim:
`ln -s nula-procps /usr/lib/nula/procps/bin/sysctl`. Como ligar o resto: `NULA_PROCPS=1` (põe
/usr/lib/nula/procps/bin no PATH).

O que ficou de fora, de propósito:
- `kill`, `skill`, `snice`: o Void compila o procps-ng com `--disable-kill` e sem `--enable-skill`
  (o `kill` vem do util-linux), então não há o que trocar.
- `slabtop`, `tload`, `watch`, `top`, `hugetop`: não feitos (os quatro primeiros são interativos).
- O `ps` em Rust só responde quando a saída não é um terminal e não há `COLUMNS` (scripts,
  `ps aux | grep`, `$(ps -o pid= ...)`), e só com estas opções: `-e`/`-A`, `-f`, `-p`/`--pid`,
  `-o`/`--format` (os campos comuns), `--no-headers` e as letras BSD `a`, `u`, `x`. Todo o resto
  (terminal, `-L`/`-T`, árvore, `--sort`, `-C`, `-u`, `w`...) vai pro `/usr/bin/ps` do procps-ng com os
  mesmos argumentos (ou pro que estiver em `NULA_PS_C`), por isso o pacote depende do procps-ng.
- `-V` diz que é o nula-procps; o resto da saída é igual.

Coisas do C 4.0.6 que foram copiadas como são (pra saída ficar igual):
- `ps -e -p 1` mostra só o PID 1: com uma lista só de `-p`, o 4.0.6 lê só esses PIDs, na ordem
  dada (`-p 2,1` sai 2 e depois 1; `-p 1,1` sai duas vezes).
- `ps`: ` <defunct>` também na coluna `comm`; %CPU calculado em float a partir do
  CLOCK_BOOTTIME; classe 4 é `ISO`. Nome de usuário maior que a coluna é cortado com `+`.
- `uptime`: "0 users", "up 0 minute"; `-r` imprime `segundos uptime usuários cargas`; `-c` usa
  o início do processo 1; numa falha de leitura a mensagem mostra o errno que sobrou
  ("Success" no locale C, "No such file or directory" no C.UTF-8).
- `vmstat`: coluna que estoura a largura "empurra" a linha e as próximas colunas encolhem pra
  compensar; se qualquer contador de CPU anda para trás, a linha sai 0 0 100 0 0 0.
- `free`: tamanhos sem sinal (um "used" negativo sai como número enorme), conversões double →
  inteiro iguais às do x86.
- `pgrep`/`pkill`: nomes com bytes estranhos viram `?`; o `-q` manda o valor com
  pidfd_send_signal e siginfo SI_QUEUE; o buffer do `--echo` é reaproveitado entre processos
  (sai o comando do anterior quando o atual não tem), como no C.
- `uptime` e `w` contam usuários e sessões pelo utmp (é o caminho do C quando não há
  systemd/elogind, como no procps-ng do Void).
- `w`: o 4.0.6 nunca usa o ut_line do utmp pro TTY (o laço para no primeiro byte do buffer
  ainda vazio); o terminal vem de um filho (ou neto) do processo de login. Sem processo de login
  vivo, ou com usuário que não existe no passwd (sem `-u`), a linha não aparece. Na coluna FROM
  (desligada por padrão; `-f` liga) bytes não imprimíveis viram `-`; `-i` mostra o IP do utmp.

Pastas:
- `nula-procps/src/`: main.rs (escolhe o programa pelo nome), raiz.rs (entrada `main` comum a
  todos os binários), macros.rs (print!/eprint! que não dão panic), so/ (free.rs, uptime.rs,
  pwdx.rs: os binários pequenos, que incluem só o módulo da ferramenta), getopt.rs (igual ao getopt_long da
  glibc), cio.rs (saída pelo stdio da libc, pra buffer e erros de escrita baterem com o C),
  proc.rs (leitura do /proc, escape de nomes do 4.0.4 e do 4.0.6, terminais, namespaces) e um
  arquivo por ferramenta, mais os textos de ajuda. main.rs entra sem o início padrão do Rust
  (`#![no_main]`), pra que um stdout fechado dê "write error" como no C. Os binários só precisam da
  libc (glibc 2.35 ou mais nova).
- Testes (todos como root; tudo que mexe em sistema roda dentro de namespace):
  - `testes/compara.sh` + `fixture.py`: pgrep. `python3 testes/fixture.py /tmp/pfx &` e
    `bash testes/compara.sh /usr/bin/pgrep /usr/lib/nula/procps/bin/pgrep /tmp/pfx`.
  - `testes/pkill/compara-pkill.py`: pkill e pidwait, cada caso num `unshare -p -f --mount-proc`
    novo com alvos próprios (`gcc -O2 -static -pthread -o /tmp/alvo-sinal testes/pkill/alvo-sinal.c`;
    `python3 -I testes/pkill/compara-pkill.py /usr/bin /usr/lib/nula/procps/bin/nula-procps /tmp/alvo-sinal 1 100`).
    Nenhum sinal sai do namespace.
  - `testes/pidof/compara-pidof.py PIDOF_C RUST [semente] [n]` (pid namespace próprio).
  - `testes/pmap/compara-pmap.py PMAP_C RUST ALVO [semente] [n]` (alvo: `testes/pmap/alvo.c`) e
    `compara-reais.py` (todos os processos da máquina).
  - `testes/sysctl/sysctl_teste.py x SYSCTL_C RUST [semente] [n]`: árvore /proc/sys falsa em
    `unshare -m`; escrita de verdade só em `unshare -n -u -i`.
  - `testes/compara-free.sh FREE_C UPTIME_C RUST N [UPTIME_RUST]`: /proc/meminfo, uptime e
    loadavg falsos em `unshare -m` (com `nula-free` e `nula-uptime`: RUST=nula-free, UPTIME_RUST=nula-uptime).
  - `testes/compara-escrita.sh DIR_C DIR_RUST`: stdout em /dev/full, stdout fechado e stderr em
    /dev/full, em todas as ferramentas (DIR_RUST: pasta com os links, como /usr/lib/nula/procps/bin
    com um link `sysctl` a mais).
  - `testes/vmstat/`: /proc falso + shim.c que troca sleep() e time()
    (`gcc -O2 -shared -fPIC -o /tmp/vmshim.so testes/vmstat/shim.c -ldl`, ligar /tmp/vmstat no
    binário e `bash testes/vmstat/compara-vmstat.sh 1 60`; `CB=` escolhe o vmstat do C).
  - `testes/pwdx/compara-pwdx.sh` (`CB=` pwdx do C, `RB=` pwdx em Rust).
  - `testes/w/compara-w.py W_C RUST DORME TEMPO_SO [semente] [rodadas] [casos]`: cada rodada num
    `unshare -m -p -f --mount-proc` com utmp, passwd, devpts, /proc/uptime e loadavg falsos e
    processos de teste próprios (`dorme.c`); o `tempo.c` (LD_PRELOAD) fixa o time().
  - `testes/ps/compara-ps.sh PS_C RUST` num `unshare -p -f --mount-proc`; exporte `NULA_PS_C=` com
    o mesmo ps do C da comparação (é ele que recebe as opções que o Rust não faz).
- `ref/`: textos de ajuda tirados do C.
- `medicoes/`, `pacote/` (template e fazer_xbps.sh), `pacotes/` (.xbps x86_64 e SHA256SUMS).

Binários (sem símbolos): nula-procps 357688 bytes, nula-free 69520, nula-uptime 67048,
nula-pwdx 39120. Compilar com o perfil Nula + enxuto (precisa do código da std: `rustup component
add rust-src`, no Void o pacote `rust-src`):
`source ../perfil/nula-env.sh && source ../perfil/nula-enxuto.sh && cargo build --release --locked $NULA_ENXUTO_ARGS`
(sai em target/x86_64-unknown-linux-gnu/release/; se a pasta do projeto for um FUSE que não deixa
rodar build scripts, use `CARGO_TARGET_DIR=/tmp/...`). Com o perfil enxuto um panic vira SIGILL
sem mensagem (o código não deve dar panic; os de escrita foram tirados na 0.5.0).
Pacote: `bash pacote/fazer_xbps.sh XBPS_CREATE PASTA_DOS_BINARIOS` (ver o começo do script):
`pacotes/nula-procps-0.5.0_1.x86_64.xbps` (215768 bytes).
