# dmesg-rs: dmesg e mountpoint em Rust

O `dmesg` do util-linux reescrito em Rust (crate `nula-dmesg`), com a mesma saída byte a byte:
todos os formatos de hora, cores, `-x`, filtros de nível e facility, `--since/--until`, JSON,
leitura por /dev/kmsg, por syslog(2) (`-S`) e de arquivo (`-F`), e as mesmas mensagens de erro.
Licença GPL-2.0-or-later, a mesma do util-linux, porque segue o comportamento do dmesg.c.
Nada aqui foi testado num Void de verdade ainda (o Void traz o util-linux 2.41.4; a referência
aqui foi o 2.39.3 do Ubuntu).

| pacote | substitui | como ligar | igual ao C? |
|---|---|---|---|
| nula-dmesg | dmesg (util-linux) | `NULA_DMESG=1` (põe /usr/lib/nula/util-linux/bin no PATH) | sim em 854 casos e em 4.800 comparações com arquivos aleatórios |
| nula-mountpoint | mountpoint (util-linux) | `NULA_MOUNTPOINT=1` (mesma pasta) | sim em 2277 casos (com e sem /proc, locale C e UTF-8); só o `-V` difere |

Ganhos (medicoes/medicoes.txt): 3 a 5x mais rápido lendo um log grande, cerca de 1,2x no log
normal, mesmo pico de memória. Custa 437 KB de binário (o do C tem 69 KB, mas usa bibliotecas que
o util-linux já instala).

Revisão 0.1.0_2 (13/12): os dois usam o perfil enxuto (`../perfil/nula-enxuto.sh`: std recompilada,
panic=immediate-abort, sem libgcc_s). dmesg com opt 3: 447 → 156 KB, ~300 KB menos de RAM e um
pouco mais rápido (com opt "s" ficava até 29% mais lento no log grande). mountpoint com opt "s":
332 → 47 KB, RSS 2180 → 1740 KB (o C usa 2504). Testes todos iguais ao C de novo.

Revisão 0.1.0_3 (13/12): com panic=immediate-abort, um print com o stdout ou stderr cheio
(`>/dev/full`) virava SIGILL. Agora a saída passa por `src/saida.rs` (sem pânico) e no fim sai
como o close_stdout do util-linux; `>&-` também é visto. Tempo, RAM e testes iguais à 0.1.0_2
(medicoes, seção 13/12 b).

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

## mountpoint

`nula-mountpoint/` é o `mountpoint` do util-linux em Rust. Faz a mesma busca do libmount: compara
o caminho com os pontos de montagem do /proc/self/mountinfo de trás pra frente, primeiro como
veio, depois absoluto e depois canônico; sem mountinfo legível, compara o dispositivo com o do
"..". Não carrega libmount, libblkid nem libselinux.

Ganho pequeno (medicoes/medicoes.txt): mesmo tempo (1,4 contra 1,5 ms) e uns 0,37 MB a menos de
pico de memória. Custa 331 KB de binário contra 18 KB do C. Os scripts de boot do runit chamam o
mountpoint do sistema pelo PATH deles, então o opt-in pelo profile não muda o boot.

Teste: `bash testes/mountpoint/compara-mountpoint.sh /usr/bin/mountpoint CAMINHO_DO_RUST` monta,
dentro de um `unshare -m`, um cenário com tmpfs, bind de pasta e de arquivo, nomes com espaço,
tab, quebra de linha, barra invertida e acento, montagem escondida por outra, links simbólicos,
caminho longo e dispositivos, e roda tudo de novo com um tmpfs por cima do /proc.
