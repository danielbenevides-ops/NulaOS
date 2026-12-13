# nula-runit: o runit em Rust

Um binário só (multicall, 3,4 mil linhas de Rust, só depende da crate `libc`) que faz o papel de:
`runit`, `runit-init`, `runsvdir`, `runsv`, `sv`, `chpst` (+ envdir, envuidgid, pgrphack,
setuidgid, setlock, softlimit), `svlogd`, `utmpset`, `runsvchdir`, e dos três programas em C do
void-runit: `halt`/`poweroff`/`reboot`, `pause`, `vlogger`. Mesmo formato de arquivos em
`supervise/` (status de 20 bytes, stat, pid, fifos control/ok, lock), então o `sv` em C conversa
com o `runsv` em Rust e vice-versa. Os serviços do Void (`/etc/sv/*`) rodam sem mudança.

## Testes (paridade com o C)
Referência: runit 2.1.2 do Ubuntu e void-runit (master) compilado com gcc. Cada script roda o
mesmo roteiro com o C e com o Rust e compara a saída (`testes/saidas/`).

| script | o que cobre | resultado |
|---|---|---|
| teste_runsv.sh | runsv + sv: up/down/once/pause/cont/term/kill/exit, log, finish, check, LSB, -w | igual; sv em C ↔ runsv em Rust e o contrário também |
| teste_runsvdir.sh | serviço novo, removido, runsv morto, título com erro, SIGHUP | igual |
| teste_chpst.sh | -u -U -e -/ -n -l -L -m/-d/-o/-p/-f/-c/-r/-t, aliases, erros | igual |
| teste_runit.sh | runit como PID 1 num namespace: desligar, reiniciar, estágio 1 com 100, crash no estágio 2, ctrl-alt-del, órfãos, stopit | os 7 cenários certos (o runit 2.1.2 em C travou no fim do estágio 3 em 6 deles nesse ambiente; não investiguei) |
| teste_voidtools.sh | halt/poweroff/reboot (wtmp/utmp), pause, vlogger (syslog, tag, prioridades) | igual |
| teste_svlogd.sh | -t/-tt/-ttt, -r/-R, -l, rotação por tamanho e quantidade, padrões +-eE, dois diretórios, processador `!`, SIGALRM, lock | igual, menos 1 diferença de propósito (abaixo) |
| teste_utmpset.sh | logout no utmp e wtmp, erros | igual (registros byte a byte) |
| teste_saida.sh | 34 comandos (sv, chpst e aliases, svlogd -v/e, runsv, runsvdir, runsvchdir, utmpset, halt, runit, runit-init, vlogger), cada um com saída normal, `>/dev/full`, `2>/dev/full`, `>&-` e `2>&-`: código de saída e o outro canal | igual (170 de 170) |

Diferenças de propósito:
- `svlogd`: se a entrada acaba numa linha sem `\n`, o C joga a linha fora; o nosso grava.
- `sv -w restart`: o C às vezes volta "ok" antes do serviço reiniciar (sonda a cada 420 ms); o nosso
  só volta com o serviço de pé de novo (sonda a cada 250 ms).
- `runit-init` como PID 1 vira o runit no mesmo processo (no boot o /proc ainda não existe).
- `svlogd`: log por UDP (`u`/`U`/`p` no config) não foi feito; avisa e ignora. `-b` é aceito e ignorado.

Na 0.2.0, o teste_saida.sh achou diferenças antigas no modo normal (não nas saídas cheias ou
fechadas) e elas foram consertadas: texto e código de saída dos `usage` (o C põe uma linha em
branco no fim; runsvdir/runsvchdir saem com 1; runit-init sai com 0 e usa o nome com que foi
chamado), `chpst -e` com pasta que não existe, `sv exit` num serviço cujo runsv já saiu (o C diz
`ok:` e sai com 0) e as mensagens `info:` do `svlogd -v`.
Com stdout/stderr cheio ou fechado nada dá panic (todo print ignora erro de escrita, como o C),
então o `panic=immediate-abort` não vira SIGILL em nenhum dos casos.

## Perfil enxuto (0.2.0)
O runsv roda uma vez por serviço e o runsvdir/svlogd ficam sempre de pé, então a RAM conta mais
que a velocidade. A 0.2.0 compila a std do Rust junto (`-Zbuild-std`, opt `s`,
`panic=immediate-abort`, perfil em `../perfil/nula-enxuto.sh`; veja o `do_build` do template).
Sai a dependência da libgcc_s e o binário cai de 507 KB pra 157 KB. O svlogd também ficou mais
rápido (carimbo de hora sem `format!`, lê por linha e não byte a byte, buffer reaproveitado).

Medido em 13/12 (4 vCPU na nuvem; dados em `medicoes/memoria_0.2.0.txt` e `medicoes/tempo_0.2.0.txt`).
Memória em repouso, PSS em KB (RSS entre parênteses), runsvdir + N runsv + N svlogd:

| N=20 | C | 0.1.0 | 0.2.0 |
|---|---|---|---|
| runsvdir (1) | 166 (1588) | 193 (2348) | 146 (1780) |
| runsv, cada | 134 (1645) | 185 (2317) | 144 (1841) |
| svlogd, cada | 134 (1405) | 190 (2274) | 150 (1721) |
| **total (41 processos)** | **5546** | **7707** | **6058** |

| N=50 | C | 0.1.0 | 0.2.0 |
|---|---|---|---|
| runsvdir (1) | 155 (1584) | 182 (2352) | 145 (1788) |
| runsv, cada | 126 (1644) | 171 (2312) | 135 (1841) |
| svlogd, cada | 128 (1405) | 176 (2277) | 142 (1721) |
| **total (101 processos)** | **12923** | **17550** | **14029** |

A 0.2.0 gasta ~21% menos que a 0.1.0 e ~9% mais que o C (uns 10 KB a mais por processo).

Tempos, tudo preso no núcleo 3 (`taskset -c 3`, hyperfine):

| | C | 0.1.0 | 0.2.0 |
|---|---|---|---|
| `sv status` | 900 µs | 1053 µs | 921 µs |
| `sv check` | 880 µs | 1083 µs | 903 µs |
| `sv -w 5 down` | 421 ms | 252 ms | 251 ms |
| `sv -w 5 restart` (sem a pausa de 1 s) | 421 ms | 252 ms | 252 ms |
| `chpst -e dir -n 1 /bin/true` | 1663 µs | 1773 µs | 1708 µs |
| svlogd -tt, 1 milhão de linhas com rotação | 688 ms | 692 ms | **497 ms** |
| 200 serviços até todos terem pid (1 núcleo) | 1660 ms | 616 ms | **596 ms** |
| PSS somado de 200 runsv | 24,1 MB | 32,9 MB | 26,0 MB |

(`sv -w 5 up` logo depois de um down não entra na tabela: o runsv espera 1 s desde o último start,
então o número depende de quanto o down demorou.)

## Medições da 0.1.0 (este PC na nuvem, 4 vCPU; perfil Nula: LTO fat, cgu 1, panic abort, x86-64-v3)
| | C | Rust |
|---|---|---|
| tamanho | 11 binários, 267 KB no total | 1 binário, 509 KB (.xbps: 246 KB) |
| 200 serviços até todos "run" | 1192 ms | **196 ms** |
| memória com 200 serviços (PSS somado dos runsv) | 24,3 MB (122 KB cada) | 32,1 MB (160 KB cada) |
| RSS de um runsv / runsvdir / svlogd parado | 1,6 / 1,6 / 1,4 MB | 2,2 / 2,3 / 2,2 MB |
| `sv status` (processo inteiro) | 1,15 ms | 1,40 ms |
| `sv -w restart` sem a pausa de 1 s do runsv | 0,42 s | **0,25 s** |
| `chpst -e dir -n 1 /bin/true` | 1,85 ms | 2,21 ms |
| svlogd -tt, 1 milhão de linhas com rotação | 789 ms | 902 ms |

Resumo: sobe serviços bem mais rápido e reage mais rápido no restart; gasta uns 40 KB a mais por
serviço e uns 0,3 ms a mais por processo de vida curta (std do Rust + libgcc_s). O svlogd é 14% mais
lento em volume alto.

## Pacotes (`pacotes/`, templates em `pacote/srcpkgs/`)
- **nula-runit** (opt-in): `/usr/bin/nula-runit` e os nomes em `/usr/lib/nula/runit/bin`. Não mexe
  no runit do sistema. Teste de boot: no kernel, `init=/usr/lib/nula/runit/bin/runit-init`.
  (Os estágios do runit-void zeram o PATH, então o runsvdir/sv que eles chamam continuam os do C.)
- **nula-runit-sistema** (não é padrão): troca `/usr/bin/{runit,runit-init,runsv,sv,...}` por links
  pro nula-runit (`replaces=runit>=0`, `provides=runit-2.3.1_99`, pra o runit-void continuar
  satisfeito). Voltar: `xbps-install -f runit`.

Montar os .xbps: `bash pacote/fazer_xbps.sh <xbps-create> <binário nula-runit>`.
Versão atual 0.2.0_1 (perfil enxuto), sha256 em `pacotes/SHA256SUMS`:
- `nula-runit-0.2.0_1.x86_64.xbps` (82 KB): ef308c91fc8971170f79603c90dfe5d3c4118d484f6c134958db0497b8413c42
- `nula-runit-sistema-0.2.0_1.x86_64.xbps`: 4f08306546480179acf7aa654fef7054a11387e9fb109a8eb8d65ad7bfd878c5

## O que ficou em C e por quê
- `seedrng` (void-runit): 485 linhas mexendo no gerador de números aleatórios do kernel; erro aqui
  enfraquece chaves. Dá pra fazer, mas pede revisão com calma.
- Scripts de boot do runit-void (`/etc/runit/1,2,3`, core-services): são shell, não C.

## O que o Void deveria testar
- Boot de verdade com `init=/usr/lib/nula/runit/bin/runit-init` (e depois com nula-runit-sistema):
  estágios 1/2/3, agetty nos ttys, udevd, desligar e reiniciar pelo `poweroff`/`reboot`.
- Os serviços reais de `/etc/sv` com `log/run` usando `vlogger` e `svlogd`, e o `sv` dos scripts
  do runit-void (`sv force-stop`, `sv exit` no estágio 3).
- Comparar com o runit que o Void empacota de fato (os testes aqui foram contra o 2.1.2 do Ubuntu).
- Rodar `testes/teste_*.sh` lá, com o runit do Void no lugar de /tmp/rn-cbin.
- Máquina sem AVX2: o perfil é x86-64-v3; pra essas, compilar com `NULA_NIVEL=x86-64-v2`.
- Build no xbps-src com o pacote `rust-src` (o `do_build` precisa dele pro `-Zbuild-std`).

## Não testado
- Num Void de verdade (boot real, agetty, udev). Comparação foi com o runit 2.1.2; o Void usa o
  2.3.1, cujas mudanças não consegui conferir (o site do runit é bloqueado aqui).
