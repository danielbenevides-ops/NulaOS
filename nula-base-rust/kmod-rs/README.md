# kmod-rs: lsmod, modinfo, depmod e modprobe (só consulta) em Rust

Parte do kmod reescrita em Rust: o crate `nula-kmod` é um binário só, que vira `lsmod`, `modinfo`,
`depmod` ou `modprobe` conforme o nome com que é chamado. A saída é a mesma do C byte a byte:
stdout, stderr, código de saída e, no depmod, os arquivos `modules.*` gerados. Os testes rodam em
LC_ALL=C e C.UTF-8.

Licença: GPL-2.0-or-later, a mesma das ferramentas do kmod. A libkmod é LGPL-2.1-or-later; como o
binário junta as duas partes, vale a GPL.

O pacote segue o **kmod 34.2 do Void** (features `kmod34` e `sem-openssl`). Para comparar, foi
compilado um kmod 34.2 igual ao do Void (meson, `-Dopenssl=disabled`, zstd/xz/zlib ligados). O kmod
31 do Ubuntu 24.04, que é o desta máquina, continua testado com a feature padrão `kmod31-debug`.

O kmod está no caminho do boot, então o pacote é **opt-in**: nada substitui o /usr/bin/kmod nem os
links do sistema. Para usar, defina `NULA_KMOD=1`, que põe /usr/lib/nula/kmod/bin no PATH.

| pacote | substitui | como ligar | igual ao C 34.2 | igual ao C 31 |
|---|---|---|---|---|
| nula-kmod | lsmod, modinfo, depmod, modprobe (só os modos de consulta) | `NULA_KMOD=1` | lsmod 838/838; modinfo 4606/4606; depmod 536/536 (com os arquivos gerados); modprobe 2086/2086 | lsmod 638/638; modinfo 4114/4114; depmod 368/368; modprobe 1218/1218 |

Contra o kmod 34.2 (medicoes/medicoes.txt, núcleo 3, 100 execuções, pico de memória):

| ferramenta | tempo C → Rust | pico de RAM C → Rust | link no pacote |
|---|---|---|---|
| lsmod (150 / 1500 módulos) | 2,10 → 1,69 ms / 7,92 → 7,74 ms | 2300 → 2024 KB / 2560 → 2132 KB | sim |
| modinfo (arquivo / nome / 200 arquivos) | 5,63 → 5,58 / 2,41 → 2,41 / 30,8 → 31,9 ms (repetido: 31,0 → 30,3) | 7148 → 7092 / 3628 → 3516 / 7316 → 7268 KB | sim (empate) |
| depmod (árvore de 6470 / -n) | 1135 → 1097 ms / 1033 → 1025 ms | 93,5 → 59,0 MB / 60,8 → 59,0 MB | sim |
| modprobe (-c / -D / -n -v / -R) | 4,41 → 3,62 / 1,23 → 1,15 / 1,33 → 1,27 / 1,21 → 1,12 ms | 4536 → 4324 / 2444 → 2240 / 2528 → 2384 / 2720 → 2604 KB | sim |

O modinfo empata no tempo: conforme a rodada sai entre 0,97x e 1,03x, sempre dentro do desvio, e o
callgrind conta as mesmas instruções nos dois (quase tudo é a libzstd descompactando). É o caso
mais apertado; vale medir de novo no Void. Contra o kmod 31 do Ubuntu tudo ganha com folga (o
modprobe -c fica 5,6x mais rápido e o depmod 1,36x). O binário tem 269 KB (0.1.0_2; era 576 KB) e só liga na libc. O kmod
C do Void tem 202 KB e liga na libzstd, liblzma e libz.

Revisão 0.1.0_2 (13/12): compilado com o perfil enxuto (`../perfil/nula-enxuto.sh`: std recompilada
junto, panic=immediate-abort), com a std em opt 3 e o crate ainda em "s". O binário caiu de 577 KB pra
269 KB e o pico de RAM caiu de 100 a 250 KB em todos os cenários (ex.: lsmod 150 módulos 2056 -> 1860
KB, modprobe -c 4340 -> 4128 KB, modinfo por nome 3508 -> 3292 KB), com o mesmo tempo (rodadas
alternadas). Pra isso o index.rs ganhou duas funções #[inline(always)] (junta e linha): sem elas,
com a std recompilada, o modprobe -c fazia 11% mais instruções. Testes iguais à versão anterior.
Detalhes em `medicoes/medicoes.txt`, seção 13/12.

## O que vai pro kmod em C

O Rust repassa estes casos ao C com os mesmos argumentos. Por isso o pacote depende do kmod.

- Tudo que carrega ou descarrega módulo: `insmod`, `rmmod`, `modprobe MÓDULO` e `modprobe -r` sem
  `-n`. O Rust **nunca** chama init_module/delete_module.
- `-s` (syslog) e verbosidade alta, porque o C imprime endereços de memória nesses modos:
  `lsmod -s/-vv`, `modprobe -s/-vv`, `depmod -vv`.
- Qualquer chamada com `KMOD_LOG` no ambiente, pelo mesmo motivo.
- Qualquer outro nome de programa (`kmod`, `kmod list`, ...).

`-V` mostra a versão do kmod que o binário imita; o resto é igual.

## Coisas do C copiadas como são (pra saída ficar igual)

- Ordem das listas: a do hash da libkmod (hash_superfast) e o mergesort estável da glibc.
- `modprobe -c`: o texto do softdep copia do primeiro ao último `pre:` de uma vez, como o buffer do
  C. Quando pre e post se misturam, saem tokens post no meio, sem espaço antes de "post:".
- weakdep no modprobe.d (kmod 34): os espaços do começo ficam colados no primeiro nome, como no C.
- `MODPROBE_OPTIONS` é dividido com as mesmas regras do C (aspas, tokens vazios).
- `modprobe -n` não roda comandos install/remove, só mostra. `-r -n` segue holders, refcnt e
  softdeps, e tira `$CMDLINE_OPTS`, como o C.
- `modinfo`: signer com NUL no meio sai cortado no NUL; chave sem "=" tem valor vazio; no kmod 31,
  chave com mais de 15 letras ganha espaços (largura negativa do printf); no 34, não.
- `lsmod`: coresize inválido vira 0.
- Mensagens da libkmod: no 34, "libkmod: ERROR: função: ...". No 31 do Ubuntu, que foi compilado
  com ENABLE_DEBUG, "libkmod: ERROR ../libkmod/arquivo.c:LINHA função: ..." (feature `kmod31-debug`).
- Sem OpenSSL (Void): assinatura PKCS#7 mostra só `sig_id`, campos vazios e `sig_hashalgo: unknown`.
- Os casos em que o kmod C morre com SIGSEGV (índice .bin estragado, softdep circular no `-r`)
  ficam fora da conta. Com softdep circular o Rust também morre (estouro de pilha).

## Detalhes de desempenho

- **Compressão por dlopen.** libzstd, liblzma e libz só são abertas quando aparece um módulo
  comprimido, como o kmod 34 faz com a opção `dlopen` do meson. O lsmod e quase todo modprobe nunca
  carregam essas bibliotecas. O binário só liga na libc (o kmod do Void liga nas três sempre).
  Por isso o pacote depende de libzstd, liblzma e zlib pelo nome: o xbps não acha dependência de
  dlopen sozinho.
- **opt-level "s" só no crate** (Cargo.toml). Com opt-level 3 o `.text` tem 550 KB, e o kernel deixa
  residente quase tudo (mapeia 64 KB em volta de cada página de código tocada). Isso punha o pico de
  memória do modinfo acima do C. Com "s" o `.text` cai pra 460 KB e o tempo não piora.
- `#![no_main]` com `main` em C e libgcc_eh estático: menos memória no começo, sem mexer em sinais
  (como o C) e sem depender da libgcc_s.
- depmod: guarda só as chaves do modinfo que usa (alias, softdep, weakdep) e descompacta zstd direto
  no tamanho certo.
- modprobe -c: o despejo dos índices lê os nós direto do arquivo mapeado e junta a saída em blocos.
- lsmod guarda só os nomes dos módulos; stdout com buffer fixo de 16 KB.

## Pastas

- `nula-kmod/src/`: main.rs (escolhe pelo nome e repassa pro C), base.rs (log no formato do C, hash,
  ordenação, stdout), getopt.rs (igual ao getopt_long da glibc), file.rs (leitura de .ko, .ko.zst,
  .ko.xz e .ko.gz), dl.rs (dlopen das bibliotecas de compressão), elf.rs, sig.rs (assinaturas),
  index.rs (índices .bin), config.rs (modprobe.d), builtin.rs, ctx.rs (o "kmod_ctx"), lsmod.rs,
  modinfo.rs, depmod.rs, modprobe.rs.
- `testes/`: comparam com o C em namespaces (`unshare -m` + bind em /proc, /sys, /etc/modprobe.d).
  Nada é carregado: o modprobe.py confere antes de rodar que cada comando é só consulta.
- `pacote/`: template do xbps-src, `fazer_xbps.sh` (monta o .xbps sem xbps-src) e o perfil.
- `pacotes/`: o .xbps e o SHA256SUMS.
- `medicoes/medicoes.txt`: tempos e memória.

## Como rodar os testes (como root)

```
bash testes/preparar.sh          # uma vez: debs de módulos do Ubuntu, /tmp/raiz-teste, testes/rss.c
source ../perfil/nula-env.sh
# contra o kmod 31 do sistema (feature padrão kmod31-debug):
CARGO_TARGET_DIR=/tmp/km-target cargo build --release
python3 -I testes/lsmod.py 300       # /proc/modules e /sys/module falsos
python3 -I testes/modinfo.py 150     # -F, -0, -a/-d/-l/-p/-n, -k, -b, comprimidos, quebrados, assinaturas
python3 -I testes/depmod.py 150      # -b, -n, -a, -A, -e -F/-E, -o, -m; compara os arquivos byte a byte
python3 -I testes/modprobe.py 600    # -c, -D, -n -v, -R, -r -n, --show-*, configs falsas, -d/-S
# contra um kmod 34.2 compilado como o do Void (o repasse vai pra ele também):
NULA_KMOD_C=/caminho/kmod34 CARGO_TARGET_DIR=/tmp/km-target34t cargo build --release \
    --no-default-features --features kmod34,sem-openssl
KMOD_C=/caminho/kmod34 KMOD_R=/tmp/km-target34t/release/nula-kmod python3 -I testes/modinfo.py 200
# (idem lsmod.py 400, depmod.py 234, modprobe.py 1000)
KMOD_C=/caminho/kmod34 KMOD_R=binário-do-pacote python3 -I testes/medir.py   # núcleo 3 + memória
```
Variáveis: `KMOD_C` (kmod em C, padrão /usr/bin/kmod), `KMOD_R` (binário Rust), `KM_DIFS=arquivo`
(grava um resumo de cada diferença), `RUNS` e `KM_MED` no medir.py.

## Pacote

```
source ../perfil/nula-env.sh && source ../perfil/nula-enxuto.sh && export CARGO_PROFILE_RELEASE_OPT_LEVEL=3
CARGO_TARGET_DIR=/tmp/km-target-void cargo build --release --no-default-features --features kmod34,sem-openssl $NULA_ENXUTO_ARGS
bash pacote/fazer_xbps.sh /caminho/xbps-create /tmp/km-target-void/x86_64-unknown-linux-gnu/release/nula-kmod
```
(o perfil enxuto precisa do rust-src: `rustup component add rust-src`; no Void, pacote rust-src)
Instala /usr/lib/nula/kmod/bin/nula-kmod, os links das ferramentas ativadas e
/etc/profile.d/nula-kmod.sh (só age com `NULA_KMOD=1`).

## O que a sessão no Void de verdade deve conferir

- Os testes contra o kmod 34.2 do pacote do Void (`KMOD_C=/usr/bin/kmod`). Aqui a comparação foi com
  um 34.2 compilado com meson do mesmo jeito, mas o Void usa os CFLAGS dele.
- O /proc/modules e o /sys/module reais (`lsmod`, `modprobe -r -n`, `--show-depends` de módulos
  carregados) e a árvore real de módulos do Void, que vem em `.ko.zst` ou `.ko.gz` conforme o kernel.
- `depmod -a` e `depmod -A` na árvore real, com o search.conf do Void (/usr/lib/depmod.d) e os
  arquivos `modules.builtin.modinfo`, `modules.weakdep` e `modules.devname`.
- O repasse pro /usr/bin/kmod: `insmod`, `rmmod`, `modprobe MÓDULO`, `-s` e `-vv`. Faça isso numa
  máquina de teste, porque carrega módulo de verdade.
- Tempo e memória contra o kmod do Void (testes/medir.py), principalmente o modinfo, que empatou.
- Perfil enxuto (0.1.0_2): que o xbps-src compila com o `do_build` do template (rust-src e
  RUSTC_BOOTSTRAP=1), e medir de novo a RAM (menor de muitas rodadas) e o tempo do modprobe -c, que
  dependia de o compilador embutir o extend_from_slice (agora forçado com #[inline(always)]).
