# dmesg-rs: dmesg em Rust

O `dmesg` do util-linux reescrito em Rust (crate `nula-dmesg`), com a mesma saída byte a byte:
todos os formatos de hora, cores, `-x`, filtros de nível e facility, `--since/--until`, JSON,
leitura por /dev/kmsg, por syslog(2) (`-S`) e de arquivo (`-F`), e as mesmas mensagens de erro.
Licença GPL-2.0-or-later, a mesma do util-linux, porque segue o comportamento do dmesg.c.
Nada aqui foi testado num Void de verdade ainda (o Void traz o util-linux 2.41.4; a referência
aqui foi o 2.39.3 do Ubuntu).

| pacote | substitui | como ligar | igual ao C? |
|---|---|---|---|
| nula-dmesg | dmesg (util-linux) | `NULA_DMESG=1` (põe /usr/lib/nula/util-linux/bin no PATH) | sim em 854 casos e em 4.800 comparações com arquivos aleatórios |

Ganhos (medicoes/medicoes.txt): 3 a 5x mais rápido lendo um log grande, cerca de 1,2x no log
normal, mesmo pico de memória. Custa 437 KB de binário (o do C tem 69 KB, mas usa bibliotecas que
o util-linux já instala).

Escolhas e diferenças:
- `-V` diz que é o nula-dmesg; o resto da saída é igual.
- `-C`, `-c`, `-D`, `-E` e `-n` (limpar o buffer, ligar e desligar o console) estão feitos, mas
  não foram testados aqui, de propósito: mexem no kernel da máquina. Testar no Void com cuidado.
- num arquivo `-F` cortado no meio de um `<N`, o C lê fora do buffer (lixo na tela ou "Bus
  error"); o Rust pula esse pedaço.
- o JSON fora do /dev/kmsg repete o resto do arquivo em cada "msg", igual ao C (é um defeito do
  util-linux, mantido pra saída ficar igual).

Pastas:
- `nula-dmesg/src/`: main.rs (leitura, filtros, impressão), opts.rs (opções, igual ao getopt da
  glibc), timefmt.rs (formatos de hora e datas do `--since`).
- `testes/compara.sh`: no Void, como root:
  `bash testes/compara.sh /usr/bin/dmesg /usr/lib/nula/util-linux/bin/dmesg`
  Só lê; nunca usa as opções que mexem no kernel nem as que ficam esperando (`-w`).
- `testes/fuzz.sh` + `gen_fuzz.py`: arquivos aleatórios comparados com o C.
- `testes/arquivos/`: logs de teste (facilities 7 a 13, viradas de segundo, cores).
- `medicoes/`, `pacote/` (template e fazer_xbps.sh), `pacotes/` (.xbps x86_64 e SHA256SUMS).

Compilar com o perfil Nula: `source ../perfil/nula-env.sh && cargo build --release`.
