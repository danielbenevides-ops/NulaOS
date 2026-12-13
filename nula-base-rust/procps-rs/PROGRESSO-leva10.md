# Leva 10 — nula-procps com o perfil enxuto (progresso)

- 0.4.0 de comparação: binário tirado do .xbps em /tmp/procps-x040 (sha256 5c410aad...).
- C de referência: /tmp/procps-c406 (procps-ng 4.0.6 da leva 9).

## Compilação enxuta (feito)
- `source ../perfil/nula-env.sh && source ../perfil/nula-enxuto.sh && CARGO_TARGET_DIR=/tmp/procps-enx cargo build --release $NULA_ENXUTO_ARGS`
  compilou de primeira com o `#![no_main]`; o `#[link(name="gcc_eh")]` pode ficar (não puxa nada,
  o binário não tem símbolo de unwind). ldd: só libc. 667 KB → ~357 KB.
- Achado: com panic=immediate-abort um panic vira SIGILL (rc 132) em vez de SIGABRT (134).
  Procurei onde o 0.4.0 dava panic: eprint!/eprintln! com stderr cheio (2>/dev/full, todas as
  ferramentas: C sai 1, Rust abortava) e print!/println! no free/uptime/vmstat com stdout cheio
  ou fechado (C: "write error" e saída 1; Rust: saída 0 ou abort). Erros antigos, os testes não pegavam.
- Consertos (0.5.0): eprint!/eprintln! do crate escrevem direto no fd 2 sem panic (cio::err_raw);
  print!/println! e o stdout do free, uptime e vmstat passam pelo stdio da libc (cio::COut,
  cio::exit = close_stdout do C); vmstat faz setlinebuf como o C; free deixa o /proc/meminfo
  aberto como a libproc2 (com `free >&-` o C diz só "write error"); pgrep/pkill abrem o epoll
  sempre, como o C (com `pgrep x >&-` o C diz "Invalid argument").

## Testes (binário enxuto 0.5.0, contra o C 4.0.6 em /tmp/procps-c406)
- Novo: testes/compara-escrita.sh (stdout cheio/fechado, stderr cheio): enxuto 236/236; o 0.4.0 dava 149/236.
- Achado nos testes: a pasta do projeto não deixa executar (noexec), então o compara-vmstat.sh
  chamava `$T/runvm.sh` e os dois lados davam "Permission denied" (500/500 falso). Agora chama
  `bash $T/runvm.sh`; o gen_vm.py tinha o caminho /home/user/w/... fixo (meminfo vazio) e o
  compara-pwdx.sh tinha /usr/bin/pwdx e /tmp/pwdx fixos: agora CB=/RB= escolhem os binários.
- pmap 1985/1985 + reais 2096/2096; sysctl 7530/7530; free+uptime 9154/9155 (só -V);
  pwdx 119/129 (os 10 são -V); escrita 236/236.
- Resto: pgrep 4148/4156 (6 são -V/--version, 2 corridas com kworker/processos de outros agentes);
  pkill+pidwait 1040/1044 (só -V); pidof 8213/8213; w 1120/1120 + 336/336 (sementes 100–102);
  ps 320/320 + 320/320 com terminal; vmstat 490/500 (só -V, agora rodando de verdade).
- Próximo: medir (/tmp/procps-bench10.sh → /tmp/procps-b10/res.txt).

## Medição 1 (multicall enxuto) e mudança de plano
- /tmp/procps-b10/res.txt. Enxuto multicall: free ganha do C (RAM 1932 vs 2080), mas uptime fica
  empatado/pior (2068–2196 vs 2128), pwdx 1928 vs 1896, sysctl 2072 vs 1848. O código todo
  (~250 KB) continua residente (folios grandes do ext4 no kernel 6.18; MADV_RANDOM não muda nada).
- Teste: binário só com uma ferramenta (mesmo código, LTO tira o resto): sysctl 1888 (C 1848, ainda
  +40 KB), uptime 1816 (C 2128), pwdx 1728 (C 1764 no mesmo caso), free 1760 (C 2080).
- Decisão: novos [[bin]] nula-free, nula-uptime, nula-pwdx (src/so/*.rs, raiz comum em raiz.rs e
  macros.rs). O nula-procps continua com tudo. sysctl fica sem link (+40 KB mesmo sozinho).
- Regressão rodando de novo com os binários pequenos (/tmp/procps-l10).

## Retomada (sessão nova, 13/12)
- Grupo b da regressão (binários pequenos, /tmp/procps-l10) terminou: free+uptime (nula-free/nula-uptime)
  9154/9155 (só -V); free+uptime pelo multicall 3954/3955; pwdx (nula-pwdx) 119/129 e multicall
  119/129 (os 10 são -V); escrita 236/236 (pequenos) e 236/236 (multicall); pmap 1985/1985 +
  reais 2494/2494; sysctl 7530/7530; vmstat 490/500 (só -V).
- Grupo a foi cortado no meio (pkill vazio). O pgrep dele deu 60/64 diferentes, todos processos de
  outros agentes aparecendo/sumindo (o teste do pgrep olha o sistema todo). Rodando o grupo a de novo,
  com o pgrep dentro de um `unshare -p -f --mount-proc` (só os processos do teste).
- Achado: o grupo a da sessão antiga ainda estava rodando (/tmp/procps-reg10.sh a, pkill) junto com o
  novo e os dois escreviam no mesmo pkill.log; parei o antigo. O pkill novo rodou preso no núcleo 0
  e deu ~28 "DIFERENTE (C)" (o próprio teste ficou instável com tudo num núcleo e outro teste em
  paralelo). Vai rodar de novo sozinho, sem taskset, depois do pidof/w/ps.
- pgrep (dentro de pid namespace): 2075/2078 + C.UTF-8 2075/2078; os 6 são -V/--version.
- Regressão completa com o binário final (enxuto, free/uptime/pwdx pequenos): pidof 8213/8213;
  w 1120/1120; ps 320/320 + 320/320 com terminal; pkill+pidwait 1040/1044 (sozinho, núcleos 0–1;
  os 4 são -V). Testes prontos.
- Medindo: /tmp/procps-bench10b.sh → /tmp/procps-b10b/res.txt (núcleo 1; colunas C/0.4.0/0.5.0 e,
  pra free/uptime/pwdx, também o multicall).

## Medição final (feito) — /tmp/procps-b10b/res.txt
- Tudo com 0.5.0 mais rápido ou igual e com menos RAM que o C, menos sysctl (2072 vs 1848 KB).
- pwdx e vmstat -d ficaram a ±1% do C no primeiro hyperfine; 3 rodadas extras de 1000 (re1-3.json):
  pwdx C 0.928/0.907/0.882 vs 0.930/0.895/0.866 ms; vmstat -d C 1.170/1.067/1.078 vs 1.116/1.058/1.068.
  Empate ou ganho → ganham link.
- Decisão: link pra pgrep, pkill, pidwait, pidof, pmap, ps, vmstat, w (nula-procps) e free, uptime,
  pwdx (binários pequenos). sysctl no nula-procps, sem link.

## Pacote (feito)
- Rebuild confere (mesmos sha256). pacotes/nula-procps-0.5.0_1.x86_64.xbps 215768 bytes,
  sha256 2e73a5a7b4b0f4dede1e101690c21c7bea9f52f76cca5d3862e785ca2f6de2cb; 0.4.0 removido.
  Conferido extraindo em /tmp/procps-xchk2 e rodando free/uptime/pwdx/pgrep/ps.
- Falta: README.md e medicoes/medicoes.txt (Leva 10).
- README.md (0.5.0, tabela nova, binários pequenos, como compilar enxuto), medicoes/medicoes.txt
  (seção Leva 10) e comentário do template atualizados. Leva 10 pronta.
