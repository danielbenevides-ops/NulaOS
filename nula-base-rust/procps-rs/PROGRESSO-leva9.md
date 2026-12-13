# Leva 9 — progresso (salvo a cada ferramenta pronta)

Referência C: procps-ng **4.0.6** compilado aqui em /tmp/procps-c406 (a versão do Void). O 4.0.4 do
Ubuntu serve só de comparação extra.

Achado: o template do Void compila o procps-ng com `--disable-kill` e sem `--enable-skill`, então
no Void **não existem** `kill`, `skill` e `snice` do procps (o `kill` vem do util-linux). Não vale
reescrever esses três aqui. `pkill` e `pidwait` existem.

## Mudanças que valem pro binário todo
- libgcc_s saiu: o desenrolador entra estático (libgcc_eh.a). Carregar a libgcc_s custava ~0,1 ms
  por execução (um programa Rust vazio ia de 0,95 ms pra 0,82 ms, igual a um C vazio).
- opt-level "s" só no nula-procps (Cargo.toml): mesmo tempo, binário 663 → 581 KB, 0,1–0,2 MB a
  menos de pico. Precisa repetir `strip = true` no override, senão o cargo só tira o debuginfo.
- cio::cstr usa memchr da libc e não varre duas vezes.

## sysctl — PRONTO (sem link no pacote)
- Iguais ao C 4.0.6: 4830/4830 (semente 3) + 7530/7530 (semente 11). Árvore falsa em `unshare -m`
  e escrita de verdade só em `unshare -n -u -i`.
- Contra o 4.0.4 do Ubuntu: 3699/4830 (o 4.0.6 mudou mensagens e regras; seguimos o 4.0.6).
- Correção nesta leva: o gcc troca `fprintf(stdout, "%s", x)` por `fputs` e `printf("%s\n", x)` por
  `puts`, que dividem o buffer do stdout de outro jeito com valores maiores que 4 KiB.
- Tempo (hyperfine, núcleo 1): kernel.hostname C 0,95 / Rust 0,91 ms; -a 5,67 / 5,66 ms;
  -n duas chaves 0,88 / 0,89; --dry-run -p 0,89 / 0,90; -ar forward 5,20 / 5,48 ms.
  (Antes das otimizações o -a era 6,5 ms: zerava 8 KiB por chave.)
- Pico de RAM: C 1820 KB; Rust 1920–2120 KB. O sysctl do C só usa a libc, não tem libproc2 pra
  economizar; o Rust paga a biblioteca padrão. **Pior em RAM → sem link** (igual ao pwdx).

## pidof — PRONTO (ativado)
- Iguais ao C 4.0.6: 7532/7532 (semente 7) e 8603/8603 antes; pid namespace próprio.
- Tempo: pidof sleep C 2,2 / Rust 1,5 ms; -x bash 2,2 / 1,5; nome inexistente 2,2 / 1,5;
  -s -c bash 2,3 / 1,4 ms.
- RAM: sleep C 2268 / Rust 2200 KB; -x bash 2264 / 2264; inexistente 2268 / 2092; -s -c 2256 / 2240.
- Ativado (link `pidof` no pacote).

## pmap — PRONTO (ativado)
- Tradução quase linha a linha do pmap.c, usando fgets/sscanf/printf da própria libc (mesmo
  buffer de 1024 bytes, mesmas conversões). Sem libproc2: pid/tgid/cmdline/início da pilha lidos
  como o readproc faz. Escape de nomes do 4.0.6 (proc::escape_str6; o 4.0.4 era diferente).
- Comportamentos do C copiados: linha do maps com mais de 1023 bytes vira duas "linhas" (a
  segunda reaproveita endereço/dispositivo da anterior); no -x o nome é um ponteiro pra dentro do
  buffer e sai o que estiver lá na hora da linha "Swap:"; -c/-C/-n/-N com os mesmos avisos.
- Iguais ao C 4.0.6: 1985/1985 (testes/pmap/compara-pmap.py, semente 2, 1500 aleatórios; alvos
  estáticos com shm SysV, arquivo apagado, nomes com espaço/acento/bytes inválidos/tab/\n,
  caminho > 1024, thread, tid, zumbi, kthread, cmdline vazia, pid inexistente, -A, rc files,
  HOME ausente, stdout fechado e /dev/full, como nobody) + 1504/1504 em todos os processos da
  máquina (testes/pmap/compara-reais.py).
- Tempo: pmap PID C 1,3 / Rust 1,1 ms; -x 1,4 / 1,2; -X 1,6 / 1,3; -XX 1,6 / 1,4; -d 1,3 / 1,1.
- RAM: C 2392–2408 KB / Rust 2176 KB (o 4.0.4 do Ubuntu, com libsystemd: 3230 KB).
- Ativado (link `pmap`).

## pgrep, pkill e pidwait — PRONTO (4.0.6; pkill e pidwait ativados)
- O pgrep da 0.3.0 seguia o 4.0.4: contra o 4.0.6 dava 1631 iguais e 321 diferentes (escape novo
  dos nomes, ajuda, -F reescrito, opções novas). pgrep.rs foi refeito em cima do pgrep.c 4.0.6 e
  agora faz os três modos (pkill/pidwait pelo nome exato, como no C): --env, -p/--pid, -Q,
  --quiet, -F - (stdin), -m/--mrelease, sinais do signals.c novo (RTMAX-n, número até INT_MAX),
  pidfd_send_signal com siginfo SI_QUEUE no -q, epoll no pidwait, LIBPROC_HIDE_KERNEL.
- proc::V6 liga o escape do 4.0.6 e o "-" de linha de comando vazia só pro pgrep/pkill/pidwait
  (o ps continua no 4.0.4).
- pgrep contra o C 4.0.6 (testes/compara.sh, agora com ~125 casos novos): LC_ALL=C 2074 iguais +
  4 diferentes; C.UTF-8 2072 + 6. Todos os diferentes são corridas com processos de vida curta de
  outros agentes (o -v lista tudo da máquina); repetidos, batem.
- pkill/pidwait (testes/pkill/compara-pkill.py): cada caso num `unshare -p -f --mount-proc`
  novo, o script é o pid 1 (imune) e sobe 12 alvos próprios (pega sinal e anota código/remetente/
  valor, padrão, ignora, thread, zumbi, os que saem sozinhos pro pidwait). Compara stdout,
  stderr, código, destino de cada alvo e as anotações. 1044/1044 iguais (522 casos × C e C.UTF-8,
  semente 1, 100 aleatórios).
- Tempo (hyperfine, núcleo 1): pgrep sleep C 5,4 / Rust 2,0 ms; -f -l 5,3 / 2,5; -u root -c .
  5,7 / 2,0; pkill -0 (nada casa) 5,3 / 1,9; pidwait (nada casa) 5,2 / 2,0; -a -Q -x 5,3 / 2,4;
  --env -c 4,8 / 3,2.
- RAM: pgrep sleep C 2932 / Rust 2272 KB; -f -l 2932 / 2540; -u root -c . 3140 / 2428; pkill
  2932 / 2144; pidwait 2928 / 2096; -a -Q 2944 / 2408; --env 2676 / 2340.
- Ativados: pgrep (já era), pkill e pidwait (novos links).

## free, uptime, vmstat e ps — portados pro 4.0.6
- O Void traz o 4.0.6; a 0.3.0 seguia o 4.0.4 e contra o 4.0.6 dava: free+uptime 695/1364,
  vmstat 281/500, ps 185+234 de 306+306.
- free: scale_size do 4.0.6 (units.c, sem sinal; "-c ''" mostra o errno que sobra do setlocale).
- uptime: reescrito em cima do uptime.c/library/uptime.c 4.0.6: -c/--container, -r/--raw,
  PROCPS_CONTAINER, "0 users", "up 0 minute", fscanf da libc (o errno que sobra aparece na
  mensagem de erro), (time_t) de NaN → errx "localtime".
- vmstat: output_line com "skew" (coluna que estoura empurra e as próximas encolhem), %CPU sem
  corte em 32 bits, -s com pgalloc/pgfree, stat_derive_unique novo (qualquer contador que volta →
  todos os deltas zero).
- ps: escape do 4.0.6, " <defunct>" também na coluna curta, %CPU/c/etime pelo UTILIZATION e
  CLOCK_BOOTTIME, classe 4 = "ISO", e -p/--pid sozinho lê só os PIDs dados, na ordem dada
  (SEL_PID_TRY_QUICK: `ps -e -p 1` mostra só o 1). Teste: NULA_PS_C aponta pro C que recebe o que
  o Rust não faz (roda.py agora repassa essa variável).
- Iguais ao 4.0.6: free+uptime 2134/2135 em C e 2134/2135 em C.UTF-8 (só o -V difere); vmstat
  490/500 (os 10 são -V); ps 320/320 sem terminal + 320/320 com terminal.
- Tempo (ms, C 4.0.6 / Rust): free 0,98/0,94; free -h -w -t -v 1,0/0,96; uptime 0,98/0,96;
  uptime -p 0,98/0,93; uptime -r 0,95/0,94; vmstat 1,3/0,99; vmstat -s 1,3/0,96; vmstat -d
  1,1/1,0; ps -ef 6,5/3,4; ps aux 6,1/3,5; ps -p 1 -o pid,comm 1,6/1,0.
- RAM (KB, mínimo/mediana de 30–60 rodadas): ps -ef C 4808/4836, Rust 2744/2772; ps 4564/2088;
  ps -p 1 3064/2096; vmstat 2172–2176 / 2040–2176; vmstat -s 2232/1996; free C 2056–2080 /
  Rust 2028–2220; free -h C 2044–2080 / Rust 2136–2260; uptime C 2120–2196 / Rust 2236–2348.
- Por que free e uptime ficaram atrás em RAM: o código do binário (~460 KB) fica todo residente
  (o kernel mapeia em blocos de 64 KB / folios grandes), e o free/uptime do C usam só ~100 KB da
  libproc2. Tentei MADV_RANDOM no código, lld com ordem de símbolos e opt-level "z": nada
  mudou de forma consistente. Trocar o snprintf("%.1f") pela formatação do Rust (igual em 3
  milhões de valores) tirou o código de float da libc do caminho, mas a medição varia ±100 KB.
- Decisão: vmstat e ps continuam ativados (mais rápidos e não piores em RAM); **free e uptime
  ficam sem link na 0.4.0** (pior em RAM que o 4.0.6 sem systemd, a regra manda não ativar).

## Pacote 0.4.0 (pronto)
- pacotes/nula-procps-0.4.0_1.x86_64.xbps (refeito com o w), 329784 bytes,
  sha256 8bbb1731c6f8bcdcb707f91fe34a563f383bb70ede893caf97d3f914296c4af7 (SHA256SUMS refeito).
- Links: pgrep pkill pidwait pidof pmap ps vmstat w. Sem link: sysctl pwdx free uptime.
- Binário 667176 bytes; depende de glibc>=2.35_1 e procps-ng (o ps repassa pro /usr/bin/ps).
- README.md e medicoes/medicoes.txt (Leva 9) atualizados.

## w (novo, pronto)
- nula-procps/src/w.rs segue o src/w.c do 4.0.6 sem systemd/elogind (utmp + /proc), com -c -h -u
  -s -t -f -o -i -p, PROCPS_USERLEN/FROMLEN, COLUMNS/TIOCGWINSZ, cabeçalho do uptime cortado em 99.
- Teste: testes/w/compara-w.py (+ dorme.c, tempo.c), cada rodada num unshare -m -p -f --mount-proc
  com utmp, passwd, devpts, /proc/uptime e loadavg falsos e processos de teste próprios.
- Iguais ao C 4.0.6: 5600/5600 (sementes 1–50) + 336/336 (sementes 100–102, com /dev/full,
  stdout fechado e terminal com largura). Regressão do resto antes do w: pidof 7553/7553, pkill
  900/904 (os 4 são -V), pmap 785/785, sysctl 4230/4230.
- Tempo (hyperfine, núcleo 1), na máquina: w 2,83→2,35 ms; -t 3,30→2,48; -s -h 3,10→2,12.
  No namespace com sessões: w 1,70→1,13; -t 1,49→1,11; -s -h 1,41→1,10; -i -p 1,46→1,13.
- RAM (min/mediana de 30): w C 2748/2764 Rust 2468/2588; -t 2888/3020 → 2648/2712; -s -h
  2748/2764 → 2240/2300. No namespace: 2696 → 2520; -s -h 2696 → 2372.
- Decisão: ativar (link w). Pacote refeito; testes antigos rodados de novo com o binário final
  (ps 640/640, pidof 7205/7205, pkill 864/868 só -V, pmap 685/685, free+uptime 1614/1615 só -V,
  pgrep 2020/2078: -V e processos passageiros de fora).

## Próximos
slabtop, tload, watch: não feitos (interativos). kill/skill/snice: fora (o Void não usa os do procps).
