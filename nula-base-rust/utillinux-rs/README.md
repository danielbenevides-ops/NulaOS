# utillinux-rs: ferramentas do util-linux em Rust

Um binário só, `nula-utillinux`, que faz o papel de várias ferramentas do util-linux. Ele escolhe a
ferramenta pelo nome com que é chamado (link simbólico) ou pelo primeiro argumento
(`nula-utillinux column -t`). A saída é a mesma do programa em C, byte a byte: stdout, stderr e
código de saída, no locale C e no C.UTF-8. O `-V` pode diferir.

Referência dos testes: util-linux **2.39.3** (Ubuntu, nesta máquina). O Void usa o **2.41.4**.
Onde a saída muda entre as versões, o Rust segue o 2.41.4, conferido pelo código-fonte dele. Nos
testes daqui, o Rust roda com `NULA_UL_COMPAT=2.39` pra fazer como o 2.39 e poder comparar.

## Ferramentas

| ferramenta | iguais ao C | tempo C → Rust | pico de RAM C → Rust | ativada |
|---|---|---|---|---|
| getopt | 3322/3326 (só `-V` difere) | 0,85–1,01 → 0,70–0,80 ms | 2060 → 664–736 KB | sim |
| rev | 480/480 | 117 → 79 ms (9,5 MB); 0,98 → 0,78 ms | 2024 → ~900 KB | sim |
| namei | 2494/2494 | 1,12–1,31 → 0,81–0,89 ms | ~2400 → ~1000 KB | sim |
| whereis | 1800/1812 (só `-V` difere) | 1,74 → 1,71 ms; 1,28 → 1,05 ms | ~2040 → ~960 KB | sim |
| findmnt | 27886/27886 (5 rodadas) | 1,3–1,5 → 0,9–1,0 ms; 62,8 → 12,7 ms (3000 montagens) | 3200 → 1100 KB | sim |
| column | 12764/12764 (3 rodadas) | 2,3 → 1,0 ms; 1,9 → 1,2 ms (`-t`); 69,9 → 23,9 ms (20000 linhas) | 2370 → 1320 KB | sim |
| setsid | 172/172 | 1,79 → 1,61 ms | 1992 → 1352 KB | sim |
| flock | 520/520 | 1,80 → 1,68 ms; 2,50 → 2,36 ms (`-c`) | 2060 → 1324 KB | sim |
| look | 4894/4894 (2 sementes) | 0,93 → 0,75 ms (dicionário de 100 mil palavras) | 2468 → 1472 KB | sim |
| taskset | 364/364 | 1,69 → 1,55 ms; 0,93 → 0,79 ms (`-p`) | 1876 → 1184 KB | sim |
| ionice | 550/550 | 1,05 → 0,77 ms; 1,71 → 1,61 ms (com comando) | 2004 → 900 KB | sim |
| renice | 298/298 | 0,93 → 0,73 ms | 2000 → 1096 KB | sim |
| chrt | 784/784 contra o 2.39 e 784/784 contra o 2.41 | 1,02 → 0,83 ms (`-p`); 1,67 → 1,59 ms (com comando) | 2052 → 920 KB | sim |
| uuidparse | 990/990 contra o 2.39 e 844/844 contra o 2.41 | 1,08 → 0,91 ms; 21,9 → 12,5 ms (6000 da entrada) | 2284 → 1572 KB | sim |
| mcookie | 834/834 (stderr e código; o stdout é aleatório, só o formato) + MD5 20/20 | 0,99 → 0,80 ms; 31,1 → 30,3 ms (20 MB) | 2112 → 1236 KB | sim |
| cal | 2954/2954 + 6554/6554 (2 sementes; metade contra o 2.39, metade contra o 2.41) | 1,02 → 0,95 ms; 1,06 → 0,87 ms (`-y`); 5,1 → 2,3 ms (2000 meses) | 2320 → 1468 KB | sim |
| kill | 6262/6262 (2.41 e 2.39, só dentro de `unshare -p`) | 0,93–1,19 → 0,74–0,84 ms | 1916–2044 → 1068–1184 KB | sim |
| hexdump, hd | 7286 + 11685 + 11684, todos iguais (3 sementes) | 1,02 → 0,87 ms (100 B); 30,4 → 20,4 ms (`-C` 300 KB); 29,1 → 16,0 ms (`-c`) | ~2260 → 1332–1396 KB | sim |
| rename | 3484 + 7084, todos iguais (compara também a pasta depois) | 0,88–1,04 → 0,72–0,89 ms | ~2050 → 1148–1256 KB | sim |
| uuidgen | 8530 + 12530, todos iguais | 0,90 → 0,76 ms; 2,61 → 0,95 ms (`-C 1000`) | 1940–2072 → 1264–1324 KB | sim |
| logger | 5881 + 8681, todos iguais (só sockets Unix de teste) | 1,08 → 0,86 ms; 39,8 → 38,7 ms (2000 linhas) | 2080–2396 → 1276–1596 KB | sim |
| lsmem | 3996 + 8796, todos iguais (/sys de verdade e árvores falsas) | 2,46 → 2,32 ms; 29,4 → 25,9 ms (2000 blocos, `-a`) | 2244 → 1436 KB | sim |

Números completos em `medicoes/medicoes.txt`. "Ativada" quer dizer que o pacote põe o link
`/usr/lib/nula/utillinux/bin/FERRAMENTA` (lista em `pacote/FERRAMENTAS`). Só é ativada a
ferramenta que ficou igual ao C e não ficou pior em tempo nem em RAM.

Binário: cerca de 1,8 MB (1.770.856 bytes na 0.2.0_1; era 1.571.208 na 0.1.0_2), estático (static-pie com a glibc), só com a crate `libc`. O C de cada
ferramenta é pequeno, mas usa as bibliotecas do util-linux (libmount, libsmartcols, libblkid).

Revisão 0.1.0_2 (13/12): compilado com o perfil enxuto (`../perfil/nula-enxuto.sh`: std recompilada
junto com -Zbuild-std, panic=immediate-abort) com opt 3, mais o +crt-static de sempre. O binário caiu
de 1.873.480 pra 1.571.208 bytes e o pico de RAM ficou menor ou igual em todos os 30 casos medidos
(até -400 KB; ex.: cal -y 1312 -> 1120 KB, getopt 1040 -> 876 KB), com o mesmo tempo. Com opt "s"
a RAM caía mais, mas os casos pesados ficavam até 27% mais lentos (findmnt -s com fstab grande).
Testes de novo: 29210/29226 iguais (só o `-V` difere). Junto veio um conserto: com o stderr cheio
ou fechado (`2>/dev/full`, `2>&-`) o C sai com erro no fim (close_stdout olha o stderr) e o Rust não
saía; agora sai igual (getopt 3, os outros 1). Detalhes em `medicoes/medicoes.txt`, seção 13/12.

Versão 0.2.0_1 (leva 11, 13/12): entram kill, hexdump/hd, rename, uuidgen, logger e lsmem. Nesta
leva as referências 2.41.4 foram compiladas aqui (o arquivo da ferramenta do v2.41.4 na árvore
2.39.3) e cada ferramenta foi comparada com o 2.41.4 e com o 2.39.3. Os C de referência são
estáticos nas libs do util-linux (começam mais rápido que o C dinâmico do Void), então a medida de
tempo favorece o C. Detalhes em `PROGRESSO-leva11.md` e `medicoes/medicoes.txt` (seção Leva 11).
lscpu ficou de fora (grande demais pra ficar igual byte a byte nesta leva); wall, more e blkid
também (opcionais).

## Como ligar

Nada muda sozinho. O pacote instala em `/usr/lib/nula/utillinux/bin` e um
`/etc/profile.d/nula-utillinux.sh`. Pra usar, `export NULA_UTILLINUX=1` (no `~/.profile`, antes do
login): isso põe a pasta na frente do PATH. Ou chame direto `/usr/lib/nula/utillinux/bin/column`.

## O que vai pro C

O pacote depende do `util-linux`. Quando o Rust não faz algo, ele chama o programa em C
(`/usr/bin/FERRAMENTA`, ou a pasta de `NULA_UTILLINUX_C`) com os mesmos argumentos, antes de
imprimir qualquer coisa. Com `NULA_UTILLINUX_DEBUG=1` ele avisa no stderr quando faz isso.
- Sempre: locale com tradução instalada (as mensagens sairiam traduzidas), `-h`/`--help` em
  algumas ferramentas (o texto mudou do 2.39 pro 2.41), `-V`, erros de opção.
- findmnt: terminal no stdout, `-m -N -p -x -D -I -e -R -U -Q -H -w`, `--verbose --vfs-all
  --shadowed --hyperlink --id --uniq-id --output-all --kernel=listmount`, colunas que leem o disco
  (LABEL, UUID, SIZE...), etiquetas (`LABEL=...`), `/dev/root`, formato swaps, variáveis
  `LIBMOUNT_*`/`LIBSMARTCOLS_*` de depuração.
- column: `-C -W -e`, `LIBSMARTCOLS_*`, árvore (`-r`) que precisa encolher, árvore com ciclo, `-O`
  com coluna repetida. Quando a decisão só sai depois de ler o stdin, o C recebe a mesma entrada
  por um cano.
- uuidparse: `-o` inválido, `-J` junto com `-r`, `LIBSMARTCOLS_*` e tabela que a mini-libsmartcols
  não sabe montar (a entrada já lida vai pro C por um cano).
- taskset: faixa de CPUs que faz o C entrar em laço infinito (o C também trava; o Rust só repassa).
- mcookie: `-m` que não seja um número decimal simples (sufixos como `1K`, zero à esquerda...).
- chrt (2.41): o caso em que o 2.41 chama execvp sem comando (o C do 2.41 cai).
- kill: nada (o Void não tem o kill do util-linux; `-h` e `-V` são do Rust).
- hexdump/hd: `-L/--color` e `_L`, `TERMINAL_COLORS_DEBUG`, locale de LC_CTYPE/LC_NUMERIC que não
  seja C/POSIX/C.*, formatos em que o C lê fora da string ou tem comportamento indefinido, `%s` sem
  precisão segura, largura/precisão > 65536, contagens negativas, bloco > 16 MiB.
- rename: `-i` com stdin num terminal ou com locale de mensagens que não seja C/POSIX/C.*.
- uuidgen: `-t` e `-6` (relógio da libuuid, uuidd, MAC), e o getrandom falhar.
- logger: `-n/--server` (rede), `-S 0` ou maior que 256 MiB, usuário fora do /etc/passwd sem `-t`.
- lsmem: terminal no stdout, `LIBSMARTCOLS_*`/`ULPATH_DEBUG`, `--sysroot` enorme, nenhum bloco
  memoryN ou block_size_bytes vazio/ilegível (mensagens com errno que sobrou).
- cal: terminal no stdout (cores e largura do terminal), `--color` que não seja `auto`/`never`,
  locale de datas que não seja C/POSIX/C.UTF-8, `-c` que não seja número simples até 1000, `-n`
  acima de 10000, um argumento só que não é número nem nome de mês (datas como `now` ou
  `2024-01-15`), e o caso em que o primeiro mês sai de 1-12 (o C imprime "(null)").

## Diferenças entre 2.39 e 2.41 seguidas pelo Rust

- rev: multibyte inválido dá "rev: fgetwc() failed" (o 2.39 trava no locale C com bytes não-ASCII).
- whereis: nome vazio (o 2.39 imprime lixo).
- findmnt: lista de pseudo-sistemas de arquivos (2.41 inclui fuse.portal e pidfs), opção começando
  com "=" é erro, montagens repetidas na árvore, largura de coluna sem contar o cabeçalho com `-n`,
  opções novas (`-I`, `-Q`, `-H`, `--id`...) vão pro C.
- column: largura no modo colunas ignora ESC de cor e de link; `-S/--use-spaces`; nome de coluna
  também na forma "shellvar"; o 2.39 trava quando nem a largura mínima cabe e o 2.41 não.
- chrt: linha "runtime parameter" pra SCHED_OTHER/BATCH quando o kernel dá um runtime (o kernel
  6.x dá 2100000 aqui, então a saída do `-p` muda); `-T` aceito em OTHER/BATCH; "--" antes do
  comando é pulado; mensagens de erro novas.
- uuidparse: tipos `time-v6`, `time-v7` e `vendor`; TYPE e TIME vazios pra variantes que não são
  DCE; TIME pros v6 e v7.
- cal: `--week` sem ano mostra o mês da semana pedida (o 2.39 mostrava o mês atual);
  `--week==N` aceito; o resto da diferença é de cores (vai pro C).
- look, taskset, ionice, renice, mcookie, setsid, flock: só o texto do `-h` mudou (vai pro C).
- kill: `-l 0xMÁSCARA`, `--list=0x...`, `-d/--show-process-state`.
- hexdump: `-X/--one-byte-hex` e o laço de exibição com resto (`rem`).
- rename: o nome vem do ul_basename (corta as barras do fim: "dir//" vira "dir").
- uuidgen: `-C/--count`, `-6`, `-7` e opções mutuamente exclusivas.
- logger: aviso do `-f` com mensagem ("; file is ignored"), limite do `-S` também no prefixo `<PRI>`.
- lsmem: resumo com 32 colunas (2.39: 23), nó procurado em todos os blocos, block_size_bytes sem
  `\n` lido inteiro (o 2.39 perdia o último caractere).

Pra conferir chrt, uuidparse e cal contra o 2.41 de verdade, compilei aqui o C do 2.41.4 deles
(o cal também no 2.39, porque o Ubuntu não traz o cal do util-linux):
a árvore do 2.39.3 com os arquivos da ferramenta trocados pelos do 2.41.4 (baixados do GitHub,
tag v2.41.4). Ficam em /tmp/ul-ref/bin241 e os testes usam com `NULA_UTILLINUX_C` apontando pra
lá. Isso só funciona quando a mudança do 2.41 fica no arquivo da própria ferramenta; o uuidparse
desse jeito ainda usa a libsmartcols 2.39, por isso o `-n` não foi comparado com o 2.41.

## Pastas

- `nula-utillinux/src/`: main.rs (escolhe a ferramenta), comum.rs (stdout como o da glibc,
  close_stdout, repasse pro C), gnu_getopt.rs (getopt_long da glibc), wide.rs e largura.rs
  (UTF-8 e wcwidth como a glibc), libmount.rs e scols.rs (pedaços da libmount e da libsmartcols),
  e um arquivo por ferramenta.
- `testes/`: `python3 testes/FERRAMENTA_casos.py` compara com o C (precisa do util-linux em
  /usr/bin e do binário em /tmp/ul-target). `testes/medir.py` mede tempo e RAM.
- `pacote/`: template do void-packages, `FERRAMENTAS` e `fazer_xbps.sh`.
- `pacotes/`: o .xbps (x86_64) e o SHA256SUMS.
- `PROGRESSO.md`: anotações de cada etapa.

Compilar: `bash build.sh` (perfil Nula de `../perfil/nula-env.sh`, perfil enxuto com opt 3 e
`+crt-static`; precisa do rust-src; o binário sai em /tmp/ul-target/x86_64-unknown-linux-gnu/release/).
Montar o pacote: `bash pacote/fazer_xbps.sh CAMINHO_DO_XBPS_CREATE`.

## Licenças

Cada parte segue a licença do original (conferida no cabeçalho de cada .c):
- GPL-2.0-or-later: getopt, namei, findmnt, uuidgen, lsmem.
- GPL-2.0-only: taskset, ionice, chrt.
- BSD-4-Clause-UC: rev, whereis, column, look, renice, cal, kill, hexdump, logger.
- BSD-3-Clause: uuidparse (e o pedaço da libuuid).
- LGPL-2.1-or-later: os pedaços da libmount e da libsmartcols, e a leitura de números (strutils).
- MIT: flock.
- Domínio público: setsid, mcookie, rename, os nomes de sinais (signames) e o MD5.
O pacote declara todas.

## O que testar no Void (util-linux 2.41.4)

Rodar os testes de cada ferramenta contra o C do Void **sem** `NULA_UL_COMPAT` (os scripts põem
`NULA_UL_COMPAT=2.39`; tire essa linha). Pontos que aqui só foram conferidos lendo o fonte do 2.41:
textos do `-h`, largura sem cabeçalho com `-n`/`-d`, lista de pseudo-sistemas de arquivos do
findmnt, opções com "=", árvore do findmnt com montagens repetidas, `findmnt --kernel`, o rev com
multibyte inválido, as pastas multiarch do whereis, e no column: ESC de cor/link no modo colunas,
`-S/--use-spaces`, nomes "shellvar" em `-O/-R/-H`, e o encolher do `-t` (o 2.41 mudou o último
passo). Também: setsid (mensagem de erro do exec), flock (`--fcntl`, novo no 2.41, vai pro C),
chrt (linha "runtime parameter" e `-T` em SCHED_OTHER), uuidparse com a libsmartcols 2.41
(principalmente `-n` e a saída no terminal), e o `-h` de todas (deve ir pro C).

E o cal contra o cal do Void (aqui as duas referências foram compiladas à mão).

Perfil enxuto (0.1.0_2): conferir que o xbps-src compila com o `do_build` do template (precisa do
pacote rust-src e de RUSTC_BOOTSTRAP=1), que o binário sai estático (static-pie) e medir de novo a
RAM com o menor de muitas rodadas (com poucas o ruído passa de 100 KB). E os códigos de saída com
`>/dev/full`, `2>/dev/full`, `>&-` e `2>&-` contra o util-linux 2.41 do Void.

Leva 11 (0.2.0_1), contra o C do Void:
- kill: só dentro de `unshare -p -f --mount-proc` (testes/kill_casos.py já faz isso). No Void, com
  `NULA_UTILLINUX=1`, o `kill` do PATH passa a ser este (util-linux) e não o do procps.
- hexdump/hd: o C do Void é dinâmico; conferir `hd` (o Void instala?), `-X`, e a saída com
  `LC_ALL` de verdade (pt_BR.UTF-8 vai pro C).
- rename: nomes com barra no fim (ul_basename), `-i` num terminal.
- uuidgen: `-C`, `-7` (hora certa), `-6`/`-t` (vão pro C; precisam do uuidd ou do clock.txt).
- logger: SÓ com `-u` num socket de teste. Conferir no Void: as tabelas de nomes do `-p` (musl x
  glibc), `--rfc5424` (timeQuality depende do adjtimex: aqui o relógio não está sincronizado, então
  só `isSynced="0"` foi visto), e que o logger do Void vem sem `--journald`.
- lsmem: a tabela com a libsmartcols 2.41 de verdade (aqui o 2.41 foi comparado com a
  libsmartcols 2.39, NULA_UL_SCOLS=2.39), principalmente `-n` (largura sem cabeçalho) e `-J`.
- Tirar `NULA_UL_COMPAT`/`NULA_UL_SCOLS` dos testes e apontar as referências pro /usr/bin do Void.

Não feitos: lscpu (leva 11: 5.500 linhas de C, depende do processador e do hipervisor), wall, more,
blkid. lsblk, lsns e lslocks (mudaram muito do 2.39 pro 2.41 e dependem de libblkid e
libsmartcols 2.41, que não dá pra montar aqui; ficam pra uma sessão no Void de verdade).
