# procps-rs: parte do procps-ng em Rust (nula-procps 0.4.0)

Parte do procps-ng reescrita em Rust (crate `nula-procps`, um binário só que vira `pgrep`, `pkill`,
`pidwait`, `pidof`, `pmap`, `ps`, `vmstat`, `w`, `free`, `uptime`, `sysctl` ou `pwdx` pelo nome), com a
mesma saída byte a byte: stdout, stderr e código de saída, nos locales C e C.UTF-8. Licença
GPL-2.0-or-later, a mesma do procps-ng, porque segue o comportamento dele.

A referência agora é o **procps-ng 4.0.6** (a versão do Void), compilado aqui sem systemd, como
no Void. Até a 0.3.0 a referência era o 4.0.4 do Ubuntu; o 4.0.6 mudou o escape de nomes, o
uptime, o vmstat, o ps e o pgrep, e tudo foi portado. Contra o 4.0.4 a saída já não é igual.

| ferramenta | igual ao C 4.0.6 | tempo C → Rust | pico de RAM C → Rust | link no pacote |
|---|---|---|---|---|
| pgrep | 4146 de 4156 (os 10 são corridas com processos de outros) | 5,4 → 2,0 ms | 2932 → 2272 KB | sim |
| pkill, pidwait | 1044 de 1044 | 5,3 → 1,9 ms | 2932 → 2144 KB | sim (novo) |
| pidof | 8603 de 8603 | 2,2 → 1,5 ms | 2268 → 2200 KB | sim (novo) |
| pmap | 1985 de 1985 + 1504 de 1504 (processos reais) | 1,3 → 1,1 ms | 2408 → 2176 KB | sim (novo) |
| ps | 640 de 640 | `ps -ef` 6,5 → 3,4 ms | 4836 → 2772 KB | sim |
| vmstat | 490 de 500 (os 10 são `-V`) | 1,3 → 1,0 ms | 2176 → 2176 KB | sim |
| w | 5936 de 5936 | 2,8 → 2,4 ms (`-t` 3,3 → 2,5) | 2748 → 2468 KB | sim (novo) |
| sysctl | 7530 de 7530 | 0,95 → 0,91 ms | 1820 → 1920–2120 KB | **não** (RAM) |
| free, uptime | 4268 de 4270 (só o `-V`) | 0,98 → 0,94 ms | ~2070 → 2140–2350 KB | **não** (RAM) |
| pwdx | 119 de 129 (os 10 são `-V`) | — | 1896 → 2140 KB | **não** (RAM) |

Regra do projeto: só ganha link o que não ficou pior que o C em tempo nem em RAM. Os que não
ganharam estão no binário mesmo assim; pra usar: `ln -s nula-procps /usr/lib/nula/procps/bin/free`.
Por que free, uptime, sysctl e pwdx perdem em RAM: o código do binário (~460 KB) fica todo
residente (o kernel mapeia blocos grandes de uma vez), enquanto esses quatro no C usam só a libc
ou um pedaço pequeno da libproc2. Nos programas maiores (ps, pgrep) o Rust ganha porque não
carrega a libproc2. Como ligar: `NULA_PROCPS=1` (põe /usr/lib/nula/procps/bin no PATH).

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
- `nula-procps/src/`: main.rs (escolhe o programa pelo nome), getopt.rs (igual ao getopt_long da
  glibc), cio.rs (saída pelo stdio da libc, pra buffer e erros de escrita baterem com o C),
  proc.rs (leitura do /proc, escape de nomes do 4.0.4 e do 4.0.6, terminais, namespaces) e um
  arquivo por ferramenta, mais os textos de ajuda. main.rs entra sem o início padrão do Rust
  (`#![no_main]`), pra que um stdout fechado dê "write error" como no C. O unwinder entra
  estático (libgcc_eh.a, do gcc), então o binário só precisa da libc (glibc 2.35 ou mais nova).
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
  - `testes/compara-free.sh FREE_C UPTIME_C RUST N`: /proc/meminfo, uptime e loadavg falsos em
    `unshare -m`.
  - `testes/vmstat/`: /proc falso + shim.c que troca sleep() e time()
    (`gcc -O2 -shared -fPIC -o /tmp/vmshim.so testes/vmstat/shim.c -ldl`, ligar /tmp/vmstat no
    binário e `bash testes/vmstat/compara-vmstat.sh 1 60`; `CB=` escolhe o vmstat do C).
  - `testes/pwdx/compara-pwdx.sh`.
  - `testes/w/compara-w.py W_C RUST DORME TEMPO_SO [semente] [rodadas] [casos]`: cada rodada num
    `unshare -m -p -f --mount-proc` com utmp, passwd, devpts, /proc/uptime e loadavg falsos e
    processos de teste próprios (`dorme.c`); o `tempo.c` (LD_PRELOAD) fixa o time().
  - `testes/ps/compara-ps.sh PS_C RUST` num `unshare -p -f --mount-proc`; exporte `NULA_PS_C=` com
    o mesmo ps do C da comparação (é ele que recebe as opções que o Rust não faz).
- `ref/`: textos de ajuda tirados do C.
- `medicoes/`, `pacote/` (template e fazer_xbps.sh), `pacotes/` (.xbps x86_64 e SHA256SUMS).

Binário: 667 KB (sem símbolos). Compilar com o perfil Nula:
`source ../perfil/nula-env.sh && cargo build --release` (se a pasta do projeto for um FUSE que
não deixa rodar build scripts, use `CARGO_TARGET_DIR=/tmp/...`).
Pacote: `bash pacote/fazer_xbps.sh` (ver o começo do script).
