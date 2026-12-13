# Perfil Nula nos pacotes em C: resultados (13 dez 2026)

Pergunta: os pacotes que ainda são compilados de C ganham alguma coisa com o
"compilador Nula" (Clang/LLVM 21, ThinLTO, `-O3`, `-march`, PGO)?

Resposta curta: **o ganho grande vem do PGO, não do `-march` nem do Clang.**
O `bash` ficou 20 a 42% mais rápido com PGO (gcc ou clang, com ou sem
x86-64-v3). O `xz` comprime 3 a 15% mais rápido, mas descomprime 0,3 a 3% mais
devagar. O `zstd` piora na descompressão com Clang (−5 a −11%). Só
`-march=x86-64-v3` (gcc, sem mais nada) ficou entre −4% e +3% em tudo, quase
sempre dentro do ruído.

O `openssl` ainda não tem número: o job dele (run 49054162680) rodava havia
mais de 3 h quando este arquivo foi escrito (são 10 builds e 4 `make test` em
2 vCPUs). Ver a seção do openssl abaixo.

## Como foi medido

- Workflow `nula-perfil-c` (só manual), um job por pacote no GitHub Actions,
  container `void-glibc-full`, xbps-src de verdade (void-packages `407b9b0`, de
  13/12/2026, chroot `uchroot`), template do Void sem mudança nenhuma + o
  `perfil-c.sh` desta pasta.
- Cada variante é um `./xbps-src pkg` completo; os `.xbps` são extraídos e
  medidos na mesma máquina, variantes intercaladas (ordem invertida a cada
  rodada), preso num núcleo (`taskset -c 1`), **7 rodadas, mediana**.
- PGO treinado com dados e scripts **diferentes** dos do bench (`ci/treino.sh`).
- Testes do template (`./xbps-src -Q check`) rodados no padrão e nas variantes
  PGO (e no clang-v3 dos pacotes só de build).
- Saída conferida: `.zst`/`.xz` byte a byte iguais ao padrão, ida e volta ok,
  saída dos scripts do bash igual (hash `79b94d45…` em todas as variantes). O
  `.comment` dos binários confirma o compilador (`clang version 21.1.8`,
  `Linker: LLD 21.1.8`).
- O runner tem **2 vCPUs** e a CPU muda a cada job (o GitHub sorteia). Nenhum
  foi Zen 2; o mais perto foi o **EPYC 7763 (Zen 3)**. Números de jobs diferentes
  não se comparam entre si, só dentro do mesmo job.

CPUs que apareceram:

| CPU | arquitetura | x86-64-v3 | znver2 roda | jobs |
|---|---|---|---|---|
| AMD EPYC 7763 | Zen 3 | sim | sim | bash@base, xz@base |
| AMD EPYC 9V74 | Zen 4 | sim | sim | xz (runs 1 e 2), zstd (run 1), bash (run 3), SDL2 |
| AMD EPYC 9V45 | Zen 5 | sim | sim | zstd (run 3), bash (run 4), pipewire, mesa (run 5) |
| Intel Xeon 6975P-C | Granite Rapids | sim | não | xz (run 3), mesa (run 6) |
| (pendente) | | | | openssl (run 3, ainda rodando) |

Variantes:

| nome | compilador | flags além das do Void (`-O2 -pipe -mtune=generic`) |
|---|---|---|
| padrao | gcc 14.2 | nenhuma (o pacote oficial do Void) |
| gcc-v3 | gcc 14.2 | `-march=x86-64-v3` |
| gcc-v3-pgo | gcc 14.2 | `-O3 -march=x86-64-v3 -flto=auto` + PGO |
| clang-v3 | clang 21.1.8 + lld | `-O3 -march=x86-64-v3 -flto=thin` |
| clang-v3-pgo | clang 21.1.8 + lld | o de cima + PGO |
| clang-znver2-pgo | clang 21.1.8 + lld | `-O3 -march=znver2 -flto=thin` + PGO (só em CPU AMD com as instruções do Zen 2) |
| gcc-base-pgo / clang-base-pgo | | iguais às `-v3-pgo`, mas `-march=x86-64` (o genérico da ISO) |

## Tabelas

Ganho = quanto mais rápido que o padrão (tempo ou vazão), mediana de 7.
Negativo = mais lento. Em negrito, acima de 3% (o que dá pra chamar de ganho
claro com esse ruído).

### bash 5.3

| CPU | métrica | padrão | gcc-v3 | gcc-v3-pgo | clang-v3 | clang-v3-pgo | znver2-pgo | gcc-base-pgo | clang-base-pgo |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Zen 3 | laço aritmético 400k | 1,011 s | | | | **+37,8%** | | **+41,4%** | **+34,1%** |
| Zen 3 | strings 60k | 0,236 s | | | | **+25,8%** | | **+24,9%** | **+25,5%** |
| Zen 3 | arrays + funções 100k | 0,816 s | | | | **+36,8%** | | **+32,6%** | **+34,6%** |
| Zen 3 | recursão (fib 21) | 0,334 s | | | | **+42,4%** | | **+32,1%** | **+42,1%** |
| Zen 4 | laço aritmético 400k | 0,739 s | +2,7% | **+36,0%** | falhou | falhou | | | |
| Zen 4 | strings 60k | 0,187 s | +0,4% | **+23,1%** | | | | | |
| Zen 4 | arrays + funções 100k | 0,577 s | +0,7% | **+22,4%** | | | | | |
| Zen 4 | recursão (fib 21) | 0,250 s | −0,1% | **+23,4%** | | | | | |
| Zen 5 | laço aritmético 400k | 0,553 s | −0,2% | **+34,0%** | **+12,4%** | **+29,0%** | **+28,1%** | | |
| Zen 5 | strings 60k | 0,133 s | −0,8% | **+25,1%** | −6,6% | **+20,9%** | +2,1% | | |
| Zen 5 | arrays + funções 100k | 0,446 s | −1,7% | **+16,5%** | +2,3% | **+22,2%** | **+22,6%** | | |
| Zen 5 | recursão (fib 21) | 0,199 s | −0,9% | **+22,9%** | **+17,0%** | **+37,3%** | **+37,8%** | | |

Tamanho (`/usr/bin` + `.so`, Zen 5): padrão 2,17 MB, gcc-v3-pgo 2,59 MB (+19%),
clang-v3-pgo 1,83 MB (−16%). Build: 54 s padrão, 82 s gcc-pgo, 72 s clang-pgo
(fora o build instrumentado e o treino).

### xz 5.8.5 (liblzma + xz)

| CPU | métrica | padrão | gcc-v3 | gcc-v3-pgo | clang-v3 | clang-v3-pgo | gcc-base-pgo | clang-base-pgo |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| Zen 3 | `-6`, 20 MB | 5,513 s | | | | **+6,7%** | **+3,1%** | **+6,9%** |
| Zen 3 | `-1`, 40 MB | 2,529 s | | | | **+12,4%** | **+7,5%** | **+10,5%** |
| Zen 3 | descompressão 150 MB | 1,234 s | | | | −2,6% | −0,3% | −1,5% |
| Granite Rapids | `-6`, 20 MB | 4,956 s | +0,7% | **+3,5%** | **+8,3%** | **+8,7%** | | |
| Granite Rapids | `-1`, 40 MB | 2,099 s | +1,0% | **+6,4%** | **+9,8%** | **+14,8%** | | |
| Granite Rapids | descompressão 150 MB | 1,250 s | −0,7% | −1,5% | −2,7% | −2,8% | | |
| Zen 4 (3 rodadas) | `-6` / `-1` / descompressão | 6,34 / 2,54 / 1,106 s | +0,2 / 0,0 / +1,9% | | +2,5 / +2,1 / −2,7% | falhou | | |

Tamanho (Zen 3): padrão 375 KB, gcc-base-pgo 428 KB (+14%), clang-base-pgo
359 KB (−4%).

### zstd (Zen 5)

| métrica | padrão | gcc-v3 | gcc-v3-pgo | clang-v3 | clang-v3-pgo | znver2-pgo |
|---|---:|---:|---:|---:|---:|---:|
| `-1` compressão | 687 MB/s | +1,0% | **+4,7%** | **+3,3%** | **+7,1%** | **+6,6%** |
| `-1` descompressão | 1832 MB/s | −1,0% | −2,9% | −8,8% | −6,0% | −5,1% |
| `-3` compressão | 439 MB/s | +1,8% | +1,1% | +2,6% | +2,1% | +0,6% |
| `-3` descompressão | 1729 MB/s | −0,2% | −3,4% | −10,6% | −7,7% | −7,5% |
| `-9` compressão | 105,5 MB/s | −3,8% | −6,0% | **+5,0%** | +0,9% | −0,8% |
| `-9` descompressão | 1811 MB/s | −1,2% | −5,3% | −11,3% | −8,3% | −7,4% |
| `-19` compressão (16 MB) | 4,53 MB/s | +1,8% | **+10,2%** | **+9,5%** | **+6,6%** | **+5,3%** |
| `-19` descompressão | 1220 MB/s | +1,2% | −3,3% | −8,3% | −7,6% | −6,6% |

O `-19` varia ±15% entre rodadas; não confiar muito nele.

### openssl

**Pendente.** O job `openssl` do run 49054162680 (bateria completa: padrão,
gcc-v3, gcc-v3-pgo, clang-v3, clang-v3-pgo, clang-znver2-pgo; métricas
`openssl speed` de sha256, sha512, aes-256-gcm e chacha20-poly1305 em 16 KB e
64 B, mais rsa2048, ecdsap256/p384 e ed25519) ainda estava rodando às 05:02 UTC
de 13/12 (começou 02:01; o limite do job é 350 min). Quando terminar, o resumo
fica no fim do log do job:

```
gh api repos/danielbenevides-ops/NulaOS/actions/runs/49054162680/jobs
gh api repos/danielbenevides-ops/NulaOS/actions/jobs/<id do job openssl>/logs > openssl.log
python3 ci/resumo.py openssl.json openssl.log
```

Expectativa (não medido): o openssl já escolhe AES-NI/AVX2/SHA-NI em tempo de
execução e as partes quentes são assembly escrito à mão (perlasm), que nem o
`-march` nem o PGO tocam. O ganho, se aparecer, deve ficar no que é C puro
(ecdsa p384, parsing, handshake), e o veredito segue a mesma regra dos outros.

### Só build (sem bench de desempenho)

| pacote | CPU | padrão | clang-v3 (ThinLTO, `-O3`, v3) | testes |
|---|---|---|---|---|
| SDL2 2.32.10 | Zen 4 | 243 s, 8,5 MB | 199 s (−18%), 13,5 MB (+59%) | ok nos dois |
| pipewire 1.6.12 | Zen 5 | 372 s, 48,6 MB | 270 s (−27%), 48,5 MB | ok nos dois |
| mesa 26.2.8 | Granite Rapids | 1351 s, 194 MB | 1990 s (+47%), 224 MB (+15%) | ok nos dois (`meson test`, 41 s) |

(Os tamanhos do SDL2 e do pipewire contam também os `.a`; o filtro "só
executáveis e `.so`" entrou depois desses jobs.)

## Testes

| pacote | suíte | rodou em | resultado |
|---|---|---|---|
| bash | `make check` do template (~2 min) | padrão, gcc-v3-pgo, clang-v3-pgo, clang-znver2-pgo, gcc-base-pgo, clang-base-pgo | **passou em todas** |
| xz | `make check` | padrão, gcc-v3-pgo, clang-v3-pgo, gcc-base-pgo, clang-base-pgo | **passou em todas** |
| zstd | testes do template | padrão, gcc-v3-pgo, clang-v3-pgo, clang-znver2-pgo | **passou em todas** |
| SDL2, pipewire, mesa | testes do template | padrão, clang-v3 | **passou em todas** |
| openssl | `make test` | padrão e variantes PGO | pendente (job ainda rodando) |

Nenhuma variante que compilou falhou num teste. Todas as falhas foram de build
e já estão corrigidas no `perfil-c.sh` (seção abaixo).

## O que falhou e por quê

| run | pacote | variante | erro | correção |
|---|---|---|---|---|
| 1 e 2 | xz | clang-v3-pgo, clang-znver2-pgo | o build instrumentado não gravou nenhum `.profraw` (o sandbox Landlock do `xz` bloqueia a escrita), então o `use` não tinha perfil e o `configure` morreu ("C compiler cannot create executables") | build instrumentado sai com `--enable-sandbox=no`; o final mantém o sandbox (`b931524`) |
| 3 | bash | clang-v3, clang-v3-gen, clang-znver2-gen | `cc1: error: unrecognized argument to '-flto=' option: 'thin'`: o bash compila `mkbuiltins`/`mksignames` com `CC_FOR_BUILD` (gcc) mas com as mesmas `CFLAGS` | clang também em `CC_FOR_BUILD`/`BUILD_CC` (`b088ded`); run 4 passou |
| 5 | mesa | clang-v3 | `ld.lld: Unknown attribute kind (105) (Producer: 'LLVM22.1.8' Reader: 'LLVM 21.1.8')`: o template do mesa fixa LLVM 22 e o clang padrão do Void é o 21 | o perfil usa `clang${_llvmver}`/`lld${_llvmver}` quando o template fixa a versão (`219d8e9`); run 6 passou |
| 1 | zstd, xz | | sem falha de build, mas a primeira versão do script não imprimia o resumo no log (e o artefato não desce daqui) | resumo no log (`3bfd9a3`); números do zstd vêm do run 3 |
| 3 | xz | clang-znver2 | não mediu: a CPU (Xeon) não tem as instruções do Zen 2 | esperado |

## Veredito por pacote

Regra: **candidato** só se ganhar com clareza (>3%) no uso normal do pacote e
não falhar em nenhum teste.

| pacote | veredito | por quê |
|---|---|---|
| **bash** | **candidato** | +16 a +42% em todas as métricas, em 3 CPUs, com gcc-pgo ou clang-pgo; testes ok, saída igual. E o ganho é do PGO: sem `-march` dá o mesmo (`gcc-base-pgo`/`clang-base-pgo`), então serve até pra ISO genérica. |
| xz | não (por enquanto) | Comprimir fica 3 a 15% mais rápido, mas descomprimir (o uso de todo dia: pacotes, initramfs) fica 0,3 a 3% mais lento. Só valeria pra quem comprime muito. |
| zstd | **não** | Clang deixa a descompressão 5 a 11% mais lenta e o gcc-pgo 3 a 5% (o laço quente do zstd já é afinado à mão pro gcc). Descompressão é o que o sistema mais faz (pacotes, zram, btrfs). |
| openssl | pendente | Sem número ainda (job ainda rodando). Candidato só se passar de 3% em alguma métrica sem perder nas outras e sem falha no `make test`. |
| SDL2, pipewire | sem número de desempenho | Compilam com clang+ThinLTO e passam nos testes. Ganho, se houver, só medindo no PC dele. |
| mesa | sem número de desempenho | Compila com clang 22 + ThinLTO e passa nos testes, mas o build fica 47% mais lento e 15% maior. O ganho (se houver) é no compilador de shader e no driver: só mede na RX 580 dele, com jogo/`nula-bench`. |
| kernel | não tentado | O kernel ignora as `CFLAGS` do xbps-src: precisaria de `LLVM=1`, `CONFIG_LTO_CLANG_THIN` e `CONFIG_MZEN2`/`x86-64-v3` num template próprio, ~1,5 h por build no runner, e só dá pra medir no PC dele (Ryzen 5 4600G). Fica como próximo passo separado. |
| glibc | fica no gcc, não mexido | Não compila com clang de forma suportada. A opção que existe é o próprio glibc carregar libs otimizadas de `glibc-hwcaps/x86-64-v3/` (abaixo). |

## O que aprendemos

1. **`-march=x86-64-v3` sozinho não ajuda esses pacotes** (gcc-v3: −4 a +3%,
   quase tudo dentro do ruído). Eles já escolhem AVX2/BMI2 em tempo de execução
   onde importa (zstd, openssl) ou não têm laço vetorizável (bash, xz).
2. **Clang sem PGO não é melhor que gcc** pra C: empata ou perde (zstd −9 a −11%
   na descompressão, bash −7% em strings), com exceção do xz na compressão.
3. **PGO é o ganho de verdade**, e funciona tanto no gcc quanto no clang. No bash
   o gcc-pgo e o clang-pgo ficam a poucos % um do outro; o clang-pgo sai menor.
4. **znver2 não ganhou do x86-64-v3** (bash no Zen 5: empata em três métricas e
   perde em strings, +2% contra +21%). Pra um repo por CPU, v3 basta.
5. Por isso o "perfil Nula" pra C não deve ser "troca tudo pra clang": deve ser
   **PGO pacote a pacote, com o compilador que ganhar naquele pacote**, e só onde
   o bench mostra ganho.

## Como os vencedores poderiam chegar no NulaOS (proposta; nada disso foi feito)

A ISO continua genérica (x86-64 base) e nada aqui entra em `nula-iso/`.

1. **bash com PGO, sem `-march`** (o caso mais simples): como o ganho não depende
   de `-march`, dá pra empacotar o `bash` PGO **para x86-64 base** e ele roda em
   qualquer PC, inclusive direto na ISO genérica. Sugestão: um pacote `bash` com
   revisão própria (`_1nula`) num repositório do NulaOS (assinado com
   `xbps-rindex --sign`), com o perfil PGO (`.profdata`) guardado no repo pra o
   build ser reproduzível. Antes de pôr na ISO: medir no PC dele com scripts
   reais (o `xbps-src`, `./configure` de algum pacote, o boot com os scripts do
   runit) e rodar o `make check` lá.
2. **Bibliotecas x86-64-v3 sem trocar nada (glibc-hwcaps)**: o glibc do Void
   (2.41) já procura libs em `/usr/lib/glibc-hwcaps/x86-64-v3/` antes de
   `/usr/lib` quando a CPU suporta. Um subpacote tipo `liblzma-v3` que só instala
   `/usr/lib/glibc-hwcaps/x86-64-v3/liblzma.so.5` é ignorado em CPU antiga e usado
   sozinho em CPU nova. Zero risco de "instrução ilegal". Só vale pra `.so`, e
   só pra lib que ganhou (nenhuma ganhou com clareza ainda).
3. **Repo opcional x86-64-v3, instalado no primeiro boot só se a CPU aguenta**:
   um repo `nula-v3` que o primeiro boot só adiciona em `/etc/xbps.d/` se
   `/lib/ld-linux-x86-64.so.2 --help` disser `x86-64-v3 (supported, searched)`
   (ou `/proc/cpuinfo` tiver avx2, bmi2, fma, movbe). A ISO em si não muda. Com os
   números de hoje não compensa: o v3 não trouxe ganho medível em nenhum pacote;
   só faria sentido se o mesa ou o kernel mostrarem ganho no PC dele.
4. **Testar no PC (Ryzen 5 4600G, Zen 2 + RX 580)**: baixar os `.xbps` do
   artefato do run e rodar `ci/bench.py` lá (ele só precisa das raízes
   extraídas), mais SDL2, pipewire e mesa com o `nula-bench` (latência do áudio,
   FPS). É o único jeito de ter número de znver2, mesa e kernel.

## Runs

Todos do workflow `nula-perfil-c`, branch `nula-perfil-c`. O resumo de cada job
está no fim do log (`=== RESUMO-BUILD ===` / `=== RESUMO-BENCH ===`); `ci/resumo.py`
junta tudo num JSON.

| run | commit | pacotes | o que valeu |
|---|---|---|---|
| 49051353722 | `90f2a82` | zstd, xz | builds ok, xz PGO falhou (sandbox); sem resumo no log |
| 49052679063 | `3bfd9a3` | xz | padrão, gcc-v3, clang-v3 (3 rodadas); PGO ainda falhando |
| 49054162680 | `b931524` | zstd, xz, bash, openssl, SDL2, pipewire | zstd e xz completos; bash só gcc (clang falhou); SDL2, pipewire; openssl ainda rodando |
| 49055684107 | `b088ded` | bash | bateria completa (Zen 5) |
| 49055700483 | `b088ded` | mesa | padrão ok, clang-v3 falhou (LLVM 22 × 21) |
| 49058256455 | `219d8e9` | mesa | padrão e clang-v3 ok, testes ok |
| 49058309078 | `4a58115` | bash@base, xz@base | PGO sem `-march` (Zen 3) |
