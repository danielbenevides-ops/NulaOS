# Melhorias do ranking aplicadas no código (11/12/2026)

Os itens 1, 2 e 4 do `RUST-MELHORIAS.md`, aplicados no xbps em Rust e no `nula-build`, medidos antes e depois.
Máquina de nuvem (4 núcleos Xeon 2,1 GHz, Ubuntu, rustc 1.97). No Ryzen 5 4600G os números mudam.
Teste ponta a ponta do xbps: **35/35 em todas as versões** (padrão, perfil Nula, perfil Nula + mimalloc, enxuto).

## 1. zstd no lugar do ruzstd: feito

- `xbps-query`, `xbps-checkvers` e `xbps-create` trocaram o `ruzstd` pelo crate `zstd` (libzstd). O install, o rindex e o dgraph já usavam.
- O `xbps-query` agora lê o pacote e o repodata **em fluxo**: não carrega o arquivo inteiro na memória e, no `-f`, para assim que acha o `files.plist`.
- O `xbps-create` comprime no nível 9, igual ao xbps em C (o ruzstd só tinha o nível mais rápido).

| medida | antes | depois |
|---|---:|---:|
| `xbps-query -f` num pacote de 74 MB | 244 ms, 100 MB de RAM | **7,4 ms, 12 MB** (33x) |
| só a troca do descompressor, sem o fluxo | 244 ms | 101 ms (2,4x) |
| `xbps-query -s` num repodata de 15 mil pacotes | 235 ms, 105 MB | 205 ms, 92 MB |
| pacote gerado pelo `xbps-create` (74 MB de arquivos) | 32,8 MB | **17,0 MB** (−48%) |
| tempo do `xbps-create` nesse pacote | 1,30 s | 1,44 s |
| `xbps-install` desse pacote | 545 ms | 425 ms |
| pacote `app` do teste (o C gera 688 B) | 983 B | 686 B |

No `-s` o ganho é pequeno porque quem pesa é ler o XML de 16 MB, não descomprimir.

## 4. build-std + panic immediate-abort: feito, como modo `--enxuto` do nula-build

- `nula-build --enxuto -- <args do cargo>`: recompila a std junto, `panic=immediate-abort`, `opt-level s`, LTO fat e strip.
- **Não precisa de nightly**: roda no rustc estável com `RUSTC_BOOTSTRAP=1`, só precisa do `rust-src` da mesma versão (o nula-build confere e avisa).
- Não combina com `--pgo`: binário quente vai de PGO, binário frio vai enxuto.
- No xbps-src: template com `nula_enxuto=yes` (patch `nula-perfil.patch` atualizado; testado fora do chroot com `teste-glue-enxuto.sh`).

| 16 ferramentas do xbps, sem símbolos | tamanho |
|---|---:|
| padrão do Cargo.toml | 32,2 MB |
| perfil Nula fixo | 27,4 MB |
| **enxuto** | **15,3 MB** (−44% sobre o perfil fixo) |

`xbps-query` 2,84 → 1,80 MB; `xbps-install` 1,44 → 0,75 MB. Tempo: `query -s` 205 → 217 ms, `install` 430 → 391 ms, `create` 1,24 → 1,31 s (empate ou perto disso).
Ressalva: com immediate-abort um panic vira abort sem mensagem, então só serve pra ferramenta já estável.

## 2. mimalloc: testado e deixado **desligado** por padrão

Ficou como feature opcional em 14 ferramentas (`cargo build --features mimalloc`). Medido no perfil Nula:

| medida | sem | com mimalloc |
|---|---:|---:|
| `xbps-query -s` (15 mil pacotes) | 205 ms, 92 MB | **144 ms** (1,42x), 118 MB |
| `xbps-install` do pacote de 74 MB | 430 ms, 112 MB | 545 ms, **260 MB** |
| `xbps-create` do pacote de 74 MB | 1,24 s, 108 MB | 1,13 s, **214 MB** |
| `xbps-query -l` (inicia e fecha) | 1,2 ms | 1,9 ms |

Só ajuda onde há muita alocação pequena (o XML do repodata). Nos caminhos de buffer grande a RAM mais que dobra, o que bate de frente com a meta de economizar recurso. Se um dia valer a pena, é só no `xbps-query`.

## O que mudou no repositório

- `xbps/src/`: as ferramentas mudadas, mais `xbps-create`, `xbps-checkvers`, `xbps-pkgdb` (o query depende dele) e as outras que ganharam a feature mimalloc. Estrutura igual à `reconstruction/` do NulaOS-src.
- `xbps/bin/`: os 16 binários agora são do perfil Nula fixo, sem símbolos (27 MB, antes 38 MB).
- `xbps/bench/`: `genrepo.py` (repodata falso de 15 mil pacotes), `bench.py` (mediana e pico de RAM) e `build2.sh` (compila as 16 num modo).
- `perfil/nula-build`: opção `--enxuto`. `perfil/xbps-src/nula-perfil.patch`: chave `nula_enxuto`.

## Próximos passos

- `xbps-install` ainda descomprime o pacote inteiro na memória (112 MB de RAM pra um pacote de 74 MB). Ler em fluxo, como o query agora faz, deve cortar isso bastante.
- O `xbps-query -s` gasta o tempo lendo XML; um parser de plist mais rápido é o próximo ganho ali.
- Conferir no Void: nome do pacote `rust-src` e se o `cargo auditable` passa os `-Z` do modo enxuto.
