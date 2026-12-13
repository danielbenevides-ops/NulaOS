# Perfil Nula pros pacotes em C (xbps-src)

O mesmo "compilador Nula" do Rust (`../README.md`), agora pros pacotes que ainda
são compilados de C/C++: Clang/LLVM, ThinLTO, `-O3`, `-march` e PGO, ligado por
um arquivo de configuração no void-packages. Sem o arquivo, nada muda.

Resultados e recomendação: `RESULTADOS.md`.

## Arquivos

- `perfil-c.sh`: o perfil. É lido pelo `setup_pkg` do xbps-src logo depois de ele
  escolher o compilador nativo, e troca o compilador e as flags só dos pacotes
  listados em `NULA_C_PACOTES`. Cross e bootstrap ficam no padrão.
- `aplicar.sh /caminho/void-packages`: copia o perfil pra `common/nula/` e põe uma
  linha (`source_file .../nula/perfil-c.sh`) no `setup_pkg`. Idempotente; não usa
  `git apply`, então não quebra quando o void-packages muda em volta.
- `ci/rodar-pacote.sh`: o que o workflow `nula-perfil-c` roda pra cada pacote
  (compila as variantes, treina o PGO, roda os testes do template, mede).
- `ci/treino.sh`: a carga de treino do PGO (dados diferentes dos do bench).
- `ci/bench.py`: o bench (variantes intercaladas na mesma máquina, mediana).
- `ci/resumo.py`: junta os resumos dos logs dos jobs num JSON.

## Configuração (`etc/nula-c.conf` no void-packages)

```
NULA_C=clang              # clang | gcc
NULA_C_NIVEL=x86-64-v3    # x86-64 | x86-64-v3 | znver2 ...
NULA_C_LTO=thin           # clang: thin | full | no   gcc: auto | no (no = só -march)
NULA_C_PGO=no             # no | gen | use
NULA_C_PGO_ARQ=/host/nula-pgo/bash-v3.profdata   # clang: .profdata; gcc: pasta dos .gcda
NULA_C_PACOTES="bash xz"
```

PGO na mão (o que o `ci/rodar-pacote.sh` automatiza):

1. `NULA_C_PGO=gen`, `./xbps-src pkg bash` → pacote instrumentado.
2. Extrai o `.xbps` numa pasta e roda a carga com
   `LLVM_PROFILE_FILE=/tmp/p/%m.profraw` (clang) ou com os `.gcda` indo pra
   `/tmp/nula-gcda` (gcc, caminho fixo no binário).
3. `llvm-profdata merge -o hostdir/nula-pgo/bash-v3.profdata /tmp/p/*.profraw`
   (ou copia `/tmp/nula-gcda` pra `hostdir/nula-pgo/gcc-bash-v3/`).
4. `NULA_C_PGO=use` com `NULA_C_PGO_ARQ` apontando pra `/host/nula-pgo/...`
   (dentro do chroot o hostdir é `/host`) e `./xbps-src -f pkg bash`.

## Rodar o workflow

Actions → nula-perfil-c → Run workflow, branch `nula-perfil-c`, ou:

```
gh api -X POST repos/danielbenevides-ops/NulaOS/actions/workflows/nula-perfil-c.yml/dispatches \
  -f ref=nula-perfil-c -f 'inputs[pacotes]=zstd xz bash openssl' -f 'inputs[reps]=7'
```

`zstd`, `xz`, `bash` e `openssl` rodam a bateria inteira (padrão, gcc-v3,
gcc-v3-pgo, clang-v3, clang-v3-pgo, clang-znver2-pgo). Qualquer outro pacote só
compila (padrão e clang-v3) e roda os testes. `pacote@base` mede o PGO sem
`-march` (x86-64 genérico). O resumo de cada job sai no fim do log
(`=== RESUMO-BUILD ===` / `=== RESUMO-BENCH ===`) e tudo, com os `.xbps`, no artefato.

## Pegadinhas que apareceram (e já estão tratadas no perfil)

- **bash**: compila as ferramentas de build (`mkbuiltins`) com `CC_FOR_BUILD`
  mas com as mesmas `CFLAGS`; o gcc não entende `-flto=thin`. O perfil põe o
  clang também em `CC_FOR_BUILD`/`BUILD_CC`.
- **xz**: o sandbox (Landlock) do `xz` não deixa o runtime do PGO gravar o
  perfil na saída. Só o build instrumentado sai com `--enable-sandbox=no`; o
  final mantém o sandbox.
- **zstd**: põe os `.o` numa pasta com hash das flags; o PGO do gcc casa perfil
  pelo caminho do objeto, então o perfil fixa `BUILD_DIR=obj/nula`.
- **mesa**: fixa `_llvmver` (LLVM 22) enquanto o `clang` padrão do Void é o 21;
  o bitcode do LTO do 22 não é lido pelo lld 21. O perfil usa
  `clang${_llvmver} lld${_llvmver} llvm${_llvmver}`.
- **Estáticos (`.a`)**: saem com `-ffat-lto-objects` (código de máquina + bitcode),
  senão o `strip` do xbps-src falha e quem linka com gcc não consegue usar.
