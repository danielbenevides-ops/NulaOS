# PROGRESSO do utillinux-rs (atualizado a cada ferramenta)

Referência: util-linux 2.39.3 do Ubuntu (o Void usa 2.41.4; fontes do 2.41.4 baixados um a um
de raw.githubusercontent.com em /tmp/ul-241). Compilar: `bash build.sh` (a pasta é noexec, então
`bash build.sh`, não `./build.sh`). Binário em /tmp/ul-target/release/nula-utillinux.

## Etapa 1 — PRONTA (getopt, rev, namei, whereis)

| ferramenta | iguais/total | tempo C → Rust | RAM C → Rust | ativada? |
|---|---|---|---|---|
| getopt | 3322/3326 (só -V/--version diferem) | 0,85–1,01 → 0,70–0,80 ms (1,2–1,45x) | 2060 → 664–736 KB | sim |
| rev | 480/480 (203 onde o 2.39 trava: referência = laço do 2.41) | 117 → 79 ms em 9,5 MB UTF-8; 89 → 46 ms em ASCII/LC_ALL=C; 0,98 → 0,78 ms arquivo pequeno | 2024 → 892–980 KB | sim |
| namei | 2494/2494 | 1,12–1,31 → 0,81–0,89 ms | 2284–2516 → 764–1076 KB | sim |
| whereis | 1800/1812 (só -V) | 1,74 → 1,71 ms (ls); 1,28 → 1,05 (-l) | ~2040 → ~960 KB | sim |

Notas:
- rev: -h/-V passam pro C (o texto da ajuda muda do 2.39 pro 2.41). Multibyte inválido segue o
  2.41 ("rev: fgetwc() failed: ..."), porque o 2.39 trava ou dá mensagem diferente.
- rev no 2.39 com LC_ALL=C e bytes não-ASCII TRAVA (laço infinito): medido só com ASCII.
- whereis: nome vazio ("") no 2.39 imprime lixo da pilha (defeito); Rust segue o 2.41.
- getopt/namei/whereis: entre 2.39 e 2.41 só mudou o código, não a saída (conferido no diff).

Pacote: pacotes/nula-utillinux-0.1.0_1.x86_64.xbps (lista de ferramentas ativadas em
pacote/FERRAMENTAS). Testes: `python3 testes/X_casos.py`, medições: `python3 testes/medir.py`.

## Etapa 2 — PRONTA (findmnt, column)

| ferramenta | iguais/total | tempo C → Rust | RAM C → Rust | ativada? |
|---|---|---|---|---|
| findmnt | 3100 + 5456 + 6444 + 6434 + 6452 (5 rodadas, sementes 777/1/2/3), todos iguais | 1,31–1,49 → 0,89–0,96 ms (sistema); 62,8 → 12,7 ms (mountinfo falso de 3000 linhas, árvore); 6,8 → 3,2 ms (fstab 2000 linhas) | 3200 → 1100 KB; 6040 → 4236 KB (3000 linhas) | sim |

findmnt: novos arquivos src/libmount.rs (pedaço da libmount, LGPL-2.1-or-later), src/scols.rs
(pedaço da libsmartcols, LGPL-2.1-or-later), src/findmnt.rs (GPL-2.0-or-later). Teste:
testes/findmnt_casos.py (NULA_SEMENTE muda a semente; NULA_CONTA_C=1 conta repasses: 68 de 1550).
Passa pro C: terminal, -h/-V, -m -N -p -x -D -I -e -R -U -Q -H -w, --verbose --vfs-all --shadowed
--hyperlink --id --uniq-id --output-all --kernel=listmount, colunas LABEL/UUID/SIZE/etc, etiquetas,
/dev/root, formato swaps, -f no modo "mount", ids repetidos na árvore, erros de opção.


| column | 3588 + 4588 + 4588 (sementes 777/5/9), todos iguais | 2,3 → 1,0 ms (2000 palavras); 1,9 → 1,2 ms (-t 500 linhas); 2,2 → 1,3 ms (-t que precisa encolher); 69,9 → 23,9 ms (-t, 20000 linhas) | 2370 → 1320 KB; 12180 → 11156 KB (20000 linhas) | sim |

column: src/column.rs (BSD-4-Clause-UC, como o text-utils/column.c). Usa scols.rs, que ganhou o
"encolher" da libsmartcols (reduce_column, os 2 jeitos: 2.39 e 2.41), cortar (-T, com U+FFFD) e a
quebra de linha quando o texto não cabe. Teste: testes/column_casos.py (NULA_CONTA_C=1: 54 de
1794 passaram pro C, quase todos casos de erro de propósito).
Passa pro C: -h -V -C -W -e, erros de opção, LIBSMARTCOLS_*, árvore que precisa encolher, árvore
com ciclo, -O repetido, -S 0 com entrada sem largura (o C divide por zero). Depois de ler o stdin,
o C recebe a mesma entrada por um cano (comum::repassa_c_entrada).
2.41 x 2.39 no column: largura no modo colunas ignora ESC de cor/link (2.41), -S/--use-spaces só no
2.41, nome de coluna também na forma "shellvar" (2.41), o 2.39 trava quando nem o mínimo cabe
(cabeçalhos largos) e o 2.41 não; o 2.41 não conta o cabeçalho na largura com -d.
Binário: 1.600.992 bytes (com getopt rev namei whereis findmnt column).

## Etapa 3 — ADIADA (lsblk, lsns, lslocks)
Mudaram muito do 2.39 pro 2.41 (diff do lsblk.c: 696 linhas; lsns: 781; lslocks reescrito com
fdinfo/OFD/holders). Uma versão em Rust que siga o 2.41 não dá pra conferir aqui (só tem o 2.39
rodando). Fica pra quando houver o Void de verdade. Fontes 2.41 em /tmp/ul-241.

## Etapa 4 — em andamento

| ferramenta | iguais/total | tempo C → Rust | RAM C → Rust | ativada? |
|---|---|---|---|---|
| setsid | 172/172 | 1,79 → 1,61 ms (true); 1,97 → 1,74 (-f -w) | 1992 → 1352 KB | sim |
| flock | 520/520 | 1,80 → 1,68 ms; 1,92 → 1,78 (-n) | 2060 → 1324 KB (com -c o pico é do sh filho: igual) | sim |

setsid: src/setsid.rs (domínio público, como o original). flock: src/flock.rs (MIT, como o
original). flock --fcntl só fora do modo 2.39 (é novo no 2.41). Teste do flock segura travas com
o /usr/bin/flock em segundo plano e só usa casos que não esperam pra sempre (~10 min).
| look | 1676 + 3218 (sementes 777/3) | 0,93 → 0,74 ms (lista de 100 mil palavras) | 2460 → 1484 KB | sim |

look: src/look.rs (BSD-4-Clause-UC). Entre 2.39 e 2.41 só mudou a ajuda (que passa pro C).
| taskset | 364/364 | 1,69 → 1,55 ms (4 true); 0,93 → 0,79 (-p 1) | 1876 → 1184 KB; 2032 → 896 (-p) | sim |

taskset: src/taskset.rs (GPL-2.0-only, como o taskset.c; o lib/cpuset.c é domínio público) e
src/numeros.rs (strtos32_or_err e cia., LGPL-2.1-or-later como lib/strutils.c). Lista que faz o C
rodar pra sempre (o número dá a volta, ex. 0-4294967295) passa pro C. Teste só mexe em processos
criados pelo próprio teste.
| ionice | 550/550 | 1,05 → 0,77 ms (sem args); 1,71 → 1,61 (-c 2 -n 3 true) | 2004 → 900 KB | sim |

ionice: src/ionice.rs (GPL-2.0-only). Teste só muda processos criados por ele (inclusive via -u,
com um sleep rodando como uid 54321).
| renice | 298/298 | 0,93 → 0,73 ms | 2000 → 1096 KB | sim |

renice: src/renice.rs (BSD-4-Clause-UC). Teste e medição só em processos criados por eles
(sleep próprio, grupo próprio, uid 54321); nomes de usuário sem processos só dão ESRCH.
| chrt | 784/784 contra o 2.39 + 784/784 contra um chrt 2.41.4 | 1,02 → 0,83 ms (-p 1); 1,67 → 1,59 (-o 0 true) | 2052 → 920 KB | sim |

chrt: src/chrt.rs (GPL-2.0-only). Segue o 2.41 (mostra "runtime parameter" do SCHED_OTHER/BATCH,
-T em OTHER/BATCH, pula "--" antes do comando); NULA_UL_COMPAT=2.39 faz como o 2.39.
Referência 2.41 de verdade pro chrt: /tmp/ul-ref/src é a árvore 2.39.3 configurada
(./configure --disable-all-programs --enable-schedutils ...) com schedutils/chrt.c e
sched_attr.h trocados pelos do v2.41.4 (raw.githubusercontent.com) -> /tmp/ul-ref/chrt241.
Esse jeito (árvore 2.39 + arquivo do 2.41) só serve quando a mudança do 2.41 fica no próprio
arquivo da ferramenta.
| uuidparse | 990/990 contra o 2.39 + 844/844 contra um uuidparse 2.41.4 montado | 1,08 → 0,91 ms (4 UUIDs); 21,9 → 12,5 ms (6000 do stdin) | 2284 → 1572 KB; 5032 → 4492 KB | sim |

uuidparse: src/uuidparse.rs (BSD-3-Clause, como o uuidparse.c e a libuuid). Segue o 2.41 (v6, v7,
vendor; TYPE/TIME vazios fora da variante DCE); NULA_UL_COMPAT=2.39 faz como o 2.39. Pacote
uuid-runtime instalado via apt pra ter o uuidparse 2.39. Referência 2.41: árvore 2.39.3
reconfigurada (--disable-shared) com misc-utils/uuidparse.c, libuuid/src/uuid_time.c e uuid.h do
2.41.4 e um shim (stdbool + fputsln) -> /tmp/ul-ref/uuidparse241 (usa libsmartcols 2.39, então sem
-n nessa comparação). Testa também num terminal de verdade (pty).
| mcookie | 834/834 (stderr e código iguais; o cookie é aleatório, só o formato é comparado) + MD5 20/20 contra o md5sum | 0,99 → 0,80 ms; 31,1 → 30,3 ms (-f de 20 MB) | 2112 → 1236 KB | sim |

mcookie: src/mcookie.rs e src/md5.rs (domínio público, como o mcookie.c e o lib/md5.c). -m com
sufixo (K, MiB...) ou começando com 0 passa pro C. O MD5 teve que ser desenrolado (64 passos) e
com um std::hint::black_box pra empatar com o do C.

## Estado no fim da 2ª sessão

- Ferramentas ativadas: getopt rev namei whereis findmnt column setsid flock look taskset
  ionice renice chrt uuidparse mcookie cal (pacote/FERRAMENTAS).
- Binário: 1.872.520 bytes com o cal (1.829.992 sem; antes, com 6 ferramentas: 1.600.992).
- Licenças corrigidas no pacote e no Cargo.toml (flock é MIT; setsid, mcookie e MD5 domínio público).
- medicoes/medicoes.txt e README.md atualizados com a etapa 4.
- cal feito no fim: 2954/2954 (semente 4242, N=600) e 6554/6554 (semente 77, N=1500), cada caso
  contra um cal 2.39.3 e um cal 2.41.4 compilados aqui (/tmp/ul-ref/bin239/cal e bin241/cal; o
  Ubuntu não traz o cal do util-linux). 1,02 → 0,95 ms; -y 1,06 → 0,87; RAM 2320 → 1468 KB.
  Ativado. Só o modo sem cores (stdout que não é terminal); terminal vai pro C.
- 16 ferramentas ativadas; binário 1.872.520 bytes.
- Falta: lsblk, lsns, lslocks (adiados, ver acima).

## 13/12: perfil enxuto, revisão 0.1.0_2

- Testado o perfil enxuto (std recompilada, panic=immediate-abort): opt "s" fica mais lento nos casos
  pesados; opt 3 tem RAM <= atual em todos os casos e o mesmo tempo. Adotado enx 3.
- Conserto: erro de escrita no stderr agora faz sair com CLOSE_EXIT_CODE como o close_stdout do C
  (comum.rs: STDERR_FALHOU). Antes: getopt 1 (C 3), mcookie 0 (C 1), setsid 127 (C 1).
- build.sh, template (do_build enxuto, revision=2, hostmakedepends rust-src) e fazer_xbps.sh (0.1.0_2)
  atualizados; testes/comum.py aponta pro binário novo em /tmp/ul-target/x86_64-unknown-linux-gnu/.
- Testes: 29210/29226 (só -V). Medições em medicoes/medicoes.txt (13/12).
