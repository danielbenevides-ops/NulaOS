# procps-rs: pgrep, free, uptime, vmstat, ps e pwdx em Rust

Parte do procps-ng reescrita em Rust (crate `nula-procps`, um binário só que vira `pgrep`, `free`,
`uptime`, `vmstat`, `ps` ou `pwdx` pelo nome), com a mesma saída byte a byte: stdout, stderr e código de saída, nos
locales C e UTF-8. Licença GPL-2.0-or-later, a mesma do procps-ng, porque segue o comportamento
dele. A referência foi o procps-ng 4.0.4 do Ubuntu; o Void traz o 4.0.6, então falta conferir lá.

| pacote | substitui | como ligar | igual ao C? |
|---|---|---|---|
| nula-procps | pgrep, free, uptime, vmstat, ps (procps-ng) | `NULA_PROCPS=1` (põe /usr/lib/nula/procps/bin no PATH) | pgrep: 1950 de 1952 casos; free e uptime: 3443 de 3444 (só o `-V` difere); vmstat: 3300 de 3300; ps: 612 de 612 |

Ganhos (medicoes/medicoes.txt): pgrep 1,5 a 1,9x mais rápido e cerca de 1,2 MB a menos de pico
de memória; free e uptime uns 15 a 20% mais rápidos e 0,6 a 0,9 MB a menos. O motivo principal é
não carregar a libproc2 nem a libsystemd. vmstat 15 a 30% mais rápido e uns 0,7 MB a menos. ps 1,7 a 1,9x mais rápido
(`ps -e` 5,0 → 2,6 ms; `ps aux` 5,3 → 3,1 ms) e uns 2,2 MB a menos de pico. Custa 497 KB de binário (os três do C somam 77 KB,
mas usam a libproc2 de 199 KB).

O que ficou de fora, de propósito:
- O `ps` em Rust só responde quando a saída não é um terminal e não há `COLUMNS` (scripts,
  `ps aux | grep`, `$(ps -o pid= ...)`), e só com estas opções: `-e`/`-A`, `-f`, `-p`/`--pid`,
  `-o`/`--format` (os campos comuns: pid, ppid, user, uid, stat, %cpu, %mem, vsz, rss, tty, time,
  etime, start, lstart, ni, pri, cls, comm, args e outros), `--no-headers` e as letras BSD
  `a`, `u`, `x` (`ps aux`, `ps ax`). Todo o resto (terminal, threads `-L`/`-T`, árvore, `--sort`,
  `-C`, `-u`, `w`, cabeçalho com espaço, `campo:largura`) vai pro `/usr/bin/ps` do procps-ng com os
  mesmos argumentos, então nada muda de comportamento. Esse desvio custa uns 1,1 ms a mais
  (o `ps` digitado no terminal fica 7,1 → 8,2 ms com `-L`), por isso o pacote depende do procps-ng.
- `pwdx` está no binário e sai igual ao C (129 de 129 casos), mas o do C é minúsculo e não usa a
  libproc2, então o Rust fica uns 0,2 ms mais lento e com 0,25 MB a mais. Por isso o pacote não
  cria o link `pwdx`. Pra usar mesmo assim: `ln -s nula-procps /usr/lib/nula/procps/bin/pwdx`.
- `pkill` e `pidwait` continuam sendo os do procps-ng. Eles mandam sinais e esperam processos,
  e não foi possível testar isso contra o C nesta máquina. Chamar o nula-procps com esses nomes
  só avisa e sai com código 1.
- `-V` diz que é o nula-procps; o resto da saída é igual.

Coisas do C que foram copiadas como são (pra saída ficar igual):
- `ps`: nome de usuário maior que a coluna é cortado com `+` (`systemd+`), menos quando o corte
  cairia no meio de um caractere acentuado: aí sai o número. `class` alinha à esquerda e `cls` à
  direita. `comm` não ganha ` <defunct>` (só `args`). Ao receber SIGPIPE o C sai com 0.
- `uptime -p` segue a conta do libproc2 4.0.4, que tem defeitos: em 3600 s exatos diz
  "60 minutes", em 7260 s diz só "2 hours" e às vezes escreve "0 minutes".
- `uptime -s` trunca em vez de arredondar.
- `free`: Low/High/Swap "used" ficam 0 quando o livre passa do total; "used" da memória pode
  sair negativo quando o MemAvailable não faz sentido (acontece em contêiner).
- `pgrep` só exclui os processos ancestrais com `-A`; `--ns 0` não casa com nada; `-t ?` casa com
  os processos sem terminal.
- `vmstat` imita as contas da libproc2 bit a bit: quando idle+iowait, user+nice, system+irq+softirq,
  a soma ocupada ou o total andam para trás entre duas leituras (CPU desligada, contador zerado),
  a linha sai como 0 0 100 0 0 0; quando só um campo anda para trás, ele vira 0. As conversões
  double → inteiro e os campos de 32 bits estouram do mesmo jeito que no C.
- `uptime` conta usuários pelo utmp (é o caminho do C quando não há systemd, como no Void).

Pastas:
- `nula-procps/src/`: main.rs (escolhe o programa pelo nome), getopt.rs (igual ao getopt_long da
  glibc), proc.rs (leitura do /proc, escape de nomes, terminais, namespaces), pgrep.rs, free.rs,
  uptime.rs, vmstat.rs, ps.rs, pwdx.rs e os textos de ajuda. main.rs entra sem o início padrão
  do Rust (`#![no_main]`), pra que um stdout fechado dê "write error" como no C.
- `testes/compara.sh` + `fixture.py`: pgrep contra o C com uns 60 processos de teste (nomes com
  acento, bytes inválidos, tabs, zumbi, threads, terminal próprio, outro uid). Como root:
  `python3 testes/fixture.py /tmp/pfx &` e depois
  `bash testes/compara.sh /usr/bin/pgrep /usr/lib/nula/procps/bin/pgrep /tmp/pfx`.
  Nunca roda pkill nem pidwait.
- `testes/compara-free.sh` + `gen_meminfo.py`: free e uptime contra o C, com /proc/meminfo,
  /proc/uptime e /proc/loadavg falsos montados só dentro de um `unshare -m` (não mexe no sistema).
  `bash testes/compara-free.sh /usr/bin/free /usr/bin/uptime /usr/lib/nula/procps/bin/nula-procps 120`
- `testes/vmstat/`: vmstat contra o C com /proc falso (stat, vmstat, meminfo, diskstats, uptime,
  slabinfo) dentro de `unshare -m`; o shim.c troca sleep() e time() pra que cada "segundo" leia o
  próximo retrato sem esperar. `gcc -O2 -shared -fPIC -o /tmp/vmshim.so testes/vmstat/shim.c -ldl`,
  ligar /tmp/vmstat no binário e `bash testes/vmstat/compara-vmstat.sh 1 60`.
- `testes/pwdx/compara-pwdx.sh`: pwdx contra o C (pastas com espaço, quebra de linha, acento,
  caminho longo, pasta apagada, pid inválido), com stdout e stderr separados, juntos e /dev/full.
- `testes/ps/compara-ps.sh`: ps contra o C num `unshare -p -f --mount-proc` com os processos do
  fixture.py e do extras.py (nice, tempo real, batch/idle, nomes de usuário longos, VSZ de 3 GB,
  memória travada, euid diferente do uid). O roda.py fixa o pid do ps (ns_last_pid) pros dois
  rodarem com o mesmo pid; 153 conjuntos de opções × locale C e C.UTF-8, sem e com terminal de
  controle (via `script`). `bash testes/ps/compara-ps.sh /usr/bin/ps /usr/lib/nula/procps/bin/nula-procps`
- `ref/`: textos de ajuda tirados do C.
- `medicoes/`, `pacote/` (template e fazer_xbps.sh), `pacotes/` (.xbps x86_64 e SHA256SUMS).

Compilar com o perfil Nula: `source ../perfil/nula-env.sh && cargo build --release`.
