# NulaOS integra: uutils + zlib-rs + sudo-rs

Esta pasta tem 3 projetos Rust maduros que já existem por aí, compilados com o **perfil Nula** (`perfil/nula-env.sh`), testados aqui numa VM Ubuntu 24.04 de 4 núcleos (Xeon com AVX2) e empacotados como `.xbps` com o **xbps-create em Rust do NulaOS**.

Resumo rápido: **os três compilaram, com o perfil e sem ele. Os testes passaram, com algumas ressalvas que explico abaixo, e os pacotes estão prontos.** O que não deu pra testar aqui foi instalar de verdade num Void.

---

## O que tem aqui

```
integra/
├── README.md                       ← este arquivo
├── pacotes/                        ← os .xbps (x86_64)
│   ├── nula-uutils-0.13.0_1.x86_64.xbps
│   ├── nula-zlib-rs-0.6.9_1.x86_64.xbps
│   └── nula-sudo-rs-0.2.16_1.x86_64.xbps
├── templates/                      ← templates xbps-src (build_style=cargo) + files/
│   ├── nula-uutils/
│   ├── nula-zlib-rs/
│   └── nula-sudo-rs/
├── teste-zlib/zrt.c                ← programa C de ida-e-volta (API zlib)
├── bench/                          ← saída crua do hyperfine (.txt/.json/.md) e do zrt
├── scripts/                        ← gerador de dados, scripts de benchmark e de teste
└── logs/                           ← logs de build e de teste
```

sha256 dos pacotes:

```
89a4cdafdae67055b94b8ae79c3246aed4a5cd027d7ef01ed3808421abc0dc7b  nula-uutils-0.13.0_1.x86_64.xbps
f8b88b346e863836e9ce308dbda6e3bb7cf0f505e52bd622d95ca71fabf3d6ae  nula-zlib-rs-0.6.9_1.x86_64.xbps
822bcbf2b1df0575b40c6b5137069d9681c89884f5b7527747d2d826ca31b2f6  nula-sudo-rs-0.2.16_1.x86_64.xbps
```

## Versões (última release de cada, via `git clone` na tag)

| projeto | tag | commit |
|---|---|---|
| uutils coreutils | `0.13.0` | 07b76df4 |
| zlib-rs | `v0.6.9` | a80e353a |
| sudo-rs | `v0.2.16` | 2213dbc7 |

Toolchain: rustc/cargo 1.97.0 (stable). Comparação feita contra o GNU coreutils 9.4, a zlib 1.3 e o sudo 1.9 do Ubuntu.

---

## 1. Build: com o perfil Nula e sem ele

Cada coisa foi compilada 2x, em `target/` separados:
- **Nula**: `source nula-env.sh` → LTO fat, codegen-units 1, panic=abort, opt-level 3, `target-cpu=x86-64-v3`
- **baseline**: `cargo build --release` puro, com o perfil que o próprio projeto define

| projeto | Nula | baseline | tempo (Nula / base) | tamanho (Nula / base) |
|---|---|---|---|---|
| uutils (`--features unix`, multicall, 107 utilitários) | ✅ | ✅ | 2m23s / 2m34s | 14,8 MB / 14,7 MB |
| zlib-rs (`libz-rs-sys-cdylib`, `--features gz`) | ✅ | ✅ | 4s / 4s | 488 KB / 509 KB |
| sudo-rs (`--features pam-login`: sudo, su, visudo) | ✅ | ✅ | 24s / 21s | sudo 981 KB / 888 KB |

**panic=abort quebrou alguma coisa? Não, em nenhum dos três.**
- **uutils**: o `[profile.release]` do upstream **já é** LTO fat + cgu=1 + panic=abort. Então a "baseline" aqui já é bem otimizada, e o único extra de verdade do perfil Nula é o `target-cpu=x86-64-v3`.
- **zlib-rs**: panic=abort é **obrigatório** (o próprio projeto exige, porque unwind atravessando a ABI C é UB). O perfil bate com isso.
- **sudo-rs**: ele usa `catch_unwind` em 2 lugares. Um é código só de teste. O outro é o callback de conversa do PAM, e serve só pra panic não atravessar o C. Com abort não tem unwind, então um panic ali vira abort do processo (falha fechada, que é o comportamento seguro). **Mantive panic=abort.** O upstream usa `opt-level="s"`; o perfil Nula troca pra 3, e o binário fica ~10% maior.

### Detalhe importante da zlib-rs
Um `cargo build` normal da cdylib gera `libz_rs.so` **sem soname e sem versionamento de símbolo**. Aí programas linkados contra a zlib (que pedem `deflate@ZLIB_1.2.0` etc.) não carregam direito. Por isso fiz do jeito que o README do upstream recomenda: gerei a staticlib e linkei com `cc -shared` + `--version-script=zlib.map` + `-soname,libz.so.1`. Resultado:
- soname `libz.so.1`, **69 símbolos versionados** (ZLIB_1.2.x)
- comparei com a `libz.so.1` do sistema: **mesmos símbolos e mesmas versões**, menos **`gzprintf`/`gzvprintf`**. Esses precisam de Rust nightly (`c_variadic`) e aqui só tem stable.
- conferi quanto isso pesa: dos **284** binários/libs do Ubuntu que usam libz, **0** chamam `gzprintf`. Ou seja, na prática quase não importa, mas fica anotado.

---

## 2. Testes

### uutils: suíte oficial (`cargo test --no-default-features --features "sort cat wc base64 sha256sum ls"`)
- **638 de 640 passaram** (2 ignorados pelo próprio projeto).
- As **2 falhas** foram `test_cat::test_write_fast_read_error` e `test_sort::test_spill_write_error_does_not_panic`. As duas fazem `chmod 000` e esperam erro, só que a VM roda tudo como **root**, e root ignora permissão. Rodei as duas de novo como usuário `nobody` e **as duas passaram**. Então isso é efeito do ambiente, não bug.
- Testes extras: `coreutils` lib 2/2, util_name 17/17, localização 5/5.
- A saída é **idêntica** à do GNU (sha256 da saída) em sort, wc -l, base64, sha256sum e cat no arquivo de 150 MB (`bench/saida-identica.txt`).

### zlib-rs: `teste-zlib/zrt.c`
Esse é um programa C que faz deflate (nível 6 e 9) e inflate **em streaming**, com blocos de 128 KiB, num arquivo misto de **~99 MB** (50 MB de texto + 3× o silesia-small + 4 MB de binário). Ele roda o **mesmo binário** com a libz do sistema e com a zlib-rs (via `LD_LIBRARY_PATH`), e também uma versão linkada direto na `.so` da zlib-rs.
- **ida-e-volta: OK em tudo**. O sha256 da entrada e das 8 saídas (sistema/base/Nula/link-direto × nível 6/9) é **igual**.
- **compatibilidade cruzada** (`scripts/pyzlib.py`):
  - python3 com a zlib do sistema descomprime o que a zlib-rs comprimiu ✅
  - python3 com `LD_PRELOAD` da zlib-rs (`ZLIB_RUNTIME_VERSION=1.3.0-zlib-rs-0.6.9`) descomprime o que a zlib do sistema comprimiu ✅, além de compress/decompress de 20 MB ✅ e wrapper gzip (wbits=31) lido pelo módulo `gzip` ✅
  - `git fsck --full`, `git add/commit/gc` com `LD_PRELOAD` da zlib-rs, depois `git fsck` com a zlib normal ✅

### sudo-rs
- `--version`: `sudo-rs 0.2.16`, `su-rs 0.2.16`, `visudo-rs 0.2.16` ✅
- **testes unitários**: 181 no total.
  - Como root, **178 passam e 3 falham**: `group_as_non_root`, `secure_open_is_predictable` e `test_secure_open_cookie_file`. Os 3 assumem que você **não** é root (tipo "abrir /etc/shadow tem que falhar").
  - Como `nobody`, esses 3 **passam**, mas outros 4 falham porque precisam trocar de uid (`could not restore to saved user id`) ou herdaram fd do shell.
  - Os dois grupos de falhas **não se sobrepõem**: **cada um dos 181 testes passou em pelo menos um dos dois contextos**. Num CI normal (usuário comum com sudo) devia dar 181/181.
- **teste funcional** (o binário do pacote, setuid, usando o PAM do Ubuntu):
  - root: `sudo -u nobody id` ✅
  - `su-rs nobody -c id` ✅
  - `nobody` tentando `sudo -n true` → **negado** ✅
  - `visudo -c` no sudoers do Ubuntu e no sudoers que vai no pacote ✅
  - **senha via PAM**: criei um usuário temporário e um `/etc/sudoers-rs` só pra ele, e testei num pseudo-terminal. Com a senha certa, `sudo id -u` dá `0` ✅. Com a senha errada, ele recusa depois de 3 tentativas ✅. Depois apaguei o usuário e o arquivo.
- **Bug que achei e corrigi no pacote**: se o `/etc/sudoers.d` não existir, o sudo-rs rejeita **o sudoers inteiro** por causa da linha `@includedir`, e você fica sem sudo. Como o xbps-create não grava diretório vazio no tar, coloquei um `LEIAME.txt` lá dentro (arquivo com ponto no nome, que o sudo ignora).

---

## 3. Benchmarks

Máquina: 4 vCPU Xeon (AVX2), dados no page cache, `LC_ALL=C`, `hyperfine -N --output=pipe`, 2 de aquecimento. Foram 5 rodadas pro sort e 10 pros outros. Rodei com a máquina parada (load ~1,5). Tudo cru está em `bench/`.

### uutils × GNU coreutils 9.4 (arquivo de texto de 150 MB)

| utilitário | GNU 9.4 (ms) | uutils baseline (ms) | uutils Nula (ms) | GNU ÷ base | GNU ÷ Nula | base ÷ Nula |
|---|---:|---:|---:|---:|---:|---:|
| sort | 834.4 ± 28.1 | 497.1 ± 21.7 | 496.8 ± 5.2 | 1.68x | 1.68x | 1.00x |
| wc -l | 19.3 ± 1.8 | 20.4 ± 2.1 | 18.8 ± 1.3 | 0.95x | 1.03x | 1.08x |
| base64 | 269.8 ± 13.3 | 223.7 ± 26.6 | 216.3 ± 14.0 | 1.21x | 1.25x | 1.03x |
| sha256sum | 103.4 ± 4.2 | 103.2 ± 1.8 | 103.6 ± 4.1 | 1.00x | 1.00x | 1.00x |
| cat | 73.0 ± 2.5 | 4.1 ± 0.3 | 4.1 ± 0.1 | 17.7x | 17.9x | 1.01x |

Como ler isso, sem enfeitar:
- **sort 1,7× e base64 1,2–1,25× mais rápidos que o GNU.** Esse ganho é real.
- **wc e sha256sum: empate.** Os dois já batem no limite de memória / instrução SHA.
- **cat 17×: esse número é enganoso.** O uutils usa `splice()`, que é zero-cópia e só move página do cache pro pipe. Em uso real, o ganho depende de quem lê do outro lado.
- **Perfil Nula vs baseline: de 0 a 8%, quase tudo dentro do ruído.** Isso faz sentido, porque o upstream já usa LTO fat/cgu1/abort, então a diferença é só o `x86-64-v3`. (Na primeira rodada, com saída pra `/dev/null`, a ordem foi a mesma.)

### zlib (sistema, 1.3) × zlib-rs 0.6.9, ~99 MB, média de 3 rodadas

| nível | implementação | comprimido (bytes) | razão | deflate ms | inflate ms | deflate vs sistema | inflate vs sistema | ida-e-volta |
|---|---|---:|---:|---:|---:|---:|---:|---|
| 6 | sistema | 43423514 | 0.4190 | 3734 | 432 | 1.00x | 1.00x | OK |
| 6 | zlib-rs baseline | 43614391 | 0.4208 | 1774 | 225 | 2.11x | 1.92x | OK |
| 6 | zlib-rs Nula | 43614391 | 0.4208 | 1680 | 240 | **2.22x** | 1.80x | OK |
| 6 | zlib-rs Nula (link direto) | 43614391 | 0.4208 | 1694 | 241 | 2.20x | 1.79x | OK |
| 9 | sistema | 43215983 | 0.4170 | 6306 | 382 | 1.00x | 1.00x | OK |
| 9 | zlib-rs baseline | 43248489 | 0.4173 | 3228 | 190 | 1.95x | **2.01x** | OK |
| 9 | zlib-rs Nula | 43248489 | 0.4173 | 3164 | 199 | 1.99x | 1.92x | OK |
| 9 | zlib-rs Nula (link direto) | 43248489 | 0.4173 | 3145 | 202 | 2.00x | 1.89x | OK |

- **A zlib-rs é ~2× mais rápida que a zlib do sistema**, tanto pra comprimir quanto pra descomprimir. O arquivo sai 0,4% maior no nível 6 e praticamente igual no 9.
- **Perfil Nula**: o deflate ficou 2–5% mais rápido e o inflate **5–7% mais lento** que a baseline. Isso acontece porque a zlib-rs já escolhe SIMD em tempo de execução, então o `x86-64-v3` quase não acrescenta nada e ainda mexe na geração de código do inflate.

### sudo (latência de `sudo -u nobody /bin/true`, 100 rodadas)
| sudo-rs baseline | sudo-rs Nula | sudo C do Ubuntu |
|---:|---:|---:|
| 3.5 ± 0.4 ms | 3.4 ± 0.5 ms | 4.9 ± 1.2 ms |

---

## 4. Como ficaram os pacotes (e por quê)

### `nula-uutils-0.13.0_1`
- Coloca `/usr/bin/coreutils` (o multicall, com strip) e cria **100 symlinks** em `/usr/lib/nula/uutils/bin/`.
- `/etc/profile.d/nula-uutils.sh` põe essa pasta **na frente do PATH**. Pra desligar sem desinstalar: `NULA_UUTILS=0`.
- **Sem symlink**:
  - `cp`, `mv`, `rm`: por causa do TOCTOU em aberto (o Ubuntu fez o mesmo em abr/2026). O multicall tem os três, então `coreutils cp ...` continua funcionando se você quiser.
  - `hostname`, `kill`, `more` e `uptime`: **decisão minha**. No Void esses vêm de outros pacotes (inetutils, util-linux, procps-ng), e eu não quis mudar o comportamento deles por baixo dos panos. Se quiser incluir, é só apagar da lista `_nula_skip` no template.
- Por que não usar `/usr/bin/ls` direto? Porque o GNU coreutils **continua instalado** (`depends="coreutils"`): é dele que vêm o cp/mv/rm. Botar arquivo em `/usr/bin` daria conflito de arquivo no xbps. Ficar na frente do PATH resolve sem conflito e dá pra desfazer na hora.
  - O lado ruim: scripts que chamam `/usr/bin/ls` com caminho absoluto continuam usando o GNU.
  - Uma saída melhor no futuro: separar o GNU coreutils num pacote `nula-gnu-fileops` só com cp/mv/rm, e aí o uutils passa a ocupar `/usr/bin` de verdade.

### `nula-zlib-rs-0.6.9_1` (opt-in, não troca a zlib do sistema sozinho)
- Coloca `/usr/lib/nula/zlib-rs/libz.so.1` e declara `shlib-provides libz.so.1`.
- Pra usar num programa só: `zlib-rs-run <programa> [args]`, que é um wrapper de `LD_LIBRARY_PATH`.
- Pra trocar **no sistema todo**: `ln -s /usr/share/nula-zlib-rs/zlib-rs.conf /etc/ld.so.conf.d/ && ldconfig`. Pra voltar, apaga o link e roda `ldconfig` de novo.
- Não substituí o pacote `zlib` à força por 2 motivos: a falta do `gzprintf` e porque não testei num Void real. Quando estiver confiante, dá pra mudar pra `replaces="zlib>=0"` instalando em `/usr/lib`.

### `nula-sudo-rs-0.2.16_1`
- Coloca `/usr/bin/sudo` (4755), `/usr/bin/visudo`, `/usr/bin/sudoedit → sudo`, **`/usr/bin/su-rs`** (4755), `/etc/pam.d/sudo` e `sudo-i` (no estilo do Void, com `system-auth`), `/etc/sudoers` (440, `%wheel` comentado, igual ao Void), `/etc/sudoers.d/LEIAME.txt` e as man pages.
- Usa `replaces="sudo>=0"`, então substitui o sudo em C.
- O `su` do sudo-rs vai como **`su-rs`**, porque o `/usr/bin/su` é do util-linux e não dá pra substituir sem brigar com ele. Atenção: é **um binário setuid a mais** no sistema. Se não for usar, dá pra tirar.
- Dependências: `glibc>=2.39`, `libgcc`, `pam-libs`.

### Templates xbps-src
Ficam em `templates/<pacote>/template`, com `build_style=cargo`, os `files/` e um comentário dizendo que **o perfil Nula vem do patch do toolchain** (nada de flags no template). Usei como base o `ripgrep`, o `sudo`, o `zlib` e o `common/build-style/cargo.sh` reais do void-packages.

⚠️ O `checksum=@CHECKSUM@` está como TODO: o proxy daqui bloqueou o download do tarball do GitHub (o código veio por `git clone` na tag). No Void, é só rodar `xgensum -f srcpkgs/<pacote>`.

---

## 5. Como o Dani instala

No Void/NulaOS, como root:

```sh
cd /caminho/pra/integra/pacotes
xbps-rindex -a *.xbps                    # cria o índice (x86_64-repodata) do repo local
xbps-install -R "$PWD" nula-uutils nula-zlib-rs nula-sudo-rs
# (repo local não precisa de assinatura)

# uutils passa a valer no próximo login (ou: . /etc/profile.d/nula-uutils.sh)
which ls          # → /usr/lib/nula/uutils/bin/ls

# zlib-rs, num programa só:
zlib-rs-run python3 -c 'import zlib; print(zlib.ZLIB_RUNTIME_VERSION)'

# sudo-rs: ANTES de fechar a sessão de root, confere o sudoers!
visudo -c
# libere o seu usuário: visudo  → descomente  %wheel ALL=(ALL:ALL) ALL
```

> ⚠️ **Importante:** o `xbps-rindex` e o `xbps-install` em Rust do NulaOS ainda não estão prontos pra isso. O `xbps-rindex` do outro worker indexou os 3 pacotes certinho, mas o `xbps-install` dele ainda não instala ("Package file not found"). Então usa o xbps original do Void pra instalar.

> ⚠️ **CPU:** tudo foi compilado com `x86-64-v3` (AVX2/FMA/BMI2), então **não roda em CPU sem AVX2** (pré-Haswell / pré-Zen). Pra essas, recompila com `NULA_NIVEL=x86-64-v2`.

---

## 6. O que NÃO deu pra testar aqui (e o que falta)

- **Instalação real num Void** (xbps-install + runit + PAM do Void). Aqui é Ubuntu, e o mirror do Void está bloqueado.
  - O que eu fiz no lugar: extraí os 3 `.xbps` numa raiz de teste e conferi os modos (setuid preservado), os symlinks, o `--version` e a zlib-rs carregando no python.
  - Os binários foram linkados contra a glibc 2.39 do Ubuntu, e o Void atual tem 2.41, então deve ser compatível. Mesmo assim, **o certo é recompilar no Void** usando os templates.
- **PAM do Void** (`system-auth`): o fluxo de senha só foi testado com o PAM do Ubuntu.
- **Pacotes construídos pelo xbps-src**: os templates foram escritos seguindo os reais, mas não foram rodados (não tem xbps-src aqui). Também falta gerar os checksums com `xgensum`.
- **`gzprintf`/`gzvprintf`** da zlib-rs: precisa de nightly.
- **Testes de conformidade do sudo-rs** (`test-framework`, que usa docker) e o suite completo do uutils (só rodei 6 utilitários, como combinado).

### A contrapartida: como fazer o perfil Nula render mais
Os números mostram que `x86-64-v3` + LTO sozinhos quase não mudam nada nesses projetos, porque eles **já vêm otimizados** e já detectam SIMD em tempo de execução. O próximo degrau pro "compilador otimizado" do NulaOS é otimização guiada por perfil de uso real:
1. **PGO** (`cargo-pgo`, ou `-Cprofile-generate` / `-Cprofile-use` direto no rustc): roda um treino (sort/base64/ls em arquivos típicos, deflate/inflate) e recompila. Em código com muito branch, tipo sort e inflate, é onde costuma aparecer ganho de dois dígitos. **Isso é uma hipótese: precisa medir.**
2. **BOLT** (`llvm-bolt`) depois do PGO, pra reorganizar o layout do binário. Ajuda principalmente o multicall do uutils, que é grande (14 MB).
3. Pra zlib-rs especificamente: compilar em `x86-64-v2` (ou sem `target-cpu`), já que ela escolhe SIMD em tempo de execução. Assim ela roda em mais máquinas sem perder velocidade, e o inflate até ficou melhor na baseline.

Dá pra encaixar os itens 1 e 2 como uma "camada 2" do `nula-env.sh`: um modo `NULA_PGO=1` que faz o build de treino, roda os benchmarks deste diretório como carga de treino e recompila.
