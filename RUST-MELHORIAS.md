# NulaOS: 403 melhorias, do Rust ao kernel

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

## 201 a 300: medido aqui, boot, kernel, rede, segurança e disco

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

#### 235. booster no lugar do dracut
**Categoria:** boot · **Componente:** gerador de initramfs · **Esforço:** médio · **Risco:** médio

Trocar o dracut pelo booster (gerador em Go que monta a imagem só com o que a máquina usa) e ligar o gancho de kernel do xbps nele.

**Ganho:** Gerador em Go do mesmo tipo (minitrd): imagem pronta em ~400 ms contra 31 s do dracut (~20x) e senha do disco na tela em 195 ms contra 588 ms. Relato de uso do booster: imagem em ~1 s contra vários segundos do mkinitcpio.

**Fonte:** [Stapelberg: initramfs em Go](https://michael.stapelberg.ch/posts/2020-01-21-initramfs-from-scratch-golang/); [Lemmy: relato do booster](https://p.lemmy.world/post/lemmy.world/11404021)

**Nota:** Conferir se há pacote no Void; senão empacotar. Substitui o item do dracut com zstd, não soma com ele.

#### 236. Kernel sem initramfs
**Categoria:** boot · **Componente:** kernel próprio do Nula · **Esforço:** médio · **Risco:** médio

Compilar NVMe, o sistema de arquivos da raiz e o microcode AMD dentro do kernel (=y, CONFIG_EXTRA_FIRMWARE) e bootar com root=PARTUUID=... direto pelo EFISTUB, sem initramfs.

**Ganho:** openSUSE: tirar o initrd cortou o boot de 6,08 s para 4,50 s (−1,58 s); noutra base, de 6,08 s para 4,14 s (−1,94 s).

**Fonte:** [openSUSE Kubic: login em 2,5 s](https://kubic.opensuse.org/blog/2020-02-04-quickboot)

**Nota:** Alternativa ao booster e ao hostonly. Sem disco criptografado. Guardar um kernel de reserva com initramfs.

#### 237. Tirar o teste de velocidade do RAID6 no boot
**Categoria:** kernel · **Componente:** kernel (raid6_pq) · **Esforço:** baixo · **Risco:** baixo

No kernel próprio, CONFIG_RAID6_PQ_BENCHMARK=n. O módulo raid6_pq é puxado pelo Btrfs e mede vários algoritmos toda vez que carrega.

**Ganho:** openSUSE: só essa opção levou o boot de 3,41 s para 2,44 s (−0,97 s).

**Fonte:** [openSUSE Kubic: login em 2,5 s](https://kubic.opensuse.org/blog/2020-02-04-quickboot)

**Nota:** Só pesa com Btrfs na raiz. Com ext4 ou XFS o módulo nem carrega.

#### 238. Kernel só com os módulos que você usa (localmodconfig)
**Categoria:** kernel · **Componente:** configuração do kernel · **Esforço:** médio · **Risco:** médio

Juntar os módulos usados com modprobed-db durante uns dias (jogos, controle, pendrive, VM) e gerar o .config com make localmodconfig.

**Ganho:** Gentoo, Linux 6.18: /lib/modules caiu de 832 MiB para 164 MiB e a compilação do kernel de 13 min 09 s para 5 min 44 s.

**Fonte:** [leo3418: enxugar a config](https://leo3418.github.io/2026/05/22/trim-linux-config.html)

**Nota:** Hardware novo pode ficar sem driver. Guardar o kernel genérico do Void como reserva.

#### 239. RCU preguiçoso (CONFIG_RCU_LAZY)
**Categoria:** energia · **Componente:** RCU do kernel · **Esforço:** médio · **Risco:** baixo

No kernel próprio, CONFIG_RCU_NOCB_CPU=y e CONFIG_RCU_LAZY=y, com rcu_nocbs=all na linha do kernel, pra juntar os callbacks do RCU e acordar menos a CPU parada.

**Ganho:** Phoronix sobre a série do Linux 6.2: 5 a 10% de economia de energia com o sistema parado ou pouco usado.

**Fonte:** [Phoronix: Lazy RCU](https://www.phoronix.com/news/Lazy-RCU-Likely-For-Linux-6.2)

**Nota:** Número medido em ChromeOS. Conferir com turbostat no 4600G.

#### 240. Módulos do kernel comprimidos com zstd
**Categoria:** armazenamento · **Componente:** /lib/modules · **Esforço:** baixo · **Risco:** baixo

No kernel próprio, CONFIG_MODULE_COMPRESS_ZSTD=y, e no initramfs não comprimir de novo o que já vem comprimido.

**Ganho:** Ubuntu: módulos instalados de 99,1 MB para 27,1 MB (−73%); pacote extra de 206 MB para 103 MB.

**Fonte:** [Launchpad: teste de módulos zstd](https://bugs.launchpad.net/ubuntu/+source/initramfs-tools/+bug/1932329/comments/1); [Launchpad bug 1932329](https://bugs.launchpad.net/ubuntu/+source/initramfs-tools/+bug/1932329/comments/0)

**Nota:** No mesmo teste o initramfs cresceu de 41 para 50 MB porque comprimia em cima do zstd. Boot igual dentro do erro.

#### 241. Btrfs com block-group-tree
**Categoria:** armazenamento · **Componente:** Btrfs · **Esforço:** baixo · **Risco:** médio

Criar o Btrfs com mkfs.btrfs -O block-group-tree ou converter com btrfstune --convert-to-block-group-tree (desmontado).

**Ganho:** Relato na lista do Btrfs: montagem de ~250 s para 5 s num volume com 51 TB usados. Noutro teste, a parte da montagem que lê a árvore caiu de 0,91 s pra 0,19 s.

**Fonte:** [lista linux-btrfs](https://lore.kernel.org/linux-btrfs/e338e8df-b0f4-f25d-0bd7-650d37bd1664@bllue.org/); [LWN: árvore de grupos de blocos](https://lwn.net/Articles/801990/)

**Nota:** Num NVMe de 1 TB o ganho na montagem é bem menor. Precisa de kernel 6.1 ou mais novo.

#### 242. ErP ligado na BIOS
**Categoria:** energia · **Componente:** firmware da placa-mãe · **Esforço:** baixo · **Risco:** baixo

Ligar ErP/EuP na BIOS pra placa não ficar alimentando USB e rede com o PC desligado.

**Ganho:** Guru3D: sem EuP a placa puxa 3 a 4 W o tempo todo com o PC desligado; com EuP, 0,0 a 0,1 W.

**Fonte:** [Guru3D: EuP 2013](https://www.guru3d.com/review/asus-z170-rog-maximus-viii-formula-review/page-25/); [CGDirector: ErP](https://www.cgdirector.com/what-is-erp-mode-erp-ready-in-bios/)

**Nota:** Perde o Wake-on-LAN e a carga pela USB com o PC desligado.

#### 243. CAKE na saída de rede pra jogo online
**Categoria:** rede · **Componente:** fila de rede (tc) · **Esforço:** médio · **Risco:** baixo

Pôr tc qdisc add dev <placa> root cake bandwidth <95% do upload> no boot, e de preferência o mesmo no roteador.

**Ganho:** Guia do Ubuntu: sem controle de fila a latência sobe pra centenas de ms durante um teste de velocidade; com CAKE bem ajustado, fica abaixo de 30 ms de aumento.

**Fonte:** [Ubuntu: tc e CAKE](https://ubuntu.com/server/docs/how-to/networking/traffic-shaping-tc-cake/)

**Nota:** No PC só controla o que ele mesmo envia. Pra download, o lugar certo é o roteador.

#### 244. Wi-Fi sem economia de energia no jogo
**Categoria:** rede · **Componente:** Wi-Fi (iwd) · **Esforço:** baixo · **Risco:** baixo

No modo jogo, o nula-gamer roda iw dev <wlan> set power_save off e volta ao sair.

**Ganho:** ctrl.blog: ping até o notebook em ~280 ms com economia ligada e menos de 1 ms com ela desligada.

**Fonte:** [ctrl.blog: latência do Wi-Fi](https://www.ctrl.blog/entry/linux-wifi-dpm-latency)

**Nota:** Só se o PC usar Wi-Fi. Com cabo não muda nada.

#### 245. WireGuard no lugar do OpenVPN
**Categoria:** rede · **Componente:** VPN · **Esforço:** baixo · **Risco:** baixo

Se usar VPN, preferir WireGuard (já vem no kernel) com wg-quick num serviço do runit.

**Ganho:** iperf3 num link de 1 Gbit/s: WireGuard ~960 Mbit/s com ~12% de CPU e +18 ms; OpenVPN UDP ~730 Mbit/s com ~68% de CPU e +32 ms.

**Fonte:** [dev.to: 100 testes iperf3](https://dev.to/ricco020/i-ran-100-iperf3-benchmarks-of-wireguard-vs-openvpn-on-contabo-vps-heres-the-raw-data-b52)

**Nota:** Só vale pra quem usa VPN. O próprio autor diz que os números variam com a rota.

#### 246. Firewall em nftables puro, sem daemon
**Categoria:** segurança · **Componente:** firewall · **Esforço:** baixo · **Risco:** baixo

Um /etc/nftables.conf que só aceita o que voltou de conexões abertas por você, carregado uma vez no boot pelo serviço nftables do Void.

**Ganho:** firewalld, a alternativa com daemon: 43 MB de RSS no CentOS 7 e 774 MB depois de atualizar pro Alma 8.4. O nftables puro não deixa processo rodando.

**Fonte:** [AlmaLinux: firewalld com muita memória](https://almalinux.discourse.group/t/firewalld-using-too-much-memory-alma-8-4/276)

**Nota:** Liberar as portas do Steam Remote Play e do jogo online se precisar.

#### 247. Desligar o io_uring pra quem não precisa
**Categoria:** segurança · **Componente:** kernel io_uring · **Esforço:** baixo · **Risco:** médio

kernel.io_uring_disabled=2 no sysctl (ou =1 e liberar só um grupo), se nenhum programa usado depender dele.

**Ganho:** Google: 60% das falhas exploradas no kCTF num ano usavam io_uring, e ~1 milhão de dólares em prêmios foram só disso; o Google desligou nos servidores e no ChromeOS.

**Fonte:** [Google Security Blog: kCTF](https://security.googleblog.com/2023/06/learnings-from-kctf-vrps-42-linux.html)

**Nota:** Precisa de kernel 6.6 ou mais novo. Testar jogos, QEMU e banco de dados antes.

#### 248. ASLR com mais entropia (mmap_rnd_bits)
**Categoria:** segurança · **Componente:** sysctl vm · **Esforço:** baixo · **Risco:** médio

vm.mmap_rnd_bits=32 e vm.mmap_rnd_compat_bits=16 no sysctl.

**Ganho:** O Ubuntu subiu o padrão no amd64 de 28 para 32 bits (16x mais posições) e o de 32 bits de 8 para 16 bits (256x).

**Fonte:** [Ubuntu kernel-team: ARCH_MMAP_RND_BITS](https://lists.ubuntu.com/archives/kernel-team/2023-October/146337.html)

**Nota:** Jogo antigo de 32 bits com pouco espaço de endereço pode quebrar; se acontecer, voltar só o compat.

#### 249. Podman sem daemon no lugar do Docker
**Categoria:** sistema · **Componente:** contêineres · **Esforço:** baixo · **Risco:** baixo

Usar Podman pra contêineres; não deixar dockerd e containerd ligados no runit.

**Ganho:** Medição: dockerd + containerd parados ocupam 144 MB; o Podman não tem daemon (0 MB). Início a quente igual (~350 ms).

**Fonte:** [botmonster: Podman x Docker](https://botmonster.com/self-hosting/podman-vs-docker-for-self-hosting-measured-on-my-machine/)

#### 250. Firefox salvando a sessão a cada 5 a 30 minutos
**Categoria:** armazenamento · **Componente:** Firefox (browser.sessionstore.interval) · **Esforço:** baixo · **Risco:** baixo

No user.js padrão do Nula, subir browser.sessionstore.interval de 15000 ms pra algo entre 300000 e 1800000 ms.

**Ganho:** Com o padrão de 15 s o Firefox gravou de 10 a 12 GB por dia no SSD com a máquina parada; com 30 min caiu pra uns 2 GB, 5 vezes menos.

**Fonte:** [ServeTheHome](https://servethehome.com/firefox-is-eating-your-ssd-here-is-how-to-fix-it/); [feldspaten.org](https://feldspaten.org/2016/09/25/firefox-and-chrome-is-eating-your-ssd/)

**Nota:** Medição antiga; o Firefox já gravou menos desde então. Se o PC travar, perde até o intervalo de abas novas.

#### 251. Firefox com no máximo 4 processos de conteúdo
**Categoria:** memória · **Componente:** Firefox (dom.ipc.processCount) · **Esforço:** baixo · **Risco:** baixo

Fixar dom.ipc.processCount em 4 no user.js do Nula em vez de 8. O isolamento de sites continua criando processos por site.

**Ganho:** A Mozilla mediu uns 40 MB a mais por processo de conteúdo; com 12 abas, 8 processos usaram 16% mais memória do sistema e 12% mais memória de vídeo que 4.

**Fonte:** [gHacks: mais processos no Firefox](https://www.ghacks.net/2018/10/12/mozilla-tests-more-content-processes-in-firefox-nightly/); [Paul Bone: MemShrink](https://paul.bone.id.au/blog/2020/09/25/memshrink/)

**Nota:** Hoje o processo vazio pesa menos (11,5 MB em 2020). Uma aba pesada trava mais as outras do mesmo processo.

#### 252. Preferir pacote nativo do xbps a Flatpak
**Categoria:** armazenamento · **Componente:** fonte dos apps · **Esforço:** baixo · **Risco:** baixo

Na loja ou no assistente do Nula, mostrar o pacote do xbps primeiro e usar Flatpak só quando não existir.

**Ganho:** Kdenlive: o app tem uns 40 MB, mas o primeiro download via Flatpak chega a 3 GB por causa do runtime; o GIMP em Flatpak ocupa uns 2 GB contra 500 MB em AppImage.

**Fonte:** [OSTechNix: espaço do Flatpak](https://ostechnix.com/why-flatpak-apps-use-so-much-disk-space/)

**Nota:** O custo cai quando vários Flatpak dividem o mesmo runtime.

#### 253. DAMON_RECLAIM: devolver memória fria sozinho
**Categoria:** memória · **Componente:** kernel DAMON · **Esforço:** médio · **Risco:** médio

Com CONFIG_DAMON_RECLAIM=y, ligar damon_reclaim.enabled=Y fora do modo jogo, pra mandar páginas paradas pro zram cedo; o nula-gamer desliga ao abrir jogo.

**Ganho:** Nos testes do autor, a reciclagem proativa por DAMON reduziu 19,9% da memória residente no total, com 5,5% de custo de tempo; no melhor caso, 22% da memória do sistema com 2,4% de custo.

**Fonte:** [LWN: DAMON](https://lwn.net/Articles/820765); [Kernel: DAMON reclaim](https://kernel.org/doc/html/latest/admin-guide/mm/damon/reclaim.html)

**Nota:** Números de 2020 em benchmarks de servidor. Custo de CPU ruim pra jogo, por isso só fora dele.

#### 254. SATA em med_power_with_dipm
**Categoria:** energia · **Componente:** libata (link_power_management_policy) · **Esforço:** baixo · **Risco:** baixo

Regra udev pondo med_power_with_dipm em todo host SATA, mesmo sem disco ligado.

**Ganho:** No teste do autor do patch, med_power_with_dipm poupou 1,2 W parado, o mesmo que min_power, sem o risco de perder dados; o Fedora estima cerca de 1 W por porta parada.

**Fonte:** [LKML: patch med_power_with_dipm](https://lore.kernel.org/lkml/20170914103536.7650-1-hdegoede@redhat.com/T/); [Fedora: medições de ajustes](https://fedoraproject.org/wiki/SIGs/PowerManagement/TunablesMeasurement)

**Nota:** Medido em notebook. No PC só com NVMe o ganho vem das portas do chipset paradas.

#### 255. Pasta de VMs sem copy-on-write no Btrfs
**Categoria:** armazenamento · **Componente:** Btrfs (chattr +C) · **Esforço:** baixo · **Risco:** baixo

Criar a pasta de imagens de VM com chattr +C antes de criar os arquivos, ou num subvolume próprio.

**Ganho:** Com COW, uma VM no Btrfs levou 2 min pra dar boot contra 30 s no ext4 e escreveu a 6 MB/s contra 16 MB/s; com +C ficou perto de LVM puro.

**Fonte:** [Red Hat bug 689127](https://bugzilla.redhat.com/show_bug.cgi?id=689127)

**Nota:** Perde checksum e compressão nesses arquivos. Medição antiga.

#### 256. Manter 20% do NVMe livre
**Categoria:** armazenamento · **Componente:** aviso do sistema · **Esforço:** baixo · **Risco:** baixo

Um aviso do Nula quando a partição de jogos passar de 80% cheia.

**Ganho:** Num Corsair MP600 de 1 TB, a escrita média caiu de 2978 MB/s com o disco vazio pra 998 MB/s com 80% cheio; o tempo de carregamento de jogo piorou menos de 10%.

**Fonte:** [LTT Labs: SSD cheio](https://www.lttlabs.com/articles/2026/10/01/full-ssds)

**Nota:** Varia muito entre modelos; jogo sente pouco.

#### 257. Firmware do kernel comprimido em zstd
**Categoria:** armazenamento · **Componente:** linux-firmware · **Esforço:** médio · **Risco:** baixo

No pacote do firmware do Nula, comprimir os arquivos com zstd (o kernel lê desde a 5.19).

**Ganho:** Num teste do Arch, 324 MB de firmware viraram 60 MB em zstd; o Fedora estima que comprimir corta quase metade dos mais de 900 MB do repositório.

**Fonte:** [Arch FS#78892](https://bugs.archlinux.org/task/78892.html); [Fedora: comprimir firmware](https://fedoraproject.org/wiki/Changes/CompressKernelFirmware)

#### 258. Só o firmware da própria máquina
**Categoria:** armazenamento · **Componente:** pacotes linux-firmware do Void · **Esforço:** baixo · **Risco:** médio

Instalar só o firmware AMD e o de rede e deixar fora os de NVIDIA, Intel e Broadcom (conferir os nomes dos subpacotes no xbps).

**Ganho:** O repositório inteiro do linux-firmware passa de 900 MB; a máquina alvo usa só uma parte pequena dele.

**Fonte:** [Fedora: comprimir firmware](https://fedoraproject.org/wiki/Changes/CompressKernelFirmware)

**Nota:** Quem trocar de placa de rede ou vídeo precisa instalar o firmware novo.

#### 259. initramfs só com os módulos e firmware usados
**Categoria:** armazenamento · **Componente:** dracut · **Esforço:** baixo · **Risco:** médio

Garantir hostonly=yes no dracut do Nula, deixando fora módulos e firmware que a máquina não usa.

**Ganho:** No Ubuntu, tirar módulos e firmware desnecessários da imagem levou o initramfs de 133,1 MiB pra 80,7 MiB (39% menos) e a geração de 8,7 s pra 3,5 s num Ryzen 7 5700G.

**Fonte:** [ubuntu-devel: initramfs menor](https://lists.ubuntu.com/archives/ubuntu-devel/2023-July/042653.html); [Stapelberg: initramfs em Go](https://michael.stapelberg.ch/posts/2020-01-21-initramfs-from-scratch-golang/)

**Nota:** Trocar de hardware pede gerar de novo; manter um initramfs genérico de reserva no boot.

### Ganhos pequenos (260 em diante)

#### 260. rtoml pra ler TOML grande
**Categoria:** ferramentas · **Componente:** tomllib da biblioteca padrão · **Esforço:** baixo · **Risco:** baixo

Onde um script lê muitos arquivos TOML (configs, manifestos de pacote), usar rtoml.

**Ganho:** TOML de 4,3 MB: 237 ms contra 1.469 ms do tomllib (6,2x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pra um config pequeno a diferença some.

#### 261. ouch pra compactar e descompactar qualquer formato
**Categoria:** ferramentas · **Componente:** tar + gzip/xz/zip · **Esforço:** baixo · **Risco:** baixo

Usar ouch com um comando só pra tar.gz, zip, zst e outros.

**Ganho:** tar.gz de 31 mil arquivos: 4,06 s contra 10,7 s do tar czf (2,6x), arquivo 3% maior.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O ganho vem da compressão em paralelo, a mesma ideia do crabz.

#### 262. fastmod pra trocar texto em muitos arquivos
**Categoria:** ferramentas · **Componente:** find + sed -i · **Esforço:** baixo · **Risco:** baixo

Pra renomear algo no repositório inteiro, usar fastmod.

**Ganho:** 19 ms contra 142 ms do find + sed -i, olhando até mais arquivos que o sed.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

#### 263. hexyl pra ver binário
**Categoria:** ferramentas · **Componente:** od / hexdump · **Esforço:** baixo · **Risco:** baixo

Usar hexyl pra olhar arquivos binários no terminal.

**Ganho:** 20 MB sem cor: 0,30 s contra 1,90 s do od (6x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só uso interativo.

#### 264. lbzip2 no lugar do bzip2
**Categoria:** armazenamento · **Componente:** bzip2 · **Esforço:** baixo · **Risco:** baixo

Ligar lbzip2 como bzip2 do sistema (mesmo formato, várias threads).

**Ganho:** /usr/share: 4,5 s com lbzip2 (98 MB).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O bzip2 de uma thread ainda estava rodando no fim do teste; o zstd é melhor pra arquivo novo.

#### 265. exec no fim dos scripts run do runit
**Categoria:** sistema · **Componente:** serviços runit · **Esforço:** baixo · **Risco:** baixo

Terminar cada script run com exec programa, pra não deixar um shell parado na frente do serviço.

**Ganho:** Cada shell parado custa ~2 MB de RSS (376 KB de PSS no dash) e um processo a mais na árvore.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O runit também só manda sinal certo pro serviço quando há exec.

#### 266. MALLOC_ARENA_MAX=2 nos serviços com muitas threads que ficam ligados
**Categoria:** memória · **Componente:** glibc malloc · **Esforço:** baixo · **Risco:** médio

Pros daemons em C/C++ com muitas threads e que passam o dia parados, pôr MALLOC_ARENA_MAX=2 no env do runit.

**Ganho:** 16 threads alocando: 208 MB de RSS contra 266 MB (−22%), mas 65% mais lento.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Não usar em nada que precise de velocidade; nos programas Rust do Nula o alocador já é outro.

#### 267. plocate pra achar arquivo pelo nome
**Categoria:** ferramentas · **Componente:** find / e mlocate · **Esforço:** baixo · **Risco:** baixo

Instalar plocate e rodar o updatedb pelo snooze uma vez por dia.

**Ganho:** Achar um nome no sistema todo: 3 ms contra 612 ms do find /.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Comparado com o find; contra o mlocate a diferença é menor e não foi medida aqui.

#### 268. node --run no lugar do npm run
**Categoria:** ferramentas · **Componente:** npm run · **Esforço:** baixo · **Risco:** baixo

Chamar scripts do package.json com node --run (Node 22 ou mais novo).

**Ganho:** Script vazio: 6 ms e 19,5 MB contra 117 ms e 62,6 MB do npm run (19x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Não roda os ganchos pre e post do npm.

#### 269. Bun pra scripts JS curtos
**Categoria:** ferramentas · **Componente:** node · **Esforço:** baixo · **Risco:** médio

Pra script JS que abre e fecha rápido (atalhos, ganchos do niri), rodar com bun.

**Ganho:** Abrir e imprimir: 5 ms e 19 MB contra 32 ms e 42,5 MB do node (6x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Compatibilidade com módulos do node não é total; testar cada script.

#### 270. pngquant nos PNG de interface
**Categoria:** desktop · **Componente:** PNG da interface e papéis de parede pequenos · **Esforço:** baixo · **Risco:** baixo

Passar pngquant --quality 70-95 nos PNG de interface do Nula.

**Ganho:** 20 PNG: 428 KB para 154 KB (−64%).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Tem perda; não usar em captura de tela nem foto.

#### 271. Capturas de tela em WebP sem perda
**Categoria:** desktop · **Componente:** PNG · **Esforço:** baixo · **Risco:** baixo

Salvar as capturas do Satty/grim em WebP sem perda (cwebp -lossless).

**Ganho:** Imagem 1920x1080: 122 KB em WebP sem perda contra 232 KB em PNG (−47%) e 188 KB em PNG com oxipng; JPEG XL sem perda deu 129 KB e levou o dobro do tempo.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Imagem de teste sintética; em capturas com muito texto a diferença costuma crescer.

#### 272. dav1d como decodificador de AV1
**Categoria:** gráficos · **Componente:** libaom · **Esforço:** baixo · **Risco:** baixo

Garantir que mpv e ffmpeg usem o dav1d pra AV1 (vídeo da internet), já que a RX 580 não decodifica AV1 no hardware.

**Ganho:** 10 s de 1080p60: 2,2 s e 106 MB contra 6,2 s e 283 MB do libaom (2,8x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O ffmpeg já prefere o dav1d quando está compilado com ele; é pra conferir no pacote.

#### 273. bash-completion só no bash interativo de quem usa
**Categoria:** sistema · **Componente:** bash · **Esforço:** baixo · **Risco:** baixo

Se alguém usar bash no terminal, carregar o bash-completion sob demanda e não no /etc/bash.bashrc global.

**Ganho:** Abrir um bash interativo: 10 ms com bash-completion contra 2 ms sem.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** No Nula o shell interativo é o fish; isso vale pra contas que fiquem no bash.

#### 274. rsync pra espelhar pastas
**Categoria:** armazenamento · **Componente:** cp -a · **Esforço:** baixo · **Risco:** baixo

Pra manter uma cópia de pasta em dia (biblioteca de jogos no segundo disco, projetos), usar rsync -a em vez de copiar tudo de novo.

**Ganho:** 31 mil arquivos sem mudança: 0,35 s contra 1,68 s do cp -a (4,8x), e não regrava nada no SSD.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com --delete apaga o que sumiu da origem; usar com cuidado.

#### 275. Noto só nas línguas usadas
**Categoria:** desktop · **Componente:** fontes Noto completas · **Esforço:** baixo · **Risco:** baixo

Instalar só as fontes Noto das línguas que a pessoa usa, sem o pacote CJK inteiro.

**Ganho:** As Noto ocupam 143 MB aqui; com elas são 404 fontes no fontconfig contra 8 só com DejaVu, e escolher a fonte padrão levou 7 ms contra 5 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Sem CJK, texto chinês e japonês aparece como quadradinhos.

#### 276. Scripts Python do sistema com python3 -I -S
**Categoria:** sistema · **Componente:** python3 · **Esforço:** baixo · **Risco:** baixo

Nos scripts do Nula que só usam a biblioteca padrão, usar #!/usr/bin/python3 -I -S.

**Ganho:** Abrir o Python: 9 ms contra 14 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com -S os pacotes instalados à parte não carregam.

#### 277. Helix como editor no terminal
**Categoria:** desktop · **Componente:** Neovim com muitos plugins · **Esforço:** baixo · **Risco:** baixo

Pra edição rápida, usar o Helix, que já vem com multicursor, tree-sitter e LSP.

**Fonte:** [blog-2kp](https://blog-2kp.pages.dev/blog/helix-vs-neovim)

**Nota:** Ainda sem plugins.

#### 278. Neovide como janela do Neovim
**Categoria:** desktop · **Componente:** nvim-qt · **Esforço:** baixo · **Risco:** baixo

Usar o Neovide pra rolagem suave sem mudar a config.

**Fonte:** [neovide.dev](https://neovide.dev/features.html)

**Nota:** Gasta mais RAM e GPU que o nvim no terminal.

#### 279. Ringboard como histórico da área de transferência
**Categoria:** desktop · **Componente:** cliphist · **Esforço:** médio · **Risco:** médio

Usar o Ringboard como histórico de clipboard.

**Ganho:** Até ~1 milhão de entradas com pouca memória ativa (usa mmap).

**Fonte:** [Ringboard](https://github.com/SUPERCILEX/clipboard-history)

**Nota:** Precisa de serviço runit de usuário.

#### 280. broot pra navegar em árvores grandes
**Categoria:** ferramentas · **Componente:** tree · **Esforço:** baixo · **Risco:** baixo

Usar broot pra explorar pastas grandes.

**Ganho:** 12 MB de RAM com 3,5 mil arquivos, contra 43 MB do ranger.

**Fonte:** [wiki clifm: Performance](https://github.imc.re/leo-arch/clifm/wiki/Performance)

**Nota:** Falhou no teste com 100 mil arquivos.

#### 281. kondo pra limpar pastas de build
**Categoria:** ferramentas · **Componente:** target/ e node_modules · **Esforço:** baixo · **Risco:** baixo

Rodar kondo pra apagar artefatos de projetos parados.

**Ganho:** Libera vários GB em máquina de programação.

**Fonte:** [README kondo](https://github.com/tbillington/kondo/)

#### 282. Jujutsu (jj) por cima do git
**Categoria:** ferramentas · **Componente:** fluxo do git · **Esforço:** médio · **Risco:** baixo

Usar jj no mesmo repositório git, com desfazer de qualquer operação.

**Fonte:** [jj: comparação com git](https://github.com/martinvonz/jj/blob/main/docs/git-comparison.md)

#### 283. procs pro uso interativo
**Categoria:** ferramentas · **Componente:** ps · **Esforço:** baixo · **Risco:** baixo

Usar procs no dia a dia, mantendo o ps nos scripts.

**Ganho:** Mostra portas e árvore de processos.

**Fonte:** [It's FOSS](https://itsfoss.com/procs)

#### 284. espanso como expansor de texto
**Categoria:** desktop · **Componente:** autokey (Python) · **Esforço:** baixo · **Risco:** baixo

Usar espanso pros atalhos de texto no sistema todo.

**Fonte:** [LinuxLinks](https://www.linuxlinks.com/espanso-smart-efficient-text-expander)

**Nota:** No Wayland precisa de permissões específicas.

#### 285. Arti como cliente Tor
**Categoria:** segurança · **Componente:** tor (C) · **Esforço:** baixo · **Risco:** médio

Se usar Tor, preferir o Arti (Tor em Rust).

**Fonte:** [Tor Project: Arti](https://tpo.pages.torproject.net/core/arti/)

#### 286. Escala inteira pros jogos pixelados
**Categoria:** gráficos · **Componente:** Proton · **Esforço:** baixo · **Risco:** baixo

WINE_FULLSCREEN_INTEGER_SCALING=1 %command%.

**Ganho:** Pixels nítidos ao aumentar.

**Fonte:** [README Proton](https://github.com/ValveSoftware/Proton)

#### 287. Cache de shader do Wine fora da pasta do jogo
**Categoria:** jogo · **Componente:** DXVK/VKD3D fora da Steam · **Esforço:** baixo · **Risco:** baixo

Apontar DXVK_SHADER_CACHE_PATH e VKD3D_SHADER_CACHE_PATH pra ~/.cache.

**Ganho:** Junta os caches num lugar e evita perder ao mover o jogo.

**Fonte:** [README vkd3d-proton](https://github.com/HansKristian-Work/vkd3d-proton)

**Nota:** O Proton da Steam já faz isso por jogo.

#### 288. Descarregar abas com pouca memória no Firefox
**Categoria:** desktop · **Componente:** Firefox · **Esforço:** baixo · **Risco:** baixo

browser.tabs.unloadOnLowMemory=true.

**Ganho:** Menos travamentos do navegador na Nightly.

**Fonte:** [Mozilla Hacks](https://hacks.mozilla.org/2021/10/tab-unloading-in-firefox-93/)

**Nota:** Suporte no Linux não confirmado.

#### 289. RCU acelerado até o fim do boot
**Categoria:** boot · **Componente:** RCU do kernel · **Esforço:** baixo · **Risco:** baixo

Se o kernel tiver a opção, usar rcupdate.boot_end_delay (ou CONFIG_RCU_BOOT_END_DELAY) pra manter o RCU no modo rápido até o userspace subir.

**Ganho:** Teste de 10 boots: média de ~8,7 s sem o patch e ~8,3 s com ele (~4,6% mais rápido). Padrão proposto: 15 s.

**Fonte:** [LKML: rcu boot end delay](https://lore.kernel.org/all/20230307185443.GA516865@google.com/)

**Nota:** Conferir se a opção entrou na versão do kernel usada antes de documentar.

#### 290. Boot quieto: quiet e loglevel=3
**Categoria:** boot · **Componente:** linha do kernel · **Esforço:** baixo · **Risco:** baixo

Pôr quiet loglevel=3 na linha do kernel; quando precisar investigar, tirar na hora pelo menu do firmware.

**Ganho:** Guia de boot da Qualcomm: quiet corta de 200 a 500 ms de escrita no console serial lento.

**Fonte:** [Qualcomm: otimização de boot](https://dragonwingdocs.qualcomm.com/System/Kernel/boot-time-optimization)

**Nota:** No PC sem console serial o ganho é menor; escrever no framebuffer também custa, mas não foi medido.

#### 291. Reiniciar com kexec, pulando a BIOS
**Categoria:** boot · **Componente:** reboot · **Esforço:** baixo · **Risco:** médio

Criar um comando nula-reboot que faz kexec -l no kernel atual com a mesma linha e depois kexec -e, pulando o POST da placa.

**Ganho:** Oracle: reboot normal em 184 s contra 30 s com kexec (6x), num servidor de 448 GB de RAM.

**Fonte:** [Oracle: reboot com kexec](https://blogs.oracle.com/linux/post/reboot-faster-with-kexec)

**Nota:** No desktop AM4 o POST é bem mais curto que num servidor. Não serve pra trocar firmware nem BIOS.

#### 292. IOMMU em passthrough
**Categoria:** kernel · **Componente:** amd_iommu · **Esforço:** baixo · **Risco:** médio

Testar iommu=pt (ou amd_iommu=off) e medir o FPS na Vega 7; manter só se ganhar.

**Ganho:** Framework com APU AMD: memtest_vulkan foi de ~215 GB/s para ~229 GB/s com amd_iommu=off, ganho de 5 a 10% de banda de memória.

**Fonte:** [Framework: VRAM da iGPU](https://community.frame.work/t/igpu-vram-how-much-can-be-assigned/73081)

**Nota:** Medido em APU nova, não no 4600G. Tira proteção contra DMA e atrapalha passar placa pra VM.

#### 293. USB em suspensão automática fora dos controles
**Categoria:** energia · **Componente:** USB · **Esforço:** baixo · **Risco:** médio

Regra udev pondo power/control=auto nos dispositivos USB que não são teclado, mouse ou controle.

**Ganho:** Fedora num notebook: autosuspend USB baixou de 28,65 W para 28,22 W (~0,4 W).

**Fonte:** [Fedora: medição de ajustes](https://fedoraproject.org/wiki/SIGs/PowerManagement/TunablesMeasurement)

**Nota:** Nunca no mouse, teclado, controle e headset: gera atraso ao acordar.

#### 294. Sem irqbalance no desktop
**Categoria:** energia · **Componente:** serviço irqbalance · **Esforço:** baixo · **Risco:** baixo

Não ativar o serviço irqbalance no Nula; com 6 núcleos o kernel já espalha as interrupções bem.

**Ganho:** Teste num i5-10600K: com irqbalance, +5,4% de energia do processador (87.500 J para 92.252 J) e laço ping-pong 5,6% mais lento.

**Fonte:** [Launchpad: irqbalance padrão](https://bugs.launchpad.net/bugs/1833322)

**Nota:** Teste de uma pessoa só; em parte dos casos a diferença ficou no ruído.

#### 295. tcp_notsent_lowat em 16 KB
**Categoria:** rede · **Componente:** pilha TCP · **Esforço:** baixo · **Risco:** baixo

net.ipv4.tcp_notsent_lowat=16384 no sysctl, junto do BBR que já está na lista.

**Ganho:** Cloudflare com BBR: página começou a aparecer em 1,8 s contra 10,2 s sem o ajuste (5,6x), pois a fila de envio fica pequena.

**Fonte:** [Cloudflare: HTTP/2 e notsent_lowat](https://blog.cloudflare.com/http-2-prioritization-with-nginx/)

**Nota:** Age em quem envia. No desktop ajuda upload e stream enquanto joga, não o download.

#### 296. Rede por cabo só com dhcpcd, sem NetworkManager
**Categoria:** rede · **Componente:** gerenciador de rede · **Esforço:** baixo · **Risco:** baixo

No PC de mesa com cabo, manter só o serviço dhcpcd (ou o DHCP do iwd no Wi-Fi) e não instalar NetworkManager.

**Ganho:** Relato num Gentoo: cada processo do NetworkManager ocupava ~13 MB de RAM.

**Fonte:** [Lemmy: memória no boot do Gentoo](https://forum.agnos.is/post/https%3A%2F%2Flemmy.ml%2Fcomment%2F16742577)

**Nota:** Complementa o item do iwd, que cuida do Wi-Fi.

#### 297. crun como runtime de contêiner
**Categoria:** sistema · **Componente:** runtime OCI · **Esforço:** baixo · **Risco:** baixo

Configurar runtime="crun" em /etc/containers/containers.conf.

**Ganho:** README do crun: 100 contêineres /bin/true em 1,69 s contra 3,34 s no runc (−49%).

**Fonte:** [crun: README](https://raw.githubusercontent.com/containers/crun/main/README.md)

**Nota:** Conferir qual runtime o pacote podman do Void já usa.

#### 298. polkit com motor duktape, não mozjs
**Categoria:** sistema · **Componente:** polkit · **Esforço:** baixo · **Risco:** baixo

Conferir com ldd /usr/lib/polkit-1/polkitd se ele puxa libmozjs; se sim, empacotar com -Djs_engine=duktape.

**Ganho:** Buildroot: o mozjs aumentava o sistema em 45 MiB (23 MB da libmozjs e 23 MB do js60); o duktape é bem menor.

**Fonte:** [LKML/Buildroot: tamanho do mozjs](https://lore.kernel.org/all/20200210093339.1782bd4d@windsurf/)

**Nota:** O pacote do Void pode já usar duktape; aí não muda nada.

#### 299. Ethernet a 100 Mbit no modo eco noturno
**Categoria:** energia · **Componente:** ethtool · **Esforço:** baixo · **Risco:** médio

Opcional no modo eco: ethtool -s <placa> advertise 0x008 quando o PC fica parado à noite, voltando pro gigabit ao sair.

**Ganho:** No teste do Fedora, anunciar só 100 Mbit poupou 1,1 W (4%).

**Fonte:** [Fedora: medições de ajustes](https://fedoraproject.org/wiki/SIGs/PowerManagement/TunablesMeasurement)

**Nota:** A conexão cai alguns segundos ao trocar e download fica lento.

#### 300. NVMe formatado em setor de 4 KiB
**Categoria:** armazenamento · **Componente:** SSD NVMe (LBA format) · **Esforço:** médio · **Risco:** alto

Na instalação, ver nvme id-ns -H; se o SSD tiver formato 4096 como Best, usar nvme format --lbaf=<n> antes de criar as partições.

**Ganho:** Um usuário de WD SN850 mediu 10% mais desempenho em ext4; outros não viram diferença, e um Kingston KC3000 esquentou menos (50 °C contra 72 °C).

**Fonte:** [TechPowerUp: setor 4K no NVMe](https://www.techpowerup.com/forums/threads/setting-4k-sector-size-on-nvme-ssds-does-performance-actually-change.289757); [Guia 512 x 4096](https://tenhishadow.github.io/posts/2024-11-21-4k-format-nvme-guide)

**Nota:** Formatar apaga tudo. Só na instalação.

## 301 a 400: jogos, áudio, desktop, energia, rede de casa e dev

#### 301. RetroArch: run-ahead do tamanho do atraso do jogo
**Categoria:** jogo · **Componente:** RetroArch · **Esforço:** baixo · **Risco:** baixo

Medir os quadros de atraso de cada jogo (pausar, segurar a direção e avançar quadro a quadro) e pôr esse número em Latência > Run-Ahead, com segunda instância quando o núcleo aceitar.

**Ganho:** Super Mario World tem 2 quadros de atraso interno e Super Mario Bros tem 1; tirar 2 quadros a 60 Hz corta ~33 ms. O custo é CPU: no Snes9x, de ~1500 fps sem run-ahead para ~440 fps com 2 quadros.

**Fonte:** [libretro: RetroArch 1.7.2 runahead](https://medium.com/@libretro/retroarch-1-7-2-achieving-better-latency-than-original-hardware-through-new-runahead-method-1b80d26bb5d1); [Docs libretro: Run Ahead](https://docs.libretro.com/guides/runahead/); [Wiki Batocera: latência](https://wiki.batocera.org/_export/raw/latency_reduction_and_performance)

**Nota:** Quadros demais dão engasgo e volta no tempo. A segunda instância dobra o uso de CPU.

#### 302. Dolphin: Vulkan com ubershaders em modo híbrido
**Categoria:** jogo · **Componente:** Dolphin (GameCube/Wii) · **Esforço:** baixo · **Risco:** baixo

No Dolphin, usar o backend Vulkan e Compilação de Shaders em Híbrido (ubershaders só enquanto o shader certo compila).

**Ganho:** Sem isso, a compilação de shaders trava o jogo por alguns quadros e passa de 1 s em cenas pesadas. O modo exclusivo deixa uma GPU integrada a ~50% da velocidade; o híbrido custa bem menos.

**Fonte:** [Dolphin: Ubershaders](https://dolphin-emu.org/blog/2017/07/30/ubershaders/)

**Nota:** O blog diz que o RADV roda bem os dois modos. Na RX 580, o exclusivo também deve aguentar 1x.

#### 303. Framebuffer UMA da iGPU no mínimo
**Categoria:** gráficos · **Componente:** BIOS + Vega 7 do 4600G · **Esforço:** baixo · **Risco:** baixo

Se os jogos rodam na RX 580 e a iGPU só desenha o desktop, trocar o UMA Frame Buffer de Auto ou 2 GB pra 512 MB na BIOS. Se o kernel criar o arquivo uma/carveout do amdgpu, dá pra trocar por ele, valendo no próximo boot.

**Ganho:** A reserva sai da RAM do sistema: o menor valor da tabela é 512 MB e a AMD sugere 1 a 2 GB pra quem joga na iGPU. Sair de 2 GB pra 512 MB devolve 1,5 GB, ~9% dos 16 GB.

**Fonte:** [Kernel: amdgpu driver-misc](https://docs.kernel.org/gpu/amdgpu/driver-misc.html); [AMD: UMA Frame Buffer (PA-280)](https://www.amd.com/en/resources/support-articles/faqs/PA-280.html); [Framework: VRAM da iGPU](https://community.frame.work/t/igpu-vram-how-much-can-be-assigned/73081)

**Nota:** Desligar a iGPU devolve tudo, mas perde o item do segundo monitor na placa-mãe.

#### 304. Limite de FPS 3 abaixo da taxa do monitor com VRR
**Categoria:** jogo · **Componente:** MangoHud / DXVK / jogo · **Esforço:** baixo · **Risco:** baixo

Com FreeSync ligado, limitar o FPS na taxa máxima menos 3 (141 num monitor de 144 Hz), pelo limitador do jogo, do DXVK ou do MangoHud.

**Ganho:** Encostar no teto do VRR volta pro comportamento do V-SYNC, que soma 2 a 6 quadros de atraso (14 a 42 ms a 144 Hz). Nos testes, 2 fps abaixo já bastou; 3 é a margem segura.

**Fonte:** [Blur Busters: teto do G-SYNC x limite](https://www.blurbusters.com/gsync/gsync101-input-lag-tests-and-settings/5/); [Blur Busters: G-SYNC x V-SYNC](https://www.blurbusters.com/gsync/gsync101-input-lag-tests-and-settings/4/)

**Nota:** Limitar muito abaixo aumenta um pouco o atraso. O nula-gamer pode calcular o valor pela taxa do monitor.

#### 305. Mailbox nos jogos Vulkan sem VRR
**Categoria:** jogo · **Componente:** Mesa WSI · **Esforço:** baixo · **Risco:** baixo

Em jogo Vulkan sem FreeSync que precisa de resposta rápida, testar MESA_VK_WSI_PRESENT_MODE=mailbox %command% com um limite de FPS.

**Ganho:** No FIFO a espera pelo vsync é de 0 a 1 quadro (0 a 16,7 ms a 60 Hz); o mailbox corta até um quadro dessa espera sem rasgar a imagem.

**Fonte:** [vstimd: frame timing](https://vstimd.readthedocs.io/en/latest/concepts/frame-timing/); [Samsung: swapchain Vulkan](https://developer.samsung.com/sdp/blog/en/2019/07/26/vulkan-mobile-best-practice-how-to-configure-your-vulkan-swapchain); [Mesa: envvars](https://docs.mesa3d.org/envvars.html)

**Nota:** Gasta mais energia porque a GPU não descansa. Com VRR, prefira FIFO com o limite do item acima.

#### 306. LatencyFleX nos jogos com Reflex
**Categoria:** jogo · **Componente:** Vulkan layer + dxvk-nvapi · **Esforço:** médio · **Risco:** médio

Instalar a camada Vulkan do LatencyFleX e ligar pelo dxvk-nvapi nos jogos com Reflex (Overwatch, God of War, Ghostrunner) ou pelo hook nos jogos Unity e UE4.

**Ganho:** Até 10 ms a menos de atraso; quando a GPU limita, o uso dela cai pra ~95%.

**Fonte:** [GitHub LatencyFleX](https://www.github.com/ishitatsuyuki/LatencyFleX); [Phoronix: anti-lag no RADV (Mesa 26.3)](https://phoronix.com/news/Mesa-26.3-RADV-VK_AMD_anti_lag)

**Nota:** Não ajuda com VSync ligado e pode dar microengasgos. O VK_AMD_anti_lag nativo entrou no RADV do Mesa 26.3, ainda sem número medido; trocar quando houver.

#### 307. Testar a versão Windows pelo Proton quando o port nativo é velho
**Categoria:** jogo · **Componente:** Steam Play · **Esforço:** baixo · **Risco:** baixo

Em jogo com port nativo antigo (OpenGL, portado por terceiros), forçar o Proton nas propriedades e comparar com o MangoHud.

**Ganho:** Dying Light rodou até ~2x mais rápido pelo Proton com Vulkan que no port nativo, e o MXGP3 nativo não chegava a 30 fps. O contrário também acontece: Shadow of the Tomb Raider nativo deu 150 fps contra 117 pelo VKD3D-Proton.

**Fonte:** [GamingOnLinux: Steam Play x versão Linux](https://www.gamingonlinux.com/2019/01/steam-play-versus-linux-version-a-little-performance-comparison-and-more-thoughts); [Fórum GamingOnLinux](https://www.gamingonlinux.com/forum/topic/3994/page=1)

**Nota:** Testes de 2019 e de NVIDIA. Decidir jogo por jogo; o nula-gamer pode guardar a escolha.

#### 308. VKD3D_CONFIG=no_upload_hvv nos DX12 que engasgam
**Categoria:** jogo · **Componente:** VKD3D-Proton · **Esforço:** baixo · **Risco:** baixo

Nos jogos DX12 lentos, testar VKD3D_CONFIG=no_upload_hvv %command%, que tira o envio de dados pela VRAM que a CPU enxerga.

**Ganho:** Forza Horizon 4 numa RX 6700 XT em PCIe 3.0 x4: de ~50 para ~70 fps (+40%).

**Fonte:** [vkd3d-proton #1071](https://github.com/HansKristian-Work/vkd3d-proton/issues/1071)

**Nota:** Teste com placa externa em PCIe x4; num slot x16 o ganho deve ser menor. Usar por jogo, não global.

#### 309. Sodium no Minecraft Java
**Categoria:** jogo · **Componente:** Minecraft Java · **Esforço:** baixo · **Risco:** baixo

Usar o Sodium (Fabric ou NeoForge) no lugar do OptiFine ou do vanilla.

**Ganho:** O projeto declara ~90% menos custo de CPU na renderização e ~40% menos VRAM. Pede OpenGL 4.5, que o radeonsi da RX 580 tem.

**Fonte:** [Sodium vs OptiFine 2026](https://www.switchbladegaming.com/minecraft/sodium-vs-optifine/); [GitHub Sodium](https://github.com/CaffeineMC/sodium)

**Nota:** Números do próprio projeto, sem teste controlado; numa CPU muito velha o OptiFine foi melhor.

#### 310. gpu-screen-recorder pro replay instantâneo
**Categoria:** jogo · **Componente:** gravação de jogo · **Esforço:** baixo · **Risco:** baixo

Usar o modo replay do gpu-screen-recorder (guarda os últimos segundos e salva num atalho), codificando HEVC na RX 580.

**Ganho:** Em 4K numa GTX 1080: Zelda BotW ficou em 30 fps gravando contra ~7 com OBS e NVENC; GTA V em ~58 contra 23.

**Fonte:** [Korben: GPU Screen Recorder](https://korben.info/en/gpu-screen-recorder-record-screen-without-losing-fps.html)

**Nota:** Teste em NVIDIA. No Wayland só grava a tela inteira. É o par do wl-screenrec quando precisa de replay.

#### 311. Mouse e controle a 1000 Hz no USB
**Categoria:** jogo · **Componente:** usbhid / xpad · **Esforço:** baixo · **Risco:** médio

Pôr usbhid.mousepoll=1, usbhid.jspoll=1 e xpad.cpoll=1 na linha do kernel ou em /etc/modprobe.d; conferir com systool -m usbhid -A mousepoll.

**Ganho:** Mouse que pede 10 ms roda a 125 Hz (8 ms entre leituras); com mousepoll=1 vira 1000 Hz (1 ms entre leituras).

**Fonte:** [Arch Wiki: Mouse polling rate](https://wikipedia.jakami.de/content/archlinux_en_all_maxi_2026-04/Mouse_polling_rate); [Wiki Batocera: latência](https://wiki.batocera.org/_export/raw/latency_reduction_and_performance)

**Nota:** Só muda aparelho que aceita a taxa; mouse gamer já costuma vir a 1000 Hz. Recarregar o usbhid pode deixar teclado e mouse mudos.

#### 312. Portais do niri bem configurados
**Categoria:** desktop · **Componente:** xdg-desktop-portal · **Esforço:** baixo · **Risco:** baixo

Ter um niri-portals.conf explícito (gnome pra captura de tela, gtk pro resto) e não deixar portal de outro desktop instalado à toa.

**Ganho:** Com um backend que não serve pro desktop carregando primeiro, apps que usam portal ficavam de 25 s a 2 min parados até o tempo esgotar.

**Fonte:** [Launchpad #2013116](https://bugs.launchpad.net/ubuntu/+source/xdg-desktop-portal-gnome/+bug/2013116); [Arch FS#78627](https://bugs.archlinux.org/task/78627)

**Nota:** Teste rápido: o seletor de arquivo do Firefox tem que abrir na hora.

#### 313. SBC-XQ forçado nos fones sem LDAC
**Categoria:** áudio · **Componente:** WirePlumber Bluetooth · **Esforço:** baixo · **Risco:** baixo

Em fones só com SBC ou AAC, pôr bluez5.enable-sbc-xq = true e manter sbc_xq em bluez5.codecs; o padrão depende da lista de quirks de cada aparelho.

**Ganho:** SBC comum vai a 328 kbps (bitpool 53); o SBC-XQ fica em ~452 kbps e chega a 551 kbps, perto do aptX HD (529).

**Fonte:** [Wikipedia: SBC](https://en.wikipedia.org/wiki/SBC_(codec)); [README SBC-XQ do PipeWire](https://git.progress-linux.org/packages/graograman/pipewire/tree/spa/plugins/bluez5/README-SBC-XQ.md); [Docs WirePlumber: Bluetooth](https://pipewire.pages.freedesktop.org/wireplumber/daemon/configuration/bluetooth.html)

**Nota:** Fone barato pode cortar com bitpool alto; aí desligar.

#### 314. Codec Bluetooth pelo uso: baixa latência no jogo
**Categoria:** áudio · **Componente:** WirePlumber Bluetooth · **Esforço:** baixo · **Risco:** baixo

No jogo, usar o modo de baixa latência do fone (quando existe) ou SBC; deixar LDAC e AAC pra música. Pro competitivo, fone com fio.

**Ganho:** Medido no PipeWire: SBC em baixa latência 151 ms, SBC normal 275 ms, LDAC 271 ms, AAC 351 ms; com fio, 93 a 117 ms.

**Fonte:** [Gist: latência por codec](https://gist.github.com/mrintrepide/700f7065aba9974ee23aa6e3fe3688c1)

**Nota:** O modo de baixa latência se liga no app do fabricante e desliga o LDAC. O nula-gamer pode trocar o perfil.

#### 315. Economia de memória do Chromium ligada por padrão
**Categoria:** desktop · **Componente:** Chromium (política do sistema) · **Esforço:** baixo · **Risco:** baixo

Ligar o Memory Saver (descarta abas paradas) e o Energy Saver numa política em /etc/chromium/policies/managed, pra valer pra todo usuário.

**Ganho:** O Google diz que os dois modos juntos fazem o Chrome usar até 40% e 10 GB menos memória.

**Fonte:** [Google: novos recursos do Chrome](https://blog.google/products/chrome/new-chrome-features-to-save-battery-and-make-browsing-smoother/)

**Nota:** Número do próprio Google, sem separar os dois modos. Aba descartada recarrega ao voltar.

#### 316. Brave quando precisar de um Chromium
**Categoria:** desktop · **Componente:** navegador baseado em Chromium · **Esforço:** baixo · **Risco:** baixo

Se o usuário quiser um navegador Chromium, oferecer o Brave (bloqueio de anúncio embutido) no lugar do Chrome.

**Ganho:** No mesmo roteiro de abas, o Brave usou 860 MB contra 1516 MB do Chrome (43% menos) e 1327 MB do Firefox; o teste credita parte disso ao bloqueio de anúncios.

**Fonte:** [Notebookcheck: RAM dos navegadores](https://www.notebookcheck.net/Checking-how-much-RAM-popular-Web-browsers-use.975889.0.html)

**Nota:** Teste no Windows; no Linux a proporção deve ser parecida, mas não foi medida.

#### 317. Não instalar indexador de arquivos (localsearch/tracker, baloo)
**Categoria:** desktop · **Componente:** indexador de arquivos · **Esforço:** baixo · **Risco:** baixo

Não puxar localsearch/tracker nem baloo como dependência; se um app exigir, deixar o serviço desligado por padrão.

**Ganho:** Num bug do KDE, o extrator do baloo usou 25 a 40% de CPU e 3 GB de RAM indexando, com pico de 8,3 GB; o tracker-miner-fs-3 deixou a CPU em 100% e derrubou a bateria de 6 a 7 h pra menos de 1 h.

**Fonte:** [KDE bug 500665](https://bugs.kde.org/show_bug.cgi?id=500665); [Fórum Framework](https://community.frame.work/t/tracker-miner-fs-3-consumes-a-lot-of-battery/53468)

**Nota:** A busca de arquivos fica com plocate e busca paralela, que já estão na lista.

#### 318. Apagar o LED RGB do PC
**Categoria:** energia · **Componente:** OpenRGB · **Esforço:** baixo · **Risco:** baixo

Incluir OpenRGB e um perfil que apaga os LEDs no boot e no modo eco.

**Ganho:** Num desktop Ryzen 2600, apagar o RGB das ventoinhas poupou 7,6 W parado.

**Fonte:** [engineered.at: desktop de 65 W pra 27,6 W](https://engineered.at/articles/reducing-power-consumption-of-a-desktop-pc)

**Nota:** Só vale se o PC tiver RGB; o ganho depende de quantos LEDs.

#### 319. Apagar o monitor quando o PC fica parado
**Categoria:** energia · **Componente:** niri + swayidle · **Esforço:** baixo · **Risco:** baixo

Usar swayidle pra chamar niri msg action power-off-monitors depois de uns 10 minutos, e consoleblank=600 no TTY.

**Ganho:** No teste do Matt Gadient, apagar a saída de vídeo baixou o PC de 9 a 10 W pra 7 W, sem contar o monitor.

**Fonte:** [Matt Gadient: 7 W parado](https://mattgadient.com/7-watts-idle-on-intel-12th-13th-gen-the-foundation-for-building-a-low-power-server-nas)

**Nota:** O monitor em si poupa ainda mais; vale também o cadeado de tela que já existe.

#### 320. Conferir o sono profundo do monitor no menu dele
**Categoria:** energia · **Componente:** monitor (OSD) · **Esforço:** baixo · **Risco:** baixo

No guia do Nula, mandar ligar o modo de economia ou desligamento automático no menu do monitor e medir com tomada medidora.

**Ganho:** Num monitor ViewSonic, depois de desligar o PC ele ficou em 38 W por uns 15 minutos antes de entrar em sono profundo.

**Fonte:** [Guru3D: ViewSonic XG240R](https://www.guru3d.com/review/viewsonic-elite-xg240r-monitor-review/page-8/)

**Nota:** Depende do modelo; nada muda no sistema, é instrução no guia.

#### 321. Controle Xbox no cabo ou no dongle, não no Bluetooth
**Categoria:** jogo · **Componente:** controle Xbox Series + xpad/xone · **Esforço:** baixo · **Risco:** baixo

Jogar com o controle Xbox Series ligado por USB (driver xpad do kernel) ou pelo adaptador sem fio da Microsoft (driver xone), e deixar o Bluetooth só pra uso casual.

**Ganho:** Medição do Gamepadla no Xbox Series: nota de latência 10,4 ms no cabo e 11,1 ms no dongle contra 16,7 ms no Bluetooth; só o botão vai de 6,5 ms no cabo pra 12,2 ms no Bluetooth.

**Fonte:** [Gamepadla: DualSense contra Xbox](https://gamepadla.com/versus/sony-dualsense_vs_xbox-core-controller.html)

**Nota:** Medido pelo site, provavelmente no Windows; no Linux o caminho do driver muda. O xone fica fora do kernel e precisa ser empacotado.

#### 322. DualSense pelo Bluetooth, que é mais rápido que o cabo
**Categoria:** jogo · **Componente:** DualSense + hid-playstation · **Esforço:** baixo · **Risco:** baixo

No controle do PS5, preferir o Bluetooth (driver hid-playstation do kernel) ao cabo USB nos jogos rápidos; conferir com evhz ou com o teste do próprio jogo.

**Ganho:** Gamepadla no DualSense: nota de latência 8,1 ms no Bluetooth contra 12,1 ms no cabo; o botão sai de 11,3 ms no cabo pra 6 ms sem fio, com leitura a 980 Hz.

**Fonte:** [Gamepadla: DualSense contra Xbox](https://gamepadla.com/versus/sony-dualsense_vs_xbox-core-controller.html)

**Nota:** É o contrário do controle Xbox, então a regra é por modelo, não geral. Gasta bateria do controle; medição feita pelo site, não no Linux.

#### 323. ImmediatelyFast no Minecraft Java
**Categoria:** jogo · **Componente:** Minecraft Java (Fabric) · **Esforço:** baixo · **Risco:** baixo

Somar o mod ImmediatelyFast ao Sodium, que junta em lote o desenho de entidades, HUD, texto, mapas e baús.

**Ganho:** Na página do mod (Ryzen 5 1600 e GTX 1060): 1.000 vacas de 21 pra 82 fps com Sodium; 200 placas de 110 pra 300 fps; HUD de 335 pra 630 fps; 400 baús de 315 pra 410 fps.

**Fonte:** [Modrinth: ImmediatelyFast](https://modrinth.com/mod/immediatelyfast)

**Nota:** Só ajuda quando o gargalo é a CPU; com Iris ligado o ganho cai (de 60 pra 76 fps nas vacas).

#### 324. FerriteCore pra gastar menos RAM no Minecraft
**Categoria:** memória · **Componente:** Minecraft Java (Fabric/NeoForge) · **Esforço:** baixo · **Risco:** baixo

Instalar o FerriteCore em qualquer instância com mods; ele compacta estados de blocos e modelos na memória sem mudar o jogo.

**Ganho:** Na página do mod, o pacote All Of Fabric 3 foi de 1.792 MB pra 984 MB de heap usado depois de gerar o mesmo mundo e esperar 2 minutos (cerca de 45% a menos).

**Fonte:** [CurseForge: FerriteCore](https://www.curseforge.com/minecraft/mc-mods/ferritecore-fabric)

**Nota:** O ganho é maior em pacotes grandes; em Minecraft puro com poucos mods a diferença é pequena.

#### 325. C2ME pra gerar mundo novo no Minecraft
**Categoria:** jogo · **Componente:** Minecraft Java (Fabric) · **Esforço:** baixo · **Risco:** médio

Usar o C2ME no mundo novo ou ao pré-gerar o mapa com o Chunky, pra espalhar a geração de chunks pelas 12 threads do 4600G.

**Ganho:** Benchmark da página (Xeon a 3,2 GHz): 55 chunks por segundo com 2 threads contra 20 no vanilla; com 16 threads, 459 contra 42; numa thread só, 29 contra 13.

**Fonte:** [Modrinth: C2ME](https://modrinth.com/mod/c2me-fabric)

**Nota:** Fazer backup do mundo; só a versão mais nova do jogo tem suporte completo e geradores de outros mods podem quebrar.

#### 326. hintslight como padrão, nunca hintfull
**Categoria:** desktop · **Componente:** fontconfig + FreeType · **Esforço:** baixo · **Risco:** baixo

Manter hintstyle em hintslight no fonts.conf do sistema e no gsettings, e não deixar tema ou app trocar pra hintfull. Em tela de alta densidade (escala 2), dá pra ir de hintnone.

**Ganho:** Medido aqui com ftbench na Noto Sans em 13 px: carregar um glifo leva 20,9 µs com hintfull (bytecode TrueType), 3,6 µs com hintslight e 0,57 µs sem hinting, ou seja, 83% a menos no slight.

**Fonte:** Medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O custo pesa na primeira vez que cada glifo aparece (abrir app, trocar tamanho), porque depois o cairo e o Pango guardam em cache. Na DejaVu o hintfull é barato (1,1 µs); quem paga é a Noto.

#### 327. Antisserrilhado em tons de cinza, sem subpixel
**Categoria:** desktop · **Componente:** fontconfig + FreeType · **Esforço:** baixo · **Risco:** baixo

Deixar rgba=none e lcdfilter=lcdnone no fontconfig e no Firefox/Qt, em vez de forçar subpixel RGB.

**Ganho:** Medido aqui com ftbench na Noto Sans em 13 px: renderizar um glifo leva 2,02 µs em cinza contra 3,36 µs em LCD (40% a menos), e o bitmap em cinza tem um terço do tamanho do bitmap RGB no cache de glifos.

**Fonte:** Medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O GTK4 já ignora subpixel; o ganho fica nos apps GTK3, Qt e no Firefox. Em monitor de baixa densidade, há quem prefira o subpixel pela nitidez.

#### 328. Cache do fontconfig sempre pronto, inclusive na ISO
**Categoria:** desktop · **Componente:** fontconfig · **Esforço:** baixo · **Risco:** baixo

Rodar fc-cache -s na geração da ISO e depois de instalar fonte à mão em ~/.local/share/fonts; o nula pode avisar quando fc-cache -v mostrar pasta sem cache válido.

**Ganho:** Medido aqui com 510 fontes: fc-match levou 7 ms com cache válido contra 233 ms sem cache, e isso se repete em cada app que abre enquanto o cache não existe.

**Fonte:** Medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Os pacotes de fonte do Void já rodam o fc-cache; o risco é fonte copiada à mão ou cache invalidado por data de arquivo na ISO.

#### 329. Tema de ícones enxuto
**Categoria:** armazenamento · **Componente:** tema de ícones · **Esforço:** baixo · **Risco:** baixo

Usar Adwaita, ou só a variante do Papirus que você usa, e rodar gtk-update-icon-cache depois de instalar.

**Ganho:** Medido aqui: o Papirus ocupa 210 MB em 82 mil arquivos e tem um icon-theme.cache de 2,9 MB, que todo app GTK mapeia; o Adwaita ocupa 14 MB em 859 arquivos com cache de 39 KB.

**Fonte:** Medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O cache mapeado é compartilhado entre os apps, então a RAM real é menor que 2,9 MB por app. O ganho grande é disco e tempo de atualização.

#### 330. Uma só instância do terminal pra todas as janelas
**Categoria:** memória · **Componente:** terminal · **Esforço:** baixo · **Risco:** médio

Abrir o terminal em modo servidor no início da sessão (foot --server com footclient, ou alacritty --daemon com alacritty msg create-window) e ligar o atalho ao cliente.

**Ganho:** Medido aqui com o foot no sway sem tela: 5 janelas separadas somaram 66 MB de RSS (29 MB de PSS); 5 janelas no servidor ficaram em 20 MB de RSS (12 MB de PSS), e cada cliente gasta menos de 1 MB.

**Fonte:** Medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Se o servidor cair, todas as janelas fecham junto. A janela nova também abre mais rápido porque as fontes já estão carregadas.

#### 331. Histórico de rolagem do terminal no tamanho certo
**Categoria:** memória · **Componente:** terminal · **Esforço:** baixo · **Risco:** baixo

Deixar o scrollback em 1000 a 3000 linhas (scrollback.lines no foot, scrolling.history no Alacritty, que vem com 10 mil) e usar less ou arquivo pra saída longa.

**Ganho:** Medido aqui com o foot em tela cheia depois de imprimir 150 mil linhas: 35 MB de RSS com 1000 linhas, 91 MB com 10 mil e 524 MB com 100 mil.

**Fonte:** Medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O custo cresce com a largura da janela, porque cada linha guarda todas as colunas.

#### 332. mako ou fnott no lugar do swaync
**Categoria:** memória · **Componente:** notificações · **Esforço:** baixo · **Risco:** baixo

Usar um daemon de notificação simples (mako ou fnott) e só usar o swaync se precisar da central de notificações com painel.

**Ganho:** Medido aqui no sway sem tela, depois de uma notificação: mako com 15 MB de RSS (8 MB de PSS) contra 33 MB de RSS (26 MB de PSS) do swaync em GTK; dunst e fnott ficaram perto do mako.

**Fonte:** Medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Sem o painel do swaync, o histórico fica no makoctl history.

#### 333. Sem barramento de acessibilidade quando ninguém usa leitor de tela
**Categoria:** memória · **Componente:** at-spi2 · **Esforço:** baixo · **Risco:** médio

Pôr GTK_A11Y=none (GTK4) e NO_AT_BRIDGE=1 (GTK3) no ambiente da sessão, com um botão no nula pra religar.

**Ganho:** Medido aqui: abrir um app GTK subiu o at-spi-bus-launcher, um dbus-daemon próprio e o at-spi2-registryd, somando 20 MB de RSS (4,7 MB de PSS).

**Fonte:** Medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Quem usa Orca ou outra tecnologia assistiva precisa disso ligado.

#### 334. gvfs só se precisar de lixeira ou rede no gerenciador gráfico
**Categoria:** memória · **Componente:** gvfs · **Esforço:** baixo · **Risco:** baixo

Não instalar gvfs por padrão quando o gerenciador é o Yazi; instalar só junto com Thunar ou PCManFM, se a pessoa quiser lixeira e smb:// na janela.

**Ganho:** Medido aqui: abrir o PCManFM subiu gvfsd, gvfsd-metadata, gvfsd-trash e o monitor de volumes do udisks2, somando 32 MB de RSS (8,2 MB de PSS).

**Fonte:** Medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Sem gvfs, apagar no gerenciador gráfico apaga de vez, e o seletor de arquivos do GTK não mostra compartilhamentos de rede.

#### 335. SSH com AES-GCM antes do ChaCha20
**Categoria:** rede · **Componente:** OpenSSH · **Esforço:** baixo · **Risco:** baixo

No ssh_config, pôr Ciphers aes128-gcm@openssh.com,aes256-gcm@openssh.com,chacha20-poly1305@openssh.com, porque o Zen 2 tem AES-NI.

**Ganho:** Medido aqui com OpenSSL sem AVX-512 e sem VAES (perto do Zen 2): AES-128-GCM a 6,4 GB/s contra 1,9 GB/s do ChaCha20-Poly1305 num núcleo. No gigabit, isso é cerca de 1,8% de um núcleo contra 6,2%.

**Fonte:** Medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O OpenSSH usa um Poly1305 próprio, então o ChaCha20 real fica ainda mais lento. O ganho aparece em sshfs e rsync por SSH, não no terminal.

#### 336. SSH sem compressão na rede local
**Categoria:** rede · **Componente:** OpenSSH + sshfs · **Esforço:** baixo · **Risco:** baixo

Deixar Compression no nos hosts da rede de casa e não usar sshfs -C nem ssh -C ali; ligar só em link lento de fora.

**Ganho:** Medido aqui: o zlib nível 6, que o SSH usa, comprimiu a 24 MB/s num núcleo, bem abaixo dos cerca de 117 MB/s do gigabit, então a compressão vira o gargalo.

**Fonte:** Medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Muitos guias de sshfs mandam usar -C; na rede local isso atrasa.

#### 337. Samba sem assinatura obrigatória na rede de casa
**Categoria:** rede · **Componente:** Samba · **Esforço:** baixo · **Risco:** médio

Deixar server signing = default no smb.conf da rede de casa e não pôr mandatory sem motivo.

**Ganho:** Na lista do Samba, um servidor com 10 Gbit caiu de cerca de 800 MB/s pra cerca de 20 MB/s com server signing = mandatory, e o problema seguiu no Samba 4.17.

**Fonte:** [Lista do Samba: assinatura obrigatória](https://lists.samba.org/archive/samba/2023-October/246857.html)

**Nota:** A assinatura protege contra ataque de retransmissão; em rede com gente de fora, deixe ligada.

#### 338. SMB cifrado com AES-128-GCM, não CCM
**Categoria:** rede · **Componente:** Samba · **Esforço:** baixo · **Risco:** baixo

Quando precisar de smb encrypt, conferir em smbstatus que a sessão usa AES-128-GCM e manter GCM primeiro em server smb3 encryption algorithms.

**Ganho:** Medido aqui com OpenSSL sem AVX-512 e sem VAES: AES-128-GCM a 6,1 GB/s contra 1,6 GB/s do AES-128-CCM num núcleo, quase 4 vezes. Num teste de 2019 o SMB cifrado com CCM ficou atrás por usar um núcleo só.

**Fonte:** Medido aqui (nuvem, 4 núcleos Xeon); [Teste NFS, SMB e SSHFS](https://blog.jklr.org/2019/08/27/nas-performance-sshfs-nfs-smb.html)

**Nota:** O Samba usa o GnuTLS, não o OpenSSL; a proporção deve ser parecida, mas o número exato muda.

#### 339. Samba desligado até ter o que compartilhar, e sem nmbd
**Categoria:** memória · **Componente:** Samba · **Esforço:** baixo · **Risco:** baixo

Deixar o serviço smbd com arquivo down no runit, ligar com sv up só quando compartilhar algo, e pôr disable netbios = yes pra não precisar do nmbd.

**Ganho:** Medido aqui: o smbd parado, ouvindo só no 127.0.0.1, ocupou 38 MB de RSS (20 MB de PSS) em três processos, e cada cliente abre mais um.

**Fonte:** Medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Sem NetBIOS, o Windows antigo não acha o PC pelo nome na rede; acessar pelo IP resolve.

#### 340. Impressão sem driver (IPP Everywhere)
**Categoria:** armazenamento · **Componente:** CUPS · **Esforço:** baixo · **Risco:** baixo

Adicionar impressoras de rede com lpadmin -m everywhere e as USB com ipp-usb, sem instalar gutenprint, foomatic e hplip por padrão.

**Ganho:** Medido aqui no apt: printer-driver-all, foomatic-db, openprinting-ppds e hplip puxam 32 pacotes e 86,7 MB; o ipp-usb sozinho ocupa 6,2 MB.

**Fonte:** Medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Impressora velha sem IPP Everywhere ou AirPrint ainda precisa do driver; instalar só o da marca.

#### 341. cups-browsed fora do sistema
**Categoria:** segurança · **Componente:** CUPS · **Esforço:** baixo · **Risco:** baixo

Não instalar nem ligar o cups-browsed; adicionar a impressora uma vez pelo endereço dela.

**Ganho:** A falha CVE-2024-47176 no cups-browsed, que ouve a porta UDP 631 de qualquer origem, levou nota 9,9 de 10, e a Qualys achou mais de 75 mil máquinas com CUPS exposto na internet.

**Fonte:** [Qualys: falhas no CUPS](https://blog.qualys.com/vulnerabilities-threat-research/2024/09/26/critical-unauthenticated-rce-flaws-in-cups-printing-systems)

**Nota:** Sem ele, impressora nova na rede não aparece sozinha; o lpadmin -m everywhere resolve.

#### 342. SANE só com o backend do seu scanner
**Categoria:** desempenho · **Componente:** SANE · **Esforço:** baixo · **Risco:** baixo

Deixar no /etc/sane.d/dll.conf só o backend usado (airscan pra scanner de rede ou multifuncional moderno) e comentar os outros.

**Ganho:** Medido aqui: scanimage -L levou 3,4 s e 32 MB de pico carregando 76 backends, contra menos de 0,01 s e 9 MB só com o airscan.

**Fonte:** Medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Scanner USB antigo precisa do backend da marca; descobrir qual com sane-find-scanner.

#### 343. Logs rotacionados do svlogd comprimidos
**Categoria:** armazenamento · **Componente:** socklog + svlogd · **Esforço:** baixo · **Risco:** baixo

Pôr a linha !zstd no config de cada pasta do socklog, pra o svlogd comprimir cada arquivo ao rotacionar.

**Ganho:** Medido aqui em logs reais de pacote: o zstd -3 deixou o texto 9,8 vezes menor (305 KB pra 31 KB), então o mesmo limite de disco guarda quase 10 vezes mais histórico.

**Fonte:** Medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Os arquivos antigos passam a ser lidos com zstdcat. Combina com o item de rotação por tamanho.

#### 344. Dependências otimizadas no perfil dev do Rust
**Categoria:** compilador · **Componente:** Cargo.toml dos crates do Nula · **Esforço:** baixo · **Risco:** baixo

Pôr [profile.dev.package."*"] opt-level = 2: as dependências saem otimizadas uma vez e ficam no cache, e o seu código continua em debug rápido de recompilar.

**Ganho:** ripgrep de debug buscando em 51 MB: 0,335 s contra 0,041 s (8 vezes mais rápido). A primeira build limpa sobe de 10,1 s para 28,3 s, e o rebuild incremental não muda.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Vale mais em ferramenta que roda pesado nos testes; a build limpa fica mais cara só na primeira vez.

#### 345. Debug só com tabela de linhas no perfil dev
**Categoria:** compilador · **Componente:** Cargo.toml dos crates do Nula · **Esforço:** baixo · **Risco:** baixo

Pôr [profile.dev] debug = "line-tables-only" (backtrace com arquivo e linha continua); quem precisar do gdb completo liga debug = 2 no próprio crate.

**Ganho:** Build de dev limpa do ripgrep: 10,1 s contra 8,4 s (17% menos) e target de 311 MB contra 231 MB (26% menos). Com debug = 0 foi 7,7 s e 148 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Perde as variáveis locais no depurador; dá pra ligar debug cheio só num crate.

#### 346. Um target-dir só pros crates do Nula
**Categoria:** compilador · **Componente:** Cargo (CARGO_TARGET_DIR) · **Esforço:** baixo · **Risco:** baixo

Apontar CARGO_TARGET_DIR (ou build.target-dir no config.toml) dos vários crates do Nula pra uma pasta só, pra reaproveitar as dependências iguais.

**Ganho:** Segundo workspace com as mesmas dependências: 2,73 s contra 10,1 s do zero (73% menos), e 366 MB de disco contra 622 MB em dois targets separados.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Duas builds ao mesmo tempo esperam o lock uma da outra; dependência com features diferentes compila de novo.

#### 347. DT_RELR: relocações compactas no link
**Categoria:** compilador · **Componente:** perfil Nula (LDFLAGS e RUSTFLAGS) · **Esforço:** baixo · **Risco:** baixo

Pôr -Wl,-z,pack-relative-relocs no LDFLAGS e -C link-arg=-Wl,-z,pack-relative-relocs no Rust; precisa de glibc 2.36 ou mais nova, que o Void já tem.

**Ganho:** ripgrep de release sem símbolos: 5,40 MB contra 4,79 MB (11% menor), relocações de 25.595 para 133, e rg --version de 2,00 ms para 1,88 ms (6% mais rápido pra abrir). Na libgit2 em C caiu só 0,7%.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Ganha mais em Rust e C++ com muito ponteiro em tabela; binário não roda em glibc antiga.

#### 348. gc-sections nos programas em C
**Categoria:** compilador · **Componente:** perfil Nula (CFLAGS e LDFLAGS) · **Esforço:** baixo · **Risco:** baixo

Compilar com -ffunction-sections -fdata-sections e linkar com -Wl,--gc-sections, pra jogar fora funções que ninguém chama.

**Ganho:** CLI estático da libgit2: 1,77 MB contra 1,27 MB sem símbolos (28% menor), build no mesmo tempo (11,5 contra 11,9 s).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Em .so quase não muda, porque tudo que é exportado fica. O Rust já faz isso sozinho.

#### 349. Debug dos pacotes -dbg comprimido com zstd
**Categoria:** armazenamento · **Componente:** xbps-src (pacotes -dbg) · **Esforço:** baixo · **Risco:** baixo

Ao separar o debug, rodar objcopy --compress-debug-sections=zstd no arquivo .debug; gdb e perf leem direto.

**Ganho:** Debug do ripgrep: 25,0 MB cru, 7,3 MB em zlib e 6,5 MB em zstd (74% menor). Na libgit2: 5,98 MB para 2,84 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Precisa de binutils, gdb e elfutils novos o bastante pra zstd; o Void já tem.

#### 350. PyPy pros scripts Python longos de laço puro
**Categoria:** desempenho · **Componente:** PyPy · **Esforço:** baixo · **Risco:** médio

Rodar com pypy3 os scripts que passam segundos em laço de Python puro (conversão, análise de log); os curtos continuam no python3.

**Ganho:** Teste com laços, objetos e dicionários: 1,09 s no CPython 3.12 contra 0,28 s no PyPy (3,9 vezes mais rápido).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Gasta 189 MB contra 10 MB e demora 26 ms contra 13 ms pra abrir; biblioteca em C pode não funcionar.

#### 351. TypeScript rodando direto no node, sem tsx nem ts-node
**Categoria:** ferramentas · **Componente:** Node.js 22.18 ou mais novo · **Esforço:** baixo · **Risco:** baixo

Rodar scripts .ts com node arquivo.ts, que já tira os tipos sozinho; checagem de tipo fica com o compilador, fora do caminho do script.

**Ganho:** Script TS curto: 0,128 s no node direto contra 0,250 s no tsx (2 vezes mais rápido), mesma RAM (100 MB). O ts-node nem rodou com o TypeScript atual.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon); [Node.js 22.18.0 (LTS)](https://nodejs.org/en/blog/release/v22.18.0)

**Nota:** Não aceita enum nem namespace; código assim continua precisando de transpilação.

#### 352. Fotos JPEG guardadas em JPEG XL sem perda
**Categoria:** armazenamento · **Componente:** libjxl (cjxl e djxl) · **Esforço:** baixo · **Risco:** baixo

Converter o acervo de fotos com cjxl foto.jpg foto.jxl; o djxl devolve o JPEG original idêntico quando precisar mandar pra alguém.

**Ganho:** 11 fotos JPEG: 1,69 MB contra 1,42 MB (16% menor), e as 11 voltaram idênticas bit a bit; 0,42 s pra converter tudo.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Nem todo programa abre .jxl; o glycin e o Firefox recente abrem.

#### 353. noextract no xbps pras traduções que você não lê
**Categoria:** armazenamento · **Componente:** xbps.d (noextract) · **Esforço:** baixo · **Risco:** baixo

Em /etc/xbps.d, pôr noextract=/usr/share/locale/* e depois noextract=!/usr/share/locale/pt_BR/* (e en se quiser); /usr/share/doc pode ir junto.

**Ganho:** 16 pacotes de desktop (238 MB instalados): 102 MB eram traduções (43%), e só o pt_BR dava 1,8 MB. Em 33 pacotes de base, doc era 4,4%.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon); [xbps.d(5)](https://man.voidlinux.org/xbps.d.5)

**Nota:** Manter as man pages; o xbps-pkgdb pode reclamar de arquivo faltando.

#### 354. Clone sem blobs (blob:none) pras fontes grandes
**Categoria:** ferramentas · **Componente:** git · **Esforço:** baixo · **Risco:** médio

Clonar repositórios grandes que você só compila com git clone --filter=blob:none; o histórico de commits vem todo e os arquivos antigos só quando pedir.

**Ganho:** eigen no gitlab.com: 8,96 s e 126 MB de .git no clone completo contra 2,80 s e 20 MB sem blobs (69% menos tempo, 84% menos disco).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** git blame virou 231 s contra 0,44 s, porque busca cada versão pela rede: não usar onde você cava histórico.

#### 355. rumdl no lugar do markdownlint
**Categoria:** ferramentas · **Componente:** documentação do Nula · **Esforço:** baixo · **Risco:** baixo

Checar os .md do mdBook e dos READMEs com rumdl, que usa as mesmas regras MD0xx.

**Ganho:** 190 arquivos .md (2,1 MB): 0,086 s e 49 MB no rumdl contra 3,07 s e 221 MB no markdownlint-cli2 (35 vezes mais rápido).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Algumas regras dão contagem diferente (6311 contra 8484 avisos); revisar a config uma vez.

#### 356. prek no lugar do pre-commit
**Categoria:** ferramentas · **Componente:** hooks do git · **Esforço:** baixo · **Risco:** baixo

Trocar pre-commit por prek, que lê o mesmo .pre-commit-config.yaml e é um binário em Rust.

**Ganho:** 5 hooks locais em 430 arquivos: 0,216 s e 29 MB no pre-commit contra 0,060 s e 11 MB no prek (3,6 vezes mais rápido).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Projeto novo; testar hooks com ambiente próprio antes de trocar em tudo.

#### 357. Dica de tamanho do JPEG ao reduzir foto no ImageMagick
**Categoria:** desempenho · **Componente:** ImageMagick · **Esforço:** baixo · **Risco:** baixo

Nos scripts que reduzem JPEG grande, pôr -define jpeg:size=LxA com o dobro do tamanho final, pra o decodificador já ler a foto em escala menor.

**Ganho:** Foto de 6000x4000 para 1600 de largura: 0,388 s contra 0,177 s (2,2 vezes mais rápido), com diferença de 49 dB de PSNR (invisível).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só vale pra JPEG; com o tamanho final exato fica 0,149 s mas perde um pouco de nitidez.

### Ganhos pequenos (358 em diante)

#### 358. RetroArch: Preemptive Frames nos núcleos pesados
**Categoria:** jogo · **Componente:** RetroArch · **Esforço:** baixo · **Risco:** baixo

Nos núcleos de arcade e 32 bits onde o run-ahead pesa, testar Preemptive Frames com o mesmo número de quadros.

**Ganho:** Num i5-6400 com FBNeo, run-ahead de 2 quadros caía pros 40 fps nas explosões; Preemptive Frames de 1 quadro ficou estável e o de 2 só caiu pra 55 a 58 fps.

**Fonte:** [Fórum libretro: RunAhead x Preemptive](https://forums.libretro.com/t/runahead-vs-preemptive-frames/43130)

**Nota:** Relatos de usuários, sem medição de latência; depende do núcleo.

#### 359. RetroArch: Frame Delay automático
**Categoria:** jogo · **Componente:** RetroArch · **Esforço:** baixo · **Risco:** baixo

Ligar o Frame Delay automático com Frame Delay em 0, pra ele ler o controle o mais tarde possível e baixar sozinho se o FPS cair.

**Ganho:** Começa esperando metade do quadro (~8 ms a 60 Hz) antes de rodar o quadro, e reduz se houver queda de quadro ou estalo no som.

**Fonte:** [libretro: Automatic Frame Delay](https://www.libretro.com/index.php/category/frame-delay/)

**Nota:** O próprio libretro chama o ganho de pequeno mas mensurável.

#### 360. DXVK com o modo de baixa latência
**Categoria:** jogo · **Componente:** DXVK (fork low-latency) · **Esforço:** médio · **Risco:** médio

Nos jogos competitivos sem limite de FPS, testar a versão do DXVK com o modo de baixa latência.

**Ganho:** Num teste de 300 cliques medidos na tela, o fork de baixa latência tirou até 0,84 ms; o VRR tirou de 0,26 a 0,45 ms.

**Fonte:** [It's FOSS: X11 x Wayland](https://itsfoss.com/news/x11-vs-wayland-input-latency/)

**Nota:** Ganho pequeno e fork fora do DXVK oficial. Teste feito numa NVIDIA.

#### 361. Jogo com DX11 e DX12: começar pelo DX11
**Categoria:** jogo · **Componente:** DXVK x VKD3D-Proton · **Esforço:** baixo · **Risco:** baixo

Quando o jogo oferece os dois, testar primeiro o modo DX11 (DXVK) e só usar DX12 (VKD3D-Proton) se for mais rápido.

**Ganho:** Shadow of the Tomb Raider: 123 fps pelo DXVK contra 117 pelo VKD3D-Proton (~5% a mais).

**Fonte:** [Fórum GamingOnLinux](https://www.gamingonlinux.com/forum/topic/3994/page=1)

**Nota:** Medido numa RTX 3080; na Polaris o DX12 costuma ser mais fraco, mas medir.

#### 362. Overlay da Steam desligado no jogo que perde FPS
**Categoria:** jogo · **Componente:** Steam · **Esforço:** baixo · **Risco:** baixo

Nas propriedades do jogo que cai de FPS, desligar o overlay da Steam só pra ele.

**Ganho:** Num jogo, o FPS foi de ~20 com o overlay ligado para mais de 140 sem ele.

**Fonte:** [SteamDB: dica de desempenho](https://steamdb.info/patchnotes/19125505); [GamingOnLinux: picos com overlay desligado](https://gamingonlinux.com/2025/05/upcoming-steam-update-should-fix-lag-spikes-on-linux-when-the-steam-overlay-is-disabled)

**Nota:** Caso de um jogo só. Em 2025, desligar o overlay no Linux dava picos de lag (a Valve corrigiu); se voltar, LD_PRELOAD="" %command%.

#### 363. Não subir a qualidade do reamostrador nem a taxa do PipeWire
**Categoria:** áudio · **Componente:** PipeWire · **Esforço:** baixo · **Risco:** baixo

Manter resample.quality no padrão e default.clock.rate em 48000; pra música em 44,1 kHz, usar default.clock.allowed-rates = [ 44100 48000 ] e evitar a reamostragem.

**Ganho:** No PulseAudio, subir o reamostrador de qualidade 1 pra 5 foi de 4,3% pra 13% de CPU (Pentium M). No PipeWire, rodar a 192 kHz deu milhares de xruns e tempos ~4x maiores que a 48 kHz.

**Fonte:** [pulseaudio-discuss: reamostrador](https://lists.freedesktop.org/archives/pulseaudio-discuss/2014-September/021864.html); [PipeWire #1340](https://gitlab.freedesktop.org/pipewire/pipewire/-/issues/1340)

**Nota:** O primeiro número é do reamostrador do PulseAudio, não do PipeWire. Serve pra barrar guias 'audiófilos'.

#### 364. Tirar o áudio HDMI da RX 580 se ninguém usa
**Categoria:** energia · **Componente:** snd_hda_intel + amdgpu · **Esforço:** médio · **Risco:** médio

Se o som sai pela placa-mãe, remover a função de áudio da RX 580 do barramento PCI (echo 1 no remove do dispositivo .1) num serviço de boot, pra ela não segurar a placa acordada.

**Ganho:** Num notebook com RX 5600M a placa ficava ligada gastando 10 W com a tela desligada, e o suspeito era a função de áudio HDMI; amdgpu.audio=0 não resolveu.

**Fonte:** [Fórum Manjaro: GPU AMD sempre ligada](https://forum.manjaro.org/t/amd-discrete-gpu-always-on-with-prime/53092)

**Nota:** Suspeita, não diagnóstico. Só faz sentido junto do item de deixar a RX 580 dormir sozinha.

#### 365. Cliente de e-mail no terminal (aerc ou neomutt)
**Categoria:** desktop · **Componente:** cliente de e-mail · **Esforço:** baixo · **Risco:** baixo

Sugerir aerc ou neomutt (ou Claws Mail se quiser janela) no lugar do Thunderbird ou Evolution.

**Ganho:** Trocar Thunderbird, Evolution ou KMail por Claws Mail ou mutt poupa uns 180 MB de RAM, segundo a tabela de economia do autor.

**Fonte:** [A RAM Dietary Program](https://dansimon.tilde.institute/blog/2021/ram_diet.html)

**Nota:** Número do autor, de 2021, sem método detalhado.

#### 366. Visualizador de imagem leve (imv ou swayimg)
**Categoria:** desktop · **Componente:** visualizador de imagens · **Esforço:** baixo · **Risco:** baixo

Associar imagens a um visualizador leve como imv ou swayimg, e deixar organizadores de foto pesados como opcionais.

**Ganho:** Trocar o DigiKam por um visualizador simples (Geeqie, Ristretto) poupa uns 340 MB de RAM, segundo a mesma tabela.

**Fonte:** [A RAM Dietary Program](https://dansimon.tilde.institute/blog/2021/ram_diet.html)

**Nota:** A comparação é com um organizador de fotos, não com o Loupe.

#### 367. Planilha e texto leves como opção (Gnumeric, AbiWord)
**Categoria:** desktop · **Componente:** suíte de escritório · **Esforço:** baixo · **Risco:** baixo

Oferecer Gnumeric e AbiWord pra tarefa rápida e deixar o LibreOffice pra arquivo .docx/.pptx complexo.

**Ganho:** A tabela do autor dá de 100 a 130 MB de RAM a menos que o LibreOffice.

**Fonte:** [A RAM Dietary Program](https://dansimon.tilde.institute/blog/2021/ram_diet.html)

**Nota:** Compatibilidade com arquivos do Office é pior.

#### 368. Vídeo local no mpv, não numa aba do navegador
**Categoria:** desktop · **Componente:** player de vídeo · **Esforço:** baixo · **Risco:** baixo

Associar arquivos de vídeo ao mpv e, pra vídeo da web, abrir com mpv + yt-dlp em vez da aba.

**Ganho:** A tabela do autor dá uns 100 MB de RAM a menos que assistir no navegador.

**Fonte:** [A RAM Dietary Program](https://dansimon.tilde.institute/blog/2021/ram_diet.html)

**Nota:** Complementa o item de decodificação no hardware do mpv.

#### 369. Desligar o Bluetooth quando não usa
**Categoria:** energia · **Componente:** bluez + rfkill · **Esforço:** baixo · **Risco:** baixo

Deixar o adaptador em rfkill block por padrão e ligar só quando o usuário parear algo.

**Ganho:** Um guia de mini PC estima uns 0,5 W poupados com o Bluetooth desligado.

**Fonte:** [MiniPCLab: guia de energia](https://minipclab.com/blog/mini-pc-power-optimization-guide)

**Nota:** Estimativa, não medição.

#### 370. Fonte do tamanho certo e eficiente em carga baixa
**Categoria:** energia · **Componente:** fonte de alimentação · **Esforço:** alto · **Risco:** baixo

No guia de hardware, dizer que fonte grande demais perde eficiência com o PC parado e sugerir 80 Plus Gold ou melhor do tamanho certo.

**Ganho:** Um guia cita de 5 a 15 W a menos parado com fonte do tamanho certo; um leitor do Matt Gadient mediu 1 W a menos trocando uma de 300 W.

**Fonte:** [HomeTechOps: consumo parado](https://hometechops.com/guides/home-server-power-budget-idle-watts); [Matt Gadient: 7 W parado](https://mattgadient.com/7-watts-idle-on-intel-12th-13th-gen-the-foundation-for-building-a-low-power-server-nas)

**Nota:** É troca de peça; só quando a fonte atual morrer.

#### 371. ModernFix nos pacotes grandes de mods
**Categoria:** memória · **Componente:** Minecraft Java (Forge/NeoForge/Fabric) · **Esforço:** baixo · **Risco:** baixo

Pôr o ModernFix nas instâncias com muitos mods, pra abrir mais rápido e caber em menos heap.

**Ganho:** O autor diz que pacotes Forge de 1.16 a 1.19.2 abrem cerca de 2 vezes mais rápido e que o All The Mods 8 roda com 3 GB ou menos de memória alocada.

**Fonte:** [Modrinth: ModernFix](https://modrinth.com/mod/ModernFix)

**Nota:** Números do próprio autor, sem medição publicada; algumas opções que economizam mais vêm desligadas.

#### 372. Minecraft com heap de 4 a 6 GB, não metade da RAM
**Categoria:** memória · **Componente:** Minecraft Java (JVM G1) · **Esforço:** baixo · **Risco:** baixo

No Prism ou no launcher, fixar -Xms e -Xmx iguais entre 4 e 6 GB (até 8 GB só com Distant Horizons) em vez de dar 8 a 12 GB por costume.

**Ganho:** Teste do MineGuard com G1: pausa média de 28 ms com 8 GB e 35 ms com 16 GB; p99 de 145 contra 180 ms e pior pausa de 312 contra 410 ms. Heap maior deixa a coleta mais lenta.

**Fonte:** [MineGuard: ZGC contra G1](https://mineguard.pro/en/blog/zgc-vs-g1gc-minecraft-java-21-benchmark); [Modrinth: Distant Horizons](https://modrinth.com/mod/distanthorizons)

**Nota:** O teste foi num servidor Paper com 200 jogadores; no cliente o efeito é menor, mas o espaço sobra pra RAM do sistema com 16 GB.

#### 373. Servidor de Minecraft em casa com ZGC geracional
**Categoria:** jogo · **Componente:** servidor Minecraft (Java 21+) · **Esforço:** baixo · **Risco:** baixo

No servidor local ou de amigos, usar -XX:+UseZGC (no Java 21, somar -XX:+ZGenerational) no lugar das flags do Aikar.

**Ganho:** Teste do MineGuard com 16 GB de heap: pausa média de 35 ms no G1 contra 0,18 ms no ZGC; p99 de 180 contra 0,9 ms; TPS nunca abaixo de 19,6 contra queda a 18,4 no G1.

**Fonte:** [MineGuard: ZGC contra G1](https://mineguard.pro/en/blog/zgc-vs-g1gc-minecraft-java-21-benchmark)

**Nota:** Custa mais CPU (5,8% contra 3,2% na coleta) e uns 10 a 20% a mais de memória; com heap de 4 GB a vantagem é pequena. Não usar no cliente.

#### 374. Factorio com mimalloc e páginas grandes de 1 GB
**Categoria:** jogo · **Componente:** Factorio (nativo) + glibc/kernel · **Esforço:** médio · **Risco:** médio

Reservar algumas páginas de 1 GB no boot (hugepagesz=1G hugepages=4 num PC de 16 GB) e abrir o Factorio com LD_PRELOAD da libmimalloc de 64 bits e MIMALLOC_RESERVE_HUGE_OS_PAGES=3.

**Ganho:** Relato no fórum oficial: num mapa pesado de Space Age, de 27 pra 37 a 42 UPS (7950X); outro jogador viu cerca de 2,8% a mais com páginas de 1 GB contra 2 MB.

**Fonte:** [Fórum Factorio: otimização](https://forums.factorio.com/viewtopic.php?p=677847); [Fórum Factorio: páginas grandes](https://forums.factorio.com/viewtopic.php?p=585715)

**Nota:** A memória reservada some do resto do sistema; com 16 GB, não passar de 4 GB. Só vale em fábrica grande, e outro relato não viu ganho só com o mimalloc.

#### 375. Factorio: salvar sem travar (non-blocking-saving)
**Categoria:** jogo · **Componente:** Factorio (nativo Linux) · **Esforço:** baixo · **Risco:** médio

No config.ini do Factorio, pôr non-blocking-saving=true; no Linux o jogo faz fork e salva na cópia enquanto continua rodando.

**Ganho:** No fórum, o autosave normal trava o jogo de 1 a 2 segundos e um mapa de 130 MB salvou sem pausa perceptível com a opção ligada.

**Fonte:** [Fórum Factorio: autosave concorrente](https://forums.factorio.com/viewtopic.php?p=329991)

**Nota:** Experimental; houve relato de 4 a 5 s de engasgo num servidor e de travamento salvando à mão durante o autosave. O fork pode dobrar o uso de RAM por um instante.

#### 376. Steam baixando sem HTTP/2
**Categoria:** rede · **Componente:** Steam (steam_dev.cfg) · **Esforço:** baixo · **Risco:** baixo

Pôr a linha @nClientDownloadEnableHTTP2PlatformLinux 0 em ~/.steam/steam/steam_dev.cfg e reiniciar a Steam.

**Ganho:** No fórum do CachyOS, um usuário foi de cerca de 500 Mbit/s com HTTP/2 pra cerca de 1,5 Gbit/s sem ele; no do Manjaro, quem tinha 21 Mbit/s numa linha de 800 Mbit/s disse que melhorou na hora.

**Fonte:** [Fórum CachyOS: download da Steam](https://discuss.cachyos.org/t/steam-download-speed-capped-in-cachyos/27205); [Fórum Manjaro: download lento](https://forum.manjaro.org/t/unexpectedly-slow-download-speed-on-steam-on-manjaro/153129/8)

**Nota:** Relatos isolados; só muda algo em quem tem link rápido. Não somar as linhas que aumentam conexões, que pioraram pra alguns.

#### 377. Limpar prefixos e cache de shader de jogos desinstalados
**Categoria:** armazenamento · **Componente:** Steam compatdata e shadercache · **Esforço:** baixo · **Risco:** médio

Um script do Nula que lista as pastas de steamapps/compatdata e steamapps/shadercache cujo número não tem mais jogo instalado; apagar o shadercache direto e o compatdata só depois de conferir os saves.

**Ganho:** Num guia do Junk Store, limpar prefixos mortos, cache órfão e instaladores velhos liberou cerca de 150 GB (de 52,4 pra 202,1 GB livres).

**Fonte:** [Junk Store: arquivos órfãos](https://www.junkstore.xyz/tutorials/clear-orphaned-game-files/)

**Nota:** O número inclui instaladores e vem de uma máquina com muitos jogos. O compatdata pode guardar saves fora da Steam Cloud: fazer backup com o Ludusavi antes.

#### 378. Cache de shader do Mesa em arquivo único (Mesa-DB)
**Categoria:** armazenamento · **Componente:** Mesa disk cache · **Esforço:** baixo · **Risco:** baixo

Pôr MESA_DISK_CACHE_DATABASE=1 no ambiente da sessão, trocando milhares de arquivos pequenos em ~/.cache/mesa_shader_cache por um banco em partes com limite de tamanho e despejo por uso.

**Ganho:** Segundo o autor do cache de arquivo único no Mesa, o modelo de um arquivo por shader pode inflar o cache no disco a mais de 3 vezes o tamanho real por causa do bloco mínimo; o tempo de carga ficou igual.

**Fonte:** [Mesa MR 7725](https://gitlab.freedesktop.org/mesa/mesa/-/merge_requests/7725); [Mesa: variáveis de ambiente](https://docs.mesa3d.org/envvars)

**Nota:** Diferente de MESA_DISK_CACHE_SINGLE_FILE, que não respeita limite de tamanho. O cache antigo não migra: o primeiro jogo depois da troca recompila.

#### 379. Jogos nativos fora de partição NTFS
**Categoria:** armazenamento · **Componente:** biblioteca Steam + ntfs-3g · **Esforço:** baixo · **Risco:** baixo

Se a máquina tem Windows junto, não pôr a biblioteca de jogos do Linux na partição NTFS; usar uma pasta em ext4, XFS ou Btrfs e baixar o jogo de novo.

**Ganho:** No fórum do Manjaro, o Antichamber nativo carregava em cerca de 15 s num HD com ext4 contra cerca de 1 minuto no NTFS por ntfs-3g.

**Fonte:** [Fórum Manjaro: jogos em NTFS](https://forum.manjaro.org/t/slow-loading-times-on-native-games-running-from-a-ntfs-partition/55354)

**Nota:** Relato único e em HD; outros jogos carregaram normal. O Proton também não funciona em exFAT.

#### 380. Heroic no lugar do Epic Games Launcher no Wine
**Categoria:** jogo · **Componente:** Heroic (legendary) + Epic · **Esforço:** baixo · **Risco:** baixo

Instalar e abrir os jogos da Epic pelo Heroic, sem deixar o Epic Games Launcher rodando dentro de um prefixo do Wine.

**Ganho:** No Windows, o Epic Launcher parado manteve núcleos acordados: um Ryzen 7 5800X caiu de 50 para 37 °C ao fechar o launcher; ele roda 5 processos e falou com mais de 22 servidores em uma hora.

**Fonte:** [HotHardware: Epic Launcher ocioso](https://hothardware.com/news/epic-games-shenanigans-with-cpus)

**Nota:** Medição de 2020 no Windows; no Wine o custo não foi medido. Alguns jogos com anticheat ou DRM da Epic ainda pedem o launcher.

#### 381. RPCS3 na build mais nova, não a parada do repositório
**Categoria:** jogo · **Componente:** RPCS3 · **Esforço:** baixo · **Risco:** baixo

Empacotar o RPCS3 a partir das builds frequentes (AppImage) e atualizar com o próprio atualizador, em vez de congelar uma versão no xbps.

**Ganho:** Entre as builds 0.0.40-19096 e 19151 (abril de 2026), uma otimização do recompilador de SPU deu de 5 a 7% a mais de FPS no Twisted Metal, e ajudou até um Athlon 3000G no Gran Turismo 5.

**Fonte:** [Tom's Hardware: RPCS3](https://www.tomshardware.com/video-games/playstation/rpcs3-ps3-emulator-gets-cell-cpu-breakthrough-that-improves-performance-in-all-games)

**Nota:** Ganho de um jogo só, medido pelos desenvolvedores; builds novas às vezes regridem jogos específicos.

#### 382. Cache de tradução persistente (PPTC) no emulador de Switch
**Categoria:** jogo · **Componente:** Ryujinx e forks (Ryubing) · **Esforço:** baixo · **Risco:** baixo

Conferir que Enable Profiled Persistent Translation Cache está ligado em Settings > System e deixar o cache na mesma pasta entre versões.

**Ganho:** Quando o PPTC chegou, a equipe do Ryujinx mediu até 70% menos tempo de carregamento em quase todo jogo a partir da segunda abertura.

**Fonte:** [Wccftech: Ryujinx PPTC](https://wccftech.com/ryujinx-nintendo-switch-emulator-version-1-0-4709-loading-times-70/)

**Nota:** A primeira abertura continua lenta enquanto o cache é montado; atualizar o emulador pode invalidar o cache.

#### 383. Abrir o jogo sem gamescope quando não precisa de escala
**Categoria:** jogo · **Componente:** gamescope + niri · **Esforço:** baixo · **Risco:** baixo

No nula-gamer, chamar o gamescope só nos jogos que precisam de FSR, escala inteira ou resolução forçada; os outros abrem direto no niri.

**Ganho:** No fórum da Framework (Cyberpunk 2077, Ryzen AI 7 350), a média foi de 68 a 70 fps no KDE e 69 no COSMIC contra 57 fps na sessão do gamescope.

**Fonte:** [Fórum Framework: KDE, COSMIC e gamescope](https://community.frame.work/t/benchmarking-cyberpunk-2077-on-ryzen-ai-7-350-in-kde-cosmic-and-gamescope/77470)

**Nota:** Relato único, com o jogo preso no XWayland dentro do gamescope; medir na RX 580 com o MangoHud antes de virar regra.

#### 384. Jogo de poucas threads preso num CCX só
**Categoria:** desempenho · **Componente:** taskset + Zen 2 (4600G) · **Esforço:** médio · **Risco:** médio

Pros jogos antigos que usam até 4 threads, abrir com taskset -c 0-2,6-8 %command% (conferir em lscpu -e quais threads ficam no mesmo CCX), evitando a troca de dados entre os dois CCX de 3 núcleos.

**Ganho:** No Shadow of Mordor nativo num Ryzen 1700, prender o jogo no primeiro CCX deu cerca de 30% a mais nas partes limitadas pela CPU.

**Fonte:** [GamingOnLinux: Shadow of Mordor no Ryzen](https://www.gamingonlinux.com/2017/05/shadow-of-mordor-on-amd-ryzen-cpu-suffers-from-a-performance-hit-due-to-non-optimal-thread-scheduling); [CapFrameX: latência entre núcleos](https://capframex.com/blog/post/The%20impact%20of%20intercore%20latencies%20on%20the%20gaming%20performance)

**Nota:** Teste antigo em Zen 1; no Zen 3 a CapFrameX viu diferença marginal. Jogo moderno com muitas threads perde com só 6. Pode brigar com o scx_lavd.

#### 385. conf.d do fontconfig enxuto
**Categoria:** desktop · **Componente:** fontconfig · **Esforço:** baixo · **Risco:** médio

Tirar de /etc/fonts/conf.d os arquivos de famílias e línguas que não estão instaladas, deixando os de hinting, antisserrilhado e fontes padrão.

**Ganho:** Medido aqui: fc-match levou 9,7 ms com os 55 arquivos padrão contra 5,8 ms com uma configuração mínima, uns 4 ms a menos por app que abre.

**Fonte:** Medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Ganho pequeno; tirar o arquivo errado muda a fonte escolhida. Testar com fc-match antes e depois.

#### 386. Emoji em COLRv1 no lugar do bitmap CBDT
**Categoria:** armazenamento · **Componente:** fonte de emoji · **Esforço:** baixo · **Risco:** médio

Trocar o Noto Color Emoji em bitmap (CBDT) pela versão vetorial COLRv1, que o FreeType 2.13 e o cairo 1.18 já desenham.

**Ganho:** O Google diz que o Noto Emoji cai de 9 MB em bitmap pra 1,85 MB em COLRv1 com WOFF2, e o vetor escala sem ficar borrado.

**Fonte:** [Chrome: fontes COLRv1](https://developer.chrome.com/blog/colrv1-fonts?hl=en)

**Nota:** O número é com compressão WOFF2; o arquivo TTF instalado fica maior que isso. App com cairo ou FreeType antigos pode não mostrar o emoji.

#### 387. Apps direto no Wayland pra o XWayland nem subir
**Categoria:** memória · **Componente:** XWayland · **Esforço:** baixo · **Risco:** baixo

Pôr ELECTRON_OZONE_PLATFORM_HINT=auto e QT_QPA_PLATFORM="wayland;xcb" no ambiente da sessão, pra que só jogos e apps antigos acordem o xwayland-satellite.

**Ganho:** Medido aqui: um Xwayland parado, sem nenhuma janela, ocupou de 56 a 61 MB de RSS.

**Fonte:** Medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido com renderização por software (llvmpipe), que infla a memória; na RX 580 o número muda. Steam e muitos jogos ainda precisam do X11.

#### 388. GTK4 com renderizador cairo nos apps pequenos que ficam abertos
**Categoria:** memória · **Componente:** GTK4 · **Esforço:** baixo · **Risco:** médio

Pôr GSK_RENDERER=cairo só nos apps GTK4 que ficam abertos e quase não animam, como a barra (ironbar) e applets, e deixar o padrão nos outros.

**Ganho:** Relatos no fórum do EndeavourOS: um app caiu de mais de 100 MB pra 33 MB e outro de 250 MB pra 140 MB com o cairo.

**Fonte:** [EndeavourOS: memória no GTK4](https://forum.endeavouros.com/t/how-to-significantly-reduce-memory-usage-memory-usage-in-gtk4-and-libadwaita-apps/79360)

**Nota:** O cairo desenha na CPU; em janela grande ou com animação gasta mais processador. Medir no ironbar antes de fixar.

#### 389. ControlMaster no SSH pros hosts de uso frequente
**Categoria:** rede · **Componente:** OpenSSH · **Esforço:** baixo · **Risco:** baixo

No ssh_config, pôr ControlMaster auto, ControlPath ~/.ssh/cm-%C e ControlPersist 10m pros hosts que você acessa várias vezes seguidas.

**Ganho:** Num exemplo do DEV Community, a primeira conexão levou 312 ms e a segunda, pelo canal reaproveitado, 8 ms.

**Fonte:** [DEV: multiplexação SSH](https://dev.to/mahafuz/multiplexing-ssh-connections-with-control-master-speed-up-deployments-and-automation-26mh)

**Nota:** Se a rede cair, todas as sessões do canal caem junto. Não ligar encaminhamento de agente nos hosts em que você não confia.

#### 390. Chaves ed25519 no lugar de RSA
**Categoria:** segurança · **Componente:** OpenSSH · **Esforço:** baixo · **Risco:** baixo

Gerar chaves de usuário e de host em ed25519 e tirar RSA das chaves aceitas onde der.

**Ganho:** Medido aqui com OpenSSL: assinar com RSA 3072 leva 1,83 ms contra cerca de 0,04 ms com ed25519, umas 47 vezes mais rápido.

**Fonte:** Medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Ganho de cerca de 2 ms por conexão; o motivo principal é a chave curta e mais segura.

#### 391. NFS entre os PCs Linux de casa, sshfs quando precisar de cifra
**Categoria:** rede · **Componente:** NFS + sshfs · **Esforço:** médio · **Risco:** médio

Entre máquinas Linux confiáveis, compartilhar por NFSv4 sem Kerberos; se precisar de cifra, usar sshfs com cifra AES e sem compressão no lugar do NFS com krb5p.

**Ganho:** Jeff Geerling mediu no gigabit cerca de 82 MB/s em NFS contra 70 MB/s de média no Samba, que oscilou muito. Noutro teste, o NFS com krb5p gastou quase 200% de CPU pra escrever, contra até 75% do ssh no sshfs.

**Fonte:** [Jeff Geerling: NFS e SMB](https://jeffgeerling.com/node/3364); [Teste NFS, SMB e SSHFS](https://blog.jklr.org/2019/08/27/nas-performance-sshfs-nfs-smb.html)

**Nota:** O cliente do Geerling era um Mac. NFS sem Kerberos confia no endereço IP: só em rede de casa.

#### 392. NFS com async só nas pastas que dá pra refazer
**Categoria:** desempenho · **Componente:** NFS · **Esforço:** baixo · **Risco:** médio

Exportar com async só pastas de cache, downloads ou build, e manter sync nas pastas de documentos.

**Ganho:** Num relato na lista do kernel, descompactar muitos arquivos pequenos por NFS com sync ficou abaixo de 1 MB/s em disco comum, contra cerca de 30 MB/s com async.

**Fonte:** [LKML: NFS lento com sync](https://lore.kernel.org/all/4FA90C63.7000505@pocock.com.au/T/)

**Nota:** Relato antigo com HD; no NVMe a diferença é menor. Com async, um travamento do servidor pode perder o que o cliente achava que estava salvo.

#### 393. CUPS só quando for imprimir
**Categoria:** memória · **Componente:** CUPS · **Esforço:** baixo · **Risco:** baixo

Deixar o cupsd com arquivo down no runit e ligar com sv up pelo diálogo de impressão do nula ou por um atalho.

**Ganho:** Medido aqui: o cupsd parado ocupou 10,7 MB de RSS (6,5 MB de PSS).

**Fonte:** Medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** No Void não há ativação por socket; quem imprime todo dia pode deixar ligado.

#### 394. split-debuginfo unpacked nas builds de dev
**Categoria:** compilador · **Componente:** Cargo.toml / config.toml do Cargo · **Esforço:** baixo · **Risco:** baixo

Pôr [profile.dev] split-debuginfo = "unpacked": o debug fica nos .dwo e o linker não copia tudo a cada rebuild.

**Ganho:** Rebuild incremental do ripgrep depois de mexer no main.rs: 0,664 s contra 0,571 s (14% menos).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Ganho cresce com binário grande; ferramentas antigas de debug podem não achar os .dwo.

#### 395. CARGO_INCREMENTAL=0 em build que roda uma vez só
**Categoria:** compilador · **Componente:** nula-build e CI · **Esforço:** baixo · **Risco:** baixo

Em build de dev que não vai ser repetida no mesmo target (CI, teste do pacote), exportar CARGO_INCREMENTAL=0.

**Ganho:** Build de dev limpa do ripgrep: 10,1 s contra 9,1 s (10% menos) e target de 311 MB contra 252 MB (19% menos).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Na máquina de quem programa, deixar ligado: o incremental é o que deixa o rebuild em 0,6 s.

#### 396. -gsplit-dwarf nas builds de desenvolvimento em C
**Categoria:** compilador · **Componente:** nula-build (C e C++) · **Esforço:** baixo · **Risco:** baixo

Nas builds de dev com -g, somar -gsplit-dwarf pra o debug ir para .dwo e não passar pelo linker.

**Ganho:** libgit2 com -O2 -g: só o link do .so caiu de 102,7 ms para 75,3 ms (27% menos), o .so de 7,8 MB para 4,7 MB e a build inteira de 14,0 s para 13,4 s.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Não usar em pacote final; o -dbg do xbps espera o debug dentro do binário.

#### 397. dwz nos pacotes -dbg de C e C++
**Categoria:** armazenamento · **Componente:** xbps-src (pacotes -dbg) · **Esforço:** baixo · **Risco:** baixo

Passar dwz no .debug antes de comprimir, pra juntar tipos DWARF repetidos.

**Ganho:** Debug da libgit2: 5,98 MB para 5,05 MB só com dwz (16% menor); com dwz e zstd 2,53 MB contra 2,84 MB só com zstd (11% a mais de economia).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Ajuda pouco em Rust; roda uma vez por pacote.

#### 398. clang nas builds de desenvolvimento em C
**Categoria:** compilador · **Componente:** nula-build (C) · **Esforço:** baixo · **Risco:** médio

Usar CC=clang nas builds de teste de C; manter o gcc onde o pacote já foi medido com PGO.

**Ganho:** libgit2 com -O2: 14,6 s no gcc contra 13,6 s no clang (7% menos) e .so 5% menor; o Lua do clang rodou 3% mais rápido (2,14 contra 2,20 s).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Alguns pacotes só compilam ou só passam nos testes com gcc.

#### 399. checkout.workers no git
**Categoria:** ferramentas · **Componente:** git · **Esforço:** baixo · **Risco:** baixo

git config --global checkout.workers 0 pra trocar de branch ou tag escrevendo arquivos em paralelo no NVMe.

**Ganho:** eigen, troca entre 3.3-alpha1 e master (2977 arquivos) ida e volta: 0,574 s com 1 worker contra 0,414 s com 4 (28% menos).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só aparece em troca grande; em disco lento pode piorar.

#### 400. rust-analyzer checando com cargo check, clippy no commit
**Categoria:** ferramentas · **Componente:** rust-analyzer · **Esforço:** baixo · **Risco:** baixo

Deixar rust-analyzer.check.command em check e rodar clippy no hook de commit e no CI.

**Ganho:** ripgrep, depois de mexer num arquivo: cargo check 0,243 s contra cargo clippy 0,560 s (2,3 vezes mais rápido a cada salvar).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Perde o aviso do clippy na hora; ele aparece no commit.

## 401 a 403: rumo às 500

#### 401. GraphicsMagick nos scripts que usam sintaxe do ImageMagick
**Categoria:** ferramentas · **Componente:** GraphicsMagick · **Esforço:** baixo · **Risco:** baixo

Onde o script não pode ir pro vips, trocar convert por gm convert, que aceita quase as mesmas opções.

**Ganho:** Foto de 6000x4000: reduzir pra 1600 de largura 0,398 s contra 0,324 s (19% menos); girar 90 graus 0,670 s contra 0,531 s; RAM igual (262 MB).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Algumas opções do ImageMagick 7 não existem no gm.

#### 402. Chamar node_modules/.bin direto, sem npx
**Categoria:** ferramentas · **Componente:** npm · **Esforço:** baixo · **Risco:** baixo

Nos scripts e atalhos, chamar ./node_modules/.bin/ferramenta (ou pôr essa pasta no PATH do projeto) em vez de npx.

**Ganho:** tsc --version: 0,324 s com npx contra 0,079 s direto, 245 ms a menos por chamada.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só importa em script que chama muitas vezes.

#### 403. Editor leve pro root, visudo e commit rápido
**Categoria:** desktop · **Componente:** mg ou nano · **Esforço:** baixo · **Risco:** baixo

Pôr EDITOR=mg (ou nano) pro root e pros comandos que abrem editor por um instante; o editor de trabalho continua o de sempre.

**Ganho:** Abrir um arquivo de 4022 linhas: mg 4,2 ms e 3,1 MB, nano 4,0 ms e 3,7 MB, contra vim 21 ms e 13 MB e nvim 21,5 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Conforto; o tempo do nvim no teste ficou inflado porque ele espera o terminal responder.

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
- **Desligar o PSI (psi=0):** ganha ~7% num teste de troca de contexto, mas o nula-oom e o bustd leem a pressão de memória pelo PSI; sem ele a defesa contra falta de memória fica cega
- **Restringir user namespaces sem privilégio:** fecha muita falha de kernel, mas quebra o sandbox da Steam, do Flatpak e do Chromium, que o NulaOS usa pra jogar
- **Chromium sem isolamento total de sites:** poupa de 10 a 13% de memória, mas abre a porta pra um site ler dados de outro; não vale num navegador de uso diário
- **powertop --auto-tune no boot:** mexe em tudo de uma vez e costuma derrubar teclado e mouse USB; o que presta dele já está no item de suspensão USB e no de ASPM
- **Forçar ASPM na placa Realtek:** o driver desliga o L1 porque algumas placas travam ou perdem pacotes com ele; o item de PCIe ASPM já cobre o resto
- **Fixar a RX 580 como GPU Vulkan padrão:** repete o item do DRI_PRIME com o niri na iGPU, que já manda os jogos pra RX 580
- **AMDVLK no lugar do RADV na RX 580:** O AMDVLK tirou Polaris e Vega na versão 2023.Q4.1 e a AMD encerrou o projeto em setembro de 2025; na RX 580 só sobra o RADV.
- **Nvidium no Minecraft:** Exige placa NVIDIA com mesh shaders (série 16xx ou mais nova); na RX 580 não carrega.
- **Cache de estado do DXVK (DXVK_STATE_CACHE, pacotes dxvk-caches):** O cache de estado foi removido no DXVK 2.7; a GPL do Mesa já cobre o que ele fazia, então baixar ou guardar esses arquivos não muda nada.
- **Gallium Nine nos jogos DX9:** O próprio autor propôs aposentar em 2024 por falta de manutenção e disse que ganharia, talvez, alguns fps contra o DXVK, sem medição.
- **Lazy texture caching e qualidade de spline no PPSSPP:** Ganho pequeno segundo a documentação e as duas opções foram removidas no PPSSPP 2.0.
- **Modo de baixo desempenho e de banda baixa da Steam:** A Engadget diz que não faz diferença grande na maioria das máquinas e não traz nenhum número de RAM ou fps.
- **Mais conexões de download na Steam (cMaxInitialDownloadSources 15):** No fórum do Manjaro, um usuário do Arch ficou mais lento com essa linha; só desligar o HTTP/2 já bastou.
- **Camada Anti-Lag do Mesa nos jogos:** O autor do low_latency_layer diz que a camada do Mesa não mostrou ganho de latência e pode até piorar um pouco; para jogos com Reflex já existe o LatencyFleX.
- **Só mimalloc no Factorio, sem páginas grandes:** Dois relatos no fórum oficial: com mimalloc sozinho quase nada muda e um não viu aumento de UPS; o ganho vem das páginas grandes.
- **ZGC no cliente do Minecraft:** Testes da comunidade citados pela Switchblade viram perda de FPS perceptível no cliente (sem número publicado); ZGC só compensa no servidor com heap grande.
- **rsyslog no lugar do socklog:** medido aqui com 5 mil mensagens: rsyslogd com 5,0 MB de RSS (2,6 MB de PSS) contra 2,8 MB de RSS (0,3 MB de PSS) do socklog com svlogd; o socklog já faz o que o desktop precisa
- **openntpd no lugar do chrony pra poupar RAM:** medido aqui: chronyd com 2,4 MB de PSS e openntpd com 1,2 MB em três processos; cerca de 1 MB de diferença, pouco pra justificar trocar de daemon
- **dbus-broker no lugar do dbus-daemon:** o dbus-broker-launch depende do systemd pra ativar serviços, e o dbus-daemon de sessão medido aqui ocupa só 2,6 MB de RSS (1,3 MB de PSS)
- **ksmbd no lugar do Samba:** a SerNet diz que o Samba com io_uring dá cerca de 10 vezes a vazão do ksmbd; o próprio ksmbd diz ganhar em outros testes, então não há ganho claro, e ele roda dentro do kernel
- **rsync -W (arquivo inteiro) na rede de casa:** medido aqui num arquivo de 1 GB com trechos mudados: o delta levou 1,13 s e o -W 0,78 s no disco local, mas no gigabit mandar 1 GB inteiro leva cerca de 9 s; o -W só vale quando a rede é mais rápida que o disco
- **Portais sob demanda pra poupar RAM:** medido aqui: os quatro processos do portal somam 52 MB de RSS, mas Firefox e apps GTK leem o portal de configurações ao abrir, então eles sobem de qualquer jeito
- **Trocar Thunar por PCManFM por memória:** medido aqui: 44 MB contra 41 MB de RSS, empate; o peso está no gvfs e no at-spi, que os dois puxam
- **Trocar mako por dunst ou fnott por memória:** medido aqui depois de uma notificação: 15,0, 15,4 e 14,7 MB de RSS, empate; só o swaync pesa mais
- **man-db no lugar do mandoc:** O Void já vem com mandoc, e ele formatou o bash.1 em 26 ms contra 108,5 ms do caminho do man-db (preconv, tbl e nroff): 4 vezes mais lento.
- **bat como PAGER ou no lugar do cat:** bat com cor levou 154 ms e 16,6 MB pra mostrar um arquivo C de 4022 linhas, contra 2,0 ms e 2,6 MB do less.
- **gold como linker:** Linkou o .so da libgit2 em 73 ms contra 71 ms do lld, e foi declarado obsoleto no binutils 2.44, que nem traz mais o código dele no tarball principal.
- **-O3 como padrão do C:** Lua 3 a 5% mais rápido (2,18 contra 2,24 s), mas binário 20% maior no Lua e 10% maior na libgit2, e build 9% mais lenta; o PGO já dá esse ganho onde importa.
- **CMAKE_UNITY_BUILD nos projetos CMake:** A libgit2 não compilou em modo unity (3 de 3 falhas); exige mexer no código de cada projeto.
- **-fno-semantic-interposition sozinho:** Na liblua.so ficou 2,59 s contra 2,53 s, sem ganho; só junto com -fno-plt ajudou (item dos interpretadores).
- **upx nos binários:** rg caiu de 5,4 MB para 1,76 MB, mas abrir passou de 1,8 ms para 35 ms, e a memória deixa de ser compartilhada entre processos.
- **brotli nos pacotes:** 9,63 MB contra 11,25 MB do zstd -19, mas descompactar levou 166 ms contra 91 ms e compactar 112 s contra 14,7 s; zstd -22 --long chega a 10,05 MB.
- **lz4 nos pacotes:** Descompacta em 49 ms contra 91 ms do zstd, mas o pacote fica 66% maior (18,7 contra 11,2 MB); no NVMe o download e o disco pesam mais.
- **Deno pros scripts JS:** Abriu em 17 ms contra 31 ms do node, mas o binário tem 99 MB e o nicho de script curto já é do Bun na lista.
- **Python 3.13 por velocidade nos scripts:** Aqui o 3.13 fez 1,24 s contra 1,09 s do 3.12 no mesmo teste; trocar versão não é ganho de desempenho garantido.

## Como medi

- Alocador: programa com 60 rodadas de HashMap/String/Vec por thread, LTO fat, panic=abort; mediana de 5 rodadas.
- Tamanho: fd 10.2 em 5 perfis (padrão, Nula, opt s, ICF, build-std+immediate-abort).
- Busca: árvore de 31.354 arquivos (478 MB), cache quente, mediana de 7.
- zstd: 60 MB (texto + binários), nível 19, crate zstd 0.13 (C) contra ruzstd 0.9.
- Ferramentas: arquivo de 427 MB (b3sum), texto de 67 MB (sd, crabz), JSON de 37 MB com 400 mil objetos (jaq), 591 arquivos .py (ruff), mediana de 3 a 5.
- CLI (101 a 200): CSV de 1 milhão de linhas e 30 MB (xsv, csvkit, cut, hck, choose), a coluna dele com 1 milhão de linhas (huniq), 591 .py (typos, tokei), 6 PNG de 800x800 (oxipng, Pillow), arquivo de 6,8 MB com 20 conexões no oha (miniserve), arquivo de 427 MB e árvore de 31 mil arquivos (xcp, cp).
- 201 em diante: 903 MB de bibliotecas (squashfs, erofs), 600 MB de memória real de processos pandas e node cortada em páginas de 4 KiB (zram), /usr/share de 313 MB (tar, gzip, zstd, xz, bzip2), 5 milhões de linhas (sort, awk), 31 mil arquivos (git, rsync, fcp, ouch), 20 mil commits (commit-graph), 300 arquivos C (ccache, make, ninja), 600 arquivos .ts (TypeScript), 474 arquivos JS (rolldown, swc), CSV de 3 milhões de linhas (DuckDB, Parquet), 20 fotos 4000x3000 (vips), ~2 mil SVG (svgo).
- Itens vindos da pesquisa (boa parte da 264 à 333 e parte das seguintes): o número é o da fonte citada no item, lida na página original; não foi medido aqui.
- 334 em diante: fontes medidas com ftbench, apps Wayland num sway sem tela, openssl com AVX-512 e VAES desligados pra ficar perto do Zen 2, crates reais (ripgrep, libgit2, Lua) pros perfis de build; mediana de 3 a 10 rodadas.
- Exec: 1.000 execuções de um hello world, mediana de 5 rodadas; RAM parada lida no /proc enquanto o processo dorme.
