# NulaOS substitutos: findutils, diffutils, sed, grep, procps, bzip2 (+ rustls-libssl e brush)

Esta pasta avalia 8 projetos Rust que querem substituir peças em C do Void. Cada um foi compilado com o **perfil Nula** (`nula-rust/perfil/nula-env.sh`) e sem ele, passou pela suíte de testes do próprio projeto e teve a **saída comparada com o GNU/C** do Ubuntu 24.04 em entradas realistas. Também medi tamanho, RAM e velocidade. Tudo rodou numa VM de 4 vCPU (Xeon com AVX2), como root. Segui o mesmo padrão do `nula-rust/integra/`.

Resumo rápido, sem enfeitar:

| candidato | drop-in? | empacotado? | por quê |
|---|---|---|---|
| **libbzip2-rs** 0.2.7 | **sim** | ✅ `nula-bzip2-rs` (lib opt-in) | o `.bz2` sai **idêntico byte a byte** ao da libbz2 em C, com a mesma velocidade e RAM |
| **uutils grep** 0.2.0 | **quase** | ✅ `nula-grep` (opt-in, desligado por padrão) | saída igual em 59/60 casos, mas `-i/-v/-w/-o` ficaram 3 a 6× mais lentos |
| **uutils findutils** 0.11.0 | **quase** | ✅ `nula-findutils` (opt-in, desligado por padrão) | `find` 57/60 e `xargs` 23/26, mas o `-cnewer` dá resultado **errado em silêncio** |
| **uutils sed** 0.3.0 | **não** | ❌ | quebra sintaxe comum (`{s/a/b/}` sem `;`, `\b`, `\u`, backreference em `LC_ALL=C`) |
| **uutils diffutils** 0.6.0 | **não** | ❌ | não tem `-r`, `-w`, `-b`, `-i`, `-B`, `--label`, e **aborta sem memória** num diff de 100 MB |
| **uutils procps** 0.0.1 | **não** | ❌ | só tem `pwdx free w watch pmap`. **Não existe** `ps`, `pgrep`, `pkill`, `pidof` nem `top` |
| rustls-openssl-compat 0.2.2 | não (avaliação) | ❌ | faltam funções pro wpa_supplicant, pro wget e pro xbps-fetch em Rust; o curl 8.5 falha ao verificar o certificado |
| brush 0.5.0 | não pra `/bin/sh` | ❌ | 2698 de 3583 casos de compatibilidade passam; `wait $!` devolve 0 sempre; 2,8× mais lento que o bash num loop |

---

## O que tem aqui

```
substitutos/
├── README.md                   ← este arquivo
├── pacotes/                    ← os .xbps (x86_64), feitos com o xbps-create em Rust
│   ├── nula-bzip2-rs-0.2.7_1.x86_64.xbps
│   ├── nula-findutils-0.11.0_1.x86_64.xbps
│   └── nula-grep-0.2.0_1.x86_64.xbps
├── templates/                  ← templates xbps-src (build_style=cargo) + files/
├── teste-bz2/bzrt.c            ← programa C de ida-e-volta da API libbz2
├── scripts/                    ← build, testes, comparação de saída, benchmarks, empacotamento
│   ├── casos/*.tsv             ← os casos de comparação (comando por linha)
│   └── brush/t0*.sh            ← scripts de teste do brush
├── bench/                      ← saída crua: hyperfine (.json/.md/.txt), ram.tsv, tamanhos.tsv
│   ├── compat/*.tsv            ← resultado caso a caso GNU × Rust (IGUAL/DIFERENTE + detalhe)
│   ├── brush/  rustls/         ← avaliação dos dois "só avaliar"
│   └── bz2-*.txt               ← ida-e-volta, CLI e compatibilidade cruzada da libbz2
└── logs/                       ← logs de build e das suítes de teste
```

O código clonado e os `target/` ficaram em `/home/user/sub/`, fora da pasta compartilhada.

sha256 dos pacotes:
```
992bebd0eae3e766aa026ffe3a4601eecd94224714a418c4e8e4e77aa5c9bc63  nula-bzip2-rs-0.2.7_1.x86_64.xbps
86895308d08dc048364691d40b5adb65bd052b132a7bce602092e954601cb056  nula-findutils-0.11.0_1.x86_64.xbps
482e297bbf274cd14635ebd24b9fab53d2fb2ed4a298c43eaf9b996fda97f0d3  nula-grep-0.2.0_1.x86_64.xbps
```

## Versões (todas são a última tag publicada, conferi com `git ls-remote`)

| projeto | tag | commit | comparado com |
|---|---|---|---|
| uutils findutils | `0.11.0` | 2cb3adea | GNU findutils 4.9.0 |
| uutils diffutils | `v0.6.0` | 815ed7d8 | GNU diffutils 3.10 |
| uutils sed | `0.3.0` | 3b464d11 | GNU sed 4.9 |
| uutils grep | `0.2.0` | 2ff48db6 | GNU grep 3.11 |
| uutils procps | `0.0.1` | e809c19e | procps-ng 4.0.4 |
| libbzip2-rs | `v0.2.7` | 5e642927 | libbz2 1.0.8 |
| rustls-openssl-compat | `v/0.2.2` | 604e9d1d | OpenSSL 3.0.13 |
| brush | `brush-v0.5.0` | c10a4238 | bash 5.2 / dash |

Toolchain: rustc/cargo 1.97.0 stable.

---

## 1. Build: perfil Nula e baseline

`scripts/build_all.sh nula|base [projetos]`. O Nula faz `source nula-env.sh`; a baseline é `cargo build --release` puro, com o perfil que cada projeto define.

| projeto | Nula | baseline | tempo (Nula / base) |
|---|---|---|---|
| findutils | ✅ (depois do ajuste abaixo) | ✅ | 32s / 45s |
| diffutils | ✅ | ✅ | 21s / 13s |
| sed | ✅ | ✅ | 38s / 39s |
| grep | ✅ (depois do ajuste abaixo) | ✅ | 17s / 17s |
| procps | ✅ (depois de `cargo update -p time`) | ✅ | 12s / 19s |
| libbzip2-rs (`staticlib`) | ✅ | ✅ | 3s / 2s |
| rustls-openssl-compat | só baseline | ✅ | 55s |
| brush | só baseline | ✅ | 2m45s |

### ⚠️ Achado importante: o perfil Nula quebrava o link de crates com C dentro
O `findutils` e o `grep` usam o crate `onig`, que compila a **Oniguruma (em C)** pelo crate `cc`. O `cc` lê o `CFLAGS` do perfil, e esse `CFLAGS` tem `-flto=auto`. Com isso, o GCC gera objetos que só têm bitcode LTO (GIMPLE), sem código de máquina. Só que o Rust 1.9x linka com o **rust-lld**, que não entende GIMPLE. Resultado: `undefined symbol: onig_*` e o build falha (`logs/build-findutils-nula-SEM-ffat-lto-objects.log`).

**Correção:** adicionei **`-ffat-lto-objects`** no CFLAGS (está em `scripts/build_all.sh`). Assim o objeto leva o código de máquina junto e o LTO do lado C continua valendo. **Sugestão:** colocar isso direto no `nula-env.sh`, porque vai acontecer com qualquer crate `-sys` que compile C (onig, zstd-sys, libgit2-sys...). Eu não mexi no perfil, porque ele fica fora desta pasta.

### Outros ajustes de build
- **procps 0.0.1** não compila com Rust ≥1.80, por causa do `time 0.3.31` no Cargo.lock (erro E0282 conhecido). Resolvi com `cargo update -p time --precise 0.3.36`.
- **brush** fixa `channel = "1.100.0"` no `rust-toolchain.toml`. Compilei com `RUSTUP_TOOLCHAIN=stable` (1.97), e passou, porque o MSRV dele é 1.95.
- **libbzip2-rs**: o crate cdylib gera `libbz2_rs.so` **sem soname**. Fiz igual à zlib-rs: gerei uma `staticlib` (`cargo rustc --crate-type staticlib`) e linkei com `cc -shared` + version-script + `-soname,libbz2.so.1`.
- **panic=abort** não quebrou nada em nenhum projeto. findutils, diffutils, sed e libbzip2-rs já usam abort no upstream.

---

## 2. Testes (suíte de cada projeto, `scripts/testes.sh`, como root)

| projeto | passou | falhou | observação |
|---|---:|---:|---|
| findutils | 461 | 2 | os 2 falham porque rodam como root (`/etc/shadow` gravável, `chmod 000` ignorado). Rodando como `nobody` com um `test_data` dele, **os 2 passam** |
| diffutils | 287 | 0 | na 1ª rodada falharam 16, porque os testes gravam em `./target` relativo e eu usei outro `CARGO_TARGET_DIR`. Criei a pasta e rodei de novo: 0 falhas |
| sed | 730 | 0 | 2 ignorados pelo próprio projeto |
| grep | 107 | 0 | |
| procps | 32 | 0 | |
| libbzip2-rs (workspace) | 146 | 6 | precisa do submódulo `bzip2-testfiles`. Os 6 que falham são do **CLI** `bzip2` em Rust ("input file cannot be read", também efeito de root). Como `nobody`, **os 6 passam**. A lib passou 100% (77 + 6 + 3) |
| brush (compat vs bash) | 2698 | 24 | de 3583 casos: **860 o próprio upstream marca como "known to fail"** e 75 foram pulados. Várias das 24 falhas são porque falta o `hexdump` na VM (`bench/brush/compat-falhas.txt`) |

Ou seja: **a suíte do próprio projeto passa limpa em todos**. O problema não está nos testes, está na **compatibilidade com o GNU**, que é o que vem a seguir.

---

## 3. Comparação de saída com o GNU (`scripts/compara.sh` + `scripts/casos/*.tsv`)

Cada caso roda com o GNU e com o Rust, e eu comparo **stdout + código de saída** (as mensagens de erro em stderr não contam). Usei `LC_ALL=C` e também repeti grep e sed com `C.UTF-8`. Os dados foram texto pseudo-aleatório de 100 MB, o `/usr/include` concatenado (43 MB de C real), duas cópias do `/usr/include` com 5% dos arquivos editados e uma árvore pequena com symlink, arquivo vazio e nome com espaço. Os números abaixo **não contam** a linha do `--version`.

### find: 57/60 iguais · xargs: 23/26 iguais
A ordem do readdir saiu **igual** à do GNU, e funcionaram `-exec {} +`, `-execdir`, `-printf`, `-prune`, `-delete`, `-L/-H`, `-newermt`, `-perm`, `-size` e `-print0`. O que difere:
- **`-cnewer` compara o mtime do arquivo, não o ctime.** Dá resultado **errado sem avisar nada**. Num `touch -d 2019 a` com `ref` de 2020, o GNU acha o `a` e o Rust não.
- `-regextype` só aceita `emacs`, `grep`, `posix-basic` e `posix-extended`. O `posix-egrep` dá erro.
- `-ls` não escapa espaço no nome (`z w` em vez de `z\ w`).
- **`xargs -t` imprime `env -i VAR=... ` com o ambiente INTEIRO** antes do comando. Isso **vaza segredos** em log. O GNU imprime só o comando.
- `xargs --process-slot-var` e `xargs -o` não existem.

### grep: 59/60 (UTF-8) e 58/60 (C), mais 9/9 opções extras
Bateram com o GNU: `-r/-R`, `--include/--exclude/--exclude-dir/--exclude-from`, contexto `-A/-B/-C`, `-o`, `-b`, `-z`, `-Z`, `-P` com lookbehind e lookahead, backreference BRE/ERE, binário/`-a`/`-I`, `--color`, `-m`, `-T`, e até a **ordem** da saída do `-r`. O que difere:
- `grep -R` com symlink quebrado: o GNU sai com 2 (erro), o Rust sai com 0 e não avisa.
- Em `LC_ALL=C`, o `.` casa um caractere UTF-8 inteiro, quando devia casar 1 byte.

### sed: 58/68 (C) · 59/68 (UTF-8). **Não é drop-in.**
- `/x/{s/a/b/}` (fechar `}` **sem `;`**) dá erro "invalid substitute flag". O GNU aceita, e isso é **muito comum** em script.
- `\b` (limite de palavra) não casa.
- `\u`/`\l` na substituição (maiúscula na próxima letra) não funcionam (`\U`/`\L` funcionam).
- **Backreference no regex (`(.)\1`) dá erro em `LC_ALL=C`** ("not supported in byte mode"). Em UTF-8 funciona.
- O comando `v` dá **panic** (abort, código 134).
- `-z`: o `s/^/x/` só pega o 1º registro.
- `l` quebra a linha numa largura diferente da do GNU.
- `--posix` não desliga o `\+`, arquivo inexistente sai com 1 (o GNU sai com 2), e `--debug` tem outro formato.

### diff: 12/43 · cmp: 14/15. **diffutils não é drop-in.**
- **Não tem** `-r` (nem `-ru`/`-rq`/`-rN`), `-w`, `-b`, `-i`, `-B`, `-I`, `-y -W`, `--suppress-common-lines`, `-n`, `--label`, `--from-file`, `--strip-trailing-cr` nem `-a`.
- **Num arquivo de 100 MB (1,4 milhão de linhas) ele aborta** com "memory allocation of 7561548498600 bytes failed": é o algoritmo quadrático. Em 20 mil linhas a saída `-u` sai igual, mas leva **965 ms e usa 887 MB de RAM**. O GNU faz em 6 ms e 6 MB.
- Formato normal: escreve `6a6,6` onde o GNU escreve `6a6`.
- `cmp`: quase tudo igual, mas o `-n 5` em arquivos iguais nos 5 primeiros bytes sai com 1 ("EOF"), quando devia sair com 0.

### procps 0.0.1: só o `pwdx` é equivalente
| utilitário | situação |
|---|---|
| `ps`, `pgrep`, `pkill`, `pidof`, `top`, `vmstat`, `uptime`, `kill`, `sysctl`... | **não existem nesta tag** |
| `pwdx` | igual ✅ |
| `free` | só aceita `-w`. Não tem `-h/-m/-g/-t/-l/--si/-c/-s`. A coluna **"used" sai diferente** (3,3 GB contra 1,0 GB do procps-ng, que usa outra fórmula) |
| `pmap` | formato totalmente diferente (parece `/proc/PID/maps` cru), sem `-x` e sem a linha `total` |
| `w` | sem a linha de uptime/load, e com outro layout |
| `watch` | tem as opções principais. Não testei a interface de tela cheia |

### libbzip2-rs: igual ao C
- **Símbolos** (`nm -D`): exporta as **24 funções públicas** da libbz2 1.0.8. A libbz2 em C também exporta **11 internos** (`BZ2_blockSort`, `BZ2_crc32Table`, `BZ2_rNums`...) que a Rust não tem. Varri os **28** binários e libs do Ubuntu que linkam libbz2, e **nenhum** usa algum desses 11.
- A libbz2 em C **não usa versionamento de símbolo** (nem no Ubuntu nem no Void), então a Rust também não. O version-script só serve pra esconder os símbolos internos do Rust.
- **soname**: o Void aplica um patch que troca o soname pra **`libbz2.so.1`**. O Debian/Ubuntu usam `libbz2.so.1.0`. O pacote usa `libbz2.so.1` (o do Void) e põe os symlinks `.so.1` e `.so.1.0`.
- **Ida-e-volta**: o `teste-bz2/bzrt.c` usa a API em streaming, `BuffToBuff` e a API de arquivo (`BZ2_bzWriteOpen/ReadOpen`), num arquivo misto de 99 MB, nos níveis 9 e 1. Deu **OK** com a lib do sistema, a Rust baseline e a Rust Nula. **O `.bz2` saiu byte a byte idêntico** nas três (`bench/bz2-raw.txt`).
- **Cruzado** (`bench/bz2-cruzado.txt`): o `bzip2` CLI do sistema com a lib Rust comprime e o C descomprime, e o contrário também; o `bzip2 -t` passa. O `python3 bz2` com a lib Rust funciona, e o C lê o que ele gerou.
- Uma diferença pequena: `BZ2_bzlibVersion()` devolve `1.1.0-libbz2-rs-sys-0.2.7`, não `1.0.8, 13-Jul-2019`.

---

## 4. Benchmarks

`hyperfine -N` (sem shell), 2 aquecimentos, 10 rodadas, `LC_ALL=C`, dados no page cache. A máquina estava parada: a carga caiu de ~2,6 pro começo e o único trabalho em paralelo foram comandos leves (`nm`, alguns `curl`). Saída crua em `bench/<caso>.{json,md,txt}`.

### Tempo (ms, média ± desvio)

| caso | GNU/C | Rust base | Rust Nula | GNU ÷ Nula | base ÷ Nula |
|---|---:|---:|---:|---:|---:|
| `find /usr -name '*.so*'` | 89.7 ± 1.9 | 101.7 ± 2.4 | 101.9 ± 5.1 | 0.88x | 1.00x |
| `find /usr -type f -size +100k` | 142.3 ± 8.2 | 172.8 ± 2.4 | 172.5 ± 11.0 | 0.83x | 1.00x |
| `find /usr -newer ref` | 155.8 ± 4.5 | 315.3 ± 32.1 | 311.5 ± 34.2 | **0.50x** | 1.01x |
| `find inc1 -regex ...` | 4.6 ± 0.1 | 7.6 ± 0.2 | 7.1 ± 1.0 | 0.65x | 1.07x |
| `xargs -n 500 true` (13 mil args) | 49.3 ± 2.5 | 62.0 ± 2.0 | 65.7 ± 2.7 | 0.75x | 0.94x |
| `grep -c abcde` (100 MB) | 81.9 ± 7.2 | 18.5 ± 0.7 | 18.3 ± 0.4 | **4.48x** | 1.01x |
| `grep -Fc struct` (43 MB C) | 39.2 ± 1.1 | 10.4 ± 0.3 | 9.7 ± 0.6 | **4.03x** | 1.07x |
| `grep -rl NULA_ inc2` | 67.9 ± 42.4 ⚠️ | 21.5 ± 1.1 | 20.4 ± 0.5 | 3.32x | 1.05x |
| `grep -Ec '^#(define\|include) +[A-Z_]+'` | 73.6 ± 7.0 | 147.2 ± 13.3 | 156.5 ± 2.0 | 0.47x | 0.94x |
| `grep -ic define` | 46.6 ± 3.4 | 289.3 ± 14.1 | 283.3 ± 10.8 | **0.16x** | 1.02x |
| `grep -vc a` (100 MB) | 72.6 ± 7.4 | 334.4 ± 10.9 | 331.6 ± 16.7 | **0.22x** | 1.01x |
| `grep -wc void` | 39.5 ± 0.8 | 165.9 ± 9.8 | 145.1 ± 10.1 | 0.27x | 1.14x |
| `grep -oE '[0-9]{6}'` (100 MB) | 357.0 ± 19.4 | 1227.6 ± 62.9 | 1253.3 ± 61.1 | 0.28x | 0.98x |
| `sed 's/a/A/g'` (100 MB) | 805.2 ± 12.5 | 585.9 ± 32.5 | 549.2 ± 50.9 | 1.47x | 1.07x |
| `sed -E 's/(..) (..)/\2:\1/'` | 1493.8 ± 43.8 | 1015.7 ± 77.6 | 1022.3 ± 95.2 | 1.46x | 0.99x |
| `sed '/^0/d'` | 436.5 ± 20.5 | 188.5 ± 14.2 | 185.3 ± 17.2 | 2.36x | 1.02x |
| `sed -n '/^00/p'` | 143.6 ± 2.0 | 71.0 ± 4.5 | 72.3 ± 3.4 | 1.99x | 0.98x |
| `cmp` 100 MB iguais | 55.2 ± 1.9 | 76.8 ± 5.1 | 44.2 ± 0.9 | 1.25x | 1.74x ⚠️ |
| `cmp` 100 MB, diferença no início | 1.6 ± 0.3 | 2.1 ± 0.3 | 1.8 ± 0.2 | 0.88x | 1.17x |
| `diff -u` (20 mil linhas) | 5.7 ± 0.5 | 965.4 ± 70.8 | 982.4 ± 50.6 | **0.006x** | 0.98x |

Como ler isso, sem enfeitar:
- **grep**: na busca literal ele é **4× mais rápido**, porque usa o `memchr` com SIMD. Mas no `-i`, no `-v`, no `-w` e no `-o` ele fica **3 a 6× mais lento**, e no `-E` 2× mais lento. Em arquivo pequeno de script você não sente, mas num `grep -i` em log grande sente.
- **sed**: é **1,5 a 2,4× mais rápido** que o GNU nos casos que funcionam. Uma pena que a compatibilidade não acompanha.
- **find/xargs**: entre 12% e 50% **mais lentos**. O pior é o `-newer`, que faz `stat` extra.
- ⚠️ O `grep -r` do GNU teve desvio enorme (±42), então tem ruído aí. No `cmp` com arquivos iguais, a diferença base × Nula de 1,74× também parece ruído de page cache, não efeito do perfil.
- **Perfil Nula × baseline: de 0 a ±7%, tudo dentro do ruído**, menos o `grep -w` (+14%). Isso faz sentido: o findutils, o sed e o diffutils já usam LTO e abort no upstream. Pra esses, o único extra é o `x86-64-v3`.

### RAM (max RSS, 1 execução, `bench/ram.tsv`)
| utilitário | GNU/C | Rust Nula |
|---|---:|---:|
| find | 2,5–2,9 MB | 3,5–4,2 MB |
| xargs | 1,9 MB | 2,8 MB |
| grep (100 MB) | 2,1–2,3 MB | 3,3–3,4 MB |
| sed (100 MB) | 2,2 MB | **106 MB** (faz `mmap` do arquivo inteiro: é página de arquivo, não heap, mas aparece no RSS) |
| cmp | 1,8 MB | 2,7 MB |
| diff -u 20 mil linhas | 6,2 MB | **887 MB** |
| bzip2 -9 / -d (CLI, com a lib trocada) | 7,9 / 5,1 MB | 8,0 / 5,2 MB |

### Tamanho (`bench/tamanhos.tsv`, Rust com strip)
| binário | C (GNU) | Rust base | Rust Nula |
|---|---:|---:|---:|
| find | 204 KB | 3,4 MB | 3,4 MB |
| xargs | 64 KB | 727 KB | 733 KB |
| grep | 187 KB | 2,0 MB | 1,6 MB |
| sed | 113 KB | 2,8 MB | 2,8 MB |
| diffutils (diff+cmp) | 138 KB (só diff) | 2,0 MB | 2,0 MB |
| libbz2.so | 79 KB | 141 KB | 141 KB |

O Rust linka a std estaticamente, o C usa a libc compartilhada. Por isso cada binário Rust fica 10 a 17× maior. Um multicall (um binário só com find+xargs+grep+sed, como o uutils coreutils faz) dividiria esse custo.

### bzip2, 99 MB misto (média de 3, `bench/bz2-raw.txt`)
| nível | implementação | comprimir ms | descomprimir ms | `.bz2` |
|---|---|---:|---:|---|
| 9 | C (sistema) | 7167 | 4951 | 31.999.486 B |
| 9 | Rust base | 7340 | 4831 | idêntico |
| 9 | Rust Nula | 7284 | 4802 | idêntico |
| 1 | C (sistema) | 6402 | 2678 | 37.128.441 B |
| 1 | Rust base | 6135 | 2488 | idêntico |
| 1 | Rust Nula | 6101 | 2714 | idêntico |

O CLI `bzip2` com hyperfine deu a mesma coisa: comprimir 7,37 s (C) contra 7,06 s (Nula), e descomprimir 5,00 s contra 5,03 s. **É empate técnico, dentro do ruído.** A vantagem da Rust aqui é segurança de memória, não velocidade.

---

## 5. Como ficaram os pacotes (e por quê)

Os três seguem o padrão do `integra/`: o original em C **continua instalado** e nada é substituído à força. O `.xbps` foi montado com `scripts/fazer_xbps.sh`, que faz o mesmo que o `do_install` dos templates.

### `nula-bzip2-rs-0.2.7_1` (lib opt-in, igual à zlib-rs)
- Instala `/usr/lib/nula/bzip2-rs/libbz2.so.1.0.8` (com strip, 141 KB, SONAME `libbz2.so.1`) e os symlinks `libbz2.so.1` e `libbz2.so.1.0`.
- `bzip2-rs-run <programa>` roda um programa só com a lib Rust.
- Pra trocar **no sistema todo**: `ln -s /usr/share/nula-bzip2-rs/bzip2-rs.conf /etc/ld.so.conf.d/ && ldconfig`. Pra voltar, apaga o link e roda `ldconfig` de novo.
- **Sem `shlib-provides`, de propósito.** A lib não fica no caminho padrão do `ld.so`, então ela não pode "satisfazer" a dependência `libbz2.so.1` de outros pacotes. Se satisfizesse e alguém removesse o `bzip2`, os programas quebrariam. ⚠️ O `nula-zlib-rs` do `integra/` declara `shlib-provides libz.so.1` e tem esse mesmo risco. Vale revisar.

### `nula-grep-0.2.0_1` e `nula-findutils-0.11.0_1` (overlay, **desligados por padrão**)
- Os binários ficam em `/usr/lib/nula/grep/bin/grep` e `/usr/lib/nula/findutils/bin/{find,xargs}`. O `/etc/profile.d/nula-*.sh` só coloca essas pastas na frente do PATH se você ligar com `export NULA_GREP=1` ou `NULA_FINDUTILS=1` no `~/.profile`.
- **Por que desligado, se o `nula-uutils` vem ligado?** Porque os testes mostraram problemas que o coreutils não tinha: o `-cnewer` erra em silêncio, o `xargs -t` vaza o ambiente, o find é até 2× mais lento e o grep fica 3–6× mais lento no `-i/-v`. Dá pra usar e testar à vontade, mas eu não colocaria isso como padrão do sistema ainda.
- `depends` inclui `findutils`/`grep` (o GNU continua sendo o `/usr/bin`) e a glibc mínima (find/xargs pedem `GLIBC_2.39`, o grep pede `2.34`).

### Por que os outros não viraram pacote
- **sed**: script de sistema (xbps-src, runit, scripts de pacote) usa `{...}` sem `;`, `\b` e backreference com `LC_ALL=C` o tempo todo. Trocar isso quebraria o boot ou um build em silêncio.
- **diffutils**: sem `-r`, sem as opções de espaço em branco, e cai sem memória em arquivo grande.
- **procps**: só tem 5 ferramentas e só uma é equivalente.

### Templates xbps-src
`templates/<pacote>/template` + `files/`, com `build_style=cargo`. O perfil vem do patch do toolchain, igual ao `integra/`. O do bzip2 sobrescreve o `do_build` pra pedir `--crate-type staticlib`. O **`checksum=@CHECKSUM@`** está como TODO: a fonte veio por `git clone` na tag, então no Void é só rodar `xgensum -f srcpkgs/<pacote>`.

### Como instalar (Void/NulaOS, como root)
```sh
cd /caminho/pra/substitutos/pacotes
xbps-rindex -a *.xbps
xbps-install -R "$PWD" nula-bzip2-rs nula-grep nula-findutils

bzip2-rs-run bzip2 -t arquivo.bz2        # testa a lib Rust num programa só
echo 'export NULA_GREP=1' >> ~/.profile  # liga o grep Rust no próximo login
/usr/lib/nula/findutils/bin/find --version   # ou chama direto, sem ligar nada
```
> ⚠️ Mesmos avisos do `integra/`: use o xbps original do Void pra instalar (o `xbps-install` em Rust ainda não instala), e tudo foi compilado em **x86-64-v3** (precisa de AVX2). Pra CPU antiga: `NULA_NIVEL=x86-64-v2`.

---

## 6. Os dois "só avaliar"

### rustls-openssl-compat 0.2.2 (`libssl.so.3` em Rust): **ainda não serve pro NulaOS**
Análise completa em `bench/rustls/cobertura.txt`. Ele **substitui só a libssl**: a libcrypto do OpenSSL continua sendo necessária. Pelo `MATRIX.md` do upstream, são 167 funções implementadas, 60 stubs e 294 que faltam.
| programa | situação |
|---|---|
| **xbps em C** (libfetch) | as 26 funções que ele usa (depois de expandir as macros) estão **implementadas**, incluindo SNI via `SSL_ctrl`. Esse é o melhor caso. Não testei de verdade |
| **xbps-fetch em Rust do NulaOS** | usa 32 funções, e **faltam `SSL_read_ex`, `SSL_write_ex` e `SSL_get0_param`** (o crate `openssl` precisa delas), então não carrega |
| **wpa_supplicant** 2.10 | usa 73 funções: **faltam 18** (`SSL_export_keying_material`, `SSL_set_session_secret_cb`, `SSL_use_certificate_file`...) e **6 são stubs** (`SSL_get_client_random`, `SSL_SESSION_get_master_key`...). O EAP/WPA-Enterprise **não funciona** |
| **openssh** | **não usa libssl**, só libcrypto. Não se aplica |
| **sudo** | o Void compila com `--disable-log-server`, então a libssl não entra. E o NulaOS já usa o sudo-rs |
| wget 1.21 (teste real) | "undefined symbol: SSL_CTX_set1_param": nem inicia |
| curl 8.5 (teste real, servidor TLS local com CA própria) | falha com "X509_STORE has no cached certificates" / `UnknownIssuer`. Com a libssl do sistema dá HTTP 200. O upstream só garante o curl do Ubuntu 22.04 |

**A contrapartida:** o xbps-fetch **já é Rust**. Em vez de uma camada de compatibilidade com a ABI do OpenSSL, dá pra trocar o crate `openssl` pelo **`rustls`** direto (com `rustls-platform-verifier` ou `webpki-roots` pros certificados). Isso tira a libssl **e** a libcrypto do caminho de atualização do sistema, que é a parte mais sensível.

### brush 0.5.0 (shell compatível com bash): **NÃO trocar o `/bin/sh`**
- **Scripts reais** (`bench/brush/scripts-reais.txt`): `ldd`, `zgrep`, `zcat`, `zdiff`, `which`, `gunzip`, `/etc/profile`, `/etc/bash.bashrc` e as `functions` e o `rc.conf` do **void-runit** deram saída igual ao bash (no `ldd`, só o endereço do ASLR mudou). Os **61 scripts do void-runit** (1/2/3, core-services, shutdown.d, services) passam no `brush -n` (checagem de sintaxe), igual ao dash.
- **Meus 7 scripts de teste**: 6 iguais ao bash (expansões, arrays, `[[ =~ ]]`, heredoc, trap, `set -e`, getopts). O que falhou foi o de jobs: **`wait $!` devolve 0 mesmo quando o processo saiu com erro**, e `jobs -p` dentro de pipe sai vazio. Isso quebra script que roda coisa em paralelo e confere o resultado.
- **Suíte de compatibilidade do upstream**: 2698 de 3583 casos passam, **860 o próprio projeto marca como "sabemos que falha"** e 24 falharam aqui.
- **Desempenho** (`bench/brush/`):

| teste | dash | bash | brush |
|---|---:|---:|---:|
| `-c true` (startup) | 1.3 ms | 1.8 ms | 2.7 ms |
| loop de 200 mil `$((i+1))` | 163 ms | 469 ms | 1328 ms |
| 500 forks de `/bin/true` | 454 ms | 542 ms | 763 ms |
| max RSS | 1,9 MB | 3,3 MB | 7,0 MB |
| binário | 125 KB (dash) | 1,4 MB | 8,0 MB |

**Veredito:** o brush serve pra **experimentar como shell interativo** (`chsh` de um usuário de teste). Pra `/bin/sh`, não, por três motivos: o bug do `wait`, os 860 casos que o próprio projeto sabe que falham, e ele ser 3–8× mais lento que o dash, que é o `/bin/sh` do Void e é por onde passa todo o boot do runit.

---

## 7. O que NÃO testei / o que falta

- **Instalação num Void de verdade** (xbps-install, runit, glibc 2.41): o mirror do Void está bloqueado aqui. Abri os `.xbps` e conferi os arquivos, os modos, os symlinks e o `props.plist`, e rodei os binários extraídos.
- **xbps-src**: os templates não rodaram (não tem xbps-src aqui), e falta rodar o `xgensum`.
- **Suítes de conformidade do GNU** (os testsuites `gnu/` do findutils, grep e sed via `util/`): não rodei. Meus casos (~60 por utilitário) mostram o que é comum, não tudo.
- O `watch` do procps em modo tela cheia, o rustls com nginx, e o rustls-libssl com o xbps C de verdade (não tem xbps C compilado aqui).
- O brush e o rustls só foram compilados na baseline (não no perfil Nula), porque eram só avaliação.
- O CLI `bzip2` em Rust (`bzip2.rs`, vem junto na libbzip2-rs) passou nos testes, mas não empacotei porque não foi pedido. É um bom próximo candidato.

### A contrapartida: como chegar em "tudo Rust" nesses utilitários
1. **Contribuir upstream onde falta pouco.** No grep, o lento é o caminho de regex com `-i/-v/-w`: dá pra trocar a Oniguruma (C) pelo `regex`/`regex-automata` com prefiltro, que é o que faz o ripgrep voar. No find, é corrigir o `-cnewer` e o `xargs -t`. Os dois são PRs pequenos. Em vez de esperar, o NulaOS pode **carregar um patch** em `srcpkgs/nula-*/patches/`.
2. **sed**: o caminho mais curto é corrigir o parser (`}` sem `;`, `\b`, backreference em modo byte) e rodar a suíte do GNU sed até dar zero diferenças. Enquanto isso, o GNU sed continua sendo o `/bin/sed`.
3. **diff -r**: o **`difftastic`** e o **`similar`** (crate) já têm diff Myers/patience linear. Um `diff` próprio do NulaOS em cima do `similar`, só com `-u/-r/-N/-q/-w`, cobre o que xbps-src e `patch` usam, em memória linear.
4. **procps**: a tag 0.0.1 é de 2024 e só tem 5 ferramentas. Hoje o mais maduro pra `ps`/`top` em Rust é o **`bottom`/`procs`** (interativos). Pra `pgrep`/`pkill`/`pidof`, um multicall próprio em cima de `/proc` (crate `procfs`) é pouca coisa e dá pra testar contra o procps-ng com o mesmo `compara.sh` daqui.
5. **Multicall único** (`nula-base`: find+xargs+grep+sed+...) pra dividir os ~3 MB de std+clap entre todos. É o mesmo truque do coreutils.
