# XBPS em Rust: as 5 ferramentas que faltavam, mais o teste ponta a ponta

Resumão: **as 16 ferramentas compilam** com `cargo build --release` (Rust stable 1.97), e o teste ponta a ponta (create → rindex → install → query → pkgdb → dgraph → remove → uhelper) passou **35/35 nas ferramentas em Rust**. O mesmo script rodando no **xbps em C oficial** (0.60.7, commit b8345365, compilado do GitHub) também deu **35/35**. Comparei as saídas passo a passo e elas são praticamente iguais. As diferenças estão listadas mais abaixo.

## O que tem nesta pasta

```
bin/                 os 16 binários release (a pasta é noexec, então copie pra outro lugar antes de rodar)
src/xbps-depgraph/   crate compartilhado NOVO (grafo de deps, versão dewey, pkgpattern_match, fulldeptree)
src/xbps-rindex/     \
src/xbps-dgraph/      |
src/xbps-uhelper/     |  as 5 que não compilavam (só o rust_faithful/, sem target/)
src/xbps-install/     |
src/xbps-uchroot/    /
src/xbps-query/      já compilava, mas funcionava errado; mexi (detalhes abaixo)
src/xbps-remove/     já compilava; corrigi um bug de symlink
test/xbps-e2e.sh     script do teste ponta a ponta
test/e2e-rust.out    saída do script com os binários Rust
test/e2e-c.out       saída do script com o xbps em C
test/logs-rust/      saída de cada comando, passo a passo (Rust)
test/logs-c/         idem (C)
```

Os crates usam dependência por caminho relativo (`../../xbps-depgraph`), e o xbps-query também aponta pra `../../xbps-pkgdb/rust_faithful`, que não mudou e por isso não está aqui. Pra compilar, coloque estas pastas no lugar delas em `reconstruction/` (mesma estrutura `xbps-X/rust_faithful`) e rode:

```
CARGO_TARGET_DIR=/algum/lugar/fora cargo build --release
```

## O que foi consertado

### xbps-rindex: compila, sim
- Os stubs de `printf` variádico em C (que não compilam em Rust stable) viraram funções de verdade com `fmt::Arguments`.
- O leitor e escritor do `<arch>-repodata` foi escrito em Rust puro (tar + zstd com `index.plist`, `index-meta.plist` e `stage.plist`), no mesmo formato do C. O xbps-query em C lê o repodata gerado pelo Rust sem reclamar.
- `index.rs` (o `-a`) e `remove_obsoletes.rs` (o `-r`) foram portados do C.
- A linha de comando agora aceita as mesmas opções do C.
- **Não testei** o modo de assinatura (`-s`/`-S`).

### xbps-dgraph: compila, sim
- Corrigi o stub de printf e movi o `graph.rs` pro crate compartilhado.
- Novo `src/c_compat.rs`, um port do `main.c` do C, com as opções `-C -c -d -f -g -h -M -m -R -r -V`:
  - grafo de metadados;
  - grafo da árvore completa de deps (`-f`);
  - modo repositório (`-R`);
  - geração do `xbps-dgraph.conf` (`-g`).
- Os subcomandos extras que já existiam (`resolve`, `install-order`, `dot`...) continuam funcionando. O main só cai neles se você chamar um desses subcomandos.
- Comparei com o C no mesmo rootdir: `app`, `-f app`, `liba`, `-m libb`, `'liba>=1.0'`, `-h`, sem argumentos, pacote inexistente e `-R` com repo. Deu **saída idêntica e o mesmo exit code**.

### xbps-uhelper: compila, sim
- Tinha uma função duplicada: um rabo de stub colado duas vezes. Removi a cópia.
- `cmpver` e `pkgmatch` agora ficam quietos e só respondem pelo exit code, igual ao C (`cmpver 1.0_1 1.0_2` → 255, `1.0_2 1.0_1` → 1, iguais → 0). Com `-v`, imprimem no stderr, também igual ao C.
- **Ainda falta:** os comandos que consultam o pkgdb (`version`, `real-version`) continuam stubs que não acham nada.

### xbps-install: compila, sim
- Não inclui mais arquivo de outro crate. O código de grafo e versão que ele puxava do dgraph foi para o crate novo **`xbps-depgraph`**, que install, dgraph, query e rindex usam.
- Linha de comando compatível com o C (`-r -R -C -c -y -n -f -D -v -d` etc.).
- Corrigi o parser do repodata. Repo local agora é lido no lugar, em vez de ser copiado pro cachedir.
- O registro no pkgdb agora sai no mesmo formato do C:
  - grava `repository`, `install-date`, `metafile-sha256` e `automatic-install` (só nas deps);
  - grava os scripts INSTALL/REMOVE como dados;
  - salva o `.<pkg>-files.plist`, que bate byte a byte com o que o C gera.
- As deps são instaladas antes de quem depende delas (ordem topológica). Os scripts INSTALL/REMOVE rodam com `pre`/`post`.
- A saída imita a do C:
  - lista "N packages will be installed", tamanho e espaço livre;
  - as fases `[*] Verifying / Collecting / Unpacking / Configuring`;
  - a linha final "0 downloaded, 3 installed, ...".

### xbps-uchroot: compila, sim
- O `linux_impl.rs` foi refeito com `clone`/`prctl` crus via libc.
- **Não testei rodando**: precisa de root ou de um binário setuid de verdade, e aqui não dá. Compila e mostra o uso, mas ninguém viu ele fazer chroot ainda.

### Crate novo: xbps-depgraph
Tem `graph.rs` (corrigi a direção das arestas, que estava invertida), `version.rs` (comparação dewey, `pkgpattern_match` e fnmatch) e `fulldeptree.rs` (port do `package_fulldeptree.c`, com proteção contra ciclo). `cargo test` passa 9/9.

### Ferramentas que já compilavam mas que precisei mexer
- **xbps-query**:
  - Compilava, mas não lia o repodata real (zstd+tar). Agora lê.
  - Aceita `--repository=URL` e os `repository=` do `xbps.d`.
  - Portei do C revdeps (`-X`), fulldeptree, órfãos (`-O`), `-p` com valor cru, `-S` com chaves ordenadas, `-f` em modo repo (lê o files.plist de dentro do .xbps), números "humanizados" e busca (`-s`) sem duplicar.
  - Comparei com o C em pkgdb e em modo repo: `-l -S -f -x -X -o -p -m -O -s --fulldeptree` deram **todos iguais**.
- **xbps-remove**: o symlink `/usr/lib/liba.so` ficava pra trás depois do remove porque ele comparava o alvo do link de um jeito ingênuo. Portei o `xbps_symlink_target` do C e agora ele some.

## O teste ponta a ponta

```
./test/xbps-e2e.sh <dir-dos-binarios> [dir-de-trabalho]
```

Precisa de root ou fakeroot, porque o install grava dono e permissão. Pra rodar contra o xbps em C:

```
LD_LIBRARY_PATH=<prefix>/lib ./test/xbps-e2e.sh <prefix>/bin
```

O script cria 3 pacotes minúsculos, onde app depende de liba e liba depende de libb, com binário, symlink, conf_file e texto. Depois roda tudo e marca cada passo como PASS ou FAIL.

| Passo | Rust | C |
|---|---|---|
| xbps-create libb, liba (dep libb>=0.5_1), app (dep liba>=1.0_1) | PASS | PASS |
| xbps-rindex -a gera x86_64-repodata (e rodar de novo não quebra) | PASS | PASS |
| xbps-query --repository -s lista os 3 do índice | PASS | PASS |
| xbps-install -r ROOT -R REPO -y app → instala os 3, exit 0 | PASS | PASS |
| arquivos, symlink e conteúdo extraídos certos; pkgdb-0.38.plist criado | PASS | PASS |
| xbps-query -l → `ii app-2.0_1 / ii liba-1.0_1 / ii libb-0.5_1` | PASS | PASS |
| xbps-query -f liba → 2 arquivos + `/usr/lib/liba.so -> /usr/lib/liba.so.1` | PASS | PASS |
| xbps-query -x app → `liba>=1.0_1`; -X liba → `app-2.0_1` | PASS | PASS |
| xbps-query -S app, -o /usr/bin/app | PASS | PASS |
| xbps-pkgdb -a numa instalação limpa → exit 0 | PASS | PASS |
| xbps-pkgdb -a com arquivo adulterado → `ERROR: liba: hash mismatch...`, exit 1 | PASS | PASS |
| xbps-dgraph app / -f app → grafo .dot | PASS | PASS |
| xbps-remove -y app apaga /usr/bin/app e mantém liba | PASS | PASS |
| xbps-remove -o remove os órfãos liba+libb; diretórios vazios somem | PASS | PASS |
| xbps-query -l vazio no fim | PASS | PASS |
| xbps-uhelper cmpver (5 casos), pkgmatch (2), getpkgname/version/revision | PASS | PASS |
| **Total** | **35/35** | **35/35** |

Também cruzei as ferramentas, Rust com C:
- `xbps-install` Rust instalando de um repo criado pelo C: ok.
- Depois, `xbps-pkgdb -a`, `xbps-query -l` e `xbps-remove` em C nesse root instalado pelo Rust: tudo ok, exit 0, e os arquivos sumiram.
- `xbps-query` C lendo o repodata do rindex Rust: ok.
- query e dgraph Rust lendo um pkgdb criado pelo C: saída idêntica.

## O que ainda é diferente do C

Coisas que vi comparando os logs:
1. **Tamanho do .xbps**: o xbps-create em Rust gera pacotes de ~984 bytes, contra 688 no C, porque o zstd em Rust puro (ruzstd) só tem o nível mais rápido. Os pacotes funcionam, mas `filename-size` e `filename-sha256` mudam.
2. **Espaço livre no disco**:
   - O C calcula `f_bfree*f_bsize` e mostra 237GB aqui.
   - O install em Rust copia esse jeito (237GB).
   - O remove em Rust mostra 53GB (`f_bavail`, o que dá pra usar de verdade).
   - É só cosmético, mas são dois jeitos diferentes.
3. **`xbps-query -x pacote-que-nao-existe`**: o Rust imprime "Package not found" e sai com 1. O C fica quieto e sai com 2.
4. **`xbps-dgraph -V`**: no Rust imprime a versão; no C cai no uso.
5. O cabeçalho do dgraph diz "XBPS: 0.60.7 API: 20250629 GIT: b8345365". Essa string está fixa no código pra bater com o C.

Coisas do xbps-install que ainda não existem:
- Só usa o primeiro `-R`.
- `-A`, `-U`, `-M`, `--staging`, `--reproducible` e `-ff` não estão implementados.
- Não baixa de repo remoto: só repo local. Não testei download nenhum, porque o espelho da Void está bloqueado aqui.
- O dry-run (`-n`) não sai no formato do C.
- Só tem o modo lista do resumo; o modo em colunas que o C usa no terminal não existe.
- No update, os arquivos obsoletos da versão antiga não são apagados.

## O que falta

- uhelper: implementar `version` e `real-version` (consultas ao pkgdb).
- uchroot: testar de verdade como root ou setuid.
- rindex: testar a assinatura (`-s`/`-S`).
- Os testes de lib do xbps-install (`cargo test`) já estavam quebrados antes de eu mexer (`set_s`/`set_u64`) e continuam quebrados. O binário funciona; o problema está só nos testes unitários.
- query e dgraph em modo repositório só entendem repo local (caminho), não URL http.
- As opções do install listadas acima.
