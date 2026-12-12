# procps-rs: pgrep, free e uptime em Rust

Parte do procps-ng reescrita em Rust (crate `nula-procps`, um binário só que vira `pgrep`, `free`
ou `uptime` pelo nome), com a mesma saída byte a byte: stdout, stderr e código de saída, nos
locales C e UTF-8. Licença GPL-2.0-or-later, a mesma do procps-ng, porque segue o comportamento
dele. A referência foi o procps-ng 4.0.4 do Ubuntu; o Void traz o 4.0.6, então falta conferir lá.

| pacote | substitui | como ligar | igual ao C? |
|---|---|---|---|
| nula-procps | pgrep, free, uptime (procps-ng) | `NULA_PROCPS=1` (põe /usr/lib/nula/procps/bin no PATH) | pgrep: 1950 de 1952 casos; free e uptime: 3443 de 3444 (só o `-V` difere) |

Ganhos (medicoes/medicoes.txt): pgrep 1,5 a 1,9x mais rápido e cerca de 1,2 MB a menos de pico
de memória; free e uptime uns 15 a 20% mais rápidos e 0,6 a 0,9 MB a menos. O motivo principal é
não carregar a libproc2 nem a libsystemd. Custa 444 KB de binário (os três do C somam 77 KB,
mas usam a libproc2 de 199 KB).

O que ficou de fora, de propósito:
- `pkill` e `pidwait` continuam sendo os do procps-ng. Eles mandam sinais e esperam processos,
  e não foi possível testar isso contra o C nesta máquina. Chamar o nula-procps com esses nomes
  só avisa e sai com código 1.
- `-V` diz que é o nula-procps; o resto da saída é igual.

Coisas do C que foram copiadas como são (pra saída ficar igual):
- `uptime -p` segue a conta do libproc2 4.0.4, que tem defeitos: em 3600 s exatos diz
  "60 minutes", em 7260 s diz só "2 hours" e às vezes escreve "0 minutes".
- `uptime -s` trunca em vez de arredondar.
- `free`: Low/High/Swap "used" ficam 0 quando o livre passa do total; "used" da memória pode
  sair negativo quando o MemAvailable não faz sentido (acontece em contêiner).
- `pgrep` só exclui os processos ancestrais com `-A`; `--ns 0` não casa com nada; `-t ?` casa com
  os processos sem terminal.
- `uptime` conta usuários pelo utmp (é o caminho do C quando não há systemd, como no Void).

Pastas:
- `nula-procps/src/`: main.rs (escolhe o programa pelo nome), getopt.rs (igual ao getopt_long da
  glibc), proc.rs (leitura do /proc, escape de nomes, terminais, namespaces), pgrep.rs, free.rs,
  uptime.rs, e os textos de ajuda.
- `testes/compara.sh` + `fixture.py`: pgrep contra o C com uns 60 processos de teste (nomes com
  acento, bytes inválidos, tabs, zumbi, threads, terminal próprio, outro uid). Como root:
  `python3 testes/fixture.py /tmp/pfx &` e depois
  `bash testes/compara.sh /usr/bin/pgrep /usr/lib/nula/procps/bin/pgrep /tmp/pfx`.
  Nunca roda pkill nem pidwait.
- `testes/compara-free.sh` + `gen_meminfo.py`: free e uptime contra o C, com /proc/meminfo,
  /proc/uptime e /proc/loadavg falsos montados só dentro de um `unshare -m` (não mexe no sistema).
  `bash testes/compara-free.sh /usr/bin/free /usr/bin/uptime /usr/lib/nula/procps/bin/nula-procps 120`
- `ref/`: textos de ajuda tirados do C.
- `medicoes/`, `pacote/` (template e fazer_xbps.sh), `pacotes/` (.xbps x86_64 e SHA256SUMS).

Compilar com o perfil Nula: `source ../perfil/nula-env.sh && cargo build --release`.
