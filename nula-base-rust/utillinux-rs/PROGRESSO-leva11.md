# PROGRESSO da leva 11 (kill, hexdump, rename, uuidgen, logger, lscpu, lsmem...)

Referências em C (o Ubuntu não traz todas, e o Void usa o 2.41.4):
- /tmp/ul2-ref/src239: cópia da árvore 2.39.3 já configurada (/tmp/ul-ref/src), `make kill hexdump
  rename uuidgen logger lscpu lsmem` -> binários 2.39.3 (estáticos nas libs do util-linux).
- /tmp/ul2-ref/src241: a mesma árvore com os arquivos da ferramenta trocados pelos do v2.41.4
  (baixados um a um de raw.githubusercontent.com pra /tmp/ul2-241; kernel.org e github.com/archive
  estão bloqueados aqui). Só vale quando a mudança do 2.41 fica no arquivo da própria ferramenta.
- Medição: `taskset -c 1 hyperfine -N -w 20 -r 300`; RAM = menor ru_maxrss de 40 rodadas
  (testes/medir.py agora usa núcleo 1 e 40 rodadas por padrão).

## 1. kill — PRONTO, ligado

| | |
|---|---|
| iguais/total | 6262/6262 (2.41.4 e 2.39.3 com NULA_UL_COMPAT=2.39; C e C.UTF-8; normal, >/dev/full, 2>/dev/full, >&-, 2>&-) |
| tempo C → Rust | -l 0,95 → 0,74 ms; -L 0,95 → 0,76; -s 0 PID 0,93 → 0,75; -s 0 NOME 1,19 → 0,84; -l 0xfffff 1,05 → 0,80; -p NOME 1,12 → 0,83 |
| RAM C → Rust | 1916–2044 → 1068–1184 KB |

- src/kill.rs (BSD-4-Clause-UC; signames domínio público; pedaço do procfs LGPL-2.1-or-later).
- Segue o 2.41: `-l 0xMÁSCARA`, `--list=0x...`, `-d/--show-process-state PID` (e `-d=PID`).
  NULA_UL_COMPAT=2.39 tira essas opções e usa a ajuda/versão do 2.39.
- Não repassa nada pro C: o Void não tem o kill do util-linux (o /usr/bin/kill de lá é do procps).
  -h e -V são do Rust; num locale traduzido as mensagens ficam em inglês.
- `kill --timeout N` sem o sinal: o C lê argv[argc] (NULL) e cai com SIGSEGV; o Rust se mata com
  SIGSEGV igual.
- Teste: testes/kill_casos.py + testes/kill_ninho.c (PID 1 de um `unshare -p -f --mount-proc`,
  cria vítimas próprias, PIDs 2-6, e confere o que cada uma recebeu: sinal, si_code, valor do
  sigqueue, quem mandou). Nenhum sinal sai do namespace (o ninho faz setsid).
- Os C de referência aqui são estáticos (começam mais rápido que o C dinâmico do Void): a
  comparação de tempo é a favor do C.
- Cuidado no Void: com NULA_UTILLINUX=1 o `kill` do PATH passa a ser o do util-linux (Rust), não o
  do procps (o `kill` embutido do shell continua na frente dos dois).

## 2. hexdump e hd — PRONTO, ligados

| | |
|---|---|
| iguais/total | 7286/7286 (semente 2222, 400 formatos sorteados) + 11685/11685 (semente 99, 1500) + 11684/11684 (semente 5, 1500). 2.41.4 e 2.39.3 (/usr/bin/hexdump do Ubuntu, com NULA_UL_COMPAT=2.39); C e C.UTF-8; normal, >/dev/full, 2>/dev/full, >&-, 2>&-, <&- |
| tempo C 2.41 → Rust | -C 100 B 1,02 → 0,87 ms; 4 KB 1,30 → 0,97; -C 300 KB 30,4 → 20,4; -x 300 KB 13,9 → 9,8; -e '16/1 "%02x"' 12,5 → 11,1; -c 29,1 → 16,0; -C repetido 25,8 → 17,7; hd 1,14 → 0,87 e 30,4 → 20,6 |
| RAM C → Rust | ~2260 → 1332–1396 KB |

- src/hexdump.rs (BSD-4-Clause-UC, como o hexdump.c). Uma ferramenta só pros dois nomes: `hd` usa
  o formato canônico quando não há formato; o repasse vai sempre pro "hexdump" do C com argv[0] "hd".
- Segue o 2.41: -X/--one-byte-hex e o laço de exibição com `rem`. NULA_UL_COMPAT=2.39 tira o -X.
- printf próprio (d i o u x X com ll, e f g E G, s, c; flags "-+ #0", largura, precisão) igual ao da
  glibc, inclusive nan/inf, %#o, %.0d de zero, expoente com 2 dígitos.
- Copia o defeito do escape() do C: só a letra de cada "\x" é escrita no lugar; o resto não anda,
  então "\n" no meio deixa a letra repetida e o último caractere some ("bad format" mostra a string
  já estragada). Copia também `_argv[-1]` no aviso de erro de leitura.
- Vai pro C (mesmos argumentos): -h, -V, -L/--color, "_L" nos formatos, TERMINAL_COLORS_DEBUG,
  locale de mensagens traduzido ou LC_CTYPE/LC_NUMERIC que não seja C/POSIX/C.*, e os formatos em
  que o C lê fora da string (barra no fim, "%" ou "%_" no fim, número enorme em .precisão, "1.0"
  em -n/-s que faz o ul_parse_size ler depois do fim), %s sem precisão segura, especificação que
  não seja flags+largura+.precisão, largura/precisão > 65536, contagens negativas, bloco > 16 MiB,
  -n que vira negativo.
- Alguns formatos ruins fazem o próprio C ler memória fora da string e dar saída diferente a cada
  execução: o teste roda o C mais 3 vezes quando há diferença e tira da conta os casos instáveis
  (1 e 2 nas rodadas de 1500).
- Teste: testes/hexdump_casos.py (cria /tmp/ul2-hd com arquivos aleatórios, repetidos, de 300 KB,
  de double/float, -f com comentários).

## 3. rename — PRONTO, ligado

| | |
|---|---|
| iguais/total | 3484/3484 (semente 3333, 600 sorteados) + 7084/7084 (semente 8, 1500). 2.41.4 e 2.39.3 (/usr/bin/rename.ul, com NULA_UL_COMPAT=2.39); C e C.UTF-8; normal, >/dev/full, 2>/dev/full, >&-, 2>&-, <&- (com -i). Compara também a pasta depois (nomes, tipos, alvos dos links) |
| tempo C 2.41 → Rust | -n -v 2 arquivos 0,92 → 0,74 ms; -n -v 200 arquivos 1,04 → 0,89; -n -v -a 50 arquivos 0,92 → 0,76; -s -n -v 0,89 → 0,74; "x x a" 0,88 → 0,72 |
| RAM C → Rust | ~2050 → 1148–1256 KB |

- src/rename.rs (domínio público, como o rename.c). Aceita os nomes `rename` e `rename.ul`; o
  repasse vai pro "rename" do C (no Void é /usr/bin/rename).
- 2.41: o nome é achado com ul_basename(), que corta as barras do fim do próprio argumento
  ("dir//" vira "dir": é ele que é renomeado e que aparece no -v). Com NULA_UL_COMPAT=2.39, o
  strrchr do 2.39 (depois de "dir/" não sobra nome).
- `-s -n -v` sem troca imprime "(null)" como o printf da glibc faz com ponteiro nulo.
- -i: lê o stdin com buffer como o fgetc; "sim" só com y/Y (rpmatch no locale C).
- Vai pro C: -h, -V, -i com stdin num terminal (o C olha o modo do terminal e usa __fpurge) ou
  com locale de mensagens que não seja C/POSIX/C.* (rpmatch depende do locale); locale traduzido.
- Teste: testes/rename_casos.py (pasta nova em /tmp/ul2-ren para cada execução).

## 4. uuidgen — PRONTO, ligado

| | |
|---|---|
| iguais/total | 8530/8530 (semente 4444, 500 sorteados) + 12530/12530 (semente 77, 1500). 2.41.4 e 2.39.3 (/usr/bin/uuidgen, com NULA_UL_COMPAT=2.39); C e C.UTF-8; normal, >/dev/full, 2>/dev/full, >&-, 2>&-. -m/-s byte a byte; aleatórios e de tempo comparados com cada UUID trocado por "versão+variante" (e, à parte, os do Rust conferidos: todos diferentes, -7 com a hora certa) |
| tempo C 2.41 → Rust | padrão 0,90 → 0,76 ms; -r 0,90 → 0,74; -C 1000 2,61 → 0,95; -m 0,89 → 0,74; -s 0,91 → 0,72; -7 -C 10 0,91 → 0,72 |
| RAM C → Rust | 1940–2072 → 1264–1324 KB |

- src/uuidgen.rs (GPL como o uuidgen.c; libuuid BSD-3-Clause; SHA-1 próprio, MD5 do md5.rs).
- 2.41: -C/--count, -6, -7 e err_exclusive_options; NULA_UL_COMPAT=2.39 tira tudo isso.
- Feito em Rust: padrão e -r (v4, getrandom), -m/-s com -n/-N/-x (v3/v5), -7 (v7).
- Vai pro C: -t e -6 (usam o uuidd ou o arquivo /var/lib/libuuid/clock.txt e o MAC), -h, -V,
  locale traduzido, e o getrandom falhar antes da 1ª linha (o C cairia no -t).
- Referência 2.41: a libuuid 2.39 da árvore declara mas não tem uuid_generate_time_v6/v7, e a
  libcommon não tem str2unum_or_err: colei o v7 e o str2unum_or_err do 2.41 no uuidgen.c; o v6
  da referência é um substituto (só pra ligar), já que o Rust manda -6 pro C.
- CUIDADO (anotado): as primeiras rodadas do teste rodaram `uuidgen -t` do C fora de namespace e
  atualizaram o conteúdo do /var/lib/libuuid/clock.txt que já existia (estado do relógio da
  libuuid; inofensivo). Corrigido: o teste agora roda num `unshare -m` com tmpfs em
  /var/lib/libuuid.
- Teste: testes/uuidgen_casos.py.

## 5. logger — PRONTO, ligado

| | |
|---|---|
| iguais/total | 5881/5881 (semente 4444, 800 sorteados) + 8681/8681 (semente 7, 1500); 2.41.4 (logger.c do v2.41.4 compilado, sem systemd) e 2.39.3 (/usr/bin/logger, com NULA_UL_COMPAT=2.39); C e C.UTF-8; normal, >/dev/full, 2>/dev/full, >&-, 2>&-, <&-. Compara stdout, stderr, código de saída e tudo o que chegou nos sockets de teste (datagramas com o pid das credenciais SCM_CREDENTIALS, e o fluxo inteiro de cada conexão STREAM). Horas normalizadas; a hora do Rust conferida com o relógio (20/20) |
| tempo C 2.41 → Rust | mensagem curta 1,08 → 0,86 ms; --rfc5424 -i --sd-id 0,96 → 0,78; socket inexistente 1,04 → 0,81; 2000 linhas pelo stdin 39,8 → 38,7 ms (o tempo é quase todo do envio pelo socket) |
| RAM C → Rust | 2080–2396 → 1276–1596 KB |

- src/logger.rs (BSD-4-Clause-UC, como o logger.c).
- Só sockets Unix de teste (-u /tmp/ul2-log/...). Nada foi escrito no syslog da máquina (aqui nem
  existe /dev/log). O teste roda dentro de `unshare -p -f --mount-proc`, então o --id=1 (que faz o
  logger mandar SCM_CREDENTIALS e chamar kill(pid, 0), sem sinal) só vê o próprio teste.
- Feito em Rust: -u/--socket (DGRAM e depois STREAM, como o C), -d, -T, -i, --id, -t, -p (tabelas
  de nomes da glibc, kern vira user), -s, -f, -e, -S, --no-act, --octet-count, --prio-prefix,
  --rfc3164, --rfc5424[=notime,notq,nohost] (timeQuality com adjtimex), --msgid, --sd-id,
  --sd-param, --socket-errors. Tag padrão: nome do usuário pelo /etc/passwd.
- Vai pro C: -n/--server e -P com servidor (rede), -h, -V, locale traduzido, -S 0 (o C entra em
  laço sem fim) ou maior que 256 MiB, tamanho com fração que o C lê depois do fim, e usuário que
  não está no /etc/passwd sem -t (o C perguntaria ao NSS).
- 2.41 x 2.39: aviso do -f com mensagem ("; file is ignored" x ", message is ignored") e o limite
  -S também no prefixo <PRI> do --prio-prefix (2.41).
- Referência 2.41: logger.c do v2.41.4 na árvore 2.39, com #define dos ul_strv_*/ul_strconcat
  para os nomes antigos (strv_*/strconcat) -> /tmp/ul2-log/logger241. Sem libsystemd: não há
  --journald, como no Void.
- O Void usa glibc ou musl: as tabelas de nomes de prioridade/facilidade (SYSLOG_NAMES) são as da
  glibc; no musl os nomes são os mesmos.
- Teste: testes/logger_casos.py.

## 6. lsmem — PRONTO, ligado

| | |
|---|---|
| iguais/total | 3996/3996 (semente 5555, 500 árvores) + 8796/8796 (semente 9, 1500). 2.39.3 (/usr/bin/lsmem, com NULA_UL_COMPAT=2.39) e 2.41.4 (lsmem.c do v2.41.4 compilado, ver abaixo); C e C.UTF-8; normal, >/dev/full, 2>/dev/full, >&-, 2>&-. /sys de verdade, árvores falsas com --sysroot e árvores falsas montadas por cima de /sys/devices/system/memory dentro de `unshare -m` |
| tempo C 2.41 → Rust | /sys daqui (132 blocos) 2,46 → 2,32 ms; -a -J 2,63 → 2,30; -o +NODE,ZONES 2,21 → 1,86; árvore falsa de 2000 blocos 23,0 → 22,6 ms; 2000 blocos -a 29,4 → 25,9 ms |
| RAM C → Rust | 2244 → 1436 KB; 2000 blocos -a: 3780 → 3012 KB |

- src/lsmem.rs (GPL-2.0-or-later, como o lsmem.c). Tabela pelo scols.rs; strverscmp da glibc
  (o scandir usa versionsort); size_to_human_string; ul_path (pasta aberta uma vez, openat).
- 2.41 x 2.39: resumo com %-32s (2.39: %-23s); o 2.41 procura um nodeN em todos os blocos (o
  2.39 só no primeiro); e no 2.39 o ul_path_read_buffer apagava o último caractere de um
  block_size_bytes sem '\n' (seguido com NULA_UL_COMPAT=2.39).
- Referência 2.41: lsmem.c do v2.41.4 na árvore 2.39 (xreallocarray trocado por xrealloc), com o
  ul_path_read_buffer corrigido como no 2.41 -> /tmp/ul2-mem/lsmem241. A libsmartcols dessa
  árvore é a 2.39, então o Rust roda com NULA_UL_SCOLS=2.39 (variável nova do scols.rs só para
  teste: tabela como a 2.39, o resto como a 2.41). A tabela 2.41 (ex.: -n não conta o cabeçalho na
  largura) vem do scols.rs, como no findmnt/column.
- Vai pro C: -h, -V, locale traduzido, stdout num terminal (largura da tela), LIBSMARTCOLS_* e
  ULPATH_DEBUG, --sysroot com mais de 3000 bytes, nenhum bloco memoryN, block_size_bytes vazio ou
  ilegível (mensagens com errno que sobrou). Nada é impresso antes de ler tudo, então o repasse
  é limpo.
- Cuidado achado: com >&- a pasta aberta vira o fd 1; o tamanho do buffer do stdout tem de ser
  escolhido depois de abrir a pasta (como a glibc faz no 1º printf), senão o "write error" some.
- Teste: testes/lsmem_casos.py.

## 7. lscpu — NÃO FEITO

O lscpu 2.41 tem 5.500 linhas de C (lscpu.c, -cputype, -topology, -virt com cpuid e DMI, -arm,
-dmi), muda bastante entre 2.39 e 2.41 e a saída depende do processador e do hipervisor. Não deu
pra fazer igual byte a byte nesta leva. Fica no C (não entra no pacote).

## 8. wall, more, blkid — NÃO FEITOS (opcionais, faltou tempo)

## Fim da leva 11 — pacote 0.2.0_1

- Ligadas (pacote/FERRAMENTAS): kill, hexdump, hd, rename, uuidgen, logger, lsmem (todas iguais ao
  C, mais rápidas e com menos RAM).
- Binário: 1.770.856 bytes (era 1.571.208).
- template: version=0.2.0, revision=1; pacote/fazer_xbps.sh com V=0.2.0_1.
- pacotes/nula-utillinux-0.2.0_1.x86_64.xbps (802.049 bytes), sha256
  2f4f52c8d487161cdfe258798fde3eeefd794a3189363d01af06263432daca7d (o .xbps 0.1.0_2 foi tirado).
- Regressão depois de tudo: rename 1404, uuidgen 6770, hexdump 6006, kill 6262, column 1188,
  findmnt 2902, todos iguais.
- scols.rs ganhou NULA_UL_SCOLS=2.39 (só pra teste; sem a variável nada muda).
- README, medicoes/medicoes.txt (seção Leva 11) e testes/{kill,hexdump,rename,uuidgen,logger,lsmem}_casos.py.
