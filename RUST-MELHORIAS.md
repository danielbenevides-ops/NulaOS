# NulaOS: 263 melhorias, do Rust ao kernel

Lista de 11/12/2026. Os itens 1 a 100 são da passagem pro Rust customizado; do 101 em diante vale qualquer parte do Linux no NulaOS (kernel, disco, rede, áudio, gráficos, jogos, energia, desktop), sem repetir o que já está no nula-tune, no nula-gamer e no nula-defensivo. Cada item tem componente, ganho com número e fonte, esforço e risco. "Medido aqui" = máquina de nuvem (4 núcleos Xeon 2,1 GHz, sem GPU, rustc 1.97); no Ryzen 5 4600G os números mudam.

Em cada bloco, os itens de ganho pequeno, só de conforto ou sem número forte ficam na seção "Ganhos pequenos". A primeira linha de cada item diz a categoria.

## Já feito (base, não conta na lista)

- 16 ferramentas do xbps em Rust (teste ponta a ponta 35/35)
- uutils: sort 1,68x mais rápido que o GNU, base64 1,25x, wc e sha256 empate
- zlib-rs: compressão ~2x mais rápida que a zlib do sistema
- sudo-rs empacotado
- PGO 1,18x e BOLT até 1,12x no sort

## 1 a 100: passagem pro Rust customizado

#### 1. Trocar o ruzstd pelo zstd rápido no xbps
**Categoria:** desempenho · **Componente:** xbps-install, xbps-query, xbps-rindex · **Esforço:** baixo · **Risco:** baixo

O xbps em Rust lê repodata e pacotes com o ruzstd, que é lento. Trocar pelo crate zstd (C) já, e depois pelo zstd em Rust da Trifecta quando sair do pré-lançamento.

**Ganho:** Descompressão 2,5x mais rápida: 60 MB em 84 ms (zstd C) contra 211 ms (ruzstd). O zstd em Rust da Trifecta fica uns 3% atrás do C.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97); [Trifecta: zstd em Rust](https://trifectatech.org/blog/announcing-zstandard-in-rust/)

**Nota:** É o maior ganho barato da lista: toda instalação e todo `xbps-install -S` passam por aqui.

#### 2. mimalloc como alocador das ferramentas de rajada
**Categoria:** desempenho · **Componente:** xbps, uutils (sort), nula-build, compilador · **Esforço:** baixo · **Risco:** médio

Ligar o mimalloc como #[global_allocator] pelo perfil Nula nos programas que alocam muito e terminam logo.

**Ganho:** Teste de alocação: 513→328 ms com 1 thread (1,56x) e 544→358 ms com 4 threads (1,52x). Custo: pico de RAM 23→70 MB com 4 threads.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97)

**Nota:** Não usar em daemon que fica ligado o dia todo: com devolução imediata de memória (MIMALLOC_PURGE_DELAY=0) a RAM volta a 32 MB, mas o ganho some (621 ms).

#### 3. Ficar na glibc: nunca usar o malloc do musl
**Categoria:** desempenho · **Componente:** base do sistema (variante do Void) · **Esforço:** baixo · **Risco:** baixo

O Void tem variante musl. Pro Nula, base glibc; se um dia for musl, mimalloc obrigatório.

**Ganho:** O mesmo programa no musl foi 2,2x mais lento com 1 thread (1112 ms) e 13,4x mais lento com 4 threads (7310 ms contra 544 ms).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97); [Engineered: musl allocator e desempenho](https://engineered.at/articles/default-musl-allocator-considered-harmful-to-performance)

**Nota:** É uma decisão, não código. Mas evita o pior tombo de desempenho da lista inteira.

#### 4. build-std + panic immediate-abort nos binários frios
**Categoria:** memória · **Componente:** ferramentas pequenas e raramente quentes · **Esforço:** médio · **Risco:** médio

Recompilar a std junto com o programa (nightly), com panic que aborta direto e opt-level s.

**Ganho:** fd 10.2: 3,98 MB → 2,51 MB (−37%), mesma velocidade (22 ms nos dois).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97)

**Nota:** Precisa de rustc nightly. Panic vira abort sem mensagem, então só serve pra ferramenta já estável.

#### 5. scx_lavd: escalonador de jogo em Rust + BPF
**Categoria:** jogo · **Componente:** kernel (sched_ext) + serviço runit · **Esforço:** baixo · **Risco:** médio

Escalonador do Steam Deck (Igalia/Valve), carregado em tempo de execução pelo sched_ext.

**Ganho:** Tomb Raider no Steam Deck: 896 J → 753 J (−16% de energia, 12,7 W → 10,7 W). FPS médio e 1% low iguais ou melhores que o EEVDF.

**Fonte:** [LPC 2024, slides do scx_lavd](https://lpc.events/event/18/contributions/1713/attachments/1425/3058/scx_lavd-lpc-mc-24.pdf); [Phoronix](https://phoronix.com/news/LAVD-Scheduler-Linux-Gaming)

**Nota:** Precisa de kernel 6.12+ com sched_ext. Os números são de um portátil; no 4600G + RX 580 tem que medir.

#### 6. Busca paralela no lugar de grep -r e find
**Categoria:** desempenho · **Componente:** scripts do sistema, terminal · **Esforço:** baixo · **Risco:** baixo

ripgrep e fd como padrão no Nula (e nos scripts do nula-*).

**Ganho:** rg 5,3x mais rápido que grep -r (565→107 ms) e fd 2,7x mais rápido que find (67→25 ms), em 31 mil arquivos (478 MB).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97)

**Nota:** Com 1 thread o fd empata com o find: o ganho é o paralelismo. No 4600G (12 threads) deve ser maior, mas não medi.

#### 7. LACT pra RX 580: undervolt, limite de potência e ventoinha
**Categoria:** jogo · **Componente:** lactd (daemon em Rust) · **Esforço:** baixo · **Risco:** médio

Daemon que controla a GPU AMD sem sessão gráfica. Desde a 0.8.1 edita a curva V/F do Polaris.

**Ganho:** Sem número público confiável pra RX 580. Ganho vem de menos watts e menos calor com o mesmo FPS; medir no sensor do amdgpu.

**Fonte:** [LACT no GitHub](https://github.com/ilya-zlobintsev/LACT); [GamingOnLinux: suporte a Polaris](https://www.gamingonlinux.com/2025/08/linux-gpu-configuration-and-monitoring-tool-lact-gets-expanded-support-for-older-amd-gpus)

**Nota:** Undervolt demais trava jogo. Começar com passos pequenos.

#### 8. nula-gamer: um daemon só pra modo jogo
**Categoria:** jogo · **Componente:** novo serviço Nula · **Esforço:** médio · **Risco:** baixo

Contrapartida concreta: daemon em Rust que detecta jogo (Steam, gamescope) e troca escalonador (lavd), perfil do LACT, governor e prioridades. Substitui gamemode (C) + ananicy.

**Ganho:** Os números vêm dos itens do lavd e do LACT. O ganho próprio é trocar tudo de uma vez e voltar pro modo econômico quando o jogo fecha.

**Fonte:** sem fonte própria: integração dos itens acima

**Nota:** Já existe a tarefa Perfil gamer e econômico. Este item é o desenho dela em Rust.

#### 9. PGO + BOLT em massa nos pacotes quentes
**Categoria:** compilador · **Componente:** xbps, uutils, zlib-rs, compositor · **Esforço:** médio · **Risco:** baixo

O motor (nula-build) já existe. Falta escrever carga de treino pros ~15 pacotes que mais rodam.

**Ganho:** Já medido no sort: 1,02x a 1,18x com PGO, até 1,12x somando BOLT. Ganho varia por pacote.

**Fonte:** medição anterior (perfil/bench)

**Nota:** Expansão do que já foi feito, não novidade. Carga de treino ruim pode deixar mais lento: medir cada pacote.

#### 10. opt-level s nos binários frios
**Categoria:** memória · **Componente:** tudo que não é caminho quente · **Esforço:** baixo · **Risco:** baixo

Perfil 'frio' no rustc estável: otimiza tamanho em vez de velocidade.

**Ganho:** fd: 3,70 → 2,87 MB (−22%), mesma velocidade. Em código pesado de CPU custa 13% (350→396 ms).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97)

**Nota:** Por isso só em binário frio. Funciona no rustc estável, sem nightly.

#### 11. std do Rust compartilhada (.so)
**Categoria:** memória · **Componente:** todos os binários Rust do sistema · **Esforço:** alto · **Risco:** alto

Compilar com prefer-dynamic: a std vira uma libstd.so só, em vez de uma cópia em cada binário.

**Ganho:** Binário de teste: 359 KB → 13 KB. A libstd.so tem 1,18 MB uma vez só, então compensa a partir de 4 binários. Com 100 binários, ~33 MB a menos no disco, e as páginas da std ficam compartilhadas na RAM.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97)

**Nota:** Perde a LTO com a std, e a ABI do Rust muda a cada versão: todo update do rustc reconstrói o sistema. O Nula controla a toolchain, então dá, mas é trabalho.

#### 12. libbz2 em Rust (libbz2-rs)
**Categoria:** desempenho · **Componente:** libbz2.so (tar, python, etc.) · **Esforço:** baixo · **Risco:** baixo

Mesmo esquema da zlib-rs: cdylib com a ABI da libbz2.

**Ganho:** Compressão 9,7% a 14,9% menos ciclos, descompressão 4,5% a 10% menos ciclos que o C.

**Fonte:** [Trifecta: bzip2 em Rust](https://trifectatech.org/blog/bzip2-crate-switches-from-c-to-rust/)

**Nota:** Ganho pequeno, mas é de graça e reaproveita o que já foi feito com a zlib-rs.

#### 13. rustls no lugar do OpenSSL nas ferramentas do sistema
**Categoria:** segurança · **Componente:** xbps-fetch, curl (backend rustls) · **Esforço:** médio · **Risco:** médio

TLS em Rust pras ferramentas que baixam coisa da internet.

**Ganho:** Memória por sessão TLS: 27 KB contra 59 KB (−54%). Handshake no servidor com latência ~2x menor.

**Fonte:** [jbp.io: memória rustls x OpenSSL (2019)](https://jbp.io/2019/07/02/rustls-vs-openssl-memory-usage/); [Prossimo: desempenho no servidor](https://www.memorysafety.org/blog/rustls-server-perf/)

**Nota:** No desktop o ganho de CPU é pequeno. O ganho real é tirar o OpenSSL do caminho de quem baixa pacote.

#### 14. Prioridade Rust em tudo que lê dado de fora
**Categoria:** segurança · **Componente:** rede, pacotes, imagens, fontes · **Esforço:** médio · **Risco:** baixo

Ordem da migração: primeiro os parsers que recebem dado não confiável.

**Ganho:** No Android: ~0,2 contra ~1000 vulnerabilidades de memória por milhão de linhas (mais de 1000x), rollback 4x menor e 25% menos tempo de revisão.

**Fonte:** [Google: Rust in Android (2025)](https://blog.google/security/rust-in-android-move-fast-fix-things/)

**Nota:** É a regra que ordena o resto da migração, não um pacote.

#### 15. ntpd-rs pra hora do sistema
**Categoria:** segurança · **Componente:** serviço de hora · **Esforço:** baixo · **Risco:** baixo

NTP em Rust com NTS (hora autenticada). Let's Encrypt usa em produção.

**Ganho:** Ganho de segurança; consumo parecido com chrony. Sem número de desempenho.

**Fonte:** [Let's Encrypt: ntpd-rs](https://letsencrypt.org/2024/06/24/ntpd-rs-deployment.html)

**Nota:** Pequeno, mas é um daemon de rede a menos em C.

#### 16. Imagens por glycin + png em Rust
**Categoria:** segurança · **Componente:** visualizador, miniaturas, apps GTK · **Esforço:** médio · **Risco:** médio

Loaders de imagem do GNOME em Rust, cada um isolado num sandbox; o crate png se diz o decodificador PNG mais rápido.

**Ganho:** Sem número no texto das fontes: medir antes de prometer velocidade. O ganho certo é o sandbox.

**Fonte:** [GNOME: glycin](https://blogs.gnome.org/sophieh/2025/06/13/making-gnomes-gdkpixbuf-image-loading-safer/); [Phoronix: png em Rust](https://phoronix.com/news/rust-png-image-faster)

**Nota:** Imagem é a porta de entrada clássica de exploit.

#### 17. Fontes com Skrifa (Fontations)
**Categoria:** segurança · **Componente:** renderização de texto nos apps Nula · **Esforço:** alto · **Risco:** médio

O Chrome trocou o FreeType pelo Skrifa em Rust.

**Ganho:** Só o fuzzing do FreeType custava ao Google 0,25 engenheiro; no Skrifa o fuzzer achou 39 bugs, nenhum crítico.

**Fonte:** [Chrome: memory safety for web fonts](https://developer.chrome.com/blog/memory-safety-fonts)

**Nota:** GTK e Qt ainda usam FreeType. Viável nos apps próprios do Nula (cosmic-text), difícil no sistema todo.

#### 18. Linker rápido pra reconstruir o sistema
**Categoria:** manutenção · **Componente:** xbps-src + perfil Nula · **Esforço:** baixo · **Risco:** baixo

rust-lld já é padrão desde o Rust 1.90; avaliar wild (linker em Rust) ou mold por cima.

**Ganho:** Com lld: link 7x mais rápido em rebuild incremental, build do zero 20% mais rápido (ripgrep).

**Fonte:** [Rust blog: lld no 1.90](https://blog.rust-lang.org/2025/09/01/rust-lld-on-1.90.0-stable); [wild](https://github.com/wild-linker/wild)

**Nota:** Não deixa o sistema mais rápido, deixa você mais rápido pra reconstruir com PGO.

#### 19. ICF no link (dobrar código idêntico)
**Categoria:** memória · **Componente:** todos os binários · **Esforço:** baixo · **Risco:** baixo

-Wl,--icf=all no lld junta funções iguais (muito comum com genéricos do Rust).

**Ganho:** fd: 3,70 → 3,63 MB (−1,9%), mesma velocidade.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97)

**Nota:** Pequeno, mas custa uma flag.

#### 20. Landlock: as ferramentas Nula se trancam sozinhas
**Categoria:** segurança · **Componente:** xbps, nula-* · **Esforço:** baixo · **Risco:** baixo

Com o crate landlock, cada programa limita o que pode abrir no disco, sem root.

**Ganho:** Ganho de segurança, custo perto de zero. Sem número de desempenho.

**Fonte:** [Kernel: Landlock](https://docs.kernel.org/security/landlock.html); [crate landlock](https://docs.rs/crate/landlock/0.4.4)

**Nota:** Precisa de kernel 5.13+. Começar pelo xbps-fetch.

#### 21. cargo-vet + regra de unsafe nos crates do Nula
**Categoria:** manutenção · **Componente:** todo código Rust do Nula · **Esforço:** médio · **Risco:** baixo

Auditar dependências (cargo-vet, auditorias abertas do Google e Mozilla) e proibir unsafe onde não precisa.

**Ganho:** Sem número: reduz risco de cadeia de suprimentos, que é o ponto fraco do Rust (muitos crates).

**Fonte:** [Mozilla cargo-vet](https://github.com/mozilla/cargo-vet); [Google: auditorias de crates](https://opensource.googleblog.com/2023/05/open-sourcing-our-rust-crate-audits.html?m=0)

**Nota:** Protege o ganho de segurança de todos os outros itens.

#### 22. system76-scheduler pra prioridade de áudio
**Categoria:** jogo · **Componente:** serviço de prioridades · **Esforço:** baixo · **Risco:** baixo

Daemon em Rust que dá prioridade a processos do PipeWire (áudio sem estalo) e ajusta prioridades.

**Ganho:** Ganho pequeno e incerto: os ajustes de CFS perderam sentido no EEVDF (kernel 6.6+), e com o lavd ativo ele sobra.

**Fonte:** [Phoronix: System76 Scheduler 2.0](https://www.phoronix.com/news/System76-Scheduler-2.0)

**Nota:** Vale só se o sched_ext não estiver disponível.

#### 23. Downloads e descompactação em paralelo no xbps
**Categoria:** desempenho · **Componente:** xbps-install · **Esforço:** médio · **Risco:** médio

Baixar e abrir vários pacotes ao mesmo tempo (async, talvez io_uring).

**Ganho:** Incerto: io_uring sozinho não é mais rápido que read/write comum. O ganho real é o paralelismo; medir num update grande.

**Fonte:** [users.rust-lang: io_uring pior que std em pool](https://users.rust-lang.org/t/help-understanding-why-io-uring-io-performs-worse-than-stdlib-in-a-thread-pool/97853)

**Nota:** Fazer depois da troca do zstd, que já dá ganho certo.

#### 24. nula-pgo-campo: perfil do seu uso real
**Categoria:** compilador · **Componente:** nula-build · **Esforço:** alto · **Risco:** médio

Contrapartida do compilador próprio: builds instrumentados opcionais gravam perfil no seu uso de verdade, o nula-build junta tudo e recompila.

**Ganho:** O PGO com carga sintética deu até 1,18x. Perfil real tende a acertar mais caminhos; quanto mais, só medindo.

**Fonte:** [Kernel: AutoFDO](https://www.kernel.org/doc/Documentation/dev-tools/autofdo.rst); [AMD Branch Sampling só a partir do Zen 3](https://lore.kernel.org/all/20211201010217.886919-1-eranian@google.com/)

**Nota:** O 4600G é Zen 2, sem amostragem de desvios, então AutoFDO por perf não serve; o caminho é instrumentado.

#### 25. jemalloc ou snmalloc nos daemons que ficam ligados
**Categoria:** memória · **Componente:** daemons Nula (nula-gamer, lactd, xbps em modo serviço) · **Esforço:** baixo · **Risco:** baixo

Pro que roda o dia todo, trocar o malloc da glibc por jemalloc ou snmalloc em vez do mimalloc.

**Ganho:** Mesmo teste do mimalloc: jemalloc 517→366 ms e snmalloc 517→368 ms com 4 threads (1,4x), com pico de RAM 27–30 MB. O mimalloc dá 339 ms mas sobe pra 66 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97)

**Nota:** Fecha o buraco do item do mimalloc: quase o mesmo ganho com menos da metade da RAM. Páginas grandes no mimalloc não mudaram nada (343 ms).

#### 26. Binários estáticos de verdade (crt-static) nos comandos chamados em laço
**Categoria:** desempenho · **Componente:** coreutils, scripts do boot, ganchos do xbps · **Esforço:** médio · **Risco:** médio

Linkar a glibc estática (-C target-feature=+crt-static) nos programas que scripts chamam milhares de vezes.

**Ganho:** Custo por execução: 1.252 µs estático contra 1.579 µs no padrão (−21%) e 1.866 µs com a std compartilhada (+18%). O /usr/bin/true do sistema dá 1.296 µs.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97)

**Nota:** Contraponto do item da std compartilhada: ela economiza disco mas deixa cada exec mais lenta. Usar .so só nos binários grandes e raros.

#### 27. Trocar daemons em Python por Rust
**Categoria:** memória · **Componente:** auto-cpufreq, ufw, ferramentas de energia e firewall · **Esforço:** médio · **Risco:** baixo

Todo serviço residente em Python vira Rust (system76-power, nula-gamer, regras nft direto).

**Ganho:** Python com os imports típicos de daemon (asyncio, json, logging, subprocess) parado: 20,2 MB de RAM. Rust parado: 2,1 MB (~10x menos).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97)

**Nota:** Num desktop com 3 ou 4 desses, são ~60 MB livres pro jogo.

#### 28. crabz no lugar do gzip
**Categoria:** desempenho · **Componente:** backup, logs, empacotamento · **Esforço:** baixo · **Risco:** baixo

Compressor gzip paralelo em Rust; gera .gz compatível.

**Ganho:** 67 MB de texto, nível 6: gzip 1.837 ms, crabz 259 ms com 4 threads (7,1x) e 914 ms com 1 thread (2x). Arquivo 0,5% maior.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97); [crabz no crates.io/docs.rs](https://docs.rs/crate/crabz/0.3.0)

**Nota:** Mesmo em 1 thread ganha, então não é só paralelismo.

#### 29. b3sum pra checar integridade
**Categoria:** desempenho · **Componente:** verificação de ISO, backup, cache de pacotes · **Esforço:** baixo · **Risco:** baixo

BLAKE3 no lugar do SHA-256 onde o formato for do Nula (não muda o que o xbps assina).

**Ganho:** Arquivo de 427 MB: sha256sum 363 ms, b3sum 93 ms (3,9x) e 128 ms com 1 thread (2,8x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97); [BLAKE3](https://github.com/BLAKE3-team/BLAKE3)

**Nota:** No 4600G, com AVX2 e 12 threads, a diferença cresce.

#### 30. sd no lugar do sed nos scripts do sistema
**Categoria:** desempenho · **Componente:** nula-build, scripts de config · **Esforço:** baixo · **Risco:** baixo

Substituição de texto em Rust com regex sem escapes do sed.

**Ganho:** 67 MB: troca literal sed 400 ms × sd 105 ms (3,8x); com regex e grupos sed 1.936 ms × sd 311 ms (6,2x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97); [sd no GitHub](https://github.com/chmln/sd)

**Nota:** Custo: o sd lê o arquivo todo na RAM (197 MB de pico nesse teste).

#### 31. jaq no lugar do jq
**Categoria:** desempenho · **Componente:** scripts que leem JSON (repodata, APIs) · **Esforço:** baixo · **Risco:** baixo

Clone do jq em Rust.

**Ganho:** JSON de 37 MB: soma 1.559→912 ms (1,7x), group_by 2.879→1.258 ms (2,3x), filtro 1.329→1.093 ms (1,2x). Pico de RAM ~18% maior.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97); [jaq: 20 de 31 benchmarks](https://github.com/01mf02/jaq)

#### 32. Typst pros relatórios e manuais
**Categoria:** manutenção · **Componente:** documentação do Nula, relatórios do IFTO · **Esforço:** baixo · **Risco:** baixo

Compositor de documentos em Rust no lugar do LaTeX.

**Ganho:** Documento de 4 páginas: Typst 0,36 s × XeLaTeX 9,65 s (27x).

**Fonte:** [slhck: Typst vs XeLaTeX](https://slhck.info/software/2025/10/25/typst-pdf-generation-xelatex-alternative.html)

**Nota:** Também é muito menor que uma instalação TeX Live.

#### 33. cargo-auditable em todo binário
**Categoria:** segurança · **Componente:** perfil Nula · **Esforço:** baixo · **Risco:** baixo

Embute a lista de dependências no binário pra auditar CVE depois.

**Ganho:** Menos de 4 kB por binário mesmo com 400+ dependências. O Void já usa.

**Fonte:** [README do cargo-auditable](https://raw.githubusercontent.com/rust-secure-code/cargo-auditable/master/README.md)

**Nota:** Permite um nula-audit que diz quais binários têm crate vulnerável.

#### 34. seccompiler: filtro de syscalls nas ferramentas Nula
**Categoria:** segurança · **Componente:** xbps, nula-gamer, parsers · **Esforço:** médio · **Risco:** médio

Filtros seccomp escritos em JSON e compilados pra BPF, vindos do Firecracker.

**Ganho:** Limita o que um bug pode fazer, somado ao Landlock.

**Fonte:** [Firecracker: seccompiler](https://cocalc.com/github/aos/firecracker/blob/main/docs/seccompiler.md)

#### 35. Kani nos trechos unsafe críticos
**Categoria:** segurança · **Componente:** alocador, parsers · **Esforço:** alto · **Risco:** baixo

Verificação formal de funções unsafe.

**Ganho:** A std tem ~7,5 mil funções unsafe; 57 falhas de soundness e 20 CVEs em 3 anos.

**Fonte:** [AWS: Verify the Rust std](https://aws.amazon.com/blogs/opensource/verify-the-safety-of-the-rust-standard-library)

#### 36. Sequoia no lugar do GnuPG
**Categoria:** segurança · **Componente:** verificação de assinaturas, git · **Esforço:** médio · **Risco:** baixo

sqv e gpg-sq em Rust.

**Ganho:** O APT 3.0 do Debian já usa sqv; a suíte do dgit ficou quase 2x mais rápida.

**Fonte:** [LWN: APT 3.0](https://lwn.net/Articles/1017315)

#### 37. COSMIC como desktop completo
**Categoria:** memória · **Componente:** sessão gráfica · **Esforço:** médio · **Risco:** médio

Desktop inteiro em Rust (System76), Epoch 1 desde dezembro de 2025.

**Ganho:** RAM ociosa num teste: COSMIC ~880 MB × GNOME ~1,35 GB × Plasma ~1,15 GB.

**Fonte:** [LWN: COSMIC Epoch 1](https://lwn.net/Articles/1050268/); [botmonster: um mês de COSMIC](https://botmonster.com/self-hosting/cosmic-desktop-1-0-daily-driving-system76-rust-de/)

**Nota:** O niri sozinho gasta menos; COSMIC vale se quiser desktop pronto.

#### 38. Jay como compositor pra jogo
**Categoria:** jogo · **Componente:** sessão gráfica · **Esforço:** médio · **Risco:** médio

Compositor Wayland em Rust com tearing liberado pra jogo.

**Ganho:** Latência de entrada declarada de até 1,5 ms.

**Fonte:** [Jay: features](https://mahkoh.github.io/jay/book/features.html)

**Nota:** Alternativa ao niri só pra sessão de jogo.

#### 39. VRR sob demanda no niri
**Categoria:** jogo · **Componente:** niri · **Esforço:** baixo · **Risco:** baixo

Regra que liga VRR só na janela do jogo.

**Ganho:** FreeSync no jogo sem piscar o resto da tela.

**Fonte:** [niri: Window Rules](https://github.com/niri-wm/niri/wiki/Configuration:-Window-Rules)

**Nota:** Precisa de monitor com FreeSync.

#### 40. wl-screenrec pra gravar jogo
**Categoria:** jogo · **Componente:** gravação de tela · **Esforço:** baixo · **Risco:** baixo

Gravador Wayland que codifica na GPU.

**Ganho:** 4K60: ~2,5% de CPU × ~500% do wf-recorder (75% com VAAPI).

**Fonte:** [README do wl-screenrec](https://docs.rs/crate/wl-screenrec/0.1.7/source/README.md)

**Nota:** A RX 580 tem VCE pra H.264/HEVC.

#### 41. DeepFilterNet pra microfone
**Categoria:** jogo · **Componente:** PipeWire · **Esforço:** baixo · **Risco:** baixo

Supressão de ruído em tempo real.

**Ganho:** RTF 0,19 em 1 núcleo de notebook (usa ~1/5 de um núcleo).

**Fonte:** [arXiv: DeepFilterNet](https://arxiv.org/abs/2305.08227v1)

#### 42. Ludusavi pra backup de saves
**Categoria:** jogo · **Componente:** jogos · **Esforço:** baixo · **Risco:** baixo

Backup de saves de jogos.

**Ganho:** Scan 10 s × 2 min e backup 4,5 s × 4 min 16 s contra GameSave Manager.

**Fonte:** [README do Ludusavi](https://docs.rs/crate/ludusavi/latest/source/README.md)

#### 43. ncspot no lugar do Spotify oficial
**Categoria:** memória · **Componente:** música · **Esforço:** baixo · **Risco:** baixo

Cliente Spotify de terminal.

**Ganho:** 46 MiB × 1.000 MiB do cliente oficial.

**Fonte:** [README do ncspot](https://docs.rs/crate/ncspot/0.13.0/source/README.md)

**Nota:** Libera ~1 GB pro jogo.

#### 44. fclones pra achar duplicados
**Categoria:** desempenho · **Componente:** limpeza · **Esforço:** baixo · **Risco:** baixo

Busca de arquivos duplicados.

**Ganho:** 34,6 s × 5 min 46 s do fdupes (SSD).

**Fonte:** [fclones](https://github.com/pkolaczk/fclones)

#### 45. gitoxide pras operações de git do sistema
**Categoria:** desempenho · **Componente:** nula-build, xbps-src · **Esforço:** médio · **Risco:** médio

Git em Rust.

**Ganho:** Checkout do kernel: 874 ms × 1,58 s.

**Fonte:** [gitoxide #349](https://github.com/Byron/gitoxide/discussions/349)

#### 46. Zed como editor
**Categoria:** memória · **Componente:** desenvolvimento · **Esforço:** baixo · **Risco:** baixo

Editor em Rust com GPU, no lugar do VS Code (Electron).

**Ganho:** Segundo a própria Zed: ~600 MB de RAM × 3–4 GB+ do VS Code com extensões, abertura em menos de 1 s.

**Fonte:** [Zed: comparação com VS Code](https://zed.dev/compare/vscode)

**Nota:** Número do fabricante, sem teste independente; medir no 4600G.

### Ganhos pequenos (47 em diante)

#### 47. ruff no lugar de flake8/pylint nos scripts
**Categoria:** manutenção · **Componente:** scripts Python que sobrarem, CI do repo nulaos · **Esforço:** baixo · **Risco:** baixo

Linter e formatador em Rust.

**Ganho:** Checagem de 591 arquivos da biblioteca do Python 3.13: flake8 5.736 ms, ruff 80 ms (72x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97); [Astral: Ruff](https://docs.astral.sh/ruff)

**Nota:** Só importa se o Nula mantiver código Python, mas aí é ganho imediato.

#### 48. uv pra ambientes e pacotes Python
**Categoria:** desempenho · **Componente:** ambiente de estudo (IFTO), scripts · **Esforço:** baixo · **Risco:** baixo

Gerenciador de pacotes e venv em Rust, no lugar de pip + venv.

**Ganho:** Criar venv: python -m venv com pip 1.382 ms, uv venv 14 ms (~100x). A Astral fala em 10–100x na instalação de pacotes.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97); [Astral: uv](https://docs.astral.sh/uv/)

#### 49. dua no lugar do du
**Categoria:** desempenho · **Componente:** limpeza de disco, nula-tune · **Esforço:** baixo · **Risco:** baixo

Contador de uso de disco paralelo, com modo interativo pra apagar.

**Ganho:** 31 mil arquivos: du 70 ms, dua 28 ms (2,5x). Com 1 thread fica 82 ms, então o ganho é paralelismo.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97)

#### 50. LTO thin nos pacotes grandes, fat só nos quentes
**Categoria:** compilador · **Componente:** perfil Nula do nula-build · **Esforço:** baixo · **Risco:** baixo

Trocar LTO fat por thin onde o tempo de build pesa.

**Ganho:** fd 10.2 do zero: thin 51 s × fat 62 s (−18% de build). Binário 4% maior, mesma velocidade (25–26 ms).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97)

**Nota:** Pra reconstruir o sistema todo, isso é horas a menos.

#### 51. location-detail e fmt-debug desligados
**Categoria:** memória · **Componente:** binários frios (com build-std) · **Esforço:** baixo · **Risco:** médio

Flags nightly que tiram nomes de arquivo dos panics e o código de Debug.

**Ganho:** fd já com build-std: 2,51 MB → 2,45 MB (−2,3%).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97)

**Nota:** Pouco sozinho. Só vale embutido no perfil de binário frio.

#### 52. gitui como cliente git no terminal
**Categoria:** desempenho · **Componente:** ferramentas de desenvolvimento · **Esforço:** baixo · **Risco:** baixo

Interface de git em Rust.

**Ganho:** Repositório do kernel (900 mil commits): gitui 24 s e 0,17 GB × lazygit 57 s e 2,6 GB.

**Fonte:** [README do gitui](https://raw.githubusercontent.com/gitui-org/gitui/master/README.md)

#### 53. Afinar pra znver2 além do x86-64-v3
**Categoria:** compilador · **Componente:** perfil Nula · **Esforço:** baixo · **Risco:** médio

-C target-cpu=znver2 só na build pra sua máquina.

**Ganho:** No GCC, znver2 deu +3% sobre x86-64 genérico (média). Não achei número pro rustc.

**Fonte:** [Phoronix: znver2 no GCC 9](https://phoronix.com/review/amd-znver2-gcc9/4)

**Nota:** Prende o binário ao Zen 2. Só pra pacotes locais.

#### 54. Cranelift nas builds de desenvolvimento
**Categoria:** compilador · **Componente:** desenvolvimento das ferramentas Nula · **Esforço:** baixo · **Risco:** baixo

Backend Cranelift no lugar do LLVM nas builds debug.

**Ganho:** Build debug: 37,5 s → 29,6 s (−20%) e 211 → 125 s de CPU (−40%).

**Fonte:** [LWN: Cranelift](https://lwn.net/Articles/964735)

**Nota:** Não serve pra release.

#### 55. Front-end paralelo do rustc
**Categoria:** compilador · **Componente:** nula-build · **Esforço:** baixo · **Risco:** médio

-Z threads=8 no nightly.

**Ganho:** Até 50% menos tempo de compilação.

**Fonte:** [InfoWorld, sobre o post do blog do Rust](https://www.infoworld.com/article/3710332/rust-compiler-front-end-gains-parallel-execution.html)

**Nota:** Ganho varia muito por crate.

#### 56. Frame pointers pra perfilar o sistema inteiro
**Categoria:** manutenção · **Componente:** perfil Nula · **Esforço:** baixo · **Risco:** baixo

-C force-frame-pointers=yes, pra perf e o nula-pgo-campo verem pilhas completas.

**Ganho:** Custo medido no Fedora: compilar kernel +2,4%, Blender +2%, openssl e zstd sem impacto.

**Fonte:** [Fedora: Changes/fno-omit-frame-pointer](https://www.fedoraproject.org/wiki/Changes/fno-omit-frame-pointer)

**Nota:** Sem LBR no Zen 2, é o jeito barato de ter perfil bom.

#### 57. MLGO: inlining guiado por modelo pra tamanho
**Categoria:** compilador · **Componente:** binários frios · **Esforço:** alto · **Risco:** médio

Modelo treinado do LLVM decidindo inlining com foco em tamanho.

**Ganho:** 3–7% menor (Fuchsia C++: 6,3%).

**Fonte:** [Google Research: MLGO](https://www.research.google/blog/mlgo-a-machine-learning-framework-for-compiler-optimization/)

**Nota:** Precisa de LLVM próprio com o modelo; é o caminho do compilador próprio.

#### 58. multiversion nas funções quentes
**Categoria:** desempenho · **Componente:** zstd, hash, busca · **Esforço:** médio · **Risco:** baixo

Compila a função em várias versões (SSE, AVX2) e escolhe na hora pela CPU.

**Ganho:** Mantém um binário só pra várias CPUs e ainda usa AVX2 onde importa.

**Fonte:** [docs.rs: multiversion](https://docs.rs/multiversion)

**Nota:** Melhor que subir o sistema todo pra v3, que não deu ganho.

#### 59. Propeller depois do PGO
**Categoria:** compilador · **Componente:** pacotes quentes · **Esforço:** alto · **Risco:** médio

Reordenação de código no link (Google), alternativa ao BOLT.

**Ganho:** +1,1% a 8% além de PGO+ThinLTO, com 30–70% menos memória que otimizadores binários.

**Fonte:** [Google Research: Propeller](https://research.google/pubs/propeller-a-profile-guided-relinking-optimizer-for-warehouse-scale-applications/)

**Nota:** Usa perfil de hardware; no Zen 2 sem LBR fica limitado.

#### 60. sccache no nula-build
**Categoria:** compilador · **Componente:** nula-build · **Esforço:** baixo · **Risco:** baixo

Cache de compilação entre builds.

**Ganho:** Recompilação sem mudança vira leitura de cache.

**Fonte:** [README do sccache](https://docs.rs/crate/sccache/0.17.0/source/README.md)

#### 61. CFI do Rust nos binários com C dentro
**Categoria:** segurança · **Componente:** pacotes com FFI (zstd, mimalloc) · **Esforço:** médio · **Risco:** médio

-Zsanitizer=cfi (exige LTO) e kcfi.

**Ganho:** Fecha ataques de desvio de chamada indireta no lado C.

**Fonte:** [Rust unstable book: sanitizers](https://doc.rust-lang.org/unstable-book/compiler-flags/sanitizer.html)

#### 62. cargo-fuzz nos parsers do Nula
**Categoria:** segurança · **Componente:** leitor de repodata, plist, config · **Esforço:** médio · **Risco:** baixo

Fuzzing contínuo dos parsers.

**Ganho:** O trophy case do rust-fuzz lista ~410 bugs achados.

**Fonte:** [rust-fuzz trophy case](https://www.github.com/rust-fuzz/trophy-case)

#### 63. Miri no CI pra todo unsafe
**Categoria:** segurança · **Componente:** crates do Nula · **Esforço:** baixo · **Risco:** baixo

Interpretador que acha comportamento indefinido.

**Ganho:** Achou dezenas de bugs na std e em bibliotecas populares.

**Fonte:** [Miri, POPL 2026](https://research.ralfj.de/papers/2026-popl-miri.pdf)

#### 64. SafeStack nos binários de rede
**Categoria:** segurança · **Componente:** rustls, ntpd-rs · **Esforço:** médio · **Risco:** médio

-Zsanitizer=safestack. Substitui o shadow stack do CET, que o Zen 2 não tem.

**Ganho:** Separa endereço de retorno da pilha de dados.

**Fonte:** [Rust unstable book](https://doc.rust-lang.org/unstable-book/compiler-flags/sanitizer.html); [LKML: CET na AMD só no Zen 3](https://lore.kernel.org/all/67da8e11-c9b1-3445-bf7d-3854cea72b7e@amd.com/)

#### 65. age (rage) pra criptografar backup
**Categoria:** segurança · **Componente:** backup do Nula, segredos · **Esforço:** baixo · **Risco:** baixo

Formato age em Rust, chave curta, sem configuração.

**Ganho:** Substitui gpg pra arquivos com uma ferramenta menor e mais simples.

**Fonte:** [rage](https://docs.rs/crate/rage/0.11.2/source/README.md)

#### 66. aya pra programas eBPF do Nula
**Categoria:** manutenção · **Componente:** nula-gamer, monitoramento · **Esforço:** médio · **Risco:** baixo

eBPF 100% em Rust, sem libbpf nem bcc.

**Ganho:** Tira a dependência de toolchain C/Python do eBPF.

**Fonte:** [aya](https://github.com/aya-rs/aya)

#### 67. bpftop pra ver custo dos programas BPF
**Categoria:** manutenção · **Componente:** diagnóstico do scx_lavd · **Esforço:** baixo · **Risco:** baixo

Mostra em tempo real o que cada programa eBPF consome.

**Ganho:** Mostra se o escalonador BPF está custando CPU no jogo.

**Fonte:** [Netflix/bpftop](https://github.com/Netflix/bpftop)

#### 68. scx_bpfland como plano B do lavd
**Categoria:** jogo · **Componente:** sched_ext · **Esforço:** baixo · **Risco:** médio

Escalonador focado em tarefas interativas.

**Ganho:** ~+5% de FPS sobre o rustland jogando e compilando kernel ao mesmo tempo (CP2077, CS2, BG3).

**Fonte:** [README do scx (espelho)](https://gitea.hillion.co.uk/JakeHillion/scx/src/commit/07039f1f07c4b6e2413ca768f0f7336e65f688c4/scheds/rust/README.md)

**Nota:** Bom pra jogar com coisa compilando no fundo.

#### 69. scx_cosmos pro uso normal
**Categoria:** desempenho · **Componente:** sched_ext · **Esforço:** baixo · **Risco:** médio

Escalonador leve que mantém cada tarefa na mesma CPU.

**Ganho:** Menos troca de cache entre os dois CCX do 4600G.

**Fonte:** [scx_cosmos](https://rust-digger.code-maven.com/crates/scx_cosmos)

#### 70. scx_flash pra áudio e gravação
**Categoria:** jogo · **Componente:** sched_ext · **Esforço:** baixo · **Risco:** médio

EDF com peso de latência, pensado pra multimídia em tempo real.

**Ganho:** Menos estalos no áudio com a CPU cheia.

**Fonte:** [README do scx_flash](https://docs.rs/crate/scx_flash/1.1.0/source/README.md)

#### 71. scx_loader pro nula-gamer trocar de escalonador
**Categoria:** jogo · **Componente:** nula-gamer · **Esforço:** baixo · **Risco:** baixo

Serviço D-Bus que liga, desliga e troca escalonadores sched_ext.

**Ganho:** O nula-gamer não precisa reimplementar a troca; só chama o loader.

**Fonte:** [scx_loader](https://docs.rs/crate/scx_loader/1.1.0/source/README.md)

#### 72. Scanout direto e overlay planes no niri
**Categoria:** jogo · **Componente:** niri · **Esforço:** baixo · **Risco:** médio

Jogo em tela cheia vai direto pra tela, sem composição.

**Ganho:** Corta uma cópia de quadro por frame.

**Fonte:** [niri: Debug Options](https://niri-wm.github.io/niri/Configuration:-Debug-Options.html)

**Nota:** Overlay planes vem desligado por padrão.

#### 73. xwayland-satellite pra jogos X11
**Categoria:** jogo · **Componente:** niri · **Esforço:** baixo · **Risco:** baixo

Xwayland fora do compositor.

**Ganho:** Jogos e Steam X11 rodando no niri sem Xwayland embutido.

**Fonte:** [niri #318](https://www.github.com/YaLTeR/niri/discussions/318)

#### 74. InputPlumber pra controles
**Categoria:** jogo · **Componente:** entrada · **Esforço:** baixo · **Risco:** baixo

Daemon de roteamento e remapeamento de controles.

**Ganho:** Controle genérico vira Xbox sem Steam Input.

**Fonte:** [InputPlumber](https://github.com/ShadowBlip/inputplumber)

#### 75. amdgpu_top pra monitorar a RX 580
**Categoria:** jogo · **Componente:** diagnóstico · **Esforço:** baixo · **Risco:** baixo

Monitor de GPU AMD em Rust.

**Ganho:** Mostra uso, clock e VRAM por processo.

**Fonte:** [amdgpu_top](https://github.com/Umio-Yasuno/amdgpu_top)

#### 76. Rusticl pra OpenCL na RX 580
**Categoria:** desempenho · **Componente:** Mesa · **Esforço:** baixo · **Risco:** médio

OpenCL do Mesa escrito em Rust, roda no radeonsi.

**Ganho:** OpenCL sem ROCm (que não suporta Polaris).

**Fonte:** [Phoronix: Rusticl RadeonSI](https://www.phoronix.com/news/RadeonSI-Rusticl-Mesa-23.1)

**Nota:** Precisa de RUSTICL_ENABLE=radeonsi.

#### 77. Discord nativo quando sair pra Linux
**Categoria:** memória · **Componente:** comunicação · **Esforço:** baixo · **Risco:** baixo

Cliente Discord reescrito em Rust no lugar do Electron.

**Ganho:** ~290 MB × 1–2 GB do Electron ocioso (medido no Windows).

**Fonte:** [Windows Latest](https://www.windowslatest.com/2026/11/05/discord-is-killing-its-electron-app-that-can-eat-4gb-of-ram-on-windows-11-and-the-rust-rebuild-uses-just-290mb/)

**Nota:** Ficar de olho; ainda não é pra Linux.

#### 78. Alacritty como terminal
**Categoria:** memória · **Componente:** terminal · **Esforço:** baixo · **Risco:** baixo

Terminal com GPU.

**Ganho:** ~30 MB × ~65 MB do Konsole.

**Fonte:** [LWN: terminais](https://lwn.net/Articles/751763/)

#### 79. Yazi como gerenciador de arquivos
**Categoria:** desempenho · **Componente:** arquivos · **Esforço:** baixo · **Risco:** baixo

Gerenciador de terminal com I/O assíncrono e preview.

**Ganho:** Não trava em pasta grande ou rede.

**Fonte:** [Yazi](https://github.com/sxyazi/yazi)

#### 80. greetd + tuigreet no login
**Categoria:** memória · **Componente:** login · **Esforço:** baixo · **Risco:** baixo

Login mínimo em Rust.

**Ganho:** Sem display manager pesado.

**Fonte:** [tuigreet](https://github.com/apognu/tuigreet)

#### 81. drm_panic com QR code
**Categoria:** manutenção · **Componente:** kernel · **Esforço:** baixo · **Risco:** baixo

Panic do kernel vira QR code com o log.

**Ganho:** Dá pra ler o erro com o celular.

**Fonte:** [Phoronix: DRM Panic QR](https://phoronix.com/news/Linux-6.12-DRM-Panic-QR-Code)

#### 82. xremap pra remapear teclas
**Categoria:** desempenho · **Componente:** entrada · **Esforço:** baixo · **Risco:** baixo

Remapeador em Rust pra Wayland.

**Ganho:** Atalhos por app sem daemon pesado.

**Fonte:** [xremap](https://github.com/xremap/xremap)

#### 83. protonup-rs pro Proton-GE
**Categoria:** jogo · **Componente:** Steam · **Esforço:** baixo · **Risco:** baixo

Instala e atualiza Proton-GE.

**Ganho:** Proton-GE atualizado em um comando.

**Fonte:** [protonup-rs](https://docs.rs/crate/protonup-rs/latest/source/README.md)

#### 84. wiremix como mixer
**Categoria:** memória · **Componente:** áudio · **Esforço:** baixo · **Risco:** baixo

Mixer TUI do PipeWire.

**Ganho:** Sem pavucontrol (GTK).

**Fonte:** [wiremix](https://docs.rs/crate/wiremix/0.9.0/source/README.md)

#### 85. ironbar como barra
**Categoria:** memória · **Componente:** barra · **Esforço:** baixo · **Risco:** baixo

Barra GTK4 em Rust.

**Ganho:** Substitui waybar (C++).

**Fonte:** [ironbar](https://github.com/JakeStanger/ironbar)

#### 86. anyrun como lançador
**Categoria:** memória · **Componente:** lançador · **Esforço:** baixo · **Risco:** baixo

Lançador nativo Wayland.

**Ganho:** Substitui rofi/wofi.

**Fonte:** [anyrun](https://github.com/Kirottu/anyrun/)

#### 87. awww pro papel de parede
**Categoria:** memória · **Componente:** papel de parede · **Esforço:** baixo · **Risco:** baixo

Daemon de papel de parede animado (antigo swww).

**Fonte:** [swww → awww](https://cdn.jsdelivr.net/gh/lgfae/swww@main/README.md)

#### 88. SwayOSD pro volume e brilho
**Categoria:** memória · **Componente:** OSD · **Esforço:** baixo · **Risco:** baixo

Indicador na tela de volume e brilho.

**Fonte:** [SwayOSD](https://github.com/ErikReider/SwayOSD)

#### 89. Mission Center como monitor
**Categoria:** manutenção · **Componente:** monitor do sistema · **Esforço:** baixo · **Risco:** baixo

Monitor gráfico em Rust (GTK4).

**Ganho:** CPU, RAM, disco e GPU num lugar só.

**Fonte:** [GamingOnLinux: Mission Center](https://www.gamingonlinux.com/2026/07/mission-center-is-a-slick-app-to-monitor-cpu-memory-disk-network-gpu-and-more-on-linux/)

#### 90. CoolerControl pras ventoinhas
**Categoria:** jogo · **Componente:** ventoinhas · **Esforço:** baixo · **Risco:** baixo

Daemon de curvas de ventoinha; a 5.0 roda em io_uring.

**Ganho:** Menos barulho e calor com curva por sensor da GPU.

**Fonte:** [GamingOnLinux: CoolerControl 5.0](https://www.gamingonlinux.com/2026/09/coolercontrol-app-for-linux-v5-0-brings-a-big-overhaul/comment_id=299707)

#### 91. Apps próprios do Nula em libcosmic/iced
**Categoria:** manutenção · **Componente:** nula-tune com interface · **Esforço:** médio · **Risco:** baixo

Interface gráfica das ferramentas Nula no toolkit do COSMIC.

**Ganho:** Interface nativa em Rust, sem Electron nem GTK.

**Fonte:** [libcosmic book](https://pop-os.github.io/libcosmic-book)

#### 92. fish 4 como shell interativo
**Categoria:** manutenção · **Componente:** terminal · **Esforço:** baixo · **Risco:** baixo

Shell reescrito em Rust.

**Ganho:** Mantém dash pro /bin/sh.

**Fonte:** [fish 4.0](https://fishshell.com/blog/new-in-40/)

#### 93. lz4_flex onde precisar de LZ4
**Categoria:** desempenho · **Componente:** zram, cache · **Esforço:** baixo · **Risco:** médio

LZ4 em Rust.

**Ganho:** Modo unsafe ~7–10% mais rápido que o C na compressão; modo seguro ~13–20% mais lento.

**Fonte:** [lz4_flex](https://docs.rs/crate/lz4_flex/0.14.0/source/README.md)

#### 94. bustd no lugar do earlyoom
**Categoria:** memória · **Componente:** OOM · **Esforço:** baixo · **Risco:** médio

Matador de processo em falta de memória.

**Ganho:** RSS: 8 kB × 688 kB do earlyoom.

**Fonte:** [bustd](https://docs.rs/crate/bustd/0.1.1/source/README.md)

**Nota:** Menos opções que o earlyoom.

#### 95. rustic pra backup
**Categoria:** manutenção · **Componente:** backup · **Esforço:** baixo · **Risco:** baixo

Backup compatível com restic.

**Ganho:** Mesmo formato de repositório do restic.

**Fonte:** [rustic](https://github.com/rustic-rs/rustic)

#### 96. Preparar o Git 3.0 que exige Rust
**Categoria:** manutenção · **Componente:** git · **Esforço:** baixo · **Risco:** baixo

Empacotar git com Rust já.

**Ganho:** O Git 3.0 vai tornar Rust obrigatório.

**Fonte:** [Git BreakingChanges](https://git-scm.com/docs/BreakingChanges/2.52.0.html)

#### 97. hyperfine no nula-build
**Categoria:** manutenção · **Componente:** benchmark · **Esforço:** baixo · **Risco:** baixo

Medidor de comandos.

**Ganho:** Medir o antes e depois de cada mudança.

**Fonte:** [hyperfine](https://docs.rs/crate/hyperfine/latest)

#### 98. system76-power no lugar do power-profiles-daemon
**Categoria:** memória · **Componente:** energia · **Esforço:** baixo · **Risco:** baixo

Daemon de perfil de energia em Rust.

**Ganho:** Perfil econômico e de desempenho sem Python.

**Fonte:** [LinuxLinks: system76-power](https://www.linuxlinks.com/system76-power-utility-managing-graphics-power-profiles/)

#### 99. zram-generator adaptado pro runit
**Categoria:** memória · **Componente:** zram · **Esforço:** baixo · **Risco:** baixo

Gerador do zram em Rust (do systemd).

**Ganho:** Configuração do zram num arquivo só.

**Fonte:** [zram-generator](https://docs.rs/crate/zram-generator/1.2.1/source/README.md)

#### 100. cd que aprende (zoxide/pazi) no lugar do autojump
**Categoria:** desempenho · **Componente:** shell · **Esforço:** baixo · **Risco:** baixo

Pulo de diretório em Rust.

**Ganho:** Custo por cd no prompt: pazi 1,7 ms × autojump 16,8 ms; pular com 1.000 entradas 17,8 × 95,1 ms.

**Fonte:** [Benchmarks do pazi](https://rust-digger.code-maven.com/src/pazi-0.5.0/docs/Benchmarks.md)

## 101 a 200: Rust e Linux em geral

#### 101. Segundo monitor na saída da placa-mãe, RX 580 com uma tela só
**Categoria:** energia · **Componente:** RX 580 + Vega 7 do 4600G · **Esforço:** baixo · **Risco:** baixo

Ligar a iGPU na BIOS, pôr o segundo monitor na saída da placa-mãe e deixar só o monitor de jogo na RX 580.

**Ganho:** RX 580 parada: 7 W com 1 monitor contra 27 W com 2, porque com duas telas a memória de vídeo fica presa em 2000 MHz em vez de 300 MHz.

**Fonte:** [freedesktop drm/amd #1817](https://gitlab.freedesktop.org/drm/amd/-/issues/1817)

**Nota:** Jogo aberto no monitor da iGPU passa por cópia entre as placas; jogue no monitor da RX 580.

#### 102. Desktop a 60 Hz, taxa alta só no jogo
**Categoria:** energia · **Componente:** amdgpu + monitor · **Esforço:** baixo · **Risco:** baixo

No niri, deixar o desktop em mode "WxH@60" e subir pra 75 ou 144 Hz só quando o jogo abre (o nula-gamer pode chamar niri msg output). Conferir em pp_dpm_mclk.

**Ganho:** Polaris parada: a 60 Hz a memória de vídeo fica em 300 MHz e a placa gasta 6,25 W; a 75 Hz sobe pra 2000 MHz e 26,6 W.

**Fonte:** [freedesktop drm/amd #1412](https://gitlab.freedesktop.org/drm/amd/-/issues/1412)

**Nota:** Depende do monitor e do kernel; em placas Navi já aconteceu o contrário. Medir antes de fixar.

#### 103. niri desenhando na iGPU e jogos na RX 580 (DRI_PRIME)
**Categoria:** gráficos · **Componente:** niri + Mesa PRIME · **Esforço:** médio · **Risco:** médio

Com o monitor na placa-mãe, apontar o render-drm-device do niri pra iGPU e abrir os jogos com DRI_PRIME=1 %command%.

**Ganho:** RX 480 com duas telas: 24,75 W parada; com a placa sem ter que manter as telas, 8 a 10 W.

**Fonte:** [freedesktop drm/amd #817](https://gitlab.freedesktop.org/drm/amd/issues/817)

**Nota:** A perda de FPS pela cópia entre as placas não foi medida, e a iGPU reserva um pedaço da RAM.

#### 104. Desligar a saída do segundo monitor quando não usa
**Categoria:** energia · **Componente:** niri + amdgpu · **Esforço:** baixo · **Risco:** baixo

Se os dois monitores ficarem na RX 580, desligar o que sobra durante o jogo com niri msg output <nome> off.

**Ganho:** RX 480: 24,75 W com 2 telas, 8 a 10 W com uma desligada.

**Fonte:** [freedesktop drm/amd #817](https://gitlab.freedesktop.org/drm/amd/issues/817)

**Nota:** Plano B do item da iGPU, quando não dá pra trocar o cabo.

#### 105. PCIe ASPM em powersave
**Categoria:** energia · **Componente:** kernel pcie_aspm · **Esforço:** baixo · **Risco:** médio

Ligar ASPM na BIOS e pôr pcie_aspm.policy=powersave na linha do kernel; conferir em /sys/module/pcie_aspm/parameters/policy.

**Ganho:** ThinkPad com o patch de ASPM: 29,9 W para 23,6 W parado (−21%). Noutro notebook o pacote da CPU foi de 0% para ~69% do tempo em C6.

**Fonte:** [OpenBenchmarking: ASPM](https://openbenchmarking.org/result/1111106-AR-LINUXASPM62&export=html&sro&grw); [Fórum Proxmox](https://forum.proxmox.com/threads/proxmox-ve-9-on-toshiba-haswell-laptop-20-w-%E2%86%92-4%E2%80%935-w-idle-report.186322/)

**Nota:** Números de notebook; no desktop o ganho é menor. Pode travar placas de rede problemáticas: testar.

#### 106. Desligar a RX 580 sozinha quando ela não tem tela
**Categoria:** energia · **Componente:** amdgpu runtime PM · **Esforço:** médio · **Risco:** médio

Com o desktop na iGPU, testar pcie_port_pm=force e echo auto no power/control da RX 580, pra ela dormir entre os jogos.

**Ganho:** Notebook com placa AMD dedicada: 19,5–20 W para 9,2–10 W na tomada com o desligamento automático ligado.

**Fonte:** [Fórum Proxmox](https://forum.proxmox.com/threads/proxmox-ve-9-on-toshiba-haswell-laptop-20-w-%E2%86%92-4%E2%80%935-w-idle-report.186322/)

**Nota:** Em desktop a Polaris pode nunca dormir, e ler um sensor acorda a placa. Medir.

#### 107. Deixar o NVMe dormir fundo (APST)
**Categoria:** energia · **Componente:** SSD NVMe · **Esforço:** baixo · **Risco:** médio

Ver os estados com nvme get-feature -f 0x0c -H /dev/nvme0n1 e, se o mais fundo passar de 25 ms, subir nvme_core.default_ps_max_latency_us.

**Ganho:** Num Dell, liberar o estado mais fundo levou o sistema de ~13 W para ~8 W parado. O limite padrão é 25.000 µs.

**Fonte:** [lista linux-nvme](https://lists.infradead.org/pipermail/linux-nvme/2017-May/010406.html)

**Nota:** Alguns SSDs travam com o estado mais fundo; se acontecer, baixar o valor.

#### 108. mpv: decodificar no hardware só onde compensa
**Categoria:** energia · **Componente:** mpv · **Esforço:** baixo · **Risco:** baixo

No mpv.conf, hwdec=auto-safe pra 4K, HEVC e VP9 pesado, e testar hwdec=no em vídeo FHD leve, medindo na tomada.

**Ganho:** APU AMD com VP9 FHD: 7,7 W com VA-API contra 6,4 W em software. Na RX 580, vídeo com um monitor ≈10 W contra 7 W parada.

**Fonte:** [Mesa #10223](https://gitlab.freedesktop.org/mesa/mesa/-/issues/10223); [drm/amd #1817](https://gitlab.freedesktop.org/drm/amd/-/issues/1817)

**Nota:** Medido numa APU Phoenix; o decodificador da Polaris pode ser diferente.

#### 109. mesa_glthread nos jogos OpenGL
**Categoria:** jogo · **Componente:** radeonsi (OpenGL) · **Esforço:** baixo · **Risco:** baixo

Pôr mesa_glthread=true %command% nos jogos OpenGL nativos que ficam presos na CPU.

**Ganho:** BioShock Infinite ~76% mais rápido, Civ VI ~20%, Alien Isolation ~60% (devs); a Phoronix mediu +24 a +35% no BioShock.

**Fonte:** [Phoronix: glthread](https://www.phoronix.com/review/mesa-gl-thread/2)

**Nota:** Piora alguns jogos, e o radeonsi já liga sozinho em vários. Testar por jogo.

#### 110. Cache de shader do Mesa maior que 1 GB
**Categoria:** jogo · **Componente:** Mesa/RADV · **Esforço:** baixo · **Risco:** baixo

Pôr MESA_SHADER_CACHE_MAX_SIZE=8G no ambiente da sessão.

**Ganho:** O padrão é 1 GB; com vários jogos ele enche, apaga shaders e recompila (as travadinhas voltam). Com cache, o CS:GO carregou ~1 s mais rápido numa RX 480.

**Fonte:** [Mesa: envvars](https://docs.mesa3d.org/envvars.html)

**Nota:** Ocupa disco. O cache Fossilize da Steam é separado.

#### 111. Mais threads pro processamento de shaders da Steam
**Categoria:** jogo · **Componente:** Steam Fossilize · **Esforço:** baixo · **Risco:** baixo

Criar ~/.steam/steam/steam_dev.cfg com unShaderBackgroundProcessingThreads 6.

**Ganho:** Passa de ~4 pra até 10 processos fossilize_replay; a recomendação é threads − 4 a 6 (o 4600G tem 12).

**Fonte:** [Fórum Zorin](https://forum.zorin.com/t/speeding-up-steam_shader-processing/50008)

**Nota:** Sem tempo total medido. Não usar com jogo aberto.

#### 112. Decidir o pré-cache de shader da Steam por tipo de jogo
**Categoria:** jogo · **Componente:** Steam Shader Pre-Caching · **Esforço:** baixo · **Risco:** médio

Desligar o pré-cache se disco e banda importam, contando com o GPL do RADV pra DX9 a DX11; manter ligado pra jogos DX12 pesados.

**Ganho:** Relatos de 600–800 MB por dia baixados e caches de mais de 30 GB; o GPL é padrão no RADV desde o Mesa 23.1.

**Fonte:** [GamingOnLinux](https://gamingonlinux.com/2023/02/shader-cache-downloads-being-a-nuisance-valve-may-have-solved-it)

**Nota:** O GPL não ajuda DX12; a primeira partida pode engasgar.

#### 113. DXVK 3 com Mesa 25 ou mais novo
**Categoria:** jogo · **Componente:** DXVK/Proton · **Esforço:** baixo · **Risco:** baixo

Usar um Proton ou GE-Proton com DXVK ≥ 3.0 e Mesa ≥ 25 (o RADV expõe Vulkan 1.4 no Polaris).

**Ganho:** O compilador novo de shaders em threads economiza até ~1 GiB de RAM em alguns jogos.

**Fonte:** [GamingOnLinux: DXVK 3.0](https://www.gamingonlinux.com/2026/06/dxvk-3-0-brings-lots-of-improvements-for-windows-games-on-linux-steamos/page=1/)

**Nota:** O DXVK 3 exige Vulkan 1.4 e tirou o DXVK_FRAME_RATE.

#### 114. Limitar FPS dentro do DXVK
**Categoria:** energia · **Componente:** DXVK · **Esforço:** baixo · **Risco:** baixo

Usar DXVK_CONFIG="dxvk.maxFrameRate = 60" nos jogos que não precisam de mais.

**Ganho:** Onde o limite é feito muda o consumo: a 60 fps, uma placa puxou ~100 W com o limitador do driver contra ~150 W limitando pelo MangoHud.

**Fonte:** [GamingOnLinux: DXVK 3.0](https://www.gamingonlinux.com/2026/06/dxvk-3-0-brings-lots-of-improvements-for-windows-games-on-linux-steamos/page=1/)

**Nota:** O número de potência é de NVIDIA; medir na RX 580 com o gpu_power do MangoHud.

#### 115. Proton direto no Wayland, sem XWayland
**Categoria:** jogo · **Componente:** Proton (driver Wayland do Wine) · **Esforço:** baixo · **Risco:** médio

Nos GE-Proton recentes, testar PROTON_ENABLE_WAYLAND=1 %command% nos jogos que funcionarem.

**Ganho:** O XWayland somou ~3,13 ms de latência contra Wayland nativo, o maior fator num teste de 300 cliques medidos do clique à luz na tela.

**Fonte:** [It's FOSS: X11 x Wayland](https://itsfoss.com/news/x11-vs-wayland-input-latency/)

**Nota:** Teste numa NVIDIA. A Valve diz que o driver ainda não está pronto e alguns jogos falham.

#### 116. Steam sem o navegador embutido
**Categoria:** memória · **Componente:** Steam (steamwebhelper) · **Esforço:** baixo · **Risco:** baixo

Quando for só abrir jogo, testar steam -no-browser com a lista pequena de jogos.

**Ganho:** De ~400 MB pra ~60 MB de RAM, segundo o guia.

**Fonte:** [Bytesin](https://www.bytesin.com/how-to-reduce-steams-ram-usage-from-400-to-60-mb/)

**Nota:** Guia antigo de Windows; o cliente novo pode ignorar a flag. Conferir com ps.

#### 117. Não misturar runtimes Flatpak
**Categoria:** memória · **Componente:** Flatpak · **Esforço:** baixo · **Risco:** baixo

Preferir apps do xbps e, nos Flatpaks, ficar num runtime só, sem i386 nem versões repetidas.

**Ganho:** Cada runtime ocupa centenas de MB (GNOME 665 MB, Freedesktop 435 MB, i386 +462 MB), e só arquivos idênticos dividem disco e RAM.

**Fonte:** [Blog Alex Larsson (GNOME)](https://blogs.gnome.org/alexl/?p=721)

**Nota:** Números de 2017.

#### 118. Ruffle pra jogos em Flash
**Categoria:** jogo · **Componente:** Flash Player (descontinuado) · **Esforço:** baixo · **Risco:** baixo

Rodar os .swf no Ruffle desktop (Rust, wgpu).

**Ganho:** Cobre 99% da linguagem AS1/2 e ~90% da AS3, com 82% da API (ago/2026), sem o Flash Player inseguro.

**Fonte:** [Wikipedia: Ruffle](https://en.wikipedia.org/wiki/Ruffle_(software))

#### 119. Quantum do PipeWire menor no modo jogo
**Categoria:** áudio · **Componente:** PipeWire · **Esforço:** baixo · **Risco:** baixo

Em ~/.config/pipewire/pipewire.conf.d/10-latency.conf, default.clock.quantum = 256 e min-quantum = 32, com taxa 48000.

**Ganho:** Latência = quantum ÷ taxa: 1024 dá 21,3 ms, 256 dá 5,3 ms (4x menos atraso no som do jogo).

**Fonte:** [OneUptime: PipeWire](https://oneuptime.com/blog/post/2026-03-02-configure-pipewire-low-latency-audio-ubuntu/markdown)

**Nota:** Quantum menor gasta mais CPU; se o pw-top mostrar falhas, subir.

#### 120. Qualidade do LDAC fixa no fone Bluetooth
**Categoria:** áudio · **Componente:** WirePlumber Bluetooth · **Esforço:** baixo · **Risco:** baixo

Em 10-bluez.conf do WirePlumber, bluez5.a2dp.ldac.quality = "hq" (ou "sq" se cortar).

**Ganho:** hq vai a 990 kbps, sq 660, mq 330; o padrão auto pode cair pra baixo sem avisar.

**Fonte:** [Docs WirePlumber: Bluetooth](https://pipewire.pages.freedesktop.org/wireplumber/daemon/configuration/bluetooth.html)

#### 121. NVMe sem escalonador de I/O
**Categoria:** armazenamento · **Componente:** bloco/NVMe · **Esforço:** baixo · **Risco:** baixo

Regra udev que põe queue/scheduler=none em nvme*n*.

**Ganho:** Num NVMe PCIe 4.0 o none foi o melhor no geral contra mq-deadline, Kyber e BFQ.

**Fonte:** [Phoronix: escalonadores no NVMe](https://www.phoronix.com/review/linux-56-nvme/4)

**Nota:** Muitos kernels já usam none; conferir em /sys/block/nvme0n1/queue/scheduler. Pra HDD, BFQ.

#### 122. ext4 com fast_commit
**Categoria:** armazenamento · **Componente:** ext4 · **Esforço:** baixo · **Risco:** baixo

Criar o ext4 com mkfs.ext4 -O fast_commit.

**Ganho:** fsmark com 8 threads: 1.475 para 4.310 arquivos/s (+192%); dbench +113%; varmail +78%.

**Fonte:** [patch ext4 (Shirwadkar)](https://lists.openwall.net/linux-ext4/2020/09/19/1)

**Nota:** Ganha quem chama fsync muito (navegador, Steam, SQLite). Leitura de jogo não muda. Converter fs existente pode não funcionar.

#### 123. noatime obrigatório no Btrfs com snapshots
**Categoria:** armazenamento · **Componente:** Btrfs · **Esforço:** baixo · **Risco:** baixo

Montar os subvolumes com noatime.

**Ganho:** Um grep recursivo num Btrfs com snapshots comeu 2,2 GB de espaço livre só atualizando atime; relatime não resolve.

**Fonte:** [LWN](https://lwn.net/Articles/499293)

**Nota:** Programas que dependem de atime deixam de ver o acesso.

#### 124. Btrfs com zstd:1 e jogos sem compressão
**Categoria:** armazenamento · **Componente:** Btrfs · **Esforço:** baixo · **Risco:** baixo

compress=zstd:1 no fstab e chattr +m na pasta steamapps.

**Ganho:** Espaço salvo: zstd:1 40%, zstd:3 41%, zstd:9 43%; mas o zstd:9 custou +82% de tempo de sistema contra +16% do zstd:1. No NVMe, zstd:1 gravou 849 MiB/s contra 811 sem compressão.

**Fonte:** [Fedora: análise de compressão](https://fedoraproject.org/wiki/Changes/BtrfsByDefault/CompressionLevelAnalysis)

**Nota:** Arquivo de jogo já vem comprimido; gastar CPU nele não compensa.

#### 125. TRIM assíncrono, nunca síncrono
**Categoria:** armazenamento · **Componente:** Btrfs, ext4, XFS · **Esforço:** baixo · **Risco:** baixo

No Btrfs deixar o discard=async padrão; no ext4 e XFS rodar fstrim -av semanal pelo snooze em vez de discard no fstab.

**Ganho:** Antes do ajuste do kernel 6.3, ~300 descartes deixavam o disco ocupado por até 30 s; agora o limite é 1000 IOPS com atraso de 1 ms.

**Fonte:** [Phoronix: discard no 6.3](https://www.phoronix.com/news/Btrfs-Discard-Tuning-Linux-6.3); [Docs Btrfs: Trim](https://btrfs.readthedocs.io/en/latest/Trim.html)

#### 126. XFS na partição de jogos e dados
**Categoria:** armazenamento · **Componente:** sistema de arquivos · **Esforço:** médio · **Risco:** baixo

Partição separada pra biblioteca de jogos com mkfs.xfs, deixando Btrfs só no root se quiser snapshots.

**Ganho:** No Linux 6.15 com NVMe PCIe 5.0, o XFS foi o mais rápido na média, ~20% à frente do F2FS; ext4 e Btrfs empataram em 3º.

**Fonte:** [WebProNews resumindo Phoronix](https://www.webpronews.com/latest-linux-benchmarks-show-bcachefs-in-last-place)

**Nota:** Os testes pesam banco de dados; carregar jogo depende mais de leitura. XFS não diminui de tamanho.

#### 127. Kernel 7.4 pra ler Btrfs zstd mais rápido
**Categoria:** kernel · **Componente:** Btrfs zstd · **Esforço:** baixo · **Risco:** baixo

Ir pro linux7.4 do Void quando sair, se o root for Btrfs com zstd.

**Ganho:** Leitura sequencial 7,8% mais rápida e ~3% na aleatória de 4K.

**Fonte:** [Phoronix](https://www.phoronix.com/news/Btrfs-Zstd-Faster-Decompress)

**Nota:** Conferir no changelog se entrou.

#### 128. Kernel comprimido com zstd
**Categoria:** boot · **Componente:** imagem do kernel · **Esforço:** médio · **Risco:** baixo

No kernel próprio do Nula, CONFIG_KERNEL_ZSTD=y no lugar de XZ ou gzip.

**Ganho:** No Facebook, trocar xz por zstd no kernel cortou ~2 s do boot. Tamanho: zstd 7,4 MB, xz 6,5 MB, gzip 8,5 MB.

**Fonte:** [LWN](https://lwn.net/Articles/817134/)

#### 129. initramfs do dracut com zstd
**Categoria:** boot · **Componente:** dracut · **Esforço:** baixo · **Risco:** baixo

compress="zstd" em /etc/dracut.conf.d/compress.conf e xbps-reconfigure -f linuxX.Y.

**Ganho:** Initramfs trocando xz por zstd: descompressão de 12 s para 3 s (Facebook).

**Fonte:** [LWN](https://lwn.net/Articles/817134/)

**Nota:** Num initramfs pequeno o ganho é bem menor, mas é de graça.

#### 130. Boot direto pelo EFISTUB, sem GRUB
**Categoria:** boot · **Componente:** bootloader · **Esforço:** médio · **Risco:** médio

efibootmgr com o gancho do Void (MODIFY_EFI_ENTRIES=1) e tirar o GRUB.

**Ganho:** Relato: boot de ~14 s com GRUB para ~8 s; o GRUB gastava ~5 s entre carregar, ler o kernel e o menu.

**Fonte:** [blog argobox](https://argobox.pages.dev/posts/efistub-ditching-grub)

**Nota:** Número aproximado de blog. GRUB_TIMEOUT=0 já recupera os ~3 s do menu. Deixar uma entrada de reserva.

#### 131. TCP BBR com fq
**Categoria:** rede · **Componente:** pilha TCP · **Esforço:** baixo · **Risco:** baixo

net.core.default_qdisc=fq e net.ipv4.tcp_congestion_control=bbr, com tcp_bbr carregado no boot.

**Ganho:** No YouTube: +4% de vazão média, RTT −33%; no Spotify, 6 a 10% menos travadas.

**Fonte:** [Google Cloud: BBR](https://cloud.google.com/blog/products/gcp/tcp-bbr-congestion-control-comes-to-gcp-your-internet-just-got-faster)

**Nota:** Só muda o que este PC envia (stream, upload, seed). Download depende do servidor.

#### 132. iwd no lugar do wpa_supplicant
**Categoria:** rede · **Componente:** Wi-Fi · **Esforço:** baixo · **Risco:** médio

Serviço iwd no runit com EnableNetworkConfiguration=true, tirando wpa_supplicant e dhcpcd.

**Ganho:** O iwd é 10 vezes menor que o wpa_supplicant.

**Fonte:** [Linux Magazine](https://www.linux-magazine.com/index.php/Issues/2021/243/iNet-Wireless-Daemon/(language)/eng-US)

**Nota:** Só vale com Wi-Fi. Rede oculta já deu problema.

#### 133. init_on_alloc=1: zerar memória ao alocar
**Categoria:** segurança · **Componente:** alocador do kernel · **Esforço:** baixo · **Risco:** baixo

init_on_alloc=1 na linha do kernel, se o kernel do Void não ligar por padrão.

**Ganho:** Compilar o kernel com -j12: −0,13% de tempo total (ruído) e +0,57% de tempo de sistema.

**Fonte:** [commit do kernel](https://github.molgen.mpg.de/mariux64/linux/commit/6471384af2a6530696fc0203bafe4de41a23c9ef.patch)

**Nota:** Fecha uma classe inteira de vazamento de memória não inicializada quase de graça.

#### 134. Pilha do kernel em posição aleatória a cada syscall
**Categoria:** segurança · **Componente:** entrada de syscall · **Esforço:** baixo · **Risco:** baixo

randomize_kstack_offset=on na linha do kernel.

**Ganho:** Syscall vazia: 0,7016 para 0,7082 µs (~0,9% a mais).

**Fonte:** [LKML](https://lkml.iu.edu/hypermail/linux/kernel/2104.1/00540.html)

**Nota:** Pode já vir ligado no kernel.

#### 135. BIOS com a correção do Zenbleed
**Categoria:** segurança · **Componente:** CPU Zen 2 / AGESA · **Esforço:** baixo · **Risco:** médio

Atualizar a BIOS da placa AM4 pra uma AGESA com a correção e manter o linux-firmware-amd; conferir com dmesg | grep -i zenbleed.

**Ganho:** Sem o microcode, o contorno do kernel custou −13,6% no Redis e +12,5% no LavaMD num 3800X; com o microcode, sem impacto perceptível.

**Fonte:** [OpenBenchmarking: Zenbleed](https://openbenchmarking.org/result/2308071-NE-2308068NE86&export=txt&export=html&grt)

**Nota:** O 4600G é afetado. Usar só o arquivo oficial da placa.

#### 136. Limpar o cache do xbps com -OO toda semana
**Categoria:** sistema · **Componente:** xbps · **Esforço:** baixo · **Risco:** baixo

xbps-remove -OO -o semanal pelo snooze (o O duplo também apaga do cache pacotes que não estão mais instalados).

**Ganho:** Num exemplo, o root foi de 117 GB (85%) para 45 GB (33%) somando cache, órfãos e kernels velhos.

**Fonte:** [Void: xbps 0.60](https://voidlinux.org/news/2025/06/xbps-0.60.html); [engineered.at](https://engineered.at/articles/disk-space-maintenance-on-void-linux)

**Nota:** Guardar uma versão se quiser poder voltar atrás.

#### 137. xsv ou qsv no lugar do csvkit
**Categoria:** ferramentas · **Componente:** csvkit (Python) · **Esforço:** baixo · **Risco:** baixo

Usar xsv/qsv pra cortar, filtrar e tirar estatística de CSV.

**Ganho:** CSV de 1 milhão de linhas (30 MB): pegar 2 colunas 91 ms contra 1.759 ms (19x); estatísticas 476 ms contra 40.367 ms (85x), com o csvstat chegando a 940 MB de RAM e o xsv abaixo de 12 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon); [wiki qsv: comparação](https://github-wiki-see.page/m/dathere/qsv/wiki/Comparison)

**Nota:** O xsv parou; o qsv é o sucessor mantido.

#### 138. typos no lugar do codespell
**Categoria:** ferramentas · **Componente:** codespell (Python) · **Esforço:** baixo · **Risco:** baixo

Rodar typos no pre-commit e no CI do repositório.

**Ganho:** 591 arquivos .py da biblioteca do Python 3.13: typos 198 ms contra codespell 1.024 ms (5,2x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

#### 139. tokei no lugar do cloc e do pygount
**Categoria:** ferramentas · **Componente:** contador de linhas · **Esforço:** baixo · **Risco:** baixo

Contar linhas de código com tokei.

**Ganho:** 591 arquivos .py: tokei 32 ms contra pygount 15.152 ms (~470x). Contra o cloc, ~20x num repositório de 9 milhões de linhas.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon); [README loc (benchmark)](https://github.com/cgag/loc)

#### 140. xh no lugar do httpie
**Categoria:** ferramentas · **Componente:** httpie (Python) · **Esforço:** baixo · **Risco:** baixo

Usar xh pras requisições HTTP no terminal.

**Ganho:** Abrir: 3 ms contra 261 ms do httpie (~87x), com 41 MB de RAM no httpie e menos de 12 MB no xh.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon); [README xh](https://github.com/ducaale/xh)

#### 141. huniq no lugar do sort | uniq
**Categoria:** ferramentas · **Componente:** sort | uniq · **Esforço:** baixo · **Risco:** baixo

Usar huniq pra tirar linhas repetidas sem ordenar.

**Ganho:** 1 milhão de linhas com 50 mil diferentes: 24 ms contra 191 ms do sort | uniq (8x) e 165 ms do sort -u; o sort usou 101 MB de RAM.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon); [lib.rs: huniq](https://lib.rs/crates/huniq)

**Nota:** Com quase tudo diferente o huniq gasta mais RAM que o sort (29 contra 10 MB, segundo o autor). A saída não sai ordenada.

#### 142. oxipng pra otimizar PNG
**Categoria:** ferramentas · **Componente:** optipng / Pillow · **Esforço:** baixo · **Risco:** baixo

Passar os ícones e capturas do Nula pelo oxipng -o 2 no build.

**Ganho:** 6 PNG de 800×800 (5,26 MB): oxipng 284 ms e 3,29 MB (−37%); o Pillow com optimize levou 1.789 ms e o arquivo ficou maior (5,58 MB). Com 1 thread o oxipng levou 832 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon); [README oxipng](https://raw.githubusercontent.com/oxipng/oxipng/v10.2.1/README.md)

**Nota:** Sem perda.

#### 143. miniserve no lugar do python -m http.server
**Categoria:** ferramentas · **Componente:** servidor de arquivos rápido · **Esforço:** baixo · **Risco:** baixo

Pra passar arquivo na rede local, usar miniserve.

**Ganho:** Arquivo de 6,8 MB com 20 conexões: 369 contra 164 pedidos/s (2,25x), com 15,3 MB de RAM contra 23,9 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Tem upload, senha e QR code.

#### 144. diskus no lugar do du -sh
**Categoria:** ferramentas · **Componente:** du -sh · **Esforço:** baixo · **Risco:** baixo

Usar diskus quando só precisa do total de uma pasta.

**Ganho:** Pasta de 15 GB com 400 mil arquivos: cache frio 1,75 s contra 17,8 s (~10x); cache quente 0,50 s contra 1,10 s.

**Fonte:** [README diskus](https://github.com/sharkdp/diskus)

**Nota:** Só calcula o total. O dua da lista lista por pasta.

#### 145. cargo-nextest nos testes do port
**Categoria:** ferramentas · **Componente:** cargo test · **Esforço:** baixo · **Risco:** baixo

Rodar os testes das crates do Nula com cargo nextest run.

**Ganho:** Até 3,38x (5,14 s para 1,52 s); tokio 2,09x; mdBook 2,31x.

**Fonte:** [nexte.st: benchmarks](https://nexte.st/book/benchmarks)

**Nota:** Doctests ainda precisam do cargo test --doc.

#### 146. Polars no lugar do pandas
**Categoria:** ferramentas · **Componente:** pandas (Python) · **Esforço:** médio · **Risco:** baixo

Usar Polars nos scripts de análise de dados (núcleo em Rust).

**Ganho:** Benchmark PDS-H SF-10: 9,68 s em memória e 3,89 s em streaming, contra 365,7 s do pandas (38x a 94x).

**Fonte:** [pola.rs: benchmarks](https://pola.rs/posts/benchmarks/)

**Nota:** Benchmark do próprio projeto; a API é outra.

#### 147. tealdeer como cliente do tldr
**Categoria:** ferramentas · **Componente:** tldr em Python ou Node · **Esforço:** baixo · **Risco:** baixo

Instalar tealdeer (comando tldr).

**Ganho:** 13,2 ms contra 87 ms do cliente Python e 407 ms do Node.

**Fonte:** [x-cmd: benchmark do tealdeer](https://www.x-cmd.com/es/install/tealdeer/)

#### 148. fnm no lugar do nvm
**Categoria:** ferramentas · **Componente:** nvm (bash) · **Esforço:** baixo · **Risco:** baixo

Gerenciar as versões do Node com fnm.

**Ganho:** Trocar de versão: 12 ms contra 89 ms do nvm e 156 ms do asdf.

**Fonte:** [dev.to: benchmark](https://dev.to/johalputt/benchmark-asdf-010-vs-nvm-040-vs-fnm-135-for-nodejs-version-switching-speed-1n06)

**Nota:** Medido num Mac M2.

#### 149. mise no lugar do asdf
**Categoria:** ferramentas · **Componente:** asdf (shims) · **Esforço:** baixo · **Risco:** baixo

Usar mise activate, sem shims, pra todas as versões de linguagem.

**Ganho:** asdf em bash ~120 ms por comando; mise 5 a 14 ms (~10x).

**Fonte:** [botmonster](https://botmonster.com/coding/mise-replacement-asdf-nvm-pyenv-direnv/)

**Nota:** O asdf novo em Go fica em 30–50 ms.

#### 150. frawk pra awk pesado
**Categoria:** ferramentas · **Componente:** gawk / mawk · **Esforço:** médio · **Risco:** médio

Usar frawk nos scripts awk que somam colunas de arquivos grandes.

**Ganho:** Somar colunas: 4,6 s contra 11,4 s do gawk e 10,5 s do mawk (~2,4x).

**Fonte:** [frawk: performance.md](https://rust-digger.code-maven.com/src/frawk-0.4.8/info/performance.md)

**Nota:** O próprio autor pede conclusões modestas. Não troca o /usr/bin/awk.

#### 151. rust-parallel no lugar do GNU parallel
**Categoria:** ferramentas · **Componente:** GNU parallel (Perl) · **Esforço:** baixo · **Risco:** baixo

Usar rust-parallel pra rodar comandos em paralelo nos scripts.

**Ganho:** 100 tarefas: 28,4 ms contra 331,6 ms do GNU parallel (11,7x).

**Fonte:** [wiki rust-parallel](https://github.com/aaronriekenberg/rust-parallel/wiki/Benchmarks)

**Nota:** Não tem execução remota por SSH.

#### 152. ast-grep pra busca e troca estrutural
**Categoria:** ferramentas · **Componente:** semgrep · **Esforço:** baixo · **Risco:** baixo

Usar ast-grep (sg) pra procurar e reescrever código pela árvore de sintaxe.

**Ganho:** Achar console.log: 43 ms contra 7.535 ms do semgrep; trocar var por const: 41 ms contra 13.111 ms.

**Fonte:** [dev.to (autor)](https://dev.to/herrington_darkholme/how-fast-is-your-code-search-tool-a-benchmark-of-five-ast-tools-590j)

**Nota:** Números do criador.

#### 153. Biome no lugar do Prettier
**Categoria:** ferramentas · **Componente:** Prettier · **Esforço:** baixo · **Risco:** baixo

Formatar JS, TS e JSON com Biome.

**Ganho:** ~25x mais rápido que o Prettier.

**Fonte:** [biomejs.dev](https://biomejs.dev/)

**Nota:** Só se tiver projeto web.

#### 154. oxlint no lugar do ESLint
**Categoria:** ferramentas · **Componente:** ESLint · **Esforço:** baixo · **Risco:** baixo

Usar oxlint como linter de JS e TS.

**Ganho:** 50 a 100x mais rápido que o ESLint.

**Fonte:** [oxc.rs](https://oxc.rs/docs/guide/usage/linter.html)

**Nota:** Ainda não cobre todos os plugins.

#### 155. SWC no lugar do Babel
**Categoria:** ferramentas · **Componente:** Babel · **Esforço:** médio · **Risco:** baixo

Transpilar JS e TS com SWC.

**Ganho:** 20x mais rápido que o Babel em 1 thread; 70x com 4 núcleos.

**Fonte:** [swc.rs](https://swc.rs/)

**Nota:** Sem detalhes da metodologia.

#### 156. Lightning CSS no lugar do cssnano
**Categoria:** ferramentas · **Componente:** cssnano · **Esforço:** baixo · **Risco:** baixo

Minificar CSS com Lightning CSS.

**Ganho:** Bootstrap 4: 4,16 ms contra 544,8 ms do cssnano.

**Fonte:** [lightningcss.dev](https://lightningcss.dev/)

#### 157. ty no lugar do mypy
**Categoria:** ferramentas · **Componente:** mypy / pyright · **Esforço:** baixo · **Risco:** médio

Checar tipos de Python com ty.

**Ganho:** 10 a 100x mais rápido que mypy e Pyright.

**Fonte:** [Astral: ty](https://docs.astral.sh/ty/)

**Nota:** Ainda cobre menos regras que o mypy.

#### 158. pixi no lugar do conda
**Categoria:** ferramentas · **Componente:** conda / micromamba · **Esforço:** baixo · **Risco:** baixo

Gerenciar ambientes conda com pixi.

**Ganho:** Mais de 10x mais rápido que o conda e 3 a 4x mais que o micromamba.

**Fonte:** [prefix.dev](https://prefix.dev/blog/pixi_a_fast_conda_alternative)

**Nota:** Só se usar pacotes conda.

#### 159. RustScan antes do nmap
**Categoria:** rede · **Componente:** nmap · **Esforço:** baixo · **Risco:** baixo

Achar portas abertas com RustScan e passar só elas pro nmap.

**Ganho:** 65 mil portas: 17 min 41 s só com nmap contra 39 s com os dois (~27x).

**Fonte:** [README RustScan](https://docs.rs/crate/rustscan/1.9.0/source/README.md)

**Nota:** Usar só nas próprias redes.

#### 160. Starship como prompt
**Categoria:** ferramentas · **Componente:** prompts pesados de bash/zsh · **Esforço:** baixo · **Risco:** baixo

Usar Starship como prompt em bash, zsh ou fish.

**Ganho:** Prompt caiu de ~0,5 s para 0,03 s (relato).

**Fonte:** [dev.to](https://dev.to/calebhearth/using-starship-for-the-same-prompt-but-faster-5epo)

**Nota:** O antes é estimativa.

#### 161. Pingora como proxy reverso
**Categoria:** rede · **Componente:** nginx · **Esforço:** alto · **Risco:** médio

Se o Nula hospedar algum serviço, usar proxy em Pingora (Rust) no lugar do nginx.

**Ganho:** Na Cloudflare: 70% menos CPU e 67% menos memória que o nginx, com o mesmo tráfego.

**Fonte:** [Cloudflare: Pingora](https://blog.cloudflare.com/how-we-built-pingora-the-proxy-that-connects-cloudflare-to-the-internet/)

**Nota:** É biblioteca, não servidor pronto: precisa escrever o proxy.

#### 162. Navegador com CSS em Rust (Stylo)
**Categoria:** segurança · **Componente:** Firefox · **Esforço:** baixo · **Risco:** baixo

Manter o Firefox como navegador padrão, que já usa o Stylo em Rust no estilo.

**Ganho:** A Mozilla calculou que 51 dos 69 bugs de segurança no estilo antigo não aconteceriam em Rust.

**Fonte:** [Mozilla Hacks](https://hacks.mozilla.org/2019/02/rewriting-a-browser-component-in-rust/)

#### 163. Krokiet pra limpar disco com interface
**Categoria:** desktop · **Componente:** dupeguru / FSlint · **Esforço:** baixo · **Risco:** baixo

Usar o Krokiet (ex-Czkawka) pra achar duplicados, imagens parecidas e pastas vazias.

**Ganho:** No mesmo teste de 1,46 milhão de arquivos: 2 min 9 s contra 7 min 50 s do dupeguru (~3,6x).

**Fonte:** [README fclones (benchmark)](https://docs.rs/crate/fclones/latest); [README czkawka](https://github.com/qarmin/czkawka)

**Nota:** A interface GTK antiga parou; o Krokiet é a atual.

#### 164. spotify_player no lugar do cliente oficial
**Categoria:** memória · **Componente:** Spotify oficial · **Esforço:** baixo · **Risco:** baixo

Ouvir Spotify com o spotify_player no terminal.

**Ganho:** 49,7 MB ao abrir e 93,5 MB depois de muito uso, contra 185 MB e 726 MB do oficial (~7,8x menos).

**Fonte:** [LinuxLinks](https://linuxlinks.com/spotify-player-command-driven-client/3)

**Nota:** Precisa de Premium.

#### 165. Preferir app Tauri a app Electron
**Categoria:** memória · **Componente:** apps Electron · **Esforço:** baixo · **Risco:** médio

Quando houver, escolher a versão Tauri de um app.

**Ganho:** Mesmo app: instalador de 2,5 MB contra 85 MB, ~80 MB contra ~120 MB de RAM e abertura em ~2 s contra ~4 s.

**Fonte:** [levminer.com](https://www.levminer.com/blog/tauri-vs-electron)

**Nota:** Teste informal no Windows; no Linux usa WebKitGTK.

### Ganhos pequenos (166 em diante)

#### 166. Quantum grande do PipeWire fora do jogo
**Categoria:** energia · **Componente:** PipeWire · **Esforço:** baixo · **Risco:** baixo

No modo eco, default.clock.quantum = 1024 e max-quantum = 8192 pra música e vídeo acordarem menos a CPU.

**Ganho:** Qualitativo: quantum menor gasta mais CPU.

**Fonte:** [OneUptime: PipeWire](https://oneuptime.com/blog/post/2026-03-02-configure-pipewire-low-latency-audio-ubuntu/markdown)

**Nota:** O nula-gamer pode alternar os dois perfis.

#### 167. Fone Bluetooth não cair pro perfil de chamada
**Categoria:** áudio · **Componente:** WirePlumber · **Esforço:** baixo · **Risco:** baixo

bluetooth.autoswitch-to-headset-profile = false.

**Ganho:** Evita que abrir o microfone no jogo ou no Discord troque o LDAC pelo codec de voz.

**Fonte:** [Docs WirePlumber](https://pipewire.pages.freedesktop.org/wireplumber/daemon/configuration/bluetooth.html)

**Nota:** Usar um microfone separado.

#### 168. VKD3D_FRAME_RATE nos jogos DX12
**Categoria:** energia · **Componente:** VKD3D-Proton · **Esforço:** baixo · **Risco:** baixo

VKD3D_FRAME_RATE=60 %command% em jogo DX12 sem limitador.

**Ganho:** Limita a renderização a N fps.

**Fonte:** [README vkd3d-proton](https://github.com/HansKristian-Work/vkd3d-proton)

#### 169. Escolher o método do limitador do MangoHud
**Categoria:** jogo · **Componente:** MangoHud · **Esforço:** baixo · **Risco:** baixo

fps_limit_method=late (menos latência) ou early (quadros mais lisos).

**Fonte:** [README MangoHud](https://raw.githubusercontent.com/flightlessmango/MangoHud/master/README.md)

#### 170. VA-API no Firefox
**Categoria:** desktop · **Componente:** Firefox · **Esforço:** baixo · **Risco:** baixo

Instalar o driver VA-API do Mesa e ligar media.ffmpeg.vaapi.enabled.

**Ganho:** Tira o vídeo pesado da CPU.

**Fonte:** [Ubuntu Discourse](https://discourse.ubuntu.com/t/enabling-accelerated-video-decoding-in-firefox-on-ubuntu-21-04/22081)

**Nota:** Em vídeo FHD leve pode gastar mais energia (ver o item do mpv).

#### 171. Wine 11 em WoW64 puro
**Categoria:** jogo · **Componente:** Wine · **Esforço:** médio · **Risco:** médio

Usar Wine 11 em modo WoW64, sem as bibliotecas 32-bit do Wine.

**Ganho:** A perda de desempenho do Vulkan em WoW64 foi praticamente eliminada.

**Fonte:** [OMG! Ubuntu: Wine 11](https://www.omgubuntu.co.uk/2026/01/wine-11-0-released/amp)

**Nota:** O cliente da Steam ainda precisa de glibc e mesa 32-bit.

#### 172. lazytime no ext4
**Categoria:** armazenamento · **Componente:** ext4 · **Esforço:** baixo · **Risco:** baixo

defaults,lazytime no fstab.

**Ganho:** Mantém atime na RAM e só grava quando há outro motivo.

**Fonte:** [LWN](https://lwn.net/Articles/621046/)

#### 173. BIOS sem CSM e com Fast Boot
**Categoria:** boot · **Componente:** firmware AM4 · **Esforço:** baixo · **Risco:** baixo

Desligar CSM e ROMs legadas (RX 580 e NVMe em UEFI).

**Ganho:** Pode economizar vários segundos antes do kernel.

**Fonte:** [dev.to: boot UEFI](https://dev.to/beefedai/uefi-boot-time-optimization-micro-optimizations-and-architectural-changes-2m8m)

**Nota:** A RX 580 precisa de VBIOS com GOP.

#### 174. Sem slow start depois de conexão parada
**Categoria:** rede · **Componente:** TCP · **Esforço:** baixo · **Risco:** baixo

net.ipv4.tcp_slow_start_after_idle=0.

**Ganho:** Conexões longas (launchers, HTTP/2) não recomeçam devagar depois de uma pausa.

**Fonte:** [docs do kernel: ip-sysctl](https://docs.kernel.org/networking/ip-sysctl.html)

#### 175. sysctls de segurança que não custam nada
**Categoria:** segurança · **Componente:** sysctl · **Esforço:** baixo · **Risco:** baixo

kernel.kptr_restrict=2, kernel.dmesg_restrict=1 e kernel.unprivileged_bpf_disabled=1.

**Ganho:** Esconde endereços do kernel e bloqueia bpf() sem privilégio, sem custo.

**Fonte:** [docs do kernel: sysctl](https://docs.kernel.org/admin-guide/sysctl/kernel.html)

**Nota:** scx_lavd e bpftop rodam como root e continuam funcionando.

#### 176. THP defrag em defer+madvise
**Categoria:** memória · **Componente:** transparent hugepages · **Esforço:** baixo · **Risco:** baixo

echo defer+madvise > /sys/kernel/mm/transparent_hugepage/defrag no boot.

**Ganho:** Só quem pede página grande espera compactação; o resto fica pro khugepaged.

**Fonte:** [docs do kernel: THP](https://docs.kernel.org/7.0/admin-guide/mm/transhuge.html)

**Nota:** Complementa o madvise do nula-gamer.

#### 177. Limite de escrita pendente em bytes
**Categoria:** memória · **Componente:** writeback · **Esforço:** baixo · **Risco:** baixo

vm.dirty_background_bytes=67108864 e vm.dirty_bytes=268435456.

**Ganho:** Evita rajadas enormes de escrita que travam, como a Steam descompactando durante o jogo.

**Fonte:** [docs do kernel: vm](https://docs.kernel.org/admin-guide/sysctl/vm.html)

#### 178. vfs_cache_pressure em 50
**Categoria:** memória · **Componente:** cache de pastas e arquivos · **Esforço:** baixo · **Risco:** baixo

vm.vfs_cache_pressure=50.

**Ganho:** Mantém o cache de pastas e arquivos abertos na RAM por mais tempo.

**Fonte:** [docs do kernel: vm](https://docs.kernel.org/admin-guide/sysctl/vm.html)

**Nota:** Com zram e swappiness 180, não ir abaixo de 50.

#### 179. Desligar o NMI watchdog
**Categoria:** energia · **Componente:** kernel · **Esforço:** baixo · **Risco:** baixo

kernel.nmi_watchdog=0.

**Ganho:** O TLP usa esse valor por padrão pra economizar energia.

**Fonte:** [TLP: kernel](https://linrunner.de/tlp/settings/kernel.html)

**Nota:** Perde a detecção de travamento duro.

#### 180. Testar o governador de ociosidade teo
**Categoria:** energia · **Componente:** cpuidle · **Esforço:** baixo · **Risco:** baixo

cpuidle.governor=teo e comparar com turbostat.

**Ganho:** Escolhe o sono da CPU pelos timers; feito pra kernel sem tick fixo.

**Fonte:** [docs do kernel: cpuidle](https://docs.kernel.org/6.9/admin-guide/pm/cpuidle.html)

**Nota:** Só manter se medir ganho.

#### 181. socklog com rotação por tamanho
**Categoria:** sistema · **Componente:** logs · **Esforço:** baixo · **Risco:** baixo

socklog-void com s1000000 e n5 no config do svlogd.

**Ganho:** O log nunca passa do limite que você der, sem cron.

**Fonte:** [socklog: benefícios](https://allstar.jhuapl.edu/repo/p4/amd64/socklog/doc/benefits.html)

#### 182. snooze no lugar do cron
**Categoria:** sistema · **Componente:** agendador · **Esforço:** baixo · **Risco:** baixo

snooze-daily e snooze-weekly no runit, sem daemon de cron.

**Ganho:** Bom lugar pro fstrim e pra limpeza do xbps.

**Fonte:** [Void Handbook: cron](https://docs.voidlinux.org/config/cron.html)

#### 183. vkpurge nos kernels antigos
**Categoria:** sistema · **Componente:** kernel · **Esforço:** baixo · **Risco:** baixo

vkpurge rm all depois de confirmar que o kernel novo sobe.

**Ganho:** Libera disco e deixa as atualizações de módulo mais rápidas.

**Fonte:** [Void Handbook: kernel](https://docs.voidlinux.org/config/kernel.html)

**Nota:** Manter o atual e um anterior.

#### 184. oha pra testar carga HTTP
**Categoria:** ferramentas · **Componente:** ab / hey · **Esforço:** baixo · **Risco:** baixo

Usar oha, com tela ao vivo, pra testar serviços locais.

**Ganho:** Usado aqui pra medir o miniserve.

**Fonte:** [README oha](https://raw.githubusercontent.com/hatoo/oha/master/README.md)

#### 185. lychee pra checar links da documentação
**Categoria:** ferramentas · **Componente:** markdown-link-check · **Esforço:** baixo · **Risco:** baixo

Rodar lychee no CI da documentação do Nula.

**Ganho:** Assíncrono, binário único e com limite por site.

**Fonte:** [README lychee](https://docs.rs/crate/lychee/0.24.1/source/README.md)

#### 186. atuin pro histórico do shell
**Categoria:** ferramentas · **Componente:** histórico do bash · **Esforço:** baixo · **Risco:** baixo

Guardar o histórico em SQLite com atuin.

**Ganho:** Sem limite de tamanho e busca rápida mesmo com anos de histórico.

**Fonte:** [atuin.sh](https://atuin.sh/atuin-vs-fzf/)

**Nota:** Deixar a sincronização desligada.

#### 187. just pros atalhos do repositório
**Categoria:** ferramentas · **Componente:** Makefile usado como atalho · **Esforço:** baixo · **Risco:** baixo

Trocar alvos .PHONY por um justfile.

**Ganho:** Parâmetros, just --list e nada de .PHONY.

**Fonte:** [Atomic Object](https://spin.atomicobject.com/just-task-runner/)

**Nota:** Não faz build incremental como o make.

#### 188. bandwhich pra ver a rede por programa
**Categoria:** rede · **Componente:** nethogs / iftop · **Esforço:** baixo · **Risco:** baixo

Usar bandwhich pra ver quanto cada programa usa de banda.

**Fonte:** [README bandwhich](https://docs.rs/crate/bandwhich/latest/source/README.md)

**Nota:** Precisa de root.

#### 189. trippy no lugar de mtr e traceroute
**Categoria:** rede · **Componente:** mtr · **Esforço:** baixo · **Risco:** baixo

Usar trippy pra ver rota e latência até servidores de jogo.

**Ganho:** Junta traceroute e ping numa tela só.

**Fonte:** [docs.rs: trippy](https://docs.rs/crate/trippy/0.6.0)

#### 190. rathole pra expor serviço de casa
**Categoria:** rede · **Componente:** frp / ngrok · **Esforço:** baixo · **Risco:** médio

Usar rathole pra abrir um serviço do PC pela internet por um servidor próprio.

**Ganho:** Binário de ~500 KiB, feito pra máquinas pequenas.

**Fonte:** [README rathole](https://github.com/rapiz1/rathole)

#### 191. Firecracker pra máquinas virtuais leves
**Categoria:** sistema · **Componente:** QEMU pra testes · **Esforço:** médio · **Risco:** médio

Usar Firecracker pra subir VMs de teste do Nula (por exemplo, testar pacotes).

**Ganho:** Boot em até 125 ms e até 5 MiB de memória pro monitor da VM, segundo a especificação.

**Fonte:** [Firecracker: SPECIFICATION](https://github.com/firecracker-microvm/firecracker/blob/main/SPECIFICATION.md)

**Nota:** Sem interface gráfica; não serve pra testar o niri.

#### 192. gst-plugins-rs no GStreamer
**Categoria:** desktop · **Componente:** plugins GStreamer em C · **Esforço:** baixo · **Risco:** baixo

Instalar gst-plugins-rs pra AV1 com dav1d e vídeo em apps GTK4.

**Fonte:** [BLFS](https://www.linuxfromscratch.org/blfs/view/svn/multimedia/gst-plugins-rs.html)

#### 193. Luz noturna com wl-gammarelay-rs
**Categoria:** desktop · **Componente:** gammastep / wlsunset · **Esforço:** baixo · **Risco:** baixo

Controlar temperatura de cor e brilho por D-Bus, ligado a atalho do niri.

**Ganho:** Uma thread só e nenhuma dependência.

**Fonte:** [wl-gammarelay-rs](https://github.com/MaxVerevkin/wl-gammarelay-rs)

**Nota:** Horário automático fica pra um script.

#### 194. rmpc como cliente do MPD
**Categoria:** desktop · **Componente:** ncmpcpp · **Esforço:** baixo · **Risco:** baixo

Usar rmpc no terminal.

**Ganho:** Capa do álbum, letra sincronizada e visualizador.

**Fonte:** [docs.rs: rmpc](https://docs.rs/crate/rmpc/latest/source/README.md)

#### 195. Papers como leitor de PDF
**Categoria:** desktop · **Componente:** Evince · **Esforço:** baixo · **Risco:** baixo

Usar o Papers (fork do Evince em GTK4 com partes em Rust).

**Ganho:** Mais responsivo, com modo noturno e anotações.

**Fonte:** [It's FOSS](https://itsfoss.com/news/gnome-papers-hands-on.md)

**Nota:** O zathura (C) é mais leve.

#### 196. Satty pra anotar capturas
**Categoria:** desktop · **Componente:** swappy / Flameshot · **Esforço:** baixo · **Risco:** baixo

grim e slurp mandando pro satty.

**Ganho:** Setas, texto e corte desenhados na GPU.

**Fonte:** [LinuxLinks](https://www.linuxlinks.com/satty-modern-screenshot-annotation-tool/)

#### 197. Helvum como painel de ligações do PipeWire
**Categoria:** áudio · **Componente:** qpwgraph · **Esforço:** baixo · **Risco:** baixo

Ligar áudio, vídeo e MIDI entre apps pelo Helvum.

**Fonte:** [LinuxLinks](https://www.linuxlinks.com/helvum-graphical-patchbay-pipewire/)

#### 198. RustDesk pra acesso remoto
**Categoria:** desktop · **Componente:** AnyDesk / TeamViewer · **Esforço:** baixo · **Risco:** médio

Usar o RustDesk, aberto e com servidor próprio.

**Ganho:** Suporta vários monitores com escalas diferentes no Wayland.

**Fonte:** [It's FOSS](https://itsfoss.com/news/rustdesk-multi-scaled-display-support.md)

**Nota:** Mira KDE e GNOME; conferir no niri.

#### 199. Warp pra mandar arquivos
**Categoria:** desktop · **Componente:** pendrive / nuvem · **Esforço:** baixo · **Risco:** baixo

Mandar arquivos entre aparelhos com o Warp, por código de palavras ou QR.

**Ganho:** Criptografado e direto pela rede local quando dá.

**Fonte:** [apps.gnome.org: Warp](https://apps.gnome.org/Warp)

#### 200. cargo audit no CI
**Categoria:** segurança · **Componente:** dependências Rust · **Esforço:** baixo · **Risco:** baixo

Rodar cargo audit em todo PR do repositório, contra a base RustSec.

**Ganho:** Avisa de crate com falha conhecida antes de virar pacote.

**Fonte:** [RustSec](https://rustsec.org/)

**Nota:** Complementa o cargo-vet da lista.

## 201 a 263: medido aqui (ISO, memória, scripts, backup, Python, JS)

#### 201. SWC no lugar do terser pra minificar JS
**Categoria:** ferramentas · **Componente:** terser · **Esforço:** baixo · **Risco:** baixo

Na hora de minificar JavaScript (apps próprios do Nula, páginas, extensões), usar swc minify em vez do terser.

**Ganho:** rollup.js de 1,04 MB: swc em 0,27 a 0,32 s contra 3,3 a 3,9 s do terser (cerca de 12x), e saída 1% menor (487.567 contra 492.213 bytes).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Item diferente do SWC no lugar do Babel: aqui é só a minificação.

#### 202. rolldown no lugar do rollup
**Categoria:** ferramentas · **Componente:** rollup + plugins resolve/commonjs/json · **Esforço:** baixo · **Risco:** médio

Empacotar JS com rolldown, que aceita a mesma config do rollup na maior parte dos casos.

**Ganho:** Empacotar @babel/core + preset-env: 486 ms e 220 MB de RAM contra 4.755 ms e 359 MB do rollup (9,8x mais rápido), saída de 2,39 MB contra 2,65 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Plugins muito específicos do rollup podem não funcionar.

#### 203. pydantic v2 nos scripts Python
**Categoria:** ferramentas · **Componente:** pydantic v1 · **Esforço:** médio · **Risco:** médio

Subir os scripts e serviços Python que validam dados pro pydantic 2 (núcleo em Rust).

**Ganho:** Criar e validar 200 mil objetos: 895 ms no v2 contra 1.695 ms no v1 (1,9x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** A API mudou em pontos; o v2 tem camada de compatibilidade pydantic.v1.

#### 204. orjson no lugar do json nos scripts
**Categoria:** ferramentas · **Componente:** json da biblioteca padrão · **Esforço:** baixo · **Risco:** baixo

Nos scripts que leem ou escrevem JSON grande, usar orjson (Rust).

**Ganho:** JSON de 37 MB: escrever em 61 ms contra 405 ms (6,6x); ler em 417 ms contra 612 ms (1,5x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** orjson devolve bytes, não str, ao escrever.

#### 205. ruff format no lugar do black
**Categoria:** ferramentas · **Componente:** black · **Esforço:** baixo · **Risco:** baixo

Formatar o Python do sistema com ruff format, que segue o estilo do black.

**Ganho:** Checagem de formato na primeira vez: 0,94 s contra 39 s do black (91 MB de RAM no black).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com cache quente o black também fica rápido; o ganho é na primeira vez e no CI.

#### 206. mdBook no lugar do MkDocs
**Categoria:** ferramentas · **Componente:** MkDocs (Python) · **Esforço:** médio · **Risco:** baixo

Gerar a documentação do Nula com mdBook.

**Ganho:** 300 páginas: 383 ms e 35,6 MB contra 2.067 ms e 50,6 MB do MkDocs (5,4x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Os temas e plugins do MkDocs não passam direto.

#### 207. fcp pra copiar pastas com muitos arquivos
**Categoria:** ferramentas · **Componente:** cp -r · **Esforço:** baixo · **Risco:** baixo

Pra copiar árvores com milhares de arquivos pequenos, usar fcp.

**Ganho:** Pasta de 31 mil arquivos: 362, 451 e 656 ms contra 786, 979 e 1.313 ms do cp -r (cerca de 2x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Num arquivo grande só o fcp foi mais lento (324 contra 234 ms); manter cp pra isso.

#### 208. squashfs da ISO em zstd em vez de xz
**Categoria:** boot · **Componente:** ISO live (mklive / mksquashfs) · **Esforço:** baixo · **Risco:** baixo

Gerar o squashfs da ISO com -comp zstd -Xcompression-level 19 em vez de xz.

**Ganho:** 903 MB de bibliotecas: zstd 19 deu 276 MB contra 253 MB do xz (9% maior), mas extrair tudo levou 0,91 s contra 6,14 s (6,7x mais rápido). Na ISO live isso é cada programa abrindo mais rápido.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido com o arquivo já no cache; num pendrive lento a diferença de tamanho pesa um pouco mais.

#### 209. zram com lz4 e recompressão em zstd das páginas paradas
**Categoria:** memória · **Componente:** zram (CONFIG_ZRAM_MULTI_COMP) · **Esforço:** médio · **Risco:** médio

Usar lz4 como algoritmo principal do zram e zstd como segundo: echo "algo=zstd priority=1" > /sys/block/zram0/recomp_algorithm, e de tempos em tempos marcar as páginas paradas e rodar echo "type=idle priority=1" > /sys/block/zram0/recompress.

**Ganho:** 600 MB de memória real de processos (pandas e node), página a página: lz4 comprime a 906 MB/s e descomprime a 2.561 MB/s com razão 3,9x; zstd fica em 296 e 744 MB/s com razão 9,1x. O jogo pega a velocidade do lz4 e o que fica parado ganha a razão do zstd.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon); [Documentação do kernel: zram](https://docs.kernel.org/admin-guide/blockdev/zram.html)

**Nota:** Muda a escolha do nula-tune (zstd direto). Medido em Python, então as velocidades absolutas são menores que no kernel; a proporção é o que conta.

#### 210. locale C nos scripts que ordenam e comparam
**Categoria:** sistema · **Componente:** sort e afins · **Esforço:** baixo · **Risco:** baixo

Nos scripts do sistema que ordenam ou comparam texto que não é pra pessoa ler, rodar com LC_ALL=C.

**Ganho:** sort de 5 milhões de linhas: 1,15 s em C, 1,79 s em C.UTF-8 e 3,35 s em pt_BR.UTF-8 (2,9x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** A ordem muda (maiúsculas antes, acentos no fim); não usar onde a pessoa vê o resultado.

#### 211. Backups e tarballs em zstd -T0 em vez de gzip
**Categoria:** armazenamento · **Componente:** tar + gzip · **Esforço:** baixo · **Risco:** baixo

Nos backups e exportações do sistema, usar tar --zstd (ou zstd -T0 -3).

**Ganho:** /usr/share (313 MB): zstd -T0 -3 em 0,60 s e 101 MB contra gzip em 13,3 s e 110 MB (22x mais rápido e menor). Descompactar: 0,33 s contra 1,90 s.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Fora do xbps (o zstd no xbps é outro item, de outra tarefa).

#### 212. xz sempre com -T0 quando precisar de xz
**Categoria:** armazenamento · **Componente:** xz · **Esforço:** baixo · **Risco:** baixo

Onde o formato tem que ser xz (fontes, imagens), chamar xz -T0.

**Ganho:** /usr/share: 33,6 s contra 128,3 s (3,8x), arquivo 1% maior. Descompactar o que foi feito com -T0: 1,45 s contra 4,73 s.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Descompactar em paralelo usou 238 MB de RAM contra 12 MB.

#### 213. Scripts do sistema em sh (dash), não bash
**Categoria:** sistema · **Componente:** scripts de serviço e utilitários · **Esforço:** baixo · **Risco:** baixo

Escrever os scripts do Nula em sh puro e rodar com dash; deixar bash só pro terminal.

**Ganho:** Laço de 1 milhão de passos: 1,17 s no dash contra 3,71 s no bash (3,2x). Abrir: 1 ms contra 2 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Coisas do bash ([[ ]], arrays) não funcionam no dash.

#### 214. mawk como awk do sistema
**Categoria:** sistema · **Componente:** gawk · **Esforço:** baixo · **Risco:** baixo

Se o awk padrão for o gawk, apontar /usr/bin/awk pro mawk nos scripts que processam muita linha.

**Ganho:** Somar coluna e contar grupos em 5 milhões de linhas: 545 ms contra 983 ms (1,8x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Extensões do gawk (gensub, arrays de arrays) não existem no mawk; o frawk é pra awk pesado.

#### 215. git: untrackedCache, manyFiles e índice v4
**Categoria:** ferramentas · **Componente:** git em repositórios grandes · **Esforço:** baixo · **Risco:** baixo

Nos repositórios grandes (void-packages, fontes do Nula): git config core.untrackedCache true, feature.manyFiles true.

**Ganho:** git status em 31 mil arquivos: 44 ms contra 82 ms (1,9x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

#### 216. SQLite em WAL com synchronous=NORMAL
**Categoria:** armazenamento · **Componente:** bancos SQLite dos apps do Nula · **Esforço:** baixo · **Risco:** baixo

Nos programas do Nula que usam SQLite, abrir com PRAGMA journal_mode=WAL e synchronous=NORMAL.

**Ganho:** 20 mil gravações, uma por transação: 0,23 s contra 10,99 s no modo padrão (48x). Só WAL já dá 1,29 s.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com NORMAL, uma queda de energia pode perder as últimas transações, mas não corrompe o banco.

#### 217. ccache no nula-build pra código C
**Categoria:** ferramentas · **Componente:** compilação de C/C++ · **Esforço:** baixo · **Risco:** baixo

Ligar ccache nas recompilações de pacotes em C do nula-build.

**Ganho:** 300 arquivos C: 0,30 s com cache quente contra 2,03 s sem (6,9x); a primeira vez custa 3,79 s.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só ganha em recompilação; o sccache cobre o Rust.

#### 218. Ninja (ou samurai) em vez de make nos projetos CMake
**Categoria:** ferramentas · **Componente:** make · **Esforço:** baixo · **Risco:** baixo

Gerar os builds CMake do Nula com -G Ninja.

**Ganho:** Build sem nada mudado (300 arquivos): 6 ms no ninja contra 96 ms no make (16x); pelo cmake --build, 15 contra 106 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O xbps-src já usa ninja em muitos pacotes; isso é pros projetos próprios.

#### 219. /tmp em tmpfs
**Categoria:** armazenamento · **Componente:** /tmp no disco · **Esforço:** baixo · **Risco:** baixo

Garantir a linha tmpfs /tmp tmpfs defaults,nosuid,nodev 0 0 no fstab do instalador do Nula.

**Ganho:** Criar e apagar 20 mil arquivos pequenos: 0,25 s em tmpfs contra 0,55 s no disco (2,2x), e sem gasto de escrita no SSD.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Usa RAM; com 16 GB e zram não pesa. Conferir se o fstab do instalador já traz.

#### 220. TypeScript 7 (compilador nativo) no lugar do tsc em JS
**Categoria:** ferramentas · **Componente:** TypeScript 5 · **Esforço:** baixo · **Risco:** médio

Checar tipos dos projetos TypeScript do Nula com o TypeScript 7, que é o compilador reescrito em código nativo.

**Ganho:** 600 arquivos .ts em modo strict: 412 ms e 158 MB contra 2.558 ms e 294 MB do TypeScript 5.9 (6,2x mais rápido, 46% menos RAM).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Plugins da API antiga do compilador ainda estão mudando.

#### 221. pnpm no lugar do npm
**Categoria:** ferramentas · **Componente:** npm · **Esforço:** baixo · **Risco:** baixo

Instalar dependências JS com pnpm, que guarda cada pacote uma vez só no disco e liga nos projetos.

**Ganho:** 3 projetos com as mesmas dependências: 82 MB no disco contra 210 MB (−61%) e 2,7 s contra 10,7 s pra instalar (3,9x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pacotes que dependem de node_modules achatado podem precisar de ajuste.

#### 222. vips no lugar do ImageMagick pra miniaturas
**Categoria:** desktop · **Componente:** ImageMagick · **Esforço:** baixo · **Risco:** baixo

Gerar miniaturas (gerenciador de arquivos, galeria, papel de parede) com vipsthumbnail ou libvips.

**Ganho:** Foto 4000x3000 pra 256 px: 69 ms e 42,6 MB contra 127 ms e 113 MB do convert. 20 fotos: 1,41 s contra 2,63 s.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

#### 223. msgspec pra ler e validar JSON nos serviços Python
**Categoria:** ferramentas · **Componente:** pydantic / json + validação à mão · **Esforço:** médio · **Risco:** baixo

Nos serviços Python do Nula que recebem JSON (APIs locais, configs), decodificar e validar com msgspec.

**Ganho:** 200 mil objetos: 121 ms contra 520 ms do pydantic 2 (4,3x) e mais rápido até que só o json.loads sem validar (173 ms).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Os modelos viram msgspec.Struct; não tem todos os validadores do pydantic.

#### 224. DuckDB pra consultar CSV e Parquet direto
**Categoria:** ferramentas · **Componente:** pandas · **Esforço:** baixo · **Risco:** baixo

Pra perguntas rápidas em arquivos de dados (logs, resultados do nula-bench), rodar SQL direto no arquivo com DuckDB.

**Ganho:** Filtrar e agrupar um CSV de 3 milhões de linhas: 158 ms contra 335 ms do pandas (2,1x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O Polars é o outro caminho; o DuckDB serve melhor quem pensa em SQL.

#### 225. commit-graph nos repositórios grandes
**Categoria:** ferramentas · **Componente:** git · **Esforço:** baixo · **Risco:** baixo

Rodar git commit-graph write --reachable --changed-paths (ou git maintenance start) no void-packages e no repo do Nula.

**Ganho:** Contar 20 mil commits: 13 ms contra 70 ms sem o commit-graph (5,4x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

#### 226. strip nos programas instalados com cargo install
**Categoria:** armazenamento · **Componente:** ~/.cargo/bin · **Esforço:** baixo · **Risco:** baixo

Instalar ferramentas Rust com CARGO_PROFILE_RELEASE_STRIP=true (ou passar strip nos binários).

**Ganho:** 28 ferramentas instaladas aqui: 240,6 MB para 167,1 MB (−31%).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Perde os nomes de função no backtrace; pro sistema o nula-build já cuida disso.

#### 227. svgo nos ícones SVG do tema do Nula
**Categoria:** desktop · **Componente:** ícones SVG · **Esforço:** baixo · **Risco:** baixo

Passar svgo nos ícones e imagens SVG do tema antes de empacotar.

**Ganho:** ~2 mil ícones: 3,43 MB para 2,01 MB (−41%) em 3,6 s.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Conferir à vista alguns ícones; o svgo pode mexer em coisa que o tema usa por CSS.

#### 228. uvloop nos serviços Python com asyncio
**Categoria:** ferramentas · **Componente:** laço padrão do asyncio · **Esforço:** baixo · **Risco:** baixo

Nos serviços Python do Nula que usam asyncio (APIs locais, ponte com o niri), rodar com uvloop.run(main()).

**Ganho:** Eco local com 50 clientes e 200 mil mensagens: 1,80 s contra 6,1 a 6,3 s do asyncio (3,4x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

#### 229. granian no lugar do uvicorn nos serviços web Python
**Categoria:** rede · **Componente:** uvicorn · **Esforço:** baixo · **Risco:** médio

Servir os apps ASGI do Nula (painéis locais) com granian.

**Ganho:** 20 mil pedidos com 50 conexões: 42.600 pedidos/s contra 7.464 do uvicorn (5,7x); o mais lento levou 25 ms contra 157 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Usou mais RAM: ~72 MB somando o processo filho, contra 30 MB do uvicorn.

#### 230. selectolax no lugar do BeautifulSoup
**Categoria:** ferramentas · **Componente:** BeautifulSoup + lxml · **Esforço:** baixo · **Risco:** baixo

Nos scripts que leem HTML (raspar páginas de driver, notícias de pacote), usar selectolax com o motor lexbor.

**Ganho:** 100 páginas com 2 mil links: 223 ms contra 7.989 ms (36x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Usar selectolax.lexbor; o motor antigo (modest) foi abandonado.

#### 231. Parquet com zstd pros dados de medição
**Categoria:** armazenamento · **Componente:** CSV · **Esforço:** baixo · **Risco:** baixo

Guardar os resultados do nula-bench e outros dados tabulares em Parquet com zstd.

**Ganho:** 3 milhões de linhas: 26 MB contra 71 MB do CSV (−63%), e ler levou 75 ms contra 92 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Não abre num editor de texto; exportar CSV só quando alguém pedir.

#### 232. igzip pra descompactar .gz
**Categoria:** armazenamento · **Componente:** gzip -d · **Esforço:** baixo · **Risco:** baixo

Onde o arquivo já vem em gzip (fontes, imagens de disco, logs antigos), descompactar com igzip (ISA-L).

**Ganho:** 110 MB de .gz: 477 ms contra 1.888 ms do gzip (4x), com 12 MB de RAM; o libdeflate deu 595 ms mas usou 425 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pra compactar, o igzip foi 15x mais rápido mas o arquivo saiu 15% maior; ali o crabz e o zstd servem melhor.

#### 233. Arquivos de longo prazo em zstd -19 --long no lugar do xz
**Categoria:** armazenamento · **Componente:** xz · **Esforço:** baixo · **Risco:** baixo

Pra arquivar (backups antigos, imagens de referência), usar zstd -T0 -19 --long=27.

**Ganho:** /usr/share (313 MB): 76 MB, quase igual aos 74 a 75 MB do xz, e descompacta em 0,50 s contra 4,73 s do xz (9,5x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Compactar demora (55 s) e descompactar com --long usa 133 MB de RAM.

#### 234. XBPS_MAKEJOBS com todas as threads no nula-build
**Categoria:** ferramentas · **Componente:** xbps-src · **Esforço:** baixo · **Risco:** baixo

No etc/conf do xbps-src do Nula, pôr XBPS_MAKEJOBS=12 (as 12 threads do 4600G).

**Ganho:** 300 arquivos C aqui com 4 núcleos: 2,04 s com -j4 contra 8,64 s com -j1 (4,2x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Hoje só o script de teste do perfil usa 4; o padrão do xbps-src é um job só.

### Ganhos pequenos (235 em diante)

#### 235. rtoml pra ler TOML grande
**Categoria:** ferramentas · **Componente:** tomllib da biblioteca padrão · **Esforço:** baixo · **Risco:** baixo

Onde um script lê muitos arquivos TOML (configs, manifestos de pacote), usar rtoml.

**Ganho:** TOML de 4,3 MB: 237 ms contra 1.469 ms do tomllib (6,2x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pra um config pequeno a diferença some.

#### 236. ouch pra compactar e descompactar qualquer formato
**Categoria:** ferramentas · **Componente:** tar + gzip/xz/zip · **Esforço:** baixo · **Risco:** baixo

Usar ouch com um comando só pra tar.gz, zip, zst e outros.

**Ganho:** tar.gz de 31 mil arquivos: 4,06 s contra 10,7 s do tar czf (2,6x), arquivo 3% maior.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O ganho vem da compressão em paralelo, a mesma ideia do crabz.

#### 237. fastmod pra trocar texto em muitos arquivos
**Categoria:** ferramentas · **Componente:** find + sed -i · **Esforço:** baixo · **Risco:** baixo

Pra renomear algo no repositório inteiro, usar fastmod.

**Ganho:** 19 ms contra 142 ms do find + sed -i, olhando até mais arquivos que o sed.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

#### 238. hexyl pra ver binário
**Categoria:** ferramentas · **Componente:** od / hexdump · **Esforço:** baixo · **Risco:** baixo

Usar hexyl pra olhar arquivos binários no terminal.

**Ganho:** 20 MB sem cor: 0,30 s contra 1,90 s do od (6x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só uso interativo.

#### 239. lbzip2 no lugar do bzip2
**Categoria:** armazenamento · **Componente:** bzip2 · **Esforço:** baixo · **Risco:** baixo

Ligar lbzip2 como bzip2 do sistema (mesmo formato, várias threads).

**Ganho:** /usr/share: 4,5 s com lbzip2 (98 MB).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O bzip2 de uma thread ainda estava rodando no fim do teste; o zstd é melhor pra arquivo novo.

#### 240. exec no fim dos scripts run do runit
**Categoria:** sistema · **Componente:** serviços runit · **Esforço:** baixo · **Risco:** baixo

Terminar cada script run com exec programa, pra não deixar um shell parado na frente do serviço.

**Ganho:** Cada shell parado custa ~2 MB de RSS (376 KB de PSS no dash) e um processo a mais na árvore.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O runit também só manda sinal certo pro serviço quando há exec.

#### 241. MALLOC_ARENA_MAX=2 nos serviços com muitas threads que ficam ligados
**Categoria:** memória · **Componente:** glibc malloc · **Esforço:** baixo · **Risco:** médio

Pros daemons em C/C++ com muitas threads e que passam o dia parados, pôr MALLOC_ARENA_MAX=2 no env do runit.

**Ganho:** 16 threads alocando: 208 MB de RSS contra 266 MB (−22%), mas 65% mais lento.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Não usar em nada que precise de velocidade; nos programas Rust do Nula o alocador já é outro.

#### 242. plocate pra achar arquivo pelo nome
**Categoria:** ferramentas · **Componente:** find / e mlocate · **Esforço:** baixo · **Risco:** baixo

Instalar plocate e rodar o updatedb pelo snooze uma vez por dia.

**Ganho:** Achar um nome no sistema todo: 3 ms contra 612 ms do find /.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Comparado com o find; contra o mlocate a diferença é menor e não foi medida aqui.

#### 243. node --run no lugar do npm run
**Categoria:** ferramentas · **Componente:** npm run · **Esforço:** baixo · **Risco:** baixo

Chamar scripts do package.json com node --run (Node 22 ou mais novo).

**Ganho:** Script vazio: 6 ms e 19,5 MB contra 117 ms e 62,6 MB do npm run (19x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Não roda os ganchos pre e post do npm.

#### 244. Bun pra scripts JS curtos
**Categoria:** ferramentas · **Componente:** node · **Esforço:** baixo · **Risco:** médio

Pra script JS que abre e fecha rápido (atalhos, ganchos do niri), rodar com bun.

**Ganho:** Abrir e imprimir: 5 ms e 19 MB contra 32 ms e 42,5 MB do node (6x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Compatibilidade com módulos do node não é total; testar cada script.

#### 245. pngquant nos PNG de interface
**Categoria:** desktop · **Componente:** PNG da interface e papéis de parede pequenos · **Esforço:** baixo · **Risco:** baixo

Passar pngquant --quality 70-95 nos PNG de interface do Nula.

**Ganho:** 20 PNG: 428 KB para 154 KB (−64%).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Tem perda; não usar em captura de tela nem foto.

#### 246. Capturas de tela em WebP sem perda
**Categoria:** desktop · **Componente:** PNG · **Esforço:** baixo · **Risco:** baixo

Salvar as capturas do Satty/grim em WebP sem perda (cwebp -lossless).

**Ganho:** Imagem 1920x1080: 122 KB em WebP sem perda contra 232 KB em PNG (−47%) e 188 KB em PNG com oxipng; JPEG XL sem perda deu 129 KB e levou o dobro do tempo.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Imagem de teste sintética; em capturas com muito texto a diferença costuma crescer.

#### 247. dav1d como decodificador de AV1
**Categoria:** gráficos · **Componente:** libaom · **Esforço:** baixo · **Risco:** baixo

Garantir que mpv e ffmpeg usem o dav1d pra AV1 (vídeo da internet), já que a RX 580 não decodifica AV1 no hardware.

**Ganho:** 10 s de 1080p60: 2,2 s e 106 MB contra 6,2 s e 283 MB do libaom (2,8x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O ffmpeg já prefere o dav1d quando está compilado com ele; é pra conferir no pacote.

#### 248. bash-completion só no bash interativo de quem usa
**Categoria:** sistema · **Componente:** bash · **Esforço:** baixo · **Risco:** baixo

Se alguém usar bash no terminal, carregar o bash-completion sob demanda e não no /etc/bash.bashrc global.

**Ganho:** Abrir um bash interativo: 10 ms com bash-completion contra 2 ms sem.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** No Nula o shell interativo é o fish; isso vale pra contas que fiquem no bash.

#### 249. rsync pra espelhar pastas
**Categoria:** armazenamento · **Componente:** cp -a · **Esforço:** baixo · **Risco:** baixo

Pra manter uma cópia de pasta em dia (biblioteca de jogos no segundo disco, projetos), usar rsync -a em vez de copiar tudo de novo.

**Ganho:** 31 mil arquivos sem mudança: 0,35 s contra 1,68 s do cp -a (4,8x), e não regrava nada no SSD.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com --delete apaga o que sumiu da origem; usar com cuidado.

#### 250. Noto só nas línguas usadas
**Categoria:** desktop · **Componente:** fontes Noto completas · **Esforço:** baixo · **Risco:** baixo

Instalar só as fontes Noto das línguas que a pessoa usa, sem o pacote CJK inteiro.

**Ganho:** As Noto ocupam 143 MB aqui; com elas são 404 fontes no fontconfig contra 8 só com DejaVu, e escolher a fonte padrão levou 7 ms contra 5 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Sem CJK, texto chinês e japonês aparece como quadradinhos.

#### 251. Scripts Python do sistema com python3 -I -S
**Categoria:** sistema · **Componente:** python3 · **Esforço:** baixo · **Risco:** baixo

Nos scripts do Nula que só usam a biblioteca padrão, usar #!/usr/bin/python3 -I -S.

**Ganho:** Abrir o Python: 9 ms contra 14 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com -S os pacotes instalados à parte não carregam.

#### 252. Helix como editor no terminal
**Categoria:** desktop · **Componente:** Neovim com muitos plugins · **Esforço:** baixo · **Risco:** baixo

Pra edição rápida, usar o Helix, que já vem com multicursor, tree-sitter e LSP.

**Fonte:** [blog-2kp](https://blog-2kp.pages.dev/blog/helix-vs-neovim)

**Nota:** Ainda sem plugins.

#### 253. Neovide como janela do Neovim
**Categoria:** desktop · **Componente:** nvim-qt · **Esforço:** baixo · **Risco:** baixo

Usar o Neovide pra rolagem suave sem mudar a config.

**Fonte:** [neovide.dev](https://neovide.dev/features.html)

**Nota:** Gasta mais RAM e GPU que o nvim no terminal.

#### 254. Ringboard como histórico da área de transferência
**Categoria:** desktop · **Componente:** cliphist · **Esforço:** médio · **Risco:** médio

Usar o Ringboard como histórico de clipboard.

**Ganho:** Até ~1 milhão de entradas com pouca memória ativa (usa mmap).

**Fonte:** [Ringboard](https://github.com/SUPERCILEX/clipboard-history)

**Nota:** Precisa de serviço runit de usuário.

#### 255. broot pra navegar em árvores grandes
**Categoria:** ferramentas · **Componente:** tree · **Esforço:** baixo · **Risco:** baixo

Usar broot pra explorar pastas grandes.

**Ganho:** 12 MB de RAM com 3,5 mil arquivos, contra 43 MB do ranger.

**Fonte:** [wiki clifm: Performance](https://github.imc.re/leo-arch/clifm/wiki/Performance)

**Nota:** Falhou no teste com 100 mil arquivos.

#### 256. kondo pra limpar pastas de build
**Categoria:** ferramentas · **Componente:** target/ e node_modules · **Esforço:** baixo · **Risco:** baixo

Rodar kondo pra apagar artefatos de projetos parados.

**Ganho:** Libera vários GB em máquina de programação.

**Fonte:** [README kondo](https://github.com/tbillington/kondo/)

#### 257. Jujutsu (jj) por cima do git
**Categoria:** ferramentas · **Componente:** fluxo do git · **Esforço:** médio · **Risco:** baixo

Usar jj no mesmo repositório git, com desfazer de qualquer operação.

**Fonte:** [jj: comparação com git](https://github.com/martinvonz/jj/blob/main/docs/git-comparison.md)

#### 258. procs pro uso interativo
**Categoria:** ferramentas · **Componente:** ps · **Esforço:** baixo · **Risco:** baixo

Usar procs no dia a dia, mantendo o ps nos scripts.

**Ganho:** Mostra portas e árvore de processos.

**Fonte:** [It's FOSS](https://itsfoss.com/procs)

#### 259. espanso como expansor de texto
**Categoria:** desktop · **Componente:** autokey (Python) · **Esforço:** baixo · **Risco:** baixo

Usar espanso pros atalhos de texto no sistema todo.

**Fonte:** [LinuxLinks](https://www.linuxlinks.com/espanso-smart-efficient-text-expander)

**Nota:** No Wayland precisa de permissões específicas.

#### 260. Arti como cliente Tor
**Categoria:** segurança · **Componente:** tor (C) · **Esforço:** baixo · **Risco:** médio

Se usar Tor, preferir o Arti (Tor em Rust).

**Fonte:** [Tor Project: Arti](https://tpo.pages.torproject.net/core/arti/)

#### 261. Escala inteira pros jogos pixelados
**Categoria:** gráficos · **Componente:** Proton · **Esforço:** baixo · **Risco:** baixo

WINE_FULLSCREEN_INTEGER_SCALING=1 %command%.

**Ganho:** Pixels nítidos ao aumentar.

**Fonte:** [README Proton](https://github.com/ValveSoftware/Proton)

#### 262. Cache de shader do Wine fora da pasta do jogo
**Categoria:** jogo · **Componente:** DXVK/VKD3D fora da Steam · **Esforço:** baixo · **Risco:** baixo

Apontar DXVK_SHADER_CACHE_PATH e VKD3D_SHADER_CACHE_PATH pra ~/.cache.

**Ganho:** Junta os caches num lugar e evita perder ao mover o jogo.

**Fonte:** [README vkd3d-proton](https://github.com/HansKristian-Work/vkd3d-proton)

**Nota:** O Proton da Steam já faz isso por jogo.

#### 263. Descarregar abas com pouca memória no Firefox
**Categoria:** desktop · **Componente:** Firefox · **Esforço:** baixo · **Risco:** baixo

browser.tabs.unloadOnLowMemory=true.

**Ganho:** Menos travamentos do navegador na Nightly.

**Fonte:** [Mozilla Hacks](https://hacks.mozilla.org/2021/10/tab-unloading-in-firefox-93/)

**Nota:** Suporte no Linux não confirmado.

## O que não vale a pena

- **x86-64-v3 sozinho:** medido: 0,94x a 0,99x, sem ganho
- **Reescrever o runit em Rust:** o runit já é minúsculo; ganho de boot desprezível
- **Driver amdgpu em Rust:** não existe e não é viável; o RADV/ACO em C++ é o que roda o jogo
- **Shell Rust como /bin/sh:** dash continua mais leve pra scripts
- **youki no lugar do runc/crun:** o crun em C faz o ciclo em 47 ms; youki 111 ms
- **rav1d no lugar do dav1d:** ~5% mais lento que o dav1d
- **uutils findutils e diffutils:** ainda incompletos
- **rnvme e rnull:** sem ganho pra desktop
- **scx_p2dq:** só 2 CCX no 4600G
- **Drivers AMD em Rust:** não existem
- **CET/shadow stack:** não tem no Zen 2
- **eza no lugar do ls:** mais lento
- **Hickory DNS como resolvedor recursivo:** ainda não está pronto
- **Páginas grandes no mimalloc:** sem ganho medido (343 ms × 339 ms)
- **hck e choose no lugar do cut:** medido aqui: cut 69 ms, hck 76 ms, awk 111 ms, choose 169 ms num CSV de 1 milhão de linhas. O ganho do README não apareceu
- **xcp no lugar do cp:** medido aqui: arquivo de 427 MB em 328 ms contra 244 ms do cp; pasta de 31 mil arquivos empatou. Só ganha em NFS
- **zellij no lugar do tmux:** ~80 MB por sessão contra ~6 MB do tmux
- **skim no lugar do fzf:** mesmo tempo com 100 mil itens, mas 92,5 MB contra 36,7 MB de RAM
- **bottom no lugar do btop:** ~1% de CPU parado contra 0,5% do btop
- **nushell como shell padrão:** 30 a 50 ms pra abrir contra ~3 ms do bash
- **difftastic como diff padrão:** escala mal com muitas mudanças e usa muita memória; só sob demanda
- **zola no lugar do hugo:** empate: 19,8 contra 23,7 ms
- **Loupe no lugar do Eye of GNOME por velocidade:** gasta ~2x mais CPU pra abrir; só vale pela segurança do glycin
- **Trocar o foot por WezTerm ou Rio:** o WezTerm usa 80 a 120 MB contra 20 a 40 MB do foot, que tem latência igual ou melhor
- **rav1e no lugar do SVT-AV1:** o SVT-AV1 é bem mais rápido e melhor no mesmo tempo
- **Servo como navegador do dia a dia:** na v0.7 ainda é motor em evolução
- **Trocar o niri pelo COSMIC completo:** ~1970 MiB num teste, mais pesado que um compositor sozinho
- **Fragments por economia:** o motor é o próprio transmission-daemon em C
- **swhkd como daemon de atalhos:** 6 CVEs em 2022, 2 críticas
- **clipcat no Wayland:** suporte ainda experimental
- **amdgpu.dc=0 pra baixar consumo parado:** ~26 W com dc=0 contra ~24 W com DC numa Polaris
- **Zink no lugar do radeonsi:** 93% da velocidade do radeonsi
- **RADV_PERFTEST=gpl:** já é padrão desde o Mesa 23.1
- **dxvk-async:** substituído pelo GPL
- **RADV_PERFTEST=nggc ou emulate_rt na RX 580:** só existem em GFX10 pra cima; a Polaris é GFX8
- **Forçar ReBAR/SAM na RX 580:** ~2–3% de ganho medido e quedas em placas B550
- **PROTON_NO_ESYNC e LARGE_ADDRESS_AWARE:** obsoleto ou já ligado por padrão no Proton 11
- **VA-API sempre ligado pra economizar:** VP9 FHD: 7,7 W com VA-API contra 6,4 W em software numa APU AMD
- **mitigations=off:** Zen 2 perde só ~5–6% em testes de syscall; jogo na RX 580 é limitado pela GPU, e o risco é alto com navegador e Proton
- **retbleed=ibpb pra ficar mais seguro:** −20% na média num 3950X; o padrão já cobre o desktop
- **init_on_free=1:** compilar o kernel ficou 8,4% mais lento; o init_on_alloc protege quase igual de graça
- **Trocar HZ do kernel (250 ↔ 1000):** 1338 contra 1343 FPS no Xonotic: ruído
- **THP em always:** −3% em alguns testes e até 2 MB alocados por byte tocado
- **KSM no desktop:** só age em memória marcada (VMs) e pode usar até 70% de CPU
- **Swap em disco atrás do zram:** as páginas quentes vão pro disco; já deu 20–30 min de travamento
- **idle=poll pra latência:** impede quase toda economia de energia
- **ryzenadj no 4600G:** feito pra Ryzen de notebook; sem suporte pra AM4 de mesa
- **tcp_fastopen=3:** o lado cliente já vem ligado
- **discard síncrono no fstab:** a doc do Btrfs não recomenda: perda severa de desempenho
- **bcachefs:** último lugar no teste da Phoronix (Linux 6.15)
- **opt-level z nos binários quentes:** tamanho menor, mas código mais lento que s ou 3
- **Cranelift nas builds de release:** gera código mais lento que o LLVM; só serve pra desenvolvimento
- **fselect no lugar do find:** medido aqui: 73 ms contra 59 ms do find pra achar *.py em 31 mil arquivos
- **ripsecrets no lugar do detect-secrets:** medição não confiável: o detect-secrets pode não ter varrido nada fora de um repositório git
- **blake3 no Python:** já coberto pelo item do b3sum; medido 94 ms (36 ms com threads) contra 401 ms do sha256 em 427 MB
- **delta pra ver diff:** sem número de ganho: é só visual; 8 ms num patch de 79 mil linhas
- **MALLOC_TRIM_THRESHOLD menor:** medido aqui: 266 MB igual ao padrão, sem efeito
- **grep com LC_ALL=C:** medição saiu errada (2 ms em 5 milhões de linhas); fica pra medir de novo
- **NODE_COMPILE_CACHE:** medido aqui: eslint e prettier abriram no mesmo tempo com e sem cache (137 contra 143 ms)
- **AV1 no processador pra gravar jogo:** medido aqui: 10 s de 1080p60 levaram 27 s no SVT-AV1 e 60 s no libaom, contra 5 s do x264; pra gravar, usar a codificação da RX 580 (item do wl-screenrec)
- **erofs no lugar do squashfs na ISO:** medido aqui: erofs lz4hc deu 442 MB (extrair 0,87 s) e lzma 301 MB (20 s); o squashfs zstd 19 deu 276 MB e 0,91 s, melhor nos dois
- **rapidfuzz no lugar do thefuzz:** o thefuzz atual já usa rapidfuzz por baixo; medido 12 contra 29 ms
- **jpegoptim sem perda nas fotos:** medido aqui: 2.058.087 para 2.057.586 bytes, quase nada
- **bun install no lugar do pnpm:** o pnpm já cobre o disco; bun install deu 3,6 s frio e 0,03 s com cache, sem medir disco
- **cache de DNS local:** aqui o resolvedor já responde em 1 ms; fica pra medir na rede de casa
- **xxhsum no lugar do sha256sum:** o b3sum, que já é item, foi mais rápido: 27 ms contra 58 ms do xxh3 em 313 MB
- **Shell de login enxuto:** os 8 ms contra 2 ms vieram dos scripts do Ubuntu em /etc/profile.d; o Void quase não tem

## Como medi

- Alocador: programa com 60 rodadas de HashMap/String/Vec por thread, LTO fat, panic=abort; mediana de 5 rodadas.
- Tamanho: fd 10.2 em 5 perfis (padrão, Nula, opt s, ICF, build-std+immediate-abort).
- Busca: árvore de 31.354 arquivos (478 MB), cache quente, mediana de 7.
- zstd: 60 MB (texto + binários), nível 19, crate zstd 0.13 (C) contra ruzstd 0.9.
- Ferramentas: arquivo de 427 MB (b3sum), texto de 67 MB (sd, crabz), JSON de 37 MB com 400 mil objetos (jaq), 591 arquivos .py (ruff), mediana de 3 a 5.
- CLI (101 a 200): CSV de 1 milhão de linhas e 30 MB (xsv, csvkit, cut, hck, choose), a coluna dele com 1 milhão de linhas (huniq), 591 .py (typos, tokei), 6 PNG de 800x800 (oxipng, Pillow), arquivo de 6,8 MB com 20 conexões no oha (miniserve), arquivo de 427 MB e árvore de 31 mil arquivos (xcp, cp).
- 201 em diante: 903 MB de bibliotecas (squashfs, erofs), 600 MB de memória real de processos pandas e node cortada em páginas de 4 KiB (zram), /usr/share de 313 MB (tar, gzip, zstd, xz, bzip2), 5 milhões de linhas (sort, awk), 31 mil arquivos (git, rsync, fcp, ouch), 20 mil commits (commit-graph), 300 arquivos C (ccache, make, ninja), 600 arquivos .ts (TypeScript), 474 arquivos JS (rolldown, swc), CSV de 3 milhões de linhas (DuckDB, Parquet), 20 fotos 4000x3000 (vips), ~2 mil SVG (svgo).
- Exec: 1.000 execuções de um hello world, mediana de 5 rodadas; RAM parada lida no /proc enquanto o processo dorme.
