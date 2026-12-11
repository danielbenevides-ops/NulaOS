# Perfil de compilação Nula (o "compilador otimizado")

Ideia: não é um compilador novo do zero, é o rustc/LLVM com 3 camadas por cima,
tudo ligado por uma chave no `etc/conf` do xbps-src.

1. **Perfil fixo** (todo pacote): `-march`/`target-cpu=x86-64-v3`, e nos pacotes Rust
   `opt-level 3`, LTO fat, `codegen-units 1`, `panic=abort`.
2. **PGO**: o pacote compila instrumentado, roda uma carga de treino, e recompila
   usando o perfil de onde o código realmente passa.
3. **BOLT**: depois do PGO, reorganiza o binário pronto com dados de uma segunda
   rodada da carga (modo instrumentado, não precisa de `perf`).

## O que tem aqui

- `nula-env.sh`: as variáveis do perfil fixo, pra usar na mão (`source nula-env.sh; cargo build --release`).
- `nula-build/`: o driver em Rust. `nula-build --pgo "<carga>" [--bolt] [--bins a,b] -- <args do cargo build>`.
  A carga roda em `sh -c` com `$NULA_BIN` apontando pros binários. Ele acha o
  `llvm-profdata` certo sozinho (o do rustup) e avisa se a versão do LLVM não bate com a do rustc.
- `xbps-src/nula-perfil.patch`: patch no void-packages (6 arquivos, ~50 linhas):
  - `etc/defaults.conf`: chaves `XBPS_NULA`, `XBPS_NULA_NIVEL`, `XBPS_NULA_PGO`, `XBPS_NULA_BOLT`
  - `xbps-src`: passa essas chaves pra dentro do chroot
  - `common/build-profiles/x86_64.sh`: `-march` no nível escolhido pra C/C++
  - `common/build-helper/rust.sh`: perfil fixo pra todo pacote cargo
  - `common/build-style/cargo.sh`: se o template tiver `nula_pgo_carga` (PGO) ou `nula_enxuto=yes` (modo enxuto), o build passa pelo `nula-build`
  - `common/environment/build-style/cargo.sh`: puxa `nula-build` e `llvm` (e `llvm-bolt`) como hostmakedepends
- `nula-build --enxuto`: modo pra binário frio (build-std + panic immediate-abort + opt-level s + strip), no rustc estável. Nas 16 do xbps: −44% de tamanho. Detalhes em `../APLICADAS.md`.
- `xbps-src/srcpkgs/nula-build/template`: pacote do próprio driver.
- `xbps-src/exemplo-uutils-pgo.template`: as 2 linhas que um template precisa pra ganhar PGO/BOLT.
- `bench/`: números brutos (hyperfine) e o script que gerou.

## Como ligar no Void/NulaOS

```
cd void-packages
git apply /caminho/nula-perfil.patch
mkdir -p srcpkgs/nula-build/files && cp -r nula-build srcpkgs/nula-build/files/
cp -r /caminho/srcpkgs/nula-build/template srcpkgs/nula-build/
cat >> etc/conf <<'X'
XBPS_NULA=yes
XBPS_NULA_NIVEL=x86-64-v3
XBPS_NULA_PGO=yes
XBPS_NULA_BOLT=yes
X
./xbps-src pkg nula-build
./xbps-src pkg uutils
```

## Testado hoje (máquina de nuvem, Ubuntu, rustc 1.97 / LLVM 22, llvm-bolt 20)

Medido no `sort` do uutils 0.13.0, arquivo de 100 MB, treino num arquivo diferente de 30 MB.
Saída idêntica ao build padrão em todos os casos. Tempo de parede médio:

| caso | padrão | só x86-64-v3 | + PGO | + PGO + BOLT | GNU sort |
|---|---:|---:|---:|---:|---:|
| `sort` | 457 ms | 466 ms | 387 ms (**1,18x**) | 387 ms (**1,18x**) | 679 ms |
| `sort -n -k2` | 1409 ms | 1496 ms | 1377 ms | 1352 ms (1,04x) | **974 ms** |
| `sort -u -k3,3` | 1762 ms | 1774 ms | 1640 ms (1,07x) | 1575 ms (**1,12x**) | **737 ms** |

O que isso diz:
- **x86-64-v3 sozinho não ajudou** no sort (empate/ruído). O ganho real veio do PGO, e o BOLT soma em cima.
- O uutils perde feio pro GNU em `-n` e `-u -k`: isso é algoritmo, não compilador. Nesses casos o
  caminho é consertar o uutils (ou manter o GNU), PGO não cobre.
- Os números do zlib-rs e do resto do uutils estão em `../integra/README.md`.

## Testado também

- O patch rodou de verdade fora do chroot (`xbps-src/teste-glue.sh`): os arquivos do patch sozinhos levaram o `sort` por perfil fixo → PGO → BOLT e o binário saiu certo (log em `teste-glue.log`). O BOLT relatou 46% menos saltos tomados no código quente.
- `bash -n` em todos os arquivos alterados.

## Falta

- Rodar o patch num xbps-src de verdade (chroot do Void). O mirror do Void é bloqueado daqui.
- Conferir no Void se o pacote `rust` traz o runtime de profiling (`profiler_builtins`) e qual `llvm` bate com o rustc.
- Camada 4 (passes LLVM próprios) ainda não começou.
