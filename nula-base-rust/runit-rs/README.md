# nula-runit: o runit em Rust

Um binário só (multicall, 3,3 mil linhas de Rust, só depende da crate `libc`) que faz o papel de:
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

Diferenças de propósito:
- `svlogd`: se a entrada acaba numa linha sem `\n`, o C joga a linha fora; o nosso grava.
- `sv -w restart`: o C às vezes volta "ok" antes do serviço reiniciar (sonda a cada 420 ms); o nosso
  só volta com o serviço de pé de novo (sonda a cada 250 ms).
- `runit-init` como PID 1 vira o runit no mesmo processo (no boot o /proc ainda não existe).
- `svlogd`: log por UDP (`u`/`U`/`p` no config) não foi feito; avisa e ignora. `-b` é aceito e ignorado.

## Medições (este PC na nuvem, 4 vCPU; perfil Nula: LTO fat, cgu 1, panic abort, x86-64-v3)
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

## O que ficou em C e por quê
- `seedrng` (void-runit): 485 linhas mexendo no gerador de números aleatórios do kernel; erro aqui
  enfraquece chaves. Dá pra fazer, mas pede revisão com calma.
- Scripts de boot do runit-void (`/etc/runit/1,2,3`, core-services): são shell, não C.

## Não testado
- Num Void de verdade (boot real, agetty, udev). Comparação foi com o runit 2.1.2; o Void usa o
  2.3.1, cujas mudanças não consegui conferir (o site do runit é bloqueado aqui).
