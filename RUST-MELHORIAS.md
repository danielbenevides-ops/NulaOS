# NulaOS: 1000 melhorias, do Rust ao kernel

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

## 401 a 500: VMs, gravação, backup, BIOS, SQLite e shell

#### 401. IOThread própria pro disco da VM
**Categoria:** armazenamento · **Componente:** QEMU/libvirt (virtio-blk) · **Esforço:** baixo · **Risco:** baixo

Dar ao disco virtio-blk de cada VM uma IOThread (<iothreads>1</iothreads> no domínio e iothread='1' no driver do disco), pra o I/O não disputar a thread principal do QEMU.

**Ganho:** Blockbridge no Proxmox: cerca de 15% mais IOPS em média com fila 1, tanto com aio=native quanto com io_uring. Na Red Hat, uma VM grande de banco com IOThreads fez até 22,9% mais transações por minuto.

**Fonte:** [Blockbridge: aio native contra io_uring no Proxmox](https://kb.blockbridge.com/technote/proxmox-aio-vs-iouring/); [Red Hat: I/O de banco virtualizado no RHEL 9.4](https://developers.redhat.com/articles/2024/09/10/virtualized-database-io-performance-improvements-rhel-94)

**Nota:** Numa VM de desktop, uma IOThread basta; várias só compensaram em VM gigante (ver descartes).

#### 402. aio=native ou io_uring no disco da VM, nunca threads
**Categoria:** armazenamento · **Componente:** QEMU/libvirt (disco) · **Esforço:** baixo · **Risco:** baixo

Pôr io='native' com cache=none em disco raw ou LV, e io='io_uring' em arquivo qcow2 no sistema de arquivos; nunca deixar o padrão de threads.

**Ganho:** 200 mil leituras de 4 KiB espalhadas, fila 32, sem cache: threads levou de 2,6 a 3,0 s (cerca de 70 mil IOPS) e gastou de 3,5 a 3,7 s de CPU; native, de 0,94 a 1,0 s (cerca de 200 mil IOPS) com 0,45 s de CPU; io_uring, de 1,13 a 1,26 s (160 a 177 mil IOPS) com 0,6 s. Com fila 1, threads levou de 1,8 a 2,0 s contra 1,07 a 1,15 s do native.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon); [Blockbridge: aio native contra io_uring no Proxmox](https://kb.blockbridge.com/technote/proxmox-aio-vs-iouring/)

**Nota:** Medido com qemu-img bench, que usa o mesmo motor de blocos do QEMU. A Blockbridge recomenda native pra raw com O_DIRECT e io_uring pra arquivo.

#### 403. cache=none no disco da VM
**Categoria:** memória · **Componente:** QEMU/libvirt (disco) · **Esforço:** baixo · **Risco:** baixo

Usar cache='none' no disco das VMs, porque o sistema convidado já tem o próprio cache de páginas e o host não precisa guardar o mesmo dado de novo.

**Ganho:** Escrever 2 GiB no disco da VM com cache=writeback deixou 2071 MB no cache de páginas do host; com cache=none ficaram 8 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com 16 GB de RAM, cada GB de cache duplicado sai do jogo ou do zram. Exige sistema de arquivos com O_DIRECT (ext4 e XFS aceitam).

#### 404. Imagem qcow2 comprimida com zstd, não zlib
**Categoria:** armazenamento · **Componente:** qemu-img · **Esforço:** baixo · **Risco:** baixo

Gerar imagens base e cópias de VM com qemu-img convert -c -O qcow2 -o compression_type=zstd.

**Ganho:** Disco ext4 de 8 GiB com 6,9 GB de /usr: zstd comprimiu em 44 s (31 s de CPU) contra 198 s (164 s de CPU) do zlib, saiu 3% menor (2809 contra 2902 MB) e leu as 8 GiB em 6,2 s contra 12,6 s.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Precisa de QEMU 5.1 ou mais novo. O que a VM escreve depois sai sem compressão.

#### 405. preallocation=metadata nas imagens qcow2 novas
**Categoria:** armazenamento · **Componente:** qemu-img · **Esforço:** baixo · **Risco:** baixo

Criar os discos qcow2 com -o preallocation=metadata, que já monta as tabelas do arquivo sem ocupar o espaço dos dados.

**Ganho:** 16 mil escritas de 4 KiB em pontos novos de um qcow2 de 16 GiB: de 1,11 a 1,18 s sem pré-alocação contra 0,27 a 0,30 s com metadata (4 vezes mais rápido); com flush a cada 16 escritas, 0,67 contra 0,22 s. O arquivo nasce com 66 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** falloc e full gastam o disco inteiro na hora; metadata não.

#### 406. Subclusters (extended_l2) nos clones ligados
**Categoria:** armazenamento · **Componente:** qemu-img (qcow2 com base) · **Esforço:** baixo · **Risco:** baixo

Criar os overlays sobre a imagem base com -o extended_l2=on,cluster_size=128k, pra uma escrita pequena não copiar o cluster inteiro da base.

**Ganho:** 8000 escritas de 4 KiB espalhadas (31 MiB de dado) num overlay: 501 MB de arquivo e 0,66 a 0,71 s com o cluster padrão de 64 KiB, contra 33 MB e 0,31 a 0,48 s com extended_l2.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Precisa de QEMU 5.2 ou mais novo.

#### 407. VMs de teste como clone ligado de uma base
**Categoria:** armazenamento · **Componente:** QEMU/libvirt · **Esforço:** baixo · **Risco:** baixo

Instalar o Nula uma vez numa imagem base só de leitura e criar cada VM de teste como overlay (qemu-img create -f qcow2 -b base.qcow2 -F qcow2 teste.qcow2), apagando o overlay ao terminar.

**Ganho:** Overlay novo ocupou 196 KiB contra 7005 MB de uma cópia completa da base.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Se a base mudar, todos os clones quebram; trocar de base só criando uma nova.

#### 408. discard=unmap e detect-zeroes nas VMs
**Categoria:** armazenamento · **Componente:** QEMU/libvirt (disco) · **Esforço:** baixo · **Risco:** baixo

Pôr discard='unmap' e detect_zeroes='unmap' no disco virtio e rodar fstrim semanal (ou discard=async) dentro da VM, pra o espaço apagado voltar ao NVMe do host.

**Ganho:** Um qcow2 com 2 GiB escritos caiu de 2049 MB para 1 MB no disco do host depois do discard.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só funciona se o sistema convidado mandar TRIM; Windows manda sozinho com driver virtio recente.

#### 409. overlay do kernel no Podman sem root, nunca fuse-overlayfs nem vfs
**Categoria:** desempenho · **Componente:** Podman / distrobox (storage) · **Esforço:** baixo · **Risco:** baixo

Deixar o storage.conf com driver overlay sem mount_program (kernel 5.13 ou mais novo) e conferir em podman info que GraphDriverName é overlay e Native Overlay Diff é true.

**Ganho:** Árvore de 18,8 mil arquivos (233 MB): extrair dentro do overlay do kernel levou 0,50 s contra 5,73 s no fuse-overlayfs; listar com stat, 0,03 contra 0,45 a 0,51 s; ler tudo, 0,23 contra 0,74 a 0,79 s. Na Red Hat, o vfs ocupou 88% mais disco que o fuse-overlayfs (cerca de 15 GB a mais).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon); [Red Hat: builds com fuse-overlayfs contra vfs](https://developers.redhat.com/articles/2024/04/30/efficient-image-builds-fuse-red-hat-openshift-dev-spaces); [Red Hat: overlay nativo no Podman sem root](https://www.redhat.com/sysadmin/podman-rootless-overlay)

**Nota:** Instalações antigas do distrobox podem ter ficado com fuse-overlayfs; trocar exige podman system reset.

#### 410. Rede do host nos contêineres de serviço de desenvolvimento
**Categoria:** rede · **Componente:** Podman (rede sem root) · **Esforço:** baixo · **Risco:** médio

Subir banco, cache e serviços locais de dev com podman run --network=host, fazendo o serviço escutar só em 127.0.0.1.

**Ganho:** Quarkus: pgbench do host até o contêiner fez 18.106 transações por segundo com a rede padrão (pasta) contra 53.262 com --network=host (2,9 vezes); uma aplicação Quarkus foi de 15.504 para 24.116 (55% a mais).

**Fonte:** [Quarkus: custo da rede de contêiner sem root](https://quarkus.io/blog/hidden-cost-rootless-container-networking/)

**Nota:** Perde o isolamento de portas; nunca usar em serviço exposto. O distrobox já usa a rede do host.

#### 411. Imagens de contêiner próprias em zstd
**Categoria:** armazenamento · **Componente:** Podman (imagens) · **Esforço:** baixo · **Risco:** baixo

Publicar e construir as imagens do Nula e dos ambientes de dev com --compression-format zstd (compression_format em containers.conf).

**Ganho:** Crusoe: zstd descompactou a 681 MB/s contra 95 MB/s do gzip, ficou 20% menor, a puxada a frio foi de 2,4 a 3,0 vezes mais rápida e gastou 4 vezes menos CPU (1,31 contra 5,27 s).

**Fonte:** [Crusoe: puxada de imagem lenta não é a rede](https://www.crusoe.ai/resources/blog/your-container-image-pull-isnt-slow-because-of-the-network)

**Nota:** Teste com containerd e imagens grandes; Podman 4 e Docker 23 ou mais novos puxam zstd.

#### 412. OBS gravando com VA-API na RX 580, não com x264
**Categoria:** jogo · **Componente:** OBS Studio · **Esforço:** baixo · **Risco:** baixo

Em Saída, modo Avançado, escolher o codificador FFmpeg VAAPI H.264 (ou HEVC) no render node da RX 580, conferindo qual renderD é a placa quando a iGPU está ligada.

**Ganho:** x264 veryfast em 1080p60 gastou 16,4 s de CPU por 10 s de vídeo (1,6 núcleo o tempo todo); em 720p60, 7,9 s. Com VA-API esse trabalho vai pro VCE da placa.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** No 4600G, 1,6 núcleo a menos derruba FPS de jogo pesado na CPU.

#### 413. x264 superfast ou ultrafast quando não der pra usar VA-API
**Categoria:** jogo · **Componente:** OBS Studio · **Esforço:** baixo · **Risco:** baixo

Se precisar do x264 (VA-API com defeito ou plataforma que pede), usar superfast ou ultrafast com bitrate mais alto, nunca veryfast ou mais lento durante o jogo.

**Ganho:** Em 1080p60, x264 veryfast gastou 16,4 s de CPU por 10 s, superfast 9,2 s e ultrafast 3,7 s (4,4 vezes menos que veryfast).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** ultrafast precisa de mais bitrate pra mesma qualidade; serve bem pra gravar no NVMe.

#### 414. Gravar tela de desktop a 30 fps
**Categoria:** desktop · **Componente:** OBS / gpu-screen-recorder · **Esforço:** baixo · **Risco:** baixo

Ter um perfil de gravação de desktop (aula, tutorial, relatório) a 30 fps, deixando 60 fps só pro jogo.

**Ganho:** x264 veryfast CRF 23 em 1080p: 9,9 s de CPU a 30 fps contra 18,1 s a 60 fps (46% menos) e arquivo 29% menor (13,7 contra 19,3 MB em 10 s).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com VA-API a economia aparece no VCE e no arquivo.

#### 415. Cortar clipes sem recodificar
**Categoria:** desktop · **Componente:** ffmpeg / LosslessCut · **Esforço:** baixo · **Risco:** baixo

Cortar gravações com ffmpeg -ss INÍCIO -i gravação.mkv -t DURAÇÃO -c copy clipe.mkv (ou LosslessCut) em vez de exportar recodificando.

**Ganho:** Cortar 60 s de gravação 1080p60 levou 0,12 s com -c copy contra 110 s (324 s de CPU) recodificando em x264 medium.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O corte cai no quadro-chave mais próximo; gravar com quadro-chave a cada 1 a 2 s deixa preciso.

#### 416. VA-API também no Chromium e no Brave
**Categoria:** energia · **Componente:** Chromium / Brave · **Esforço:** baixo · **Risco:** médio

Ligar a decodificação por VA-API no Chromium (--enable-features=AcceleratedVideoDecodeLinuxGL nas versões novas, VaapiVideoDecoder nas antigas) e conferir em chrome://gpu e chrome://media-internals.

**Ganho:** Decodificar por software aqui custou de 7,2 a 7,4 s de CPU por 20 s de H.264 1080p60 (36% de um núcleo) e de 9,3 a 9,6 s em HEVC (47%). No Launchpad, H.264 1080p em software comeu 130% de CPU num i7 Broadwell.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon); [Launchpad #1424201: navegadores sem vídeo no hardware](https://bugs.launchpad.net/bugs/1424201)

**Nota:** A RX 580 decodifica H.264 e HEVC, não VP9 nem AV1; o nome das flags muda entre versões, conferir no vaapi.md do Chromium.

#### 417. Teto de 1080p no yt-dlp e no mpv
**Categoria:** desempenho · **Componente:** mpv + yt-dlp · **Esforço:** baixo · **Risco:** baixo

Pôr ytdl-format=bv*[height<=1080]+ba/b[height<=1080] no mpv.conf e -S res:1080 na config do yt-dlp (ou a altura do seu monitor).

**Ganho:** VP9 em 2160p gastou 5,3 s de CPU por 5 s de vídeo (mais de um núcleo inteiro) contra 1,3 s em 1080p, 4 vezes menos.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Acima de 1080p o YouTube só manda VP9 ou AV1, que a RX 580 não decodifica.

#### 418. Música do YouTube no mpv só com áudio
**Categoria:** energia · **Componente:** mpv + yt-dlp · **Esforço:** baixo · **Risco:** baixo

Criar um perfil [musica] no mpv.conf com ytdl-format=bestaudio e vid=no, e abrir playlists de música com mpv --profile=musica.

**Ganho:** Decodificar o vídeo 1080p60 custou aqui de 6,5 a 7,4 s de CPU por 20 s (33 a 37% de um núcleo) em VP9 e H.264; só com áudio esse custo some e o download cai pro tamanho do Opus.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Também serve pra podcast em vídeo.

#### 419. Cache do demuxer do mpv menor em stream
**Categoria:** memória · **Componente:** mpv · **Esforço:** baixo · **Risco:** baixo

Pôr demuxer-max-bytes=32MiB e demuxer-max-back-bytes=8MiB no mpv.conf (o padrão é 150 MiB à frente e 50 MiB atrás).

**Ganho:** Tocando um vídeo de 60 Mbit/s por HTTP local, o mpv ficou com 223 MB de RAM no padrão contra 117 MB com o cache menor.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Em internet instável, cache menor pode engasgar; subir de volta num perfil pra rede ruim.

#### 420. Webcam em MJPEG, nunca YUYV no 1080p
**Categoria:** desktop · **Componente:** V4L2 / OBS / navegador · **Esforço:** baixo · **Risco:** baixo

Conferir os formatos com v4l2-ctl --list-formats-ext e escolher MJPEG (Motion-JPEG no OBS, -input_format mjpeg no ffmpeg) quando a câmera for usada em 720p ou 1080p.

**Ganho:** Na Logitech C920, YUYV só chega a 5 fps em 1080p e 10 fps em 720p, enquanto MJPEG dá 30 fps nos dois. Decodificar MJPEG 1080p30 custou aqui 1,6 s de CPU por 10 s (16% de um núcleo) e 720p, 0,7 s.

**Fonte:** [Fórum NVIDIA: formatos da Logitech C920](https://forums.developer.nvidia.com/t/unable-to-get-logitech-c920-to-work-with-gstreamer-solved/65203/5); medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Navegador e PipeWire costumam negociar sozinhos; vale conferir quando a imagem vier a 5 fps.

#### 421. Câmera a 720p nas chamadas de vídeo
**Categoria:** desempenho · **Componente:** WebRTC (navegador / apps) · **Esforço:** baixo · **Risco:** baixo

Limitar a câmera a 1280x720 nas chamadas (configuração do app ou da câmera virtual), já que a outra ponta quase nunca recebe 1080p.

**Ganho:** VP8 em tempo real, como no WebRTC: 1080p30 gastou 16,7 s de CPU por 10 s, 720p30 6,0 s (64% menos) e 360p30 2,0 s.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Vídeo sintético com ruído, mais pesado que uma câmera real; a proporção entre resoluções é o que vale.

#### 422. Compartilhar tela a 5 ou 15 fps
**Categoria:** desktop · **Componente:** WebRTC / xdg-desktop-portal · **Esforço:** baixo · **Risco:** baixo

No compartilhamento de tela de chamadas, escolher a opção de detalhe ou texto (que baixa o fps) e compartilhar só a janela quando der.

**Ganho:** VP8 em tempo real em 1080p: 16,7 s de CPU por 10 s a 30 fps, 5,3 s a 15 fps e 2,2 s a 5 fps.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pra mostrar vídeo ou jogo na chamada, aí sim 30 fps.

#### 423. kopia pro backup diário do /home
**Categoria:** manutenção · **Componente:** kopia (backup com deduplicação) · **Esforço:** baixo · **Risco:** baixo

Usar o kopia com repositório num segundo disco ou HD externo, rodando pelo snooze uma vez por dia; restic fica como plano B, que lê e grava mais devagar.

**Ganho:** Backup inicial do conjunto de 906 MB: kopia 5,5 s, restic 8,2 s, borg 20,8 s e rustic 21,6 s. Backup sem mudança: kopia 0,87 s, restic 2,95 s, rustic 5,5 s, borg 6,0 s. Repositório: kopia 333 MB, restic 313 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Gasta mais RAM: 349 MB contra 170 MB do restic no backup inicial. Restaurar tudo: rustic 5,7 s, restic 8,8 s, borg 9,6 s, kopia 11,8 s. Nas mesmas medições o rustic (item 95) levou 21,6 s; se for ficar com um só, fica o kopia.

#### 424. Ligar a compressão do kopia, que vem desligada
**Categoria:** armazenamento · **Componente:** kopia policy · **Esforço:** baixo · **Risco:** baixo

Logo depois de criar o repositório, rodar kopia policy set --global --compression=zstd-fastest; sem isso o kopia guarda tudo cru.

**Ganho:** Mesmo conjunto: repositório de 643 MB sem compressão contra 333 MB com zstd-fastest (48% menor), e o backup ficou mais rápido, 8,9 s contra 5,5 s.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só vale pros dados novos; o que já está no repositório fica como está.

#### 425. Backup deduplicado no lugar de tar.zst diário
**Categoria:** armazenamento · **Componente:** restic ou kopia · **Esforço:** baixo · **Risco:** baixo

Trocar o tar.zst de cada dia por snapshots num repositório deduplicado: só o que mudou ocupa espaço, e arquivos iguais em pastas diferentes são guardados uma vez.

**Ganho:** Uma semana com 1% de mudança por dia: restic cresce 9 MB por dia (313 para cerca de 367 MB) contra 7 tar.zst de 255 MB (1.785 MB). Uma cópia idêntica de 906 MB ao lado somou só 7 MB no repositório.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O primeiro backup é maior que um tar.zst (313 contra 255 MB), porque comprime em pedaços; o ganho vem dos dias seguintes.

#### 426. Backup e tarefas de fundo com nice 19
**Categoria:** desempenho · **Componente:** snooze + nice · **Esforço:** baixo · **Risco:** baixo

Rodar o backup (e outras tarefas agendadas pesadas) com nice -n 19, pra que um jogo ou compilação aberta não perca CPU.

**Ganho:** Tarefa de 4 threads (xz -T4 de 120 MB) com um restic rodando junto: 10,0 s sozinha, 15,3 s com o backup normal (53% mais lenta) e 10,4 s com o backup em nice 19 (4%). GOMAXPROCS=1 junto não mudou (10,3 s). Noutro teste daqui, o p99 do quadro de um jogo simulado foi de 15,5 ms com o fundo em nice 0 pra 11,0 ms com nice 19 e 8,7 ms com SCHED_IDLE (chrt -i 0), quase igual aos 8,8 ms sem nada no fundo.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido com o escalonador padrão do kernel; com scx_lavd no modo jogo vale conferir se o peso do nice continua valendo. Pra backup e compilação longa, chrt -i 0 é ainda melhor que nice 19.

#### 427. Pular pastas de cache no backup (CACHEDIR.TAG)
**Categoria:** manutenção · **Componente:** restic --exclude-caches / kopia ignorecachedirs · **Esforço:** baixo · **Risco:** baixo

Ligar --exclude-caches no restic pra não guardar pasta marcada com CACHEDIR.TAG, como o registro do Cargo e caches de ferramentas; no kopia a política global já vem com Ignore cache directories ligado.

**Ganho:** Neste /root de 6,3 GB, 2,2 GB estavam em pastas com CACHEDIR.TAG: 1,6 GB do registro do Cargo, 394 MB de logs do kopia e 53 MB do cache do restic. É um terço a menos pra ler e guardar.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O uv marca até pastas de ferramentas instaladas com CACHEDIR.TAG; se quiser guardar essas, incluir à parte.

#### 428. GOMEMLIMIT no backup que roda com jogo aberto
**Categoria:** memória · **Componente:** restic e kopia (Go) · **Esforço:** baixo · **Risco:** baixo

No serviço de backup, exportar GOMEMLIMIT=128MiB pro restic; no kopia só se a RAM estiver curta, porque ele fica mais lento.

**Ganho:** Backup inicial do conjunto: restic de 175 MB para 141 MB de RAM com o mesmo tempo (5,9 contra 5,8 s); kopia de 318 MB para 173 MB, mas de 4,8 s para 7,5 s.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** É um limite macio: o Go passa dele se precisar, não trava o backup.

#### 429. btrfs send/receive incremental pro disco de backup
**Categoria:** armazenamento · **Componente:** btrfs send -p / receive · **Esforço:** médio · **Risco:** baixo

Pro segundo disco em Btrfs, mandar snapshot somente leitura com btrfs send -p (o anterior como pai) em vez de rsync; o btrbk automatiza isso.

**Ganho:** Mudança de 1% no conjunto (9 MB novos e 900 arquivos reescritos): send incremental em 0,17 s contra rsync em 2,66 s, com cache frio. Cópia inicial: 7,0 s contra 9,3 s.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O disco de destino precisa ser Btrfs e o snapshot pai tem que existir nos dois lados.

#### 430. btrfs send com --compressed-data
**Categoria:** armazenamento · **Componente:** btrfs-progs 6.x (protocolo 2) · **Esforço:** baixo · **Risco:** baixo

Usar btrfs send --proto 2 --compressed-data: os extents comprimidos com zstd vão como estão, sem descomprimir e recomprimir no destino.

**Ganho:** Snapshot do conjunto num Btrfs com compress=zstd:3: 7,1 s e 747 MB de fluxo contra 4,25 s e 521 MB (40% mais rápido e 30% menos dados).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Precisa de kernel 6.0 ou mais novo nos dois lados e btrfs-progs recente no receive.

#### 431. Copiar jogos e prefixos dentro do Btrfs com cp, nunca rsync
**Categoria:** armazenamento · **Componente:** cp (reflink) no Btrfs · **Esforço:** baixo · **Risco:** baixo

Pra duplicar um prefixo do Proton, uma pasta de jogo ou de mods no mesmo Btrfs, usar cp -a (o coreutils 9 já faz reflink); rsync e gerenciadores que copiam byte a byte gastam o espaço todo.

**Ganho:** Cópia de 906 MB no mesmo Btrfs: cp com reflink em 4,6 s e 0 MB a mais de disco; rsync em 8,8 s e 631 MB a mais.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** As duas cópias dividem os blocos até alguém escrever; aí só o pedaço mudado ocupa espaço novo.

#### 432. dd com bs=4M e oflag=direct pra gravar ISO
**Categoria:** ferramentas · **Componente:** dd (coreutils) · **Esforço:** baixo · **Risco:** baixo

No wrapper ou na documentação do Nula, gravar imagem com dd bs=4M oflag=direct status=progress, ou cp seguido de sync; nunca dd sem bs, que usa blocos de 512 bytes.

**Ganho:** Imagem de 512 MB num dispositivo de bloco: dd padrão 4,19 s, dd bs=4M com fsync 0,38 s, bs=4M com oflag=direct 0,21 s e cp com sync 0,32 s.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido num disco em RAM, que mostra o custo de CPU; num pendrive lento o tempo fica preso no pendrive, mas o bs pequeno continua gastando CPU à toa.

#### 433. Não recomprimir jogo e mod em 7z
**Categoria:** armazenamento · **Componente:** tar.zst em vez de 7z · **Esforço:** baixo · **Risco:** baixo

Pra guardar ou mover jogos, mods e pacotes de dados, usar tar com zstd -3 -T0; dado de jogo já vem comprimido e o 7z quase não acha o que tirar.

**Ganho:** Dados do SuperTuxKart (699 MiB): 7z -mx5 levou 32,9 s e deu 606 MiB; tar.zst -3 levou 0,81 s e deu 619 MiB (2% maior). Extrair: 7z 4,0 s e 530 MB de RAM contra tar.zst 0,77 s e 7 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** zstd -19 chegou a 604 MiB em 61 s; também não compensa nesse tipo de dado.

#### 434. 7z extraindo com várias threads (7-Zip 23 ou mais novo)
**Categoria:** desempenho · **Componente:** pacote 7zip (7zz) no lugar do p7zip 16 · **Esforço:** baixo · **Risco:** baixo

Empacotar o 7-Zip oficial (7zz, versão 23 ou mais nova) no lugar do p7zip 16.02, e deixar -mmt no padrão: ele divide a extração do LZMA2 entre as threads.

**Ganho:** Extrair o 7z de 606 MiB dos dados do SuperTuxKart: 3,98 s com threads contra 12,5 s com -mmt=1 (3,1 vezes).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com várias threads a extração usou 530 MB de RAM contra 24 MB com uma; o p7zip não foi medido aqui (o Ubuntu 24.04 só tem o 7-Zip 23).

#### 435. bsdtar pra extrair ZIP no lugar do unzip
**Categoria:** ferramentas · **Componente:** libarchive (bsdtar) · **Esforço:** baixo · **Risco:** baixo

Usar bsdtar -xf arquivo.zip (ou o ouch apontando pra libarchive) no lugar do unzip do Info-ZIP, que é de 2009.

**Ganho:** ZIP de 631 MiB com os dados do SuperTuxKart: unzip 4,04 s, 7z 2,87 s, bsdtar 2,05 s (quase 2 vezes mais rápido que o unzip).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O bsdtar já vem com a libarchive, que o xbps e muitos apps puxam.

#### 436. Criar ZIP com 7z -tzip em várias threads
**Categoria:** ferramentas · **Componente:** 7z a -tzip · **Esforço:** baixo · **Risco:** baixo

Quando precisar mandar um ZIP (escola, Windows), criar com 7z a -tzip -mx5 em vez do zip do Info-ZIP, que usa uma thread só.

**Ganho:** Dados do SuperTuxKart: zip -6 em 17,4 s contra 7z -tzip em 5,9 s, com o mesmo tamanho (631 contra 630 MiB).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O ZIP gerado abre em qualquer sistema.

#### 437. aria2c com 8 conexões pra arquivo grande
**Categoria:** rede · **Componente:** aria2 · **Esforço:** baixo · **Risco:** baixo

Pra ISO, Proton-GE, emulador ou jogo fora da Steam, baixar com aria2c -x8 -s8 -k1M em vez de curl ou wget.

**Ganho:** Arquivo de 83 MB do PyPI: aria2c com 8 conexões 0,26 s contra curl 0,85 s, wget 0,79 s e aria2c com uma conexão 0,74 s (3,3 vezes).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido na nuvem, pelo proxy; em casa só ganha quando o servidor limita cada conexão abaixo da sua banda.

#### 438. wget2 no lugar do wget
**Categoria:** rede · **Componente:** wget2 · **Esforço:** baixo · **Risco:** baixo

Instalar o wget2 e usar no lugar do wget, principalmente com lista de arquivos (-i) ou espelho de site: ele abre várias conexões e usa HTTP/2.

**Ganho:** 30 arquivos .crate do crates.io: wget 1,53 s contra wget2 0,31 s (5 vezes). Um arquivo grande só deu empate (0,86 contra 0,79 s).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** As opções são quase as mesmas do wget; scripts antigos rodam igual.

#### 439. curl com -Z nos scripts que baixam vários arquivos
**Categoria:** rede · **Componente:** curl --parallel · **Esforço:** baixo · **Risco:** baixo

Nos scripts do Nula que baixam vários arquivos, passar todas as URLs num curl só com -Z --parallel-max 8 --remote-name-all, em vez de um curl por arquivo num laço.

**Ganho:** 30 arquivos .crate: um curl por arquivo 4,33 s, um curl só em série 1,67 s e curl -Z 0,33 s (13 vezes mais rápido que o laço).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O curl em série já ganha por reaproveitar a conexão; o -Z soma o paralelo.

#### 440. curl --compressed nos scripts que baixam JSON e HTML
**Categoria:** rede · **Componente:** curl · **Esforço:** baixo · **Risco:** baixo

Pôr --compressed (ou compressed no ~/.curlrc do sistema) nos scripts que leem APIs e páginas de texto.

**Ganho:** JSON do numpy no PyPI: 3,85 MB sem contra 0,68 MB com --compressed (82% menos); página simple do numpy: 2,44 MB contra 0,43 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Servidor que não comprime manda igual (o índice do crates.io veio do mesmo tamanho).

#### 441. rsync na rede com -z escolhendo lz4 ou zstd
**Categoria:** rede · **Componente:** rsync 3.2 (--zc) · **Esforço:** baixo · **Risco:** baixo

Entre PCs com rsync 3.2 ou mais novo, usar -z --zc=lz4 em cabo gigabit e -z --zc=zstd no Wi-Fi; nunca deixar cair no zlib do -z de servidor antigo.

**Ganho:** 906 MB por um cano que imita o ssh: sem compressão 689 MB enviados em 2,25 s; zlib 319 MB em 17,5 s; zstd 268 MB em 4,9 s; lz4 434 MB em 2,6 s.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Em gigabit (110 MB/s) o lz4 fica em cerca de 3,9 s contra 6,3 s sem compressão; o zstd compensa abaixo de uns 60 MB/s.

#### 442. zstd --rsyncable em tarball que vai ser sincronizado
**Categoria:** armazenamento · **Componente:** zstd · **Esforço:** baixo · **Risco:** baixo

Quando um tar.zst é atualizado e mandado de novo por rsync ou Syncthing, criar com zstd --rsyncable, pra uma mudança pequena não embaralhar o arquivo inteiro.

**Ganho:** tar.zst de 906 MB com 1% de mudança: rsync mandou 252 MB de dado novo sem a opção contra 16,9 MB com --rsyncable (93% menos). Arquivo 3,5% maior e criar de 1,32 para 1,79 s.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só ajuda quando o destino já tem a versão anterior.

#### 443. bubblewrap no lugar do firejail pra isolar apps
**Categoria:** segurança · **Componente:** bwrap · **Esforço:** médio · **Risco:** baixo

Pra rodar programa de fora isolado, usar bwrap (o mesmo do Flatpak) com regras do Nula, e não instalar o firejail, que é SUID root.

**Ganho:** Abrir um programa vazio: bwrap 3,3 ms, firejail sem perfil 23 ms e firejail com perfil 46 ms (true sozinho 0,76 ms). O firejail tem 475 KB rodando como root; o bwrap não precisa de SUID.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O firejail traz perfis prontos para centenas de apps; com bwrap as regras têm que ser escritas.

#### 444. Syncthing com varredura completa a cada 24 h
**Categoria:** desempenho · **Componente:** syncthing (rescanIntervalS) · **Esforço:** baixo · **Risco:** baixo

Com o vigia de arquivos ligado (padrão), subir rescanIntervalS de 3600 para 86400: o vigia já pega as mudanças e a varredura completa vira só rede de segurança.

**Ganho:** Cada varredura completa da pasta de 91.771 arquivos sem mudança gastou 6,55 s de CPU. De hora em hora são 157 s de CPU por dia; uma vez por dia, 6,5 s.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Em pasta onde o vigia falha (rede, FUSE), manter o intervalo curto.

#### 445. Cópia de imagem de VM e de disco com rsync -S ou cp
**Categoria:** armazenamento · **Componente:** rsync -S / cp · **Esforço:** baixo · **Risco:** baixo

Pra copiar imagem de máquina virtual, de disco ou de emulador, usar cp ou rsync -aS; o rsync -a sem -S escreve os buracos como zeros e a imagem passa a ocupar o tamanho cheio.

**Ganho:** Imagem esparsa de 2 GiB com 64 MiB de dados: rsync -a em 1,70 s ocupando 2 GiB; rsync -aS em 1,66 s ocupando 64 MiB; cp em 0,02 s ocupando 64 MiB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Vale pôr -S no alias de rsync do Nula; no Btrfs, cp ainda faz reflink.

#### 446. XMP/DOCP ligado na BIOS
**Categoria:** memória · **Componente:** BIOS + DDR4 · **Esforço:** baixo · **Risco:** baixo

Ligar o perfil XMP (DOCP na ASUS, A-XMP na ASRock) pra RAM sair dos 2133 ou 2400 MHz de fábrica e rodar na velocidade da etiqueta, de preferência 3200 ou mais. Conferir depois com dmidecode -t memory.

**Ganho:** Zen 2 com placa dedicada: de DDR4-2133 pra 3200 deu cerca de 7% mais FPS em 1080p e 10% em 720p (TechPowerUp, 3900X). Na iGPU de um 4750G, sair dos 2400 de fábrica pra 4000 deu cerca de 20% no World of Tanks e 25% no Far Cry 5 (iXBT).

**Fonte:** [TechPowerUp: memória no Zen 2](https://techpowerup.com/review/amd-zen-2-memory-performance-scaling-benchmark/5.html); [iXBT: DDR4-4000 no 4750G](https://www.ixbt.com/live/comments/1493088)

**Nota:** Custa um pouco de energia: num desktop, voltar de 3200 pra 2133 com tensão menor poupou 4,3 W parado (engineered.at). No PC de jogo o FPS vale mais.

#### 447. Dois pentes em dual channel, nunca um só
**Categoria:** memória · **Componente:** placa-mãe AM4 + DDR4 · **Esforço:** baixo · **Risco:** baixo

Usar dois pentes iguais nos slots que o manual indica (quase sempre A2 e B2) e conferir que o sistema vê os dois canais. Um pente de 16 GB sozinho deixa o 4600G com metade da banda.

**Ganho:** Renoir (4800HS) com RTX 2060 em 1080p: Shadow of the Tomb Raider 70 contra 57 fps e Rise of the Tomb Raider 82 contra 69 fps com dois canais. Na iGPU de um 2400G em DDR4-3200, Civilization VI fez 57,6 contra 33,9 fps.

**Fonte:** [UltrabookReview: canal no Renoir](https://www.ultrabookreview.com/36308-single-dual-channel-ram-amd); [Tom's Hardware: memória no 2400G](https://www.tomshardware.com/reviews/raven-ridge-memory-scaling-benchmarks,5489.html)

**Nota:** Pesa mais ainda pra Vega 7, que divide a banda da RAM com a CPU quando o desktop roda nela.

#### 448. Dois ranks por canal na próxima compra de RAM
**Categoria:** memória · **Componente:** DDR4 · **Esforço:** médio · **Risco:** baixo

Na hora de ir pra 32 GB, preferir dois pentes de 16 GB dual rank em vez de dois single rank. Ver os ranks na etiqueta ou com dmidecode antes de comprar o segundo par.

**Ganho:** Ryzen 9 3900X em DDR4-3200: 14% mais FPS médio no Shadow of the Tomb Raider com dois ranks por canal. No 5900X, os pentes single rank ficaram cerca de 23% atrás no 1% low do Hitman 2 (TechSpot).

**Fonte:** [TechSpot: ranks e pentes](https://www.techspot.com/article/2140-ryzen-5000-memory-performance); [Tom's Hardware: memória no 2400G](https://www.tomshardware.com/reviews/raven-ridge-memory-scaling-benchmarks,5489.html)

**Nota:** Quatro pentes também dão dois ranks por canal, mas a placa pode não segurar a mesma velocidade: num 2400G, quatro pentes não chegaram a 3200 (Tom's Hardware, teste do 2400G).

#### 449. Autogroup desligado pro nice do nula-gamer valer
**Categoria:** kernel · **Componente:** escalonador (CFS/EEVDF) · **Esforço:** baixo · **Risco:** baixo

Pôr kernel.sched_autogroup_enabled = 0 no sysctl. Com o autogroup ligado, cada sessão vira um grupo e o nice só vale dentro dela, então o nice -5 do jogo não ganha de uma compilação aberta noutro terminal.

**Ganho:** Dois processos presos no mesmo núcleo, um com nice 0 e outro com nice 10, em sessões diferentes: 50% contra 50% de CPU com autogroup ligado e 90% contra 10% com ele desligado. Na mesma sessão deu 90% contra 10% nos dois casos.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Vale quando o escalonador padrão está ativo; com o scx_lavd carregado no modo jogo quem decide é o lavd. Medido no kernel 6.18.

#### 450. Histórico do bash em uns poucos milhares de linhas
**Categoria:** memória · **Componente:** bash (HISTSIZE e HISTFILESIZE) · **Esforço:** baixo · **Risco:** baixo

Deixar HISTSIZE e HISTFILESIZE em 5.000 ou menos no bashrc padrão do Nula e guardar o histórico longo no atuin, que já está na lista.

**Ganho:** Bash interativo num pty: 16,3 MB de RSS com histórico de 100 mil linhas contra 4,4 MB com 2 mil (mediana de 3), e 27 contra 7 ms de CPU pra abrir e sair (mediana de 10).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Cada aba de terminal com bash paga isso: 5 abas com 100 mil linhas de histórico somam uns 60 MB a mais.

#### 451. Inserts do SQLite em uma transação só
**Categoria:** desempenho · **Componente:** SQLite (scripts e apps) · **Esforço:** baixo · **Risco:** baixo

Nos scripts e ferramentas do Nula que gravam muitas linhas, abrir BEGIN antes do laço e dar COMMIT no fim, em vez de deixar cada INSERT virar uma transação.

**Ganho:** 20 mil INSERT em WAL com synchronous=NORMAL: 138 ms com uma transação por linha contra 22 ms com uma transação só (6 vezes; mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O disco daqui é virtual; num NVMe com synchronous=FULL a diferença cresce, porque cada commit vira um fsync.

#### 452. temp_store=MEMORY no SQLite nas ferramentas que ordenam muito
**Categoria:** desempenho · **Componente:** SQLite (PRAGMA temp_store) · **Esforço:** baixo · **Risco:** baixo

Nas ferramentas que rodam e saem e fazem ORDER BY ou GROUP BY grandes sem índice, pôr PRAGMA temp_store=MEMORY.

**Ganho:** ORDER BY sem índice em 1 milhão de linhas: 4,45 s com o temporário em arquivo contra 2,40 s em memória (46% menos; mediana de 3). Pico de RAM: 15 MB contra 151 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Troca RAM por tempo, então não serve pra serviço que fica ligado. Sem isso o SQLite grava o temporário em /var/tmp, no disco.

#### 453. VACUUM nos bancos SQLite depois de apagar muito
**Categoria:** manutenção · **Componente:** SQLite (VACUUM) · **Esforço:** baixo · **Risco:** baixo

Depois de limpezas grandes (histórico, cache, logs guardados em SQLite), rodar VACUUM uma vez, por exemplo numa tarefa mensal do snooze, com o programa dono do banco fechado.

**Ganho:** Banco de 301 MB com metade das linhas apagadas continua com 301 MB; depois do VACUUM, que levou 0,6 s, caiu pra 151 MB e a varredura completa foi de 137 para 103 ms (25% menos; mediana de 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Precisa de espaço livre do tamanho do banco enquanto roda. Nunca rodar no banco do navegador com ele aberto.

#### 454. FTS5 pra busca de texto no SQLite, no lugar de LIKE
**Categoria:** desempenho · **Componente:** SQLite (FTS5) · **Esforço:** médio · **Risco:** baixo

Nas ferramentas que buscam palavras em muitos textos (notas, histórico, manuais), criar uma tabela fts5 com content= apontando pra tabela original e buscar com MATCH.

**Ganho:** 300 mil textos de 40 palavras, 5 buscas: 426 ms com LIKE '%palavra%' contra 3,4 ms com FTS5 (mais de 100 vezes; mediana de 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O índice ocupa espaço (texto e índice juntos deram 111 MB) e o FTS5 acha palavras inteiras, não pedaços de palavra.

#### 455. Gerar .pyc ao instalar com uv (UV_COMPILE_BYTECODE=1)
**Categoria:** desempenho · **Componente:** uv + CPython · **Esforço:** baixo · **Risco:** baixo

Pôr UV_COMPILE_BYTECODE=1 no ambiente (ou --compile-bytecode) ao instalar ferramentas e venvs com uv, e nunca exportar PYTHONDONTWRITEBYTECODE=1 no perfil.

**Ganho:** Importar rich, requests, jinja2, yaml, click e pygments num venv do uv: 392 ms sem .pyc contra 177 ms com .pyc (2,2 vezes; mediana de 10). O uv não gera .pyc por padrão, então a primeira execução paga; com PYTHONDONTWRITEBYTECODE, toda execução paga.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** A instalação fica alguns segundos mais lenta e o venv ganha os .pyc (o de teste ficou com 31 MB).

#### 456. Teto de heap no Node pros serviços pequenos que ficam ligados
**Categoria:** memória · **Componente:** Node.js (--max-old-space-size) · **Esforço:** baixo · **Risco:** médio

Nos serviços e ferramentas em Node que ficam abertos (servidor de linguagem, bot, painel), passar --max-old-space-size com folga sobre o uso real, por exemplo 192 pra um app com 100 MB vivos.

**Ganho:** Script com cerca de 100 MB vivos e muito lixo: pico de 397 MB no padrão contra 200 MB com 192 e 185 MB com 128, e tempo de 1,27 s para 1,45 e 1,60 s (mediana de 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Se o uso real passar do teto o processo morre por falta de memória: medir o pico antes de fixar.

#### 457. git maintenance pelo snooze nos repositórios de trabalho
**Categoria:** manutenção · **Componente:** git maintenance · **Esforço:** baixo · **Risco:** baixo

Como o Void não tem systemd nem cron por padrão, agendar git maintenance run --auto (ou --task=gc) em cada repositório numa tarefa diária do snooze; o gc automático do git só dispara com 6.700 objetos soltos.

**Ganho:** Repositório com 3.001 commits, 13.022 objetos soltos e 1.000 tags soltas: .git de 58 MB para 3,3 MB; git log de 3.000 commits de 42,8 para 19,5 ms, rev-list --all --objects de 130 para 21 ms e git describe de 10,7 para 1,9 ms (mediana de 7).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O commit-graph, que já está na lista, é uma das tarefas do maintenance; este item cobre empacotar objetos e refs.

#### 458. mutool ou qpdf pra juntar PDF, sem pdftk
**Categoria:** ferramentas · **Componente:** mupdf-tools / qpdf · **Esforço:** baixo · **Risco:** baixo

Nos scripts e no menu de contexto do gerenciador de arquivos, juntar com mutool merge ou qpdf --empty --pages ... --; deixar o pdftk (que no Void e no Ubuntu é a versão em Java) e o Ghostscript fora dessa tarefa.

**Ganho:** Juntar 5 PDFs de texto de 55 páginas e um escaneado de 12: mutool 17 ms, qpdf 37 ms, pdfunite 205 ms, pdftk 282 ms e gs 1,02 s (mediana de 5). Pico de RAM: qpdf 15 MB, mutool 17 MB, pdftk 78 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O gs recomprime as imagens ao juntar (saiu com 1,6 MB contra 9,4 MB), o que pode ser bom ou estragar a qualidade.

#### 459. Ghostscript /ebook pra encolher PDF escaneado
**Categoria:** armazenamento · **Componente:** ghostscript (pdfwrite) · **Esforço:** baixo · **Risco:** baixo

Pra PDF de scanner ou de foto que vai por e-mail ou fica guardado, rodar gs -sDEVICE=pdfwrite -dPDFSETTINGS=/ebook; o qpdf só reorganiza e não encolhe imagem.

**Ganho:** PDF de 12 páginas escaneadas: de 8,43 MB para 0,70 MB (12 vezes menor) em 251 ms; qpdf --recompress-flate --object-streams=generate tirou só 8 KB (mediana de 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O /ebook reduz as imagens pra 150 dpi: bom pra ler na tela, ruim pra imprimir; pra impressão, usar /printer.

#### 460. mutool draw pra gerar imagem de página de PDF
**Categoria:** ferramentas · **Componente:** mupdf-tools (mutool draw) · **Esforço:** baixo · **Risco:** baixo

Nos scripts que fazem miniatura ou convertem páginas em PNG (inclusive antes de OCR), usar mutool draw no lugar do pdftoppm.

**Ganho:** 30 páginas de texto a 150 dpi em PNG: pdftoppm 8,91 s contra mutool draw 1,17 s (7,6 vezes; mediana de 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Os leitores de PDF com poppler não mudam; isto vale pros scripts e lotes.

#### 461. Tesseract em lote com OMP_THREAD_LIMIT=1 e um processo por núcleo
**Categoria:** desempenho · **Componente:** tesseract (OpenMP) · **Esforço:** baixo · **Risco:** baixo

Ao passar OCR em várias páginas, rodar ls *.png | OMP_THREAD_LIMIT=1 xargs -P4 -I{} tesseract {} {} em vez de um tesseract por vez com OpenMP, e nunca rodar vários em paralelo sem o limite.

**Ganho:** 8 páginas a 300 dpi: 16,1 s um por vez com OpenMP, 15,2 s um por vez com 1 thread e 4,40 s com 1 thread e 4 em paralelo (mediana de 3). Quatro em paralelo com o OpenMP padrão não terminaram em mais de 10 minutos, e dois em paralelo passaram de 120 s contra 2,0 s com o limite (3 rodadas).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O travamento com OpenMP em paralelo pode ser exagerado nesta máquina virtual, mas o lote com limite ganhou de qualquer jeito.

#### 462. Opus no lugar de MP3 pra converter música e áudio
**Categoria:** armazenamento · **Componente:** ffmpeg (libopus) · **Esforço:** baixo · **Risco:** baixo

Ao converter música pro celular ou guardar gravações, usar -c:a libopus -b:a 96k a 128k em vez de MP3 a 192k.

**Ganho:** 9 min 52 s de música: MP3 192k com 14,2 MB em 8,5 s; Opus 128k com 10,2 MB em 7,0 s; Opus 96k com 7,6 MB em 6,3 s, 46% menor que o MP3 (mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** A qualidade de ouvido não foi medida aqui. Som de carro e aparelho antigo podem não tocar Opus.

#### 463. ImageMagick em lote: uma thread por processo e xargs -P
**Categoria:** desempenho · **Componente:** ImageMagick (OpenMP) · **Esforço:** baixo · **Risco:** baixo

Pra redimensionar ou converter muitas fotos, rodar com MAGICK_THREAD_LIMIT=1 e xargs -P4 em vez de um convert por vez usando o OpenMP.

**Ganho:** 24 fotos 6000x4000 reduzidas pra 1920 de largura: 8,63 s uma por vez com OpenMP, 4,59 s com xargs -P4 sem limite e 4,41 s com limite 1 e -P4 (mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O vips, que já está na lista, é ainda mais leve pra miniatura; isto vale pros scripts que dependem do ImageMagick.

#### 464. resvg pra converter SVG em PNG
**Categoria:** ferramentas · **Componente:** resvg (Rust) · **Esforço:** baixo · **Risco:** baixo

Nos scripts que geram PNG de ícones e artes do tema do Nula, usar o resvg no lugar do rsvg-convert e do ImageMagick.

**Ganho:** 300 ícones do Papirus pra 256x256, um processo por ícone: resvg 1,28 s, rsvg-convert 3,14 s e ImageMagick 7,21 s (mediana de 5). Pico de RAM por ícone: 5,9 MB contra 18,4 MB do rsvg-convert.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O resvg não roda script dentro do SVG e pode faltar algum filtro raro; conferir os ícones com filtros.

#### 465. sort com -S e --parallel nos scripts
**Categoria:** memória · **Componente:** sort (coreutils) · **Esforço:** baixo · **Risco:** baixo

Nos scripts que ordenam arquivos grandes, usar sort -S 128M --parallel=4 (ou o número de núcleos). Lendo arquivo, o GNU sort reserva memória do tamanho da entrada; lendo de pipe, usa buffer pequeno e uma thread só.

**Ganho:** 6 milhões de linhas (281 MB), LC_ALL=C. De arquivo: 1,82 s e 840 MB de pico no padrão contra 1,91 s e 134 MB com -S 128M. De pipe: 2,69 s no padrão contra 2,02 s com -S 128M e 1,90 s com -S 1G (mediana de 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com -S menor o sort grava pedaços em TMPDIR; se /tmp for tmpfs, apontar TMPDIR pro disco em arquivos muito grandes.

#### 466. find -xdev nos scripts que varrem a partir da raiz
**Categoria:** desempenho · **Componente:** find (findutils) · **Esforço:** baixo · **Risco:** médio

Em scripts que procuram arquivos a partir de / (limpeza, auditoria), usar -xdev pra não entrar em /proc, /sys, pendrives e pastas de rede.

**Ganho:** find / -name: 12,7 s sem -xdev contra 0,87 s com (mediana de 5). Quase tudo veio de uma montagem FUSE de rede com 2.085 entradas (12,2 s); /proc e /sys somaram 66 mil entradas e só 0,05 s.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** No Btrfs cada subvolume tem outro número de dispositivo, então -xdev também para nos subvolumes (como @home): passar os pontos de partida um a um.

#### 467. xargs -P nos scripts que processam arquivo por arquivo
**Categoria:** desempenho · **Componente:** xargs (findutils) · **Esforço:** baixo · **Risco:** baixo

Trocar for f in ...; do comando $f; done por find ... -print0 | xargs -0 -P$(nproc) quando cada arquivo é independente e o comando usa uma thread só.

**Ganho:** 48 arquivos de 5,8 MB com gzip -9: 21,9 s em série contra 5,56 s com xargs -P4 (3,9 vezes; mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O xargs já vem no sistema; o rust-parallel, que está na lista, ajuda quando precisa de saída organizada ou de trabalhos mais complexos.

#### 468. Um processo pra muitos arquivos: find -exec {} + e sed -i em lote
**Categoria:** desempenho · **Componente:** find e sed · **Esforço:** baixo · **Risco:** baixo

Nos scripts, usar find ... -exec comando {} + e sed -i com vários arquivos de uma vez, em vez de -exec comando {} \; ou de um sed por arquivo num laço.

**Ganho:** 5.000 arquivos de 2 KB: grep -c com -exec {} \; levou 5,47 s contra 17 ms com -exec {} +; trocar uma palavra com um sed por arquivo levou 7,10 s contra 0,59 s com um sed -i pra todos (mediana de 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O fastmod e o sd, que já estão na lista, fazem a troca em paralelo; isto vale pros scripts em sh que não podem depender deles.

#### 469. Builtins do bash no lugar de cat, cut e echo em laço
**Categoria:** desempenho · **Componente:** bash · **Esforço:** baixo · **Risco:** baixo

Nos scripts em bash, ler arquivo com $(<arquivo) em vez de $(cat arquivo) e cortar caminho com ${f##*/} em vez de echo | cut, porque cada programa externo dentro de $(...) cria processo.

**Ganho:** Laço em 2.000 arquivos: 5,50 s com $(cat) e echo | cut contra 32 ms com $(<f) e ${f##*/} (mediana de 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O dash, que já está na lista pros scripts do sistema, não tem $(<f); lá, usar read com redirecionamento.

#### 470. awk, não while read, pra processar texto linha a linha
**Categoria:** desempenho · **Componente:** awk · **Esforço:** baixo · **Risco:** baixo

Nos scripts que somam, filtram ou reformatam linhas, mandar o arquivo pro awk em vez de um laço while read do shell.

**Ganho:** Somar um campo em 500 mil linhas: 1,72 s com while read do bash, 82,7 ms com gawk e 57,8 ms com mawk (30 vezes; mediana de 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O mawk como awk do sistema já está na lista; este item é sobre não fazer o trabalho no próprio shell.

### Ganhos pequenos (471 em diante)

#### 471. GraphicsMagick nos scripts que usam sintaxe do ImageMagick
**Categoria:** ferramentas · **Componente:** GraphicsMagick · **Esforço:** baixo · **Risco:** baixo

Onde o script não pode ir pro vips, trocar convert por gm convert, que aceita quase as mesmas opções.

**Ganho:** Foto de 6000x4000: reduzir pra 1600 de largura 0,398 s contra 0,324 s (19% menos); girar 90 graus 0,670 s contra 0,531 s; RAM igual (262 MB).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Algumas opções do ImageMagick 7 não existem no gm.

#### 472. Chamar node_modules/.bin direto, sem npx
**Categoria:** ferramentas · **Componente:** npm · **Esforço:** baixo · **Risco:** baixo

Nos scripts e atalhos, chamar ./node_modules/.bin/ferramenta (ou pôr essa pasta no PATH do projeto) em vez de npx.

**Ganho:** tsc --version: 0,324 s com npx contra 0,079 s direto, 245 ms a menos por chamada.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só importa em script que chama muitas vezes.

#### 473. Editor leve pro root, visudo e commit rápido
**Categoria:** desktop · **Componente:** mg ou nano · **Esforço:** baixo · **Risco:** baixo

Pôr EDITOR=mg (ou nano) pro root e pros comandos que abrem editor por um instante; o editor de trabalho continua o de sempre.

**Ganho:** Abrir um arquivo de 4022 linhas: mg 4,2 ms e 3,1 MB, nano 4,0 ms e 3,7 MB, contra vim 21 ms e 13 MB e nvim 21,5 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Conforto; o tempo do nvim no teste ficou inflado porque ele espera o terminal responder.

#### 474. Memória da VM em páginas grandes
**Categoria:** memória · **Componente:** QEMU/KVM (memória do convidado) · **Esforço:** médio · **Risco:** baixo

Conferir que o QEMU recebe THP (AnonHugePages em /proc/PID/smaps_rollup, já que o Nula usa THP em madvise) e, na VM que fica sempre ligada, usar <memoryBacking><hugepages/> com páginas de 2 MiB reservadas.

**Ganho:** IBM: num convidado de 64 GiB, as tabelas de página do host caíram de cerca de 260 MiB para 7 MiB e a carga do host foi de mais de 7 para menos de 6 CPUs (15% menos). O Fedora cita ganho da ordem de 20%, dependendo da carga.

**Fonte:** [IBM: memória de convidado KVM em páginas grandes](https://www.ibm.com/support/knowledgecenter/linuxonibm/pdf/lnz_perf_KVM-guest-backingHP.pdf); [Fedora: KVM Huge Page Backed Memory](https://fedoraproject.org/wiki/Features/KVM_Huge_Page_Backed_Memory)

**Nota:** Teste da IBM foi em mainframe z15; páginas reservadas ficam presas mesmo com a VM desligada. 1 GiB estático não compensa (ver descartes).

#### 475. Rede virtio nas VMs, nunca e1000
**Categoria:** rede · **Componente:** QEMU/libvirt (rede) · **Esforço:** baixo · **Risco:** baixo

Usar model type='virtio' na placa de rede das VMs (o libvirt liga vhost-net junto) e instalar o virtio-win no Windows.

**Ganho:** Teste no fórum do Proxmox: virtio a 10,2 Gbit/s e 0,10 ms de ping contra 1,27 Gbit/s e 0,19 ms da e1000 emulada.

**Fonte:** [Fórum Proxmox: rede KVM virtio contra e1000](https://forum.proxmox.com/goto/post?id=33444)

**Nota:** Números de 2011; o sentido continua o mesmo, mas o valor exato mudou.

#### 476. VM Windows com poucos vCPUs e salva quando parada
**Categoria:** energia · **Componente:** QEMU/libvirt (Windows) · **Esforço:** baixo · **Risco:** baixo

Dar 2 a 4 vCPUs à VM Windows e usar virsh managedsave quando não estiver usando, em vez de deixá-la ligada à toa.

**Ganho:** Fórum do Proxmox: cada vCPU de um Windows 11 24H2 parado somou de 3,5 a 4,5% de carga no núcleo do host. Outro caso: cerca de mil saídas de HLT por segundo por vCPU, 3 a 5% da CPU do host, contra um punhado por segundo numa VM Linux parada.

**Fonte:** [Fórum Proxmox: CPU alta com Windows parado](https://forum.proxmox.com/goto/post?id=819815); [Microsoft Q&A: Windows em VM acordando a CPU](https://learn.microsoft.com/en-us/answers/questions/263936/windows-server-core-in-a-vm-reducing-cpu-wakeups-w)

**Nota:** Relatos isolados em Xeon; mexer nos flags Hyper-V não resolveu (ver descartes).

#### 477. Pasta de build num volume, fora da camada do contêiner
**Categoria:** desempenho · **Componente:** Podman / distrobox · **Esforço:** baixo · **Risco:** baixo

Montar o código, target/, node_modules e caches de build como volume ou bind (-v ~/src:/src:Z) em vez de escrever na camada overlay do contêiner.

**Ganho:** Extrair 18,8 mil arquivos levou 0,40 s numa pasta comum contra 0,50 s no overlay do kernel e 5,73 s no fuse-overlayfs.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medição única; além do tempo, o build sobrevive quando o contêiner é apagado.

#### 478. Gravar e transmitir em 720p60 ou 1080p30 na RX 580
**Categoria:** jogo · **Componente:** OBS Studio + VCE 3.4 · **Esforço:** baixo · **Risco:** baixo

Deixar o perfil padrão do OBS em 720p60 (ou 1080p30) quando o codificador for VA-API na RX 580, e só subir pra 1080p60 se a gravação não mostrar quadros perdidos.

**Ganho:** Dois donos de RX 580 no fórum do OBS: VA-API deu conta de 720p60 e 1080p30, mas acusou sobrecarga em 1080p60; noutro relato, 1080p60 ficou em cerca de 30 fps. Aqui, 720p custou metade da CPU do 1080p no x264 (7,9 contra 16,4 s).

**Fonte:** [Fórum OBS: 1080p60 travando com RX 580](https://obsproject.com/forum/threads/1080p-60fps-laggy-on-linux-r5-2600-rx-580-8gb.123671/); [Fórum OBS: VAAPI a 8 fps na Radeon 580X](https://obsproject.com/forum/threads/vaapi-and-amf-encoding-running-at-only-8-fps-with-35-gpu-usage.146354/); medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Relatos de 2020 e 2021; o OBS 30 mudou o caminho do VA-API, então vale testar 1080p60 antes.

#### 479. obs-vkcapture pra capturar o jogo, não a tela
**Categoria:** jogo · **Componente:** OBS Studio (captura) · **Esforço:** baixo · **Risco:** baixo

Instalar o obs-vkcapture, abrir o jogo com obs-gamecapture %command% e usar a fonte Game Capture no lugar da captura de tela pelo PipeWire.

**Ganho:** Flathub: com captura de tela pelo PipeWire e VA-API padrão, o OBS só segurava 1440p30 numa RX 6900 XT; com obs-vkcapture e o VA-API do GStreamer, 4K60 sem travar. Um dono de RX 580 relatou resultado bem melhor.

**Fonte:** [Flathub Discourse: OBS 4K60 com placas AMD](https://discourse.flathub.org/t/easy-way-to-get-good-4k-60fps-obs-encoding-performance-with-amd-gpus/2741)

**Nota:** Relato de 2022 sem medida de CPU; só pega jogo Vulkan e OpenGL.

#### 480. HEVC no VCE pra gravar e pro Moonlight
**Categoria:** jogo · **Componente:** OBS / Sunshine (VA-API) · **Esforço:** baixo · **Risco:** baixo

Escolher HEVC (hevc_vaapi) no OBS pra gravação local e no Sunshine quando o aparelho do Moonlight decodifica HEVC; deixar H.264 só pra Twitch e aparelho antigo.

**Ganho:** No mesmo PSNR, HEVC precisou de 31 a 40% menos bitrate que H.264: x265 a 3000 kbit/s deu 31,9 dB, o mesmo que o x264 a 5000 kbit/s.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido com x264 e x265 por software em vídeo sintético; o VCE 3.4 rende menos que o x265, então a economia real deve ser menor.

#### 481. kopia gravando no log só os erros
**Categoria:** manutenção · **Componente:** kopia (~/.cache/kopia) · **Esforço:** baixo · **Risco:** baixo

Passar --file-log-level=error e --disable-content-log (ou pôr no wrapper do nula), pra o kopia não escrever log de depuração a cada backup.

**Ganho:** Backup inicial do conjunto: 46 MB de log no padrão contra 4 KB com as duas opções; cada backup sem mudança soma mais 0,6 MB no padrão e nada com elas. Aqui ~/.cache/kopia chegou a 394 MB depois de umas 15 rodadas.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Quando der problema, liga o nível info de novo só naquela vez.

#### 482. Conferir 10% do backup por semana
**Categoria:** manutenção · **Componente:** restic check --read-data-subset · **Esforço:** baixo · **Risco:** baixo

Agendar restic check --read-data-subset=10% toda semana (ou kopia snapshot verify --verify-files-percent=10): em 10 semanas o repositório inteiro foi lido uma vez.

**Ganho:** Repositório de 313 MB em disco local: check só de metadados 1,47 s, 10% dos dados 1,58 s e tudo 2,80 s. Num HD externo ou na nuvem a leitura completa cresce com o tamanho; 10% custa um décimo.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Sem conferir, um pack estragado só aparece na hora de restaurar.

#### 483. Scrub do Btrfs uma vez por mês
**Categoria:** manutenção · **Componente:** btrfs scrub · **Esforço:** baixo · **Risco:** baixo

Agendar btrfs scrub start -B / no snooze uma vez por mês, com o PC parado: ele lê tudo e confere os checksums, e avisa se algum arquivo apodreceu.

**Ganho:** Estraguei 4 KB de um arquivo direto na imagem: o scrub achou (csum=1, erro não corrigível) e a leitura do arquivo passou a dar erro em vez de devolver lixo. Velocidade em RAM: 431 MB em 0,15 s; no NVMe o limite é o disco.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com perfil single nos dados ele só avisa, não conserta; o conserto vem do backup.

#### 484. compsize pra ver quanto o zstd do Btrfs poupa
**Categoria:** ferramentas · **Componente:** compsize · **Esforço:** baixo · **Risco:** baixo

Instalar o compsize e usar compsize /caminho pra ver o tamanho real em disco de uma pasta comprimida.

**Ganho:** Cópia de /usr/share num Btrfs com compress=zstd:1: 677 MB de dados ocupando 431 MB (63%); o du mostra o tamanho sem compressão e engana.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só lê; precisa de root.

#### 485. Conferir a gravação com cmp contra a ISO
**Categoria:** ferramentas · **Componente:** cmp (diffutils) · **Esforço:** baixo · **Risco:** baixo

Depois de gravar, conferir com cmp -n TAMANHO imagem.iso /dev/sdX em vez de calcular dois hashes.

**Ganho:** Imagem de 512 MB: cmp 0,22 s contra sha256sum da ISO e do dispositivo 0,87 s.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O hash da ISO baixada continua sendo conferido uma vez contra o do site.

#### 486. f3probe pra testar pendrive e cartão antes de confiar
**Categoria:** ferramentas · **Componente:** f3 (f3probe) · **Esforço:** baixo · **Risco:** baixo

Rodar f3probe --destructive --time-ops /dev/sdX em pendrive ou cartão novo, principalmente os baratos, pra achar capacidade falsa antes de gravar algo importante.

**Ganho:** Dispositivo de 512 MB: o teste rápido terminou em 0,16 s, sem precisar escrever o disco inteiro como o f3write e o f3read.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Apaga o conteúdo; usar só em mídia vazia.

#### 487. unrar oficial pra extrair RAR grande
**Categoria:** ferramentas · **Componente:** unrar (não livre) ou bsdtar · **Esforço:** baixo · **Risco:** baixo

Pra RAR grande (pacotes de mods, repacks), usar o unrar da RARLAB; quem quer só software livre usa bsdtar, que é o mesmo motor do unrar-free.

**Ganho:** RAR de 620 MiB dos dados do SuperTuxKart: unrar 2,73 s, unrar-free 4,03 s, bsdtar 4,02 s (unrar 32% mais rápido).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Licença não livre; fica como pacote opcional.

#### 488. Syncthing pra sincronizar pastas entre os PCs de casa
**Categoria:** rede · **Componente:** syncthing · **Esforço:** baixo · **Risco:** baixo

Usar Syncthing (serviço de usuário no runit) pra saves, documentos e configs entre PCs; na rede de casa desligar descoberta global, relays e NAT.

**Ganho:** Parado com uma pasta de 91.771 arquivos: 83 MB de RAM (65 MB do processo principal e 18 MB do monitor) e CPU perto de zero (0,07 s em 2 minutos). A primeira varredura gastou 8,3 s de CPU.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Aqui escutando só em 127.0.0.1; em casa liberar a porta 22000 só pra rede local.

#### 489. pv pra ver progresso em cópia e dd
**Categoria:** ferramentas · **Componente:** pv · **Esforço:** baixo · **Risco:** baixo

Pôr pv no meio dos canos longos (imagem, backup, compressão) pra ver velocidade e tempo restante.

**Ganho:** Cano de 512 MB até o zstd: cat 0,32 s contra pv 0,25 s; o pv não atrasou nada (usa splice).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Conforto; o ganho é saber quanto falta.

#### 490. Lixeira no terminal com gio trash
**Categoria:** ferramentas · **Componente:** gio (glib) · **Esforço:** baixo · **Risco:** baixo

Ensinar gio trash (já vem com a glib do GTK) pra apagar arquivos pela lixeira no terminal, em vez de instalar o trash-cli em Python.

**Ganho:** 2.000 arquivos: gio trash 0,08 s contra trash-put 0,36 s (rm 0,03 s); um arquivo só: gio 0,00 s contra trash-put 0,05 s.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Funciona em pasta local sem o gvfs rodando.

#### 491. RAM de 3600 a 4000 com FCLK em 1:1 no Renoir
**Categoria:** memória · **Componente:** BIOS (FCLK, UCLK, MCLK) · **Esforço:** médio · **Risco:** médio

Se os pentes aguentarem, subir a RAM pra 3600 a 4000 e travar o FCLK na metade da taxa (1800 a 2000 MHz), sempre em 1:1 com a memória. Testar com memtest86+ e stressapptest antes de usar no dia a dia.

**Ganho:** 4750G: latência de memória de 80,2 ns em DDR4-3200 pra 72,2 ns em DDR4-4000 com FCLK 2000 em 1:1. O Renoir costuma aguentar FCLK de 2000 a 2300 MHz, contra 1800 a 1933 do Ryzen 3000 (Tom's Hardware).

**Fonte:** [Tom's Hardware: 4750G](https://www.tomshardware.com/reviews/amd-ryzen-7-pro-4750g-renoir-review/2)

**Nota:** Uma amostra só, e cada chip é uma loteria. A Tom's usou SoC e VDDP em 1,3 V, alto pra uso diário. Jogando na RX 580 o ganho é pequeno (ver os itens que não valem); ganha o desktop na iGPU e o jogo preso na CPU.

#### 492. Command rate 1T na RAM
**Categoria:** memória · **Componente:** BIOS (timings) · **Esforço:** baixo · **Risco:** baixo

Na BIOS, pôr o Command Rate em 1T e testar a estabilidade; se não segurar, voltar pra 2T e deixar assim.

**Ganho:** Ryzen 7 3700X: 2T custou menos de 1% na média e cerca de 3% no 7-Zip em DDR4-3200 (Tom's Hardware).

**Fonte:** [Tom's Hardware: timings no Ryzen 3000](https://www.tomshardware.com/reviews/amd-ryzen-3000-best-memory-timings,6310.html)

**Nota:** Ganho pequeno, só vale se for de graça na estabilidade.

#### 493. Limite de 45 W na BIOS pro PC no modo eco
**Categoria:** energia · **Componente:** BIOS (cTDP ou PPT do PBO manual) · **Esforço:** baixo · **Risco:** baixo

Na BIOS, pôr o cTDP do 4600G em 45 W, ou baixar o PPT no PBO manual dos 88 W de fábrica pra perto de 60 W. Fica fixo até reiniciar, então serve pra quem quer o PC frio e quieto o tempo todo.

**Ganho:** Ryzen 7 8700G no Linux: com cTDP de 45 W perdeu cerca de 7% na média e gastou 72% da energia da CPU (43 W médios, 62 W de pico); a 35 W perdeu 19% gastando 57% (Phoronix). O PPT de fábrica do Renoir é 88 W (Tom's Hardware).

**Fonte:** [Phoronix: 8000G a 35 e 45 W](https://phoronix.com/review/ryzen-8000g-35w-45w/5); [Tom's Hardware: 4750G](https://www.tomshardware.com/reviews/amd-ryzen-7-pro-4750g-renoir-review/2)

**Nota:** Medido num APU Zen 4, não no 4600G. Jogando na RX 580 a CPU raramente encosta em 45 W; perde mais em compilação. Não dá pra trocar sem reiniciar, ao contrário do EPP do nula-gamer.

#### 494. Offset negativo pequeno no Vcore
**Categoria:** energia · **Componente:** BIOS (Vcore offset) · **Esforço:** baixo · **Risco:** médio

Na BIOS, usar offset de tensão negativo de -0,025 a -0,05 V, nunca Vcore fixo, e conferir com um teste de desempenho (não só clock e temperatura) que nada piorou.

**Ganho:** Ryzen 5 3600 com -0,05 V: carga em todos os núcleos caiu de cerca de 1,39 V pra 1,344 V, com nota igual no Cinebench e um pouco mais frio (Gamers Nexus).

**Fonte:** [Gamers Nexus: undervolt no Ryzen 3000](https://gamersnexus.net/guides/3494-amd-ryzen-3000-undervolting-offset-override)

**Nota:** Ganho varia por chip e placa; numa X570 com 3900X, abaixo de -0,05 V já travava no boot. Se travar, voltar ao padrão com o CMOS.

#### 495. Clocksource em tsc, nunca em hpet
**Categoria:** kernel · **Componente:** relógio do kernel · **Esforço:** baixo · **Risco:** médio

Conferir /sys/devices/system/clocksource/clocksource0/current_clocksource e o dmesg (grep tsc). Se o kernel marcou o TSC como instável e caiu pro hpet, atualizar a BIOS e investigar antes de forçar qualquer coisa. O nula-doctor pode avisar quando isso acontecer.

**Ganho:** Com o clocksource em hpet, a leitura do relógio (read_hpet) comeu 64% do tempo de CPU num teste de carga HTTP. Num Ryzen 5 3400G, a calibração do TSC errou cerca de 820 ppm, uns 70 s por dia de atraso.

**Fonte:** [Blog: HPET comendo CPU](https://kauruus.github.io/posts/2022/12/29-high-hpet-cpu-usage); [kernel bugzilla 208887](https://bugzilla.kernel.org/show_bug.cgi?id=208887)

**Nota:** Jogos leem o relógio o tempo todo. Forçar tsc=reliable com TSC ruim pode dar relógio errado; é diagnóstico, não ajuste cego.

#### 496. ext4 com commit=60 no PC de casa
**Categoria:** armazenamento · **Componente:** ext4 · **Esforço:** baixo · **Risco:** médio

Montar o ext4 com commit=60 (o padrão é 5 s) pra juntar as gravações do diário e deixar o NVMe dormir mais tempo. O Btrfs já usa 30 s por padrão.

**Ganho:** Uma linha gravada por segundo durante 2 minutos: 53 gravações no disco com commit=5 contra 11 com commit=60 (632 contra 144 setores), cerca de 5 vezes menos acordadas do disco.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Num travamento ou falta de luz perde até 60 s do que não foi salvo com fsync. Contagem de gravações, não watts; medido em disco virtual.

#### 497. zsh com compinit -C e dump compilado (zcompile)
**Categoria:** desktop · **Componente:** zsh (compinit) · **Esforço:** baixo · **Risco:** baixo

Pra quem usa zsh: chamar compinit -C, que pula a checagem de segurança das pastas de completamento, e compilar o .zcompdump com zcompile depois de instalar pacotes.

**Ganho:** Abrir zsh interativo: 18,2 ms com compinit normal, 12,5 ms com compinit -C e 4,9 ms com -C e o dump compilado (mediana de 30). O zsh puro abre em 2,4 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O -C não enxerga completamentos novos: refazer o dump depois de instalar pacotes, por exemplo num gancho do xbps.

#### 498. Barra do tmux sem #(comando) a cada segundo
**Categoria:** desktop · **Componente:** tmux (status-right) · **Esforço:** baixo · **Risco:** baixo

Montar a barra do tmux com os formatos internos (%H:%M e #{...}) e status-interval de 15 s ou mais; evitar #(date) ou #(script) com status-interval 1, que cria processos a cada segundo.

**Ganho:** Cliente ligado e parado por 60 s: 0,39 s de CPU com dois #(comando) a cada 1 s contra 0,02 s com o relógio interno e 0,00 s no padrão (mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Sem cliente ligado o tmux não desenha a barra, então o custo só aparece com a janela aberta.

#### 499. Monitor de processos no terminal atualizando a cada 3 s
**Categoria:** desktop · **Componente:** htop / btop / top · **Esforço:** baixo · **Risco:** baixo

Usar htop -d 30 (ou delay=30 no htoprc) e update_ms = 3000 no btop, pra deixar o monitor aberto num canto da tela sem pesar.

**Ganho:** 60 s parado num pty com 98 processos: htop no padrão de 1,5 s gastou 17 ticks de CPU, htop -d 30 gastou 9, btop no padrão de 2 s gastou 7 e top gastou 3 (mediana de 3). RAM (PSS): 2,8 MB no htop, 3,3 MB no btop e 3,7 MB no top.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com 300 a 400 processos num desktop, o custo de cada atualização cresce na mesma proporção.

#### 500. mmap_size no SQLite pros bancos de leitura pesada
**Categoria:** desempenho · **Componente:** SQLite (PRAGMA mmap_size) · **Esforço:** baixo · **Risco:** médio

Nos bancos lidos com frequência (catálogo de fotos, cache, índice de arquivos), ligar PRAGMA mmap_size=268435456 ou mais ao abrir a conexão.

**Ganho:** Banco de 300 MB no cache do SO, mmap de 1 GB: varredura de 204 para 176 ms (14% menos) e 200 mil leituras por chave de 635 para 531 ms (16% menos; mediana de 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Um erro de leitura no arquivo mapeado vira SIGBUS em vez de código de erro; não usar em banco que fica em pasta de rede.

## 501 a 600: apps do dia a dia, eletrônica e 3D, kernel e Mesa novos, sistema base e escola

#### 501. scrcpy com tamanho máximo de 1024 ou 1600 px
**Categoria:** desempenho · **Componente:** scrcpy (espelhar o celular) · **Esforço:** baixo · **Risco:** baixo

Abrir o scrcpy com -m 1024 no uso comum, ou -m 1600 quando precisar ler texto pequeno, porque o scrcpy decodifica o vídeo do celular em software no processador.

**Ganho:** Decodificar tela de celular 1080x2400 a 60 fps e 8 Mbit/s em H.264 custou 16,4% de um núcleo na resolução cheia, 11,9% a 1600 px e 9,0% a 1024 px (mediana de 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Vídeo sintético: a proporção entre os casos vale, o valor absoluto muda com o que aparece na tela.

#### 502. scrcpy com bitrate de 4 Mbit/s
**Categoria:** desempenho · **Componente:** scrcpy (espelhar o celular) · **Esforço:** baixo · **Risco:** baixo

Usar --video-bit-rate 4M no scrcpy quando for só navegar no celular, em vez dos 8 Mbit/s do padrão.

**Ganho:** Mesmo vídeo 1080x2400 a 60 fps: 16,4% de um núcleo a 8 Mbit/s contra 12,0% a 4 Mbit/s; a 16 Mbit/s subiu pra 22,4% (mediana de 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Corta pela metade o tráfego no cabo ou no Wi-Fi; em jogo com muito movimento a imagem borra mais.

#### 503. scrcpy limitado a 30 fps
**Categoria:** desempenho · **Componente:** scrcpy (espelhar o celular) · **Esforço:** baixo · **Risco:** baixo

Usar --max-fps 30 no scrcpy pra mexer em app e ler tela, deixando 60 fps só pra jogo ou vídeo.

**Ganho:** Com o mesmo bitrate de 8 Mbit/s, decodificar a 30 fps custou 12,1% de um núcleo contra 16,4% a 60 fps (mediana de 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Somado ao -m 1024 e ao bitrate menor, o espelhamento fica abaixo de 10% de um núcleo.

#### 504. scrcpy em H.264, não em H.265 nem AV1
**Categoria:** desempenho · **Componente:** scrcpy (espelhar o celular) · **Esforço:** baixo · **Risco:** baixo

Deixar o scrcpy no codec padrão H.264 e não trocar pra --video-codec=h265 ou av1 por qualidade, porque a decodificação no PC é em software.

**Ganho:** Mesmo vídeo a 8 Mbit/s: H.264 custou 16,4% de um núcleo, AV1 (dav1d) 23,8% e H.265 34,5% (mediana de 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** H.265 e AV1 só compensam pra gravar arquivo menor, não pra espelhar.

#### 505. G-code binário (bgcode) no PrusaSlicer
**Categoria:** armazenamento · **Componente:** PrusaSlicer · **Esforço:** baixo · **Risco:** médio

Ligar o G-code binário nas preferências do PrusaSlicer (--binary-gcode na linha de comando) quando a impressora aceitar .bgcode.

**Ganho:** Peça de teste: 11,2 MB em G-code de texto contra 4,7 MB em bgcode, 58% menor; o fatiamento levou 5,5 s contra 4,6 s (mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só serve em firmware que lê .bgcode (Prusa MK4, XL e Mini com firmware novo); Marlin e Klipper comuns não leem.

#### 506. Arc fitting (G2/G3) no G-code
**Categoria:** armazenamento · **Componente:** PrusaSlicer / OrcaSlicer · **Esforço:** baixo · **Risco:** médio

Ligar o arc fitting (--arc-fitting emit_center no PrusaSlicer, Arc fitting no OrcaSlicer) pra trocar sequências de retas curtas por arcos.

**Ganho:** Mesma peça: 11,2 MB contra 5,3 MB de G-code, 53% menor, no mesmo tempo de fatiamento de 4,6 s (mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O firmware precisa aceitar G2/G3: Marlin com ARC_SUPPORT ou Klipper com a seção [gcode_arcs]. Arquivo menor também manda mais rápido pro cartão e pelo OctoPrint.

#### 507. Suporte em grade ou orgânico, não o snug
**Categoria:** desempenho · **Componente:** PrusaSlicer · **Esforço:** baixo · **Risco:** baixo

Escolher o estilo de suporte grade ou orgânico; deixar o snug só pra peça que precisa dele de verdade.

**Ganho:** Peça com balanços: 12,1 s pra fatiar com suporte snug contra 6,6 s em grade e 6,7 s orgânico (mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O orgânico gasta menos filamento em peças altas; o tempo de fatiar ficou igual ao da grade.

#### 508. STL binário ou 3MF, nunca STL em texto
**Categoria:** armazenamento · **Componente:** OpenSCAD / CAD + fatiador · **Esforço:** baixo · **Risco:** baixo

Exportar do CAD em STL binário ou 3MF; o OpenSCAD 2021 grava STL em texto, então converter com prusa-slicer --export-3mf ou --export-stl antes de guardar.

**Ganho:** Mesma malha de 62 mil faces: 12,7 MB em STL texto, 3,3 MB em STL binário e 0,77 MB em 3MF; o PrusaSlicer leu cada um em 0,17, 0,07 e 0,12 s (mediana de 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O 3MF também guarda as configurações do fatiador junto com a peça.

#### 509. Malha na resolução que a impressora consegue imprimir
**Categoria:** desempenho · **Componente:** OpenSCAD / CAD + fatiador · **Esforço:** baixo · **Risco:** baixo

Exportar com resolução de curva compatível com o bico (no OpenSCAD, $fn por volta de 64 em vez de 160), deixando o valor alto só pra peças muito grandes.

**Ganho:** Mesma peça com 62 mil faces contra 11 mil ($fn 160 contra 64): fatiar levou 4,6 contra 3,0 s e o pico de RAM foi 202 contra 142 MB (mediana de 3); o STL caiu de 3,3 MB pra 0,6 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com $fn 64, uma esfera de 24 mm de raio desvia no máximo 0,03 mm da curva, menos do que um bico de 0,4 mm reproduz.

#### 510. kicad-cli pra exportar Gerber e PDF sem abrir o pcbnew
**Categoria:** memória · **Componente:** KiCad · **Esforço:** baixo · **Risco:** baixo

Gerar Gerber, furação, PDF e STEP pro fabricante com kicad-cli pcb export e kicad-cli sch export, num script ou num just, sem abrir a interface.

**Ganho:** Placa de demonstração video do KiCad 7 (8,5 MB): Gerber pelo kicad-cli em 1,5 s com pico de 251 MB; o pcbnew aberto com a mesma placa ficou em 574 MB de PSS (mediana de 3, OpenGL por software).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** No KiCad 8 e 9 o kicad-cli também roda DRC e ERC, bom pra checar antes de mandar pra JLCPCB.

#### 511. Modelos 3D do KiCad só em WRL, STEP só quando exportar
**Categoria:** armazenamento · **Componente:** KiCad (biblioteca 3D) · **Esforço:** médio · **Risco:** baixo

Não instalar o pacote completo de modelos 3D; manter os .wrl que o visualizador 3D usa e baixar o .step só das peças que forem pro FreeCAD ou pra uma montagem.

**Ganho:** Pacote de modelos 3D do KiCad 7: 5,7 GB instalados, sendo 4,5 GB em STEP e 1,3 GB em WRL, com 6.625 modelos de cada (lido aqui no conteúdo do .deb).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Conferir que os footprints apontam pro .wrl; a exportação STEP da placa precisa dos .step das peças usadas.

#### 512. tio ou picocom como monitor serial
**Categoria:** memória · **Componente:** monitor serial (ESP32 e Arduino) · **Esforço:** baixo · **Risco:** baixo

Usar tio ou picocom pra ler a serial do ESP32 e do Arduino, em vez do monitor do Arduino IDE ou do pio device monitor.

**Ganho:** Lendo 100 linhas por segundo numa porta serial virtual: picocom com 0,24 MB e tio com 0,31 MB de PSS, de 1 a 2 ticks de CPU em 8 s; o miniterm do pyserial, base do monitor do PlatformIO, usou 11 MB e 8 ticks (mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O tio reconecta sozinho quando a placa reinicia depois de gravar.

#### 513. Converter documentos em lote numa chamada só do soffice
**Categoria:** desempenho · **Componente:** LibreOffice (headless) · **Esforço:** baixo · **Risco:** baixo

Nos scripts que geram PDF de relatórios, passar todos os arquivos numa só chamada (soffice --headless --convert-to pdf *.docx) em vez de um soffice por arquivo; pra arquivos que chegam aos poucos, usar o unoserver só enquanto precisa.

**Ganho:** 20 arquivos .docx pra PDF: 15,6 s chamando o soffice uma vez por arquivo contra 1,7 s com os 20 numa chamada; o unoserver ligado fez em 3,8 s, mas segura 201 MB de PSS parado (mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Cada soffice novo gasta perto de 0,8 s só pra subir.

#### 514. sdcv pra consulta rápida, GoldenDict-ng só quando precisa
**Categoria:** memória · **Componente:** dicionários offline · **Esforço:** baixo · **Risco:** baixo

Consultar palavra no terminal com sdcv (ou por um atalho que abre o resultado numa notificação) e abrir o GoldenDict-ng só pra leitura longa.

**Ganho:** Aberto e parado, o GoldenDict-ng ocupou 263 MB de PSS por causa do Qt WebEngine e o GoldenDict 1.5 ocupou 127 MB; o sdcv não fica na memória e responde em 2 ms (mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** A conta do GoldenDict-ng não pegou todos os processos do WebEngine, então o real é maior.

#### 515. Obsidian no lugar do Logseq pras anotações
**Categoria:** desempenho · **Componente:** Obsidian / Logseq · **Esforço:** baixo · **Risco:** baixo

Oferecer o Obsidian como app de notas em Markdown e não o Logseq.

**Ganho:** Cofre de 10 mil notas no Ubuntu com Wayland e 4 vCPU: o Obsidian abriu a janela em 2,64 s e terminou de indexar em 4,32 s, o Logseq levou 5,97 s pra abrir; RAM quase igual, 424 contra 440 MB de PSS.

**Fonte:** [ComputingForGeeks: Obsidian, Logseq e Trilium](https://computingforgeeks.com/obsidian-vs-logseq-vs-trilium/)

**Nota:** Os dois são Electron; a nota em Markdown puro também abre no Helix e no Zed.

#### 516. fcitx5 no lugar do ibus pro japonês, russo pelo layout do niri
**Categoria:** memória · **Componente:** método de entrada · **Esforço:** baixo · **Risco:** baixo

Usar fcitx5 com Mozc pra digitar japonês e trocar pro russo pelo layout xkb do niri (us,ru com uma tecla de troca), sem método de entrada pro russo.

**Ganho:** Parados e sem motor ativado: fcitx5 num processo só com 22 MB de PSS contra 35 MB do ibus em 7 processos (mediana de 3). O layout xkb do russo não ocupa memória nenhuma.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O Mozc sobe o próprio servidor quando é ativado, igual nos dois.

#### 517. mpd pra música local, com o cliente fechado
**Categoria:** memória · **Componente:** mpd · **Esforço:** baixo · **Risco:** baixo

Tocar a música local pelo mpd e abrir o cliente (o rmpc da lista ou o ncmpcpp) só pra escolher, deixando o mpd tocando sozinho.

**Ganho:** mpd tocando com biblioteca de 2.000 faixas: 26,7 MB de PSS; o ncmpcpp aberto soma 25 MB; o Strawberry vazio, sem biblioteca carregada, ficou em 119 MB (mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O Strawberry foi medido sem coleção, então com biblioteca ele gasta mais.

#### 518. Alocador de swap novo do 6.14 pro zram
**Categoria:** memória · **Componente:** kernel (swap e zram) · **Esforço:** baixo · **Risco:** baixo

Garantir kernel 6.14 ou mais novo, que reescreveu o travamento do alocador de swap e tirou a trava global do swap cgroup.

**Ganho:** Com swap em zram, o tempo de compilar o kernel caiu 35%; sem a trava global do swap cgroup, a compilação no tmpfs ficou 10% mais rápida (resumo de MM do 6.14).

**Fonte:** [Phoronix: MM do Linux 6.14](https://www.phoronix.com/news/Linux-6.14-MM)

**Nota:** Vem de graça a partir do 6.14. Medido em compilação com muita pressão de memória, não em jogo; hardware não informado.

#### 519. zsmalloc com menos disputa de trava no 7.3
**Categoria:** memória · **Componente:** kernel (zsmalloc, base do zram) · **Esforço:** baixo · **Risco:** baixo

Usar kernel 7.3 ou mais novo, que reduziu a disputa de trava no zs_free, o caminho de liberar páginas do zram.

**Ganho:** Wenchao Hao (Xiaomi): até 1,4 vez mais rápido num Intel de 20 núcleos e 1,83 vez num Raspberry Pi 4B, com processos mandando 256 MB cada pro zram e desmapeando ao mesmo tempo.

**Fonte:** [Phoronix: MM do Linux 7.3](https://www.phoronix.com/news/Linux-7.3-MM)

**Nota:** Ajuda na hora de fechar um jogo grande que tinha páginas no zram; o teste é sintético.

#### 520. MGLRU-FG: promover página quente na hora do acesso
**Categoria:** memória · **Componente:** kernel (MGLRU) · **Esforço:** médio · **Risco:** alto

Testar num kernel de teste a série MGLRU-FG do Kairui Song, que conta acessos por folio e promove a página quente antes do reclaim.

**Ganho:** Segundo o autor: de 10 a 40% melhor em vários testes, 76% em Chromium e Node.js com swap em zram, MongoDB 13,5% mais rápido e FIO até 11%.

**Fonte:** [Phoronix: MGLRU-FG](https://www.phoronix.com/news/Linux-MGLRU-FG-Patches)

**Nota:** É RFC v3, mexe no LRU inteiro e ainda tem excesso de reclaim de memória anônima. Não vai pro kernel padrão do Nula antes de entrar no oficial.

#### 521. ext4 com folios grandes (6.16)
**Categoria:** desempenho · **Componente:** kernel (ext4) · **Esforço:** baixo · **Risco:** baixo

Usar kernel 6.16 ou mais novo nas partições ext4, que passaram a usar folios grandes em arquivos comuns.

**Ganho:** Robô de testes da Intel: 37,7% a mais no FS-Mark; Ted Ts'o fala em mais de 37% em E/S sequencial grande.

**Fonte:** [Phoronix: ext4 no Linux 6.16](https://www.phoronix.com/news/Linux-6.16-EXT4-Performance)

**Nota:** Só pra partições ext4; vem de graça. O hardware do teste não foi informado.

#### 522. Btrfs 6.16: buffers de extent em xarray
**Categoria:** desempenho · **Componente:** kernel (Btrfs) · **Esforço:** baixo · **Risco:** baixo

Usar kernel 6.16 ou mais novo nas partições Btrfs, que trocou a estrutura dos buffers de extent e acelerou o commit de transação.

**Ganho:** Teste de escrita pesada em metadados: 50% mais vazão e 33% menos tempo; outra mudança corta de 3 a 5% do tempo de commit.

**Fonte:** [Phoronix: Btrfs no Linux 6.16](https://www.phoronix.com/news/Linux-6.16-Btrfs-Performance)

**Nota:** Ajuda snapshot, instalação de pacote e prefixo do Wine, que mexem muito em metadados; vem de graça.

#### 523. Fatia curta pro jogo e kernel 7.3 com flatten the pick
**Categoria:** jogo · **Componente:** kernel EEVDF + nula-gamer · **Esforço:** médio · **Risco:** médio

No kernel 7.3 ou mais novo (cgroup_mode concur por padrão), o nula-gamer dá ao jogo uma fatia curta com sched_setattr (campo sched_runtime) ou baixa o base_slice_ns no modo jogo, e põe o jogo e os serviços de fundo em cgroups separados.

**Ganho:** Teste do Peter Zijlstra num i7-2600K com RX 580, Shadows: Awakens no GE-Proton e 8 cargas de fundo: com a fatia 10 vezes menor, FPS mínimo de 3,8 para 20,6, média de 48 para 57,2 e frametime médio de 34,5 para 19,5 ms (máximo de 107,4 para 37,2 ms).

**Fonte:** [Phoronix: flatten the pick](https://www.phoronix.com/news/Linux-Flatten-The-Pick); [Phoronix: escalonador do Linux 7.3](https://www.phoronix.com/news/Linux-7.3-Scheduler)

**Nota:** Mesma GPU do alvo, CPU mais fraca. A tabela do Phoronix não rotula as colunas; a leitura é que a da direita é a fatia curta. O runit não cria cgroups sozinho, então o nula-gamer teria que montar o cgroup2. Com o scx_lavd ligado essa parte do EEVDF não age: comparar os dois.

#### 524. Patches da Meta pro amd-pstate dar boost em núcleo que acabou de trabalhar
**Categoria:** energia · **Componente:** amd-pstate (EPP) · **Esforço:** médio · **Risco:** médio

Testar num kernel de teste os patches do David Vernet, que sobem o EPP por núcleo nas CPUs que estavam ocupadas há pouco, em vez do EPP fixo.

**Ganho:** Na versão de julho de 2026: até 31% a mais no 1% low de FPS contra o EPP padrão do amd-pstate, no Steam Deck (Zen 2, como o 4600G) e em outros AMD.

**Fonte:** [Phoronix: boost em CPUs ocupadas há pouco](https://www.phoronix.com/news/Boost-Recently-Busy-CPUs)

**Nota:** Ainda em revisão; a nova versão virou um governador dinâmico de EPP e pode brigar com o nula-gamer, que já troca o EPP. Testar com o nula-gamer só no modo eco.

#### 525. zstd do kernel sem inicialização dupla (7.4)
**Categoria:** kernel · **Componente:** kernel (zstd, crypto) · **Esforço:** baixo · **Risco:** baixo

Usar kernel 7.4, que tira a inicialização repetida dos streams do zstd.

**Ganho:** Teste de crypto_acomp com blocos de 4 KB: descompressão 13% mais rápida em máquina física e 35% dentro de VM; compressão melhora um dígito percentual.

**Fonte:** [Phoronix: zstd no Linux 7.4](https://www.phoronix.com/news/Zstd-Linux-7.4-Avoid-Redundant)

**Nota:** Ajuda Btrfs com zstd; não está claro se o zram passa por esse caminho.

#### 526. Patch do zstd do kernel que detecta BMI2 uma vez só
**Categoria:** kernel · **Componente:** kernel (zstd) · **Esforço:** médio · **Risco:** médio

Aplicar no kernel do Nula os 3 patches que guardam a detecção de BMI2 em vez de rodar CPUID a cada contexto de zstd, até entrarem no kernel oficial.

**Ganho:** Teste de crypto_acomp: 71% menos tempo de descompressão e 18% menos de compressão.

**Fonte:** [Phoronix: zstd do kernel e BMI2](https://www.phoronix.com/news/In-Kernel-Zstd-BMI2-Probing)

**Nota:** Afeta SquashFS (a ISO do Nula), EROFS, Btrfs e F2FS; o CPUID custa bem mais dentro de VM. Patch em revisão desde agosto de 2026.

#### 527. radeonsi com ACO, sem forçar o LLVM
**Categoria:** gráficos · **Componente:** Mesa radeonsi (RX 580 e Vega 7) · **Esforço:** baixo · **Risco:** baixo

Usar Mesa 25.0 ou mais novo, onde o radeonsi compila shaders com ACO nas GPUs anteriores ao RDNA, e tirar qualquer AMD_DEBUG=usellvm de perfis, scripts e lançadores.

**Ganho:** Marek Olšák cita compilação de shader 8 vezes mais rápida com NIR e ACO contra o LLVM, o que corta engasgo de compilação em jogo OpenGL. Numa RDNA4 de estação, 3 a 7% a mais em dois testes do SPECViewPerf.

**Fonte:** [Phoronix: ACO padrão antes do RDNA](https://www.phoronix.com/news/RadeonSI-ACO-Default-Pre-GFX10); [Phoronix: ACO padrão no Mesa 26.0](https://www.phoronix.com/news/RadeonSI-ACO-Default-Mesa-26.0); [Phoronix: radeonsi e ACO em estação](https://www.phoronix.com/news/RadeonSI-ACO-Workstation)

**Nota:** O número de FPS é de RDNA4; na RX 580 o ganho principal é tempo de compilação.

#### 528. _FORTIFY_SOURCE=3 nas flags do xbps-src
**Categoria:** segurança · **Componente:** xbps-src (CFLAGS padrão) · **Esforço:** baixo · **Risco:** baixo

Trocar -D_FORTIFY_SOURCE=2 por 3 no CFLAGS padrão do xbps-src (precisa GCC 12 ou mais novo e otimização ligada).

**Ganho:** Fedora 38: cobertura das checagens de estouro de buffer em média 2,4 vezes maior que no nível 2, às vezes mais da metade das chamadas fortificadas da glibc, e SPEC2000 e SPEC2017 sem diferença real de desempenho; testado em quase 10.000 pacotes. Medido aqui no SQLite: 498 ms com o nível 2 contra 506 ms com o 3, dentro do ruído.

**Fonte:** [Fedora: FORTIFY_SOURCE=3](https://www.fedoraproject.org/wiki/Changes/Add_FORTIFY_SOURCE%3D3_to_distribution_build_flags); [Red Hat Developer: FORTIFY_SOURCE=3](https://developers.redhat.com/articles/2023/02/06/how-improve-application-security-using-fortifysource3); medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pode expor estouro que antes passava calado: rodar os testes dos pacotes depois de trocar.

#### 529. uutils também em cut, uniq, head, tail e cat
**Categoria:** ferramentas · **Componente:** uutils contra GNU coreutils · **Esforço:** baixo · **Risco:** baixo

Na base do Nula, pegar do uutils também o cut, o uniq, o head, o tail e o cat, que medem bem mais rápido que os do GNU com arquivo grande.

**Ganho:** CSV de 127 MB com a saída num pipe, mediana de 7: cut 425 contra 243 ms, uniq -c 600 contra 196 ms, head de 2 milhões de linhas 129 contra 62 ms, tail 79 contra 28 ms e cat 78 contra 27 ms. Em pt_BR.UTF-8 o uniq deu 400 contra 211 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido com o perfil release padrão do cargo; com o perfil Nula deve ficar igual ou melhor. Com arquivo pequeno o tempo é o de abrir o processo, onde o GNU ganha (ver o não vale dos comandos em laço).

#### 530. ffmpeg do Nula só com as bibliotecas que o sistema usa
**Categoria:** desempenho · **Componente:** ffmpeg (libav*) · **Esforço:** médio · **Risco:** médio

Compilar o ffmpeg com --disable-autodetect e ligar só o que o Nula usa (VA-API, dav1d, opus, vorbis, x264, x265, libass), em vez das dezenas de bibliotecas opcionais da build de distribuição.

**Ganho:** ffmpeg -version: 33,9 ms no ffmpeg do Ubuntu, que carrega 215 bibliotecas, contra 8,1 ms num ffmpeg autocontido com 9 (4,2 vezes); gerar 1 quadro: 34,2 contra 9,5 ms (mediana de 30). Pico de RAM igual (47 MB).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Gerador de miniatura e script chamam o ffmpeg uma vez por arquivo, e o mpv e o navegador carregam as mesmas libav*. Os dois ffmpeg são de versões diferentes (6.1 e 9.0).

#### 531. glibc.malloc.hugetlb=1 no ambiente do nula-build
**Categoria:** desempenho · **Componente:** glibc 2.39 (GLIBC_TUNABLES) + THP madvise · **Esforço:** baixo · **Risco:** baixo

Exportar GLIBC_TUNABLES=glibc.malloc.hugetlb=1 no ambiente do nula-build, pra o malloc pedir páginas grandes (madvise) nos compiladores e linkers; o Nula já usa THP em madvise.

**Ganho:** clang++ -O2 num .cpp com STL pesada: 4,85 s no padrão contra 4,59 s com hugetlb=1 (5,4% menos; mediana de 9; numa primeira rodada de 5 deu 2,7% menos). Pico de RAM 227 contra 229 MB, e as chamadas brk caíram de 769 pra 84.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só vale com THP em madvise ou always. Nos jogos e no desktop não foi medido; pra reconstruir o sistema inteiro, 3% a 5% é bastante tempo.

#### 532. sha256sum e sha1sum usando o SHA-NI do Zen 2
**Categoria:** desempenho · **Componente:** coreutils (sha*sum) + libcrypto · **Esforço:** baixo · **Risco:** baixo

Compilar o coreutils do Nula com --with-openssl (ou usar o sha256sum do uutils, que também detecta) e conferir com OPENSSL_ia32cap que o caminho com SHA-NI está ativo; o Ryzen 5 4600G tem a extensão.

**Ganho:** sha256sum de 127 MB: 81 ms com SHA-NI contra 256 ms com a extensão desligada (3,2 vezes); sha1sum: 75 contra 128 ms (mediana de 7). O sha256sum do uutils deu 84 ms, ou seja, também usa.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O xbps e os scripts conferem SHA-256 de cada pacote baixado. Sem libcrypto o coreutils usa o código C genérico, que é o caso lento.

#### 533. locale-archive só com pt_BR e en_US
**Categoria:** armazenamento · **Componente:** glibc-locales (/etc/default/libc-locales) · **Esforço:** baixo · **Risco:** baixo

Deixar descomentados só pt_BR.UTF-8 e en_US.UTF-8; o C.UTF-8 já vem embutido na glibc 2.35 ou mais nova.

**Ganho:** Gerar os 327 locales UTF-8 deu um locale-archive de 199 MB (e levou 446 s); só pt_BR e en_US deram 2,9 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O padrão do Void já gera poucos; o item é não deixar instalador ou script gerar todos, e o ganho de tempo vale em cada atualização da glibc.

#### 534. Sistema instalado sem pacotes -devel
**Categoria:** armazenamento · **Componente:** xbps (pacotes -devel) · **Esforço:** baixo · **Risco:** baixo

Não instalar nenhum -devel no sistema do dia a dia: tudo que compila roda no contêiner do nula-build, e o nula-tune avisa quando aparece -devel instalado sem uso.

**Ganho:** Neste Ubuntu de desenvolvimento, 61 pacotes -dev somam 212,7 MB instalados: /usr/include sozinho tem 52 MB, as bibliotecas estáticas .a outros 50 MB e o libpython3.12.a com a versão -pic mais 28 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O Void já separa os -devel; o trabalho é não puxá-los como dependência de ferramenta de usuário.

#### 535. Suíte de testes do Python num subpacote
**Categoria:** armazenamento · **Componente:** python3 (Lib/test) · **Esforço:** baixo · **Risco:** baixo

No pacote python3 do Nula, separar /usr/lib/python3.x/test num subpacote python3-tests (como o Ubuntu faz) ou pôr noextract nele.

**Ganho:** A suíte de testes do CPython 3.12 ocupa 27,7 MB instalada (pacote libpython3.12-testsuite do Ubuntu), quase o tamanho do resto da biblioteca padrão, que dá 28 MB sem os testes e sem os arquivos de desenvolvimento.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Conferir o que o pacote do Void traz hoje. Deixar test.support e test.libregrtest (1,4 MB), que alguns pacotes importam.

#### 536. overflow-checks no release dos programas que leem dado de fora
**Categoria:** compilador · **Componente:** perfil Rust do Nula (overflow-checks) · **Esforço:** baixo · **Risco:** baixo

Ligar overflow-checks = true no perfil release dos crates do Nula que fazem parsing, rede ou leem pacote (xbps, nula-*), não só no debug.

**Ganho:** ripgrep: 68,0 contra 67,6 ms, 381 contra 382 ms e 49 contra 47 ms em três buscas (mediana de 9); jaq num JSON de 63 MB: 2,40 contra 2,43 s (1% mais lento). Binário 1,2% a 1,3% maior.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com panic=abort, um estouro vira aborto em vez de conta errada silenciosa. Onde o estouro é desejado, o código usa wrapping_* de propósito.

#### 537. SymEngine no lugar do SymPy pra conta simbólica pesada
**Categoria:** ferramentas · **Componente:** SymPy contra SymEngine (python) · **Esforço:** baixo · **Risco:** baixo

Usar o symengine (mesma cara do SymPy, núcleo em C++) quando a conta simbólica é grande; o SymPy fica pra solve, simplify e o que o SymEngine não tem.

**Ganho:** Expandir (x+y+z+w+1)^12: 463 ms no SymPy contra 3 ms no SymEngine (150 vezes). Derivar o quadrado disso e expandir: SymPy passou de 120 s e 677 MB sem terminar; SymEngine levou 3,1 s com 70 MB. Importar: 359 contra 105 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O SymEngine não tem tudo do SymPy (solve e simplify são fracos); dá pra converter de um pro outro com sympify.

#### 538. OpenBLAS com 1 thread quando rodam vários processos
**Categoria:** desempenho · **Componente:** numpy, Octave e tudo que usa OpenBLAS · **Esforço:** baixo · **Risco:** baixo

Exportar OPENBLAS_NUM_THREADS=1 (e OMP_NUM_THREADS=1) quando vários scripts de conta rodam ao mesmo tempo, ou em laço paralelo com multiprocessing ou xargs -P.

**Ganho:** Quatro processos ao mesmo tempo fazendo conta de matriz: 21,6 s com 4 threads cada contra 0,6 s com 1 thread (35 vezes). Com um processo só, a matriz de 64x64 em laço também fica 13% mais rápida com 1 thread; só a matriz grande (2000x2000) ganha com 4 (73 contra 267 ms).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O padrão do OpenBLAS é usar todos os núcleos em cada processo, e vários processos brigam pela CPU. Deixar o padrão só pra script único com matriz grande.

#### 539. Espresso (pyeda) pra minimizar lógica booleana
**Categoria:** ferramentas · **Componente:** SymPy SOPform contra pyeda espresso · **Esforço:** baixo · **Risco:** baixo

Pra simplificar tabela verdade de circuito digital (o que o mapa de Karnaugh faz à mão), usar o espresso do pyeda no lugar do SOPform do SymPy.

**Ganho:** Função de 8 entradas com 110 mintermos e 20 don't care: 110 ms no SymPy contra 2,7 ms no espresso (40 vezes), com 45 contra 43 termos.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O SymPy acha o mínimo exato e o espresso é heurístico (dois termos a mais aqui). Pra conferir o exercício de Karnaugh, o SymPy ainda serve.

#### 540. Gráfico com muitos pontos em PNG, não SVG nem PDF
**Categoria:** desktop · **Componente:** matplotlib · **Esforço:** baixo · **Risco:** baixo

Salvar em PNG o gráfico de dispersão ou de sinal com dezenas de milhares de pontos, ou usar rasterized=True só na série grande e manter eixos e texto em vetor.

**Ganho:** 200 mil pontos: SVG em 2.257 ms e 20,8 MB, PDF em 2.052 ms e 3 MB, PNG de 100 dpi em 97 ms e 38 KB (23 vezes mais rápido, 550 vezes menor que o SVG). Com 300 dpi o PNG leva 264 ms e 159 KB. Gráfico de linha simples sai bem em SVG (23 ms, 16 KB).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Relatório em PDF com SVG de 20 MB fica pesado de abrir e de mandar; o PNG de 150 dpi já fica nítido no papel.

#### 541. gnuplot pro gráfico rápido de conferir
**Categoria:** ferramentas · **Componente:** gnuplot contra matplotlib · **Esforço:** baixo · **Risco:** baixo

Pra olhar um dado ou uma função na hora, usar o gnuplot; o matplotlib fica pro gráfico final do relatório.

**Ganho:** Plotar sin(x) em PNG: 30 ms e 19 MB no gnuplot contra 714 ms e 72 MB no matplotlib (24 vezes mais rápido, quase 4 vezes menos RAM).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Quase todo o tempo do matplotlib é importar a biblioteca; num notebook já aberto a diferença some.

#### 542. Verilator pra simulação longa de Verilog
**Categoria:** ferramentas · **Componente:** Icarus Verilog contra Verilator · **Esforço:** médio · **Risco:** baixo

Usar o Icarus (iverilog) no dia a dia e o Verilator quando a simulação passa de uns 12 milhões de ciclos.

**Ganho:** Contador de 32 bits por 20 milhões de passos: 5.620 ms no iverilog contra 14 ms no Verilator. O Verilator gasta 3,45 s e 258 MB pra compilar (o iverilog, 10 ms), então empata por volta de 12 milhões de passos.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O Verilator não aceita tudo do Verilog de teste (atrasos #, parte do initial), então o testbench às vezes precisa mudar.

#### 543. Cabeçalho pré-compilado pro bits/stdc++.h
**Categoria:** compilador · **Componente:** g++ · **Esforço:** baixo · **Risco:** baixo

Pra treino de C++ que usa #include <bits/stdc++.h>, gerar uma vez o .gch do cabeçalho e incluir ele no lugar.

**Ganho:** Compilar um programa pequeno: 1.218 ms sem contra 265 ms com o cabeçalho pré-compilado (4,6 vezes), e 187 contra 133 MB de RAM.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O .gch ocupa 100 MB e precisa das mesmas opções de compilação (-O, -std) pra ser usado. Com -O2 o tempo é quase o mesmo do -O0 (1.157 ms), porque o custo é ler o cabeçalho.

#### 544. pdflatex -draftmode na primeira passada
**Categoria:** ferramentas · **Componente:** pdfTeX · **Esforço:** baixo · **Risco:** baixo

Quando o LaTeX precisa de duas passadas (sumário, referências), rodar a primeira com -draftmode, que não monta o PDF nem lê as imagens.

**Ganho:** Relatório de 22 páginas com 8 figuras: 1.397 ms com duas passadas normais contra 1.024 ms com a primeira em draftmode (27% menos).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** No latexmk dá pra configurar; o resultado final é o mesmo PDF.

#### 545. pdfLaTeX no lugar do LuaLaTeX quando não precisa de fonte do sistema
**Categoria:** ferramentas · **Componente:** pdfTeX contra LuaTeX · **Esforço:** baixo · **Risco:** baixo

Compilar com pdflatex o relatório que usa as fontes do próprio TeX; deixar o lualatex só pra quando precisa de fonte instalada no sistema ou de Lua.

**Ganho:** Mesmo relatório de 22 páginas, duas passadas: 1.380 ms e 39 MB no pdflatex contra 2.721 ms e 137 MB no lualatex (2 vezes mais rápido, 3,5 vezes menos RAM).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pra português o pdflatex precisa de \usepackage[T1]{fontenc} e babel; o Typst (item 32) é ainda mais rápido quando não precisa ser LaTeX.

#### 546. TeX Live só com as coleções usadas, não o pacote completo
**Categoria:** armazenamento · **Componente:** TeX Live · **Esforço:** baixo · **Risco:** baixo

Instalar o TeX Live básico mais as coleções que o relatório usa (latex-extra, pictures, português, fontes recomendadas) em vez do texlive-full.

**Ganho:** Aqui, base, latex-recommended, latex-extra, luatex, pictures, fontes e português ocupam 331 MB; o texlive-full do Ubuntu soma 6,5 GB instalado (20 vezes mais).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Quando faltar um pacote, o erro diz o .sty, e o tlmgr ou o xbps acha a coleção dele.

#### 547. numpy no lugar do Octave pra conta de matriz
**Categoria:** desempenho · **Componente:** GNU Octave contra numpy · **Esforço:** médio · **Risco:** baixo

Pra exercício de álgebra linear ou sinais, usar numpy (e scipy) quando não é obrigatório entregar em Octave/MATLAB.

**Ganho:** Inverter matriz aleatória de 1500x1500, contando a partida: 2.084 ms e 93 MB no Octave contra 1.074 ms e 107 MB no numpy (quase 2 vezes).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** A diferença vem do BLAS que cada um usa; com o mesmo OpenBLAS ligado no Octave ela cai. Se a disciplina pede .m, fica o Octave.

#### 548. Rodar notebook em lote como script, não com nbconvert --execute
**Categoria:** ferramentas · **Componente:** Jupyter nbconvert · **Esforço:** baixo · **Risco:** baixo

Pra rodar um notebook de ponta a ponta sem abrir (gerar resultados, refazer gráficos), exportar uma vez com nbconvert --to script e rodar o .py.

**Ganho:** Notebook pequeno com numpy: 3.160 ms e 80 MB com nbconvert --execute contra 90 ms e 24 MB rodando o .py (35 vezes).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O --execute sobe um kernel inteiro. Quando a saída precisa ficar gravada no notebook, ele ainda é o caminho.

### Ganhos pequenos (549 em diante)

#### 549. journal_size_limit pra o arquivo -wal não ficar enorme
**Categoria:** armazenamento · **Componente:** SQLite (PRAGMA journal_size_limit) · **Esforço:** baixo · **Risco:** baixo

Junto com o WAL, pôr PRAGMA journal_size_limit=67108864 (64 MB) nos bancos que recebem transações grandes.

**Ganho:** Depois de uma transação de 1,5 milhão de linhas num banco de 309 MB, o arquivo -wal ficou com 310 MB no padrão e encolheu pra 64 MB com o limite.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O tamanho em disco é o mesmo em toda rodada; o ganho é espaço, não velocidade.

#### 550. npm ci sem audit e fund quando tiver que usar npm
**Categoria:** ferramentas · **Componente:** npm · **Esforço:** baixo · **Risco:** baixo

Quando um projeto exigir npm, rodar npm ci --no-audit --no-fund --prefer-offline, ou pôr audit=false e fund=false no .npmrc.

**Ganho:** 84 pacotes com cache quente: 649 ms contra 577 ms (11% menos; mediana de 5), sem a consulta ao registro só pra auditoria.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Rodar npm audit à parte de vez em quando; o pnpm, que está na lista, continua sendo a escolha principal.

#### 551. avifenc com -j all
**Categoria:** desempenho · **Componente:** libavif (avifenc) · **Esforço:** baixo · **Risco:** baixo

Ao gerar AVIF, passar -j all; nas versões em que o padrão é uma thread, o avifenc usa um núcleo só.

**Ganho:** Foto 3000x2000 em speed 6: 1,29 s com -j 1 contra 0,59 s com -j all (2,2 vezes em 4 núcleos; mediana de 3), com o mesmo arquivo de 141 KB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Versões novas do libavif podem já usar todas as threads; conferir em avifenc --help.

#### 552. ImageMagick com -limit memory quando há jogo aberto
**Categoria:** memória · **Componente:** ImageMagick (-limit) · **Esforço:** baixo · **Risco:** baixo

Em lotes que rodam com jogo ou VM aberta, passar -limit memory 64MiB -limit map 128MiB, pra que o ImageMagick use cache em disco em vez de RAM.

**Ganho:** Reduzir uma foto 6000x4000 pela metade: pico de 339 MB no padrão contra 152 MB com os limites, e tempo de 0,43 para 0,56 s (mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Fica uns 30% mais lento. O cache vai pro diretório temporário; com /tmp em tmpfs, apontar MAGICK_TEMPORARY_PATH pra uma pasta no disco.

#### 553. Dicionário do zstd pra guardar muitos registros pequenos
**Categoria:** armazenamento · **Componente:** zstd (--train e -D) · **Esforço:** médio · **Risco:** médio

Nas ferramentas do Nula que guardam muitos JSON pequenos comprimidos um a um (cache, estado, histórico de partidas), treinar um dicionário com zstd --train e usar -D.

**Ganho:** 2.000 JSON de cerca de 270 bytes, com dicionário de 32 KB treinado em outros 2.000: 399 KB com zstd -3 sem dicionário contra 133 KB com ele (67% menos). Descomprimir um levou 1,4 contra 1,3 ms (mediana de 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Vale pra registros dentro de um banco ou arquivo único; arquivo solto de 300 bytes ocupa um bloco do sistema de arquivos de qualquer jeito. Perder o dicionário é perder os dados.

#### 554. scrcpy sem janela quando só grava ou só controla
**Categoria:** desempenho · **Componente:** scrcpy (espelhar o celular) · **Esforço:** baixo · **Risco:** baixo

Pra gravar a tela do celular, usar scrcpy --no-playback --record arquivo.mkv; pra usar só teclado e mouse do PC no celular, usar --no-video ou o modo --otg.

**Ganho:** Sem exibir o vídeo o PC não decodifica nada, o que poupa os 16,4% de um núcleo medidos na decodificação H.264 1080x2400 a 60 fps (mediana de 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O ganho vem da medição da decodificação, não de uma rodada do scrcpy com celular ligado.

#### 555. Perímetro clássico em peça sem parede fina
**Categoria:** desempenho · **Componente:** PrusaSlicer / OrcaSlicer · **Esforço:** baixo · **Risco:** baixo

Usar o gerador de perímetros clássico em peças grossas e simples e deixar o Arachne, que é o padrão, pras peças com paredes finas e texto pequeno.

**Ganho:** Peça de teste: 4,6 s com Arachne contra 3,9 s com o clássico, 15% a menos (mediana de 3); o G-code ficou 11,2 contra 12,4 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Ganho pequeno; o Arachne imprime melhor paredes finas, então não trocar no perfil padrão.

#### 556. Fatiador do pacote nativo, não AppImage
**Categoria:** desempenho · **Componente:** PrusaSlicer / OrcaSlicer / Cura · **Esforço:** médio · **Risco:** baixo

Empacotar o fatiador no xbps em vez de rodar o AppImage, que monta um squashfs comprimido por FUSE a cada abertura.

**Ganho:** Simulação aqui com os 127 MB de bibliotecas do PrusaSlicer dentro de um squashfs via squashfuse: partida a frio de 0,10 s no nativo contra 0,29 s com zstd e 0,41 s com gzip; a quente, 0,036 contra 0,043 s (mediana de 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido com --help, que só carrega as bibliotecas; a interface completa lê mais arquivos e a diferença cresce. O AppImage também não divide bibliotecas com os outros apps.

#### 557. PrusaSlicer como fatiador padrão
**Categoria:** desempenho · **Componente:** PrusaSlicer / OrcaSlicer / Cura · **Esforço:** baixo · **Risco:** baixo

Instalar o PrusaSlicer como fatiador padrão do Nula e deixar OrcaSlicer ou Cura pra perfis de impressora que só existem neles.

**Ganho:** Notebook antigo, média de 5: Benchy em 2,35 s no PrusaSlicer contra 6,31 s no OrcaSlicer e 3,09 s no Cura; peça com suportes em 2,75 s contra 22,5 s e 59,6 s.

**Fonte:** [3D Printing Space: comparação de fatiadores](https://3dprintingspace.com/t/has-anyone-compared-slicers-in-terms-of-efficiency-of-the-slice-step/7424?page=2)

**Nota:** Relatos de usuários com máquinas diferentes; outro viu o contrário numa peça (Orca 24 s, PrusaSlicer 88 s). Medir com as próprias peças.

#### 558. OpenSCAD novo com o motor Manifold
**Categoria:** desempenho · **Componente:** OpenSCAD · **Esforço:** baixo · **Risco:** baixo

Usar uma versão de desenvolvimento do OpenSCAD com o backend Manifold no lugar do CGAL da versão 2021 (opção Manifold nas preferências ou --backend=manifold).

**Ganho:** Modelo complexo de 840 mil faces: 12 min 25 s pra renderizar com CGAL contra 51 s com Manifold, que usa várias threads. Aqui, o OpenSCAD 2021 com CGAL levou 35 s numa peça simples de 62 mil faces.

**Fonte:** [Lista do OpenSCAD: tempo com Manifold](https://lists.openscad.org/empathy/thread/KSZLJ6YI75GVBRRY7YCAJZOMSU3WOFF4); medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Relato de um usuário; o CGAL ainda falhou com erro de malha no mesmo modelo.

#### 559. Terminal no lugar do Arduino IDE 2
**Categoria:** memória · **Componente:** Arduino IDE 2 / arduino-cli / PlatformIO Core · **Esforço:** médio · **Risco:** baixo

Compilar e gravar com arduino-cli ou PlatformIO Core no terminal, editando no Zed ou no Helix da lista, e deixar o Arduino IDE 2 de fora da instalação padrão.

**Ganho:** Um usuário viu o Arduino IDE 2 em 950 MB com um sketch aberto, chegando a 1,5 GB depois de dois dias. Aqui, compilar um sketch AVR com Wire, SPI e SoftwareSerial teve pico de 21 MB por processo e levou 1,1 s com 4 jobs.

**Fonte:** [Fórum Arduino: memória do IDE 2.1.1](https://forum.arduino.cc/t/memory-usage-ide-2-1-1-in-linux-solved/1166423); medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O número do IDE é relato de um usuário. A compilação aqui foi pelo avr-gcc com arduino-mk, que é o mesmo compilador que o arduino-cli chama.

#### 560. ccache no ESP-IDF
**Categoria:** desempenho · **Componente:** ESP-IDF · **Esforço:** baixo · **Risco:** baixo

Instalar o ccache e compilar com idf.py --ccache build (ou IDF_CCACHE_ENABLE=1), pra reaproveitar os objetos depois de fullclean, troca de branch ou de sdkconfig.

**Ganho:** Na medição do próprio ccache, um arquivo C leva 0,70 s sem cache e 0,005 s com o cache quente; a primeira passada custa 4% a mais. Num sketch AVR pequeno medido aqui não houve ganho (1,07 s sem contra 1,23 s com cache quente), então só compensa em projeto grande como o ESP-IDF.

**Fonte:** [ccache: desempenho](https://ccache.dev/performance.html); medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Diferente do ccache do nula-build da lista: este é pro projeto do usuário. O ganho no ESP-IDF não foi medido aqui.

#### 561. esptool a 921600 baud
**Categoria:** ferramentas · **Componente:** esptool / PlatformIO / ESP-IDF · **Esforço:** baixo · **Risco:** baixo

Gravar o ESP32 a 921600 baud (upload_speed = 921600 no PlatformIO, idf.py -b 921600 flash no ESP-IDF, Upload Speed 921600 no arduino-cli) e cair pra 460800 se a placa der erro.

**Ganho:** Log real no padrão de 115200: 357 KB (250 KB comprimidos) gravados em 22,0 s a 129,8 kbit/s efetivos. Outro log a 1500000: 279 KB (156 KB comprimidos) em 2,8 s. A documentação diz que a maioria das placas aceita 230400 e algumas 460800, 921600 ou 1500000.

**Fonte:** [Log do esptool (gist)](https://gist.github.com/cschneider/71cadfee1ff28e5858b13bd560f1f2b1); [Fórum Arduino: tempos de compilar e gravar](https://forum.arduino.cc/t/compilation-and-upload-speed-what-to-expect/1363459); [Espressif: opções do esptool](https://docs.espressif.com/projects/esptool/en/latest/esp32c6/esptool/basic-options.html)

**Nota:** Logs de placas e máquinas diferentes; o conversor USB da placa (CP2102, CH340) define o teto.

#### 562. Manter o cache de build e gravar sem recompilar
**Categoria:** desempenho · **Componente:** Arduino IDE / arduino-cli (ESP32) · **Esforço:** baixo · **Risco:** baixo

Não apagar ~/.cache/arduino e, no terminal, compilar uma vez com arduino-cli compile --build-path build e gravar com arduino-cli upload --input-dir build, porque o IDE recompila o sketch antes de toda gravação.

**Ganho:** Sketch simples pra ESP32 num MacBook Air: compilar do zero levou 45,4 s e com cache 30,9 s; só o núcleo do ESP32 foi de 14,8 s pra 0,1 s com o cache.

**Fonte:** [Fórum Arduino: tempos de compilar e gravar](https://forum.arduino.cc/t/compilation-and-upload-speed-what-to-expect/1363459)

**Nota:** Relato de um usuário em macOS; no Linux o tempo absoluto é menor, mas a proporção do cache se mantém.

#### 563. scrcpy pelo cabo USB, Wi-Fi só quando precisar
**Categoria:** desempenho · **Componente:** scrcpy / adb · **Esforço:** baixo · **Risco:** baixo

Espelhar o celular pelo cabo USB e deixar o adb tcpip (sem fio) pra quando o cabo não alcançar.

**Ganho:** Faixas de atraso de ponta a ponta pra esse tipo de ferramenta: de 20 a 60 ms no USB contra de 40 a 100 ms em Wi-Fi 5 GHz bom, e 100 ms ou mais em Wi-Fi fraco.

**Fonte:** [Tech Insider: scrcpy, Vysor e ApowerMirror](https://tech-insider.org/scrcpy-vs-vysor-vs-apowermirror-2026/)

**Nota:** São faixas de engenharia do artigo, não medição do scrcpy; o cabo também carrega o celular.

#### 564. Plugins do Obsidian com carregamento atrasado
**Categoria:** desempenho · **Componente:** Obsidian · **Esforço:** baixo · **Risco:** baixo

Instalar o Lazy Plugin Loader no Obsidian e atrasar os plugins que não precisam estar prontos na abertura.

**Ganho:** Cofre de 5 mil notas com uns 30 plugins: abrir até o Dataview pronto foi de 2,22 s pra 1,41 s (média de 20 aberturas); um usuário relatou de 1,8 s pra 0,3 s no desktop.

**Fonte:** [Fórum Obsidian: Lazy Plugin Loader](https://forum.obsidian.md/t/new-plugin-make-your-obsidian-start-up-super-fast/87627)

**Nota:** A medição de 20 aberturas é do autor do plugin.

#### 565. gerbv pra conferir os Gerbers antes de mandar
**Categoria:** memória · **Componente:** gerbv / gerbview do KiCad · **Esforço:** baixo · **Risco:** baixo

Abrir os Gerbers e a furação no gerbv pra conferir o pedido da JLCPCB, sem subir o gerbview do KiCad.

**Ganho:** Os mesmos 12 arquivos da placa de demonstração: gerbv com 60 MB de PSS contra 79 MB do gerbview (mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Ganho pequeno, só vale se o KiCad não estiver aberto.

#### 566. Dicionários StarDict em .dict.dz
**Categoria:** armazenamento · **Componente:** dicionários offline (sdcv, GoldenDict) · **Esforço:** baixo · **Risco:** baixo

Guardar os dicionários de russo e japonês em formato StarDict com o .dict comprimido pelo dictzip, que sdcv e GoldenDict leem direto.

**Ganho:** Dicionário de 200 mil verbetes: 80 MB em .dict contra 22 MB em .dict.dz, 72% menor; a consulta no sdcv levou 2 ms a quente nos dois e 9 contra 12 ms a frio (mediana de 5 a 20).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Texto de teste repetitivo comprime mais que um dicionário real; espere algo como a metade ou um terço do tamanho.

#### 567. Vesktop ou Legcord no lugar do Discord oficial
**Categoria:** memória · **Componente:** Discord · **Esforço:** baixo · **Risco:** médio

Pra quem deixa o Discord aberto o dia todo, usar o Vesktop ou o Legcord, que carregam a versão web com menos coisa em volta.

**Ganho:** Teste de um autor depois de 20 min parado: Discord oficial com uns 400 MB, Vesktop 159 MB e Legcord 120 MB. Em chamada de voz foram 480, 530 e 400 MB; compartilhando tela, 530, 750 e 500 MB.

**Fonte:** [tech2geek: clientes leves do Discord](https://www.tech2geek.net/discord-is-a-resource-hog-these-4-lightweight-clients-use-up-to-160x-less-ram/)

**Nota:** Medição de um só autor. O Vesktop gasta mais que o oficial em chamada e compartilhamento, e cliente não oficial vai contra os termos do Discord.

#### 568. Kernel 7.3 LTS como base, saindo do 6.6 ou 6.12
**Categoria:** kernel · **Componente:** kernel do Nula · **Esforço:** baixo · **Risco:** médio

Basear o kernel do Nula na série 7.3, que deve ser a LTS de 2026, em vez de um LTS antigo. Vários itens desta leva só existem a partir do 6.14, do 7.0 ou do 7.3.

**Ganho:** Phoronix: o Linux 7.1 ficou 13% mais rápido que o 6.6 LTS na média geométrica de dezenas de testes, num Threadripper 9980X (Zen 5) com 128 GB.

**Fonte:** [Phoronix: Linux 6.6 contra 7.1](https://www.phoronix.com/review/linux-66-linux-71); [Phoronix: E/S do kernel em 2026 (7.3 como LTS)](https://www.phoronix.com/review/linux-io-2026)

**Nota:** Medido numa estação de 64 núcleos, bem diferente do 4600G; no desktop o ganho deve ser menor. Se o Nula já está no 7.x, só conferir que não ficou preso num LTS velho.

#### 569. Tabela de swap (swap table) do 6.18
**Categoria:** memória · **Componente:** kernel (cache de swap) · **Esforço:** baixo · **Risco:** baixo

Usar kernel 6.18 ou mais novo, onde o cache de swap passou a usar a tabela de swap no lugar das buscas em XArray, com menos disputa de trava.

**Ganho:** Kairui Song mediu de 5 a 20% a mais de vazão, requisições por segundo ou tempo de build em testes com swap (LWN).

**Fonte:** [LWN: introduzindo a tabela de swap](https://lwn.net/SubscriberLink/1056405/e728d95dd16f5e1b/)

**Nota:** O artigo não diz o hardware nem se o teste usou zram. A segunda fase estava prevista para o 7.0.

#### 570. Swapin unificado do 7.0
**Categoria:** memória · **Componente:** kernel (swap e zram) · **Esforço:** baixo · **Risco:** baixo

Usar kernel 7.0 ou mais novo, que juntou os caminhos de leitura do swap e apagou o código antigo.

**Ganho:** Resumo de MM do 7.0: 20% mais rápido num teste de Redis com swap.

**Fonte:** [Phoronix: MM do Linux 7.0](https://www.phoronix.com/news/Linux-7.0-MM)

**Nota:** Vem de graça; o teste é de servidor de banco em memória, não de jogo, e o artigo não diz o hardware.

#### 571. swap_map estático removido no 7.1
**Categoria:** memória · **Componente:** kernel (metadados de swap) · **Esforço:** baixo · **Risco:** baixo

Usar kernel 7.1 ou mais novo, que guarda as contagens de swap na tabela de swap e tirou o swap_map estático.

**Ganho:** Cerca de 30% menos memória gasta com metadados estáticos de swap, com leve ganho de desempenho.

**Fonte:** [Phoronix: MM do Linux 7.1](https://www.phoronix.com/news/Linux-7.1-MM)

**Nota:** Num zram de 8 GB isso dá poucos MB; o ganho é pequeno, mas é de graça.

#### 572. mTHP de 64 KB na memória anônima, com zram
**Categoria:** memória · **Componente:** kernel (THP de vários tamanhos) · **Esforço:** baixo · **Risco:** médio

No kernel 6.18 ou mais novo, testar madvise (ou always) em /sys/kernel/mm/transparent_hugepage/hugepages-64kB/enabled, já que o 6.18 mudou a varredura de clusters de swap pensando em folios grandes no zram.

**Ganho:** Teste da Tencent no 6.18 (build com 96 jobs, 10 GB de zram e mTHP de 64 KB ligado): tempo de sistema quase pela metade e menos falha de swap. No anúncio do mTHP, um Kunpeng 920 (ARM) ganhou de 0,6 a 5,6% no Unixbench com folios de 64 KB.

**Fonte:** [Phoronix: MM do Linux 6.18](https://www.phoronix.com/news/Linux-6.18-MM); [LKML: mTHP para memória anônima](https://lkml.iu.edu/hypermail/linux/kernel/2312.0/05053.html)

**Nota:** Números de servidor e de ARM. Folio maior pode gastar mais RAM por fragmentação interna: medir RSS e FPS antes de deixar ligado.

#### 573. zram com leitura e escrita separadas (patches de outubro de 2026)
**Categoria:** memória · **Componente:** kernel (zram, zcomp) · **Esforço:** baixo · **Risco:** médio

Acompanhar o rework do zcomp do Sergey Senozhatsky, que separa os contextos de compressão de leitura e escrita, e pegar quando entrar no kernel oficial.

**Ganho:** Economia de dezenas a centenas de KB por CPU (o 4600G tem 12 threads). No zswap, a mesma ideia cortou a pior leitura de 22,3 ms para 0,97 ms com 1 vCPU e de 314 ms para 7 ms com 8 vCPUs.

**Fonte:** [Phoronix: zram reescrito](https://www.phoronix.com/news/Linux-ZRAM-Rework-Savings); [Phoronix: patches do zswap](https://www.phoronix.com/news/Linux-Better-Zswap-Performance)

**Nota:** Ainda patch em revisão. O número de latência é do zswap, não do zram; resolve inversão de prioridade quando uma leitura fica esperando uma escrita.

#### 574. Kcompressd: compressão do zram fora do kswapd
**Categoria:** memória · **Componente:** kernel (reclaim) · **Esforço:** médio · **Risco:** alto

Testar a série Kcompressd da MediaTek, que tira do kswapd o trabalho de comprimir páginas pro zram ou zswap durante o reclaim.

**Ganho:** MediaTek, em portáteis sob muita pressão de memória: mais de 260% de aumento nas páginas anônimas recuperadas por segundo e mais de 50% menos travadas de alocação.

**Fonte:** [Phoronix: Kcompressd](https://www.phoronix.com/news/Linux-Kcompressd-Memory)

**Nota:** Patch de abril de 2025 que não tinha entrado no kernel quando o artigo saiu; medido em ARM portátil.

#### 575. Cópias grandes sem encher o cache de página (RWF_DONTCACHE)
**Categoria:** desempenho · **Componente:** ferramentas Nula de backup e cópia (kernel 6.14+) · **Esforço:** médio · **Risco:** baixo

Nas ferramentas do Nula que leem ou gravam arquivos grandes uma vez só (backup, gravar ISO, mover pasta de jogo), usar preadv2 e pwritev2 com a flag RWF_DONTCACHE, pra não expulsar do cache o que o jogo e o desktop estão usando.

**Ganho:** Jens Axboe mediu cerca de 65% de ganho em leitura e em escrita, sem atividade do kswapd e com bem menos CPU. ext4, XFS e Btrfs têm suporte; sem suporte a chamada devolve EOPNOTSUPP.

**Fonte:** [LKML: E/S com buffer sem cache v7](https://lkml.iu.edu/hypermail/linux/kernel/2412.1/08850.html); [Phoronix: MM do Linux 6.14](https://www.phoronix.com/news/Linux-6.14-MM)

**Nota:** Medido numa máquina com cerca de 1 TB de RAM; com 16 GB o ganho principal é não derrubar o cache do jogo durante o backup.

#### 576. Sheaves no alocador de slab (7.4)
**Categoria:** desempenho · **Componente:** kernel (SLUB) · **Esforço:** baixo · **Risco:** baixo

Usar kernel 7.4, que deixa o barn guardar sheaf parcial e reabastecer sheaves a partir dele.

**Ganho:** 24% a mais de vazão no will-it-scale mmap1, no cache maple_node.

**Fonte:** [Phoronix: slab no Linux 7.4](https://www.phoronix.com/news/Linux-7.4-Slab-Updates)

**Nota:** Microbenchmark de mmap; em jogo o efeito deve ser pequeno. Hardware não informado.

#### 577. Hash de futex mais rápido (2026)
**Categoria:** desempenho · **Componente:** kernel (futex) · **Esforço:** baixo · **Risco:** baixo

Usar o kernel que trouxer o commit de junho de 2026 que tirou o ponteiro priv do bucket do hash de futex (deve ser o 7.2).

**Ganho:** perf bench futex hash: 18,3% a mais num Zen 3 de dois soquetes com 256 threads, 21,1% num EPYC Zen 4 e de 4,4 a 40,3% no conjunto.

**Fonte:** [LKML: tip locking/core, futex](https://lkml.rescloud.iu.edu/hypermail/linux/kernel/2606.1/10510.html)

**Nota:** Medido em servidor com muitas threads. Jogo pelo Wine sem NTSYNC usa muito futex, então pode ajudar um pouco.

#### 578. sched_ext prefere o irmão SMT ocioso (7.1)
**Categoria:** kernel · **Componente:** kernel (sched_ext) · **Esforço:** baixo · **Risco:** baixo

Usar kernel 7.1 ou mais novo com os escalonadores scx, que agora tentam o irmão SMT ocioso da CPU anterior antes de outras CPUs do mesmo cache L3.

**Ganho:** Andrea Righi (NVIDIA): de 2 a 3% a mais de vazão em carga presa na CPU, com tantas tarefas quanto núcleos SMT.

**Fonte:** [Phoronix: sched_ext e irmão SMT](https://www.phoronix.com/news/Linux-7.1-sched-ext-SMT-Sibling)

**Nota:** Vale pros scx que usam a seleção de CPU padrão; medido em máquinas grandes. O 4600G tem 6 núcleos com SMT.

#### 579. zstd 1.5.7 no sistema
**Categoria:** desempenho · **Componente:** libzstd (xbps, backup, logs) · **Esforço:** baixo · **Risco:** baixo

Garantir zstd 1.5.7 ou mais novo no repositório, já que xbps, backup e logs comprimidos usam a libzstd.

**Ganho:** Changelog do zstd 1.5.7: compressão até 30% mais rápida em dados pequenos e cerca de 5% mais rápida com dicionário nos níveis baixos, além de taxa um pouco melhor nos níveis 3 e 4.

**Fonte:** [CHANGELOG do zstd (fonte no NetBSD)](https://ftp.netbsd.org/pub/NetBSD/NetBSD-current/src/external/bsd/zstd/dist/CHANGELOG); [Phoronix: zstd 1.5.7 no Linux 6.15](https://www.phoronix.com/news/Zstd-1.5.7-In-Linux-6.15)

**Nota:** O kernel também foi pro 1.5.7 no 6.15, mas sem número publicado pro lado do kernel.

#### 580. LZ4 do kernel ressincronizado com o upstream
**Categoria:** kernel · **Componente:** kernel (lz4) · **Esforço:** médio · **Risco:** baixo

Pegar a ressincronização do LZ4 do kernel quando entrar no oficial, ou aplicar os patches no kernel do Nula.

**Ganho:** EROFS com LZ4: 11% mais vazão com clusters de 4 KB e até 14% mais leitura com 64 KB; até 21% em outros testes de LZ4 do kernel.

**Fonte:** [Phoronix: LZ4 do kernel](https://www.phoronix.com/news/Linux-LZ4-Clean-Resync)

**Nota:** O zram do Nula usa lz4 primeiro, mas o artigo não mediu zram. Patches de setembro de 2026.

#### 581. D7VK pros jogos Direct3D 7 e mais antigos
**Categoria:** jogo · **Componente:** D7VK (Wine e Proton) · **Esforço:** baixo · **Risco:** baixo

Empacotar o D7VK e usar nos jogos de Direct3D 3 a 7 com override de DLL no Wine, no lugar do WineD3D.

**Ganho:** D7VK 2.0: Half-Life de cerca de 19 para 59 FPS e Toy Story 2 de 10 para 40 FPS contra versões anteriores; Direct3D 7 ficou 53% mais rápido do 1.0 ao 1.12; o 2.1 corta pela metade o carregamento de alguns jogos.

**Fonte:** [Phoronix: D7VK 2.0](https://www.phoronix.com/news/D7VK-2.0-Released); [Phoronix: D7VK 1.12](https://www.phoronix.com/news/D7VK-1.12); [Phoronix: D7VK 2.1](https://www.phoronix.com/news/D7VK-2.1)

**Nota:** As comparações são entre versões do D7VK, não contra o WineD3D, e o hardware não foi informado.

#### 582. Kernel feito com Clang e kCFI
**Categoria:** segurança · **Componente:** kernel (CONFIG_CFI_CLANG) · **Esforço:** médio · **Risco:** médio

Fazer uma variante do kernel do Nula com Clang e CONFIG_CFI_CLANG, que checa o tipo de toda chamada indireta.

**Ganho:** Nathan Chancellor mediu o build do kernel 1,6% mais lento com kCFI (166,0 contra 168,7 s num EPYC 7513); o Android relata custo desprezível de tamanho e desempenho com CFI do Clang.

**Fonte:** [LKML: KCFI RFC v2](https://lkml.iu.edu/hypermail/linux/kernel/2205.2/03057.html); [Android: CFI no kernel](https://source.android.com/docs/security/test/kcfi)

**Nota:** Não achei medição pública de custo em tempo de execução no x86. O Zen 2 não tem IBT, então fica sem FineIBT, e módulos fora da árvore precisam do mesmo Clang.

#### 583. uutils nos comandos de texto de uso raro
**Categoria:** ferramentas · **Componente:** uutils contra GNU coreutils · **Esforço:** baixo · **Risco:** baixo

Pegar do uutils também tee, shuf, nl, fold, expand, tr, seq, tac, comm, sum e base32.

**Ganho:** Mesmo CSV, mediana de 7: tee 218 contra 88 ms, shuf 658 contra 286 ms, nl 626 contra 289 ms, expand 432 contra 148 ms, sum 190 contra 85 ms; tr, seq, tac, comm e base32 de 12 a 26% mais rápidos.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Comandos de uso raro: ganho real, pouco sentido no dia a dia. Continuar com o GNU no cp, paste, od, ls e join, que perderam.

#### 584. b2sum do uutils pra BLAKE2
**Categoria:** ferramentas · **Componente:** b2sum (uutils contra GNU coreutils) · **Esforço:** baixo · **Risco:** baixo

Quando precisar de BLAKE2 (formato que alguns projetos publicam), usar o b2sum do uutils.

**Ganho:** b2sum de 127 MB: 140 ms no GNU contra 118 ms no uutils (15% menos; mediana de 7).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pra checar integridade sem formato imposto, o b3sum da lista continua sendo o mais rápido.

#### 585. uutils em binários separados, não no multicall
**Categoria:** desempenho · **Componente:** uutils (empacotamento) · **Esforço:** baixo · **Risco:** baixo

Empacotar cada comando do uutils como binário próprio em vez de um coreutils multicall de 12,8 MB com links.

**Ganho:** basename /a/b/c: 1,49 ms no multicall contra 1,21 ms no binário separado (19% menos; mediana de 1.000). O GNU deu 0,79 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Mesmo separado e com LTO fat o uutils abre 0,4 ms mais devagar que o GNU, então os comandos chamados em laço ficam com o GNU (ver nao_m).

#### 586. Só hash GNU nas bibliotecas (--hash-style=gnu)
**Categoria:** compilador · **Componente:** ld, lld, mold e wild (--hash-style) · **Esforço:** baixo · **Risco:** baixo

Passar -Wl,--hash-style=gnu em todo link do nula-build (C e Rust) e checar com readelf -S que nenhuma .so sai só com .hash sysv nem com as duas.

**Ganho:** Programa com 40 bibliotecas e 12 mil símbolos resolvidos: 5,6 ms com hash GNU contra 24,7 ms com sysv (4,4 vezes; mediana de 300). O modo both deixa a .so 3,9% maior (549 contra 529 KB) sem ganho.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** No Ubuntu, 18 de 1.843 bibliotecas ainda levam a tabela sysv. O gcc do Void já deve usar gnu; o trabalho é conferir os pacotes com build próprio.

#### 587. --as-needed em todo link, com NEEDED sem uso barrado no build
**Categoria:** compilador · **Componente:** ld (--as-needed) + nula-build · **Esforço:** baixo · **Risco:** baixo

Deixar -Wl,--as-needed no LDFLAGS padrão e fazer o nula-build reprovar pacote com biblioteca no NEEDED que nenhum símbolo usa (ldd -u).

**Ganho:** Cada biblioteca a mais custa uns 18 µs por execução: programa vazio com 40 bibliotecas sem uso no NEEDED abriu em 1,54 ms contra 0,81 ms com --as-needed (mediana de 500).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pequeno por programa, mas soma em comando chamado em laço e em app com dezenas de dependências.

#### 588. /usr/share/i18n fora depois de gerar os locales
**Categoria:** armazenamento · **Componente:** glibc-locales (/usr/share/i18n) · **Esforço:** baixo · **Risco:** baixo

Pôr noextract=/usr/share/i18n/* no xbps.d (ou mover pra um subpacote), já que as fontes de locale só servem pro localedef.

**Ganho:** /usr/share/i18n ocupa 17 MB: 13 MB de fontes de locale e 3,4 MB de charmaps.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pra gerar outro locale depois, reinstalar o pacote. Conferir se o gancho do glibc-locales do Void não depende dos arquivos.

#### 589. gconv só com as conversões de uso comum
**Categoria:** armazenamento · **Componente:** glibc (iconv, módulos gconv) · **Esforço:** médio · **Risco:** médio

Manter em /usr/lib/gconv só UTF-16, UTF-32, UTF-7, UNICODE, ISO-8859-2 e 15, CP1252, IBM437, IBM850, LATIN-GREEK e a configuração; o resto vai pra um subpacote glibc-gconv-extra.

**Ganho:** 256 módulos ocupam 8,3 MB; os 10 de uso comum e a configuração somam 316 KB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Conversão de codificações asiáticas (Shift-JIS, GB18030, Big5) para de funcionar sem o subpacote; emuladores e legendas antigas podem precisar.

#### 590. Pacotes -devel do Nula sem .a, salvo os que o crt-static usa
**Categoria:** armazenamento · **Componente:** nula-build (empacotamento) · **Esforço:** baixo · **Risco:** baixo

Na regra de empacotamento, tirar as bibliotecas estáticas .a dos -devel, deixando só glibc, libgcc, libstdc++ e as que algum binário estático do Nula linka.

**Ganho:** 82 arquivos .a em /usr/lib/x86_64-linux-gnu somam 50 MB; os maiores são libcrypto.a (10 MB), libc.a (6,1 MB), libgio-2.0.a (4,8 MB) e libsqlite3.a (2,5 MB). O libpython3.12.a e o -pic.a somam mais 28 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Diminui o repositório, a ISO de desenvolvimento e o contêiner do nula-build.

#### 591. Só os terminfo dos terminais que o Nula usa
**Categoria:** armazenamento · **Componente:** ncurses (terminfo) · **Esforço:** baixo · **Risco:** baixo

Instalar por padrão só as entradas comuns (xterm, linux, vt100 e vt220, screen, tmux, foot, alacritty, kitty, st, rxvt, dumb, ansi) e deixar o resto num pacote ncurses-term opcional.

**Ganho:** /usr/share/terminfo com o ncurses-term: 7,4 MB em 1.830 arquivos; as entradas comuns somam 120 KB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** SSH a partir de terminal exótico mostra aviso de TERM desconhecido; instalar o ncurses-term resolve.

#### 592. zoneinfo sem a pasta right/
**Categoria:** armazenamento · **Componente:** tzdata (/usr/share/zoneinfo/right) · **Esforço:** baixo · **Risco:** baixo

Pôr noextract=/usr/share/zoneinfo/right/* no xbps.d.

**Ganho:** A pasta right/ (fusos com segundos bissextos, que quase nada usa) ocupa 1,9 MB dos 3,9 MB do tzdata.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só quem configura TZ=right/... sente falta.

#### 593. Manuais info fora do sistema instalado
**Categoria:** armazenamento · **Componente:** texinfo (/usr/share/info) · **Esforço:** baixo · **Risco:** baixo

Pôr noextract=/usr/share/info/* no xbps.d e manter as man pages.

**Ganho:** /usr/share/info ocupa 1,8 MB neste Ubuntu enxuto; num desktop com GTK, Emacs e ferramentas GNU passa disso.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O conteúdo do coreutils e do findutils também está nas man pages.

#### 594. -ftrivial-auto-var-init=zero no C e C++
**Categoria:** compilador · **Componente:** gcc e clang (CFLAGS do nula-build) · **Esforço:** baixo · **Risco:** baixo

Pôr -ftrivial-auto-var-init=zero no CFLAGS e CXXFLAGS padrão do nula-build, pra toda variável local sem valor inicial começar zerada.

**Ganho:** SQLite (400 mil INSERT e 200 mil SELECT em memória): 516 contra 508 ms (mediana de 7; numa segunda rodada de 15, 520 contra 480, dentro do ruído de 4%); libzstd comprimindo e descomprimindo 127 MB: 17,80 contra 17,68 s. Binário 0,3% a 0,6% maior.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Fecha a classe de bug de variável local lida sem inicializar (vazamento de dado da pilha) quase de graça; gcc 12 ou mais novo e clang 16 aceitam. Noutra medição pública, em arm64, o custo chegou a 70% no sjeng e de 0 a 20% no PostgreSQL; medir no 4600G antes de ligar no sistema todo.

#### 595. pidof no lugar de pgrep nos scripts
**Categoria:** desempenho · **Componente:** procps (pidof e pgrep) · **Esforço:** baixo · **Risco:** baixo

Nos scripts run e check do runit e nos ganchos do nula-gamer, usar pidof nome quando a busca é pelo nome exato do programa.

**Ganho:** Com 94 processos: pgrep -x bash 3,5 ms contra pidof bash 1,75 ms (2 vezes; mediana de 300).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** pidof não aceita regex nem filtro por usuário; pra isso continua o pgrep. Num desktop com 300 a 400 processos a diferença cresce.

#### 596. LS_COLORS e LESSOPEN prontos no perfil, sem subprocesso
**Categoria:** desempenho · **Componente:** bash (bashrc padrão) · **Esforço:** baixo · **Risco:** baixo

No bashrc padrão do Nula, ler LS_COLORS e LESSOPEN de um arquivo gerado na instalação em vez de rodar eval $(dircolors -b) e eval $(lesspipe) a cada shell.

**Ganho:** Abrir bash interativo: 8,1 ms com os dois eval contra 3,1 ms com as variáveis prontas (mediana de 100); só o lesspipe custa 3,3 ms e o dircolors 1,1 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Cada aba de terminal e cada bash -i paga isso. Regerar o arquivo num gancho do xbps quando dircolors ou lesspipe mudarem.

#### 597. less com -n no ambiente padrão
**Categoria:** desempenho · **Componente:** less (variável LESS) · **Esforço:** baixo · **Risco:** baixo

Pôr -n na variável LESS do perfil padrão do Nula (junto do -R), pra o less não contar linhas ao pular pro fim de arquivo grande.

**Ganho:** Abrir um CSV de 127 MB num terminal e apertar G: 427 ms no padrão contra 3 ms com -n (mediana de 5, less 590 num pty); o tempo do padrão cresce junto com o tamanho do arquivo.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Perde o número de linha no prompt e no comando =; a porcentagem continua, calculada por bytes.

#### 598. bc pra conta rápida no terminal
**Categoria:** ferramentas · **Componente:** bc contra qalc · **Esforço:** baixo · **Risco:** baixo

Pra conta de uma linha, usar bc (ou python -c); o qalc fica pra conversão de unidade e conta com unidade.

**Ganho:** 2^100: 3,1 ms no bc, 14 ms no python -c e 88 ms no qalc.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Diferença que só aparece em script que chama a conta em laço.

#### 599. Octave com -W e --norc em script
**Categoria:** ferramentas · **Componente:** GNU Octave · **Esforço:** baixo · **Risco:** baixo

Chamar octave -W --no-gui --norc em script e no Makefile.

**Ganho:** Partida de 70,5 contra 62,1 ms (12% menos).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só vale quando o Octave é chamado muitas vezes; o --norc ignora o ~/.octaverc.

#### 600. PNG de 150 dpi como padrão do matplotlib pra relatório
**Categoria:** desktop · **Componente:** matplotlib · **Esforço:** baixo · **Risco:** baixo

Pôr savefig.dpi: 150 no matplotlibrc em vez de salvar a 300 dpi.

**Ganho:** Gráfico de 200 mil pontos: 135 ms e 62 KB a 150 dpi contra 264 ms e 159 KB a 300 dpi.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pra pôster ou impressão grande, 300 dpi ainda vale.

## 601 a 700: criação, áudio e música, estudo e documentos, desktop Wayland e mídia

#### 601. ngspice com .options klu em circuito grande
**Categoria:** ferramentas · **Componente:** ngspice · **Esforço:** baixo · **Risco:** baixo

Pôr .options klu (ou set klu no .spiceinit) nas simulações de circuito grande, malha ou com muitos nós ligados entre si.

**Ganho:** Malha de 70 por 70 resistores com capacitores e diodos, transiente de 20 us: 165,8 s com o solucionador padrão contra 20,2 s com KLU (8,2 vezes). Numa escada RC simples de 2.000 estágios os dois empatam (1,25 s).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido no ngspice 42. Circuito de aula pequeno não muda nada; o ganho aparece quando a matriz enche.

#### 602. Clipe curto em MP4 ou WebM, não em GIF
**Categoria:** armazenamento · **Componente:** ffmpeg · **Esforço:** baixo · **Risco:** baixo

Gravar e mandar clipe curto de tela ou de jogo em MP4 (H.264) ou WebM (VP9); onde precisa de animação em página, usar vídeo em laço no lugar do GIF.

**Ganho:** 10 s de 640x360 a 20 quadros: GIF com paleta otimizada 4,7 MB, WebP animado 1,8 MB, MP4 x264 CRF 23 0,77 MB (6 vezes menor) e WebM VP9 0,68 MB (7 vezes menor).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Fonte de teste sintética, com muito movimento; em gravação de tela parada a diferença é parecida ou maior.

#### 603. gifsicle com perda quando tem que ser GIF
**Categoria:** armazenamento · **Componente:** gifsicle · **Esforço:** baixo · **Risco:** baixo

Quando o lugar só aceita GIF, passar gifsicle -O3 --lossy=80 depois de gerar.

**Ganho:** Mesmo clipe: 4,7 MB para 3,1 MB (35% menor) em 9,2 s.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Perde um pouco de nitidez; o MP4 ou WebM do item anterior continua bem menor.

#### 604. Programas Go do Nula com -ldflags "-s -w"
**Categoria:** armazenamento · **Componente:** Go · **Esforço:** baixo · **Risco:** baixo

Compilar os programas em Go empacotados no Nula com -trimpath -ldflags "-s -w".

**Ganho:** Programa com net/http e encoding/json: 8,58 MB contra 5,80 MB (32% menor); tempo de execução igual dentro do ruído.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Tira a tabela de símbolos e o DWARF: o pânico ainda mostra a pilha, mas o depurador não vê nomes. Guardar a versão com símbolos no pacote -dbg.

#### 605. SerialGC nas ferramentas Java pequenas
**Categoria:** memória · **Componente:** OpenJDK 21 · **Esforço:** baixo · **Risco:** baixo

Usar -XX:+UseSerialGC (via JAVA_TOOL_OPTIONS no lançador) em programa Java curto ou de pouca memória: Maven, simuladores de lógica como Digital e Logisim, utilitários de linha de comando.

**Ganho:** Programa que enche um HashMap de 200 mil itens: 134 ms e 77 MB com o G1 padrão contra 96 ms e 64 MB com SerialGC (28% mais rápido, 17% menos RAM). mvn -v: 244 contra 220 ms, 54 contra 49 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Servidor de Minecraft e IDEs continuam com G1 ou ZGC (item 373); SerialGC para tudo durante a coleta.

#### 606. gdu pra achar o que enche o disco
**Categoria:** ferramentas · **Componente:** gdu contra du · **Esforço:** baixo · **Risco:** baixo

Usar o gdu (Go, lê pastas em paralelo) no lugar de du -sh * e do ncdu pra ver onde foi o espaço.

**Ganho:** /usr com 291 mil arquivos, cache quente: du 464 ms, ncdu 507 ms, gdu 281 ms (1,65 vez mais rápido que o du) com 29 MB de RAM.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O dust deu tempo parecido (263 ms) mas usou 76 MB. Em NVMe com cache frio a leitura paralela do gdu tende a ganhar mais.

#### 607. ripunzip pra extrair zip grande
**Categoria:** ferramentas · **Componente:** ripunzip contra unzip · **Esforço:** baixo · **Risco:** médio

Extrair zip grande (mods, pacotes de jogo, projetos baixados) com ripunzip, que descompacta em paralelo.

**Ganho:** Zip de 33 MB com 6.131 arquivos: unzip 853 ms, bsdtar 685 ms, ripunzip 443 ms (1,9 vez mais rápido que o unzip).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Num zip sem a marca de UTF-8, o ripunzip estragou um nome com letras cirílicas que o unzip acertou. Zip feito no Windows com acento no nome pode sair errado: nesses, usar o bsdtar.

#### 608. NTSYNC no kernel pro Wine e o Proton
**Categoria:** jogos · **Componente:** kernel 6.14 ou mais novo, Wine 11 · **Esforço:** baixo · **Risco:** baixo

Garantir o módulo ntsync carregado (/dev/ntsync com acesso do usuário) no kernel do Nula, pra Wine 11 e Proton que já usam ele.

**Ganho:** Contra o Wine sem esync nem fsync, a média relatada foi de 50 a 150% mais FPS. Contra o fsync que o Proton já usa, num teste com Ryzen 5950X os dois trocaram pequenas vantagens, mas o carregamento do The Last of Us caiu de minutos pra segundos com NTSYNC.

**Fonte:** [It's FOSS: driver NTSYNC](https://itsfoss.com/news/linux-gaming-boost-driver/); [CachyOS: comparação NTsync e Fsync](https://discuss.cachyos.org/t/proton-cachyos-ntsync-and-fsync-comparison-update/7932)

**Nota:** O ganho grande é em jogo rodando fora da Steam (Wine puro, Lutris, Heroic); no Proton, conta mais o carregamento que o FPS.

#### 609. lsfg-vk pra gerar quadros em jogo preso em 30 a 40 FPS
**Categoria:** jogos · **Componente:** lsfg-vk 2.0 (Lossless Scaling) · **Esforço:** baixo · **Risco:** médio

Nos jogos que a RX 580 não passa de 30 a 40 FPS, ligar a geração de quadros do lsfg-vk por perfil de jogo.

**Ganho:** A geração de quadros mostra 2 vezes (ou mais) os quadros que o jogo entrega. A versão 2.0 usa cerca de 30% da memória da anterior e roda em qualquer GPU com Vulkan 1.2, o que inclui a RX 580.

**Fonte:** [GamingOnLinux: lsfg-vk 2.0](https://www.gamingonlinux.com/2026/09/lossless-scalings-frame-generation-for-linux-lsfg-vk-2-0-is-out-now/)

**Nota:** Precisa ter o Lossless Scaling comprado na Steam. Soma atraso de entrada, então não serve pra jogo competitivo. O ganho de 2 a 3 vezes da 2.0 vem do FP16 rápido, que a Polaris não tem.

#### 610. Inkscape: vários arquivos numa chamada só
**Categoria:** ferramentas · **Componente:** Inkscape (linha de comando) · **Esforço:** baixo · **Risco:** baixo

Pra exportar muitos SVG de uma vez (ícones, figuras do relatório), passar todos na mesma chamada, como inkscape --export-type=png *.svg, em vez de um inkscape por arquivo num laço.

**Ganho:** 20 ícones de 48 px pra PNG de 256 px: 4.560 ms um por um contra 371 ms numa chamada só (12 vezes). Com 10 desenhos pesados (1.500 curvas cada) o ganho cai pra 20% (27.875 contra 22.175 ms), porque aí o tempo é desenhar.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Na chamada única a RAM sobe (240 contra 104 MB com os desenhos pesados). Pra exportar PNG e PDF do mesmo arquivo, --actions com dois export-do economiza só 10% (2.696 contra 2.980 ms).

#### 611. rsvg-convert pra transformar SVG em PDF
**Categoria:** ferramentas · **Componente:** librsvg contra Inkscape · **Esforço:** baixo · **Risco:** baixo

Converter SVG em PDF (figura pro LaTeX, esquema pro relatório) com rsvg-convert -f pdf; deixar o Inkscape pra quando precisa de recurso dele, como texto em caminho ou extensão.

**Ganho:** SVG de 1.500 curvas: 286 ms e 49 MB no rsvg-convert contra 526 ms e 143 MB no Inkscape (1,8 vez mais rápido, quase 3 vezes menos RAM), e PDF de 1,67 contra 1,82 MB. Dez arquivos: 2.548 contra 5.362 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O librsvg já vem no sistema (é ele que desenha os ícones do GTK). Filtros raros e fontes que não estão instaladas podem sair diferentes; conferir a primeira figura.

#### 612. Limiar de ruído 0,05 no Cycles pra prévia
**Categoria:** desempenho · **Componente:** Blender Cycles (CPU) · **Esforço:** baixo · **Risco:** baixo

Nas prévias e testes de iluminação, subir o Noise Threshold da amostragem adaptativa de 0,01 (padrão) pra 0,05 e deixar o número máximo de amostras alto; voltar a 0,01 só no render final.

**Ganho:** Cena com vidro e metal a 320x180, teto de 512 amostras: 5.669 ms com limiar 0,05 contra 21.502 ms com 0,01 (3,8 vezes). Contra uma referência de 2.048 amostras, a imagem fica com 35,1 dB de PSNR contra 39,9 dB; dá o mesmo ruído de 128 amostras fixas (34,9 dB), que levam 6.539 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** No PC alvo o Cycles roda na CPU: a RX 580 (Polaris) não é aceita pelo HIP do Cycles. O limiar alto deixa granulado visível em vidro; pra entrega final, 0,01. O Blender do apt testado aqui não tem o OpenImageDenoise; o do Void deve ser conferido, porque com denoise a prévia ainda melhora.

#### 613. Quadros intermediários do Blender em EXR half com DWAA
**Categoria:** armazenamento · **Componente:** Blender (saída de imagem) · **Esforço:** baixo · **Risco:** baixo

Quando a sequência vai pro compositor ou pra outro programa e precisa de mais de 8 bits, gravar em OpenEXR half float com codec DWAA em vez de PNG de 16 bits.

**Ganho:** Quadro 1080p: gravar leva 132 ms e ocupa 2,25 MB em EXR half DWAA contra 1.197 ms e 9,68 MB em PNG de 16 bits (9 vezes mais rápido, 4,3 vezes menor). EXR float sem compressão ocupa 24,9 MB e com ZIP 17,2 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O DWAA tem perda pequena, boa pra cor e ruim pra passes de dados (profundidade, vetores, máscaras): nesses usar EXR com ZIP. Pra entrega final em 8 bits, PNG ou JPEG.

#### 614. PNG do Blender com compressão 15, nunca 100
**Categoria:** desempenho · **Componente:** Blender (saída de imagem) · **Esforço:** baixo · **Risco:** baixo

Manter a compressão do PNG no padrão (15%) ou até 0 nos quadros temporários; não pôr 100%, e se o arquivo final precisar ficar menor, passar o oxipng depois (item 142).

**Ganho:** Quadro 1080p: 316 ms e 2,69 MB com 15% contra 4.245 ms e 2,23 MB com 100% (13 vezes mais lento pra 17% a menos). Em 6 quadros de teste com 1 amostra (muito ruído), o render total foi de 13,0 para 28,6 s só por isso. Com 0%: 218 ms e 8,31 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** A gravação do PNG roda numa thread só, então a compressão máxima pesa mais quanto mais rápido for o render de cada quadro.

#### 615. JPEG 90 nas prévias de animação do Blender
**Categoria:** armazenamento · **Componente:** Blender (saída de imagem) · **Esforço:** baixo · **Risco:** baixo

Pra prévia de animação (testar movimento e tempo), gravar os quadros em JPEG com qualidade 90 em vez de PNG.

**Ganho:** Quadro 1080p: 0,27 MB e 142 ms em JPEG 90 contra 2,69 MB e 316 ms em PNG (10 vezes menor). Em 250 quadros isso é 68 contra 673 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** JPEG perde qualidade a cada regravação e não guarda transparência; o render final continua em PNG ou EXR.

#### 616. Renderizar a sequência numa chamada só do Blender
**Categoria:** desempenho · **Componente:** Blender (linha de comando) · **Esforço:** baixo · **Risco:** baixo

Renderizar animação com blender -b arquivo.blend -s início -e fim -a, em vez de um blender -f por quadro num laço de script.

**Ganho:** 6 quadros: 3.160 ms numa chamada só (com persistent data) contra 6.249 ms com um processo por quadro (2 vezes). Cada processo novo paga a partida (429 ms) e a montagem da cena de novo.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pra dividir quadros entre máquinas, usar faixas (-s e -e) por máquina, não quadro a quadro.

#### 617. Prévia do Blender a 50% da resolução
**Categoria:** desempenho · **Componente:** Blender Cycles · **Esforço:** baixo · **Risco:** baixo

Nos renders de teste, baixar a escala da resolução (Resolution %) pra 50% em vez de mexer nas amostras ou na luz da cena.

**Ganho:** 128 amostras: 6.539 ms a 50% contra 20.851 ms a 100% (3,2 vezes), com a mesma qualidade de ruído por pixel.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Detalhe fino e texto pequeno somem a 50%; pra conferir isso, usar Render Region só na parte que interessa.

#### 618. darktable-cli com --hq false pra exportar foto reduzida
**Categoria:** desempenho · **Componente:** darktable-cli · **Esforço:** baixo · **Risco:** baixo

Ao exportar fotos reduzidas (pra mandar, pra web, pra relatório), usar --width e --height junto com --hq false, que reduz a imagem antes de processar em vez de processar 24 MP e reduzir no fim.

**Ganho:** Foto de 24 MP pra 2048 px: 1.577 ms e 698 MB com --hq false contra 3.396 ms e 897 MB sem (2,2 vezes mais rápido, 22% menos RAM).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Em tamanho cheio o --hq false não muda nada (3.488 contra 3.690 ms). Pra impressão grande, deixar o padrão.

#### 619. JPEG 90 no lugar de 95 ao revelar RAW
**Categoria:** armazenamento · **Componente:** darktable e RawTherapee · **Esforço:** baixo · **Risco:** baixo

Exportar a foto revelada com qualidade 90 (no darktable-cli, --core --conf plugins/imageio/format/jpeg/quality=90; no rawtherapee-cli, -j90). O padrão do darktable é 95.

**Ganho:** Foto de 24 MP: 2,04 contra 4,05 MB no darktable (metade) e 2,68 contra 4,48 MB no RawTherapee (40% menor). Contra o TIFF sem perda, o JPEG 90 dá 46,9 dB de PSNR e o 95 dá 48,0 dB; os dois são indistinguíveis a olho.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pra arquivo que ainda vai ser editado, guardar TIFF ou o próprio RAW com o XMP; o JPEG é só pra entrega.

#### 620. RawTherapee pra revelar RAW em lote quando a edição é simples
**Categoria:** ferramentas · **Componente:** rawtherapee-cli contra darktable-cli · **Esforço:** baixo · **Risco:** baixo

Pra revelar uma pasta de RAW com um perfil fixo (sem ajuste foto a foto), usar o rawtherapee-cli em vez do darktable-cli.

**Ganho:** DNG de 24 MP pra JPEG: 2.277 ms no RawTherapee contra 3.690 ms no darktable (1,6 vez mais rápido), com RAM parecida (1.039 contra 1.018 MB).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Os dois aplicam cor e contraste diferentes por padrão, então a foto não sai igual; quem já edita no darktable deve continuar nele pra não perder o histórico. A comparação foi com um DNG sintético, porque não havia RAW livre no apt.

#### 621. GIMP em lote com -i -d -f
**Categoria:** ferramentas · **Componente:** GIMP (script-fu em lote) · **Esforço:** baixo · **Risco:** baixo

Em script que chama o GIMP sem janela, usar gimp -i -d -f, que pula o carregamento de pincéis, padrões e fontes quando o script não usa texto.

**Ganho:** Partida em lote: 672 ms com -i -d -f contra 887 ms só com -i (24% menos).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com muitas fontes instaladas o ganho do -f cresce. Script que escreve texto precisa das fontes, então aí fica sem o -f.

#### 622. GIMP em lote: todas as imagens numa chamada só
**Categoria:** ferramentas · **Componente:** GIMP (script-fu em lote) · **Esforço:** médio · **Risco:** baixo

Processar a pasta inteira dentro de um script-fu só (com file-glob e for-each) em vez de abrir um gimp por imagem num laço do shell.

**Ganho:** Reduzir 10 PNG 1080p: 11.534 ms numa chamada contra 18.800 ms com um processo por imagem (39% menos).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pra só reduzir ou converter, o vips faz o mesmo lote em 1.501 ms e 47 MB contra 368 MB do GIMP (ver item 222); o GIMP em lote vale quando precisa de filtro dele.

#### 623. Imagem do .kra tirada direto do arquivo, sem abrir o Krita
**Categoria:** ferramentas · **Componente:** Krita · **Esforço:** baixo · **Risco:** baixo

Pra pegar a imagem final de um desenho do Krita (miniatura, mandar, pôr no relatório), extrair o mergedimage.png que vai dentro do .kra com unzip -p arquivo.kra mergedimage.png, em vez de krita --export.

**Ganho:** Desenho 1080p: 19 ms e 12 MB com unzip contra 1.580 ms e 225 MB com krita --export (80 vezes mais rápido), com os pixels idênticos.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O .kra é um zip e o Krita grava a imagem achatada toda vez que salva. Pra exportar em outro formato ou tamanho, converter esse PNG com vips depois.

#### 624. Godot sem tela pra rodar script e testes
**Categoria:** ferramentas · **Componente:** Godot (godot3-server ou --headless no 4) · **Esforço:** baixo · **Risco:** baixo

Rodar script de ferramenta, teste automático e servidor de jogo com o binário sem tela (godot3-server no Godot 3, godot --headless no Godot 4), sem abrir janela nem contexto gráfico.

**Ganho:** Script GDScript simples: 211 ms e 59 MB no godot3-server contra 1.614 ms e 463 MB no godot3 --no-window (7,6 vezes mais rápido, quase 8 vezes menos RAM).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Aqui o godot3 normal precisou de xvfb e de OpenGL por software, o que pesa; com a RX 580 a partida gráfica é mais leve, mas o modo sem tela continua sem pagar janela e driver.

#### 625. Godot sem tela pra importar e exportar o projeto
**Categoria:** ferramentas · **Componente:** Godot (editor em lote) · **Esforço:** baixo · **Risco:** baixo

Pra reimportar recursos ou exportar o jogo em script, usar godot3-server --path projeto --editor --quit (ou godot --headless --import no Godot 4) em vez de abrir o editor gráfico.

**Ganho:** Importar 8 texturas 1080p: 7.744 ms e 266 MB sem tela contra 11.731 ms e 900 MB com o editor gráfico (1,5 vez mais rápido, 3,4 vezes menos RAM).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Exportar precisa dos templates de exportação instalados, que não deu pra baixar aqui (github bloqueado).

#### 626. Textura 2D com compressão com perda no import do Godot
**Categoria:** armazenamento · **Componente:** Godot (importação de texturas) · **Esforço:** baixo · **Risco:** baixo

Nas texturas grandes de fundo e arte pintada, mudar o modo de compressão do import de Lossless pra Lossy (WebP, qualidade 0,7).

**Ganho:** 8 texturas 1080p: cache .import de 458 KB contra 13 MB (28 vezes menor) e importação em 3.824 contra 7.744 ms (2 vezes mais rápida).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Não usar em pixel art, interface com texto fino nem mapa de normal: o WebP com perda borra borda dura. No 3D o Godot usa compressão de VRAM, que é outra escolha.

#### 627. FluidSynth com carga dinâmica de amostras
**Categoria:** memória · **Componente:** FluidSynth · **Esforço:** baixo · **Risco:** baixo

Ligar synth.dynamic-sample-loading=1 na configuração padrão do FluidSynth (e no Qsynth, que usa a mesma opção), pra ele carregar só as amostras dos instrumentos que a música usa.

**Ganho:** Música MIDI de 3 min com o FluidR3_GM (148 MB): renderizar caiu de 170 MB pra 52 MB de RAM (3,3 vezes menos) no mesmo tempo (2.524 contra 2.517 ms, mediana de 5). Como servidor parado esperando teclado MIDI, de 175 MB pra 47 MB (mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** A primeira nota de um instrumento novo pode atrasar um pouco enquanto a amostra é lida do disco; num NVMe isso não deve ser notado, mas não foi medido com teclado de verdade. Com o MuseScore_General.sf3 o ganho é menor (242 pra 133 MB).

#### 628. Renderizar MIDI sem reverb e chorus do FluidSynth
**Categoria:** desempenho · **Componente:** FluidSynth · **Esforço:** baixo · **Risco:** baixo

Ao exportar MIDI pra áudio que ainda vai pro editor (onde o reverb é posto depois), rodar o FluidSynth com -R 0 -C 0.

**Ganho:** Mesma música de 3 min: 2.524 ms com efeitos contra 2.018 ms sem (20% mais rápido), mediana de 5; RAM igual.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Muda o som: sem reverb a música fica seca. Pra ouvir direto, deixar os efeitos ligados.

#### 629. ffmpeg reamostrando com soxr
**Categoria:** ferramentas · **Componente:** ffmpeg (libswresample com soxr) · **Esforço:** baixo · **Risco:** baixo

Nas conversões de taxa de amostragem com ffmpeg (48 kHz pra 44,1 kHz, por exemplo), usar -af aresample=44100:resampler=soxr em vez do reamostrador padrão.

**Ganho:** Tom de 23 kHz (acima do limite de 22,05 kHz) que deveria sumir: com o padrão do ffmpeg vaza como alias a -19,9 dB; com soxr a -135,1 dB. Tom de 1 kHz: 108,7 contra 134,5 dB de relação sinal ruído. Custo: 658 contra 738 ms em 3 min de música (12% mais tempo, mediana de 7).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O ganho é de qualidade, não de velocidade. Precisa do ffmpeg compilado com libsoxr (o do Ubuntu e o do Void têm). Pra som de jogo ou voz a diferença quase não se ouve; em música com agudos fortes ela aparece.

#### 630. SoX no lugar do ffmpeg pra conversão simples de áudio
**Categoria:** desempenho · **Componente:** SoX contra ffmpeg · **Esforço:** baixo · **Risco:** baixo

Pra converter, reamostrar ou passar pra mono arquivos de áudio soltos (efeitos de jogo, amostras, gravações), usar sox entrada.wav saída.wav rate 44100 ou sox entrada.wav -c 1 saída.wav rate 16000 nos scripts.

**Ganho:** Arquivo de 1 s: 6,4 ms e 12 MB com sox contra 57,8 ms e 51 MB com ffmpeg (9 vezes mais rápido). Música de 3 min pra mono 16 kHz: 263 contra 649 ms (2,5 vezes); pra 44,1 kHz: 578 contra 658 ms. Mediana de 7.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O SoX não abre vídeo nem a maioria dos formatos com perda sem as bibliotecas extras (libsox-fmt-all); pra tirar áudio de vídeo, ffmpeg. Em lote grande de arquivos curtos o ganho é o que mais aparece.

#### 631. flac na linha de comando pra gerar FLAC
**Categoria:** ferramentas · **Componente:** flac contra ffmpeg e SoX · **Esforço:** baixo · **Risco:** baixo

Pra converter WAV em FLAC (gravações, stems, arquivo de música), chamar o flac direto (flac -s arquivo.wav) em vez de ffmpeg ou sox.

**Ganho:** Música de 3 min: flac 408 ms, ffmpeg 806 ms, sox 1.085 ms (2 vezes mais rápido que o ffmpeg), mediana de 7; tamanhos quase iguais (15,3, 15,4 e 15,0 MB).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Vale pra WAV e AIFF; se a origem é MP3, Opus ou vídeo, o ffmpeg continua sendo o caminho.

#### 632. Gravações e stems em FLAC, não WAV
**Categoria:** armazenamento · **Componente:** flac · **Esforço:** baixo · **Risco:** baixo

Guardar gravação de aula, ensaio e stems de projeto em FLAC (sem perda) em vez de WAV; editores como Audacity, Ardour e o próprio ffmpeg abrem FLAC direto.

**Ganho:** Música de 3 min em 48 kHz estéreo: 35,4 MB em WAV contra 15,3 MB em FLAC (2,3 vezes menor); gravação de fala com ruído, 6 min 21 s mono: 36,6 MB contra 18,4 MB (2 vezes). Converter levou 408 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Áudio real com muito ruído comprime menos que o material sintético daqui. O nível de compressão -5 padrão basta (o -8 já foi descartado na lista).

#### 633. Pôr -ar depois do loudnorm do ffmpeg
**Categoria:** armazenamento · **Componente:** ffmpeg (loudnorm) · **Esforço:** baixo · **Risco:** baixo

Toda vez que usar o filtro loudnorm, acrescentar -ar 48000 (ou a taxa original) na saída.

**Ganho:** O loudnorm trabalha a 192 kHz por dentro e, sem -ar, grava assim: gravação de 6 min 21 s saiu com 143.012 KB contra 35.756 KB com -ar 48000 (4 vezes maior), mesmo volume final.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Erro comum em script copiado. Alguns aparelhos e editores nem abrem áudio a 192 kHz.

#### 634. Normalizar com medida ebur128 e ganho fixo
**Categoria:** desempenho · **Componente:** ffmpeg (ebur128 + volume) · **Esforço:** baixo · **Risco:** baixo

Pra deixar música ou locução num volume alvo, medir antes com -af ebur128=peak=true e aplicar o ganho com -af volume=XdB, em vez de passar pelo loudnorm.

**Ganho:** Música de 3 min pra -16 LUFS: medida de 1.750 ms mais ganho de 652 ms (2,4 s) contra 6.995 ms do loudnorm de uma passada (2,9 vezes mais rápido), mediana de 3; o resultado bateu -16,0 LUFS contra -16,1 do loudnorm. A medida em si: 1.750 contra 6.374 ms da passada de medida do loudnorm.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só serve quando o ganho não estoura: na gravação de fala, subir 16,7 dB deixaria o pico em +0,1 dBFS, e aí precisa de limitador (alimiter) ou do loudnorm, que comprime a dinâmica.

#### 635. ReplayGain com rsgain em vez de regravar a música
**Categoria:** ferramentas · **Componente:** rsgain · **Esforço:** baixo · **Risco:** baixo

Pra igualar o volume da biblioteca de música, marcar os arquivos com rsgain easy (ou rsgain custom -s i) e ligar ReplayGain no player (mpd, mpv), sem regravar o áudio.

**Ganho:** Música de 3 min em FLAC: 400 ms pra gravar as etiquetas contra 6.932 ms pra reescrever o arquivo com loudnorm (17 vezes mais rápido), mediana de 3; o áudio fica intacto e sem nova perda.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só funciona em player que lê ReplayGain; celular e som de carro costumam ignorar. Pra arquivo que vai ser enviado a alguém, aí sim normalizar o áudio.

#### 636. LilyPond com -dno-point-and-click no PDF final
**Categoria:** armazenamento · **Componente:** LilyPond · **Esforço:** baixo · **Risco:** baixo

Gerar a versão final da partitura com lilypond -dno-point-and-click (ou \pointAndClickOff no arquivo).

**Ganho:** Partitura de piano de 6 páginas: PDF de 518.086 bytes contra 139.416 bytes (3,7 vezes menor), tempo quase igual (5.139 contra 4.977 ms, mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Os links do PDF pro código-fonte só servem enquanto você edita no Frescobaldi; na versão pra imprimir ou mandar pra turma eles só ocupam espaço.

#### 637. LilyPond: vários arquivos numa chamada só
**Categoria:** desempenho · **Componente:** LilyPond · **Esforço:** baixo · **Risco:** baixo

Ao compilar uma pasta de exercícios ou partes, passar todos os .ly de uma vez (lilypond *.ly) em vez de um laço que chama o lilypond arquivo por arquivo.

**Ganho:** 8 exercícios de 16 compassos: 18.324 ms com 8 chamadas contra 5.870 ms numa chamada (3,1 vezes), mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** A maior parte do tempo de um arquivo pequeno é a partida do Guile e o carregamento das fontes, que assim acontece uma vez só.

#### 638. LilyPond com -djob-count no lote
**Categoria:** desempenho · **Componente:** LilyPond · **Esforço:** baixo · **Risco:** baixo

No lote de vários arquivos, somar -djob-count=6 (número de núcleos do 4600G) pra ele compilar arquivos em paralelo.

**Ganho:** Os mesmos 8 exercícios numa chamada: 5.870 ms contra 3.519 ms com -djob-count=4 nos 4 núcleos daqui (1,67 vez mais rápido; 5,2 vezes contra o laço de chamadas), RAM de pico parecida (81 contra 91 MB).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só ajuda com vários arquivos; uma partitura grande sozinha não fica mais rápida.

#### 639. SVG de partitura convertido do PDF, não pelo backend SVG
**Categoria:** desempenho · **Componente:** LilyPond + mutool · **Esforço:** baixo · **Risco:** baixo

Pra pôr partitura em página web ou slide como SVG, gerar o PDF normal e converter com mutool convert -o pagina-%d.svg partitura.pdf (ou pdftocairo -svg), em vez de lilypond -dbackend=svg.

**Ganho:** Partitura de 6 páginas: 29.137 ms e 206 MB com o backend SVG contra 5.318 ms e 153 MB com PDF mais mutool (5,5 vezes mais rápido); com pdftocairo, 5.412 ms. Mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O SVG convertido tem as letras em contorno (2,4 MB contra 1,6 MB do backend), então não dá pra editar o texto depois; pra figura, tanto faz.

#### 640. Notação ABC com abcm2ps pra partitura rápida
**Categoria:** ferramentas · **Componente:** abcm2ps + abc2midi · **Esforço:** baixo · **Risco:** baixo

Pra melodia curta, exercício de flauta ou teclado e música do tocador 8-bit, escrever em notação ABC e gerar a partitura com abcm2ps (e o MIDI com abc2midi), deixando o LilyPond pro trabalho caprichado.

**Ganho:** Melodia de 200 compassos: abcm2ps 8,5 ms pra PostScript e 104 ms já em PDF com ps2pdf, contra 5.139 ms do LilyPond na partitura equivalente (49 vezes mais rápido); abc2midi 2,3 ms. Mediana de 3 a 5; PDF de 99 KB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** A gravura do abcm2ps é mais simples e o ABC fica ruim pra piano com várias vozes. Pacotes abcm2ps e abcmidi ocupam menos de 2 MB.

#### 641. MuseScore em lote com -j
**Categoria:** desempenho · **Componente:** MuseScore 3 (mscore3) · **Esforço:** baixo · **Risco:** baixo

Pra exportar várias partituras (PDF, MIDI, MusicXML) pela linha de comando, montar um job JSON e chamar mscore3 -j lote.json uma vez, em vez de uma chamada por arquivo.

**Ganho:** 8 partituras pra PDF: 1.322 ms com 8 chamadas contra 275 ms numa chamada -j (4,8 vezes), mediana de 3; PDF mais MIDI de cada uma no mesmo job, 307 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Sem tela, precisa de QT_QPA_PLATFORM=offscreen. O MuseScore 4 tem a mesma opção -j.

#### 642. Áudio da partitura via MIDI e FluidSynth, não pelo MuseScore
**Categoria:** desempenho · **Componente:** MuseScore 3 + FluidSynth · **Esforço:** baixo · **Risco:** baixo

Pra gerar o áudio de uma partitura pra ouvir ou mandar, exportar o MIDI (mscore3 -o peça.mid) e renderizar com fluidsynth -ni -F peça.wav, em vez de exportar WAV ou MP3 pelo MuseScore.

**Ganho:** Peça de 8 min: mscore3 direto pra WAV 16.147 ms e 206 MB; exportar MIDI (197 ms) mais FluidSynth com o mesmo MuseScore_General.sf3, 6.240 ms (2,6 vezes); com FluidR3 e carga dinâmica, 3.217 ms e 46 MB (5 vezes). Mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O MuseScore aplica a mixagem e as articulações que você ajustou no mixer dele; pelo MIDI parte disso se perde. Pra ouvir o rascunho ou estudar, não faz diferença.

#### 643. SoX noisered com perfil do ruído pra limpar gravação de aula
**Categoria:** ferramentas · **Componente:** SoX · **Esforço:** baixo · **Risco:** baixo

Pra tirar chiado constante de gravação (ventilador, microfone barato), gravar 1 a 2 s só de ruído, tirar o perfil com sox gravação.wav -n trim 0 1.8 noiseprof ruído.prof e aplicar sox gravação.wav limpa.wav noisered ruído.prof 0.21.

**Ganho:** Fala com ruído rosa, 2 min: o piso de ruído caiu de -48,6 pra -65,9 dBFS (17,3 dB) em 601 ms e 12 MB, contra 2,2 dB do afftdn padrão do ffmpeg (685 ms, 52 MB). Mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com 0,21 a fala perdeu 1,2 dB e ganha um pouco de chiado metálico; subir o valor tira mais ruído e estraga mais a voz. Só funciona pra ruído constante, não pra conversa no fundo.

#### 644. Espectrograma com SoX, não com ffmpeg
**Categoria:** ferramentas · **Componente:** SoX contra ffmpeg · **Esforço:** baixo · **Risco:** baixo

Pra ver o espectro de um sinal nas aulas de eletrônica (filtro, PWM, ruído de fonte) ou conferir uma gravação, usar sox sinal.wav -n spectrogram -o espectro.png.

**Ganho:** 3 min de música em imagem de 1.200 pontos de largura: 256 ms e 12 MB com sox contra 1.130 ms e 142 MB com showspectrumpic do ffmpeg (4,4 vezes mais rápido e 12 vezes menos RAM), mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O sox já põe escala de frequência e de tempo na imagem; o ffmpeg tem mais opções de cor e escala.

#### 645. MP3 em VBR -V2 quando tem que ser MP3
**Categoria:** armazenamento · **Componente:** lame · **Esforço:** baixo · **Risco:** baixo

Quando o destino só toca MP3 (som de carro, aparelho antigo), gerar com lame -V2 em vez de CBR 320k.

**Ganho:** Música de 3 min: 4,39 MB em -V2 contra 7,38 MB em 320k (40% menor) e 2.314 contra 3.129 ms (26% mais rápido); o ffmpeg com libmp3lame a 320k levou 3.955 ms. Mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** -V2 é considerado transparente pra quase todo mundo, mas a qualidade de ouvido não foi medida aqui. Onde Opus toca, o item do Opus continua sendo melhor.

#### 646. soundfile no lugar do librosa.load pra ler áudio no Python
**Categoria:** desempenho · **Componente:** python-soundfile contra librosa · **Esforço:** baixo · **Risco:** baixo

Nos scripts de análise de áudio da escola, ler o arquivo com soundfile.read(arquivo, dtype='float32') e só usar librosa.load quando precisar reamostrar.

**Ganho:** WAV de 3 min estéreo: librosa.load padrão 890 ms e 317 MB, librosa.load com sr=None 579 ms e 239 MB, soundfile em float32 218 ms e 100 MB (4,1 vezes mais rápido e 3,2 vezes menos RAM que o padrão), mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O librosa.load por padrão junta os canais e reamostra pra 22.050 Hz; quem depende disso precisa fazer o mesmo à mão ou manter o librosa.

#### 647. librosa.stft no lugar do scipy.signal.stft em áudio longo
**Categoria:** memória · **Componente:** librosa contra SciPy · **Esforço:** baixo · **Risco:** baixo

Pra calcular espectrograma de gravação longa no Python, usar librosa.stft em vez de scipy.signal.stft.

**Ganho:** 3 min a 48 kHz, janela de 2.048 e passo de 512: 444 MB com librosa contra 1.058 MB com SciPy (2,4 vezes menos RAM), tempo parecido (1.532 contra 1.407 ms, mediana de 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Em trecho curto não importa. Pra gravação de horas, processar em blocos é o que resolve de verdade.

#### 648. Modelos tessdata_fast no Tesseract
**Categoria:** desempenho · **Componente:** tesseract (modelos de língua) · **Esforço:** baixo · **Risco:** baixo

Empacotar e usar os modelos tessdata_fast (o por.traineddata de cerca de 2 MB) como padrão do Tesseract, deixando os modelos best e os antigos com legado como pacote opcional.

**Ganho:** 6 páginas escaneadas a 300 dpi, um núcleo: fast 10.653 ms com acerto de 92,2% das palavras contra best_int 16.331 ms (92,6%) e o modelo padrão com legado 17.439 ms (92,5%). O fast levou 35% menos tempo que o best_int com acerto praticamente igual (mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Texto impresso limpo é onde o fast empata; em letra apagada, fonte rara ou manuscrito o best pode acertar mais, então manter o best instalável. Conferir o tamanho do arquivo pra saber qual modelo o pacote traz.

#### 649. OCR só com a língua do documento (-l por)
**Categoria:** desempenho · **Componente:** tesseract / ocrmypdf · **Esforço:** baixo · **Risco:** baixo

Nos atalhos e scripts de OCR, passar só -l por quando o texto é em português, sem somar eng por garantia.

**Ganho:** Mesmas 6 páginas: -l por 10.653 ms e 128 MB contra -l por+eng 12.694 ms e 148 MB (16% menos tempo). O acerto não melhorou com o inglês: 92,2% contra 92,1% (mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Apostila com trechos longos em inglês (datasheet, manual) pede por+eng; termos técnicos soltos em inglês o modelo do português já lê.

#### 650. Digitalizar texto a 200 dpi em cinza pra OCR
**Categoria:** armazenamento · **Componente:** scanner + ocrmypdf · **Esforço:** baixo · **Risco:** baixo

No perfil de digitalização de apostila e prova (simple-scan, NAPS2 ou o script de scan), usar 200 dpi em tons de cinza quando o objetivo é OCR e leitura na tela.

**Ganho:** 6 páginas com ruído e inclinação: ocrmypdf 5.863 ms e 4,15 MB a 200 dpi contra 9.086 ms e 9,35 MB a 300 dpi (35% menos tempo, arquivo 2,3 vezes menor), acerto 93,2% contra 92,6%. Só o Tesseract: 7.875 contra 10.732 ms. Abaixo disso não vale: a 150 dpi o acerto caiu pra 85,0% (mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido com fonte de 10 pontos. Letra miúda (nota de rodapé, tabela de datasheet) e documento que vai ser impresso continuam em 300 dpi.

#### 651. Digitalizar texto puro em preto e branco (1 bit)
**Categoria:** armazenamento · **Componente:** scanner + ocrmypdf · **Esforço:** baixo · **Risco:** médio

Pra páginas só de texto e esquema em linha, digitalizar em preto e branco (1 bit, modo lineart) no lugar de cinza.

**Ganho:** 6 páginas a 300 dpi: scan de 0,46 MB contra 9,33 MB em cinza JPEG; o ocrmypdf levou 4.177 ms contra 8.157 ms (49% menos tempo) e o acerto ficou em 91,6% contra 92,6% (mediana de 3 e 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Foto, gráfico com tons e página com marca-texto perdem informação em 1 bit; nesses, ficar no cinza. O limiar errado apaga letra fina, então testar uma página antes do lote.

#### 652. ocrmypdf com -O 3 pra PDF escaneado em cinza ou cor
**Categoria:** armazenamento · **Componente:** ocrmypdf · **Esforço:** baixo · **Risco:** baixo

No atalho de OCR do Nula, chamar o ocrmypdf com -O 3 quando o PDF é scan em cinza ou colorido (instalar pngquant junto).

**Ganho:** 6 páginas em JPEG cinza a 300 dpi: 9,35 MB com o padrão -O 1 contra 2,04 MB com -O 3 (4,6 vezes menor), em 9.229 contra 9.086 ms (tempo praticamente igual); -O 2 deu 4,45 MB (mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Recomprime as imagens com perda mas mantém os 300 dpi, por isso o texto continua nítido; a camada de texto do OCR não muda. O gs /ebook (item 459) encolhe mais porque desce pra 150 dpi.

#### 653. jbig2enc instalado junto com o ocrmypdf
**Categoria:** armazenamento · **Componente:** ocrmypdf + jbig2enc · **Esforço:** baixo · **Risco:** baixo

Pôr o jbig2enc como dependência do pacote do ocrmypdf no Nula, pra que scans em preto e branco saiam comprimidos em JBIG2 sem perda.

**Ganho:** Scan de 6 páginas em 1 bit: 0,22 MB com o jbig2 no PATH contra 0,49 MB sem ele (2,2 vezes menor), ao custo de 4.679 contra 4.177 ms (mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só age em imagem de 1 bit; em scan cinza não muda nada. O modo JBIG2 com perda continua desligado, que é o certo pra documento.

#### 654. ocrmypdf com --skip-text em PDF que já tem texto
**Categoria:** desempenho · **Componente:** ocrmypdf · **Esforço:** baixo · **Risco:** baixo

No atalho de OCR, usar --skip-text no lugar de --force-ocr, pra só fazer OCR nas páginas escaneadas de um PDF misto (apostila com páginas digitadas e páginas fotografadas).

**Ganho:** PDF de 6 páginas, 3 digitadas e 3 escaneadas: --skip-text 5.978 ms e 202 MB contra --force-ocr 9.002 ms e 370 MB (34% menos tempo, 45% menos RAM); --redo-ocr deu 7.888 ms (mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O --force-ocr ainda transforma as páginas digitadas em imagem, perdendo o texto vetorial; o --skip-text deixa elas como estão. Pra PDF que já passou por um OCR ruim, usar --redo-ocr.

#### 655. ocrmypdf sem --deskew, --clean e --rotate-pages por padrão
**Categoria:** desempenho · **Componente:** ocrmypdf · **Esforço:** baixo · **Risco:** baixo

Deixar o atalho de OCR sem --deskew, --clean e --rotate-pages, e oferecer esses três como opção pra scan torto ou de celular.

**Ganho:** 6 páginas a 300 dpi: 8.157 ms no padrão contra 12.693 ms com --deskew (56% mais) e 23.325 ms com os três juntos (2,9 vezes mais). O --deskew subiu o acerto só de 92,6% pra 93,3% num scan inclinado 0,6 grau (mediana de 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Foto de caderno tirada torta ou página de cabeça pra baixo ainda pede --deskew e --rotate-pages; o --clean precisa do unpaper instalado.

#### 656. mutool draw -F txt pra extrair texto de PDF em script
**Categoria:** ferramentas · **Componente:** mupdf-tools contra poppler · **Esforço:** baixo · **Risco:** baixo

Nos scripts que tiram o texto de PDF pra procurar, indexar ou contar palavras, usar mutool draw -F txt no lugar do pdftotext.

**Ganho:** PDF de 240 páginas (10 MB): mutool 178 ms contra pdftotext 520 ms (2,9 vezes mais rápido), 20 contra 18 MB de RAM, e o mesmo número de palavras (100.860 contra 101.010; mediana de 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O pdftotext -layout ainda é melhor pra tabela alinhada em colunas; o mutool junta menos as colunas.

#### 657. PyMuPDF nos scripts Python que leem PDF
**Categoria:** desempenho · **Componente:** PyMuPDF contra pdfminer.six e pdfplumber · **Esforço:** baixo · **Risco:** baixo

Nos scripts em Python que extraem texto de PDF (resumo de apostila, busca, contagem), usar PyMuPDF (pymupdf) no lugar de pdfminer.six, pypdf ou pdfplumber.

**Ganho:** PDF de 240 páginas, contando o import: PyMuPDF 431 ms e 74 MB contra pypdf 3.173 ms, pdfminer.six 4.629 ms (10,7 vezes mais lento) e pdfplumber 14.136 ms com 964 MB (33 vezes mais lento e 13 vezes mais RAM; mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O pdfplumber continua útil quando a tarefa é tirar tabela com a posição de cada célula; pra texto corrido não compensa. PyMuPDF tem licença AGPL, o que importa se o script for distribuído fechado.

#### 658. rga (ripgrep-all) pra procurar dentro das apostilas
**Categoria:** ferramentas · **Componente:** ripgrep-all contra pdfgrep · **Esforço:** baixo · **Risco:** baixo

Empacotar o rga e usar ele pra procurar palavra dentro da pasta de apostilas em PDF, DOCX e EPUB; ele guarda o texto extraído em cache.

**Ganho:** Pasta com 24 PDFs (89 MB): pdfgrep -r 1.706 ms; rga na primeira busca 939 ms (em paralelo) e nas seguintes 79 ms, 22 vezes mais rápido que o pdfgrep (mediana de 5). O cache ocupou 0,9 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O cache fica em ~/.cache/ripgrep-all e é refeito quando o arquivo muda. Nesta versão (0.10.10) a opção --rga-no-cache falhou com o adaptador poppler, então não usar ela.

#### 659. pandoc no lugar do calibre pra gerar EPUB
**Categoria:** ferramentas · **Componente:** pandoc contra calibre (ebook-convert) · **Esforço:** baixo · **Risco:** baixo

Pra transformar anotação em Markdown ou relatório em DOCX num EPUB pro leitor ou celular, usar pandoc; deixar o calibre pra biblioteca e conversão entre formatos de e-book.

**Ganho:** Relatório com 8 figuras (10 MB): Markdown para EPUB em 509 ms com pandoc contra 1.052 ms com ebook-convert (2,1 vezes; mediana de 5); DOCX para EPUB 642 contra 1.365 ms (mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O pandoc também converteu a fórmula em MathML, enquanto o calibre deixou o LaTeX cru no texto. Pra MOBI ou AZW3 o calibre segue necessário.

#### 660. natbib e bibtex no lugar de biblatex e biber em trabalho escolar
**Categoria:** desempenho · **Componente:** bibtex contra biber (TeX Live) · **Esforço:** baixo · **Risco:** médio

Nos modelos de relatório em LaTeX do Nula, usar natbib (ou abntex2cite) com bibtex; deixar biblatex com biber pra quem precisa de estilo que só existe nele.

**Ganho:** Documento citando 300 referências: bibtex 20 ms contra biber 2.435 ms e 97 MB; o ciclo completo (pdflatex, bibliografia, pdflatex duas vezes) caiu de 8.521 ms com biblatex e biber pra 683 ms com natbib e bibtex (12 vezes; mediana de 3 e 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só trocar o biber pelo bibtex dentro do biblatex (backend=bibtex) ainda deixa o ciclo em 5.801 ms, porque o próprio biblatex pesa no pdflatex. O bibtex ordena mal nome com acento fora do ASCII; o biber trata UTF-8 direito.

#### 661. aspell com --sug-mode=ultra pra corrigir texto no terminal
**Categoria:** ferramentas · **Componente:** aspell contra hunspell · **Esforço:** baixo · **Risco:** baixo

No editor de terminal e nos scripts que conferem relatório antes de entregar, usar aspell -l pt_BR (com --sug-mode=ultra quando pedir sugestão) no lugar do hunspell.

**Ganho:** 197 palavras com letras trocadas: hunspell 27.851 ms (141 ms por palavra) contra aspell ultra 755 ms (37 vezes mais rápido), com a primeira sugestão certa em 81,2% nos dois e a certa entre as três primeiras em 88,3% no hunspell contra 88,8% no aspell. Listar os erros de 60 mil palavras: aspell 162 ms e 14 MB contra hunspell 414 ms e 41 MB (mediana de 3 e 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O LibreOffice e o Firefox usam o hunspell por conta própria e não mudam. O nuspell deu 11.107 ms, melhor que o hunspell mas longe do aspell.

#### 662. enchant com aspell na frente pro português
**Categoria:** desktop · **Componente:** enchant-2 (gspell e apps GTK) · **Esforço:** baixo · **Risco:** baixo

Instalar o aspell-pt-br e pôr a linha pt_BR:aspell,hunspell no enchant.ordering do sistema (/usr/share/enchant-2) ou do usuário (~/.config/enchant), pra os apps que corrigem pelo enchant sugerirem rápido.

**Ganho:** Sugestões pras mesmas 197 palavras: enchant padrão (hunspell) 28.126 ms contra enchant com aspell na frente 4.692 ms (6 vezes mais rápido, de 143 pra 24 ms por palavra errada), com 88,8% de acerto nas três primeiras sugestões (mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Afeta quem usa enchant (gedit, Geany, Pidgin e outros com gspell); LibreOffice, Firefox e Chromium não usam. A primeira sugestão do aspell no modo normal acertou um pouco menos (77,7% contra 81,2%).

#### 663. python-calamine pra ler planilha nos scripts
**Categoria:** desempenho · **Componente:** python-calamine (Rust) contra soffice e openpyxl · **Esforço:** baixo · **Risco:** baixo

Nos scripts que leem planilha de laboratório em xlsx ou ods, usar python-calamine (ou pandas.read_excel com engine='calamine') no lugar de converter com soffice ou ler com openpyxl.

**Ganho:** Planilha de 20 mil linhas por 8 colunas, xlsx para CSV: calamine 192 ms e 25 MB contra soffice 1.225 ms e 218 MB (6,4 vezes), ssconvert 1.049 ms, openpyxl em modo só leitura 823 ms e xlsx2csv 759 ms (mediana de 3 a 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Lê valores, não recalcula fórmula: pega o último valor salvo na planilha. O Polars (item 146) já usa o calamine por baixo no read_excel.

#### 664. ssconvert pra converter planilha em script, sem abrir o LibreOffice
**Categoria:** memória · **Componente:** gnumeric (ssconvert) contra soffice · **Esforço:** baixo · **Risco:** baixo

Pra converter ODS em XLSX (e o contrário) ou planilha em CSV dentro de script, usar o ssconvert do Gnumeric em vez de soffice --headless quando for um arquivo por vez.

**Ganho:** Planilha de 20 mil linhas: ODS para XLSX em 815 ms e 52 MB com ssconvert contra 1.472 ms e 218 MB com soffice (1,8 vez mais rápido e 4 vezes menos RAM); XLSX para CSV 1.049 contra 1.225 ms (mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pra PDF o ssconvert perdeu (6.647 contra 3.271 ms), então exportar PDF segue no soffice. Muitos arquivos de uma vez continuam melhores numa chamada só do soffice (item 513).

#### 665. qpdf com object streams nos PDFs exportados pelo LibreOffice
**Categoria:** armazenamento · **Componente:** qpdf · **Esforço:** baixo · **Risco:** baixo

Depois de exportar relatório ou planilha em PDF pelo LibreOffice, passar qpdf --object-streams=generate --recompress-flate --compression-level=9 antes de mandar ou guardar.

**Ganho:** PDF do relatório exportado pelo soffice: 1.024 KB para 858 KB (16% menor); planilha exportada em PDF: 1.803 KB para 1.436 KB (20% menor). Sem perda nenhuma.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Em PDF do pdfLaTeX ou do Typst o ganho foi perto de 1%, e em scan também quase nada (ver o item 459); o mutool clean -gggz chegou a aumentar o arquivo.

#### 666. docx2txt ou pandoc pra tirar o texto de DOCX
**Categoria:** ferramentas · **Componente:** docx2txt e pandoc contra soffice · **Esforço:** baixo · **Risco:** baixo

Nos scripts que precisam do texto de um DOCX (buscar, contar palavras, mandar pro corretor), usar docx2txt ou pandoc -t plain no lugar de soffice --convert-to txt.

**Ganho:** Relatório DOCX de 10 MB com figuras: docx2txt 51 ms e 14 MB, pandoc 179 ms e 131 MB, python-docx 182 ms, soffice 1.195 ms e 218 MB. O docx2txt foi 23 vezes mais rápido que o soffice e tirou o mesmo número de palavras (9.912; mediana de 3 a 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O python-docx perdeu texto de tabela (9.552 palavras). Pra manter títulos e listas, o pandoc em Markdown é a melhor saída.

#### 667. img2pdf pra juntar fotos ou scans JPEG em PDF
**Categoria:** ferramentas · **Componente:** img2pdf contra ImageMagick · **Esforço:** baixo · **Risco:** baixo

No menu de contexto e nos scripts que juntam fotos de caderno ou scans em JPEG num PDF, usar img2pdf no lugar de convert (ImageMagick).

**Ganho:** 6 páginas JPEG a 300 dpi: img2pdf 155 ms e 46 MB contra convert 1.261 ms e 520 MB (8 vezes mais rápido e 11 vezes menos RAM), com arquivo do mesmo tamanho (9,33 contra 9,35 MB; mediana de 3 a 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O img2pdf põe o JPEG dentro do PDF sem recomprimir, então não perde qualidade; o convert decodifica e codifica de novo. Foto de celular grande demais deve ser reduzida antes, porque o img2pdf não mexe na imagem.

#### 668. fuzzel como lançador e menu dos scripts, não wofi
**Categoria:** desktop · **Componente:** fuzzel / wofi · **Esforço:** baixo · **Risco:** baixo

Usar o fuzzel como lançador de apps e como menu dos scripts do Nula (histórico da área de transferência, escolha de opção) no modo --dmenu, sem instalar o wofi por padrão.

**Ganho:** Do exec até a tela pronta, 105 atalhos de apps: fuzzel 32,7 ms com 12,9 MB de RSS (5,2 MB de PSS) contra wofi 169,0 ms com 40,8 MB (30,9 MB de PSS), 5,2 vezes mais rápido e 6 vezes menos PSS. Com as 750 linhas do cliphist no modo dmenu: 34,9 ms contra 341,8 ms (mediana de 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido num compositor sem tela, sem GPU (sway headless com pixman). O tofi foi um pouco mais rápido (20,5 ms) mas usou mais RAM (21,3 MB de RSS); o anyrun (item 86) não foi medido aqui. O rofi do Ubuntu é X11 e, aberto no Wayland, sobe o Xwayland junto (mais 65 MB de RSS aqui).

#### 669. tofi com a fonte apontada por caminho de arquivo
**Categoria:** desempenho · **Componente:** tofi · **Esforço:** baixo · **Risco:** baixo

Se o Nula oferecer o tofi, deixar no config dele font = caminho do arquivo .ttf (por exemplo /usr/share/fonts/TTF/DejaVuSans.ttf) em vez do nome da família.

**Ganho:** tofi-drun até a tela pronta: 12,2 ms e 17,9 MB de RSS com a fonte por caminho contra 20,5 ms e 21,3 MB com o nome da fonte, 40% menos tempo e 3,4 MB a menos (mediana de 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido num compositor sem tela, sem GPU. Com o caminho o tofi pula o fontconfig, então perde o fallback: a fonte escolhida precisa cobrir cirílico e japonês se o menu for mostrar esses nomes. Se o pacote da fonte mudar o nome do arquivo, o tofi não abre.

#### 670. Menu de desligar pelo fuzzel --dmenu, não pelo wlogout
**Categoria:** desktop · **Componente:** wlogout · **Esforço:** baixo · **Risco:** baixo

Fazer o menu de energia (bloquear, sair, suspender, reiniciar, desligar) como script de poucas linhas que passa as opções pro fuzzel --dmenu e chama loginctl ou niri msg action quit.

**Ganho:** Tela pronta em 33,8 ms com 12,3 MB de RSS (4,0 MB de PSS) no fuzzel com cinco opções contra 293,7 ms com 40,8 MB (29,0 MB de PSS) no wlogout 1.1.1, 8,7 vezes mais rápido (mediana de 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido num compositor sem tela, sem GPU. O wlogout mostra botões grandes com ícone em tela cheia; quem prefere esse visual paga o tempo de subir o GTK3 a cada uso.

#### 671. Capturas salvas com grim -l 3, não no nível 6 padrão
**Categoria:** desempenho · **Componente:** grim · **Esforço:** baixo · **Risco:** baixo

No atalho de captura que salva arquivo, chamar grim -l 3 em vez de deixar o nível padrão de compressão do PNG (6).

**Ganho:** Tela 1920x1080 com foto de fundo e dois terminais: 160,4 ms e 1,52 MB com -l 3 contra 412,8 ms e 1,42 MB no padrão, 2,6 vezes mais rápido com arquivo 7% maior; tela só de texto: 58,6 contra 79,7 ms e arquivo até menor (301 contra 313 KB). O -l 9 levou 3.249 ms pra ganhar só 5% (mediana de 7).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido num compositor sem tela, sem GPU (o tempo inclui a cópia da tela pelo wlr-screencopy). Pra guardar a longo prazo, converter depois em WebP sem perda (item 271) ganha mais que subir o nível do grim.

#### 672. Captura em PPM quando vai direto pro editor (satty)
**Categoria:** desempenho · **Componente:** grim + satty · **Esforço:** baixo · **Risco:** baixo

No atalho de captura com anotação, mandar a imagem sem compressão pelo pipe: grim -t ppm - | satty --filename -, e só gerar PNG quando salvar no satty.

**Ganho:** Gerar a imagem: 21,9 ms em PPM contra 412,8 ms em PNG nível 6; abrir com o gdk-pixbuf: cerca de 3,5 ms em PPM contra 40 ms em PNG. Do atalho até a imagem estar na memória do editor, uns 25 ms contra uns 450 ms (mediana de 7).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido num compositor sem tela, sem GPU, com o gdk-pixbuf do Python no lugar do satty (que não tem pacote no Ubuntu). O PPM de uma tela 1080p tem 6,2 MB e só passa pelo pipe; não serve pra salvar nem pra mandar pra área de transferência.

#### 673. Captura de tela inteira só do monitor em foco (grim -o)
**Categoria:** desempenho · **Componente:** grim · **Esforço:** baixo · **Risco:** baixo

No atalho de captura da tela inteira, capturar só a saída em foco, pegando o nome com niri msg --json focused-output, e deixar a área de todos os monitores num atalho à parte.

**Ganho:** Duas saídas 1920x1080: 411,3 ms e 19,0 MB de RSS só com a saída em foco contra 986,5 ms e 34,9 MB da área toda (2,4 vezes mais rápido); com -l 3, 167,0 contra 343,9 ms (mediana de 7).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido num compositor sem tela, sem GPU, com a segunda saída criada no sway. Com um monitor só não muda nada; no PC do Nula vale quando o segundo monitor está ligado na saída da placa-mãe (item 101).

#### 674. Papel de parede em JPEG na resolução da tela
**Categoria:** desktop · **Componente:** swaybg · **Esforço:** baixo · **Risco:** baixo

Guardar o papel de parede padrão do Nula (e orientar no guia) em JPEG de qualidade 90 no tamanho do monitor, em vez de PNG grande ou foto 4K num monitor 1080p.

**Ganho:** swaybg até o quadro pronto: 27,7 ms com JPEG 1920x1080 de 0,3 MB contra 207,6 ms com PNG 3840x2160 de 4,5 MB (7,5 vezes mais rápido); PNG 1080p levou 65,6 ms e JPEG 4K 73,8 ms (mediana de 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido num compositor sem tela, sem GPU. A RAM parada não muda (cerca de 8 MB de RSS em todos), porque o swaybg solta a imagem depois de desenhar; o ganho é só no login e na troca de papel de parede. Fundo com degradê ou arte chapada fica melhor em PNG, que não borra.

#### 675. swaybg no lugar de papel de parede em OpenGL (wpaperd)
**Categoria:** memória · **Componente:** wpaperd / swaybg · **Esforço:** baixo · **Risco:** baixo

Usar o swaybg como papel de parede padrão e deixar o wpaperd (ou o awww, item 87) só pra quem quer troca animada ou carrossel de imagens.

**Ganho:** Mesmo JPEG 1080p: swaybg parado com 8,2 MB de RSS contra 147,4 MB do wpaperd 1.0.1, e tela pronta em 27,7 ms contra 573,8 ms (mediana de 3 e de 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido num compositor sem tela, sem GPU: o wpaperd caiu no Mesa em software (llvmpipe), o que infla muito o número dele. Na RX 580 ele carrega o driver radeonsi, que custa menos, mas isso não foi medido aqui.

#### 676. swaylock no lugar do gtklock
**Categoria:** memória · **Componente:** gtklock / swaylock · **Esforço:** baixo · **Risco:** baixo

Usar o swaylock como tela de bloqueio padrão (chamado pelo swayidle e pelo menu de energia) e não o gtklock.

**Ganho:** Tela travada em 12,2 ms com 15,3 MB de RSS (5,3 MB de PSS) no swaylock contra 76,5 ms com 43,3 MB (26,5 MB de PSS) no gtklock 2.1.0, 6,3 vezes mais rápido (mediana de 5).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido num compositor sem tela, sem GPU. O tempo pra travar importa no before-sleep do swayidle: a tela precisa estar travada antes de o PC dormir. O gtklock tem relógio e módulos em GTK; quem quer isso paga a diferença.

#### 677. Tela de bloqueio com cor sólida ou imagem do tamanho da tela
**Categoria:** memória · **Componente:** swaylock · **Esforço:** baixo · **Risco:** baixo

Configurar o swaylock do Nula com cor sólida (color=050505) ou, se tiver imagem, um JPEG na resolução do monitor.

**Ganho:** swaylock: 11,7 ms e 15,2 MB de RSS com cor; 29,6 ms e 24,4 MB com JPEG 1080p; 211,3 ms e 48,1 MB com PNG 4K (mediana de 5). Ao contrário do swaybg, ele guarda a imagem na memória enquanto a tela fica travada.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido num compositor sem tela, sem GPU. Com dois monitores a imagem é escalada pra cada um, e o custo sobe.

#### 678. Histórico da área de transferência só de texto
**Categoria:** armazenamento · **Componente:** cliphist + wl-paste · **Esforço:** baixo · **Risco:** baixo

No autostart do Nula, rodar só wl-paste --type text --watch cliphist store, sem a segunda linha que guarda imagens, e mandar capturas pra pasta de imagens.

**Ganho:** 750 textos ocupam 1,4 MB no banco do cliphist; 40 capturas 1080p levaram o banco a 71 MB e fizeram o cliphist list subir de 12,3 MB pra 43,9 MB de RSS. Cada wl-paste --watch parado custa 1,9 MB de RSS, e sem a linha de imagens é um a menos (mediana de 3 a 7).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido num compositor sem tela, sem GPU. Quem copia muita imagem entre apps pode querer o histórico de imagens; aí vale o item do banco recriado.

#### 679. Limpar o histórico do cliphist apagando o banco, não só com wipe
**Categoria:** armazenamento · **Componente:** cliphist · **Esforço:** baixo · **Risco:** baixo

No botão ou script de limpar histórico do Nula, apagar o arquivo ~/.cache/cliphist/db (o cliphist recria na próxima cópia) em vez de só rodar cliphist wipe.

**Ganho:** Depois de 40 capturas, o cliphist wipe deixou o arquivo com 90 MB; e com -max-items 20, 60 capturas ainda deixaram 67 MB, porque o banco bbolt não devolve espaço ao disco. Apagar o arquivo leva a 0 e ele só cresce de novo com o que entrar.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido num compositor sem tela, sem GPU. Só pesa quando o histórico guarda imagens; com texto o banco fica na casa de 1 a 2 MB.

#### 680. cliphist no lugar do clipman pro histórico
**Categoria:** armazenamento · **Componente:** clipman / cliphist · **Esforço:** baixo · **Risco:** baixo

Usar o cliphist como histórico da área de transferência e não o clipman.

**Ganho:** Com 750 itens: 2,7 ms por cópia no cliphist contra 16,9 ms no clipman (6 vezes mais rápido, mediana de 15 em duas rodadas) e 40 KB gravados no disco por cópia contra 688 KB, porque o clipman regrava o JSON inteiro a cada cópia.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido num compositor sem tela, sem GPU. Com o limite padrão do clipman (15 itens) a diferença quase some; ela aparece com histórico longo, que é o normal no cliphist.

#### 681. Temperatura na barra pelo módulo temperature, não por script com sensors
**Categoria:** energia · **Componente:** waybar + lm-sensors · **Esforço:** baixo · **Risco:** baixo

Mostrar a temperatura da CPU e da RX 580 com o módulo temperature do waybar, apontado pro arquivo do hwmon (hwmon-path-abs e input-filename), em vez de módulo custom que chama sensors e grep.

**Ganho:** Atualizando a cada 1 s: o módulo custom com sensors e grep gastou 27 ticks de CPU em 30 s (0,9% de um núcleo) contra 4 ticks do módulo temperature lendo o arquivo (mediana de 3). Cada chamada do sensors custa 1,9 ms; com o grep no pipe, 3,8 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido num compositor sem tela, sem GPU. Aqui o sensors não achou chips (máquina virtual); com os chips do Ryzen e da RX 580 cada chamada lê mais arquivos e o custo sobe. Os números do hwmon mudam de ordem entre boots, por isso o caminho pelo nome do dispositivo.

#### 682. Scripts da barra a cada 10 s ou por sinal, não a cada segundo
**Categoria:** energia · **Componente:** waybar (custom) · **Esforço:** baixo · **Risco:** baixo

Nos módulos custom do waybar que rodam comando (atualizações, VPN, sensor), usar interval de 10 s ou mais, ou interval once com signal e um pkill -RTMIN+N waybar quando algo mudar.

**Ganho:** Mesmo módulo custom com sensors e grep: 27 ticks de CPU em 30 s com interval 1 contra 2 ticks com interval 10 (mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido num compositor sem tela, sem GPU. Cada execução é um fork e exec de shell e dos comandos; script em Python custa bem mais por chamada.

#### 683. Sem animação piscando na barra
**Categoria:** energia · **Componente:** waybar (CSS) · **Esforço:** baixo · **Risco:** baixo

Tirar do style.css padrão do waybar a animação infinita (o blink da bateria crítica que vem no exemplo) e marcar o estado só com cor fixa.

**Ganho:** Com um módulo no estado crítico e a animação de 0,5 s do exemplo: 147 ticks de CPU em 30 s no waybar mais 70 no compositor (7,2% de um núcleo) contra 0 e 0 com a mesma cor parada (mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido num compositor sem tela, sem GPU. O PC do Nula não tem bateria, mas a mesma regra pega qualquer módulo com animação infinita no CSS (por exemplo, gravação ou microfone ligado). Na GPU real o custo vai pra outra parte, mas a barra continua redesenhando 60 vezes por segundo.

#### 684. fancontrol com INTERVAL de 5 s ou mais
**Categoria:** energia · **Componente:** fancontrol (lm-sensors) · **Esforço:** baixo · **Risco:** baixo

Se o Nula usar o fancontrol pras ventoinhas do gabinete, deixar INTERVAL=5 (ou o 10 que o pwmconfig sugere) e nunca 1.

**Ganho:** Duas ventoinhas com sensor de rotação: 70 ticks de CPU em 60 s (1,2% de um núcleo) com INTERVAL=1, 14 com INTERVAL=5 e 7 com INTERVAL=10 (mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido sem GPU, com arquivos falsos no lugar do hwmon (a nuvem não tem sensores), rodando o fancontrol 3.6 do Ubuntu sem mudança; cada volta do laço chama sed e sleep. Com AVERAGE de 2 ou 3 a curva continua suave. O CoolerControl (item 90) é a alternativa com interface.

#### 685. ffmpeg com -ss antes do -i
**Categoria:** ferramentas · **Componente:** ffmpeg · **Esforço:** baixo · **Risco:** baixo

Nos scripts que tiram um quadro ou cortam a partir de um ponto do vídeo, pôr -ss antes do -i, pra o ffmpeg pular direto pro ponto em vez de decodificar tudo até lá.

**Ganho:** Vídeo 1080p de 2 minutos, um quadro aos 100 s: 9.309 ms com -ss depois do -i contra 110 ms com -ss antes (85 vezes).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Desde o ffmpeg 2.1 o -ss antes do -i já cai no quadro certo; só muda o -to, que passa a contar a partir do ponto.

#### 686. ffmpegthumbnailer pras miniaturas de vídeo do gerenciador de arquivos
**Categoria:** desktop · **Componente:** ffmpegthumbnailer contra ffmpeg · **Esforço:** baixo · **Risco:** baixo

Usar o ffmpegthumbnailer como gerador de miniaturas de vídeo (pelo tumbler ou pelo .thumbnailer do gerenciador de arquivos).

**Ganho:** Vídeo 1080p de 2 minutos, miniatura de 256 px: 59,5 ms e 53 MB contra 217 ms e 93 MB com ffmpeg direto (3,6 vezes mais rápido, 43% menos RAM).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Numa pasta de gravações de jogo, a primeira abertura gera dezenas de miniaturas de uma vez.

#### 687. zip sem comprimir JPEG e MP4
**Categoria:** ferramentas · **Componente:** Info-ZIP zip · **Esforço:** baixo · **Risco:** baixo

Ao zipar pasta de fotos, vídeos ou mods, usar zip -n .jpg:.png:.mp4:.mkv:.webp:.zip pra só guardar o que já vem comprimido.

**Ganho:** Pasta de 17 MB com 6 vídeos e 6 fotos: 461 ms no padrão contra 65 ms com -n (7 vezes), com o zip 4,8% maior.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Fotos e vídeos sintéticos; com foto de câmera de verdade a diferença de tamanho costuma ser ainda menor.

#### 688. lmodern junto com T1 no LaTeX
**Categoria:** ferramentas · **Componente:** TeX Live · **Esforço:** baixo · **Risco:** baixo

Pôr \usepackage{lmodern} sempre que usar \usepackage[T1]{fontenc}, ou instalar o cm-super.

**Ganho:** Sem isso o pdflatex gera fontes em bitmap: a primeira compilação levou 1,63 s criando as fontes, e o PDF saiu com fontes Type 3 sem Unicode, que ficam borradas no zoom e não copiam acento direito. Com lmodern: fontes Type 1 em vetor, com Unicode, desde a primeira vez.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O PDF fica maior (83 contra 11 KB num exemplo de uma linha) porque leva as fontes de verdade.

#### 689. mutool draw pra prévia e miniatura de PDF
**Categoria:** ferramentas · **Componente:** MuPDF contra Poppler e ImageMagick · **Esforço:** baixo · **Risco:** baixo

Gerar a imagem da primeira página de PDF (miniatura, prévia, slide) com mutool draw.

**Ganho:** Relatório de 22 páginas, página 1 a 100 dpi: mutool 30 ms e 15 MB, pdftoppm 144 ms e 20 MB, ImageMagick 203 ms e 33 MB (4,8 vezes mais rápido que o pdftoppm).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pra tirar texto do PDF, ver o item do mutool draw -F txt.

#### 690. mediainfo pra ler duração e formato nos scripts
**Categoria:** ferramentas · **Componente:** mediainfo contra ffprobe e exiftool · **Esforço:** baixo · **Risco:** baixo

Nos scripts que leem duração, resolução ou codec de vídeo e áudio, usar mediainfo --Inform no lugar do ffprobe.

**Ganho:** Duração de um MP4: mediainfo 13,5 ms e 15 MB, ffprobe 52 ms e 52 MB, exiftool 99 ms (o -fast2 do exiftool quase não muda: 94 ms).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pra informação de fluxo detalhada, o ffprobe continua mais completo.

#### 691. -thumbnail no lugar de -resize no ImageMagick
**Categoria:** desempenho · **Componente:** ImageMagick · **Esforço:** baixo · **Risco:** baixo

Nos scripts que reduzem imagem com ImageMagick, usar -thumbnail, que já tira os perfis e metadados no caminho.

**Ganho:** Foto de 4000x3000 reduzida pra 400 px: 205 contra 122 ms (40% menos). Com o -define jpeg:size do item 357 junto, 33 ms e 20 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Tira o EXIF da miniatura, o que normalmente é o que se quer numa prévia.

#### 692. qpdf --show-npages pra contar páginas de PDF
**Categoria:** ferramentas · **Componente:** qpdf contra pypdf e pdfinfo · **Esforço:** baixo · **Risco:** baixo

Nos scripts que só precisam do número de páginas, usar qpdf --show-npages no lugar de abrir o PDF em Python.

**Ganho:** Relatório de 22 páginas: qpdf 5,8 ms, mutool info 6,6 ms, pdfinfo 13,4 ms e pypdf 187 ms com 45 MB (32 vezes mais rápido que o pypdf).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Em laço sobre uma pasta de apostilas a diferença soma segundos.

### Ganhos pequenos (693 em diante)

#### 693. Compilador C1 só (TieredStopAtLevel=1) em ferramenta Java curta
**Categoria:** desempenho · **Componente:** OpenJDK 21 · **Esforço:** baixo · **Risco:** baixo

Pra comando Java que roda poucos segundos, somar -XX:TieredStopAtLevel=1.

**Ganho:** Mesmo programa: 134 contra 115 ms (14% menos); junto com SerialGC, 114 ms e 54 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Em programa que roda minutos o código fica mais lento, porque o C2 nunca entra.

#### 694. PNG sem canal alfa no Inkscape quando o fundo é opaco
**Categoria:** desktop · **Componente:** Inkscape · **Esforço:** baixo · **Risco:** baixo

Exportar com --export-png-color-mode=RGB_8 o desenho que tem fundo cheio, já que o canal de transparência não serve pra nada nele.

**Ganho:** Desenho de 1600x1000: 3,11 contra 3,47 MB (10% menor) e 2.285 contra 2.456 ms (7% mais rápido).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só vale com fundo opaco; ícone e figura com transparência precisam do RGBA_8. Desligar o pontilhado (dithering) não mudou nada aqui.

#### 695. Persistent data no Cycles ao renderizar animação
**Categoria:** desempenho · **Componente:** Blender Cycles · **Esforço:** baixo · **Risco:** baixo

Ligar Render Properties > Performance > Persistent Data ao renderizar uma sequência, pra o Cycles não remontar a cena a cada quadro.

**Ganho:** 6 quadros: 3.160 contra 3.471 ms (9% menos).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Ganha mais com cena pesada e quadros rápidos; custa RAM porque a cena fica carregada entre um quadro e outro.

#### 696. Pasta inteira numa chamada do darktable-cli
**Categoria:** desempenho · **Componente:** darktable-cli · **Esforço:** baixo · **Risco:** baixo

Exportar uma pasta passando o diretório e o padrão de nome, como darktable-cli pasta/ saida/$(FILE_NAME).jpg, em vez de chamar uma vez por arquivo.

**Ganho:** 5 fotos de 24 MP: 16.552 contra 18.543 ms (11% menos).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** A RAM de pico sobe um pouco (1.202 contra 1.018 MB). No RawTherapee a mesma ideia quase não ganha (4%).

#### 697. Fundo de cor sólida pelo próprio niri, sem swaybg
**Categoria:** memória · **Componente:** niri + swaybg · **Esforço:** baixo · **Risco:** baixo

Quando o fundo for uma cor só (como o #050505 do tema do Nula), usar a opção background-color do niri e não subir o swaybg no login.

**Ganho:** swaybg parado: 8,2 MB de RSS com imagem e 6,2 MB (1,3 a 2,7 MB de PSS) só com cor; sem ele, nada e um processo a menos no login (mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido num compositor sem tela, sem GPU. Ganho pequeno em números absolutos; vale porque não custa nada. Com papel de parede de verdade o swaybg continua sendo o mais leve.

#### 698. Relógio da barra sem segundos
**Categoria:** energia · **Componente:** waybar (clock) · **Esforço:** baixo · **Risco:** baixo

No config padrão da barra do Nula, relógio no formato %H:%M com interval 60.

**Ganho:** waybar com %H:%M:%S e interval 1: 4 ticks de CPU em 30 s na barra mais 1 a 2 no compositor; com %H:%M e interval 60, 0 e 0 (mediana de 3).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido num compositor sem tela, sem GPU. É pouco (cerca de 0,2% de um núcleo), mas cada segundo também acorda a GPU pra redesenhar a barra num compositor real.

#### 699. fuzzel sem ícones (-I) no menu dos scripts
**Categoria:** desktop · **Componente:** fuzzel · **Esforço:** baixo · **Risco:** baixo

Chamar fuzzel -I nos menus de script (energia, área de transferência, perfis do nula-gamer), onde ícone não ajuda.

**Ganho:** Tela pronta em 18,1 contra 32,7 ms (45% menos), com 12,4 contra 12,9 MB, num compositor sway sem tela e sem GPU.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** No lançador de aplicativos os ícones ajudam a achar; lá vale manter.

#### 700. file --mime-type nos scripts, não xdg-mime query filetype
**Categoria:** ferramentas · **Componente:** file contra xdg-utils · **Esforço:** baixo · **Risco:** baixo

Nos scripts que decidem o que fazer pelo tipo do arquivo, usar file --mime-type -b no lugar de xdg-mime query filetype.

**Ganho:** Foto JPEG: 2,8 contra 16,6 ms (6 vezes).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O xdg-mime é um script de shell que tenta várias ferramentas antes de chegar ao file; só pesa em laço sobre muitos arquivos.

## 701 a 800: programação em C e C++, Python, JS e TypeScript, Java, Go e Rust

#### 701. clangd sem índice em segundo plano pros treinos de arquivo único
**Categoria:** memória · **Componente:** clangd · **Esforço:** baixo · **Risco:** baixo

Pra pasta de exercícios soltos de C++, rodar o clangd com --background-index=false (ou Index: Background: Skip no .clangd), e deixar o índice ligado só nos projetos com várias unidades.

**Ganho:** Abrindo um .cpp do yaml-cpp: 198 MB de RSS sem índice contra 610 MB com o índice do projeto inteiro (3 vezes menos), 1o diagnóstico em 0,45 s nos dois, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Sem índice, ir pra definição e achar usos só enxergam os arquivos abertos. Com o índice já salvo em disco o clangd reabre usando 267 MB.

#### 702. clangd no lugar do ccls pra indexar o projeto
**Categoria:** ferramentas · **Componente:** clangd contra ccls · **Esforço:** baixo · **Risco:** baixo

Usar o clangd como servidor de linguagem padrão de C e C++ no editor do Nula, com o índice em disco que ele já faz sozinho.

**Ganho:** Índice inteiro do yaml-cpp (52 unidades, 4 threads): 10,9 s no clangd contra 17,4 s no ccls (1,6 vezes), e cache de 3,4 MB contra 33 MB do ccls; mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O ccls gasta menos RAM: 204 MB depois de indexar contra 610 MB do clangd, e 175 contra 267 MB ao reabrir com cache. Se a RAM do editor apertar, vale o ccls ou o item do clangd sem índice.

#### 703. AddressSanitizer no lugar do Valgrind pra achar erro de memória
**Categoria:** ferramentas · **Componente:** g++ -fsanitize=address contra valgrind memcheck · **Esforço:** baixo · **Risco:** baixo

Pra caçar leitura fora do bloco, uso depois de liberar e parecidos, compilar com -g -fsanitize=address em vez de rodar o programa inteiro dentro do valgrind.

**Ganho:** Programa de treino (map de 300 mil strings) com leitura além do bloco no fim: ASan com -O1 achou em 542,5 ms e 81 MB contra 12.686,5 ms e 127 MB no valgrind memcheck (23 vezes mais rápido), mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Precisa recompilar; o valgrind ainda serve pra binário que você não pode recompilar. No clang o ASan pede o pacote do compiler-rt.

#### 704. ASan com -O1, não com -O0
**Categoria:** compilador · **Componente:** g++ -fsanitize=address · **Esforço:** baixo · **Risco:** baixo

Nas builds com AddressSanitizer usar -O1 -g -fno-omit-frame-pointer, que é o que a documentação do ASan recomenda, em vez de -O0.

**Ganho:** Mesmo programa de treino sem erro: 501,1 ms com ASan -O1 contra 946,7 ms com ASan -O0 (1,9 vez mais rápido); achando o erro, 542,5 contra 1.011,6 ms. Mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O relatório continua com arquivo e linha certos; uma ou outra variável local pode aparecer como otimizada no gdb.

#### 705. LeakSanitizer sozinho pra caçar vazamento
**Categoria:** ferramentas · **Componente:** g++ -fsanitize=leak contra valgrind · **Esforço:** baixo · **Risco:** baixo

Quando a dúvida é só vazamento de memória, compilar com -fsanitize=leak, que avisa no fim do programa o que ficou sem free ou delete.

**Ganho:** Programa de treino com um new[] perdido: LSan achou em 329,8 ms contra 12.636,5 ms do valgrind --leak-check=full (38 vezes); sem erro roda em 222,9 ms contra 477,9 ms do ASan completo. Mediana de 3 a 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Não acha acesso fora do bloco; pra isso é o ASan, que já inclui o LSan.

#### 706. UBSan sozinho no dia a dia, ASan quando suspeitar de memória
**Categoria:** compilador · **Componente:** g++ -fsanitize=undefined · **Esforço:** baixo · **Risco:** baixo

Deixar -fsanitize=undefined nas builds de teste do dia a dia pra pegar estouro de int com sinal, shift inválido e divisão por zero, e juntar o ASan só quando for caçar erro de memória.

**Ganho:** Programa de treino em -O2: 244,8 ms só com UBSan contra 656,9 ms com ASan e UBSan juntos (2,7 vezes) e 175,3 ms sem nada; o estouro de int foi achado só pelo UBSan, o valgrind não vê esse erro. Mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Durante as medições um laço com i * 7919 estourando int virou laço infinito no -O2, exatamente o tipo de erro que o UBSan mostra na hora.

#### 707. _GLIBCXX_ASSERTIONS nas builds de treino
**Categoria:** compilador · **Componente:** libstdc++ · **Esforço:** baixo · **Risco:** baixo

Compilar os treinos e testes com -D_GLIBCXX_ASSERTIONS, que confere índice de vector, string e array e aborta com mensagem clara, em vez de usar o modo pesado _GLIBCXX_DEBUG.

**Ganho:** vector[] além do size mas dentro da capacidade: ASan e valgrind não acharam, as asserções acharam. Custo em -O2: 183,6 contra 175,3 ms (5%), contra 196,9 ms do _GLIBCXX_DEBUG e 477,9 ms do ASan. Mediana de 3 a 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O Ubuntu e o Fedora já ligam isso nos pacotes; o _GLIBCXX_DEBUG muda o tamanho dos contêineres e exige recompilar tudo junto.

#### 708. ThreadSanitizer no lugar do helgrind e do drd
**Categoria:** ferramentas · **Componente:** g++ -fsanitize=thread contra valgrind · **Esforço:** baixo · **Risco:** baixo

Pra achar corrida de dados em programa com threads, compilar com -O1 -g -fsanitize=thread em vez de rodar no helgrind ou no drd.

**Ganho:** Duas threads mexendo num contador sem trava: TSan achou em 320,0 ms (5 de 5 vezes) contra 12.048,0 ms no helgrind e 11.163,9 ms no drd (38 vezes mais rápido que o helgrind). Mediana de 3 a 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Não dá pra juntar TSan com ASan na mesma build. Corrida que quase nunca se sobrepõe no tempo pode escapar; na primeira versão do teste, sem sobreposição, achou em 2 de 5.

#### 709. heaptrack no lugar do massif pra ver quem gasta memória
**Categoria:** ferramentas · **Componente:** heaptrack contra valgrind massif · **Esforço:** baixo · **Risco:** baixo

Pra descobrir onde o programa aloca memória, rodar heaptrack ./programa e abrir com heaptrack_print ou heaptrack_gui, em vez do valgrind --tool=massif.

**Ganho:** Programa de treino em -O2 (178,4 ms sozinho): 457,1 ms no heaptrack contra 1.127,0 ms no massif (2,5 vezes), mediana de 3; o heaptrack ainda mostra o pico (21,6 MB) por pilha de chamada.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Não precisa recompilar; com -g as pilhas saem com arquivo e linha.

#### 710. perf no lugar do callgrind pra achar a função lenta
**Categoria:** ferramentas · **Componente:** perf contra valgrind callgrind · **Esforço:** baixo · **Risco:** baixo

Pra saber onde o programa gasta tempo, usar perf record -g e perf report (com -fno-omit-frame-pointer) em vez do callgrind.

**Ganho:** Programa de treino: perf record com relatório em 1.266,3 ms contra 3.583,7 ms do callgrind com callgrind_annotate (2,8 vezes); com --no-bpf-event, 531,4 ms (6,7 vezes). Mediana de 3 a 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O callgrind conta instrução exata e serve pra comparar duas versões sem ruído; o perf amostra, então programa de menos de 1 s dá poucas amostras.

#### 711. perf record com --no-bpf-event
**Categoria:** ferramentas · **Componente:** perf · **Esforço:** baixo · **Risco:** baixo

Pôr --no-bpf-event no alias de perf record do Nula, porque quase nunca se perfila programa BPF no dia a dia.

**Ganho:** perf record de um programa vazio: 1.155,8 ms contra 149,4 ms com --no-bpf-event (7,7 vezes); no programa de treino, perfil e relatório caíram de 1.266,3 para 531,4 ms. Mediana de 3 a 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O custo fixo vem de ler os programas BPF carregados no kernel; numa máquina com poucos (o Nula sem systemd) pode ser bem menor que nesta nuvem.

#### 712. inferno no lugar do flamegraph.pl
**Categoria:** ferramentas · **Componente:** inferno contra FlameGraph em perl · **Esforço:** baixo · **Risco:** baixo

Gerar flamegraph com inferno-collapse-perf e inferno-flamegraph (instalados pelo cargo ou pacote) em vez dos scripts em perl.

**Ganho:** Mesmas 256 pilhas dobradas: 11,8 ms no inferno-flamegraph contra 68,0 ms no flamegraph.pl (5,8 vezes), com SVG de 173 KB contra 372 KB; o collapse de um perf script de 42 MB levou 95,4 ms. Mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com github bloqueado aqui o stackcollapse-perf.pl não pôde ser medido; o perl comparado é o flamegraph.pl que vem no NYTProf. O tempo grande de verdade é o perf script.

#### 713. gdb-add-index nos binários grandes de debug
**Categoria:** ferramentas · **Componente:** gdb · **Esforço:** baixo · **Risco:** baixo

Rodar gdb-add-index no executável de debug que você abre muitas vezes no gdb (ou linkar com -Wl,--gdb-index no lld), pra o gdb não montar o índice de símbolos a cada abertura.

**Ganho:** Executável de testes do yaml-cpp (24 MB, -O0 -g), abrir e pôr um breakpoint: 239,9 ms e 63 MB com índice contra 299,1 ms e 83 MB sem (20% menos tempo, 24% menos RAM). Mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O binário cresceu de 24,0 para 27,8 MB; o ganho cresce com o tamanho do programa. O lldb não usa esse índice.

#### 714. gdb no lugar do lldb pra depurar no Nula
**Categoria:** ferramentas · **Componente:** gdb contra lldb · **Esforço:** baixo · **Risco:** baixo

Deixar o gdb como depurador padrão de C e C++ (também no editor), mesmo nos binários feitos com clang.

**Ganho:** Executável de testes do yaml-cpp, abrir e pôr breakpoint em YAML::Load: 299,1 ms e 83 MB no gdb contra 420,0 ms e 158 MB no lldb (29% menos tempo, metade da RAM). Mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O lldb ainda é útil com o CodeLLDB do VS Code; no ESP32 o depurador do ESP-IDF já é um gdb.

#### 715. -Og no lugar de -O0 pra depurar programa que demora
**Categoria:** compilador · **Componente:** g++ -Og · **Esforço:** baixo · **Risco:** baixo

Nas builds de depuração de programa que faz muita conta ou roda testes grandes, usar -Og -g em vez de -O0 -g.

**Ganho:** Programa de treino: 188,1 ms em -Og contra 346,5 ms em -O0 (1,8 vez), compilando em 399,4 contra 366,7 ms; os testes do yaml-cpp rodaram em 231,6 contra 796,2 ms (3,4 vezes). O gdb ainda mostrou as variáveis do laço. Mediana de 3 a 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Em código cheio de template a compilação pesa: a build com testes do yaml-cpp foi de 18,3 s para 46,4 s. Pra arquivo de exercício pequeno não faz diferença.

#### 716. cppcheck como checagem rápida antes do clang-tidy
**Categoria:** ferramentas · **Componente:** cppcheck contra clang-tidy · **Esforço:** baixo · **Risco:** baixo

Rodar cppcheck --project=compile_commands.json -j4 a cada salvar ou no pre-commit, e deixar o clang-tidy pro commit ou pra integração contínua.

**Ganho:** 29 fontes do yaml-cpp: 967,5 ms e 20 MB no cppcheck -j4 contra 15.271,4 ms e 175 MB no clang-tidy com 4 jobs (16 vezes); com -j4 contra -j1 o cppcheck caiu de 3.414 para 2.421 ms. Mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Os dois acham coisas diferentes: o cppcheck achou referência a variável local retornada e membro sem iniciar no construtor de cópia; o clang-tidy achou conversões estreitas e switch sem default.

#### 717. clang-tidy com checagens escolhidas, não o padrão do analisador
**Categoria:** ferramentas · **Componente:** clang-tidy · **Esforço:** baixo · **Risco:** baixo

Pôr um .clang-tidy no modelo de projeto do Nula com Checks: '-*,bugprone-*,performance-*' (e mais o que quiser), em vez de rodar com o padrão, que é só o clang-analyzer.

**Ganho:** 29 fontes do yaml-cpp com 4 jobs: 15.271,4 ms e 24 avisos úteis com bugprone e performance contra 26.834,6 ms e 0 avisos no padrão (1,8 vez mais rápido). Mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O analisador estático do clang acha caminhos de erro mais profundos; vale rodar ele de vez em quando, não a cada salvar.

#### 718. run-clang-tidy com vários jobs
**Categoria:** ferramentas · **Componente:** run-clang-tidy · **Esforço:** baixo · **Risco:** baixo

Rodar o clang-tidy no projeto inteiro pelo run-clang-tidy -j $(nproc) em vez de chamar clang-tidy arquivo por arquivo.

**Ganho:** 29 fontes do yaml-cpp, checagens bugprone e performance: 15.271,4 ms com -j 4 contra 42.889,2 ms com -j 1 (2,8 vezes). Mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Cada job gasta cerca de 175 MB; no Ryzen de 12 threads com jogo aberto, limitar a uns 6 jobs.

#### 719. json_fwd.hpp nos cabeçalhos que só citam o nlohmann::json
**Categoria:** compilador · **Componente:** nlohmann-json · **Esforço:** baixo · **Risco:** baixo

Nos .h e .hpp que só recebem ou devolvem json por referência, incluir <nlohmann/json_fwd.hpp> e deixar o json.hpp completo só nos .cpp que usam o objeto.

**Ganho:** Unidade que só declara uma função com const nlohmann::json&: 215,2 ms e 61 MB com json_fwd.hpp contra 985,7 ms e 190 MB com json.hpp (4,6 vezes), mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O ganho se repete em cada .cpp que inclui esse cabeçalho; não muda nada no programa final.

#### 720. libfmt compilada no lugar de header-only e de std::format
**Categoria:** compilador · **Componente:** fmt · **Esforço:** baixo · **Risco:** baixo

Usar fmt linkando com -lfmt (pacote fmt-devel) em vez de FMT_HEADER_ONLY, e preferir ela ao std::format do gcc enquanto o tempo de compilação importar.

**Ganho:** Programa pequeno com fmt::format e fmt::print: 444,4 ms e 89 MB com -lfmt contra 1.533,7 ms e 156 MB header-only (3,5 vezes) e 1.012,6 ms com std::format do gcc 13; o executável caiu de 335 KB para 18 KB. Mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** No ESP32 o fmt header-only pode ser mais prático; o std::print do C++23 ainda não está no gcc 13.

#### 721. '\n' no lugar de std::endl em saída grande
**Categoria:** desempenho · **Componente:** C++ (iostream) · **Esforço:** baixo · **Risco:** baixo

Nos programas de treino que imprimem muito, terminar a linha com '\n' e usar std::endl só quando precisar esvaziar o buffer na hora; em programa de juiz online, somar std::ios::sync_with_stdio(false).

**Ganho:** Imprimir 1 milhão de números: 56,0 ms com '\n' contra 359,9 ms com std::endl (6,4 vezes) num arquivo, e 44,5 contra 1.196,1 ms num pipe (27 vezes); o sync_with_stdio(false) tirou mais 13% (48,5 ms). Mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com sync_with_stdio(false) não misture printf e cout no mesmo programa.

#### 722. g++ -fsyntax-only no atalho de checar do editor
**Categoria:** compilador · **Componente:** g++ · **Esforço:** baixo · **Risco:** baixo

Pra conferir erro de compilação enquanto escreve (atalho do editor ou script de treino), chamar g++ -fsyntax-only em vez de compilar e linkar.

**Ganho:** Programa de treino: 203,8 ms com -fsyntax-only contra 404,6 ms compilando com -O0 -g e 452,5 ms com -O2 (2 vezes), mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Não pega erro de link (função declarada e não definida); o clangd já faz isso sozinho no editor.

#### 723. reserve no vector quando já sabe o tamanho
**Categoria:** desempenho · **Componente:** C++ (std::vector) · **Esforço:** baixo · **Risco:** baixo

Quando o número de elementos é conhecido antes do laço, chamar v.reserve(n) antes dos push_back.

**Ganho:** 20 vezes 2 milhões de push_back em -O2: 40,4 ms e 12 MB com reserve contra 155,9 ms e 19 MB sem (3,9 vezes), mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Não chame reserve dentro do laço a cada elemento, que piora em vez de melhorar.

#### 724. unordered_map com reserve no lugar de map quando não precisa de ordem
**Categoria:** desempenho · **Componente:** C++ (contêineres) · **Esforço:** baixo · **Risco:** baixo

Pra contar ou buscar por chave sem precisar percorrer em ordem, usar std::unordered_map com reserve(n) em vez de std::map.

**Ganho:** 1 milhão de inserções e 1 milhão de buscas de int em -O2: 109,4 ms e 42 MB com unordered_map contra 383,6 ms e 49 MB com map (3,5 vezes), mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Se precisar das chaves em ordem ou de lower_bound, o map continua sendo o certo.

#### 725. pytest-xdist com -n 4 nas suítes de testes pesados
**Categoria:** ferramentas · **Componente:** pytest-xdist · **Esforço:** baixo · **Risco:** baixo

Rodar a suíte com pytest -n 4 (ou -n auto) quando os testes forem pesados, como os que usam Hypothesis, e deixar em série as suítes de milhares de testes minúsculos.

**Ganho:** Suíte do attrs (Hypothesis): 11.114 ms em série contra 7.030 ms com -n 4, 1,6 vez mais rápido, mediana de 3. No click, 5.664 contra 4.997 ms (12%), mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Na suíte do packaging (64 mil testes de menos de 1 ms) o ganho foi só de 40,3 para 35,4 s, porque cada processo coleta tudo de novo, e a RAM somada sobe. Nunca usar --dist loadfile nessa suíte: foi pra 149 s.

#### 726. coverage.py com COVERAGE_CORE=sysmon em código que faz conta
**Categoria:** ferramentas · **Componente:** coverage.py · **Esforço:** baixo · **Risco:** baixo

No Python 3.12 ou mais novo, rodar o coverage com COVERAGE_CORE=sysmon (sys.monitoring da PEP 669) quando o código medido for pesado em laço Python.

**Ganho:** Laço em Python puro (parse e ordenação de 60 mil versões com packaging): 518 ms sem coverage, 1.429 ms com o núcleo ctrace e 618 ms com sysmon, ou seja, 2,3 vezes mais rápido e custo extra de 19% contra 176%, mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Na suíte do click e do attrs, onde o tempo é quase todo do próprio pytest, não mudou nada (8.631 contra 8.730 ms e 16,6 contra 16,6 s). Com --branch no 3.13 o sysmon perde a vantagem (veja o item da cobertura de ramos).

#### 727. Cobertura de ramos só no CI, de linha no dia a dia
**Categoria:** ferramentas · **Componente:** coverage.py · **Esforço:** baixo · **Risco:** baixo

No dia a dia rodar coverage só de linha com sysmon e deixar --branch pro CI ou pro relatório final, enquanto o sistema estiver no Python 3.13.

**Ganho:** Mesmo laço do item do sysmon: com sysmon, 618 ms só de linha contra 1.476 ms com --branch, 2,4 vezes mais rápido, mediana de 5. Com ctrace a diferença é menor (1.429 contra 1.668 ms).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** No Python 3.14 o sysmon passa a medir ramos sem cair no caminho lento; reavaliar ao trocar de versão.

#### 728. Manter o .mypy_cache entre execuções
**Categoria:** ferramentas · **Componente:** mypy · **Esforço:** baixo · **Risco:** baixo

Não limpar o .mypy_cache no hook de commit, no Makefile nem no CI (guardar como cache do CI) e não usar --cache-dir=/dev/null.

**Ganho:** rich (100 arquivos, 38,5 mil linhas): 5.374 ms frio contra 204 ms com cache e sem mudança (26 vezes) e 994 ms depois de mexer em console.py, que muitos módulos importam (5,4 vezes), mediana de 3 a 5; RSS de 283 contra 61 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O cache do rich ocupa poucos MB. --sqlite-cache não mudou nada aqui (217 contra 204 ms).

#### 729. dmypy no lugar do mypy quando checa toda hora
**Categoria:** ferramentas · **Componente:** mypy (dmypy) · **Esforço:** baixo · **Risco:** baixo

No editor ou no laço de salvar e checar, usar dmypy run ou dmypy check, que mantém o projeto carregado num processo, em vez de chamar mypy a cada vez.

**Ganho:** rich, depois de mexer em console.py: 994 ms com mypy e cache quente contra 269 ms com dmypy, 3,7 vezes mais rápido, mediana de 5; sem mudança, 204 contra 116 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O daemon fica com 343 MB de RSS parado com o rich carregado; vale pra sessão de trabalho, não pra deixar ligado sempre. Parar com dmypy stop.

#### 730. Empacotar o mypy compilado com mypyc
**Categoria:** compilador · **Componente:** mypy · **Esforço:** médio · **Risco:** baixo

No pacote mypy do Nula, compilar com MYPY_USE_MYPYC=1 (como o wheel do PyPI) em vez de instalar a versão Python pura.

**Ganho:** mypy 2.4.1 no rich, sem cache: 4.907 ms compilado contra 7.916 ms puro, 1,6 vez mais rápido, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O compilado usou mais RAM no pico (283 contra 119 MB) e o build do pacote fica bem mais longo. Conferir como o template do Void constrói hoje.

#### 731. jedi-language-server mais ruff server no editor no lugar do basedpyright
**Categoria:** desktop · **Componente:** servidor de linguagem Python · **Esforço:** baixo · **Risco:** baixo

No editor, usar jedi-language-server pra completar e ir pra definição e ruff server pra lint e formatação, deixando pyright ou basedpyright pra quando precisar de checagem de tipos no editor.

**Ganho:** Abrindo rich/console.py: basedpyright (pip) com 463 MB e diagnóstico em 2,2 a 3,9 s; pyright com 338 MB; jedi-language-server com 106 MB e completion em 413 ms; ruff server com 23 MB e diagnóstico em 21 ms. Jedi mais ruff somam 129 MB, 3,6 vezes menos que o basedpyright, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Jedi não checa tipos. O ty server ficou em 62 MB e 153 ms de diagnóstico, mas não devolveu itens de completion no teste. O pylsp gasta o mesmo que o jedi (110 MB).

#### 732. basedpyright pelo npm com o node do sistema
**Categoria:** armazenamento · **Componente:** basedpyright · **Esforço:** baixo · **Risco:** baixo

Instalar basedpyright (e pyright) pelo npm usando o node que o sistema já tem, em vez do pacote do pip que traz o próprio Node.

**Ganho:** Disco: 46 MB pelo npm contra 281 MB pelo pip (77 MB do basedpyright mais 204 MB do nodejs_wheel). RAM do servidor de linguagem com rich/console.py: 319 contra 463 MB, mediana de 3. Checagem do rich na linha de comando: 7,98 contra 7,26 s, sem diferença real.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Parte da diferença de RAM pode vir da versão do Node (22 do sistema contra 24 embutido). Só vale se o Node já estiver instalado por outro motivo.

#### 733. pylint com -j 0 onde ele continuar
**Categoria:** ferramentas · **Componente:** pylint · **Esforço:** baixo · **Risco:** baixo

Nos projetos que ainda precisam do pylint pelas checagens que o ruff não faz, rodar com -j 0 (ou jobs=0 no pylintrc) pra usar todos os núcleos.

**Ganho:** Pacote rich (erros e avisos): 14.567 ms com -j 1 contra 5.370 ms com -j 4, 2,7 vezes mais rápido, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Cada processo carrega a própria cópia do astroid; em projeto pequeno o ganho some.

#### 734. py-spy no lugar do cProfile pra achar gargalo
**Categoria:** ferramentas · **Componente:** py-spy · **Esforço:** baixo · **Risco:** baixo

Pra descobrir onde um script Python gasta tempo, usar py-spy record (ou py-spy top num processo rodando) em vez de python -m cProfile.

**Ganho:** Laço de 2 s em Python puro: 2.065 ms sem perfilador, 2.155 ms com py-spy a 100 Hz (4% a mais) e 8.015 ms com cProfile (3,9 vezes), mediana de 5. pyinstrument ficou em 6.214 ms e scalene em 3.113 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** py-spy precisa de ptrace (root, CAP_SYS_PTRACE ou ptrace_scope 0). cProfile continua útil pra contar chamadas exatas.

#### 735. memray no lugar do tracemalloc pra perfil de memória
**Categoria:** ferramentas · **Componente:** memray · **Esforço:** baixo · **Risco:** baixo

Pra ver quem aloca memória num script Python, usar memray run em vez de ligar o tracemalloc.

**Ganho:** Mesmo laço de 2 s: 10.414 ms e 172 MB com -X tracemalloc contra 4.610 ms e 91 MB com memray, 2,3 vezes mais rápido e metade da RAM, mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O arquivo de captura do memray pode ficar grande em programa longo; usar --aggregate. Só Linux e macOS.

#### 736. breakpoint() no código em vez de rodar tudo sob python -m pdb
**Categoria:** ferramentas · **Componente:** pdb · **Esforço:** baixo · **Risco:** baixo

Pra depurar um ponto de um script longo, pôr breakpoint() na linha e rodar normal, em vez de abrir o script inteiro com python -m pdb e marcar o breakpoint por lá.

**Ganho:** Laço de 2 s com parada na última linha: 18.102 ms sob python -m pdb com breakpoint marcado contra 2.053 ms com breakpoint() no código, 8,8 vezes mais rápido, mediana de 3 a 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Vale no Python 3.13, onde o pdb rastreia cada linha com settrace enquanto há breakpoint marcado. Lembrar de tirar o breakpoint() antes do commit (o ruff tem a regra T100).

#### 737. Não exportar PYTHONDONTWRITEBYTECODE no ambiente de desenvolvimento
**Categoria:** ferramentas · **Componente:** Python · **Esforço:** baixo · **Risco:** baixo

Tirar PYTHONDONTWRITEBYTECODE=1 do perfil do shell e dos arquivos de ambiente de desenvolvimento, deixando só em contêiner descartável.

**Ganho:** Suíte do click no estado estável: 7.787 ms sem gravar .pyc contra 5.790 ms gravando (26% menos tempo gravando), mediana de 5; importar rich.console, table e syntax: 148 contra 93 ms, mediana de 7.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com a variável ligada, o pytest também não guarda as asserções reescritas e recompila tudo a cada rodada. Complementa o item do UV_COMPILE_BYTECODE, que trata dos .pyc dos pacotes instalados.

#### 738. venv sem pip embutido
**Categoria:** ferramentas · **Componente:** venv · **Esforço:** baixo · **Risco:** baixo

Criar ambientes com python -m venv --without-pip e instalar com o pip do sistema usando pip --python caminho/do/venv (ou com uv), em vez de copiar o pip pra cada venv.

**Ganho:** Criar um venv: 2.792 ms e 16 MB com pip contra 53 ms e 56 KB com --without-pip, 53 vezes mais rápido, mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** pip --python precisa do pip 22.3 ou mais novo. Ferramentas que esperam venv/bin/pip quebram; nesse caso, chamar o pip do sistema.

#### 739. venv com --system-site-packages pros pacotes científicos
**Categoria:** armazenamento · **Componente:** venv · **Esforço:** baixo · **Risco:** médio

Nos projetos da escola que usam numpy, scipy, matplotlib e pillow, instalar esses pelo xbps e criar o venv com --system-site-packages, instalando no venv só o que faltar.

**Ganho:** venv com numpy, scipy, matplotlib e pillow: 321 MB e 11,6 s com pip (wheels já no cache, mediana de 3) e 248 MB com uv em modo cópia, contra 84 KB e 49 ms com --system-site-packages.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** As versões ficam presas às do sistema; projeto que precisa de outra versão instala dentro do venv, que tem prioridade. Atualizar o sistema pode mudar a versão debaixo do projeto.

#### 740. REPL do Python 3.13 ou ptpython no lugar do IPython pra conta rápida
**Categoria:** ferramentas · **Componente:** Python REPL · **Esforço:** baixo · **Risco:** baixo

Pra conta rápida e teste de uma linha, usar o REPL novo do Python 3.13 (cores, edição de várias linhas) ou o ptpython, deixando o IPython pro trabalho longo.

**Ganho:** Abrir o REPL: 59 ms e 16 MB (REPL do 3.13) e 194 ms e 34 MB (ptpython) contra 281 ms e 38 MB (IPython), 4,8 vezes mais rápido no caso do REPL padrão, mediana de 7.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O REPL do 3.13 não tem as mágicas do IPython (%timeit e afins).

#### 741. flit_core ou hatchling no lugar do setuptools nos projetos próprios
**Categoria:** ferramentas · **Componente:** backend de build Python · **Esforço:** baixo · **Risco:** baixo

Nos pacotes Python puros do Dani e do Nula, usar flit_core ou hatchling como build-backend no pyproject em vez do setuptools.

**Ganho:** Wheel de um pacote com 100 arquivos (cópia do rich), python -m build sem isolamento: setuptools 795 ms contra flit_core 354 ms (2,2 vezes) e hatchling 403 ms (2 vezes); pdm-backend 467 ms e poetry-core 528 ms, mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pacote com extensão em C continua no setuptools (ou meson-python). Com isolamento de build, o tempo de instalar o backend pesa ainda mais contra o setuptools.

#### 742. compileall com -j 0 no gatilho de .pyc do xbps
**Categoria:** sistema · **Componente:** xbps (pycompile) · **Esforço:** baixo · **Risco:** baixo

No gatilho que gera os .pyc ao instalar pacotes Python, chamar python -m compileall com -j 0 pra usar todos os núcleos.

**Ganho:** 1.518 arquivos .py de 9 pacotes grandes: 4.382 ms com -j 1 contra 1.628 ms com -j 0, 2,7 vezes mais rápido, mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Conferir o gatilho pycompile do Void; atualizações grandes de Python (troca de versão) são onde mais aparece.

#### 743. Só .pyc de nível 0, sem opt-1 e opt-2
**Categoria:** armazenamento · **Componente:** xbps (pycompile) · **Esforço:** baixo · **Risco:** baixo

Gerar só os .pyc normais no gatilho de instalação e não os otimizados (.opt-1.pyc e .opt-2.pyc), já que nada no sistema roda com -O.

**Ganho:** Os mesmos 1.518 arquivos: 23,8 MB de .pyc de nível 0 contra 44,6 MB a mais com opt-1 e opt-2 (68,4 MB no total); tempo 1.628 contra 3.788 ms com -j 0, mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Quem rodar python -O sem os .opt-1.pyc só perde tempo de compilar na primeira vez. Conferir se o Void gera os níveis otimizados hoje.

#### 744. mypyc pros módulos tipados que fazem conta
**Categoria:** compilador · **Componente:** mypyc · **Esforço:** médio · **Risco:** baixo

Nos scripts e ferramentas próprias que já têm anotação de tipos e laço pesado (simulação de circuito, conversão de dados), compilar o módulo com mypyc e importar a extensão gerada.

**Ganho:** Simulador de somador de 16 bits feito de portas NAND, 300 mil somas: 2.923 ms em Python puro contra 298 ms compilado com mypyc, 9,8 vezes mais rápido, mesma RAM (12 MB), mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Compilar leva uns 4 s e precisa do gcc e dos cabeçalhos do Python. PyPy fez 154 ms, mas com 183 MB de RSS. Código dinâmico demais não ganha nada.

#### 745. python -m unittest nas suítes escritas em unittest
**Categoria:** ferramentas · **Componente:** unittest · **Esforço:** baixo · **Risco:** baixo

Pra rodar rápido uma suíte escrita com unittest, chamar python -m unittest em vez do pytest, deixando o pytest pro relatório completo.

**Ganho:** test_recipes do more-itertools: 6.051 ms e 87 MB com unittest contra 7.349 ms e 95 MB com pytest, 18% mais rápido, mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** A diferença é fixa (uns 1,3 s de coleta e plugins) e some em suíte longa. Não serve pra suíte com fixtures do pytest.

#### 746. Vite no lugar do webpack pra empacotar app web
**Categoria:** ferramentas · **Componente:** Vite 8 · **Esforço:** médio · **Risco:** médio

Nos projetos web novos ou migráveis (React, Vue, Svelte), usar o Vite, que no 8 empacota com rolldown e minifica com Oxc, em vez de webpack com babel-loader e terser.

**Ganho:** App React com 400 componentes: vite build em 737 ms e 353 MB contra 12.120 ms e 972 MB do webpack 5 com babel-loader, 16 vezes mais rápido e com 64% menos RAM, mediana de 5 contra 3. Saída de 607 KB contra 639 KB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Não trocar o minificador do Vite pra terser: no mesmo app foi de 889 ms pra 4.315 ms e de 349 pra 600 MB, com saída praticamente igual (609 contra 607 KB). Projeto com muito plugin de webpack sem equivalente pode ficar no Rspack (item próprio).

#### 747. Servidor de dev do Vite no lugar do webpack-dev-server
**Categoria:** ferramentas · **Componente:** Vite 8 · **Esforço:** médio · **Risco:** médio

No desenvolvimento, subir o app com o servidor do Vite, que serve os módulos sob demanda, em vez do webpack-dev-server com babel-loader.

**Ganho:** Tempo do comando até a página e todos os 416 módulos servidos: 1.355 ms com o Vite contra 5.339 ms no webpack-dev-server, 3,9 vezes mais rápido, e RSS do servidor de 302 a 308 MB contra 441 a 477 MB, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com swc-loader o webpack-dev-server cai pra 2.604 ms e 300 MB, mas isso é o ganho do SWC no lugar do Babel, que já está na lista. A medição não inclui o navegador, que não pôde ser instalado aqui.

#### 748. Rspack quando o projeto precisa continuar no formato do webpack
**Categoria:** ferramentas · **Componente:** Rspack 2 · **Esforço:** médio · **Risco:** médio

Em projeto preso a configuração, loaders e plugins de webpack, trocar o webpack pelo @rspack/core e @rspack/cli, que leem quase a mesma configuração e já trazem swc-loader e minificador nativos.

**Ganho:** Mesmo app: build de produção em 1.174 ms e 237 MB contra 12.120 ms e 972 MB do webpack com babel-loader (10 vezes mais rápido), mediana de 5 contra 3; servidor de dev pronto em 804 ms e 203 MB contra 5.339 ms e 442 MB (6,6 vezes), mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O serve precisa do pacote @rspack/dev-server à parte. O arquivo saiu maior (1.005 KB contra 639 KB sem compressão), mas com gzip ficou perto (160 KB contra 148 KB do Vite). Plugin de webpack que mexe em detalhes internos do compilador pode não funcionar.

#### 749. Cache em disco do webpack ligado
**Categoria:** ferramentas · **Componente:** webpack 5 · **Esforço:** baixo · **Risco:** baixo

Onde o webpack continuar, pôr cache: { type: 'filesystem' } na configuração e não apagar node_modules/.cache/webpack entre execuções.

**Ganho:** Build de desenvolvimento com 1 arquivo mudado: 2,4 s contra 5,65 s sem cache (2,3 vezes), mediana de 3; build de produção sem mudança: 1.534 ms e 242 MB contra 12.120 ms e 972 MB (7,9 vezes), mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Em produção com um arquivo mudado o ganho cai pra 8,1 contra 12,1 s, porque o terser minifica o pacote inteiro de novo. O cache ocupou 48 MB em disco.

#### 750. esbuild sozinho pra empacotar script pequeno
**Categoria:** ferramentas · **Componente:** esbuild · **Esforço:** baixo · **Risco:** baixo

Pra juntar um script pequeno em TypeScript com suas dependências num arquivo só (ferramenta de linha de comando, script de automação), chamar esbuild --bundle --minify --platform=node direto, sem montar webpack ou Vite.

**Ganho:** Script com lodash-es e date-fns: 125 ms e 68 MB com esbuild contra 1.933 ms e 277 MB com webpack e babel-loader, 15 vezes mais rápido, mediana de 7 contra 5. Saída de 39,5 KB contra 36,3 KB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O esbuild não checa tipos; deixar isso pro tsc. Pra app com HTML, CSS e servidor de dev, o Vite continua sendo a escolha.

#### 751. skipLibCheck ligado no tsconfig
**Categoria:** ferramentas · **Componente:** TypeScript · **Esforço:** baixo · **Risco:** baixo

Deixar "skipLibCheck": true no tsconfig dos projetos, pra o compilador não rechecar os .d.ts das dependências a cada vez.

**Ganho:** App com MUI e three no TypeScript 7.0.2: 532 ms e 204 MB contra 2.696 ms e 841 MB sem a opção (5,1 vezes mais rápido e 76% menos RAM), mediana de 5. No TypeScript 5.9: 5.255 contra 11.769 ms (2,2 vezes) e 337 contra 772 MB, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O modelo do create-vite já vem com a opção; o ganho é pros projetos antigos ou feitos à mão. Erro de tipo dentro de uma dependência deixa de aparecer, o que raramente importa.

#### 752. tsc --incremental enquanto o projeto estiver no TypeScript 5
**Categoria:** ferramentas · **Componente:** TypeScript 5.9 · **Esforço:** baixo · **Risco:** baixo

Nos projetos que ainda usam o TypeScript 5, ligar "incremental": true (com tsBuildInfoFile fora do src) no tsconfig usado pra checar tipos.

**Ganho:** App de 400 componentes, um arquivo mudado: 1,92 s contra 5,26 s da checagem completa, 2,7 vezes mais rápido, mediana de 3; sem mudança, 2.045 ms. RAM de 305 contra 337 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** No TypeScript 7 não fez diferença (571 contra 532 ms), então ao migrar pro 7 a opção pode sair. O .tsbuildinfo tem de sobreviver entre execuções, inclusive no CI.

#### 753. Vitest com isolate: false nas suítes que não mexem em estado global
**Categoria:** ferramentas · **Componente:** Vitest 5 · **Esforço:** baixo · **Risco:** médio

Nas suítes de funções puras e de componentes que limpam o que criam, pôr test.isolate: false no vitest.config (ou rodar com --no-isolate), pra cada worker reaproveitar o ambiente entre arquivos.

**Ganho:** Suíte de 80 arquivos e 1.600 testes: 928 ms contra 8.059 ms no padrão, 8,7 vezes mais rápido, mediana de 3. Testes de componente React com jsdom (30 arquivos): 2.432 contra 9.719 ms, 4 vezes.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Teste que muda variável de módulo, mock global ou o DOM sem limpar passa a vazar pro arquivo seguinte. Ligar suíte por suíte e manter o isolamento onde houver vi.mock pesado.

#### 754. @swc/jest no lugar do ts-jest
**Categoria:** ferramentas · **Componente:** Jest 30 · **Esforço:** baixo · **Risco:** baixo

Nos projetos que ficam no Jest, transformar o TypeScript com @swc/jest em vez de ts-jest e deixar a checagem de tipos pro tsc.

**Ganho:** Suíte de 1.600 testes sem cache do Jest (CI ou primeira rodada): 2.580 ms contra 4.502 ms com ts-jest, 1,7 vez mais rápido, e 192 contra 237 MB, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com o cache do Jest quente os dois empatam (1.981 contra 1.866 ms). O babel-jest foi o mais lento com cache (3.004 ms).

#### 755. Guardar o cache do Jest entre execuções
**Categoria:** ferramentas · **Componente:** Jest 30 · **Esforço:** baixo · **Risco:** baixo

Não rodar o Jest com --no-cache nem com cache: false, e no CI guardar a pasta de cache (jest --showConfig mostra o cacheDirectory) entre execuções.

**Ganho:** Suíte de 1.600 testes com ts-jest: 1.866 ms e 195 MB com cache contra 4.502 ms e 237 MB sem, 2,4 vezes mais rápido, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O cache só guarda o resultado da transformação; mudança de configuração do transformador invalida tudo sozinha.

#### 756. node --test sem isolamento nos testes de biblioteca sem DOM
**Categoria:** ferramentas · **Componente:** Node.js 22 · **Esforço:** médio · **Risco:** baixo

Em biblioteca ou script TypeScript que não precisa de DOM, escrever os testes com node:test e rodar node --test --experimental-test-isolation=none, sem instalar Jest nem Vitest.

**Ganho:** Mesma suíte de 1.600 testes: 744 ms contra 1.866 ms do Jest com ts-jest e cache (2,5 vezes) e contra 8.059 ms do Vitest no padrão, mediana de 5 contra 3. Com o isolamento padrão por processo o node --test levou 5.259 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** A opção ainda é experimental no Node 22 e os imports precisam da extensão .ts. Não tem snapshot nem ambiente de DOM; pra componente React, ficar no Vitest.

#### 757. sharp no lugar do jimp pra imagem em Node
**Categoria:** ferramentas · **Componente:** sharp · **Esforço:** baixo · **Risco:** baixo

Nos scripts e serviços em Node que redimensionam ou convertem imagem, usar sharp (libvips) em vez do jimp, que faz tudo em JavaScript.

**Ganho:** 8 fotos 4000x3000 reduzidas pra 800 px em JPEG 80: 183 ms e 121 MB com sharp contra 4.388 ms e 256 MB com jimp, 24 vezes mais rápido, mediana de 5 contra 3. Arquivos de tamanho igual (238 contra 240 KB no total).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O sharp traz binário nativo por plataforma; num pacote do Nula, ligar à libvips do sistema. jimp só se fizer sentido não ter nada nativo.

#### 758. AVIF do sharp com effort 2
**Categoria:** ferramentas · **Componente:** sharp · **Esforço:** baixo · **Risco:** baixo

Ao gerar AVIF com sharp na hora (miniatura, upload), passar effort: 2 em vez do padrão 4.

**Ganho:** 8 fotos reduzidas pra 800 px: 919 ms e 220 MB contra 5.723 ms e 260 MB, 6,2 vezes mais rápido, mediana de 3, com arquivos só 3,6% maiores (109.805 contra 105.969 bytes).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com effort 0 cai pra 433 ms, mas os arquivos crescem 23%. Pra build estático que roda uma vez, o padrão ainda pode valer. WebP saiu em 413 ms com 164.848 bytes.

#### 759. sharp em lote com Promise.all, não um arquivo por vez
**Categoria:** ferramentas · **Componente:** sharp · **Esforço:** baixo · **Risco:** baixo

Ao processar várias imagens com sharp, disparar as conversões juntas (Promise.all ou um limite de 4 a 8 em paralelo) em vez de esperar cada uma num laço com await.

**Ganho:** 8 fotos reduzidas pra 800 px: 249 ms contra 358 ms no laço sequencial, 1,4 vez mais rápido, mediana de 7; numa rodada de 5 foi 183 contra 306 ms. RSS de 122 contra 109 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com centenas de fotos grandes, limitar o número em paralelo pra não estourar a RAM. Com jogo aberto, usar sharp.concurrency(1) pra deixar núcleos livres.

#### 760. Build de produção sem sourcemap publicado
**Categoria:** armazenamento · **Componente:** Vite e webpack · **Esforço:** baixo · **Risco:** baixo

Gerar sourcemap só no build de desenvolvimento ou de depuração e deixar build.sourcemap desligado (ou devtool: false no webpack) no que vai pro ar ou pro pacote.

**Ganho:** App de 400 componentes no Vite: pasta dist com 624 KB contra 4,97 MB com sourcemap, 8 vezes menor, mesmo tempo de build (908 contra 842 ms, ruído), mediana de 5. No webpack, 4,92 MB com source-map.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Quem quer stack trace legível em produção pode gerar o mapa e guardar fora do que é servido (sourcemap: 'hidden').

#### 761. sass-embedded no lugar do sass
**Categoria:** ferramentas · **Componente:** Dart Sass · **Esforço:** baixo · **Risco:** baixo

Nos projetos com SCSS, instalar sass-embedded (o Dart Sass nativo falando com o Node) em vez do pacote sass, que é o mesmo compilador convertido pra JavaScript; Vite e webpack usam o que estiver instalado.

**Ganho:** Bootstrap 5.3 inteiro: 595 ms e 84 MB (mais 61 MB do processo do Dart) contra 1.940 ms e 167 MB, 3,3 vezes mais rápido, mediana de 5. Cinco compilações no mesmo processo, como num servidor de dev: 1.625 contra 10.416 ms, 6,4 vezes, e 136 contra 256 MB somando os processos, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** CSS de saída idêntico (233.723 bytes). O pacote traz um binário do Dart por plataforma.

#### 762. Lightning CSS também no lugar do autoprefixer
**Categoria:** ferramentas · **Componente:** Lightning CSS · **Esforço:** baixo · **Risco:** médio

Onde o PostCSS só roda o autoprefixer, trocar por Lightning CSS com os mesmos alvos do browserslist (no Vite, css.transformer: 'lightningcss').

**Ganho:** CSS de 842 KB com prefixos pra "> 0.5%, last 2 versions": 121 ms e 82 MB contra 514 ms e 120 MB do PostCSS com autoprefixer, 4,2 vezes mais rápido, mediana de 7.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Complementa o item do Lightning CSS no lugar do cssnano, que é só a minificação. Plugins de PostCSS que não sejam o autoprefixer não têm equivalente direto. A saída também ficou mais compacta (566 contra 995 KB sem minificar).

#### 763. Tailwind CSS 4 no lugar do 3
**Categoria:** ferramentas · **Componente:** Tailwind CSS · **Esforço:** médio · **Risco:** médio

Nos projetos com Tailwind, migrar pra versão 4 (motor Oxide, CLI @tailwindcss/cli ou plugin @tailwindcss/vite).

**Ganho:** 400 arquivos com 12 mil linhas de classes: 246 ms e 88 MB contra 816 ms e 136 MB do Tailwind 3, 3,3 vezes mais rápido, mediana de 5; CSS de 33 KB contra 43 KB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** A configuração muda de tailwind.config.js pra CSS e algumas classes foram renomeadas; existe ferramenta oficial de migração. Exige navegador recente.

#### 764. ESLint sempre com --cache
**Categoria:** ferramentas · **Componente:** ESLint 9 · **Esforço:** baixo · **Risco:** baixo

Onde o ESLint continuar, rodar sempre eslint --cache (no script de lint, no hook de commit e no editor) e guardar o .eslintcache no CI.

**Ganho:** 401 arquivos com typescript-eslint e react-hooks: 695 ms e 176 MB com cache quente contra 9.376 ms e 549 MB sem, 13 vezes mais rápido, mediana de 5 contra 3. Com regras que usam tipo e um arquivo mudado: 3,3 s contra 16,7 s, 5 vezes.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Vale pra quem precisa de regra que o oxlint ainda não tem. Com regras de tipo, mudar um arquivo muito importado invalida mais coisa.

#### 765. Prettier sempre com --cache
**Categoria:** ferramentas · **Componente:** Prettier 3 · **Esforço:** baixo · **Risco:** baixo

Onde o Prettier continuar, rodar prettier --check --cache e prettier --write --cache, pra pular arquivos que não mudaram.

**Ganho:** 401 arquivos já formatados: 875 ms e 113 MB contra 3.204 ms e 173 MB, 3,7 vezes mais rápido, mediana de 5 contra 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pra quem não trocou pelo Biome. O cache só guarda arquivos já formatados; numa pasta cheia de arquivo fora do padrão não ajuda até rodar o --write uma vez.

#### 766. Sem @vitejs/plugin-legacy quando o público usa navegador atual
**Categoria:** ferramentas · **Componente:** Vite · **Esforço:** baixo · **Risco:** baixo

Não pôr o @vitejs/plugin-legacy nos apps do Nula e da escola, que rodam em navegador atual; usar só se houver usuário real em navegador antigo.

**Ganho:** App de 400 componentes: 662 ms e 353 MB sem o plugin contra 6.515 ms e 735 MB com ele, 9,8 vezes mais rápido, mediana de 5 contra 3; pasta dist de 624 KB contra 1,31 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Mudar o build.target pra esnext não deu ganho nenhum (721 ms). O plugin legado gera um segundo pacote inteiro com polyfills, por isso o custo.

#### 767. Manter o cache de dependências do Vite
**Categoria:** ferramentas · **Componente:** Vite · **Esforço:** baixo · **Risco:** baixo

Não apagar node_modules/.vite nem rodar o vite com --force por rotina; deixar o Vite reaproveitar as dependências pré-empacotadas.

**Ganho:** Servidor de dev até a página e os 416 módulos servidos: 1.628 ms e 303 MB com o cache contra 2.428 ms e 363 MB sem, 1,5 vez mais rápido, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O cache ocupou 15 MB e é refeito sozinho quando o lockfile muda. Apagar só se aparecer erro estranho de dependência.

#### 768. lodash-es ou import por função no lugar do lodash inteiro
**Categoria:** armazenamento · **Componente:** lodash · **Esforço:** baixo · **Risco:** baixo

Nos apps web, importar de lodash-es (ou lodash/groupBy) em vez de import _ from 'lodash', pra o empacotador descartar o que não é usado.

**Ganho:** Script que usa groupBy e debounce, minificado com esbuild: 18.743 bytes contra 73.863 (3,9 vezes menor), e 7.292 contra 26.460 bytes com gzip -9. Tamanho determinístico, medido uma vez.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Muitas funções do lodash já existem prontas no JavaScript atual (structuredClone, Object.groupBy, Array.prototype.at).

#### 769. date-fns ou dayjs no lugar do moment
**Categoria:** armazenamento · **Componente:** moment · **Esforço:** médio · **Risco:** baixo

Nos apps web, trocar o moment por date-fns (funções importadas uma a uma) ou dayjs.

**Ganho:** Somar dias e formatar uma data, minificado com esbuild: moment 64.008 bytes, date-fns 19.768 (3,2 vezes menor) e dayjs 7.815 (8,2 vezes menor); com gzip -9, 20.634 contra 5.731 e 3.414 bytes. Tamanho determinístico, medido uma vez.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O moment está em modo de manutenção. A troca pede revisar formatos de data, que mudam de YYYY pra yyyy no date-fns.

#### 770. happy-dom no lugar do jsdom nos testes de componente
**Categoria:** ferramentas · **Componente:** Vitest · **Esforço:** baixo · **Risco:** médio

Nos testes de componente do Vitest que já rodam sem isolamento, usar environment: 'happy-dom' em vez de jsdom.

**Ganho:** 30 arquivos de teste React com Testing Library e isolate: false: 1.639 ms e 131 MB contra 2.691 ms e 156 MB com jsdom, 1,6 vez mais rápido, mediana de 5; numa rodada de 3, 1.975 contra 2.432 ms (19%).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com o isolamento padrão não ganhou nada (9.599 contra 9.719 ms), porque o tempo vai em subir os workers. O happy-dom implementa menos coisa que o jsdom; teste que depende de layout ou API rara pode quebrar.

#### 771. Regras de lint que usam tipo só no CI e antes do push
**Categoria:** ferramentas · **Componente:** typescript-eslint · **Esforço:** baixo · **Risco:** baixo

No dia a dia e no hook de commit, rodar o ESLint com a configuração recommended do typescript-eslint, e deixar a recommendedTypeChecked (que carrega o projeto TypeScript) pro CI e pro pre-push.

**Ganho:** 401 arquivos sem cache: 9.376 ms e 549 MB sem regras de tipo contra 16.690 ms e 855 MB com elas, 1,8 vez mais rápido e 36% menos RAM, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Algumas regras importantes (promessa sem await, chamada insegura) só aparecem no CI. Com --cache a diferença no dia a dia já cai bastante.

#### 772. Daemon do Gradle sempre ligado, sem --no-daemon
**Categoria:** ferramentas · **Componente:** Gradle · **Esforço:** baixo · **Risco:** baixo

Deixar o daemon do Gradle ligado (é o padrão) e tirar --no-daemon e org.gradle.daemon=false de scripts, aliases e do gradle.properties de uso local.

**Ganho:** Projeto de 14 módulos: build sem mudança em 1.611 ms com daemon contra 8.840 ms sem (5,5 vezes), e depois de mudar um arquivo 2.261 contra 8.289 ms (3,7 vezes), mediana de 3 a 5; o processo do terminal cai de 427 para 104 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O daemon fica com a RAM dele enquanto estiver vivo (veja o item do tempo ocioso). Em CI que roda um build só por máquina o daemon não ajuda.

#### 773. Configuration cache do Gradle ligado nos projetos antigos
**Categoria:** ferramentas · **Componente:** Gradle (gradle.properties) · **Esforço:** baixo · **Risco:** baixo

Pôr org.gradle.configuration-cache=true no gradle.properties dos projetos que vieram de antes do Gradle 8.14, que o gradle init novo já liga sozinho.

**Ganho:** Projeto de 14 módulos com daemon quente: build sem mudança em 730 contra 891 ms e gradle test em 701 contra 903 ms, 18% e 22% mais rápido, mediana de 7 intercalada.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Plugins antigos podem não ser compatíveis e o Gradle avisa na hora. A opção configuration-cache.parallel não mudou nada aqui (773 contra 753 ms).

#### 774. Build cache local do Gradle (org.gradle.caching)
**Categoria:** compilador · **Componente:** Gradle (gradle.properties) · **Esforço:** baixo · **Risco:** baixo

Pôr org.gradle.caching=true no gradle.properties do usuário (~/.gradle) pra reaproveitar saídas de tarefas depois de clean, troca de branch ou outra pasta do mesmo projeto.

**Ganho:** clean build do projeto de 14 módulos: 1.360 ms com o cache quente contra 13.039 ms sem cache, 9,6 vezes mais rápido, mediana de 3 a 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O cache fica em ~/.gradle/caches/build-cache-1 e o Gradle apaga entradas velhas sozinho depois de 7 dias. Tarefa mal declarada pode reaproveitar saída errada; se suspeitar, rodar com --no-build-cache.

#### 775. org.gradle.parallel nos projetos com vários módulos
**Categoria:** compilador · **Componente:** Gradle (gradle.properties) · **Esforço:** baixo · **Risco:** baixo

Pôr org.gradle.parallel=true no ~/.gradle/gradle.properties pra compilar e testar módulos independentes ao mesmo tempo.

**Ganho:** clean build do projeto de 14 módulos sem build cache: 7.303 ms em paralelo contra 13.039 ms em série, 1,8 vez mais rápido, mediana de 3, com 4 núcleos.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Projeto de um módulo só não ganha nada. Com os 12 núcleos lógicos do 4600G a folga deve ser maior; com jogo aberto, limitar com org.gradle.workers.max.

#### 776. Daemon do Gradle com tempo ocioso curto
**Categoria:** memória · **Componente:** Gradle e daemon do Kotlin · **Esforço:** baixo · **Risco:** baixo

Pôr org.gradle.daemon.idletimeout=900000 (15 min) no ~/.gradle/gradle.properties e rodar gradle --stop antes de abrir jogo, pra não deixar o daemon parado na RAM por 3 horas, que é o padrão.

**Ganho:** Depois de 3 builds o daemon do Gradle ficou com 825 MB e continuou assim parado; num projeto Kotlin ficaram 1.098 MB do daemon do Gradle mais 896 MB do daemon do Kotlin, quase 2 GB liberados quando eles saem.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O próximo build depois que o daemon sai paga a partida de novo (cerca de 8,8 s contra 1,6 s neste projeto). Se a RAM estiver curta com o daemon vivo, -XX:+UseSerialGC no org.gradle.jvmargs baixou o daemon de 825 para 582 MB sem mudar o tempo de build aqui.

#### 777. Kotlin compilando no daemon, não in-process
**Categoria:** compilador · **Componente:** Kotlin Gradle Plugin · **Esforço:** baixo · **Risco:** baixo

Manter kotlin.compiler.execution.strategy no padrão (daemon) e não trocar para in-process só pra economizar processo, a não ser que o heap do Gradle seja aumentado junto.

**Ganho:** Projeto Kotlin de 150 arquivos: clean build em 6.693 ms com o daemon do Kotlin contra 22.541 ms in-process (3,4 vezes), e depois de mudar um arquivo 1.410 contra 21.721 ms (15 vezes), mediana de 3 a 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Aqui o in-process, com o heap padrão de 512 MB do daemon do Gradle, ficou lento até na mudança de um arquivo, sinal de que perde a compilação incremental e aperta o heap. O daemon do Kotlin custa uns 900 MB enquanto vive; o item do tempo ocioso cuida disso.

#### 778. Maven com -T 1C em projeto de vários módulos
**Categoria:** compilador · **Componente:** Maven · **Esforço:** baixo · **Risco:** baixo

Rodar mvn -T 1C (uma thread por núcleo) nos projetos de vários módulos, ou pôr -T 1C no .mvn/maven.config.

**Ganho:** clean package do projeto de 14 módulos: 17.094 contra 20.696 ms em série, 17% mais rápido, mediana de 3 intercalada.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O processo do Maven sobe de 496 para 852 MB. Plugins antigos que não são thread-safe dão aviso; aí volta pro serial. Com o build cache do Maven o ganho cai pra 3.109 contra 3.556 ms.

#### 779. Maven só no módulo mexido com -pl e -am
**Categoria:** ferramentas · **Componente:** Maven · **Esforço:** baixo · **Risco:** baixo

No dia a dia, compilar e testar só o módulo que mudou com mvn -pl modulo -am package (o -am traz junto os módulos de que ele depende) e deixar o build inteiro pro fim.

**Ganho:** Depois de mudar um arquivo do m05: 6.363 ms com -pl m05 -am contra 14.242 ms do package inteiro, 2,2 vezes mais rápido, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Os módulos que dependem do que mudou (o app, aqui) não são refeitos nem testados; rodar o build inteiro antes do commit.

#### 780. Não rodar mvn clean em todo build
**Categoria:** ferramentas · **Componente:** Maven · **Esforço:** baixo · **Risco:** baixo

Usar mvn package ou mvn verify sem clean no laço de editar e testar, e guardar o clean pra troca de versão do JDK, de plugin ou quando algo parecer velho.

**Ganho:** Projeto de 14 módulos: clean package em 20.696 ms contra package sem clean em 14.242 ms depois de mudar um arquivo (31% mais rápido) e 11.406 ms sem mudança (45%), mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O Maven ainda roda todos os testes de novo; quem quer pular trabalho de verdade usa o build cache do item seguinte ou -pl.

#### 781. Build cache do Maven (maven-build-cache-extension)
**Categoria:** compilador · **Componente:** Maven 3.9 · **Esforço:** baixo · **Risco:** médio

Pôr a extensão org.apache.maven.extensions:maven-build-cache-extension no .mvn/extensions.xml do projeto pra pular módulos que não mudaram, testes incluídos.

**Ganho:** clean package do projeto de 14 módulos: 3.556 ms com o cache quente contra 20.696 ms sem, 5,8 vezes mais rápido, mediana de 3; o cache ocupou 1,8 MB em ~/.m2/build-cache.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Baixa do Maven Central. Plugins que geram código ou leem arquivos fora do src podem precisar de configuração no maven-build-cache-config.xml; sem ela o cache pode reaproveitar saída velha.

#### 782. Compilar com javac em vez de rodar java Arquivo.java toda vez
**Categoria:** desempenho · **Componente:** OpenJDK 21 · **Esforço:** baixo · **Risco:** baixo

Pra programa Java pequeno que roda muitas vezes (exercício da escola, script), compilar uma vez com javac -d out e rodar java -cp out Classe, em vez de java Arquivo.java, que recompila a cada execução.

**Ganho:** Programa de 10 linhas com HashMap: 57 ms com a classe compilada contra 502 ms com java Arquivo.java (8,8 vezes), e 40 contra 96 MB, mediana de 9.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pra rodar uma vez só o lançador de fonte é prático; o custo é por execução.

#### 783. Runtime Java próprio com jlink e arquivo CDS
**Categoria:** armazenamento · **Componente:** OpenJDK 21 (jlink) · **Esforço:** baixo · **Risco:** baixo

Pra levar um programa Java do Nula (ferramenta própria ou simulador) sem o JDK inteiro, gerar um runtime com jlink --add-modules (os de jdeps --print-module-deps) --strip-debug --no-header-files --no-man-pages --generate-cds-archive.

**Ganho:** Programa que só usa java.base: runtime de 77 MB contra 287 MB do JDK completo (3,7 vezes menor), partida igual (57 contra 61 ms), mediana de 9.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Sem --generate-cds-archive o runtime perde o arquivo de classes e a partida piora (77 ms sem compressão, 95 ms com --compress=zip-6, que deixa em 39 MB). Programas com Swing ou JavaFX levam mais módulos e ficam maiores.

#### 784. Não usar go test -count=1 por hábito
**Categoria:** ferramentas · **Componente:** Go (go test) · **Esforço:** baixo · **Risco:** baixo

Rodar go test ./... sem -count=1 no laço de edição, deixando o cache de testes do Go pular pacotes que não mudaram; usar -count=1 só quando o teste depende de algo de fora (rede, arquivo, hora).

**Ganho:** kopia, go test ./internal/...: 1.767 ms com o cache de testes contra 27.082 ms com -count=1 (15 vezes), mediana de 3; 94 contra 726 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O cache só vale pra testes que leem os mesmos arquivos e variáveis de ambiente; o Go já confere isso sozinho.

#### 785. go test -race só no CI ou antes do commit
**Categoria:** ferramentas · **Componente:** Go (go test) · **Esforço:** baixo · **Risco:** baixo

Rodar go test sem -race no laço de edição e deixar -race pro CI, pro hook de push ou pra caça de bug de concorrência.

**Ganho:** kopia, go test -count=1 ./internal/...: 27.823 ms e 988 MB somados sem -race contra 115.911 ms e 1.980 MB com -race (4,2 vezes mais lento e o dobro de RAM), mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O -race acha erro que nada mais acha; não é pra largar, só pra tirar do laço curto.

#### 786. golangci-lint no lugar de go vet e staticcheck separados
**Categoria:** ferramentas · **Componente:** golangci-lint 2 · **Esforço:** baixo · **Risco:** baixo

No hook de commit e no editor, rodar um golangci-lint run (que já inclui govet, staticcheck, errcheck, ineffassign e unused) em vez de chamar go vet e staticcheck um depois do outro.

**Ganho:** kopia inteiro com cache quente: golangci-lint 1.136 ms contra 4.188 ms de go vet (3.338 ms) mais staticcheck (850 ms), 3,7 vezes mais rápido, mediana de 3; pico de 162 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Na primeira execução com o cache do golangci-lint vazio ele passou de 1 GB (1.123 MB); depois fica perto de 160 MB. Instalar com go install pelo proxy.golang.org.

#### 787. golangci-lint --fast-only no editor, completo no CI
**Categoria:** ferramentas · **Componente:** golangci-lint 2 · **Esforço:** baixo · **Risco:** baixo

Quando o projeto liga muitos linters no .golangci.yml, usar golangci-lint run --fast-only no salvar do editor e no hook, e a lista completa só no CI.

**Ganho:** kopia com a config dele (dezenas de linters): 855 ms com --fast-only contra 1.566 ms completo, 1,8 vez mais rápido, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Os linters lentos ficam de fora até o CI, então alguns avisos aparecem só lá.

#### 788. Manter o cache do gopls entre sessões
**Categoria:** memória · **Componente:** gopls · **Esforço:** baixo · **Risco:** baixo

Deixar ~/.cache/gopls fora de limpeza automática (BleachBit, scripts de limpeza, tmpfs) e não apagar ao trocar de branch.

**Ganho:** gopls v0.25 abrindo o kopia: com o cache quente 272 a 281 MB parado e references em 137 a 160 ms; com o cache vazio 1.937 a 2.225 MB parado, hover em 2,5 s e references em 3,9 s. São 7 vezes menos RAM, mediana de 2.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** A RAM alta da primeira indexação não volta sozinha; se o cache foi apagado, vale reiniciar o gopls depois de abrir o projeto uma vez. O cache do kopia ocupou dezenas de MB.

#### 789. Cache de build do Go e do golangci-lint fora da limpeza
**Categoria:** armazenamento · **Componente:** Go (GOCACHE) e golangci-lint · **Esforço:** baixo · **Risco:** baixo

Não rodar go clean -cache nem golangci-lint cache clean em rotina de limpeza e não apontar GOCACHE pra /tmp; se precisar de espaço, usar go clean -cache só quando o disco apertar.

**Ganho:** kopia: go build com o cache vazio 43.948 ms contra 488 ms depois de mexer num arquivo e 238 ms sem mudança, mediana de 3 a 5; golangci-lint com o próprio cache vazio 11.767 ms e 1.123 MB contra 1.136 ms e 162 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O GOCACHE cresce (612 MB só pra compilar o kopia), mas o Go apaga sozinho o que não é usado há 5 dias.

#### 790. Instalar ferramentas Go com go install, sem go run pacote@versão
**Categoria:** ferramentas · **Componente:** Go · **Esforço:** baixo · **Risco:** baixo

Em Makefile, go:generate e scripts, chamar a ferramenta instalada com go install pacote@versão em vez de go run pacote@versão, que resolve o módulo e confere o binário no cache a cada chamada.

**Ganho:** staticcheck em ./repo/... do kopia: 474 ms com o binário instalado contra 844 ms com go run staticcheck@v0.8.2 (1,8 vez), e 495 contra 797 ms com @latest, mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com @latest o go run ainda pode trocar de versão sem aviso. A diretiva tool do go.mod (Go 1.24) fixa a versão, mas go tool não foi medido aqui.

#### 791. cargo machete pra tirar dependências sem uso
**Categoria:** compilador · **Componente:** Cargo (cargo-machete) · **Esforço:** baixo · **Risco:** baixo

Rodar cargo machete nos crates do Nula de tempos em tempos (ou no CI) e tirar com --fix as dependências que sobraram de refatoração.

**Ganho:** Projeto com clap e serde que ainda listava tokio, regex, chrono e rand sem usar: build limpo de debug 5.638 contra 13.014 ms (2,3 vezes) e de release 7.488 contra 20.905 ms (2,8 vezes), mediana de 3; target de 314 para 185 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Ele procura o nome do crate no código, então dá falso positivo com macro ou crate usado só por feature; esses vão em [package.metadata.cargo-machete] ignored. A versão 0.10.1 não compilou com o Rust 1.97; a 0.9.1 funcionou.

#### 792. bacon no lugar do cargo watch
**Categoria:** ferramentas · **Componente:** bacon · **Esforço:** baixo · **Risco:** baixo

Usar bacon (ou bacon --headless em script) como observador que roda cargo check ao salvar, em vez do cargo watch, que está sem manutenção.

**Ganho:** Projeto pequeno: do salvar ao check pronto em 104 a 114 ms com o bacon contra 591 a 600 ms com o cargo watch, mediana de 7 em duas rodadas; 9,7 contra 7,4 MB parado e CPU parada zero nos dois.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** A diferença é a espera fixa de 0,5 s do cargo watch; em check longo ela pesa menos. O bacon também mostra os erros já ordenados e troca entre check, clippy e test com uma tecla.

#### 793. rust-analyzer sem --all-targets no check ao salvar
**Categoria:** ferramentas · **Componente:** rust-analyzer · **Esforço:** baixo · **Risco:** baixo

Em crate com muitos testes, exemplos e benchmarks, pôr rust-analyzer.check.allTargets=false pra o check ao salvar olhar só a lib e os binários.

**Ganho:** Mexendo no lib.rs do itertools: 457 ms só a lib contra 785 ms com --all-targets (1,7 vez), mediana de 5; no ripgrep 247 contra 320 ms (23%), mediana de 7.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Erro nos testes só aparece no cargo test ou no CI. Projeto pequeno sem testes pesados quase não ganha.

#### 794. Doctests fora do laço de teste do Rust
**Categoria:** ferramentas · **Componente:** Cargo (cargo test) · **Esforço:** baixo · **Risco:** baixo

No laço de editar e testar, rodar cargo test --lib --tests e deixar os doctests (cargo test --doc) pro CI ou antes do commit.

**Ganho:** itertools sem mudança: 5.689 ms com --lib --tests contra 11.566 ms com doctests, 2 vezes mais rápido, mediana de 3, porque cada exemplo da documentação é compilado de novo toda vez.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Em crate na edição 2024 o rustdoc junta os doctests num binário e o custo cai; o ganho é maior nas edições 2018 e 2021.

#### 795. Perfil release incremental pra testar com otimização
**Categoria:** compilador · **Componente:** Cargo.toml dos crates do Nula · **Esforço:** baixo · **Risco:** baixo

Criar um perfil [profile.rel-inc] com inherits = "release", incremental = true e codegen-units = 256 e usar cargo build --profile rel-inc quando precisa testar o programa otimizado várias vezes seguidas, deixando o release normal pro pacote.

**Ganho:** ripgrep: rebuild depois de mexer no main.rs em 594 ms contra 7.040 ms do release (12 vezes), mediana de 5, com a mesma velocidade do rg (10 contra 10 ms na busca).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Ocupa outra pasta no target (248 MB contra 160 MB do release). Código quente dentro do próprio crate pode perder um pouco de otimização com 256 unidades; medir antes de usar em benchmark.

### Ganhos pequenos (796 em diante)

#### 796. compile_commands.json pelo CMake, não pelo bear
**Categoria:** ferramentas · **Componente:** CMake contra bear · **Esforço:** baixo · **Risco:** baixo

Nos projetos CMake, ligar CMAKE_EXPORT_COMPILE_COMMANDS=ON (ou pôr no CMakePresets) pra o clangd achar as opções de compilação, e deixar o bear só pra projeto de Makefile puro.

**Ganho:** yaml-cpp com testes, build limpo com 4 jobs: 22.905 ms gerando o json pelo CMake contra 26.390 ms com bear -- ninja (13% menos), mediana de 3; os dois json saem com as mesmas 52 entradas.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com Ninja sem CMake, ninja -t compdb também gera o arquivo sem refazer a build; Meson já gera sozinho.

#### 797. Desligar o carregamento automático de plugins do pytest
**Categoria:** ferramentas · **Componente:** pytest · **Esforço:** baixo · **Risco:** baixo

No ambiente com muitos plugins instalados, exportar PYTEST_DISABLE_PLUGIN_AUTOLOAD=1 e ligar só os plugins que o projeto usa com -p (por exemplo -p xdist), ou pôr isso no addopts do pyproject.

**Ganho:** Suíte do click com 8 plugins instalados: 5.664 ms contra 5.148 ms (9%) e RSS de 151 contra 139 MB, mediana de 5; só a coleta (--co): 2.655 contra 2.324 ms (12%), mediana de 7.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O ganho cresce com o número de plugins instalados no mesmo ambiente. Quem esquecer de listar um plugin necessário vê erro de opção desconhecida, nada silencioso.

#### 798. mypy com -n 4 na checagem fria
**Categoria:** ferramentas · **Componente:** mypy · **Esforço:** baixo · **Risco:** baixo

Na checagem sem cache (CI, primeira vez num projeto), usar mypy -n 4 (workers paralelos do mypy 2.x) ou num_workers no pyproject.

**Ganho:** rich sem cache: 4.870 ms com um processo contra 4.048 ms com -n 4 (17%), mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Recurso novo do mypy; num projeto de 100 arquivos o ganho é pequeno porque o grafo de importações limita o paralelismo. Com cache quente não muda nada.

#### 799. PYTHONDEVMODE só no CI, não ligado sempre
**Categoria:** ferramentas · **Componente:** Python · **Esforço:** baixo · **Risco:** baixo

Usar o modo de desenvolvimento do Python (-X dev ou PYTHONDEVMODE=1) no CI e quando caçar bug, em vez de deixar exportado no shell.

**Ganho:** Suíte do click: 6.290 ms e 183 MB com PYTHONDEVMODE=1 contra 5.533 ms e 149 MB sem, 12% menos tempo e 34 MB a menos, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O modo dev mostra avisos úteis (ResourceWarning, asyncio); por isso vale manter no CI.

#### 800. GOGC=off com GOMEMLIMIT em build grande de Go
**Categoria:** compilador · **Componente:** Go (go build) · **Esforço:** baixo · **Risco:** baixo

Pra compilar projeto Go grande do zero (pacote do Nula, kopia, restic), exportar GOGC=off GOMEMLIMIT=3GiB só no comando de build.

**Ganho:** kopia com o cache vazio: 40.270 ms contra 43.948 ms (8% mais rápido), mediana de 3, com o pico de RAM somada subindo de 486 para 1.285 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Ganho pequeno e só em build do zero; com o cache quente não faz diferença. Não usar com jogo aberto. GOGC=200 ficou pior (48.167 ms).

## 801 a 900: dados e ciência, serviços em casa, IA na CPU, downloads, git, fotos e vídeo

#### 801. usecols no read_csv quando só precisa de algumas colunas
**Categoria:** memória · **Componente:** pandas · **Esforço:** baixo · **Risco:** baixo

Passar usecols=[...] no pd.read_csv com só as colunas que a análise usa, em vez de ler o arquivo inteiro e descartar depois.

**Ganho:** CSV de 2 milhões de linhas e 6 colunas lendo 2 colunas: pico de 178 MB contra 453 MB lendo tudo (2,5 vezes menos RAM), e 885 contra 961 ms no processo inteiro, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O tempo quase não muda porque o arquivo ainda é varrido inteiro; o ganho é de memória. Em Parquet a seleção de colunas pula até a leitura do disco.

#### 802. Tipo category nas colunas de texto que se repetem
**Categoria:** memória · **Componente:** pandas · **Esforço:** baixo · **Risco:** baixo

Converter colunas de texto com poucos valores distintos (nome de sensor, turma, placa, componente) para category, com astype("category") ou dtype={"coluna":"category"} no read_csv.

**Ganho:** Coluna de 2 milhões de linhas com 50 nomes de sensor: 2,0 MB como category contra 34,0 MB como texto (17 vezes menos), e groupby nela em 28,5 contra 51,8 ms (1,8 vez mais rápido), mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Não vale para coluna em que quase todo valor é diferente (nome de arquivo, carimbo de tempo). No groupby usar observed=True para não gerar grupos vazios.

#### 803. float32 e inteiros pequenos quando a precisão dupla não importa
**Categoria:** desempenho · **Componente:** numpy e pandas · **Esforço:** baixo · **Risco:** médio

Usar float32 (e int8 ou int16 para canais e contadores) em vetores e colunas de medição de sensor, osciloscópio e áudio, que já têm bem menos que 7 dígitos significativos, com dtype=np.float32 ou astype no DataFrame.

**Ganho:** 10 milhões de amostras: expressão com seno em 71 contra 228 ms (3,2 vezes), matmul 2000x2000 em 111 contra 207 ms (1,9 vez), mediana de 3 a 5; as 4 colunas numéricas do CSV de teste caem de 64 para 26 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Não usar em solve de sistema mal condicionado, soma acumulada muito longa ou dinheiro: o solve 2000x2000 em float32 até ficou mais lento (1.069 contra 873 ms). Conferir o erro contra float64 uma vez antes de adotar.

#### 804. Conta vetorizada no pandas, nunca iterrows nem apply por linha
**Categoria:** desempenho · **Componente:** pandas · **Esforço:** baixo · **Risco:** baixo

Escrever contas entre colunas como operação de coluna inteira (df["p"] = df["tensao"] * df["corrente"]) e usar np.where ou máscaras para condições, em vez de iterrows ou apply com axis=1.

**Ganho:** Potência em 100 mil linhas: 0,41 ms vetorizado contra 530 ms com apply(axis=1) e 2.401 ms com iterrows, mais de mil vezes mais rápido, mediana de 3 a 5; nos 2 milhões de linhas a conta vetorizada leva 3,2 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Quando a lógica não tem jeito de vetorizar, itertuples (192 ms no mesmo teste) é o mal menor; para laço numérico pesado veja o item do numba.

#### 805. pyarrow.csv.write_csv no lugar do DataFrame.to_csv
**Categoria:** desempenho · **Componente:** pandas e pyarrow · **Esforço:** baixo · **Risco:** baixo

Para salvar DataFrame grande em CSV, converter com pyarrow.Table.from_pandas e gravar com pyarrow.csv.write_csv em vez de df.to_csv.

**Ganho:** 2 milhões de linhas: 707 contra 5.045 ms do to_csv (7,1 vezes mais rápido), mediana de 3; o write_csv do polars fez 372 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O formato dos números e das datas pode sair um pouco diferente do to_csv (aspas, precisão), então conferir se quem lê o arquivo aceita. Se o CSV for só cache entre scripts, Parquet é melhor ainda.

#### 806. numexpr pra expressão grande em vetor
**Categoria:** desempenho · **Componente:** numexpr · **Esforço:** baixo · **Risco:** baixo

Instalar numexpr e calcular expressões longas sobre vetores grandes com numexpr.evaluate("a*b+c*sin(a)-2*b**2"), que também é usado sozinho pelo pandas em df.eval e df.query.

**Ganho:** 10 milhões de amostras: 47 contra 228 ms do numpy (4,8 vezes) com 4 threads, e 136 ms com uma thread só (1,7 vez), mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só compensa com vetor grande (acima de uns 100 mil elementos) e expressão com várias operações; numa conta simples o numpy já basta. Limitar as threads com NUMEXPR_MAX_THREADS se tiver jogo aberto.

#### 807. rfft pra sinal real e tamanho de FFT com next_fast_len
**Categoria:** desempenho · **Componente:** numpy.fft e scipy.fft · **Esforço:** baixo · **Risco:** baixo

Usar np.fft.rfft (e irfft) em sinal real de sensor ou áudio, no lugar de np.fft.fft, e completar o tamanho com n=scipy.fft.next_fast_len(len(x), real=True) quando o número de amostras é primo ou tem fator primo grande.

**Ganho:** 4 milhões de amostras reais: rfft em 107 contra 203 ms da fft (1,9 vez); sinal com 1.000.003 amostras: 10,2 ms com n=1.012.500 contra 167 ms no tamanho original (16 vezes), mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Completar com zeros muda levemente a resolução em frequência (as raias ficam em outro espaçamento); para medir amplitude de uma raia exata, escolher o tamanho a mão. O scipy.fft não ganhou do np.fft aqui (veja nao_y).

#### 808. statistics.fmean ou numpy, nunca statistics.mean e stdev em lista grande
**Categoria:** desempenho · **Componente:** Python (statistics) · **Esforço:** baixo · **Risco:** baixo

Em scripts que tiram média e desvio de muitas leituras, trocar statistics.mean e statistics.stdev por statistics.fmean ou, se o numpy já estiver carregado, por np.mean e np.std(ddof=1).

**Ganho:** Lista de 1 milhão de leituras: statistics.mean mais stdev em 668 ms contra fmean em 9,1 ms (73 vezes) e numpy em 3,2 ms com array ou 33,8 ms convertendo a lista, mediana de 3 a 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** statistics.mean é lento porque soma com frações exatas; para medição física essa exatidão não serve para nada. Até o Python 3.13 a biblioteca padrão não tem um stdev rápido; para desvio, usar numpy.

#### 809. scipy.signal.lfilter no lugar de laço pra filtro digital
**Categoria:** desempenho · **Componente:** SciPy · **Esforço:** baixo · **Risco:** baixo

Aplicar filtros IIR e FIR (passa-baixa RC, média móvel exponencial) com scipy.signal.lfilter(b, a, x) em vez de um laço for em Python sobre as amostras.

**Ganho:** Filtro RC em 5 milhões de amostras: 29 ms com lfilter contra 398 ms no laço de Python puro (13,7 vezes), mediana de 5, com resultado igual.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Precisa traduzir a recorrência para os coeficientes b e a (aqui b=[k] e a=[1, -(1-k)]). Para filtro de ordem alta usar sosfilt, que é numericamente mais estável.

#### 810. numba com cache=True pra laço numérico que não vetoriza
**Categoria:** desempenho · **Componente:** Numba · **Esforço:** médio · **Risco:** baixo

Para laços numéricos que não têm forma vetorizada (simulação passo a passo, máquina de estados sobre amostras), decorar a função com @numba.njit(cache=True).

**Ganho:** Recorrência em 5 milhões de amostras: 32,6 ms com numba já compilado contra 398 ms em Python puro (12 vezes), mediana de 5; o cache=True corta o processo de 963 para 722 ms (25%) por não recompilar a cada execução.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** A primeira compilação custa uns 600 ms, então para menos de alguns milhões de passos o ganho some. Só funciona com numpy e tipos simples; pandas e objetos ficam de fora.

#### 811. scipy.sparse pra análise nodal de circuito grande
**Categoria:** desempenho · **Componente:** SciPy (sparse) · **Esforço:** médio · **Risco:** baixo

Montar a matriz de condutância de circuitos e malhas grandes como matriz esparsa (scipy.sparse, formato CSC) e resolver com scipy.sparse.linalg.spsolve, em vez de np.linalg.solve numa matriz densa.

**Ganho:** Malha de resistores 60x60 (3.600 nós): 22 ms contra 1.083 ms do solve denso (49 vezes), e 0,23 MB contra 103,7 MB de matriz, mediana de 3 a 5, mesmo resultado.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com poucas dezenas de nós a matriz densa é mais simples e igualmente rápida. Montar com lil ou coo e converter para csc antes de resolver.

#### 812. OPENBLAS_NUM_THREADS=1 em script com muita matriz pequena
**Categoria:** desempenho · **Componente:** OpenBLAS (numpy e scipy) · **Esforço:** baixo · **Risco:** baixo

Exportar OPENBLAS_NUM_THREADS=1 nos scripts e notebooks que resolvem muitos sistemas pequenos e quando houver jogo ou compilação rodando junto, deixando as threads só para quem multiplica matriz grande com o PC livre.

**Ganho:** Com a máquina ocupada: 2.000 solves de 100x100 em 130 ms com 1 thread contra 371 ms com 2 e 14.758 ms com 4 (mais de 100 vezes); até o solve 1500x1500 ficou em 48 contra 439 ms, mediana de 3 a 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido numa máquina de 4 núcleos já carregada por outros processos, onde as threads do OpenBLAS ficam brigando por núcleo. No 4600G parado, matriz grande ganha com mais threads; o ganho certo é em matriz pequena e com o PC ocupado.

#### 813. Operações in-place no numpy pra vetor grande
**Categoria:** memória · **Componente:** numpy · **Esforço:** baixo · **Risco:** baixo

Em contas sobre vetores grandes, usar a *= 2, a += 1 ou o parâmetro out= das ufuncs quando o vetor original não é mais necessário, em vez de escrever b = (a*2+1)/3 que cria um vetor temporário a cada operação.

**Ganho:** 50 milhões de floats (400 MB): pico de 413 MB contra 1.176 MB (2,8 vezes menos RAM) e 508 contra 791 ms, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só serve quando pode sobrescrever o vetor. Para expressão longa, numexpr também evita os temporários.

#### 814. np.load com mmap_mode pra ler pedaço de arquivo .npy grande
**Categoria:** memória · **Componente:** numpy · **Esforço:** baixo · **Risco:** baixo

Abrir arquivos .npy grandes com np.load(caminho, mmap_mode="r") quando o script só usa uma fatia ou algumas colunas.

**Ganho:** Arquivo de 800 MB lendo 100 mil linhas de uma coluna: 29 MB de pico contra 788 MB carregando tudo, e 187 contra 416 ms, mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com o arquivo fora do cache do disco a primeira leitura depende do NVMe. Se o script acaba lendo o arquivo todo, não há ganho.

#### 815. np.save e np.load no lugar de savetxt e loadtxt pros dados intermediários
**Categoria:** armazenamento · **Componente:** numpy · **Esforço:** baixo · **Risco:** baixo

Guardar matrizes de resultado que só o próprio Python vai ler em .npy (np.save e np.load) e, quando o arquivo tiver que ser texto, ler com pd.read_csv em vez de np.loadtxt ou np.genfromtxt.

**Ganho:** Matriz de 1 milhão por 4: gravar em 6,7 contra 1.575 ms do savetxt (235 vezes) e ler em 4,6 contra 232 ms do loadtxt (50 vezes) e 1.908 ms do genfromtxt; o pd.read_csv lê o mesmo texto em 99 ms, mediana de 3 a 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O .npy não abre em planilha. Para tabela com colunas de tipos diferentes o Parquet já está na lista; o .npy é para matriz numérica pura.

#### 816. math no lugar de numpy pra conta com escalar em laço
**Categoria:** desempenho · **Componente:** Python (math) · **Esforço:** baixo · **Risco:** baixo

Dentro de laços que trabalham com um número de cada vez, usar math.sin, math.exp e similares em vez de np.sin e np.exp, que têm custo fixo alto por chamada.

**Ganho:** 200 mil chamadas de seno vezes exponencial: 11,1 ms com math contra 60,5 ms com numpy (5,5 vezes), mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Se der para vetorizar o laço inteiro, o numpy em array ganha dos dois. math não aceita array nem número complexo (usar cmath).

#### 817. sympy.lambdify pra avaliar fórmula simbólica em muitos pontos
**Categoria:** desempenho · **Componente:** SymPy · **Esforço:** baixo · **Risco:** baixo

Depois de deduzir a fórmula no SymPy (carga de capacitor, ganho de filtro), transformar em função numérica com sympy.lambdify(simbolos, expr, "numpy") e chamar com arrays, em vez de subs e evalf ponto a ponto.

**Ganho:** Carga de um capacitor em 2.000 pontos: 0,01 ms com a função do lambdify contra 892 ms com subs e evalf, mediana de 3 a 5; criar a função custa 0,5 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O lambdify usa precisão de float64; se precisar de precisão arbitrária, aí sim subs e evalf. Complementa o item do SymEngine, que acelera a parte simbólica.

#### 818. Consulta lazy no polars (scan_parquet e scan_csv)
**Categoria:** memória · **Componente:** Polars · **Esforço:** baixo · **Risco:** baixo

Nas consultas que filtram e agregam, usar pl.scan_parquet ou pl.scan_csv com .collect() no fim em vez de read_parquet e read_csv, para o polars ler só as colunas e linhas necessárias.

**Ganho:** Filtro e média por sensor em 2 milhões de linhas: Parquet lazy em 182 ms e 99 MB contra 465 ms e 311 MB lendo tudo (2,6 vezes mais rápido e 3 vezes menos RAM); em CSV, 229 contra 392 MB com o tempo quase igual, mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** No CSV o arquivo ainda precisa ser varrido inteiro, então o ganho é só de memória. Complementa os itens do polars e do Parquet.

#### 819. sqlite3 .import pra carregar CSV num banco
**Categoria:** ferramentas · **Componente:** sqlite3 (linha de comando) · **Esforço:** baixo · **Risco:** baixo

Carregar CSV grande num banco SQLite com sqlite3 banco.db -cmd ".mode csv" ".import arquivo.csv tabela" em vez de um script Python com csv.reader e executemany.

**Ganho:** 2 milhões de linhas: 1.952 contra 3.437 ms do Python numa transação só (1,8 vez), mediana de 3, com 12 MB de RAM.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** As colunas ficam sem tipo declarado (texto) se a tabela não existir antes; criar a tabela com os tipos certos e depois usar .import --skip 1 resolve.

#### 820. Índice no SQLite nas colunas usadas no where
**Categoria:** desempenho · **Componente:** SQLite · **Esforço:** baixo · **Risco:** baixo

Criar índice (CREATE INDEX ix ON tabela(sensor, canal)) nas colunas que aparecem em where e join das consultas repetidas dos bancos de medição e dos apps próprios.

**Ganho:** Média filtrada por sensor e canal em 2 milhões de linhas: 4,75 contra 109 ms sem índice (23 vezes), mediana de 5; criar o índice levou 1,3 s uma vez.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Índice deixa insert mais lento e ocupa disco; não vale em tabela pequena nem em consulta que lê quase a tabela inteira. Usar EXPLAIN QUERY PLAN para ver se o índice está sendo usado.

#### 821. Miller (mlr) pra conta rápida em CSV pequeno no terminal
**Categoria:** ferramentas · **Componente:** Miller · **Esforço:** baixo · **Risco:** baixo

Para tirar média, contagem ou filtro rápido de CSV pequeno no terminal, usar mlr --icsv --opprint stats1 -a mean -f tensao -g sensor arquivo.csv em vez de abrir um script com pandas.

**Ganho:** CSV de 5 mil linhas: 23,7 ms e 19 MB com mlr contra 604 ms e 126 MB com pandas (25 vezes), mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com arquivo grande o mlr perde: 2 milhões de linhas em 3.694 ms e 660 MB contra 777 ms do pandas. Acima de umas 100 mil linhas, usar polars, DuckDB ou pandas. Para CSV simples sem aspas, o mawk é ainda mais rápido (3,1 ms).

#### 822. data.table (fread e fwrite) no lugar de read.csv e write.csv no R
**Categoria:** desempenho · **Componente:** R (data.table) · **Esforço:** baixo · **Risco:** baixo

Nos scripts R da escola, ler CSV com data.table::fread, agrupar com d[, .(m = mean(tensao)), by = sensor] e gravar com fwrite, em vez de read.csv, aggregate e write.csv.

**Ganho:** 2 milhões de linhas: ler e tirar média por sensor em 561 ms e 264 MB contra 9.152 ms e 564 MB com read.csv e aggregate (16 vezes), mediana de 3; gravar em 422 contra 8.106 ms do write.csv (19 vezes).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O pacote r-cran-data.table tem pouca dependência. O select= do fread baixa mais o pico (210 MB lendo 2 colunas).

#### 823. Pré-alocar e vetorizar no R, nunca crescer vetor com c()
**Categoria:** desempenho · **Componente:** R · **Esforço:** baixo · **Risco:** baixo

Nos laços em R, criar o vetor do tamanho final com numeric(n) antes do laço, ou melhor, trocar o laço por operação vetorizada, em vez de crescer o vetor com v <- c(v, x).

**Ganho:** 200 mil itens: 11 ms pré-alocado e 0,85 ms vetorizado contra 23.692 ms crescendo com c() (mais de 2 mil vezes).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Crescer vetor copia tudo a cada passo, então o custo explode com o tamanho; com poucas centenas de itens não se nota.

#### 824. Vetorizar os scripts do Octave
**Categoria:** desempenho · **Componente:** GNU Octave · **Esforço:** baixo · **Risco:** baixo

Reescrever laços for sobre elementos de vetor nos scripts do Octave como operações de vetor inteiro (y = x*2 + sin(x)), e pré-alocar com zeros(n,1) quando o laço for inevitável.

**Ganho:** 2 milhões de elementos: 26,9 ms vetorizado contra 10.151 ms em laço (377 vezes); 50 mil itens pré-alocados em 93 contra 137 ms crescendo o vetor.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O Octave não tem o compilador JIT do MATLAB, então laço é bem mais caro nele. Complementa os itens de Octave e numpy já na lista.

#### 825. plot com marcador de pixel no lugar de scatter pra muitos pontos
**Categoria:** desempenho · **Componente:** matplotlib · **Esforço:** baixo · **Risco:** baixo

Para nuvem de muitos pontos com a mesma cor e tamanho, usar ax.plot(x, y, ",", linestyle="none") (ou marcador ".") em vez de ax.scatter, que trata cada ponto como objeto separado.

**Ganho:** 1 milhão de pontos salvo em PNG: 178 contra 514 ms do scatter (2,9 vezes), mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Quando cor ou tamanho variam por ponto, o scatter continua necessário. Para vários milhões de pontos, um histograma 2D (hist2d ou hexbin) diz mais e é mais leve.

#### 826. Gráficos em lote com plt.close e figura reaproveitada
**Categoria:** memória · **Componente:** matplotlib · **Esforço:** baixo · **Risco:** baixo

Nos scripts que geram muitos gráficos para relatório, chamar plt.close(fig) depois de cada savefig e, quando o formato é igual, criar a figura uma vez e só trocar os dados com set_ydata antes de salvar.

**Ganho:** 150 figuras: pico de 121 MB com plt.close contra 430 MB sem (3,6 vezes menos RAM), mediana de 3; 60 gráficos com a figura reaproveitada em 1.779 contra 3.139 ms criando uma nova a cada vez (1,8 vez).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Sem plt.close o pyplot guarda todas as figuras e avisa depois de 20. Ao reaproveitar a figura, fixar os limites dos eixos ou chamar ax.relim e autoscale_view.

#### 827. PostgreSQL de teste com synchronous_commit=off
**Categoria:** desempenho · **Componente:** PostgreSQL (postgresql.conf) · **Esforço:** baixo · **Risco:** baixo

Na base de teste e de trabalho escolar, pôr synchronous_commit=off no postgresql.conf (ou com ALTER DATABASE só nessa base), deixando fsync ligado.

**Ganho:** pgbench TPC-B escala 10 com 4 clientes: 7.923 contra 3.027 transações por segundo do padrão, 2,6 vezes mais; com 1 cliente 4.649 contra 2.205, 2,1 vezes; mediana de 3 rodadas de 12 s.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Numa queda de energia se perdem só os últimos commits (até uns 600 ms), sem corromper o banco, diferente de fsync=off. Não usar em base com dado que não pode sumir. No NVMe do PC alvo o fsync custa menos que no disco da nuvem, então o ganho tende a ser menor.

#### 828. Conexão persistente no app que fala com o PostgreSQL
**Categoria:** desempenho · **Componente:** apps e scripts com PostgreSQL · **Esforço:** baixo · **Risco:** baixo

Nos scripts e apps que consultam o PostgreSQL, abrir a conexão uma vez (ou usar um pool pequeno, como o psycopg_pool) em vez de conectar de novo a cada consulta.

**Ganho:** pgbench só leitura com 1 cliente por socket: 45.738 consultas por segundo com conexão aberta contra 191 abrindo uma conexão por consulta, cerca de 240 vezes mais, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Cada conexão é um processo do PostgreSQL: 20 conexões paradas subiram o PSS do servidor de 30,2 para 58,2 MB, então o pool deve ser pequeno (2 a 5 conexões basta pra projeto de casa).

#### 829. shared_buffers pequeno no PostgreSQL de estudo
**Categoria:** memória · **Componente:** PostgreSQL (postgresql.conf) · **Esforço:** baixo · **Risco:** baixo

No PostgreSQL que fica ligado no PC só pra estudo, baixar shared_buffers de 128MB para 16MB.

**Ganho:** Depois de 8 s de pgbench o servidor ficou com 39,6 MB de PSS contra 95,9 MB com o padrão de 128MB (59% menos) e RSS de 80 contra 141 MB; parado, 23,1 contra 28,8 MB; mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** A vazão caiu um pouco (3.248 contra 3.724 transações por segundo, dentro do ruído desta máquina). Com base maior que alguns GB ou uso pesado, voltar ao padrão; o cache de páginas do kernel segura a maior parte da leitura.

#### 830. JIT desligado no PostgreSQL de base pequena
**Categoria:** desempenho · **Componente:** PostgreSQL (postgresql.conf) · **Esforço:** baixo · **Risco:** baixo

Pôr jit=off no postgresql.conf das bases pequenas de estudo, onde a compilação do LLVM custa mais do que economiza.

**Ganho:** Consulta de agregação em 1 milhão de linhas: 49,4 ms com jit=off contra 61,8 ms com JIT, 20% mais rápido, mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O JIT só compensa em consultas analíticas longas, de segundos, em tabelas grandes. Dá pra ligar só na sessão com SET jit=on quando precisar.

#### 831. COPY no lugar de INSERT linha por linha no PostgreSQL
**Categoria:** desempenho · **Componente:** scripts de carga em PostgreSQL · **Esforço:** baixo · **Risco:** baixo

Pra carregar dados (CSV de sensor, planilha, dump de teste) no PostgreSQL, usar COPY (ou \copy no psql e cursor.copy no psycopg) em vez de um INSERT por linha.

**Ganho:** 20 mil linhas: 43 ms com COPY contra 1.860 ms com INSERT em autocommit (43 vezes) e 308 ms com os INSERT numa transação só (7,2 vezes), mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Se não der pra usar COPY, ao menos pôr os INSERT numa transação (6 vezes mais rápido que autocommit aqui).

#### 832. Tabela UNLOGGED pra dado de teste refazível
**Categoria:** armazenamento · **Componente:** PostgreSQL · **Esforço:** baixo · **Risco:** médio

Criar com CREATE UNLOGGED TABLE as tabelas de teste, de cache ou de importação temporária que dá pra recarregar.

**Ganho:** COPY de 1 milhão de linhas: 287 ms em tabela UNLOGGED contra 374 ms na normal, 23% mais rápido, mediana de 3; a tabela não gera WAL.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Tabela UNLOGGED é esvaziada depois de queda ou desligamento sujo e não vai pra réplica. Nunca usar pra dado que só existe ali.

#### 833. SQLite no lugar do PostgreSQL em app pequeno de um usuário
**Categoria:** memória · **Componente:** apps e projetos escolares · **Esforço:** baixo · **Risco:** baixo

Em app de um usuário só (controle de estoque da bancada, registro de sensor, projeto escolar), usar SQLite em arquivo em vez de manter um PostgreSQL rodando.

**Ganho:** App em Python com 100 mil linhas: 20 mil leituras por chave em 74 ms no SQLite contra 417 ms no PostgreSQL por socket (5,6 vezes), 2 mil inserts em 3 contra 47 ms; e nenhum servidor parado na RAM, contra 28 MB de PSS (73 MB de RSS) do PostgreSQL; mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com vários usuários escrevendo ao mesmo tempo, rede, ou recurso específico do PostgreSQL (tipos, extensões, PostGIS), continuar com o PostgreSQL. Usar WAL e synchronous=NORMAL no SQLite.

#### 834. Consultas preparadas no app com PostgreSQL
**Categoria:** desempenho · **Componente:** apps com PostgreSQL · **Esforço:** baixo · **Risco:** baixo

Nos apps que repetem a mesma consulta, usar consultas preparadas (prepare=True no psycopg 3, ou o cache de preparadas do driver) em vez de mandar o texto da consulta toda vez.

**Ganho:** pgbench só leitura com 4 clientes: 168.698 consultas por segundo com -M prepared contra 134.184 no protocolo simples (26% mais) e 111.868 no estendido sem preparar (51% mais), mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Ganho maior em consulta curta e repetida. Com pool em modo de transação (pgbouncer antigo) as preparadas podem dar erro; o psycopg 3 já prepara sozinho depois de 5 execuções iguais.

#### 835. wal_compression=lz4 no PostgreSQL
**Categoria:** armazenamento · **Componente:** PostgreSQL (postgresql.conf) · **Esforço:** baixo · **Risco:** baixo

Pôr wal_compression=lz4 no postgresql.conf pra comprimir as imagens de página que vão pro WAL.

**Ganho:** 12 mil transações do pgbench depois de um checkpoint: 18,1 MB de WAL contra 70,7 MB sem compressão (74% menos escrita) e vazão igual ou melhor (3.889 contra 3.699 transações por segundo), mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** zstd gerou ainda menos (12,7 MB) mas a vazão caiu 20%, então lz4 é o melhor equilíbrio. O ganho é menos escrita no NVMe e backup de WAL menor.

#### 836. pg_dump com compressão zstd
**Categoria:** ferramentas · **Componente:** pg_dump · **Esforço:** baixo · **Risco:** baixo

Fazer backup das bases com pg_dump -Fc -Z zstd em vez do -Fc padrão (gzip).

**Ganho:** Base de 1 milhão de contas: 526 ms com zstd contra 900 ms com gzip, 42% mais rápido, mediana de 3, com arquivo quase do mesmo tamanho (6,3 contra 5,7 MB).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Precisa do pg_restore 16 ou mais novo pra restaurar. lz4 foi parecido em tempo (575 ms) mas gerou 9,3 MB. Dump em diretório com -j4 não ganhou nada numa base pequena assim.

#### 837. TOAST com lz4 nos textos grandes do PostgreSQL
**Categoria:** desempenho · **Componente:** PostgreSQL (postgresql.conf) · **Esforço:** baixo · **Risco:** baixo

Pôr default_toast_compression=lz4 no postgresql.conf (ou COMPRESSION lz4 na coluna) pra textos e JSON grandes, como relatórios e logs guardados no banco.

**Ganho:** Inserir 30 mil textos de 6 KB: 128 ms com lz4 contra 832 ms com o pglz padrão, 6,5 vezes mais rápido, e tabela de 4,5 contra 6,4 MB, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Vale só pra linha nova; as antigas ficam com pglz até serem reescritas. O texto do teste era bem repetitivo; com texto variado a diferença de tamanho muda.

#### 838. Índice BRIN na coluna de tempo dos logs de sensor
**Categoria:** armazenamento · **Componente:** PostgreSQL · **Esforço:** baixo · **Risco:** baixo

Nas tabelas de leitura de sensor e de log que só crescem em ordem de tempo, criar o índice da coluna de tempo como BRIN em vez de B-tree.

**Ganho:** 2 milhões de leituras: índice de 24 KB contra 43.896 KB do B-tree (cerca de 1.800 vezes menor) e criado em 208 contra 514 ms; a consulta de uma hora ficou em 2,09 contra 1,69 ms, mediana de 3 a 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só funciona bem se as linhas entram na ordem do tempo. Pra busca de uma linha exata ou coluna fora de ordem, B-tree continua melhor.

#### 839. Valkey guardando leituras em hashes pequenos
**Categoria:** memória · **Componente:** Valkey/Redis · **Esforço:** médio · **Risco:** baixo

Agrupar muitos valores pequenos (leituras de sensor, contadores) em hashes de até cerca de 100 campos, com chave tipo sensor:{id/100} e campo id%100, em vez de uma chave solta por valor.

**Ganho:** 200 mil valores pequenos: used_memory de 2,5 MB em hashes contra 15,1 MB com chaves soltas (6 vezes menos) e RSS de 14,8 contra 29,6 MB, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Funciona enquanto o hash cabe no listpack (hash-max-listpack-entries 128 e valores curtos). Não dá TTL por campo nas versões antigas.

#### 840. maxmemory com allkeys-lru no Valkey de cache
**Categoria:** memória · **Componente:** Valkey (valkey.conf) · **Esforço:** baixo · **Risco:** médio

No Valkey usado só como cache, pôr maxmemory 64mb e maxmemory-policy allkeys-lru no valkey.conf.

**Ganho:** Carregando 500 mil chaves de 200 B: RSS de 77,3 MB com o teto contra 165,9 MB sem teto (53% menos), mediana de 3; ficaram 210.665 chaves, as mais recentes.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** As chaves mais antigas somem sozinhas; não usar em Valkey que guarda dado que não pode sumir (fila, sessão). A carga ficou 20% mais lenta por causa da expulsão.

#### 841. Pipeline ou MGET nos acessos em lote ao Valkey
**Categoria:** desempenho · **Componente:** apps com Valkey/Redis · **Esforço:** baixo · **Risco:** baixo

Quando o app lê ou grava muitas chaves de uma vez, mandar em pipeline (pipeline do cliente) ou com MGET/MSET em vez de um comando por ida e volta.

**Ganho:** 30 mil GET de um cliente Python: 146 ms com pipeline e 133 ms com MGET de 100 contra 570 ms um por um (3,9 e 4,3 vezes), mediana de 5; no valkey-benchmark, 650.759 contra 112.740 GET por segundo com pipeline de 16.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pipeline não é transação; se precisar de atomicidade, usar MULTI ou script Lua.

#### 842. Valkey de cache sem snapshot RDB
**Categoria:** armazenamento · **Componente:** Valkey (valkey.conf) · **Esforço:** baixo · **Risco:** médio

No Valkey usado só como cache, pôr save "" no valkey.conf pra não gravar dump.rdb periodicamente.

**Ganho:** Com o save padrão (3600 1 300 100 60 10000), depois de 3 milhões de SET o Valkey gravou um dump.rdb de 108 MB a cada salvamento; com save vazio não gravou nada e a vazão ficou igual (6.578 contra 6.659 ms), medido 1 vez cada.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Ao reiniciar o cache volta vazio. Se o Valkey guarda dado de verdade, manter o RDB ou usar appendonly.

#### 843. memcached no lugar do Valkey quando é só cache
**Categoria:** memória · **Componente:** cache de chave e valor · **Esforço:** baixo · **Risco:** baixo

Se o projeto usa o Valkey só como cache simples de chave e valor (sem listas, hashes, pub/sub ou persistência), usar memcached.

**Ganho:** Parado: 5,1 MB de RSS contra 12,8 MB do Valkey; com 200 mil chaves de 100 B, 43,3 contra 52,2 MB (17% menos), mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** memcached não persiste nem tem tipos de dados; o limite padrão de memória dele é 64 MB (-m). Pra fila, contador atômico complexo ou pub/sub, ficar no Valkey.

#### 844. lighttpd pro site estático de casa
**Categoria:** memória · **Componente:** servidor web local · **Esforço:** baixo · **Risco:** baixo

Pra servir site estático, documentação ou painel de projeto na rede de casa, usar lighttpd em vez de Caddy ou nginx com vários workers.

**Ganho:** index.html com wrk, intercalado: lighttpd fez 107.083 requisições por segundo com 3,0 MB de RSS (1,3 MB de PSS), contra 40.340 e 46,3 MB do Caddy e 68.525 e 10,5 MB do nginx com 1 worker; mediana de 5. O python http.server fez 622.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** nginx com 4 workers passa o lighttpd em vazão (170 mil por segundo) gastando 21 MB. Caddy só vale se precisar do HTTPS automático.

#### 845. Arquivos estáticos pré-comprimidos (gzip_static ou precompressed)
**Categoria:** desempenho · **Componente:** nginx e Caddy · **Esforço:** baixo · **Risco:** baixo

Gerar .gz (e .br) dos JS, CSS e HTML no build e ligar gzip_static on no nginx, ou file_server { precompressed br gzip } no Caddy, em vez de comprimir a cada requisição.

**Ganho:** JS de 300 KB: nginx com gzip_static 62.346 requisições por segundo contra 306 com gzip na hora; Caddy com precompressed 27.947 contra 569 e RSS de 44 contra 103 MB; mediana de 3. O .br (brotli 11) ficou 17% menor que o .gz (65.936 contra 79.068 bytes).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Precisa refazer os .gz e .br a cada build; arquivo velho é servido se esquecer. O nginx do Void precisa do módulo brotli à parte pra servir .br.

#### 846. worker_processes 1 no nginx de uso pessoal
**Categoria:** memória · **Componente:** nginx · **Esforço:** baixo · **Risco:** baixo

No nginx que serve só a máquina ou a rede de casa, pôr worker_processes 1 (ou 2) em vez de auto, que abre um worker por núcleo lógico (12 no 4600G).

**Ganho:** Com 4 workers o nginx ficou com 20,9 MB de RSS depois da carga contra 10,5 MB com 1 worker (50% menos), mediana de 5; e 1 worker ainda fez 68.525 requisições por segundo.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com 12 núcleos lógicos a economia no PC alvo deve ser maior que aqui. Pra servidor com muito acesso de verdade, voltar ao auto.

#### 847. mosquitto como broker MQTT da bancada
**Categoria:** memória · **Componente:** broker MQTT · **Esforço:** baixo · **Risco:** baixo

Pros projetos de ESP32 e sensores, usar o mosquitto ligado só em 127.0.0.1 ou na rede de casa, em vez de broker escrito em Python ou Java.

**Ganho:** mosquitto parado com 7,6 MB de RSS contra 38,5 MB do amqtt (5 vezes menos), e continuou assim com 20 clientes conectados; 20 mil mensagens QoS 0 em 1.303 contra 2.336 ms (1,8 vez mais rápido), mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com QoS 1 o cliente Python virou o gargalo e o amqtt chegou na frente (353 contra 692 ms). Pôr senha e listener só na rede local se o ESP32 se conectar de fora da máquina.

#### 848. QoS 0 nas leituras de sensor que se repetem
**Categoria:** desempenho · **Componente:** projetos MQTT · **Esforço:** baixo · **Risco:** baixo

Publicar leituras periódicas de sensor (temperatura, tensão) com QoS 0 e deixar QoS 1 só pra comandos e eventos que não podem se perder.

**Ganho:** 5 mil mensagens no mosquitto: 421 ms com QoS 0 contra 1.797 ms com QoS 1 (4,3 vezes) e 2.496 ms com QoS 2 (5,9 vezes), mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com QoS 0 uma leitura pode se perder se o Wi-Fi do ESP32 cair; pra sensor que manda de novo em segundos, tanto faz. Menos ida e volta também gasta menos bateria no ESP32.

#### 849. Pacotes de IA só pra CPU: PyTorch sem CUDA e xgboost-cpu
**Categoria:** armazenamento · **Componente:** pip (torch, xgboost) · **Esforço:** baixo · **Risco:** baixo

Nos ambientes Python e na documentação do Nula, instalar o PyTorch pelo índice só CPU do próprio PyTorch e o xgboost-cpu no lugar do xgboost, porque o pip padrão no Linux puxa as bibliotecas CUDA da NVIDIA, que não rodam na RX 580.

**Ganho:** pip install torch 2.15 resolve 2.862 MB de download, dos quais cerca de 2.337 MB são CUDA, cuDNN, NCCL e triton; o torch instalado ocupa 1.183 MB, com 496 MB só de libtorch_cuda. O xgboost baixa 252 MB (o nvidia-nccl-cu13 sozinho tem 197 MB) contra 5,5 MB do xgboost-cpu, 46 vezes menos. Tamanhos tirados do relatório do pip e do PyPI.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Não deu pra medir a roda só CPU do PyTorch porque o servidor dela está bloqueado aqui. Também não adianta instalar o torch do PyPI com --no-deps: o import falha sem a libcudart. Pra usar a RX 580 com ROCm o caminho é outro índice e o suporte oficial ao gfx803 já acabou.

#### 850. HistGradientBoosting no lugar do GradientBoosting
**Categoria:** desempenho · **Componente:** scikit-learn · **Esforço:** baixo · **Risco:** baixo

Trocar GradientBoostingClassifier e GradientBoostingRegressor por HistGradientBoostingClassifier e HistGradientBoostingRegressor nos trabalhos e scripts de aprendizado de máquina.

**Ganho:** 20 mil linhas, 30 colunas, 200 árvores: GradientBoosting 25.714 ms contra HistGradientBoosting com 1 thread 1.122 ms, 23 vezes mais rápido, e o acerto ainda subiu de 90,5% para 95,5%, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com menos de uns mil exemplos a diferença some. O HistGradientBoosting aceita valores faltando direto e tem parada antecipada sozinha acima de 10 mil linhas, então o resultado pode mudar um pouco em relação ao antigo.

#### 851. OMP_WAIT_POLICY=PASSIVE no treino de modelo com o PC ocupado
**Categoria:** desempenho · **Componente:** libgomp (scikit-learn, LightGBM, XGBoost, faiss) · **Esforço:** baixo · **Risco:** baixo

Exportar OMP_WAIT_POLICY=PASSIVE nos scripts de treino que rodam em segundo plano ou com jogo aberto, pra as threads do OpenMP dormirem em vez de girar esperando trabalho.

**Ganho:** Treino do HistGradientBoosting com 4 threads e a máquina ocupada por outros processos (carga de 5 a 10 em 4 núcleos): 20.972 ms no padrão contra 2.161 ms com PASSIVE, 9,7 vezes mais rápido, mediana de 3 intercalada.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com a máquina parada o PASSIVE ficou 15% mais lento (2.150 contra 1.873 ms), por isso é pra tarefa de fundo e PC disputado, não pro padrão global. Diferente do item do OpenBLAS com 1 thread: aqui as threads continuam, só param de girar à toa; com 1 thread o mesmo treino levou 1.864 ms.

#### 852. ExtraTrees no lugar de RandomForest
**Categoria:** desempenho · **Componente:** scikit-learn · **Esforço:** baixo · **Risco:** baixo

Experimentar ExtraTreesClassifier e ExtraTreesRegressor antes do RandomForest nos trabalhos de classificação e regressão com tabela.

**Ganho:** 50 mil linhas, 100 árvores, 1 thread: RandomForest 22.745 ms contra ExtraTrees 5.722 ms, 4,0 vezes mais rápido, com acerto de 95,67% contra 95,73%, mediana de 3; com 4 threads 12.603 contra 3.188 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Em dados com muito ruído o ExtraTrees pode errar um pouco mais; vale conferir com validação cruzada. Se o problema pede GBDT, o HistGradientBoosting costuma acertar mais que os dois.

#### 853. max_bin 63 no LightGBM pra treinar mais rápido
**Categoria:** desempenho · **Componente:** LightGBM · **Esforço:** baixo · **Risco:** baixo

Usar max_bin=63 no LightGBM quando o treino é longo (muitas árvores ou muitas linhas) e a última casa decimal do acerto não importa.

**Ganho:** 100 mil linhas, 2.000 árvores, 1 thread: 12.686 ms com max_bin 63 contra 17.032 a 18.551 ms com o padrão 255, de 25% a 32% mais rápido, com acerto de 98,04% contra 98,12%, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Coluna com muitos valores distintos e importantes perde detalhe; aí volta pro 255. A parada antecipada que testei junto não disparou porque o modelo ainda melhorava, então não entra na conta.

#### 854. HalvingRandomSearchCV no lugar do GridSearchCV
**Categoria:** desempenho · **Componente:** scikit-learn · **Esforço:** baixo · **Risco:** baixo

Ajustar hiperparâmetros com HalvingRandomSearchCV (com min_resources='exhaust') em vez de GridSearchCV, que testa toda combinação com todos os dados.

**Ganho:** 36 combinações do HistGradientBoosting, validação em 3 partes, 20 mil linhas, 1 thread: GridSearchCV 97.713 ms contra Halving 50.482 ms, 1,9 vez mais rápido, e melhor nota de 96,65% contra 96,89%, uma execução de cada.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com o min_resources padrão o Halving levou só 5.789 ms (17 vezes menos), mas decide com poucas linhas no fim; achou parâmetros parecidos, só que é melhor conferir o vencedor com todos os dados.

#### 855. LinearSVC no lugar de SVC com núcleo linear
**Categoria:** desempenho · **Componente:** scikit-learn · **Esforço:** baixo · **Risco:** baixo

Usar LinearSVC (ou LogisticRegression) sempre que o modelo for linear, em vez de SVC(kernel='linear').

**Ganho:** 15 mil linhas, 50 colunas: SVC(kernel='linear') 40.432 ms contra LinearSVC 70 ms, 577 vezes mais rápido, acerto de 82,0% contra 81,2%.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Se o problema não é linear, o SVC com núcleo rbf é que resolve: aqui 1.678 ms e 97,8% de acerto. O SVC cresce mais ou menos com o quadrado das linhas, então acima de umas 20 mil fica impraticável.

#### 856. Modelo do scikit-learn convertido pra ONNX pra prever uma linha
**Categoria:** desempenho · **Componente:** skl2onnx e onnxruntime · **Esforço:** médio · **Risco:** baixo

Nos programas que fazem previsão de uma entrada por vez (serviço, botão de interface, laço de sensor), converter o modelo treinado com skl2onnx e rodar no onnxruntime em vez de chamar predict do scikit-learn.

**Ganho:** Previsão de uma linha: HistGradientBoosting 2,117 ms no scikit-learn contra 0,009 ms no onnxruntime; RandomForest 30,478 contra 0,010 ms; regressão logística 0,088 contra 0,005 ms, mediana de 5; os rótulos bateram em 100% de 2.000 linhas.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Quase todo o tempo do scikit-learn numa linha é validação e despacho de threads. Nem todo estimador tem conversor; o ONNX do HistGradientBoosting também ficou menor (442 contra 757 KB).

#### 857. Prever em lote, não uma linha por vez
**Categoria:** desempenho · **Componente:** scikit-learn e onnxruntime · **Esforço:** baixo · **Risco:** baixo

Quando há várias entradas pra classificar (arquivos, leituras guardadas), juntar tudo num array e chamar predict uma vez só.

**Ganho:** HistGradientBoosting: 100 linhas uma por vez 195 ms contra 2,1 ms num lote só, 92 vezes mais rápido, mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Lote enorme ocupa RAM proporcional; pra milhões de linhas, fatiar em blocos de alguns milhares.

#### 858. LightGBM: booster.predict direto pra uma linha
**Categoria:** desempenho · **Componente:** LightGBM · **Esforço:** baixo · **Risco:** baixo

Pra prever uma entrada por vez, guardar m.booster_ e chamar booster.predict(x, num_threads=1) em vez de LGBMClassifier.predict_proba.

**Ganho:** Uma linha: predict_proba 0,718 ms com n_jobs padrão e 0,446 ms com n_jobs=1, contra 0,027 ms no booster.predict com 1 thread, 16 vezes mais rápido que o melhor caso da interface do scikit-learn, mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Em classificação binária o booster devolve só a probabilidade da classe positiva e não confere nomes de colunas; quem chama precisa mandar as colunas na ordem do treino.

#### 859. RandomForest com n_jobs=1 na hora de prever
**Categoria:** desempenho · **Componente:** scikit-learn · **Esforço:** baixo · **Risco:** baixo

Depois de treinar com n_jobs=-1, chamar modelo.set_params(n_jobs=1) antes de usar o RandomForest pra prever poucas linhas.

**Ganho:** RandomForest de 100 árvores, uma linha: 32,9 ms com n_jobs=-1 contra 5,2 ms com n_jobs=1, 6,4 vezes mais rápido, mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pra lote grande (milhares de linhas) o n_jobs=-1 volta a compensar. Se der pra converter pra ONNX, fica ainda mais rápido (item do skl2onnx).

#### 860. int8 dinâmico em MLP e camadas lineares no onnxruntime
**Categoria:** desempenho · **Componente:** onnxruntime.quantization · **Esforço:** baixo · **Risco:** médio

Passar os modelos com camadas lineares (MLP, cabeças de classificação) por quantize_dynamic com pesos int8 antes de distribuir ou rodar no Nula.

**Ganho:** MLP 512-1024-1024-1024-10: uma entrada 0,507 contra 0,236 ms com 1 thread (2,1 vezes); lote de 64 2,833 contra 0,520 ms (5,4 vezes); arquivo de 10.292 contra 2.584 KB; mesma classe vencedora em 98% das entradas e erro médio de 2,7%, mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O Xeon daqui tem AVX-512 VNNI e o Zen 2 só AVX2, então no 4600G o ganho deve ser menor. Em rede convolucional o int8 dinâmico ficou 6 vezes mais lento (ver a lista do que não vale); lá precisa de quantização estática com calibração. Conferir o acerto no conjunto de teste antes de trocar.

#### 861. onnxruntime pra rodar modelo pronto em ferramenta de linha de comando
**Categoria:** memória · **Componente:** onnxruntime, JAX e OpenVINO · **Esforço:** baixo · **Risco:** baixo

Nas ferramentas e scripts que só rodam um modelo já treinado, carregar o .onnx com onnxruntime em vez de importar JAX, PyTorch ou OpenVINO.

**Ganho:** Ferramenta que carrega um MLP e roda uma vez: onnxruntime 265 ms e 85 MB contra JAX com jit 954 ms e 280 MB e OpenVINO 353 ms e 144 MB, mediana de 5; no disco 78 MB contra 347 MB do JAX e 185 MB do OpenVINO. Por chamada também ganhou: 0,507 contra 0,803 ms do JAX com jit numa entrada.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Treinar continua sendo no framework de origem; o onnxruntime é pra rodar. O OpenVINO tentou mandar telemetria pra fora na primeira execução; se for usado, desligar com opt_in_out --opt_out.

#### 862. Sessão do onnxruntime criada uma vez e reaproveitada
**Categoria:** desempenho · **Componente:** onnxruntime · **Esforço:** baixo · **Risco:** baixo

Nos scripts que passam várias entradas pelo mesmo modelo, criar o InferenceSession uma vez fora do laço (ou guardar em variável global do serviço) em vez de abrir o modelo a cada arquivo.

**Ganho:** 100 entradas no MLP: 2.276 ms criando a sessão a cada entrada contra 63 ms com uma sessão só, 36 vezes mais rápido, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Criar a sessão desse MLP leva uns 36 ms; com modelo maior a diferença cresce. A sessão ocupa a RAM do modelo enquanto viver.

#### 863. onnxruntime sem spin nas tarefas que rodam de vez em quando
**Categoria:** energia · **Componente:** onnxruntime · **Esforço:** baixo · **Risco:** baixo

Nos serviços e scripts que rodam modelo ONNX espaçado (classificação em segundo plano, reconhecimento periódico), criar a sessão com session.intra_op.allow_spinning=0 e session.inter_op.allow_spinning=0, pra as threads dormirem entre as chamadas.

**Ganho:** CNN pequena com 4 threads, 200 chamadas espaçadas de 20 ms: 12,4 s de CPU com spin contra 0,38 s sem, 32 vezes menos CPU (de 299% para 9% de um núcleo), mediana de 3; cada chamada sobe de 0,47 para 0,93 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Em laço apertado de alto volume (lote atrás de lote) o spin ajuda a latência e pode ficar ligado. Com jogo aberto, o spin rouba núcleos do jogo à toa.

#### 864. Índice HNSW do faiss pra busca em vetores
**Categoria:** desempenho · **Componente:** faiss-cpu · **Esforço:** médio · **Risco:** baixo

Pra procurar parecidos em coleções de vetores (embeddings de notas, imagens, busca semântica local) a partir de umas 50 mil entradas, usar faiss.IndexHNSWFlat em vez de força bruta com numpy ou NearestNeighbors.

**Ganho:** 100 mil vetores de 384 dimensões, 1.000 consultas, 1 thread: HNSW 161 ms contra 1.096 ms da força bruta com numpy (6,8 vezes) e 1.503 ms do NearestNeighbors do scikit-learn, achando 99,6% dos mesmos 10 vizinhos, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Montar o índice levou 16,4 s e ele ocupa 172 MB contra 146 MB do índice exato. Com poucas mil entradas a força bruta já é instantânea e não vale a complicação.

#### 865. Vetores em 8 bits (SQ8) quando a RAM aperta
**Categoria:** memória · **Componente:** faiss-cpu · **Esforço:** baixo · **Risco:** médio

Quando a coleção de vetores não cabe folgada na RAM junto com o resto (jogo, navegador), guardar o índice com faiss.IndexScalarQuantizer em 8 bits em vez de float32.

**Ganho:** 100 mil vetores de 384 dimensões: índice de 37 MB contra 146 MB (4 vezes menos RAM), achando 96,1% dos 10 vizinhos certos; a busca ficou parecida, 2.938 contra 2.649 ms no índice exato, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Perde um pouco de precisão (cerca de 4% dos vizinhos trocados); pra busca semântica de anotações costuma ser aceitável, pra deduplicação exata não. Dá pra juntar com HNSW (IndexHNSWSQ), que não medi.

#### 866. Modelo grande salvo com joblib e lz4
**Categoria:** armazenamento · **Componente:** joblib · **Esforço:** baixo · **Risco:** baixo

Salvar modelos grandes do scikit-learn (florestas, KNN) com joblib.dump(modelo, arquivo, compress=('lz4', 3)) em vez de pickle puro.

**Ganho:** RandomForest de 100 árvores treinado em 50 mil linhas: 80,7 MB em pickle contra 13,5 MB com lz4, 6 vezes menor; carregar leva 149 ms contra 102 a 134 ms sem compressão; zlib 3 fica com 13,3 MB mas carrega em 377 ms e lzma com 8,0 MB leva 639 ms e 7 s pra gravar.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Precisa do pacote lz4 instalado. Modelo pequeno (regressão, GBDT de poucas centenas de KB) não ganha nada que importe.

#### 867. Sincronizar por tamanho e data, sem checksum no dia a dia
**Categoria:** armazenamento · **Componente:** rsync e rclone · **Esforço:** baixo · **Risco:** baixo

Nos scripts de espelho e backup, rodar rsync -a e rclone sync no modo padrão (tamanho e data) e deixar -c e --checksum pra uma conferência mensal ou pro rclone check.

**Ganho:** Pasta de 288 MB em 2.000 arquivos sem mudança, com tudo no cache: rsync -a 44 ms contra rsync -ac 835 ms (19 vezes); rclone sync 107 ms contra --checksum 752 ms (7 vezes), mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com o cache frio o checksum ainda lê a pasta inteira do disco, então a diferença real é maior. Programa que muda o arquivo e devolve a data antiga engana a comparação; por isso a conferência periódica.

#### 868. Reaproveitar a conexão nos scripts Python que falam HTTP
**Categoria:** ferramentas · **Componente:** requests e httpx · **Esforço:** baixo · **Risco:** baixo

Nos scripts que fazem vários pedidos ao mesmo servidor, usar requests.Session (ou httpx.Client) em vez de chamar requests.get solto a cada vez.

**Ganho:** 20 pedidos pequenos ao pypi.org: 1.332 ms com requests.get a cada vez contra 447 ms com uma Session, 3,0 vezes mais rápido, mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Aqui cada conexão nova passa por um proxy, o que encarece a conta; em casa o ganho é o aperto de mão TCP e TLS de cada pedido, menor em servidor perto e maior em servidor longe.

#### 869. Baixar só se mudou: curl -z e wget -N
**Categoria:** ferramentas · **Componente:** curl e wget · **Esforço:** baixo · **Risco:** baixo

Nos scripts que baixam sempre o mesmo arquivo (listas, imagens de referência, firmware), usar curl -R -z arquivo -o arquivo ou wget -N, pra receber resposta 304 quando nada mudou.

**Ganho:** Arquivo de 100 MB num servidor local limitado a 100 Mbit/s: baixar de novo 8.054 ms contra 8 ms com curl -z e 5 ms com wget -N, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O servidor precisa mandar Last-Modified; quando só manda ETag, usar --etag-save e --etag-compare no curl. Sem o -R o curl grava a data local e a comparação ainda funciona, mas fica presa ao relógio da máquina.

#### 870. Downloads em paralelo do curl com HTTP/2, sem forçar --http1.1
**Categoria:** ferramentas · **Componente:** curl · **Esforço:** baixo · **Risco:** baixo

Nos scripts que usam curl -Z, deixar o HTTP/2 (padrão em HTTPS) e tirar --http1.1, pra os arquivos irem multiplexados numa conexão só.

**Ganho:** 30 pacotes pequenos do PyPI (3,5 MB): curl -Z com HTTP/2 158 ms contra 624 ms com --http1.1, 3,9 vezes mais rápido, e 14,5 contra 34,5 MB de RAM; --parallel-immediate não salvou o HTTP/1.1 (572 ms), mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido passando por um proxy, que encarece cada conexão a mais; em casa a diferença deve ser menor. A Steam é exceção conhecida (item da Steam sem HTTP/2).

#### 871. Clone raso (--depth 1) pra só compilar ou testar um projeto
**Categoria:** ferramentas · **Componente:** git · **Esforço:** baixo · **Risco:** baixo

Quando o repositório é só pra compilar, testar ou ler o código atual (fonte de pacote, firmware, projeto de exemplo), clonar com git clone --depth 1; se depois precisar do histórico, git fetch --unshallow completa.

**Ganho:** Repositório sintético com 25 mil commits (.git de 126 MB), clonado por file://: 550 ms e 3 MB de .git contra 8.296 ms e 125 MB no clone completo (15 vezes mais rápido, 98% menos disco) e contra 2.821 ms e 22 MB do clone sem blobs; mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Clone raso não serve pra git log, blame ou bisect no histórico antigo, e alguns fluxos (rebase sobre a origem, push de branch nova para outro remoto) ficam limitados. Pra quem vai trabalhar no histórico, o clone sem blobs (item já na lista) é melhor.

#### 872. Clonar repositório local pelo caminho, não por file://
**Categoria:** armazenamento · **Componente:** git · **Esforço:** baixo · **Risco:** baixo

Pra copiar um repositório que já está no disco (segunda cópia pra testar, backup de trabalho), usar git clone /caminho/repo destino, que cria hardlinks dos objetos, em vez de git clone file:///caminho/repo ou de copiar a pasta.

**Ganho:** Repositório de 126 MB de .git: 259 ms e 1 MB de espaço extra pelo caminho contra 8.296 ms e 125 MB a mais por file:// (32 vezes mais rápido, quase sem gastar disco); mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só funciona no mesmo sistema de arquivos (no Btrfs do PC alvo, dentro do mesmo subvolume); entre discos o git copia tudo. Como os objetos são compartilhados, isso não vale como backup contra disco com defeito.

#### 873. sparse-checkout em modo cone nos repositórios enormes
**Categoria:** ferramentas · **Componente:** git · **Esforço:** baixo · **Risco:** baixo

Em repositórios com milhares de pastas onde você só mexe em algumas (void-packages, monorepo de firmware), clonar com git clone --sparse, escolher as pastas com git sparse-checkout set --cone pasta1 pasta2 e ligar git config index.sparse true.

**Ganho:** Repositório com 15 mil arquivos em 151 pastas, ficando só 3 pastas: clone em 182 ms contra 1.353 ms (7,4 vezes), árvore de trabalho de 2 MB contra 92 MB, git status em 3,6 ms contra 18,0 ms (5 vezes) e git add de um arquivo em 43,7 contra 71,5 ms; mediana de 3 a 7.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com --filter=blob:none junto, o .git também cai (6 MB). Comandos que olham a árvore inteira (git grep sem --cached, build que lê pastas fora do cone) não veem os arquivos de fora; é só rodar sparse-checkout add quando precisar.

#### 874. Fotos e vídeos marcados com -delta no .gitattributes
**Categoria:** desempenho · **Componente:** git (.gitattributes) · **Esforço:** baixo · **Risco:** baixo

Nos repositórios que guardam mídia já comprimida (fotos de relatório, renders, vídeos curtos, PDFs exportados), pôr no .gitattributes uma linha como *.jpg *.png *.mp4 *.pdf -delta, pra o git não procurar diferenças entre arquivos que não se parecem.

**Ganho:** Repositório com 400 imagens comprimidas (117 MB) em 4 versões: primeiro git gc depois do add em 3,00 s contra 5,66 s (47% menos) e repack completo (o que o gc --aggressive e a manutenção pesada fazem) em 640 ms contra 3.371 ms (5,3 vezes), com o mesmo tamanho de 117 MB; mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Não muda o tamanho do repositório, porque arquivo comprimido quase não gera delta. Não pôr -delta em formato de texto ou em arquivo que muda pouco entre versões (SVG, .kicad_sch, planilha em CSV). Mídia grande demais continua melhor fora do git.

#### 875. Arquivos gerados marcados com -diff no .gitattributes
**Categoria:** desempenho · **Componente:** git (.gitattributes) · **Esforço:** baixo · **Risco:** baixo

Marcar com -diff no .gitattributes os arquivos gerados ou exportados que mudam inteiros a cada salvamento (placa .kicad_pcb, gerbers, lockfiles enormes, SVG exportado), pra o git log -p e o git diff só dizerem que o binário mudou.

**Ganho:** Arquivo gerado de 3,8 MB em 300 commits: git log -p dos últimos 100 commits em 10,8 ms e 18 MB de RAM contra 3.135 ms e 106 MB (290 vezes mais rápido), e git diff de 50 commits em 2,1 contra 50,8 ms; mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O diff daquele tipo de arquivo some do log; pra ver um caso específico, git diff --text arquivo. Não afeta o tamanho do repositório nem o merge. Arquivo de texto escrito à mão não deve entrar nessa regra.

#### 876. Submódulos clonados em paralelo e rasos
**Categoria:** ferramentas · **Componente:** git (submódulos do ESP-IDF, Pico SDK e afins) · **Esforço:** baixo · **Risco:** baixo

Ao clonar projetos com muitos submódulos (ESP-IDF, Pico SDK, firmwares de teclado), usar git clone --recurse-submodules -j 8 --shallow-submodules, ou git submodule update --init --depth 1 -j 8 num clone já feito; dá pra fixar com git config --global submodule.fetchJobs 8.

**Ganho:** Projeto com 6 submódulos de 6 mil commits: 469 ms e 15 MB com -j 6 e rasos contra 11.488 ms e 187 MB no padrão sequencial (24 vezes mais rápido, 92% menos disco); só o -j 6 já deu 4.101 ms (2,8 vezes); mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Na internet o paralelismo ajuda ainda mais, porque cada submódulo espera a rede. Submódulo raso não deixa ver o histórico dele; pra mexer num submódulo, rode git fetch --unshallow só dentro dele.

#### 877. status.aheadBehind=false nos repositórios muito atrás do upstream
**Categoria:** ferramentas · **Componente:** git · **Esforço:** baixo · **Risco:** baixo

Nos clones que ficam muito atrás ou à frente do upstream (fork do void-packages parado por meses, branch antiga), ligar git config status.aheadBehind false, pra o git status e o prompt do shell não contarem milhares de commits toda vez.

**Ganho:** Branch 20 mil commits à frente do upstream: git status em 4,7 ms contra 91,0 ms (19 vezes); com commit-graph (item já na lista) o padrão cai pra 17,7 ms, ainda 3,8 vezes mais lento; mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O status passa a dizer só que a branch divergiu, sem os números; git rev-list --count --left-right @{u}...HEAD mostra quando precisar. Em repositório em dia com o upstream não há ganho.

#### 878. exiftool numa chamada só pra pasta inteira
**Categoria:** ferramentas · **Componente:** exiftool (scripts de fotos) · **Esforço:** baixo · **Risco:** baixo

Nos scripts que leem ou mudam metadados de fotos (renomear por data, achar fotos com GPS), passar a pasta ou a lista toda pra um único exiftool (exiftool -r -s3 -DateTimeOriginal pasta, ou -stay_open no PyExifTool) em vez de chamar o exiftool uma vez por arquivo.

**Ganho:** 30 fotos 4000x3000: 148 ms numa chamada contra 2.222 ms com um exiftool por foto (15 vezes), porque cada chamada carrega o Perl e as tabelas de novo; mediana de 3 a 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** A saída em -json custa um pouco mais (202 ms) mas é mais fácil de ler em script. A opção -fast2 não mudou nada com arquivos locais (150 ms).

#### 879. exiv2 pra ler EXIF em script quando não precisa do exiftool
**Categoria:** ferramentas · **Componente:** exiv2 · **Esforço:** baixo · **Risco:** baixo

Pra só ler data, câmera ou GPS de muitas fotos (organizar acervo, listar por data), usar exiv2 -q -K Exif.Photo.DateTimeOriginal *.jpg (ou -pa pra tudo) em vez do exiftool.

**Ganho:** 30 fotos 4000x3000: 6,0 ms com exiv2 contra 148 ms com uma chamada de exiftool (25 vezes) e 66 ms com Pillow getexif em Python; RSS de 12 contra 17 MB; mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O exiftool lê muito mais formatos e notas de fabricante (MakerNotes, vídeo, RAW novo) e grava com mais cuidado; o exiv2 é pra leitura rápida dos campos comuns em JPEG, HEIC e RAW populares.

#### 880. exiftool com -overwrite_original quando a pasta já tem backup
**Categoria:** armazenamento · **Componente:** exiftool · **Esforço:** baixo · **Risco:** médio

Ao gravar metadados (autor, data corrigida, GPS) em fotos que já estão no backup ou num snapshot do Btrfs, usar exiftool -overwrite_original, pra ele não deixar uma cópia foto.jpg_original de cada arquivo.

**Ganho:** 9 fotos (44 MB): a pasta ficou com 44 MB contra 88 MB no padrão (metade do disco), no mesmo tempo (0,28 contra 0,27 s); 3 rodadas.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Sem a cópia _original não há como desfazer pelo exiftool; só usar quando houver snapshot ou backup. Em acervo grande, as cópias somem com espaço sem ninguém perceber.

#### 881. Miniatura embutida no EXIF pra prévia rápida em script
**Categoria:** desempenho · **Componente:** exiv2 e exiftool · **Esforço:** baixo · **Risco:** baixo

Pra montar prévias rápidas de muitas fotos de câmera ou celular (folha de contato, escolha de fotos), extrair a miniatura que já vem dentro do JPEG com exiv2 -et -l destino *.jpg (ou exiftool -b -ThumbnailImage -w %f_th.jpg) em vez de redimensionar cada foto.

**Ganho:** 30 fotos 4000x3000: 9,8 ms com exiv2 e 141 ms com exiftool contra 1.595 ms do vipsthumbnail, que já é o redimensionador mais rápido aqui (160 vezes); mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** A miniatura embutida costuma ter só 160x120 e pode estar desatualizada se a foto foi editada num programa que não a refaz. Fotos de print de tela e imagens da internet geralmente não têm; aí cair pro vipsthumbnail.

#### 882. thumbnail do Pillow e leitura reduzida do OpenCV pra miniatura de JPEG
**Categoria:** desempenho · **Componente:** Pillow e OpenCV · **Esforço:** baixo · **Risco:** baixo

Ao gerar imagem pequena de foto JPEG em Python, usar im.thumbnail((w,h)) do Pillow (que usa draft e decodifica já reduzido) em vez de im.resize, e no OpenCV ler com cv2.IMREAD_REDUCED_COLOR_2, 4 ou 8 antes do resize.

**Ganho:** 30 fotos 4000x3000 pra 341x256: Pillow thumbnail 2.057 ms e 21 MB contra resize 5.998 ms e 68 MB (2,9 vezes, 69% menos RAM); OpenCV reduzido 1.689 ms e 45 MB contra 4.191 ms e 112 MB (2,5 vezes); mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só vale pra JPEG e quando a saída é bem menor que a foto (até metade do tamanho). Pra imagem de análise que precisa da resolução cheia, não use. O thumbnail do Pillow altera a imagem no lugar e mantém a proporção.

#### 883. identify -ping pra ler tamanho de imagem nos scripts
**Categoria:** desempenho · **Componente:** ImageMagick (identify) · **Esforço:** baixo · **Risco:** baixo

Nos scripts que só precisam da largura e altura (separar fotos em pé e deitadas, conferir resolução), usar identify -ping -format '%wx%h' (ou vipsheader, ou Image.open do Pillow sem load) em vez de identify sem -ping.

**Ganho:** 30 fotos 4000x3000: 11,7 ms e 12 MB com -ping contra 3.873 ms e 107 MB sem ele (330 vezes), porque com -format o identify decodifica a imagem inteira; vipsheader deu 43 ms; mediana de 3 a 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com -ping alguns campos que dependem dos pixels (%k número de cores, médias) não saem certos; pra esses precisa decodificar.

#### 884. Girar e cortar JPEG sem perda com jpegtran
**Categoria:** desktop · **Componente:** libjpeg-turbo (jpegtran) · **Esforço:** baixo · **Risco:** baixo

Pra endireitar ou cortar fotos JPEG, usar jpegtran -copy all -rotate 90 (ou -crop) com -perfect ou -trim, ou só corrigir a tag com exiftool -Orientation, em vez de girar no ImageMagick ou num editor que salva de novo.

**Ganho:** 9 fotos 4000x3000: 1.381 ms e 71 MB contra 4.021 ms e 194 MB no convert (2,9 vezes), e ida e volta deu pixels idênticos, enquanto o convert em qualidade 92 perdeu (42,6 dB de PSNR); só trocar a tag de orientação levou 305 ms; mediana de 3 a 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Quando a largura ou a altura não é múltipla de 16 (ou 8), -perfect recusa e -trim corta até 15 pixels da borda; fotos de celular em 4032x3024 giram sem corte. A tag de orientação é ignorada por alguns programas antigos.

#### 885. heif-convert pra passar HEIC do celular pra JPEG
**Categoria:** memória · **Componente:** libheif (heif-convert) · **Esforço:** baixo · **Risco:** baixo

Pra converter as fotos HEIC que vêm do iPhone ou de celulares novos, usar heif-convert -q 90 foto.heic foto.jpg (do pacote libheif) em vez do convert do ImageMagick.

**Ganho:** 8 fotos HEIC 4000x3000: 8.000 ms e 78 MB de RAM contra 10.092 ms e 199 MB no ImageMagick (21% menos tempo, 61% menos RAM); vips copy deu 8.345 ms e 142 MB; mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Quase todo o tempo é a decodificação HEVC do libde265, igual nos três; o ganho do heif-convert é não montar a imagem em 16 bits como o ImageMagick 6. Precisa do plugin libde265 do libheif instalado.

#### 886. cwebp com -m 0 pra converter fotos em lote
**Categoria:** desempenho · **Componente:** libwebp (cwebp) · **Esforço:** baixo · **Risco:** baixo

Ao converter muitas fotos pra WebP (site, galeria, enviar pro grupo), usar cwebp -q 80 -m 0 em vez do padrão -m 4; deixar -m 6 só pra imagem que vai ser servida muitas vezes.

**Ganho:** 9 fotos 1600x1200 em q80: 779 ms com -m 0 contra 1.930 ms no padrão (2,5 vezes), arquivos 3% maiores (1.314.794 contra 1.272.952 bytes) e SSIM igual (0,7956 contra 0,7948); -m 6 levou 3.191 ms pra 8% menos bytes; mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O teste foi com fotos sintéticas com ruído; em foto limpa a diferença de tamanho entre os modos pode ser maior. Pra PNG de interface ou captura de tela sem perda, o item de WebP sem perda continua valendo.

#### 887. vips pra redimensionar imagem gigante (panorama, scan, mapa)
**Categoria:** memória · **Componente:** libvips · **Esforço:** baixo · **Risco:** baixo

Pra reduzir ou converter imagens muito grandes (panorama, scan de A3 a 600 dpi, mapa, render enorme), usar vips resize entrada.jpg saida.jpg 0.5 (ou vipsthumbnail) em vez do convert do ImageMagick, principalmente com jogo ou navegador aberto.

**Ganho:** Panorama 16000x10000: 993 ms e 177 MB de RAM contra 3.326 ms e 2.149 MB no convert (3,4 vezes mais rápido e 12 vezes menos RAM); mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O libvips processa em faixas, sem carregar a imagem inteira; o ImageMagick Q16 guarda 8 bytes por pixel. Se precisar continuar no ImageMagick, o item de -limit memory evita travar o PC.

#### 888. SVT-AV1 no preset 8 no lugar do libaom quando precisar de AV1
**Categoria:** desempenho · **Componente:** ffmpeg (libsvtav1) · **Esforço:** baixo · **Risco:** baixo

Quando for gerar AV1 no processador (clipe pra site ou pra mandar com arquivo pequeno), usar -c:v libsvtav1 -preset 8 -crf 35 em vez de -c:v libaom-av1, cujo padrão no ffmpeg é lentíssimo.

**Ganho:** 6 s de 1080p: SVT-AV1 preset 8 em 9.382 ms, 3,26 MB e SSIM 0,9801 contra libaom cpu-used 6 em 24.483 ms, 2,56 MB e SSIM 0,9793 (2,6 vezes mais rápido; entre os dois pontos medidos do libaom, 2,56 MB com SSIM 0,9793 e 4,14 MB com 0,9813, a qualidade do SVT pediria uns 3,2 MB, quase o mesmo tamanho); o libaom com o padrão do ffmpeg passou de 10 minutos pra 2 s de vídeo; mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O SVT-AV1 usou 1.028 MB de RAM contra 490 MB do libaom; com jogo aberto, prefira preset 10 ou deixe pra depois. Pra gravar jogo e pra arquivar gravações, os itens de VA-API e o não do AV1 continuam valendo.

#### 889. Vídeo de trabalho escolar exportado em 720p
**Categoria:** armazenamento · **Componente:** ffmpeg, Kdenlive e Shotcut · **Esforço:** baixo · **Risco:** baixo

Vídeos de apresentação, relatório e tutorial da escola que vão pro Classroom, WhatsApp ou YouTube podem ser exportados em 1280x720 (no ffmpeg, -vf scale=1280:720) em vez de 1080p.

**Ganho:** 20 s de vídeo em x264 medium crf 23: 5.430 ms, 3,5 MB e 355 MB de RAM em 720p contra 9.998 ms, 13,7 MB e 614 MB em 1080p (46% menos tempo, 75% menos disco); mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com texto pequeno na tela (código, esquema elétrico) o 1080p pode ser necessário pra ler. O WhatsApp já reduz o vídeo de qualquer jeito.

#### 890. CRF numa passada no lugar de duas passadas com bitrate
**Categoria:** desempenho · **Componente:** ffmpeg (x264) · **Esforço:** baixo · **Risco:** baixo

Ao exportar vídeo pra guardar ou publicar, usar -crf (23 no x264) numa passada só, deixando as duas passadas com -b:v só pra quando o arquivo precisa caber num tamanho exato.

**Ganho:** 20 s de 1080p em x264 medium: 10.114 ms com CRF 23 contra 14.630 ms em duas passadas no mesmo bitrate (31% menos tempo), com o mesmo tamanho (13,55 contra 13,62 MB) e SSIM um pouco melhor (0,9943 contra 0,9938); mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com CRF o tamanho final varia com o conteúdo; se o site limita o arquivo (ex.: 25 MB), aí duas passadas acertam melhor.

#### 891. Juntar clipes e trocar de contêiner sem recodificar
**Categoria:** desempenho · **Componente:** ffmpeg (concat e remux) · **Esforço:** baixo · **Risco:** baixo

Pra juntar trechos gravados com as mesmas configurações, usar ffmpeg -f concat -safe 0 -i lista.txt -c copy saida.mp4; pra passar MKV pra MP4 ou tirar só o áudio, usar -c copy ou -vn -c:a copy, sem recodificar.

**Ganho:** Juntar 3 trechos de 1080p: 165 ms contra 9.406 ms recodificando em x264 medium (57 vezes); MKV pra MP4: 92 ms contra 9.493 ms; extrair o áudio: 65 ms contra 170 ms convertendo pra MP3; mediana de 3 a 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Os trechos precisam ter o mesmo codec, resolução e taxa de quadros; com gravações diferentes, só recodificando. Complementa o item de cortar clipes sem recodificar.

#### 892. Extrair quadros de prévia só dos keyframes
**Categoria:** desempenho · **Componente:** ffmpeg · **Esforço:** baixo · **Risco:** baixo

Pra tirar imagens de um vídeo (folha de contato, escolher capa, conferir gravação longa), usar ffmpeg -skip_frame nokey -i video.mp4 -fps_mode vfr q%03d.jpg em vez de -vf fps=1/2.

**Ganho:** 20 s de 1080p: 314 ms contra 1.315 ms com o filtro fps (4,2 vezes), porque só os keyframes são decodificados; mediana de 3 a 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O intervalo entre imagens fica o dos keyframes (uns 2 s em vídeo de celular, até 10 s em gravação de tela), não um valor exato. Pra um instante exato, use -ss antes do -i (item já na lista).

#### 893. VP9 com -cpu-used 4 e -row-mt 1
**Categoria:** desempenho · **Componente:** ffmpeg (libvpx-vp9) · **Esforço:** baixo · **Risco:** baixo

Quando precisar de WebM em VP9 (site, Discord, navegador antigo sem AV1), passar -deadline good -cpu-used 4 -row-mt 1 junto do -crf.

**Ganho:** 6 s de 1080p em crf 33: 9.244 ms contra 34.438 ms no padrão do ffmpeg (3,7 vezes), com arquivo 7% maior e SSIM quase igual (0,9805 contra 0,9811); sem -row-mt deu 12.485 ms; mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pra arquivo menor no mesmo tempo, o SVT-AV1 costuma compensar mais, se o destino aceitar AV1.

#### 894. Proxies de edição no Kdenlive ou no Shotcut
**Categoria:** desktop · **Componente:** Kdenlive e Shotcut · **Esforço:** baixo · **Risco:** baixo

Ligar os proxies (Kdenlive: Configurar projeto, Proxy; Shotcut: Configurações, Proxy) pra editar em cópias de 540p só com quadros-chave, deixando o vídeo original só pra exportação final.

**Ganho:** 20 s de 1080p: 20 buscas na linha do tempo em 1.184 ms contra 3.331 ms no original (2,8 vezes) e decodificação em uma thread 3,0 vezes mais rápida (1.242 contra 3.665 ms), com 64 contra 107 MB de RAM; mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Gerar o proxy leva um tempo no começo (aqui 2.951 ms pra 20 s de vídeo, mediana de 3) e ocupa disco (7,8 MB aqui). Com a decodificação da RX 580 ligada e vídeo curto, pode nem ser preciso.

#### 895. Reduzir a resolução antes dos filtros pesados no ffmpeg
**Categoria:** desempenho · **Componente:** ffmpeg · **Esforço:** baixo · **Risco:** baixo

Quando o vídeo vai sair menor que o original, pôr o scale no começo da cadeia (-vf scale=1280:720,hqdn3d,unsharp) e não no fim, pra os filtros de ruído e nitidez trabalharem em menos pixels.

**Ganho:** 6 s de 1080p pra 720p com hqdn3d e unsharp: 2.358 ms com a escala antes contra 3.640 ms com ela no fim (35% menos tempo), contando a codificação; mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Quanto mais pesado o filtro (nlmeans, estabilização), maior o ganho. Filtro que precisa do detalhe da resolução cheia (remoção de ruído muito fino, deinterlace) deve continuar antes da escala.

#### 896. Mexer só no áudio do vídeo com -c:v copy
**Categoria:** desempenho · **Componente:** ffmpeg · **Esforço:** baixo · **Risco:** baixo

Pra aumentar o volume, normalizar ou trocar o áudio de um vídeo, copiar a imagem com -c:v copy e recodificar só o áudio (-af volume=2 -c:a aac), em vez de deixar o ffmpeg recodificar tudo.

**Ganho:** 20 s de 1080p: 416 ms e 57 MB de RAM contra 9.920 ms e 614 MB recodificando o vídeo junto (24 vezes mais rápido) e sem perder qualidade na imagem; mediana de 3 a 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só vale quando a imagem não muda; se também vai cortar, juntar com o item de cortar sem recodificar.

#### 897. Uma chamada do ffmpeg com várias saídas
**Categoria:** desempenho · **Componente:** ffmpeg · **Esforço:** médio · **Risco:** baixo

Quando o mesmo vídeo vai virar várias coisas (1080p, 720p, miniaturas), fazer tudo numa chamada só com -filter_complex split e vários -map, pra decodificar a fonte uma vez.

**Ganho:** 6 s de 1080p virando 1080p, 720p e 6 miniaturas: 2.067 ms numa chamada contra 2.909 ms em três chamadas (29% menos tempo); mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O pico de RAM sobe (538 contra 398 MB) porque os codificadores rodam juntos; com jogo aberto, melhor uma saída por vez. O ganho cresce com fonte cara de decodificar (HEVC, AV1, 4K).

### Ganhos pequenos (898 em diante)

#### 898. PostgreSQL ligado só na hora de usar
**Categoria:** memória · **Componente:** serviço postgresql do runit · **Esforço:** baixo · **Risco:** baixo

Não ativar o serviço do PostgreSQL no boot (sem link em /var/service) e subir com sv start ou pg_ctl só quando for estudar ou testar o projeto.

**Ganho:** O PostgreSQL sobe até aceitar conexão em 337 ms e, parado sem uso, ocupa 29 MB de PSS e 69 MB de RSS, mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Se algum app do dia a dia depende do banco, deixar ligado. O ganho é RAM e menos processo acordando, não velocidade.

#### 899. Socket Unix no lugar de TCP pro Valkey local
**Categoria:** desempenho · **Componente:** Valkey (valkey.conf) · **Esforço:** baixo · **Risco:** baixo

Ligar unixsocket /run/valkey/valkey.sock com unixsocketperm 770 e apontar os apps locais pro socket, deixando o TCP só em 127.0.0.1.

**Ganho:** valkey-benchmark com 20 clientes: 151.286 contra 112.740 GET por segundo (34% mais) e 143.954 contra 111.276 SET (29% mais), mediana de 3; num cliente Python um por um a diferença caiu pra 2% (559 contra 570 ms).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Ganho real só em cliente rápido (C, Go, Rust) ou com muita requisição; app em Python é limitado pelo próprio cliente. No PostgreSQL o socket ganhou só 9%.

#### 900. access_log off no nginx de casa
**Categoria:** desempenho · **Componente:** nginx · **Esforço:** baixo · **Risco:** baixo

No nginx usado em desenvolvimento ou só na rede de casa, pôr access_log off (ou log só de erros).

**Ganho:** index.html com 4 workers, intercalado: 170.345 contra 151.335 requisições por segundo com log, 13% mais, mediana de 5, e nenhuma linha gravada no disco.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Sem log não dá pra ver quem acessou; manter ligado se o servidor ficar exposto.

## 901 a 1000: eletrônica e embarcados, Wine e emuladores, terminal e navegador, rede de casa, shell e disco

#### 901. F() nos textos do Serial.print no Arduino
**Categoria:** memória · **Componente:** sketches Arduino AVR (Uno, Nano) · **Esforço:** baixo · **Risco:** baixo

Pôr todo texto fixo dos Serial.print e Serial.println dentro de F("..."), e as tabelas fixas com PROGMEM, pra eles ficarem só na flash e não serem copiados pra RAM na partida.

**Ganho:** Sketch com 16 mensagens de menu e erro: variáveis globais caíram de 834 para 188 bytes de RAM (77% menos, de 40% para 9% dos 2 KB do Uno), com 24 bytes a mais de flash; tamanho do arduino-builder, determinístico.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só vale pra texto constante; texto montado em tempo de execução continua na RAM. No ESP32 a constante já fica na flash e o F() não muda nada.

#### 902. Escrever direto no registrador no laço apertado, não com digitalWrite
**Categoria:** desempenho · **Componente:** firmware Arduino AVR · **Esforço:** baixo · **Risco:** baixo

Nos laços que mexem em pino muitas vezes (multiplexar display de 7 segmentos, gerar pulso, ler teclado matricial), usar PORTB, PORTD e PIND direto, ou digitalWriteFast, no lugar de digitalWrite e digitalRead.

**Ganho:** 40 mil escritas em pino no simavr a 16 MHz: 158.408 us com digitalWrite contra 13.828 us com PORTB (11,5 vezes mais rápido), e o sketch ficou com 1.904 contra 2.228 bytes de flash.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O código fica preso ao chip (o pino 13 é o bit 5 do PORTB no Uno, mas não no Mega), então deixar o mapeamento num #define. Fora do laço apertado o digitalWrite basta.

#### 903. Serial.print em partes no lugar de String no Arduino
**Categoria:** memória · **Componente:** sketches Arduino AVR · **Esforço:** baixo · **Risco:** baixo

Mandar a linha pela serial em vários Serial.print (com F() nos textos) no lugar de montar um String com +=, e usar char[] com snprintf quando precisar da linha inteira.

**Ganho:** Sketch que manda 200 linhas de leitura: 2.274 contra 3.958 bytes de flash (42% menos) e 192 contra 218 bytes de RAM global; o tempo foi o mesmo (336.920 contra 336.516 us), porque quem segura é a serial.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Além da flash, o String usa o heap, que fragmenta no Uno com 2 KB e pode travar o sketch depois de horas ligado; no teste curto o heap voltou ao normal, então esse efeito não foi medido aqui.

#### 904. Ponto fixo no lugar de float com printf no firmware
**Categoria:** memória · **Componente:** firmware AVR e Cortex-M (avr-libc, newlib-nano) · **Esforço:** médio · **Risco:** baixo

Fazer as contas de sensor em inteiro com escala (centésimos de grau, milivolts) e imprimir com %d.%02d, sem float e sem a biblioteca de printf com ponto flutuante.

**Ganho:** Firmware de teste no ATmega328P: 2.958 contra 4.910 bytes de flash (40% menos). No Cortex-M0+ com newlib-nano: 5.676 contra 30.400 bytes com _printf_float (5,4 vezes menor). Tamanhos determinísticos.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O ganho é de flash, não de velocidade: formatar mil temperaturas levou 3,19 milhões de ciclos em ponto fixo contra 2,42 milhões com float, por causa das divisões de 32 bits. Trocar só printf_flt por dtostrf quase não muda (4.882 contra 4.910 bytes).

#### 905. analogRead mais rápido com prescaler 16 quando 8 bits bastam
**Categoria:** desempenho · **Componente:** firmware Arduino AVR (ADC) · **Esforço:** baixo · **Risco:** médio

No setup, baixar o prescaler do ADC de 128 para 16 (ADCSRA = (ADCSRA & ~7) | 4) quando o projeto precisa de muitas leituras por segundo e não da precisão total de 10 bits.

**Ganho:** Mil leituras no simavr a 16 MHz: 14.852 us com prescaler 16 contra 106.000 us com o padrão (7,1 vezes mais rápido, de cerca de 106 para 15 us por leitura).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O datasheet do ATmega328P pede clock do ADC entre 50 e 200 kHz pra precisão total; a 1 MHz se perde uns 2 bits. O simavr imita o tempo da conversão, não o ruído, então a perda de precisão não foi medida aqui. Prescaler 32 ou 64 é meio-termo.

#### 906. Serial a 115200 baud, não 9600, no sketch que imprime muito
**Categoria:** desempenho · **Componente:** firmware Arduino e monitor serial · **Esforço:** baixo · **Risco:** baixo

Abrir a serial com Serial.begin(115200) (e o monitor na mesma velocidade) em vez dos 9600 dos exemplos, porque o Serial.print fica esperando o buffer de 64 bytes esvaziar.

**Ganho:** 200 linhas de leitura no simavr a 16 MHz: 336.920 us a 115200 contra 4.116.620 us a 9600 (12,2 vezes menos tempo travado no print).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com fio longo ou conversor USB serial ruim, 115200 pode dar erro; 57600 já ganha 6 vezes. No ESP32 dá pra subir mais (921600).

#### 907. newlib-nano no firmware de STM32 e RP2040
**Categoria:** compilador · **Componente:** arm-none-eabi-gcc (STM32, RP2040, Cortex-M) · **Esforço:** baixo · **Risco:** baixo

Ligar o firmware Cortex-M com --specs=nano.specs (newlib-nano) junto de -Os e gc-sections, e só acrescentar -u _printf_float se precisar mesmo imprimir float.

**Ganho:** Firmware de teste com snprintf no Cortex-M0+: 5.676 contra 35.580 bytes de flash com a newlib cheia (6,3 vezes menor) e 596 contra 2.536 bytes de RAM estática. Tamanhos determinísticos.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O SDK do RP2040 e o STM32CubeIDE já costumam ligar o nano; vale conferir nos projetos com Makefile próprio. O malloc do nano é mais simples, o que não pesa em firmware pequeno.

#### 908. Pré-compilar os módulos MicroPython com mpy-cross
**Categoria:** memória · **Componente:** MicroPython (ESP32, RP2040) · **Esforço:** baixo · **Risco:** baixo

Mandar pra placa os módulos grandes já compilados em .mpy (mpy-cross da mesma versão do firmware), deixando em .py só o main.py pequeno.

**Ganho:** Módulo de 35,3 KB: import em 338 us contra 5.835 us do .py (17 vezes) e precisou de 86 KB de heap contra 264 KB pra carregar (3,1 vezes menos); arquivo de 18,6 KB. Port unix, mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** A RAM que o módulo ocupa depois de carregado é a mesma; o ganho é não compilar na placa, onde o pico de RAM do compilador dá MemoryError. O .mpy tem que bater com a versão do firmware. Na placa o tempo absoluto é bem maior que no PC.

#### 909. @micropython.viper nos laços de bit e byte
**Categoria:** desempenho · **Componente:** MicroPython (ESP32, RP2040) · **Esforço:** médio · **Risco:** baixo

Marcar com @micropython.viper (ou @micropython.native, que muda menos o código) as funções de laço apertado como CRC, checksum, conversão de buffer e leitura de bits.

**Ganho:** CRC8 de 4 KB no port unix: 166 us com viper contra 2.078 us em Python normal (12,5 vezes); com native 1.062 us (2 vezes). Mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O viper usa tipos de máquina (estoura como em C) e pede ptr8 e int(); não aceita tudo do Python. Gera código maior na RAM, então usar só nas funções quentes.

#### 910. Buffer pré-alocado no MicroPython, sem concatenar bytes
**Categoria:** desempenho · **Componente:** MicroPython (ESP32, RP2040) · **Esforço:** baixo · **Risco:** baixo

Montar quadros de comunicação e leituras de sensor num bytearray criado uma vez (e usar readinto e memoryview), em vez de concatenar bytes a cada volta.

**Ganho:** Montar 3 mil quadros de 32 bytes: 4.995 us com bytearray pré-alocado contra 23.766 us concatenando (4,8 vezes); com heap de 16 KB, 4.236 contra 25.191 us (5,9 vezes). Port unix, mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Na placa, com pouco heap, a concatenação ainda dispara o coletor de lixo no meio do laço e causa pausas; o bytearray evita isso.

#### 911. Taxa de amostragem certa no analisador lógico
**Categoria:** ferramentas · **Componente:** sigrok-cli e PulseView com analisador fx2lafw · **Esforço:** baixo · **Risco:** baixo

Capturar a umas 8 a 10 vezes a velocidade do sinal (1 MHz pra UART de 115200, 2 a 4 MHz pra I2C de 400 kHz), não no máximo de 24 MHz, e no sigrok-cli pedir só a anotação que interessa (-A uart=rx-data).

**Ganho:** 24 mil bytes de UART a 115200: decodificar levou 1.450 ms a 1 MHz contra 1.911 ms a 24 MHz (24% menos), o arquivo .sr ficou com 38 contra 224 KB (5,9 vezes) e são 24 vezes menos amostras na memória. Mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pra medir tempo de borda ou glitch, aí sim amostrar alto. Pedir só rx-data tirou mais 13% (1.342 contra 1.537 ms). Captura gerada por script, sem ruído; captura real comprime menos e a diferença de arquivo cresce.

#### 912. Ondas em FST no lugar de VCD
**Categoria:** armazenamento · **Componente:** Icarus Verilog (vvp) e GTKWave · **Esforço:** baixo · **Risco:** baixo

Rodar a simulação com vvp -fst (ou converter com vcd2fst) e abrir o .fst no GTKWave.

**Ganho:** 16 LFSRs por 200 mil ciclos: arquivo de 8,1 contra 79,0 MB (9,8 vezes menor), simulação 7% mais rápida (3.060 contra 3.274 ms) e o GTKWave abriu em 0,23 contra 1,07 s (4,7 vezes) com 108 contra 122 MB. Mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O escritor de FST do vvp usou 97 contra 12 MB de RAM durante a simulação. Alguns scripts de correção automática leem só VCD; nesse caso converter com fst2vcd na hora.

#### 913. $dumpvars só do nível que interessa
**Categoria:** desempenho · **Componente:** Icarus Verilog (testbench) · **Esforço:** baixo · **Risco:** baixo

No testbench, chamar $dumpvars com profundidade e módulo (por exemplo $dumpvars(1, tb.dut)) em vez de $dumpvars(0, tb), e ligar o dump completo só quando for depurar.

**Ganho:** 16 LFSRs por 200 mil ciclos: 2.018 contra 3.274 ms (38% menos) e onda de 14,4 contra 79,0 MB (5,5 vezes menor). Sem dump nenhum, 1.444 ms. Mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Se o erro estiver num submódulo, aumentar o nível só dele. Junta bem com o FST.

#### 914. GHDL com backend LLVM pra simulação VHDL longa
**Categoria:** desempenho · **Componente:** GHDL (VHDL) · **Esforço:** médio · **Risco:** baixo

Instalar o GHDL com backend LLVM (ou GCC) e compilar com ghdl -a -O2 e ghdl -e -O2 pras simulações longas, deixando o mcode pra teste rápido.

**Ganho:** Banco de 16 LFSRs por 500 mil ciclos: 2.232 ms com LLVM -O2 contra 4.943 ms com mcode (2,2 vezes). Mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Compilar custa 123 ms e 65 MB contra 4 ms do mcode, então em simulação de poucos segundos o mcode empata. No Ubuntu o ghdl-llvm procurou libLLVM-18.so.18.1 com nome errado; conferir o pacote do Void antes de pôr na lista.

#### 915. ngspice gravando o resultado em binário
**Categoria:** desempenho · **Componente:** ngspice (modo batch) · **Esforço:** baixo · **Risco:** baixo

Nos scripts do ngspice, deixar set filetype=binary (o padrão) e não trocar pra ascii, e ler o .raw com um leitor binário (PyLTSpice, spicelib ou o próprio ngspice).

**Ganho:** Escada RC de 200 estágios, 2 ms de transiente: 715 contra 1.449 ms com saída ASCII (2 vezes) e arquivo de 32,9 contra 94,7 MB (2,9 vezes menor). Mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** ASCII só pra abrir num editor de texto, e aí com .save de poucos nós.

#### 916. .save só dos nós que vai olhar no ngspice
**Categoria:** memória · **Componente:** ngspice (netlist) · **Esforço:** baixo · **Risco:** baixo

Pôr na netlist um .save com os nós e correntes que vão pro gráfico, em vez de deixar o ngspice guardar todos os vetores.

**Ganho:** Escada RC de 200 estágios: RAM de 13,9 contra 107,8 MB (7,8 vezes menos), 462 contra 715 ms (35% menos) e arquivo de 0,49 contra 32,9 MB. Mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Nó que não está no .save não pode ser plotado depois sem rodar de novo. Em circuito pequeno o ganho some.

#### 917. Não forçar passo máximo minúsculo no .tran
**Categoria:** desempenho · **Componente:** ngspice (netlist) · **Esforço:** baixo · **Risco:** baixo

Deixar o ngspice escolher o passo (só .tran tstep tstop) e pôr passo máximo só quando a forma de onda sair serrilhada, e mesmo assim na ordem de 1/100 do menor tempo de subida.

**Ganho:** Escada RC de 200 estágios, 2 ms: 715 ms e 108 MB com passo livre contra 6.686 ms, 945 MB de RAM e 325 MB de arquivo com passo máximo de 0,01 us (9,4 vezes mais lento). Mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pra PWM rápido ou chaveamento pode precisar de passo máximo; usar o maior que ainda dá curva certa e conferir com um passo menor uma vez.

#### 918. Ler a serial em bloco no pyserial, nunca byte a byte nem com readline
**Categoria:** desempenho · **Componente:** scripts Python com pyserial (plotter, logger) · **Esforço:** baixo · **Risco:** baixo

Ler com ser.read(ser.in_waiting or 1) ou ser.read(4096) e separar as linhas com split(b"\n") no próprio script, em vez de ser.read(1) ou ser.readline() num laço.

**Ganho:** 2 MB por uma porta serial virtual, CPU do leitor: 22 ms em bloco (12 ms com read(4096)) contra 8.890 ms byte a byte e 11.738 ms com readline, umas 400 vezes menos. Mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O readline do pyserial lê um byte por vez por dentro. A 115200 baud o laço byte a byte gasta uns 5% de um núcleo; a 921600, perto de 40%, e começa a perder dado.

#### 919. numpy.frombuffer pra decodificar quadros binários do sensor
**Categoria:** desempenho · **Componente:** scripts Python de aquisição · **Esforço:** baixo · **Risco:** baixo

Quando o microcontrolador manda quadros binários de tamanho fixo, juntar os bytes e decodificar tudo de uma vez com numpy.frombuffer e um dtype estruturado, em vez de struct.unpack quadro a quadro.

**Ganho:** 200 mil quadros de 11 bytes: 0,1 ms com frombuffer contra 31,7 ms com unpack_from em laço (cerca de 300 vezes) e 12,5 ms com struct.iter_unpack. Mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Precisa sincronizar no cabeçalho antes (achar o primeiro 0xA5) e o dtype tem que bater com a ordem de bytes do micro (little-endian no AVR, ESP32 e ARM).

#### 920. oaconvolve pra filtro FIR com muitos coeficientes
**Categoria:** desempenho · **Componente:** scripts Python de sinais (scipy.signal) · **Esforço:** baixo · **Risco:** baixo

Pra aplicar FIR de mais de uns 150 coeficientes num sinal longo, usar scipy.signal.oaconvolve (ou fftconvolve) em vez de lfilter ou np.convolve.

**Ganho:** FIR de 1.025 coeficientes em 2 milhões de amostras: 63 ms com oaconvolve contra 159 ms com lfilter (2,5 vezes) e 181 ms com np.convolve, erro máximo de 1,2e-15. Mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com 31 coeficientes o lfilter vence (33 contra 48 ms) e com 127 empata (45 contra 42 ms). IIR (Butterworth etc.) continua no lfilter ou sosfilt.

#### 921. resample_poly no lugar de resample pra mudar taxa de amostragem
**Categoria:** desempenho · **Componente:** scripts Python de sinais (scipy.signal) · **Esforço:** baixo · **Risco:** baixo

Pra converter taxa de amostragem (48 kHz para 44,1 kHz, ou reduzir dado de sensor), usar scipy.signal.resample_poly(x, up, down) em vez de signal.resample, que faz pela FFT.

**Ganho:** 1 milhão de amostras de 48 para 44,1 kHz: 13 contra 32 ms (2,5 vezes). Mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O resample pela FFT supõe sinal periódico e borra as pontas; o resample_poly já filtra o aliasing. Com tamanho de sinal primo o resample fica muito mais lento.

#### 922. Gráfico ao vivo da serial com blit no matplotlib
**Categoria:** desempenho · **Componente:** plotter serial em Python (matplotlib) · **Esforço:** médio · **Risco:** baixo

No plotter da serial feito em matplotlib, usar FuncAnimation(..., blit=True) ou o par copy_from_bbox e blit, com eixos de escala fixa, em vez de redesenhar a figura inteira a cada leitura.

**Ganho:** 4 canais de 500 pontos: 0,98 ms por quadro com blit contra 18,10 ms redesenhando tudo (18 vezes, de 55 para mais de 1.000 quadros por segundo). Mediana de 3 rodadas de 100 quadros.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido no backend Agg, sem janela; na tela o ganho é menor porque entra o compositor. Se a escala do eixo muda sozinha, tem que redesenhar o fundo de vez em quando.

#### 923. wineserver -p nos scripts que chamam o wine várias vezes
**Categoria:** jogos · **Componente:** Wine (wineserver) · **Esforço:** baixo · **Risco:** baixo

Em scripts que chamam o wine várias vezes seguidas (configurar prefixo, winetricks, instaladores, launcher do Nula), iniciar antes um wineserver -p no prefixo e encerrar no fim com wineserver -k.

**Ganho:** Comando curto (wine cmd /c exit): 171 ms com wineserver -p contra 1.883 ms com o servidor frio (11 vezes) e contra 258 ms quando o servidor padrão ainda está nos 3 s de folga; mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com o servidor de pé ficam vivos services.exe, explorer.exe, winedevice e outros, uns 150 MB de RSS somados aqui; por isso fechar com wineserver -k ao acabar. Pra só abrir um jogo, não muda nada.

#### 924. Prefixo novo copiado de um modelo pronto, sem wineboot
**Categoria:** jogos · **Componente:** Wine (prefixo) · **Esforço:** baixo · **Risco:** baixo

Manter um prefixo modelo recém-criado e já configurado (DLLs, registro, fontes) e criar o de cada jogo com cp -a modelo destino, que no Btrfs vira reflink, em vez de deixar o Wine rodar wineboot -i do zero.

**Ganho:** Prefixo de 690 MB: cópia em 226 ms contra 9.571 ms do wineboot -i com cache quente (42 vezes) e 25 s na primeira vez; mediana de 5 e de 3. O prefixo copiado abriu o cmd normalmente.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Depois de atualizar o Wine, o modelo também precisa de wineboot -u. Aqui a cópia foi em ext4 e saiu da cache; no Btrfs o reflink ainda evita os 690 MB a mais de disco. O modelo guardado em tar.zst ocupou 200 MB e voltou em 1.099 ms.

#### 925. Registro do prefixo configurado com um .reg só
**Categoria:** jogos · **Componente:** Wine (regedit) · **Esforço:** baixo · **Risco:** baixo

Pra aplicar vários ajustes de registro num prefixo (renderer, versão do Windows, chaves do jogo), juntar tudo num arquivo .reg e rodar wine regedit /S arquivo.reg uma vez, em vez de uma chamada wine reg add por valor.

**Ganho:** 20 valores: 1.691 ms com um regedit /S partindo do servidor frio (264 ms com wineserver -p) contra 6.900 ms com 20 chamadas wine reg add (4,1 vezes; 26 vezes com o servidor persistente); mediana de 3 a 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O .reg precisa do cabeçalho REGEDIT4 ou Windows Registry Editor Version 5.00 e das chaves completas. Conferir depois com wine reg query.

#### 926. Um prefixo por grupo de jogos parecidos, não um por jogo
**Categoria:** armazenamento · **Componente:** Wine (Lutris, Heroic, scripts) · **Esforço:** baixo · **Risco:** médio

Fora da Steam, colocar no mesmo prefixo jogos que pedem a mesma configuração (por exemplo, jogos DX9 antigos sem .NET, ou os jogos de um mesmo launcher) e criar prefixo próprio só pra jogo que precisa de DLL, .NET ou registro diferente.

**Ganho:** Cada prefixo novo do Wine 9 de 64 bits ocupou 690 MB e 843 arquivos; com ele aberto, os processos de sistema do Wine somaram uns 150 MB de RSS. Dez jogos em dez prefixos dão cerca de 6,9 GB, contra 690 MB num prefixo só.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Um prefixo quebrado por um instalador afeta o grupo todo; fazer snapshot do Btrfs antes de instalar coisa nova. Launcher e jogo no mesmo prefixo também evitam dois conjuntos de processos do Wine abertos. A Steam não deixa juntar prefixos; ali vale o item da deduplicação.

#### 927. Deduplicar os prefixos do Proton com bees ou duperemove
**Categoria:** armazenamento · **Componente:** Btrfs (bees ou duperemove) · **Esforço:** médio · **Risco:** baixo

Rodar duperemove -dr de vez em quando (ou deixar o bees ligado) em steamapps/compatdata e nas pastas de prefixos do Lutris e do Heroic, pra que os arquivos iguais dos prefixos dividam os mesmos blocos no Btrfs.

**Ganho:** Dois prefixos criados separadamente: 719 de 721 MB idênticos byte a byte (99,6%); deduplicados, cada prefixo a mais custaria uns 2 MB em vez de cerca de 690 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** A deduplicação em si não foi medida aqui (máquina em ext4); o número é o potencial. O duperemove gasta CPU e disco enquanto roda, então agendar com o PC parado. Prefixos do Proton têm a parte de 32 bits e são maiores que estes. Diferente do item de copiar com cp: aqui os prefixos já nasceram separados.

#### 928. Prefixos atualizados em lote logo depois de atualizar o Wine
**Categoria:** jogos · **Componente:** Wine (wineboot -u) + hook do xbps · **Esforço:** médio · **Risco:** baixo

Num hook do xbps (ou no nula-gamer), quando o pacote wine mudar, rodar wineboot -u em cada prefixo em segundo plano e com nice, pra essa atualização não acontecer na hora de abrir o jogo.

**Ganho:** Primeira abertura com o prefixo desatualizado: 6.777 ms contra 2.938 ms com ele em dia (3,8 s a mais por prefixo, 2,3 vezes); mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Os dois números incluem os 3 s em que o wineserver fica vivo depois do comando. Vale pro Wine do sistema (Lutris, Heroic, scripts); o Proton da Steam cuida do próprio prefixo. Rodar um prefixo por vez pra não pesar o disco.

#### 929. Só uma ou duas versões do Wine e do Proton instaladas
**Categoria:** armazenamento · **Componente:** runners do Wine e Proton · **Esforço:** baixo · **Risco:** baixo

Nos gerenciadores (Lutris, Heroic, protonup-rs), manter o Wine do sistema e um Proton-GE em uso e apagar as versões antigas que nenhum jogo usa mais.

**Ganho:** O Wine 9 só de 64 bits ocupa 650 MB instalado aqui (639 MB de bibliotecas mais 11 MB de dados); cada versão esquecida custa isso, e versões diferentes não se deduplicam porque os arquivos mudam.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com a parte de 32 bits o tamanho cresce (não medido). Antes de apagar, conferir quais jogos apontam pra versão no gerenciador.

#### 930. Jogos de CD e DVD em CHD (chdman)
**Categoria:** armazenamento · **Componente:** chdman (mame-tools) · **Esforço:** baixo · **Risco:** baixo

Converter as imagens de jogos de CD (PS1, Saturn, Sega CD, PC Engine CD, Dreamcast) com chdman createcd e as de DVD (PS2, PSP) com chdman createdvd; DuckStation, PCSX2, Flycast e os núcleos do RetroArch leem o .chd direto.

**Ganho:** CD sintético de 345 MB: 144 MB em CHD contra 148 MB em zip -9 e 345 MB solto (58% menos), jogando sem extrair; faixa de áudio sintética de 52,9 MB: 28,0 MB em CHD (FLAC) contra 47,6 MB em zip -9 e 42,1 MB em 7z; DVD sintético de 232 MB: 82,2 MB com createdvd contra 87,2 MB com createcd.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O 7z -mx9 compactou mais o CD (115 MB), mas emulador não lê 7z direto. As imagens foram montadas aqui com DLLs, dado aleatório, texto e zeros; jogo real com muito vídeo FMV comprime menos. DVD de PS2 vai sempre com createdvd.

#### 931. CHD com zstd pra carregar mais rápido
**Categoria:** jogos · **Componente:** chdman 0.255 ou mais novo · **Esforço:** baixo · **Risco:** médio

Ao criar os CHD, usar chdman createcd -c cdzs,cdfl pros CDs e chdman createdvd -c zstd pros DVDs, trocando o LZMA padrão por zstd, que descompacta bem mais rápido.

**Ganho:** Extrair o CD de 345 MB: 1,9 s contra 5,2 s do CHD padrão (2,8 vezes) com arquivo 2,6% maior (147,9 contra 144,2 MB); DVD de 232 MB: 1,17 s contra 3,6 s (3,1 vezes) com 84,3 contra 82,2 MB; mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O emulador precisa de libchdr com zstd (versões recentes de DuckStation, PCSX2 e dos núcleos do RetroArch); testar um jogo antes de converter a coleção. A diferença aparece no carregamento e nas leituras do disco, não no FPS. Criar com zstd também foi mais rápido no DVD (11 contra 17 s).

#### 932. Versões parecidas de um jogo num 7z sólido pra guardar
**Categoria:** armazenamento · **Componente:** 7-Zip · **Esforço:** baixo · **Risco:** baixo

Pra arquivar ROMs com várias versões (regiões, revisões, traduções, hacks) ou pacotes de dados parecidos, juntar as variantes de cada jogo num 7z -mx9 sólido, em vez de um zip por arquivo.

**Ganho:** freedoom1.wad e freedoom2.wad (57,6 MB com muito conteúdo em comum): 10,7 MB no 7z sólido contra 21,2 MB em dois zip -9 (49% menos), 14,9 MB em dois 7z separados e 12,6 MB em tar.zst -19 --long.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** É pra guardar. Tirar uma variante do 7z sólido levou 0,64 s contra 0,19 s do unzip, e o RetroArch abre 7z mais devagar; pra jogar, deixar as ROMs soltas ou em zip.

#### 933. DOSBox com cycles fixo ou auto, nunca max
**Categoria:** energia · **Componente:** DOSBox (dosbox.conf) · **Esforço:** baixo · **Risco:** baixo

No dosbox.conf de cada jogo, usar cycles=auto ou cycles=fixed N com o valor que o jogo precisa, e não cycles=max; pra jogo de modo protegido que pede max, pôr um teto, como cycles=max limit 50000.

**Ganho:** DOSBox 0.74 parado no prompt por 10 s: 1,57 s de CPU com cycles=auto e 1,63 s com fixed 3000 contra 8,21 s com max (82% de um núcleo, 5 vezes mais); mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Jogo de 486 ou Pentium precisa de mais ciclos; o certo é achar o fixed que ele pede, não deixar no max. dosbox-staging e DOSBox-X têm opções parecidas.

#### 934. DOSBox com core=dynamic nos jogos que pedem muitos ciclos
**Categoria:** desempenho · **Componente:** DOSBox (dosbox.conf) · **Esforço:** baixo · **Risco:** baixo

Nos jogos configurados com muitos ciclos (dezenas de milhares), usar core=dynamic, o recompilador, em vez de core=normal, o interpretador.

**Ganho:** Com cycles=fixed 50000, no prompt por 10 s: 2,08 s de CPU com core=dynamic contra 3,96 s com core=normal (47% menos); mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O padrão core=auto já troca pra dynamic no modo protegido; o ganho é pra quem fixou core=normal ou pra jogo de modo real com muitos ciclos. Alguns jogos que modificam o próprio código pedem normal. O dynamic usou uns 18 MB a mais de RAM.

#### 935. Escala e filtros de imagem na GPU, não por software nos emuladores
**Categoria:** energia · **Componente:** DOSBox e RetroArch · **Esforço:** baixo · **Risco:** baixo

No DOSBox, usar scaler=none com saída OpenGL (ou o glshader do dosbox-staging) e no RetroArch usar shader em vez de video_filter, deixando o aumento e o efeito por conta da GPU.

**Ganho:** DOSBox com programa de teste que redesenha a tela 320x200 a cada quadro: 2,03 s de CPU em 10 s com scaler=none contra 5,57 s com normal3x e 6,55 s com hq3x (3,2 vezes); RetroArch em tempo real por 15 s: snes9x 3,79 s sem filtro contra 4,92 s com o filtro 2xBR (30% a mais) e gambatte 1,73 contra 2,36 s com Dot_Matrix_3x; mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido num Xvfb sem GPU com saída por superfície, então parte da diferença é copiar uma janela maior. Na RX 580 um shader equivalente quase não pesa na CPU. Combina com o item de escala inteira.

#### 936. SNES no snes9x, bsnes só quando o jogo pede
**Categoria:** energia · **Componente:** RetroArch (núcleo de SNES) · **Esforço:** baixo · **Risco:** baixo

Usar o núcleo snes9x (ou o bsnes-mercury performance) como padrão do SNES no RetroArch e deixar o bsnes accuracy só pros poucos jogos que dão problema, com override por jogo.

**Ganho:** Em tempo real por 15 s: snes9x com 3,94 s de CPU (26% de um núcleo) e 163 MB contra 11,83 s (79%) e 237 MB do bsnes-mercury accuracy, 3 vezes menos CPU; sem limite de quadros, 3.000 quadros em 3,9 s contra 26,2 s (6,6 vezes); mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** ROM de teste mínima feita aqui (laço com vídeo ligado); jogo real com chip extra pesa mais. O 4600G roda qualquer um a 60 quadros, então o ganho é energia, calor e folga pra run-ahead. O bsnes-mercury performance ficou perto do snes9x (4,30 s).

#### 937. Stockfish compilado com ARCH=x86-64-avx2
**Categoria:** jogos · **Componente:** Stockfish · **Esforço:** baixo · **Risco:** baixo

Compilar o Stockfish com make profile-build ARCH=x86-64-avx2 (ou mudar o ARCH no template do pacote), em vez de usar o binário genérico x86-64.

**Ganho:** bench 16 1 13: 1.551.199 nós por segundo contra 1.206.889 do pacote do Ubuntu, compilado pra x86-64 genérico (29% mais rápido); mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O 4600G (Zen 2) tem AVX2, mas executa pdep e pext devagar, então usar x86-64-avx2 e não x86-64-bmi2. Pra quem só joga contra a engine o ganho em força é pequeno; vale pra análise.

#### 938. Stockfish com Threads igual aos núcleos livres
**Categoria:** jogos · **Componente:** Stockfish na GUI de xadrez · **Esforço:** baixo · **Risco:** baixo

Na GUI de xadrez (Cute Chess, En Croissant, Arena, Nibbler), subir a opção Threads do Stockfish pro número de núcleos livres, porque o padrão UCI é 1 thread, e deixar o THP em madvise pra ele usar páginas grandes na tabela.

**Ganho:** bench 64 MB, profundidade 16: 7.376.624 nós por segundo com 4 threads contra 1.779.263 com 1 (4,1 vezes) e 3.816.769 com 2; com Hash de 1 GB, THP em madvise deu cerca de 7,2 milhões contra 6,4 milhões em never (12%); mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** No 4600G (6 núcleos e 12 threads) começar com 6; as threads de SMT rendem pouco. Mais threads também quer dizer mais CPU e calor enquanto a engine pensa.

#### 939. Ponder desligado quando joga contra o Stockfish
**Categoria:** energia · **Componente:** Stockfish na GUI de xadrez · **Esforço:** baixo · **Risco:** baixo

Quando for você jogando contra a engine, desligar a opção Ponder na GUI; com ela ligada a engine continua calculando enquanto você pensa no lance.

**Ganho:** Stockfish com 4 threads: 37,9 s de CPU nos 10 s de espera pelo lance do jogador com ponder contra 0,0 s sem ponder; mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O ponder deixa a engine um pouco mais forte no mesmo tempo de relógio, o que não faz falta em treino casual. Em partida de engine contra engine a escolha é outra.

#### 940. MultiPV 1 na análise do dia a dia
**Categoria:** jogos · **Componente:** Stockfish na GUI de xadrez · **Esforço:** baixo · **Risco:** baixo

Deixar MultiPV em 1 quando só quer o melhor lance e subir pra 3 ou mais só quando quiser comparar alternativas numa posição.

**Ganho:** Posição de meio-jogo, 4 threads, até profundidade 22: 1.262 ms com MultiPV 1 contra 1.949 ms com 3 (1,5 vezes) e 3.548 ms com 5 (2,8 vezes); mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com MultiPV maior a engine gasta o tempo dividido entre as linhas; na mesma janela de tempo, chega menos fundo na principal. Busca com várias threads varia um pouco de uma rodada pra outra.

#### 941. Histórico do bash compartilhado sem reler o arquivo a cada prompt
**Categoria:** desempenho · **Componente:** bash (PROMPT_COMMAND) · **Esforço:** baixo · **Risco:** baixo

No bashrc padrão do Nula, usar só 'shopt -s histappend' e PROMPT_COMMAND='history -a', sem o truque 'history -a; history -c; history -r' que apaga e relê o arquivo inteiro a cada prompt; quem quiser puxar o histórico dos outros terminais roda 'history -n' na hora.

**Ganho:** Com 10 mil linhas no histórico, 200 prompts levaram 344,3 ms com o truque de reler (1,7 ms por prompt) contra 8,2 ms só com history -a; com 50 mil linhas foram 1.628 ms (8,1 ms por prompt) contra 15,2 ms, mais de 100 vezes; mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O custo cresce com o tamanho do arquivo, então combina com o item do histórico em poucos milhares de linhas. Quem precisa de histórico igual em todos os terminais na hora pode usar o atuin, que já está na lista.

#### 942. Prompt do git sem estado sujo e sem não rastreados nos repositórios grandes
**Categoria:** desempenho · **Componente:** prompt do bash (__git_ps1) e do zsh (vcs_info) · **Esforço:** baixo · **Risco:** baixo

No prompt padrão do Nula mostrar só o ramo do git; deixar GIT_PS1_SHOWDIRTYSTATE e GIT_PS1_SHOWUNTRACKEDFILES desligados no bash e check-for-changes desligado no vcs_info do zsh, ou desligar por repositório grande com 'git config bash.showDirtyState false' e 'bash.showUntrackedFiles false'.

**Ganho:** Num repositório de 30 mil arquivos: __git_ps1 com estado sujo, não rastreados, stash e upstream gastou 51,9 ms por prompt contra 28,4 ms só com estado sujo e 5,6 ms só com o ramo (9,3 vezes menos); no zsh o vcs_info com check-for-changes gastou 72,3 ms por prompt contra 8,4 ms só com o ramo; 20 prompts, mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Em repositório pequeno a diferença some. Quem gosta do asterisco de modificado pode manter ligado e desligar só nos repositórios grandes pelo git config. Restringir o vcs_info a 'enable git' ganhou só 1 ms por prompt.

#### 943. Prompt com os escapes do próprio shell, sem $(comando)
**Categoria:** desempenho · **Componente:** bash e zsh (PS1/PROMPT) · **Esforço:** baixo · **Risco:** baixo

Escrever o prompt com os escapes do shell (\A, \u, \h, \W no bash; %T, %n, %m, %1~ no zsh) e ler o ramo do git do arquivo .git/HEAD numa função, no lugar de $(date), $(whoami), $(hostname), $(basename $PWD) e 'git branch | grep | cut' a cada prompt.

**Ganho:** Num repositório pequeno, expandir o prompt 100 vezes levou 966,0 ms com as substituições de comando (9,7 ms por prompt) contra 75,6 ms com escapes e a função (0,76 ms por prompt), 12,8 vezes menos; mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Cada $(...) cria um processo, e um pipeline cria vários. Ler .git/HEAD não acha o ramo em worktrees nem em submódulos; aí vale o __git_ps1 só com o ramo, do item anterior.

#### 944. Completions e init das ferramentas guardados em arquivo, sem eval no bashrc
**Categoria:** desempenho · **Componente:** bashrc e zshrc padrão (pip, npm, uv, gh, zoxide, direnv) · **Esforço:** baixo · **Risco:** baixo

Gerar uma vez a saída de 'pip completion', 'npm completion', 'uv generate-shell-completion', 'gh completion', 'zoxide init' e 'direnv hook' em arquivos (as completions em ~/.local/share/bash-completion/completions, que o bash-completion carrega só quando pede) e regenerar só quando a ferramenta atualizar, no lugar de eval "$(ferramenta ...)" no bashrc.

**Ganho:** Abrir o bash interativo com os seis eval levou 489,4 ms e 58,4 MB de pico contra 27,6 ms lendo as mesmas saídas de arquivo (17,7 vezes menos) e 4,3 ms com rc vazio; sozinhos, pip completion custou 253,8 ms, npm 84,8 ms e uv 38,1 ms; mediana de 7.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O arquivo fica velho quando a ferramenta muda de versão; um gatilho do xbps ou um 'make' nos dotfiles resolve. zoxide e direnv sozinhos custam 3 a 5 ms, o grosso vem das ferramentas em Python e Node.

#### 945. macchina no lugar do neofetch ao abrir o terminal
**Categoria:** desempenho · **Componente:** resumo do sistema no início do shell · **Esforço:** baixo · **Risco:** baixo

Se o usuário quer o resumo do sistema toda vez que abre o terminal, sugerir o macchina (Rust) no lugar do neofetch (script bash parado desde 2020); melhor ainda, rodar só quando pedir.

**Ganho:** neofetch levou 268,0 ms e 32,9 MB contra 29,4 ms e 15,5 MB do macchina 6.4, 9,1 vezes mais rápido; mediana de 7.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O fastfetch (C) deve ficar perto do macchina, mas não estava no apt desta máquina pra medir. O mesmo vale pra 'fortune | cowsay' no bashrc: tudo que roda a cada terminal novo soma na abertura.

#### 946. fish: funções em arquivo ou abbr no lugar de alias no config.fish
**Categoria:** desempenho · **Componente:** fish (config.fish) · **Esforço:** baixo · **Risco:** baixo

Nos dotfiles padrão do fish, trocar as linhas 'alias x=...' do config.fish por abreviações (abbr -a) ou por funções em ~/.config/fish/functions/, que o fish só carrega quando usa.

**Ganho:** Com 60 atalhos, abrir o fish 3.7 levou 34,0 ms com alias contra 9,4 ms com funções em arquivo e 8,1 ms com abbr, 3,6 a 4,2 vezes menos; mediana de 7.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** No fish o alias vira uma função definida na hora, a cada shell novo. Medido no fish 3.7; o fish 4 da lista também roda o config.fish a cada abertura, então a ideia vale do mesmo jeito.

#### 947. fish: fish_add_path uma vez só, como variável universal
**Categoria:** desempenho · **Componente:** fish (config.fish) · **Esforço:** baixo · **Risco:** baixo

Rodar 'fish_add_path -U pasta' uma vez no terminal (ou no instalador dos dotfiles) e tirar as chamadas de fish_add_path do config.fish.

**Ganho:** Com 8 pastas no PATH, abrir o fish 3.7 levou 21,6 ms com fish_add_path no config.fish contra 8,6 ms com as pastas gravadas uma vez como universais (2,5 vezes menos); config vazio deu 9,3 ms; mediana de 7.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** A variável universal fica em ~/.config/fish/fish_variables; pra tirar uma pasta depois é preciso mexer nela (set -e fish_user_paths[n]).

#### 948. Sem command-not-found em Python no shell
**Categoria:** desempenho · **Componente:** bash e zsh (command_not_found_handle) · **Esforço:** baixo · **Risco:** baixo

Não ligar no Nula um command-not-found que roda Python a cada comando digitado errado; pra achar o pacote de um comando, usar xlocate (xtools) só quando precisar.

**Ganho:** Um comando digitado errado levou 67,0 ms e 21,1 MB com o command-not-found do Ubuntu (Python + banco SQLite) contra 2,5 ms sem o handler, 27 vezes menos; mediana de 7.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Também conta em script com comando faltando dentro de laço. O do Ubuntu nem rodou com o Python 3.13 padrão desta máquina (falta apt_pkg) e foi medido com o 3.12, o que mostra como esse tipo de gancho quebra fácil.

#### 949. Python da .venv direto, sem poetry run nem pipenv run
**Categoria:** desempenho · **Componente:** projetos Python com Poetry ou Pipenv · **Esforço:** baixo · **Risco:** baixo

Nos atalhos, scripts e tarefas do editor, chamar .venv/bin/python (ou ativar a venv uma vez no terminal) no lugar de 'poetry run' e 'pipenv run' a cada execução.

**Ganho:** Rodar um script de uma linha levou 395,5 ms e 67,1 MB com poetry run, 318,1 ms com pipenv run, 43,7 ms com uv run e 13,2 ms chamando .venv/bin/python direto, 30 vezes menos que o poetry; mediana de 7.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O poetry run e o pipenv run carregam o programa todo (e resolvem o projeto) só pra achar o Python. Com 'poetry config virtualenvs.in-project true' a .venv fica na pasta do projeto e o caminho é sempre o mesmo.

#### 950. yq em Go no lugar do yq em Python
**Categoria:** ferramentas · **Componente:** yq (YAML no terminal e em script) · **Esforço:** baixo · **Risco:** baixo

Empacotar e sugerir o yq em Go (mikefarah) no lugar do yq do PyPI, que é um invólucro em Python em volta do jq.

**Ganho:** Ler um campo de um YAML pequeno levou 6,5 ms contra 64,2 ms (9,9 vezes menos) e num YAML de 190 KB com 2 mil serviços 40,6 ms contra 149,5 ms (3,7 vezes); mediana de 7 e de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Os dois aceitam quase a mesma sintaxe de consulta, mas não toda: o do PyPI usa a linguagem do jq inteira e o em Go tem a dele, parecida. Conferir os scripts que já usam yq antes de trocar.

#### 951. ls -U sem cor nas pastas com dezenas de milhares de arquivos
**Categoria:** desempenho · **Componente:** coreutils ls · **Esforço:** baixo · **Risco:** baixo

Pra listar pasta enorme (cache, fotos, saída de simulação), usar 'ls -U --color=never' (ou 'command ls -U'), que não ordena e não precisa olhar o tipo de cada arquivo pra pintar.

**Ganho:** Numa pasta com 100 mil arquivos, ls com cores do dircolors levou 325,2 ms e 26,5 MB contra 76,4 ms sem cor e 41,1 ms e 12,2 MB com -U sem cor, 7,9 vezes menos; ls -l deu 349,4 ms; mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Nas pastas do dia a dia, com centenas de arquivos, a diferença não aparece; vale como atalho (por exemplo 'alias lsu="ls -U --color=never"'), não como padrão.

#### 952. fzf alimentado pelo fd, respeitando o .gitignore
**Categoria:** ferramentas · **Componente:** fzf (FZF_DEFAULT_COMMAND e FZF_CTRL_T_COMMAND) · **Esforço:** baixo · **Risco:** baixo

Na configuração padrão do fzf no Nula, pôr FZF_DEFAULT_COMMAND='fd --type f' e FZF_CTRL_T_COMMAND igual, pra a busca de arquivos pular o que o .gitignore manda ignorar.

**Ganho:** Num projeto com 2 mil arquivos de código e 60 mil numa pasta de build ignorada, listar e filtrar levou 80,2 ms com find (62 mil candidatos) contra 24,0 ms com fd (2 mil candidatos), 3,3 vezes menos; mediana de 7.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O fzf 0.48 ou mais novo já tem varredura própria que pula .git e node_modules, mas não lê o .gitignore, então target/, build/ e .venv continuam entrando. Medido com o fzf 0.44 desta máquina. O fd já está no Nula pelo item de busca paralela.

#### 953. entr pra recompilar ao salvar, não laço com sleep
**Categoria:** energia · **Componente:** entr (ou inotifywait) · **Esforço:** baixo · **Risco:** baixo

Pra recompilar ou rodar testes ao salvar, usar 'ls src/*.c | entr -p make' no lugar de 'while true; do make; sleep 1; done'.

**Ganho:** Num projeto C com 300 arquivos já compilado, 30 s de laço com make e sleep 1 gastaram 0,36 s de CPU (0,29 user e 0,07 sys) contra 0,00 s do entr parado esperando mudança.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O laço também acorda o processador toda hora e o custo cresce com o projeto; o entr usa inotify e só age quando um arquivo muda. Pra Rust o bacon da lista já faz isso.

#### 954. pay-respects no lugar do thefuck
**Categoria:** ferramentas · **Componente:** corretor de comando errado no shell · **Esforço:** baixo · **Risco:** baixo

Se o usuário quer o corretor de comando digitado errado, empacotar o pay-respects (Rust) no lugar do thefuck.

**Ganho:** Gerar o alias no bashrc levou 2,5 ms com o pay-respects 0.9 contra 114,9 ms do thefuck, que ainda por cima falhou no Python 3.13 (usa o módulo imp, removido no 3.12); mediana de 7 e de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O thefuck está parado e quebrado em Python novo; o pay-respects aceita as mesmas regras básicas e tem modo de sugestão por IA opcional, que deve ficar desligado.

#### 955. Hook de .env em shell puro no lugar do direnv quando só carrega variáveis
**Categoria:** desempenho · **Componente:** bash e zsh (direnv) · **Esforço:** baixo · **Risco:** médio

Quem usa o direnv só pra carregar um .env por pasta pode trocar por uma função pequena no PROMPT_COMMAND (ou chpwd no zsh) que lê o .env quando muda de pasta.

**Ganho:** Em 100 prompts numa pasta com .envrc, o hook do direnv 2.32 levou 392,4 ms (3,9 ms por prompt, um processo novo a cada prompt) contra 4,4 ms da função própria; mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O direnv faz mais: descarrega as variáveis ao sair, pede 'direnv allow' antes de rodar arquivo novo (segurança) e tem layout python e nix. A função não descarrega e lê o .env sem perguntar, então só em pastas suas.

#### 956. less como MANPAGER, não o Neovim
**Categoria:** desempenho · **Componente:** man (MANPAGER) · **Esforço:** baixo · **Risco:** baixo

Deixar o MANPAGER padrão no less e usar o Neovim só pra quem pedir.

**Ganho:** Abrir a página de manual do bash levou 34,2 ms com less contra 196,0 ms com MANPAGER='nvim +Man!', 5,7 vezes menos; mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com plugins no Neovim a diferença cresce. Quem gosta de navegar nos links do manual dentro do editor perde isso.

#### 957. handlr no lugar do xdg-open
**Categoria:** ferramentas · **Componente:** abrir arquivos e links pelo tipo · **Esforço:** baixo · **Risco:** baixo

Empacotar o handlr (handlr-regex, Rust) e fazer o xdg-open do Nula chamar ele, já que no niri não há ambiente desktop pro xdg-open escolher o caminho rápido.

**Ganho:** Abrir um PDF pelo tipo, com um aplicativo falso pra medir só a escolha, levou 44,2 ms com o xdg-open contra 10,0 ms com o handlr, 4,4 vezes menos; só consultar o padrão de PDF foi 18,0 contra 6,6 ms; mediana de 7.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Navegador, terminal e gerenciador de arquivos chamam o xdg-open a cada link e download. O handlr lê o mesmo mimeapps.list, então a configuração não muda.

#### 958. Log grande no less, não no editor
**Categoria:** memória · **Componente:** less contra vim, nvim e nano · **Esforço:** baixo · **Risco:** baixo

Pra olhar log ou CSV grande, abrir no less (ou em 'less +F' pra acompanhar), e deixar o editor só pra quando for editar.

**Ganho:** Um log de 76 MB apareceu em 4,6 ms com 9,7 MB no less contra 196,1 ms e 97,2 MB no vim, 178,8 ms e 96,9 MB no nvim e 396,9 ms e 186,9 MB no nano; mediana de 5 e de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O editor carrega o arquivo inteiro na memória; o less lê só o pedaço da tela. Com arquivo de GB a diferença vira travamento.

#### 959. htop ou btop no lugar do glances
**Categoria:** memória · **Componente:** monitor de processos no terminal · **Esforço:** baixo · **Risco:** baixo

Sugerir o htop ou o btop como monitor no terminal e não instalar o glances por padrão.

**Ganho:** Em 30 s abertos, o glances 3.4 gastou 0,60 a 0,69 s de CPU e 39 MB contra 0,14 s e 8,7 MB do htop e 0,05 s e 8,8 MB do btop (12 vezes menos CPU que o glances); 3 rodadas.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O glances é Python e lê muita coisa por ciclo; vale quando precisa do modo servidor web dele. No Python 3.13 desta máquina ele nem abriu (falta ujson) e foi medido com o 3.12.

#### 960. Cache do navegador em memória ou no tmpfs
**Categoria:** armazenamento · **Componente:** Chromium, Brave e apps QtWebEngine (--disk-cache-dir) · **Esforço:** baixo · **Risco:** baixo

Pôr o cache HTTP do Chromium e do Brave no /tmp em tmpfs com --disk-cache-dir=/tmp/chromium-cache-$USER (no arquivo de flags do Nula), e no Firefox browser.cache.disk.parent_directory no /tmp ou browser.cache.disk.enable=false.

**Ganho:** Carregando 10 abas em 10 sites locais com perfil limpo, o processo principal escreveu 16,5 MB com cache em disco contra 0,4 MB com cache em memória (41 vezes menos escrita), com PSS igual dentro do ruído (1.313 a 1.338 MB) e carga sem piora; 3 rodadas.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Perde o cache no desligar, então a primeira visita do dia baixa tudo de novo; com internet lenta pode não compensar. O resto do perfil (histórico, cookies) escreveu só 0,4 MB, por isso mover o perfil inteiro pra RAM não ganha muito além disso. Firefox não pôde ser medido aqui.

#### 961. JavaScript só nos sites que precisam
**Categoria:** memória · **Componente:** navegador (NoScript ou uBlock Origin em modo médio) · **Esforço:** médio · **Risco:** médio

Sugerir no guia do Nula bloquear JavaScript por padrão nos sites de leitura (NoScript, ou a opção de bloquear scripts do uBlock Origin) e liberar por site quando precisar.

**Ganho:** 10 abas em 10 sites com JavaScript desligado ocuparam 1.010 a 1.073 MB de PSS contra 1.313 a 1.328 MB com JS (22% menos) e carregaram em 1.091 a 1.391 ms contra 2.442 a 4.517 ms; 3 rodadas.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Uma das três páginas de teste é pesada em JS de propósito; em sites de texto a economia é menor e em web apps nem dá pra desligar. Dá trabalho liberar site a site no começo.

#### 962. Fontes baixadas pelos sites bloqueadas no navegador
**Categoria:** memória · **Componente:** navegador (uBlock Origin 'no remote fonts' ou browser.display.use_document_fonts=0) · **Esforço:** baixo · **Risco:** médio

Sugerir bloquear as fontes da web (opção do uBlock Origin ou, no Firefox, browser.display.use_document_fonts=0) e usar as fontes do sistema.

**Ganho:** 10 abas de texto com 4 fontes da web ocuparam 589 a 635 MB de PSS e carregaram em 693 a 777 ms contra 503 a 505 MB e 426 a 514 ms com a fonte do sistema (15% menos memória, uns 9 MB por aba); 3 rodadas.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Sites que usam fonte de ícones (Material Icons, Font Awesome) mostram quadradinhos no lugar dos ícones; libera por site quando precisar. Sem rede aqui, a economia de download não foi medida.

#### 963. Apostila em PDF no mupdf, não numa aba do navegador
**Categoria:** memória · **Componente:** leitor de PDF padrão (mupdf, zathura) · **Esforço:** baixo · **Risco:** baixo

Deixar o mupdf (ou o zathura) como leitor padrão de PDF no mimeapps.list do Nula, pra apostila baixada abrir fora do navegador.

**Ganho:** Uma apostila de 80 páginas somou uns 62 MB e 2 processos como aba do Chromium (383 a 427 MB contra 294 a 322 MB da mesma janela vazia) contra 11,9 MB no mupdf e 52 a 74 MB no zathura com poppler; 3 rodadas.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com o navegador fechado a diferença é bem maior, já que só o motor Chromium vazio ocupou uns 320 MB. O leitor do navegador lida melhor com formulário PDF.

#### 964. Documentação offline no w3m, não numa aba
**Categoria:** memória · **Componente:** w3m para HTML local (cppreference, docs do Python) · **Esforço:** baixo · **Risco:** baixo

Instalar o w3m no Nula e sugerir ler documentação offline em HTML (cppreference, docs do Python, páginas do projeto) no terminal.

**Ganho:** Uma página HTML de 636 KB abriu em 31,9 ms com 10,9 MB no w3m contra uma janela Chromium (QtWebEngine) de 381 a 394 MB, dos quais uns 67 MB eram só a página; mediana de 5 e 3 rodadas.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O w3m não roda JavaScript e mostra tabelas e imagens de forma simples; pra documentação com busca em JS (ou o Zeal, que também é Chromium) o ganho some.

#### 965. App web como aba do navegador aberto, não como app Electron à parte
**Categoria:** memória · **Componente:** web apps (WhatsApp Web, Notion, Discord no navegador) · **Esforço:** baixo · **Risco:** baixo

Sugerir abrir os apps web do dia a dia como aba ou app instalado (PWA) do navegador que já está aberto, no lugar de um app Electron separado que traz outro Chromium inteiro.

**Ganho:** Um segundo motor Chromium (QtWebEngine) só com about:blank ocupou 294 a 322 MB de PSS, enquanto a mesma página como aba numa instância aberta somou 62 a 67 MB, uns 5 vezes menos; 3 rodadas.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Medido com o QtWebEngine no papel do Electron, que é o mesmo motor. Some a vantagem se o navegador nem fica aberto. App nativo ou Tauri da lista continua melhor que os dois.

#### 966. dhcpcd com noarp e nodelay no PC de cabo
**Categoria:** sistema · **Componente:** dhcpcd (dhcpcd.conf) · **Esforço:** baixo · **Risco:** baixo

No dhcpcd.conf do PC de mesa ligado no cabo, acrescentar as linhas noarp e nodelay, pra ele não esperar a sondagem ARP do endereço oferecido nem o atraso aleatório antes do primeiro pedido.

**Ganho:** Do zero até ter IPv4, contra um dnsmasq em outro namespace: 5.956 ms com o padrão contra 40 ms com noarp e nodelay, mediana de 7; com o lease anterior guardado, 6.436 ms no padrão contra 1.384 ms só com noarp, mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O noarp tira a checagem de IP duplicado, então um aparelho com IP fixo mal posto dentro da faixa do roteador passa sem aviso. Com o serviço em segundo plano o boot não espera o dhcpcd, mas a rede fica pronta uns 6 s antes, o que ajuda quem monta compartilhamento ou acerta a hora logo no início.

#### 967. udhcpc do BusyBox no lugar do dhcpcd no PC só com cabo e IPv4
**Categoria:** memória · **Componente:** cliente DHCP · **Esforço:** médio · **Risco:** médio

No PC que só usa cabo e não precisa de IPv6, trocar o serviço do dhcpcd pelo udhcpc do BusyBox com um script curto que aplica endereço, rota padrão e DNS.

**Ganho:** Parado depois de pegar o endereço: 0,6 MB de PSS (2,2 MB de RSS) num processo contra 2,9 MB de PSS (15,0 MB de RSS) nos cinco processos do dhcpcd com privsep, cerca de 80% menos; e 126 ms do zero até ter IPv4, mediana de 7.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Não faz SLAAC nem DHCPv6 e não tem os hooks prontos do dhcpcd: o script precisa escrever resolv.conf e rota. O ganho absoluto é de uns 2 MB, então só vale numa instalação enxuta; no Wi-Fi o DHCP do próprio iwd já dispensa os dois.

#### 968. resolv.conf com timeout:1 attempts:2
**Categoria:** sistema · **Componente:** resolvedor da glibc (resolv.conf) · **Esforço:** baixo · **Risco:** baixo

Quando o resolv.conf tiver mais de um DNS (o do roteador e um de reserva), pôr options timeout:1 attempts:2, no Void pelo resolvconf.conf com resolv_conf_options, pra que um servidor fora do ar não segure cada consulta por vários segundos.

**Ganho:** Com o primeiro DNS mudo e o segundo respondendo, getent hosts levou 15.083 ms com o padrão contra 3.072 ms com timeout:1 attempts:2 (4,9 vezes menos) e 2.049 ms somando rotate, mediana de 3; com só o servidor vivo a consulta levou 68 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Enquanto o primeiro DNS responde, nada muda. O rotate espalha as consultas entre os servidores, o que só é bom se todos forem equivalentes. Programas com resolvedor próprio (Firefox com DNS por HTTPS, binários em Go) não leem essas opções.

#### 969. initcwnd e initrwnd maiores na rota da rede de casa
**Categoria:** desempenho · **Componente:** rota da LAN (ip route) · **Esforço:** baixo · **Risco:** baixo

Na rota da rede local (a que o dhcpcd cria pra 192.168.x.0/24), acrescentar initcwnd 40 initrwnd 40 com ip route change, por exemplo num hook do dhcpcd, pra que respostas pequenas entre os aparelhos de casa saiam em menos idas e voltas.

**Ganho:** Enlace emulado de 100 Mbit/s e 20 ms de RTT, download por HTTP com conexão nova: 64 KB em 74,0 contra 105,3 ms (30% menos), 256 KB em 109,7 contra 147,8 ms e 1 MB em 176,7 contra 213,6 ms, mediana de 9.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só na rota da rede de casa, nunca na rota padrão da internet. Ganha quem lê muitos arquivos pequenos de outro PC, do celular ou do ESP32 por HTTP; em arquivo grande a diferença fica nos primeiros milissegundos. Com o lado de lá sendo celular ou ESP32, só o initrwnd do PC vale pro que ele recebe.

#### 970. quickack na rota da LAN quando o PC é servidor de aparelhos com Nagle
**Categoria:** desempenho · **Componente:** rota da LAN (ip route) · **Esforço:** baixo · **Risco:** baixo

Quando o PC é o servidor (painel, coletor de dados, servidor de jogo da bancada) e quem conecta é um aparelho que deixa o Nagle ligado, pôr quickack 1 na rota da rede local do PC com ip route change.

**Ganho:** Cliente com Nagle fazendo escreve, escreve, lê contra servidor em outro namespace: 43,99 ms por pedido com a rota padrão contra 0,033 ms com quickack 1 na rota do servidor, mediana de 200 pedidos, 3 rodadas iguais.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O PC passa a mandar um ACK por segmento na rede local, o que não pesa no cabo nem no Wi-Fi de casa. Só na rota da LAN. Se der pra mexer no programa do aparelho, desligar o Nagle lá (item do TCP_NODELAY) resolve na origem; a pilha lwIP do ESP32 costuma vir com Nagle ligado.

#### 971. tcp_mtu_probing=1 contra buraco negro de MTU
**Categoria:** sistema · **Componente:** sysctl de TCP · **Esforço:** baixo · **Risco:** baixo

Pôr net.ipv4.tcp_mtu_probing=1 no sysctl, pra que o TCP ache sozinho um tamanho de pacote menor quando o caminho descarta pacote grande sem avisar (PPPoE da fibra, VPN, roteador que bloqueia ICMP).

**Ganho:** Enlace emulado que descarta calado pacote maior que 1.400 bytes: enviar 10 MB não terminou em 60 s com o padrão 0 nas 3 rodadas, contra 4.058 ms com tcp_mtu_probing=1, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com caminho saudável nada muda, porque a sondagem só entra depois de perdas seguidas. O certo é o roteador fazer o ajuste de MSS; isso é a rede de segurança do PC, que ajuda no envio (backup, upload). Pro download quem precisa da opção é o servidor do outro lado.

#### 972. tcp_syn_retries=3 pra não travar 2 minutos em servidor que não responde
**Categoria:** sistema · **Componente:** sysctl de TCP · **Esforço:** baixo · **Risco:** médio

Baixar net.ipv4.tcp_syn_retries de 6 pra 3, pra que um programa tentando conectar em algo que não responde (internet caída com o Wi-Fi ligado, VPN fora, aparelho atrás de outro roteador) desista em segundos e não em mais de 2 minutos.

**Ganho:** Conexão a um endereço cujo SYN some no caminho: o Python desistiu em 134,8 s com o padrão contra 19,4 s com 3, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Na própria rede local o ARP já falha em cerca de 3 s, então isso vale pra destino roteado. Em link muito ruim (celular como modem com sinal fraco) a conexão pode desistir cedo demais; nesse caso 4 é um meio-termo. Programas com timeout próprio não mudam.

#### 973. tcp_retries2=8 pra largar conexão com aparelho que sumiu
**Categoria:** sistema · **Componente:** sysctl de TCP · **Esforço:** baixo · **Risco:** médio

Baixar net.ipv4.tcp_retries2 de 15 pra 8, pra que conexão aberta com aparelho que sumiu (PC desligado no meio da cópia, ESP32 que reiniciou, celular que saiu da Wi-Fi) dê erro em menos de 2 minutos em vez de ficar pendurada.

**Ganho:** Conexão com envio pendente pra um par que passou a descartar tudo: erro em 107,5 s com 8 contra 938,8 s (mais de 15 minutos) com o padrão 15, 8,7 vezes mais rápido, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** A RFC 1122 pede pelo menos 100 s, e 8 fica logo acima disso. Só conta quando há dado esperando confirmação; conexão parada sem dado só cai por keepalive. Em Wi-Fi que some por um minuto e volta, a conexão que antes sobrevivia agora cai.

#### 974. rmem_max e rmem_default em 4 MB pro streaming de jogo por UDP
**Categoria:** jogos · **Componente:** sysctl de rede (UDP) · **Esforço:** baixo · **Risco:** baixo

No PC que recebe streaming por UDP na rede de casa (Moonlight, Steam Link, câmera IP), subir net.core.rmem_max e net.core.rmem_default pra 4194304.

**Ganho:** UDP a 900 Mbit/s com pacotes de 1.400 bytes entre namespaces: perda mediana de 0,19% com o buffer padrão contra 0% com buffer de 4 MB nas 5 rodadas de 5 s (cerca de 400 mil pacotes cada).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O rmem_max só vale pro programa que pede buffer grande; o rmem_default vale pra todo socket e só ocupa RAM quando há fila. Na taxa comum de streaming (20 a 150 Mbit/s) a perda é menor, mas aparece nas rajadas de cada quadro. Não testei o Moonlight em si.

#### 975. Pasta com milhares de arquivos pela rede: rsync ou tar, não Samba
**Categoria:** desempenho · **Componente:** cópia entre PCs · **Esforço:** baixo · **Risco:** baixo

Pra copiar pasta com milhares de arquivos pequenos entre PCs pela Wi-Fi (projeto, fotos, saves), usar rsync (por rsync:// ou SSH) ou tar num fluxo só em vez de arrastar pelo compartilhamento Samba.

**Ganho:** 2.008 arquivos (16 MB) num enlace emulado de 100 Mbit/s e cerca de 7 ms de RTT: rsync daemon em 1.587 ms e tar por socat em 1.796 ms, contra 57.639 ms do smbclient mget (cerca de 36 vezes mais lento) e 59.006 ms do smbclient em modo tar, mediana de 3; pelo veth sem atraso o mesmo mget levou 689 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O custo do Samba é a ida e volta por arquivo. O Explorer do Windows e o cifs do kernel juntam alguns pedidos, então a diferença real tende a ser menor que no smbclient, mas continua crescendo com o número de arquivos. Em arquivo grande único não houve diferença (359 Mbit/s no Samba contra 353 no rsync e 365 no HTTP a 400 Mbit/s).

#### 976. case sensitive = yes no Samba em pasta com dezenas de milhares de arquivos
**Categoria:** desempenho · **Componente:** Samba (smb.conf) · **Esforço:** baixo · **Risco:** médio

No compartilhamento Samba com pasta enorme (fotos, dataset, saves de emulador), pôr case sensitive = yes, preserve case = yes e short preserve case = yes só nesse compartilhamento.

**Ganho:** Criar 300 arquivos novos numa pasta com 30.000 pelo smbclient: 170 ms contra 2.352 ms do padrão, 13,8 vezes mais rápido, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Com isso Foto.jpg e foto.jpg viram arquivos diferentes, e programa do Windows que mude a caixa do nome pode não achar o arquivo; usar em pasta acessada por Linux, celular ou programa que mantém o nome. Pôr também store dos attributes = no somou só 4%.

#### 977. rsync -P pra arquivo grande pela Wi-Fi que cai
**Categoria:** ferramentas · **Componente:** rsync · **Esforço:** baixo · **Risco:** baixo

Pra mandar arquivo grande pela Wi-Fi (vídeo pro outro PC, imagem de jogo, backup do celular pelo Termux), usar rsync -P (--partial --progress), que guarda o pedaço já recebido se a conexão cair.

**Ganho:** 256 MB num enlace emulado de 100 Mbit/s cortado aos 10 s: terminar depois levou 12.871 ms com --partial contra 22.821 ms sem (44% menos), mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Sem --partial o rsync apaga o arquivo incompleto e recomeça do zero. O pedaço fica no destino com o nome final até terminar; --partial-dir separa. Pra download por HTTP o equivalente é curl -C - ou wget -c.

#### 978. lftp mirror -P 8 pra baixar pasta de servidor HTTP
**Categoria:** ferramentas · **Componente:** lftp · **Esforço:** baixo · **Risco:** baixo

Pra baixar uma pasta inteira de um servidor HTTP simples (app de servidor de arquivos no celular, python -m http.server, miniserve), usar lftp -c 'mirror -P 8 URL destino' em vez de wget -r.

**Ganho:** 2.008 arquivos (16 MB) por um enlace emulado de 100 Mbit/s e cerca de 7 ms de RTT: 9.216 ms com lftp mirror -P 8 contra 29.583 ms do wget -r, 3,2 vezes mais rápido, mediana de 3; com -P 1 o lftp levou 57.787 ms, então o ganho vem do paralelismo.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Precisa de servidor que liste a pasta em HTML. Se o servidor oferecer a pasta inteira num arquivo só (tar ou zip), isso é ainda mais rápido. Pra um arquivo grande único não ajuda.

#### 979. zip -0 pra mandar fotos e vídeos num arquivo só
**Categoria:** ferramentas · **Componente:** zip / 7z · **Esforço:** baixo · **Risco:** baixo

Pra juntar fotos e vídeos num arquivo só antes de mandar pro celular ou outro PC, usar zip -0 -r (ou 7z a -tzip -mx=0), porque JPG, MP4 e HEIC já vêm comprimidos.

**Ganho:** 64 arquivos incompressíveis de 3 MB (192 MB): 547 ms com zip -0 contra 4.592 ms com o zip padrão, 8,4 vezes mais rápido, e 212 ms com 7z -mx=0; o tamanho ficou igual (201.337.250 contra 201.367.970 bytes), mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pra texto, código e documento a compressão compensa. Os dados do teste foram aleatórios, que se comportam como foto e vídeo já comprimidos.

#### 980. Limite de banda no envio grande pela Wi-Fi quando não há BBR
**Categoria:** desempenho · **Componente:** rsync e envios longos · **Esforço:** baixo · **Risco:** baixo

Num envio grande que roda pela Wi-Fi enquanto alguém joga ou faz chamada (backup, cópia pro outro PC), limitar a banda a uns 80% do enlace, por exemplo com rsync --bwlimit, quando o PC não estiver usando BBR.

**Ganho:** Com fila de 300 ms no roteador emulado (100 Mbit/s, 7 ms de RTT ocioso), o RTT medido por UDP a cada 50 ms ficou em 228,1 ms com envio cubic sem limite contra 13,2 ms limitado a 80 Mbit/s, mediana de 3 rodadas de 8 s; com BBR sem limite ficou em 16,3 ms.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O envio fica uns 20% mais lento. Com o BBR do item próprio o PC já não enche a fila, então isso serve pra quem fica no cubic ou pra programa que manda com outro controle. Não resolve a fila do download, que é do roteador.

#### 981. TCP_NODELAY nos scripts que conversam com ESP32 e Arduino
**Categoria:** desempenho · **Componente:** scripts Python e C com socket · **Esforço:** baixo · **Risco:** baixo

Nos scripts que falam com ESP32, Arduino com Ethernet ou outro serviço por socket TCP no esquema pedido e resposta, ligar TCP_NODELAY no socket ou mandar cada pedido num send só.

**Ganho:** Pedido em dois send (cabeçalho de 4 bytes e corpo de 100) seguido de leitura, no loopback: 44,0 ms por pedido com Nagle contra 0,04 ms com TCP_NODELAY, 23 contra 22.239 pedidos por segundo, mediana de 200 pedidos, repetido 2 vezes.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O atraso vem do Nagle somado ao ACK atrasado do outro lado. Em envio contínuo de dado grande não muda nada. Juntar cabeçalho e corpo num send resolve sem a opção.

#### 982. Telemetria do ESP32 por UDP, não um POST HTTP por leitura
**Categoria:** desempenho · **Componente:** projetos ESP32 (rede) · **Esforço:** baixo · **Risco:** baixo

Pra mandar leitura de sensor do ESP32 pro PC várias vezes por segundo, usar UDP (ou MQTT com conexão aberta) em vez de abrir um POST HTTP novo a cada leitura.

**Ganho:** 300 leituras por um enlace emulado de 7 ms de RTT: 4.069 ms com um POST novo por leitura (74 por segundo) contra 30 ms em UDP, cerca de 135 vezes mais rápido, com as 300 chegando, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** UDP não reenvia: em Wi-Fi ruim alguma leitura se perde, o que pra telemetria contínua costuma não importar; se cada leitura conta, MQTT com QoS 1. O lado que mandou aqui foi Python no PC fazendo o papel do ESP32.

#### 983. Nome dos aparelhos de casa no /etc/hosts nos scripts, não .local
**Categoria:** desempenho · **Componente:** resolução de nomes (nss-mdns) · **Esforço:** baixo · **Risco:** baixo

Nos scripts e programas que falam com ESP32, impressora ou outro PC de casa o tempo todo, usar IP fixo com nome no /etc/hosts (ou no DNS do roteador) em vez de nome.local pelo avahi.

**Ganho:** Com avahi e nss-mdns: getent de um nome .local que existe levou 28,7 ms contra 15,3 ms pelo /etc/hosts (n=7), e de um .local desligado 5.035 ms até falhar (n=3), medianas.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Os 15 ms de base são o custo de abrir o getent nesta máquina. O ganho maior é com o aparelho desligado: o script falha na hora em vez de esperar 5 s a cada tentativa. O mDNS cru, sem nss, respondeu em 0,15 ms; quem atrasa é o caminho pelo avahi.

#### 984. dnsmasq com no-ping quando o PC dá IP pra ESP32 e celular
**Categoria:** sistema · **Componente:** dnsmasq (servidor DHCP) · **Esforço:** baixo · **Risco:** baixo

Quando o PC ou um Raspberry é o servidor DHCP da bancada (hotspot pro ESP32, rede do console, celular), pôr no-ping no dnsmasq.conf.

**Ganho:** Aparelho novo pedindo IP: 3.089 ms com o dnsmasq padrão, que faz ping no endereço antes de oferecer, contra 92 ms com --no-ping, 33 vezes mais rápido, mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Sem o ping, um aparelho com IP fixo dentro da faixa pode ganhar endereço repetido; manter os IPs fixos fora da faixa do DHCP. Testei também dhcp-authoritative e não deu diferença (116 contra 109 ms) com esse cliente.

#### 985. Bloqueio de anúncio da casa no dnsmasq, não no unbound
**Categoria:** memória · **Componente:** DNS da rede de casa · **Esforço:** baixo · **Risco:** baixo

Se for bloquear anúncio e rastreador no DNS da casa toda (no PC ou num Raspberry), carregar a lista no dnsmasq em linhas address=/dominio/, não no unbound com local-zone.

**Ganho:** 200 mil domínios: dnsmasq com 15,4 MB de PSS e respondendo 130 ms depois de ligar, contra 90,1 MB e 372 ms do unbound (5,8 vezes menos RAM); com a mesma lista em addn-hosts o dnsmasq ficou em 20,2 MB e 294 ms, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** A lista foi sintética, com nomes aleatórios do tamanho de uma lista real. Não medi a vazão de consultas nem o RPZ do unbound, que pode ser mais leve que local-zone.

#### 986. wsdd2 no lugar do wsdd pro Windows achar o Samba
**Categoria:** memória · **Componente:** descoberta WS-Discovery · **Esforço:** médio · **Risco:** baixo

Se precisar que o Windows ache o Samba do PC na aba Rede, usar o wsdd2 (em C) no lugar do wsdd em Python.

**Ganho:** Parado anunciando na rede: 0,3 MB de PSS (2,2 MB de RSS) contra 22,0 MB de PSS (30,3 MB de RSS) do wsdd, cerca de 70 vezes menos, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O wsdd2 pode não estar no repositório do Void e teria que ser empacotado. Só medi a memória, não a descoberta pelo Windows. Quem acessa pelo endereço IP não precisa de nenhum dos dois.

#### 987. ModemManager fora do PC sem modem
**Categoria:** memória · **Componente:** ModemManager · **Esforço:** baixo · **Risco:** baixo

Não instalar o ModemManager, ou deixar o serviço desligado, no PC sem modem 3G/4G, mesmo usando NetworkManager; ligar só se usar modem USB.

**Ganho:** Parado com D-Bus próprio: 9,5 MB de PSS contra 1,9 MB do D-Bus sozinho, ou seja cerca de 7,6 MB de PSS só do ModemManager, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O ModemManager também costuma sondar portas seriais novas, o que pode atrapalhar upload pro Arduino e ESP32. A ancoragem USB do celular aparece como placa de rede comum e não precisa dele.

#### 988. ConnMan no lugar do NetworkManager no notebook
**Categoria:** memória · **Componente:** gerenciador de rede · **Esforço:** médio · **Risco:** médio

No notebook que precisa de gerenciador com troca de redes Wi-Fi, considerar o ConnMan (com iwd) no lugar do NetworkManager.

**Ganho:** Parado, descontando o D-Bus: cerca de 2,8 MB de PSS do connmand contra 13,0 MB do NetworkManager, 4,6 vezes menos, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Sem Wi-Fi real e sem udev, nenhum dos dois configurou a placa virtual, então o tempo de subir não foi medido. O NetworkManager tem mais integração (VPN, hotspot, applets dos desktops). No PC de mesa no cabo o item do dhcpcd sozinho continua mais leve.

#### 989. tcpdump ou dumpcap pra capturar, Wireshark só pra abrir o arquivo
**Categoria:** ferramentas · **Componente:** captura de rede · **Esforço:** baixo · **Risco:** baixo

Pra capturar tráfego (depurar ESP32, jogo ou celular), gravar com tcpdump -w ou dumpcap -w e abrir o arquivo depois no Wireshark, em vez de deixar o tshark capturando ao vivo.

**Ganho:** 20 s de captura com 50 Mbit/s de UDP: pico de 12,6 MB de RSS no tcpdump e no dumpcap contra 145,0 MB no tshark -w e 151,9 MB no tshark mostrando na tela, cerca de 11 vezes, e CPU de 0,02 s contra 1,04 s, mediana de 3.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O tshark carrega os dissectores e guarda estado dos pacotes, então cresce com a duração. Pra olhar poucos pacotes ao vivo tanto faz.

#### 990. Conta com vírgula no script numa chamada só de awk, não bc por linha
**Categoria:** ferramentas · **Componente:** awk contra bc · **Esforço:** baixo · **Risco:** baixo

Quando um script precisa fazer conta de ponto flutuante em muitos valores (leituras de sensor, notas, medidas), passar o arquivo inteiro pro awk numa chamada só em vez de abrir um bc pra cada linha.

**Ganho:** 2.000 valores, uma conta em cada: 3.093 ms com bc por linha contra 4,5 ms com uma chamada de awk (cerca de 690 vezes), mediana de 3 a 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O bc continua bom pra conta solta no terminal (item 598); o custo aqui é abrir um processo por linha.

#### 991. mapfile pra carregar arquivo num array do bash
**Categoria:** ferramentas · **Componente:** bash · **Esforço:** baixo · **Risco:** baixo

Nos scripts que precisam das linhas de um arquivo num array, usar mapfile -t (ou readarray) em vez de um laço while read com L+=.

**Ganho:** Arquivo de 2 milhões de linhas: 189 ms com mapfile contra 6.184 ms com while read (33 vezes), com a mesma RAM, mediana de 3 a 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pra processar linha por linha sem guardar, o awk continua melhor (item 470).

#### 992. sed e awk saindo cedo com q e exit quando já acharam
**Categoria:** ferramentas · **Componente:** sed, awk · **Esforço:** baixo · **Risco:** baixo

Quando o script só quer uma linha (a décima, o primeiro casamento), mandar o sed parar com {p;q} e o awk com exit, em vez de deixar ler o arquivo até o fim.

**Ganho:** Arquivo de 2 milhões de linhas: linha 10 em 3,0 ms com sed -n '10{p;q}' contra 43 ms sem o q (14 vezes); casamento perto do começo em 2,9 ms com exit no awk contra 146 ms sem (50 vezes), mediana de 7.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** O ganho cresce com o tamanho do arquivo e some se o que se procura está no fim.

#### 993. tail -n 1 pra pegar a última linha de log grande
**Categoria:** ferramentas · **Componente:** coreutils tail · **Esforço:** baixo · **Risco:** baixo

Pra ler a última linha (ou as últimas) de um log ou CSV grande, usar tail, que pula pro fim do arquivo, em vez de sed -n '$p' ou awk 'END{print}', que leem tudo.

**Ganho:** Arquivo de 2 milhões de linhas: 2,5 ms com tail -n 1 contra 51 ms com sed (20 vezes) e 105 ms com awk END (42 vezes), mediana de 7.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Só vale pra arquivo comum; lendo de um pipe o tail também precisa ler tudo.

#### 994. ls -U em pasta com muitos arquivos
**Categoria:** ferramentas · **Componente:** coreutils ls · **Esforço:** baixo · **Risco:** baixo

Em scripts e na hora de olhar pastas enormes (cache, capturas, frames exportados), usar ls -U (sem ordenar) quando a ordem não importa.

**Ganho:** Pasta com 100 mil arquivos: 25,6 ms e 12 MB com ls -U contra 64,5 ms e 26 MB com o ls padrão (2,5 vezes, metade da RAM); com -l, 250 contra 320 ms, mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Pra script, melhor ainda é find -maxdepth 1 ou um glob do shell; o -U ajuda quem já usa ls.

#### 995. fallocate ou truncate pra criar arquivo grande, não dd com zeros
**Categoria:** armazenamento · **Componente:** util-linux fallocate, coreutils truncate · **Esforço:** baixo · **Risco:** baixo

Pra criar imagem de disco de VM, arquivo de swap ou arquivo de teste, usar fallocate -l (espaço reservado) ou truncate -s (arquivo esparso) em vez de dd if=/dev/zero.

**Ganho:** Arquivo de 512 MB: 339 ms com dd e 512 MB escritos no SSD contra 7,2 ms com fallocate (47 vezes, nada escrito) e 5,0 ms com truncate, que ocupa 0 KB até ser usado, mediana de 3 a 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** No Btrfs, swapfile precisa de NOCOW e não pode ser esparso: use btrfs filesystem mkswapfile. Medido em ext4.

### Ganhos pequenos (996 em diante)

#### 996. Firmware AVR feito à mão com -flto, -mcall-prologues e --relax
**Categoria:** compilador · **Componente:** Makefile de projeto AVR em C (avr-gcc) · **Esforço:** baixo · **Risco:** baixo

Nos projetos AVR em C com Makefile próprio (fora do Arduino, que já usa LTO), compilar e ligar com -Os -flto -mcall-prologues -Wl,--relax.

**Ganho:** Projeto de teste em 4 arquivos: 4.686 contra 5.328 bytes de flash só com -Os (12% menos); só o -flto deu 4.910 (8% menos). Tamanhos determinísticos.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Num arquivo só o -flto não muda nada (4.910 igual). O -mcall-prologues deixa cada chamada de função uns ciclos mais lenta; tirar dele se o laço for crítico.

#### 997. printf_min no AVR quando só imprime inteiro e texto
**Categoria:** memória · **Componente:** firmware AVR em C (avr-libc) · **Esforço:** baixo · **Risco:** médio

Ligar com -Wl,-u,vfprintf -lprintf_min quando o firmware só imprime inteiros e textos sem formatação de largura.

**Ganho:** Firmware de teste com ponto fixo: 2.580 contra 2.958 bytes de flash (13% menos), tamanho determinístico.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** A versão mínima não entende largura nem preenchimento: %02X e %02d saem sem o zero à esquerda, então conferir a saída. Se precisar disso, manter o printf normal.

#### 998. yosys com -abc9 na síntese pro iCE40
**Categoria:** ferramentas · **Componente:** yosys + nextpnr (FPGA iCE40) · **Esforço:** baixo · **Risco:** baixo

Sintetizar com synth_ice40 -abc9 em vez do fluxo abc padrão.

**Ganho:** FIR de 8 taps com ALU de 16 bits no HX8K: 46,6 contra 44,4 MHz de frequência máxima (5% mais, mediana de 3 sementes do nextpnr), 1.466 contra 1.486 LUTs, síntese em 1.184 contra 1.255 ms com 29 contra 37 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Ganho pequeno e o yosys 0.33 ainda chama o -abc9 de experimental; conferir a simulação pós-síntese no primeiro uso.

#### 999. advzip nas ROMs que precisam continuar em zip
**Categoria:** armazenamento · **Componente:** advancecomp (advzip) · **Esforço:** baixo · **Risco:** baixo

Quando o emulador ou o conjunto exige zip (MAME, FBNeo, coleções que o frontend lê em zip), recompactar uma vez com advzip -z -4, que usa zopfli e continua gerando zip comum.

**Ganho:** freedoom1.wad: 9,44 MB contra 10,28 MB do zip -9 (8% menos); três arquivos de jogo, 57,7 MB em zip -9, caíram pra 55,4 MB (4%); descompactar ficou igual (0,18 contra 0,19 s).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** Compactar é lento (216 s pros três, um núcleo só), então é coisa de rodar uma vez, de noite. Arquivo que já vem comprimido quase não muda. O CRC dos arquivos de dentro continua o mesmo, mas o zip em si muda de hash.

#### 1000. ROMs de cartucho soltas em pasta com zstd do Btrfs
**Categoria:** armazenamento · **Componente:** Btrfs (compressão por pasta) · **Esforço:** baixo · **Risco:** baixo

Pra ROMs e WADs que o emulador abre direto, deixar os arquivos soltos numa pasta com compressão do Btrfs (btrfs property set pasta compression zstd:3) em vez de dentro de zip ou 7z.

**Ganho:** Compressão estimada em blocos de 128 KiB nos WADs do Freedoom: 11,1 MB com zstd:3 contra 10,2 MB do zip -9 (só 9% maior); e o RetroArch abriu uma ROM de 32 MB solta em 155 ms contra 350 ms em zip e 574 ms em 7z; mediana de 5.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon)

**Nota:** A diferença na abertura é de décimos de segundo. Não serve pra quem mantém coleção verificada em zip. A compressão foi estimada por bloco, como o Btrfs faz, não num Btrfs de verdade.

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
- **Páginas estáticas de 1 GiB pras VMs:** Red Hat mediu só 1,1 a 2,4% sobre o THP comum (build do GDB em 145,4 contra 147,1 s) e as páginas ficam presas mesmo com a VM desligada
- **Várias IOThreads com virtqueue mapping na VM de desktop:** na Red Hat, VMs de 24 e 48 vCPUs foram de -6,5% a +10,6% em transações, a maioria perto de zero; ganhos acima de 12% só apareceram em VMs de 96 e 192 vCPUs
- **qemu-img convert -W pra converter imagens:** medido aqui: 0,78 e 2,41 s sem -W contra 1,38 e 1,38 s com, sem ganho consistente
- **Trocar qcow2 por raw na VM fixa:** medido aqui: com o qcow2 já alocado, leitura de 4 KiB deu 0,86 a 0,90 s contra 0,86 a 0,92 s do raw e escrita 0,48 a 0,49 s contra 0,46 a 0,56 s; o custo do qcow2 está em alocar, que o preallocation=metadata resolve
- **lazy_refcounts no qcow2:** medido aqui: com cache=none e flush a cada 16 escritas deu 0,63 e 0,91 s contra 0,82 e 1,00 s sem, empate; só dobrou a velocidade em writethrough (0,74 contra 1,5 s), que não se usa, e exige reparo da imagem depois de queda
- **Desligar hv-stimer ou ligar hv-apicv pra VM Windows parada gastar menos:** no fórum do Proxmox, hv-apicv cortou as escritas de MSR de 1551 para 889, mas as saídas totais ficaram iguais (2327 contra 2290) e a carga parada não mudou
- **Forçar H.264 no yt-dlp pra fugir do AV1:** medido aqui: o dav1d gastou de 6,4 a 6,7 s de CPU no clipe 1080p60 de 20 s contra 7,2 a 7,4 s do H.264 por software, e o item 108 já mostra que vídeo FHD leve gasta menos no software
- **zstd:chunked como padrão do Podman:** a proposta do Fedora foi rejeitada e o único número, até 90% mais rápido, não diz contra o quê; o zstd comum já dá de 2,4 a 3 vezes
- **Rede pasta sem as regras de nftables:** só 13% a mais no pgbench (20.402 contra 18.106 TPS), bem menos que as 2,9 vezes da rede do host, e tira a proteção
- **Arquivar gravações recodificando em AV1:** medido aqui com vídeo sintético com ruído: SVT-AV1 preset 8 deu arquivos de 40 e 71 MB contra 22 MB do H.264 original, e levou de 51 a 59 s por 20 s de vídeo; sem ganho de disco nesse teste
- **borg 1.2 como ferramenta de backup:** Medido aqui: 20,8 s no backup inicial (uma thread só) contra 5,5 s do kopia, e repositório de 402 MB com lz4. Se usar borg, zstd,3 dá 305 MB e ficou mais rápido (16,5 s).
- **restic com --compression max:** Medido aqui: repositório só 6% menor (295 contra 313 MB) e backup inicial com mediana de 34,6 s contra 8,2 s, usando 372 MB de RAM contra 170 MB.
- **rclone no lugar do rsync entre discos locais:** Medido aqui: cópia inicial de 906 MB em 6,0 s e 178 MB de RAM contra 5,2 s e 12 MB do rsync; sem mudança, 1,12 s contra 0,65 s. O rclone vale pra nuvem, não entre discos.
- **doas no lugar do sudo-rs:** O sudo-rs já está empacotado. Medido aqui: doas 3,1 ms contra sudo em C 4,5 ms; 1,4 ms por comando não paga outra configuração.
- **wget2 ou aria2c com uma conexão pra um arquivo só:** Medido aqui: 83 MB em 0,86 s (wget2) e 0,74 s (aria2c) contra 0,85 s do curl; só ganha com várias conexões ou vários arquivos, que já são itens.
- **fsck forçado ou btrfs check de rotina:** Medido aqui: o fsck do boot pula ext4 limpo em 0,00 s e o e2fsck -f leva 0,19 s em 91.771 arquivos; no Btrfs o fsck do boot não faz nada e quem acha estrago é o scrub, que já é item.
- **duperemove depois de copiar com rsync:** Medido aqui: recuperou 353 dos 631 MB da cópia em 1,1 s, mas copiar com reflink (item) não gasta nada desde o começo, e o fclones já cobre deduplicar.
- **GOGC=50 no Syncthing:** Medido aqui: 54 MB contra 59 MB parado com 91.771 arquivos; 5 MB não pagam mais CPU de coleta de lixo.
- **Backup sem compressão na pasta de jogos:** Medido aqui nos dados do SuperTuxKart: restic com compressão 2,70 s e 603 MB contra 2,10 s e 663 MB sem; kopia 1,33 s e 608 MB contra 1,03 s e 663 MB. Mesmo em dado de jogo a compressão ainda tira 9%, e o backup é feito com o PC parado.
- **trash-cli como lixeira do terminal:** Medido aqui: 0,36 s pra 2.000 arquivos contra 0,08 s do gio trash, que já vem com a glib.
- **Curve Optimizer (PBO2) no 4600G:** A lista oficial da AMD cobre só Ryzen 5000 de mesa e Threadripper PRO 5000WX; no Renoir (Zen 2) a opção não existe e o ganho é zero. O caminho no 4600G é o offset de Vcore.
- **Vcore fixo baixo no lugar do offset:** No Ryzen 3000, Vcore fixo em 1,0 V mostrou clock alto e temperatura baixa nos sensores, mas a nota no Cinebench caiu bem; com -0,05 V de offset a nota ficou igual (Gamers Nexus).
- **Overclock manual da RAM pra ganhar FPS na RX 580:** Com a RX 580 o jogo fica preso na placa: no AC Odyssey a diferença entre a RAM mais lenta e a mais rápida foi de cerca de 6% no médio, e no Rainbow Six Siege nada mudou (TechSpot, 3900X); o XMP já pega o grosso.
- **Desligar o XMP pra economizar no PC de jogo:** Poupa cerca de 4,3 W parado (engineered.at), mas tira cerca de 7% do FPS em 1080p no Zen 2 (TechPowerUp) e até 20% da iGPU; só vale em PC que nunca joga.
- **spec_rstack_overflow=ibpb pra ficar mais seguro:** O padrão já é safe RET; os modos mais pesados do Inception tiraram até 54% do MariaDB e deixaram a compilação do kernel 29% mais lenta num Epyc Zen 3 (Tom's Hardware).
- **Esticar dirty_writeback ou ligar laptop_mode pra economizar:** Na medição do Fedora (base de 28,65 W parado) não mudou o consumo, porque o sistema parado quase não tem o que gravar; o commit do ext4 é o ajuste que de fato junta as gravações.
- **F2FS na partição de jogos:** No Linux 6.15 com NVMe o XFS, que já está na lista, ficou 20% à frente do F2FS na média; trocar pelo F2FS só perde.
- **screen no lugar do tmux pra poupar RAM:** Medido aqui: o servidor do screen ocupou 1,2 MB de PSS contra 2,9 MB do tmux, os dois com 0 de CPU parados (mediana de 3); 1,7 MB não paga trocar de ferramenta.
- **Plugins de sugestão e destaque no zsh por padrão:** Medido aqui: zsh-autosuggestions e zsh-syntax-highlighting somaram 6,7 ms pra abrir o shell (12,5 para 19,2 ms, mediana de 30) e 0,3 MB; é conforto, e o fish da lista já traz as duas coisas.
- **cache_size maior no SQLite:** Medido aqui: com o banco de 300 MB no cache do SO, cache de 256 MB deu varredura de 226 contra 204 ms e leituras por chave de 633 contra 635 ms (mediana de 5); o cache do kernel já faz o trabalho.
- **PRAGMA optimize ou ANALYZE de rotina:** Medido aqui: a consulta com dois índices já escolhia o índice certo sem estatísticas; 200 consultas levaram 5 ms antes e depois.
- **python -OO nos scripts e serviços:** Medido aqui: importar rich, requests, jinja2, yaml, click e pygments foi de 36,0 para 34,7 MB de pico e de 177 para 172 ms (mediana de 10); tira asserts e docstrings, o que quebra bibliotecas que leem docstring.
- **--max-semi-space-size maior no Node:** Medido aqui: 1,27 contra 1,29 s e pico de 397 contra 410 MB num script com muito lixo (mediana de 5); não ganhou nada.
- **node --jitless pra gastar menos:** Medido aqui: CLI pequeno com 40 MB de pico e 26,1 ms nos dois casos; no script pesado ficou 10% mais lento (1,27 contra 1,40 s) e poupou só 24 MB.
- **git gc --aggressive:** Medido aqui: pack de 1.985 KB no gc normal contra 1.919 KB no aggressive (3% menor), levando 1,45 s contra 0,87 s (mediana de 3); em repositório grande o tempo cresce muito mais.
- **cwebp -mt pra codificar WebP mais rápido:** Medido aqui: 517 contra 506 ms numa foto 3000x2000 em 4 núcleos (2%, mediana de 3); o cwebp quase não divide o trabalho.
- **FLAC -8 pra arquivar música:** Medido aqui: 9 min 52 s de áudio deram 67,0 MB em -5 (0,94 s) contra 65,3 MB em -8 (2,48 s), ou seja 2,5% menor por 2,6 vezes mais tempo; decodificar ficou igual (0,60 contra 0,64 s).
- **tar --sort=name pra comprimir melhor:** Medido aqui: /usr/include ficou de 3% a 4% menor com zstd -19 e -3, mas /usr/lib/python3.13 ficou 0,6% maior com -19; ganho pequeno e incerto.
- **ccache no build de Arduino AVR:** Medido aqui: sketch AVR com Wire, SPI e SoftwareSerial compilou em 1,07 s sem cache contra 1,23 s com o cache quente e 83% de acertos (mediana de 5); o núcleo AVR é pequeno demais pra compensar.
- **OnlyOffice no lugar do LibreOffice por leveza:** Um usuário mediu o OnlyOffice abrindo de 5 a 6 s mais devagar que o LibreOffice na mesma máquina, e o .deb nativo não mudou isso; a opção leve já está na lista com Gnumeric e AbiWord.
- **Logseq no lugar do Obsidian por memória:** Teste com 10 mil notas: Logseq com 440 MB contra 424 MB do Obsidian em PSS, e 5,97 s contra 2,64 s pra abrir; não poupa nada.
- **Dorion pra gastar menos que o Discord:** O teste que mostra 2,5 MB parado só conta o processo principal, sem o WebKit; compartilhando tela ele foi a 670 MB, mais que os 530 MB do Discord oficial.
- **SuperSlicer no lugar do PrusaSlicer:** No mesmo notebook, o SuperSlicer fatiou a peça com suporte em 6,34 s contra 2,75 s do PrusaSlicer e a mesa cheia em 20,17 contra 6,36 s.
- **Desligar o áudio do scrcpy pra poupar CPU:** Medido aqui: decodificar Opus estéreo a 128 kbit/s custou 0,29 s de CPU pra 60 s de áudio, menos de 0,5% de um núcleo (mediana de 5).
- **Infill retilíneo no lugar do giroide pra fatiar mais rápido:** Medido aqui: 4,57 s contra 4,74 s (mediana de 3); o giroide só pesa no tamanho do G-code, 17,4 contra 11,2 MB, e isso o bgcode e o arc fitting resolvem melhor.
- **adb kill-server depois de usar o celular:** Medido aqui: o servidor do adb parado ocupou 7 MB de PSS e 0 ticks de CPU em 30 s (mediana de 3).
- **Fatiar com menos threads pra não atrapalhar o jogo:** Medido aqui: a peça levou 4,0 s com 4 threads, 6,5 s com 2 e 13,5 s com 1 (mediana de 3); vale mais fatiar rápido antes de abrir o jogo.
- **esptool do pip no lugar do executável empacotado do núcleo ESP32:** Medido aqui: o esptool 5.7 empacotado num arquivo só pelo PyInstaller abriu em 0,23 s contra 0,10 s do script do pip (mediana de 10); os 7,6 s por chamada relatados no fórum são do macOS.
- **hardened_malloc como alocador do sistema:** Fonte secundária cita de 30 a 50% mais lento que a glibc; o Nula já escolheu mimalloc e jemalloc por velocidade.
- **Folios grandes pro código executável:** Ganho de 4 a 8% medido em ARM, que tem o bit de coalescência de TLB; nada indica ganho no x86 do 4600G e o patch não tinha entrado.
- **Voltar o PREEMPT_NONE por causa do tombo do PostgreSQL no 7.0:** A queda pra 0,51 vez da vazão foi num servidor Graviton4 com spinlock em espaço de usuário; o Nula usa preempt=full pro jogo e o 7.0 só deixa full e lazy.
- **dmemcg-booster pra dar a VRAM da RX 580 ao jogo:** Nenhum número de FPS publicado (só um Cyberpunk 2077 rodando numa placa de 8 GB), precisa de patches do kernel fora da árvore, de um serviço do systemd e do KDE ou de um gamescope novo.
- **Dicionário LZ4 no zram com o patch de mais de 50%:** Os mais de 50% são só velocidade pra quem já comprime com dicionário; não há número de taxa de compressão, e o zram do Nula não usa dicionário.
- **Patches de hibernação mais rápida:** RFC de setembro de 2026 medido só em VM QEMU: escrita de 18 a 25% e leitura de 11 a 20% mais rápidas; o Nula não depende de hibernação.
- **uutils cp no lugar do GNU cp:** Medido aqui: cp -a de uma árvore com 6.123 arquivos (123 MB) levou 102 ms no GNU contra 179 ms no uutils (1,75 vez mais lento; mediana de 7).
- **uutils paste e od no lugar do GNU:** Medido aqui com a saída num pipe: paste de dois arquivos de 127 MB 751 contra 2.808 ms e od -tx1 de 20 MB 1.868 contra 4.303 ms (3,7 e 2,3 vezes mais lento; mediana de 7).
- **uutils join e split no lugar do GNU:** Medido aqui: join de dois arquivos de 3 milhões de linhas 459 contra 512 ms e split -l 100000 de 127 MB 127 contra 139 ms (mediana de 7); os dois perdem.
- **uutils factor, md5sum e sha512sum no lugar do GNU:** Medido aqui: factor de 20 mil números de 13 dígitos 60 contra 70 ms, md5sum de 127 MB 168 contra 197 ms e sha512sum 165 contra 182 ms (mediana de 7); o GNU ganha nos três, e o md5sum e o sha512sum dele usam a libcrypto.
- **uutils ls no lugar do GNU ls:** Medido aqui: ls -1 em /usr/lib/x86_64-linux-gnu (1.843 entradas) 1,87 contra 2,99 ms e ls -lR numa árvore de 6 mil arquivos 19,3 contra 17,9 ms (mediana de 7); perde no uso comum, que é pasta pequena.
- **uutils nos comandos chamados em laço (basename, true e parecidos):** Medido aqui: basename 0,79 ms no GNU contra 1,49 ms no multicall do uutils e 1,21 ms no binário separado com LTO fat (mediana de 1.000); true 0,75 contra 1,35 ms. Nos scripts que chamam milhares de vezes, o GNU abre quase 2 vezes mais rápido.
- **Lazy binding (-z lazy) pra abrir programas mais rápido:** Medido aqui: programa com 40 bibliotecas que importa 12 mil símbolos e chama só 40 abriu em 2,0 ms com lazy contra 6,4 ms com -z now; mas perde o full RELRO (GOT só leitura), e com 300 chamadas por biblioteca o lazy ficou mais lento (8,6 contra 5,6 ms).
- **LD_LIBRARY_PATH global com pastas extras:** Medido aqui: 6 pastas inexistentes no LD_LIBRARY_PATH num programa com 40 bibliotecas: 2,300 ms contra 2,301 ms sem a variável (mediana de 500); o ld.so marca a pasta como ausente e segue, então nem atrapalha nem ajuda.
- **Binários Rust sem PIE (relocation-model=static):** Medido aqui no ripgrep com o perfil do Nula: abrir 1,27 contra 1,10 ms (13% menos), buscas iguais (34,2 contra 34,2 ms), binário 8% menor; perde o ASLR do executável, o que não compensa em programa que lê dado de fora.
- **opt-level 2 no lugar do 3 no perfil geral:** Medido aqui com LTO fat: ripgrep igual (34,2 contra 34,5 ms), jaq 2,5% mais rápido (2,40 contra 2,34 s), mas o resvg ficou 39% mais lento (34,5 contra 48,2 s); binário só 2% a 4,5% menor. O opt-level s da lista já cobre os binários frios.
- **glibc.malloc.tcache_count maior:** Medido aqui: clang++ -O2 levou 4,81 s no padrão contra 4,84 s com tcache_count=64 (mediana de 5); sem ganho.
- **glibc.malloc.mmap_threshold fixo:** Medido aqui: clang++ -O2 4,81 s no padrão contra 4,99 s com mmap_threshold=131072 (3,8% mais lento; mediana de 5); fixar o limite desliga o ajuste automático da glibc.
- **glibc.malloc.top_pad grande (16 MB):** Medido aqui: clang++ -O2 4,81 contra 4,56 s numa rodada de 5, mas 4,85 contra 4,85 s na de 9, e o pico de RAM subiu 8 MB (227 contra 236 MB); ganho não se repetiu.
- **LTO (-flto=auto) também no código C:** Medido aqui com gcc 13: zlib 2,37 contra 2,35 s e libzstd 1,38 contra 1,39 s (mediana de 9). O tamanho cai 17% sozinho, mas com o gc-sections da lista a diferença vira 5% (575 contra 547 KB), e a libzstd.so ficou com 695 KB nos dois.
- **-fzero-call-used-regs=used-gpr no C:** Medido aqui no SQLite: 498 contra 512 ms (2,7% mais lento; mediana de 15) e binário 2,1% maior (1.186 contra 1.210 KB); defesa fraca contra ROP pelo custo.
- **grep -F nos scripts com lista de palavras:** Medido aqui: 2.000 identificadores fixos num arquivo de 37 MB, 387 contra 380 ms sem e com -F (mediana de 5); o GNU grep já percebe que o padrão é fixo e usa o mesmo algoritmo.
- **grep -P como padrão nos scripts:** Medido aqui em 37 MB: numa regex comum -E 36 contra -P 81 ms (2,3 vezes mais lento); só com retrorreferência o -P ganhou (58 contra 33 ms; mediana de 9). Usar -P só quando precisa de recurso do PCRE.
- **bsdtar como tar padrão no lugar do GNU tar:** Medido aqui numa árvore de 6.123 arquivos (123 MB): criar 180 contra 184 ms, extrair .tar 109 contra 135 ms e extrair .tar.zst 198 contra 221 ms; o bsdtar só ganhou ao listar (123 contra 108 ms). O GNU tar extrai mais rápido.
- **git diff --no-index no lugar do diff:** Medido aqui: diff -u de dois arquivos de 37 MB com 1 linha mudada a cada 500 levou 304 ms e 153 MB no GNU diff contra 542 ms e 269 MB no git diff (mediana de 7).
- **file sem sandbox (-S) pra ser mais rápido:** Medido aqui: file em 6.123 arquivos 3,88 contra 3,88 s, e um arquivo por chamada 1,35 contra 1,36 ms (mediana de 7 e de 100); o seccomp do file não custa nada, então fica ligado.
- **LANG=C.UTF-8 nos serviços pra abrir mais rápido:** Medido aqui: ls abrindo com pt_BR.UTF-8 1,75 ms, com C.UTF-8 1,80 ms e com C 1,71 ms (mediana de 500); carregar o locale não pesa. O item do locale C pra ordenar continua valendo.
- **LS_COLORS sem a cor de capability (ca=00):** Medido aqui: o dircolors do coreutils 9.4 já vem com ca=00; ls -l com cor em 1.843 arquivos levou 8,6 ms com e sem a mudança (mediana de 50).
- **clang++ no lugar do g++ pra compilar treino de C++:** Medido aqui: o mesmo programa com bits/stdc++.h levou 1.193 ms no clang++ contra 1.218 ms no g++ (-O0), dentro do ruído. O que ganha é o cabeçalho pré-compilado.
- **-O0 pra compilar mais rápido o treino de C++:** Medido aqui: 1.218 ms com -O0 contra 1.157 ms com -O2 no mesmo programa; quase todo o tempo é ler o cabeçalho, então otimizar não custa nada.
- **pandoc pra gerar o relatório em DOCX:** Medido aqui: Markdown de 22 páginas pra DOCX em 2.383 ms e 198 MB, contra 485 ms do Typst pro PDF; só vale quando o professor pede DOCX.
- **AppCDS (arquivo de classes) nas ferramentas Java pequenas:** Medido aqui no OpenJDK 21: o programa de teste ficou mais lento com o arquivo dinâmico (172 contra 134 ms) e o mvn -v quase igual (241 contra 244 ms); o CDS padrão do JDK já cobre o grosso.
- **PGO do Go nos programas curtos:** Medido aqui no Go 1.24: 449 ms sem PGO contra 462 ms com o perfil (dentro do ruído); o PGO do Go precisa de perfil de programa que roda muito tempo.
- **GOAMD64=v3 nos programas Go:** Medido aqui: 480 contra 468 ms (2,5%, dentro do ruído) e binário do mesmo tamanho.
- **dust no lugar do du:** Medido aqui em /usr: 263 ms contra 464 ms do du, mas com 76 MB de RAM contra 29 MB do gdu, que é quase tão rápido.
- **Neovim no lugar do Vim por velocidade de abrir:** Medido aqui com --clean: 11 contra 12 ms, igual.
- **Mais ou menos threads no Cycles:** Medido aqui: 4 threads (automático) 20.851 ms contra 3 threads 28.755 ms. O padrão já usa todos os núcleos; reservar um núcleo só deixa o render 38% mais lento.
- **Tile menor ou desligado no Cycles na CPU:** Medido aqui: tile 2.048 (padrão) 20.851 ms, tile 64 22.230 ms, sem tile 24.206 ms. O padrão já é o mais rápido.
- **Menos bounces de luz pra prévia no Cycles:** Medido aqui: limitar a 4/2/2 deixou o render 15% mais rápido (5.556 contra 6.539 ms) mas a imagem caiu de 34,9 pra 26,8 dB de PSNR, porque o vidro fica preto; o limiar de ruído dá ganho maior sem estragar.
- **Simplify com subdivisão 1 no render do Cycles:** Medido aqui: 20.645 contra 20.851 ms, só 8% menos RAM (299 contra 324 MB), e a malha perde a suavidade.
- **Amostragem adaptativa no padrão 0,01:** Medido aqui: com 128 amostras 21.569 contra 20.851 ms, e com 512 amostras 21.502 contra 23.402 ms (8%). Só ganha de verdade subindo o limiar.
- **Blender com -noaudio na linha de comando:** Medido aqui: partida em 423 contra 429 ms, dentro do ruído.
- **Salvar o .blend com compressão:** Medido aqui: 15,4 contra 38,3 MB, mas abrir fica 25% mais lento (635 contra 507 ms) e no Btrfs com zstd:1 (item 124) o arquivo sem compressão já ocupa uns 15,9 MB no disco. Só vale pra mandar por pendrive ou nuvem.
- **export-plain-svg no Inkscape pra encolher SVG:** Medido aqui: 268,6 contra 269,0 KB; o que o Inkscape acrescenta é pouco, e o svgo (item 227) é que reduz de verdade.
- **darktable-cli com --library :memory::** Medido aqui: 3.880 contra 3.690 ms, sem ganho; a biblioteca em disco não pesa no export.
- **darktable-cli com --disable-opencl sem GPU:** Medido aqui: 3.627 contra 3.690 ms, dentro do ruído.
- **darktable-cli com --apply-custom-presets false:** Medido aqui: 3.487 contra 3.432 ms, sem diferença.
- **rawtherapee-cli com vários arquivos numa chamada:** Medido aqui: 5 fotos em 11.340 contra 11.776 ms (4%); o RawTherapee já parte rápido.
- **gimp-console no lugar do gimp -i:** Medido aqui: 743 contra 672 ms com as mesmas opções; não ganha nada.
- **Denoise OIDN com poucas amostras no Cycles:** Não deu pra medir: o Blender 4.0 do Ubuntu vem sem OpenImageDenoise e o binário oficial não pôde ser baixado aqui. Fica a conferir no pacote do Void.
- **FluidSynth com synth.cpu-cores pra renderizar mais rápido:** Medido aqui: renderizar 3 min de MIDI com synth.cpu-cores=4 levou 9.427 ms contra 2.524 ms com o padrão (3,7 vezes mais lento), RAM igual.
- **Soundfont SF3 compactado pra poupar memória:** Medido aqui: o SF3 ocupa menos disco (40 MB contra 148 MB do FluidR3 SF2), mas o FluidSynth descompacta tudo ao carregar: 236 MB de RAM e 4.657 ms pra renderizar contra 170 MB e 2.524 ms com o SF2; parado, 242 contra 175 MB.
- **TiMidity++ no lugar do FluidSynth:** Medido aqui: TiMidity++ com o mesmo FluidR3 levou 3.410 ms e 40 MB contra 2.517 ms e 52 MB do FluidSynth com carga dinâmica; mais lento pra economizar só 12 MB.
- **sox rate -q pra reamostrar mais rápido:** Medido aqui: 241 contra 578 ms (2,4 vezes), mas o tom de 23 kHz vaza como alias a -4,1 dB contra -145,7 dB no modo padrão; estraga música.
- **SoX com --multi-threaded:** Medido aqui: com rate no modo padrão foi de 576 ms pra 74.641 ms (130 vezes mais lento); só com rate -v ganhou 24% (619 contra 470 ms). Não vale como padrão.
- **Filtro anlmdn do ffmpeg pra tirar ruído de gravação:** Medido aqui: 7.908 ms em 2 min de fala e o piso de ruído ficou igual (-48,6 dBFS); o noisered do SoX tirou 17,3 dB em 601 ms.
- **loudnorm em duas passadas em gravação de fala:** Medido aqui: 6.535 ms de medida mais 7.121 ms de aplicação (13,7 s) contra 7.026 ms de uma passada, pra chegar a -16,4 contra -16,9 LUFS; como o ganho estourava o pico, o modo linear nem foi usado e virou compressão de novo.
- **LilyPond com -dno-print-pages pra gerar só o MIDI:** Medido aqui: 4.700 contra 5.139 ms (9%); quase todo o tempo é o cálculo da gravura, que roda de qualquer jeito.
- **Tesseract no modo legado (--oem 0):** Medido aqui: com o modelo que ainda traz o legado, 20.967 ms e 89,4% de acerto contra 17.439 ms e 92,5% no LSTM; mais lento e erra mais.
- **Tesseract com --psm 6 pra ganhar tempo:** Medido aqui: 9.798 contra 10.653 ms (8% menos) com o mesmo acerto, mas o modo de bloco único bagunça página de duas colunas e figura; ganho pequeno demais pro risco.
- **Tesseract com -c tessedit_do_invert=0:** Medido aqui: 10.606 contra 10.732 ms, mesmo acerto; não muda nada nesta versão.
- **Digitalizar a 150 dpi pra OCR:** Medido aqui: 6.396 ms contra 8.488 ms a 200 dpi, mas o acerto caiu de 92,7% pra 85,0%; o tempo ganho não paga os erros.
- **ocrmypdf com --output-type pdf no lugar de PDF/A:** Medido aqui: 9.145 contra 9.086 ms e 9,35 MB nos dois; no ocrmypdf 17 a saída PDF/A não custa nada a mais.
- **Ajustar --jobs no ocrmypdf:** Medido aqui: o padrão já usa todos os núcleos (9.086 ms contra 21.231 ms com --jobs 1); não há o que ajustar.
- **ocrmypdf com --pdf-renderer sandwich pra ganhar tempo:** Medido aqui: 7.924 contra 8.157 ms (3% menos, mediana de 5), dentro do ruído. O texto extraído depois saiu com mais acerto (95,2% contra 92,6%), mas isso é de ordem das palavras, não de desempenho.
- **pdfgrep pra procurar em pasta de PDFs:** Medido aqui: 1.706 ms contra 1.924 ms do laço com pdftotext e grep; quase igual, e o rga com cache faz em 79 ms.
- **nuspell no lugar do hunspell pro corretor:** Medido aqui: 11.107 contra 27.851 ms nas sugestões, mas o aspell no modo ultra faz em 755 ms com o mesmo acerto.
- **ssconvert pra exportar planilha em PDF:** Medido aqui: 6.647 ms contra 3.271 ms do soffice; o Gnumeric é mais lento pra PDF.
- **mutool clean -gggz pra encolher PDF:** Medido aqui: PDF de texto do pdfLaTeX subiu de 292 pra 313 KB e o do LibreOffice só caiu 1%; o qpdf com object streams é que reduz.
- **biblatex com backend=bibtex pra acelerar:** Medido aqui: ciclo de 5.801 ms contra 8.521 ms com biber, ainda 8 vezes mais lento que natbib com bibtex (683 ms); o peso está no próprio biblatex.
- **cwebp com -mt:** Medido aqui: foto de 12 MP em WebP q80: 661 contra 618 ms (7%), menos do que o ruído entre fotos diferentes.
- **Escala fast_bilinear no ffmpeg pra prévia:** Medido aqui: reduzir vídeo 720p pra 320 px com x264 ultrafast: 433 contra 397 ms (8%), com imagem pior; o custo está no codificador.
- **perf no lugar do gprof pra programa curto de treino:** Medido aqui: o gprof (-pg) custou 1% (3.055 contra 3.033 ms em 3 milhões) e o perfil com relatório saiu em 191,7 ms; o perf levou 1.266,3 ms (531,4 com --no-bpf-event). O perf não pede recompilar e vê bibliotecas, mas não ganha em tempo.
- **gcovr no lugar de lcov e genhtml:** Medido aqui: relatório HTML de cobertura do yaml-cpp em 3.688,7 ms no gcovr contra 3.719,7 ms no lcov com genhtml; -j4 no gcovr também deu 3.694,6 ms. Sem diferença de tempo.
- **-pipe no g++ pra compilar mais rápido:** Medido aqui: programa de treino em -O0 -g, 385,1 ms com -pipe contra 381,4 ms sem (n=7). O /tmp em RAM já tira o custo dos arquivos temporários.
- **Debug comprimido nos objetos (-gz=zstd) nas builds de C++:** Medido aqui: yaml-cpp -O0 -g, pasta de build 81 contra 120 MB, mas build limpo 22.984 contra 18.261 ms (26% mais lento) e link 512,5 contra 441,2 ms. O -g1 economiza mais disco e ainda acelera.
- **valgrind com --undef-value-errors=no pra ir mais rápido:** Medido aqui: 11.739,1 contra 12.686,5 ms (7%), e deixa de achar uso de memória não iniciada. O ASan é 23 vezes mais rápido.
- **UBSan com -fsanitize-undefined-trap-on-error:** Medido aqui: 198,4 contra 244,8 ms em -O2 e binário de 227 contra 388 KB, mas o programa morre com SIGILL sem dizer arquivo, linha nem qual erro. Pra treino, a mensagem vale mais que os 19%.
- **ASAN_OPTIONS=detect_leaks=0 pra o ASan rodar mais rápido:** Medido aqui: 521,9 contra 501,1 ms, dentro do ruído; a checagem de vazamento só roda no fim do programa.
- **<cstdio> no lugar de <iostream> pra compilar mais rápido:** Medido aqui: hello world compila em 52,9 contra 303,1 ms, mas é 0,25 s por arquivo e muda o jeito de escrever C++ que a escola ensina; o cabeçalho pré-compilado e a libfmt resolvem melhor.
- **pytest com -p no:cacheprovider:** Medido aqui: suíte do click 5.583 contra 5.664 ms (1,4%), dentro do ruído, e perde o --lf e o --ff.
- **pytest com --import-mode=importlib:** Medido aqui: suíte do click ficou mais lenta (6.120 contra 5.664 ms) e quebrou testes que importam pelos caminhos relativos.
- **pytest com --assert=plain:** Medido aqui: suíte do click 5.353 contra 5.664 ms (5,5%) e as mensagens de falha ficam bem piores.
- **pytest-xdist com --dist loadfile em suíte de testes pequenos:** Medido aqui: suíte do packaging foi de 35,4 s com o padrão pra 149 s com loadfile, porque um arquivo concentra quase todos os testes.
- **pytest-testmon pra rodar só os testes afetados:** Medido aqui: no click ele rodou todos os 2.434 testes de novo mesmo sem mudança e ficou em 12,7 s contra 6,5 s da suíte normal, com RSS de 258 contra 151 MB.
- **COVERAGE_CORE=sysmon em suíte dominada pelo pytest:** Medido aqui: click 8.730 contra 8.631 ms e attrs 16,6 contra 16,6 s; o custo está no pytest, não no rastreio.
- **mypy com --sqlite-cache:** Medido aqui: rich com cache quente 217 contra 204 ms, sem diferença.
- **pyright ou basedpyright na linha de comando no lugar do mypy:** Medido aqui: rich sem cache, pyright 10.088 ms e 545 MB, basedpyright 8.288 ms e 585 MB contra mypy 5.374 ms e 283 MB.
- **basedpyright com --threads 4 na linha de comando:** Medido aqui: rich 8.329 contra 8.288 ms, sem ganho de tempo.
- **basedpyright em typeCheckingMode standard ou off pra gastar menos RAM no editor:** Medido aqui: 457 a 465 MB nos três modos e diagnóstico no mesmo tempo; o modo só muda quantos avisos aparecem.
- **pyinstrument ou scalene no lugar do py-spy:** Medido aqui: laço de 2 s foi pra 6.214 ms com pyinstrument e 3.113 ms com scalene só CPU, contra 2.155 ms com py-spy.
- **PIP_DISABLE_PIP_VERSION_CHECK pra acelerar o pip:** Medido aqui: pip list 360 contra 367 ms e pip show 316 contra 314 ms; o pip só checa a versão uma vez por semana.
- **sphinx-build com -j auto:** Medido aqui: documentação de API do rich do zero 7.257 contra 7.449 ms (2,5%); o incremental sem mudança já fica em 621 ms.
- **pdoc no lugar do Sphinx autodoc:** Medido aqui: 57 módulos do rich em 5.547 ms com pdoc contra 7.449 ms do Sphinx do zero, mas o Sphinx incremental fica em 621 ms e o pdoc refaz tudo sempre.
- **Vitest no lugar do Jest só pela velocidade:** Medido aqui: com a configuração padrão o Vitest 5 levou 8.059 ms na suíte de 1.600 testes contra 1.866 ms do Jest com ts-jest e cache. Só passa à frente com isolate: false (928 ms), que já é item próprio.
- **node --watch no lugar do nodemon:** Medido aqui: o vigia do node --watch usou 44 MB contra 61 MB do nodemon, mas reiniciou o servidor em 242 ms contra 60 ms depois de salvar, mediana de 7. Economia pequena de RAM e reinício 4 vezes mais lento.
- **npm ci com --prefer-offline:** Medido aqui: com o cache do npm cheio e lockfile, 8.184 contra 8.223 ms, mediana de 3. O npm ci já usa o cache quando o lockfile tem integridade.
- **build.reportCompressedSize: false no Vite:** Medido aqui: 886 contra 785 ms com a opção ligada, mediana de 7, ou seja, ruído. Com um pacote só, calcular o tamanho em gzip custa quase nada.
- **@vitejs/plugin-react-swc no lugar do plugin-react no Vite 8:** Medido aqui: 937 ms contra 737 a 889 ms do plugin padrão, mediana de 5. No Vite 8 o plugin padrão já transforma com Oxc, então o SWC não ganha nada.
- **build.target esnext no Vite:** Medido aqui: 721 contra 662 ms, mediana de 5. O alvo padrão já é de navegador atual e quase não há o que rebaixar.
- **tsc --incremental no TypeScript 7:** Medido aqui: 571 ms com o .tsbuildinfo quente contra 532 ms sem, e 0,47 s com um arquivo mudado. O compilador nativo já é rápido o bastante pra checagem completa; ficou só pro TypeScript 5.
- **Sourcemap mais barato no build de dev do webpack:** Medido aqui: com swc-loader, source-map 3.249 ms, eval-cheap-module-source-map 3.059 ms e eval 2.999 ms, mediana de 3; no Rspack, 499 contra 471 ms. Diferença de até 8%.
- **vite build --watch no lugar de rodar o build de novo:** Medido aqui: a reconstrução levou 540 ms (526 a 609, n=5) contra 662 a 889 ms do build completo, e o processo fica com 251 MB parado. Menos de 300 ms de ganho, porque o Vite 8 já é rápido no build inteiro.
- **Maven offline (-o) pra acelerar o build:** Medido aqui: clean package 20.605 contra 20.696 ms; com versões fixas o Maven já não vai à rede.
- **Gradle --offline no build do dia a dia:** Medido aqui: build sem mudança 928 contra 932 ms; com dependências fixas e já baixadas não há consulta à rede.
- **configuration-cache.parallel do Gradle:** Medido aqui: 773 contra 753 ms com o configuration cache comum; sem ganho em projeto de 14 módulos.
- **Gradle só no módulo mexido (:modulo:build):** Medido aqui: 1.510 contra 1.735 ms do build inteiro; o Gradle já pula o que está em dia, diferente do Maven.
- **go build -p 2 pra gastar menos RAM com jogo aberto:** Medido aqui: kopia do zero 53.765 contra 43.948 ms (22% mais lento) pra baixar o pico de 486 para 367 MB; com 16 GB não compensa.
- **GOGC=200 no go build:** Medido aqui: kopia do zero 48.167 contra 43.948 ms e pico de 529 contra 486 MB; ficou pior.
- **go test -vet=off pra acelerar os testes:** Medido aqui: 27.442 contra 27.823 ms; o resultado do vet já fica no cache.
- **directoryFilters no gopls pra tirar a pasta de testes:** Medido aqui: 340 e 246 MB contra 272 e 281 MB; dentro do ruído.
- **GOGC=50 no gopls:** Medido aqui: 237 a 242 MB contra 272 a 281 MB parado, mas hover de 1.050 contra 910 ms; 35 MB não pagam.
- **target-dir separado pro rust-analyzer:** Medido aqui: cargo build com o check do r-a rodando junto 860 contra 954 ms (10%) e 138 MB a mais de disco; o cargo 1.97 já não reconstrói tudo quando o RUSTFLAGS do terminal é outro (80 contra 79 ms).
- **Desligar o cachePriming do rust-analyzer pra gastar menos RAM:** Medido aqui: parado fica em 689 a 745 contra 829 a 848 MB, mas a primeira busca de referências leva 2.373 a 2.413 contra 579 a 597 ms e a RAM termina maior (1.024 a 1.080 contra 912 a 929 MB).
- **codegen-units 16 no perfil dev:** Medido aqui no ripgrep: build limpo igual (8.976 contra 8.975 ms) e rebuild mais lento (707 contra 632 ms); o rg de debug ficou igual (29 contra 30 ms).
- **opt-level 1 no perfil dev inteiro:** Medido aqui no ripgrep: o rg de debug ficou 2,7 vezes mais rápido (11 contra 30 ms), mas o build limpo foi de 8.975 para 25.203 ms e o rebuild de 632 para 863 ms; o item existente de dependências otimizadas no perfil dev cobre o caso sem pesar no seu código.
- **engine="pyarrow" no pd.read_csv:** Medido aqui com pandas 3.1: 1.267 ms e 544 MB contra 961 ms e 453 MB do motor C padrão no CSV de 2 milhões de linhas, mediana de 3; com dtype_backend="pyarrow" ficou em 1.195 ms. O motor C do pandas 3 já é rápido e o pyarrow ainda paga a própria importação.
- **scipy.fft no lugar do np.fft:** Medido aqui: rfft de 4 milhões de amostras em 151 ms no scipy.fft contra 107 ms no np.fft, e 113 ms com workers=-1, mediana de 3. O ganho de verdade está em usar rfft e next_fast_len, que já é item.
- **Feather como formato intermediário dos DataFrames:** Medido aqui: ler o Feather de 2 milhões de linhas levou 135 ms contra 77 ms do Parquet, e o arquivo ficou com 69,3 contra 22,2 MB, mediana de 5. Parquet ganha nos dois.
- **pickle como cache de DataFrame:** Medido aqui: grava rápido (119 contra 388 ms do Parquet), mas lê em 87 contra 77 ms e ocupa 166,0 contra 22,2 MB, além de não ser seguro abrir pickle de terceiros e quebrar entre versões do pandas.
- **saveRDS como cache de tabela no R:** Medido aqui: saveRDS de 2 milhões de linhas levou 4.946 ms e o readRDS 532 ms, contra 422 ms do fwrite e 176 ms do fread. Só ganha em tamanho (23,8 MB), e para isso Parquet também serve.
- **Usar Figure e FigureCanvasAgg sem pyplot pra abrir mais rápido:** Medido aqui: importar o pyplot com backend Agg levou 547 ms contra 535 ms importando só Figure e FigureCanvasAgg, mediana de 7. Diferença dentro do ruído.
- **Pré-gerar o cache de fontes do matplotlib:** Medido aqui: com o cache vazio o primeiro gráfico levou 1.397 contra 565 ms, mas isso só acontece uma vez por versão do matplotlib; não justifica mexer no empacotamento.
- **Tirar bbox_inches="tight" do savefig:** Medido aqui: 79,9 contra 68,6 ms por gráfico simples, mediana de 7. A diferença de 16% some no meio do script e o corte das margens vale mais no relatório; layout constrained foi o mais lento (108 ms).
- **groupby com sort=False no pandas:** Medido aqui: 49,6 contra 51,8 ms em 2 milhões de linhas com 50 grupos, mediana de 5. Ganho de 4%, nada a fazer.
- **np.random.default_rng no lugar das funções antigas do np.random por velocidade:** Medido aqui: 10 milhões de normais em 113 contra 143 ms, mediana de 3. Ganho pequeno; vale usar default_rng por qualidade do gerador, não por tempo.
- **format= explícito no pd.to_datetime:** Medido aqui: 360 contra 443 ms em 2 milhões de datas ISO, mediana de 3. O pandas 3 já deduz o formato pela primeira linha; o ganho de 19% não justifica item próprio.
- **solve_ivp no lugar do odeint pra simular circuito:** Medido aqui no RLC com 2.000 pontos: solve_ivp RK45 levou 6,4 ms e LSODA 4,9 ms contra 1,2 ms do odeint, mediana de 3 a 5. A interface nova é mais cômoda, mas mais lenta; não vale trocar por desempenho.
- **fsync=off no PostgreSQL de teste:** Medido aqui: 8.207 contra 7.923 transações por segundo do synchronous_commit=off com 4 clientes (4%); ganha 26% só com 1 cliente e corrompe o banco numa queda de energia.
- **Socket Unix no lugar de TCP pro PostgreSQL:** Medido aqui: 45.738 contra 41.904 consultas por segundo com 1 cliente (9%), dentro do ruído desta máquina.
- **work_mem maior pra ordenar no PostgreSQL:** Medido aqui: ordenar 1 milhão de linhas levou 1.460 ms com 128MB contra 691 ms com o padrão de 4MB; o padrão saiu mais rápido aqui.
- **maintenance_work_mem maior pra criar índice:** Medido aqui: 1.511 ms com 512MB contra 1.361 ms com 64MB num índice de 1 milhão de linhas; sem ganho.
- **wal_level=minimal pra carga em lote:** Medido aqui: COPY de 1 milhão de linhas em 321 contra 374 ms (14%), e desliga réplica e backup contínuo; UNLOGGED faz mais com menos efeito colateral.
- **pg_dump em diretório com -j4:** Medido aqui: 644 ms contra 526 ms do -Fc com zstd numa base de 1 milhão de linhas; paralelo só compensa em base com várias tabelas grandes.
- **Valkey no lugar do Redis pra ganhar RAM:** Medido aqui: 12,8 contra 12,7 MB parado e 52,2 contra 52,1 MB com 200 mil chaves; mesma RAM e mesmo tempo de carga.
- **activedefrag ou MEMORY PURGE no Valkey depois de apagar muito:** Medido aqui: activedefrag não liga no pacote, que usa o jemalloc do sistema; MEMORY PURGE baixou o RSS de 112,1 para 110,1 MB depois de apagar 80% das chaves.
- **Caddy pra servir estático em casa:** Medido aqui: 40.340 requisições por segundo com 46 MB de RSS contra 107.083 e 3 MB do lighttpd; só vale pelo HTTPS automático.
- **GOMEMLIMIT ou GOGC=50 no Caddy:** Medido aqui: GOMEMLIMIT=24MiB não baixou o RSS (48,3 contra 47,6 MB) e derrubou a vazão com gzip de 756 para 467 por segundo; GOGC=50 baixou só 12% (41,9 MB).
- **dufs pra servir arquivo na rede de casa:** Medido aqui: 766 requisições por segundo no index.html, quase o mesmo que o python http.server (622) e muito abaixo do lighttpd; serve pela interface de upload, não pela velocidade.
- **sendfile e open_file_cache no nginx de casa:** Medido aqui: arquivo de 20 MB a 188 com sendfile contra 234 sem e 217 com open_file_cache por segundo; tudo dentro do ruído desta máquina, sem ganho claro.
- **LightGBM no lugar do XGBoost (ou o contrário):** Medido aqui: 100 mil linhas, 200 árvores: com 4 threads LightGBM 1.759 ms contra XGBoost 1.564 ms; com 1 thread 2.962 contra 2.873 ms; acerto de 97,0% e 97,7%. Diferença abaixo de 15% e trocando de lado; vale usar o que o projeto já usa.
- **int8 dinâmico em rede convolucional:** Medido aqui: a CNN pequena passada por quantize_dynamic ficou 6 vezes mais lenta, 5,203 contra 0,827 ms com 1 thread e 33,7 contra 3,5 ms em lote de 16, porque as convoluções viram ConvInteger. Só vale em MLP e camadas lineares.
- **OpenVINO no lugar do onnxruntime pra modelo pequeno:** Medido aqui: CNN 0,489 contra 0,288 ms, MLP em lote de 64 1,758 contra 1,182 ms, partida 353 contra 265 ms e 144 contra 85 MB, e 185 MB no disco; ainda tenta mandar telemetria na primeira execução.
- **Salvar o modelo ONNX já otimizado pra abrir mais rápido:** Medido aqui: criar a sessão do MLP 36,0 contra 37,3 ms, da CNN 3,9 contra 2,7 ms e do int8 11,6 contra 7,8 ms. Poucos milissegundos, e o arquivo salvo fica preso ao processador onde foi gerado.
- **Uma thread só no onnxruntime pra toda previsão de uma entrada:** Medido aqui: no MLP 1 thread deu 0,507 contra 0,620 ms com 4, mas na CNN 1 thread deu 0,827 contra 0,288 ms com 4. Depende do modelo; o que vale sempre é desligar o spin nas tarefas espaçadas.
- **assume_finite no scikit-learn pra acelerar previsão:** Medido aqui: 2.000 previsões de uma linha numa regressão logística, 159 contra 154 ms (3%). O custo está no resto da validação; converter pra ONNX resolve de verdade.
- **PCA com svd_solver randomized forçado:** Medido aqui: matriz de 20 mil por 1.000, 50 componentes: randomized 666 ms, padrão auto 397 ms e full 2.136 ms. O padrão já escolhe bem e forçar randomized piorou.
- **JAX com jit pra rodar modelo pronto:** Medido aqui: MLP com uma entrada 0,803 ms no JAX com jit contra 0,507 ms no onnxruntime, e em lote de 64 3,256 contra 1,182 ms; a partida leva 954 contra 265 ms. O jit ajudou contra o JAX sem jit numa entrada (1,870 ms), mas não chega no onnxruntime.
- **fsmonitor do git com watchman no git status:** Medido aqui: o fsmonitor embutido não existe no Linux no git 2.43 (fsmonitor--daemon not supported on this platform), e pelo gancho do watchman 4.9 o git status em 15 mil arquivos levou 38,1 ms contra 11,1 ms só com untrackedCache (mediana de 9); ficou mais lento.
- **diff.algorithm=histogram como padrão do git:** Medido aqui: diff de 220 mil linhas em 466 contra 459 ms do myers (mediana de 5) e log -p de 3.000 commits em 924 contra 1.017 ms (9%); no arquivo com funções reordenadas foi 79 contra 138 ms, mas o diff saiu com 329.631 linhas contra 107.430 do myers. Ganho de tempo só em caso raro e com saída pior.
- **exiftool com -fast2 pra ler pasta de fotos:** Medido aqui: 150 contra 148 ms em 30 fotos locais (mediana de 5); só ajuda em leitura por rede ou de arquivo muito grande.
- **jpegtran -optimize -progressive nas fotos do acervo:** Medido aqui: 30 fotos de câmera ficaram 11% menores (153,8 para 136,9 MB) sem perda, mas cada foto passou a levar 243 ms pra decodificar contra 87,5 ms (mediana de 5), e o JPEG XL sem perda (item já na lista) dá mais redução e volta ao JPEG idêntico. O mozjpeg sem perda deu 12,3% levando 36,7 s.
- **cjxl com esforço menor (-e 3 ou -e 5) pra JPEG XL com perda:** Medido aqui: em 9 fotos, -e 5 levou 1.633 contra 1.951 ms do padrão -e 7 (16%) e -e 3 levou 942 ms, mas com arquivo 10% maior e SSIM pior (0,7815 contra 0,7932); mediana de 3. Pouco ganho ou perda de qualidade.
- **x264 veryfast no lugar do medium pra exportar vídeo:** Medido aqui: 20 s de 1080p em crf 23 levaram 5,6 contra 10,8 s, com 11,7 contra 13,6 MB, mas SSIM 0,9929 contra 0,9943 (1 rodada); mais rápido porque perde detalhe, sem ganho limpo. Pra gravar, o item de x264 superfast continua valendo.
- **x265 no lugar do x264 pra exportar no processador:** Medido aqui: 6 s de 1080p, x265 medium crf 28 deu 2,87 MB em 5,7 s contra 4,08 MB em 3,2 s do x264 medium crf 23, mas com SSIM 0,9906 contra 0,9943 (1 rodada); arquivo menor por qualidade menor e 1,8 vezes mais tempo.
- **ffmpeg com -threads acima do número de núcleos:** Medido aqui: x264 medium em 6 s de 1080p levou 3.061 ms com -threads 8 contra 3.201 ms no automático (4%, mediana de 3) e usou 657 contra 609 MB de RAM.
- **Copiar o áudio (-c:a copy) ao recodificar o vídeo pra ganhar tempo:** Medido aqui: 4.747 contra 4.745 ms com AAC (mediana de 3); o áudio custa quase nada perto do vídeo. Continua certo por não perder qualidade, mas não acelera.
- **Índice de bitmap no repositório local de origem pra clonar mais rápido:** Medido aqui: clone por file:// de 25 mil commits em 6.792 contra 7.743 ms (12%, mediana de 3); o pico de RAM do servidor caiu de 278 para 130 MB, mas o tempo do cliente quase não muda. Servidor git de casa (Gitea, Forgejo) já faz isso sozinho.
- **git worktree no lugar de um segundo clone local:** Medido aqui: worktree add em 1.427 ms contra 1.400 ms do clone pelo caminho (mediana de 5), e o clone pelo caminho já compartilha os objetos por hardlink; sem ganho de tempo nem de disco que justifique, fica só a conveniência.
- **core.splitIndex nos repositórios grandes:** Medido aqui: add, commit e reset em 15 mil arquivos levaram 179 contra 188 ms (5%, mediana de 7).
- **pack.compression=1 pra acelerar o gc:** Medido aqui: repack completo de 25 mil commits em 7.171 contra 7.721 ms (7%, mediana de 3), com pack de 42 contra 41 MB.
- **Ignorar pasta de build no .gitignore pra acelerar o git status:** Medido aqui: com 20 mil arquivos soltos em build/, git status levou 11,9 ms e com a pasta ignorada 17,0 ms (mediana de 7); o git não desce na pasta não rastreada no modo normal. Ignorar continua certo pra não poluir o status, mas não acelera.
- **dtostrf no lugar do printf com float no AVR:** Medido aqui: 4.882 contra 4.910 bytes de flash (0,6%), porque a conversão de float continua ligada; o ganho de verdade vem de tirar o float (ponto fixo).
- **LTO num firmware AVR de um arquivo só:** Medido aqui: 4.910 bytes com e sem -flto; só ajuda com vários arquivos, e o Arduino já liga sozinho.
- **-O2 no lugar de -Os no firmware AVR:** Medido aqui: 5.008 contra 4.910 bytes (2% maior) sem ganho de tempo que valha num firmware que espera a serial.
- **--max-allocs-per-node alto no sdcc:** Medido aqui no STM8: 830 contra 854 bytes (2,8% menor) com compilação 5,4 vezes mais lenta (1,41 contra 0,26 s); --opt-code-size deu só 848 bytes.
- **.options interp no ngspice:** Medido aqui: 662 contra 715 ms e 32,5 contra 32,9 MB; quando o passo já é parecido com o tstep não muda nada, o que ajuda é o .save.
- **const() nas constantes do MicroPython:** Medido aqui no port unix: 6.642 contra 7.320 us (9%); bom hábito, mas ganho pequeno perto de viper e .mpy.
- **--ieee-asserts=disable no GHDL:** Medido aqui: 2.136 contra 2.232 ms (4%), dentro do ruído; o ganho é trocar mcode por LLVM.
- **octave-cli no lugar de octave --no-gui:** Medido aqui: 68 contra 77 ms na partida e mesma RAM (42 MB); já coberto pelo item do -W e --norc.
- **WINEDEBUG=-all pra abrir jogo mais rápido:** Medido aqui: wine cmd /c exit levou 181 ms com o log padrão contra 183 ms com -all (mediana de 7). Num reg query recursivo de 1.266 ms caiu pra 1.115 ms (12%). Só ajuda programa que enche o log de fixme; não muda a abertura.
- **mscoree e mshtml desligados ao criar o prefixo:** Medido aqui: wineboot -i em 9.571 ms e 690 MB sem override contra 10.073 ms e 690 MB com; sem wine-mono e wine-gecko instalados o Wine já pula os dois. Com o mono instalado mudaria, mas aí quebra jogo que precisa de .NET.
- **winemenubuilder desligado pra criar prefixo mais rápido:** Medido aqui: 8.624 contra 9.571 ms (10%, dentro da variação de 3 rodadas) e o mesmo tamanho. Serve pra não encher o menu de atalhos, não pra velocidade.
- **gambatte no lugar do mGBA pro Game Boy:** Medido aqui: em tempo real, 1,73 contra 1,87 s de CPU em 15 s (7%) e a mesma RAM. Sem limite de quadros o gambatte foi 23% mais rápido, mas a 60 quadros a diferença some.
- **mgba-sdl sozinho no lugar do RetroArch pra gastar menos RAM:** Medido aqui: 151 MB de RSS nos dois. E o mgba-sdl, com o áudio dummy da máquina sem som, girou a 339% de CPU contra 18% do RetroArch.
- **Cache de informações dos núcleos do RetroArch:** Medido aqui: abertura em 129 ms com core_info_cache_enable contra 133 ms sem (3%), com 250 arquivos .info.
- **video_threaded no RetroArch pra aliviar a CPU:** Medido aqui: 3,77 contra 3,73 s de CPU em 15 s com snes9x em tempo real; igual.
- **Reamostrador do RetroArch na qualidade máxima:** Medido aqui: 4,44 s de CPU em 15 s na qualidade 5 contra 3,79 s no padrão e 3,73 s na mínima. A máxima custa 17% e a mínima não ganha nada sobre o padrão; a regra de não subir já está no item do reamostrador do PipeWire.
- **Desligar os dispositivos de som que o jogo DOS não usa:** Medido aqui: DOSBox com programa animado, 1,90 contra 1,93 s de CPU em 10 s (2%) sem Sound Blaster, speaker, Tandy e Disney.
- **Hash maior no Stockfish pra analisar mais rápido:** Medido aqui: bench com 4 threads até profundidade 18 levou 6.541 ms com 16 MB, 7.001 ms com 64 MB e 6.746 ms com 256 MB. Em busca curta não muda; em análise longa de uma posição só pode ajudar, mas isso não foi medido.
- **gamemode junto com o nula-gamer:** Medido aqui: o gamemoded parado usa 2,6 MB de RSS e o gamemoderun soma uns 19 ms na abertura. É barato, mas repete o que o nula-gamer já faz.
- **Hunk de 2048 bytes no CHD de DVD:** Medido aqui: 80,8 contra 82,2 MB (1,7% menor) e extrair ficou 10% mais lento (4,0 contra 3,6 s).
- **Chromium com --renderer-process-limit pra poupar RAM:** Medido aqui: 10 abas em 10 sites, limite de 4 processos deu 1.226 a 1.267 MB contra 1.313 a 1.328 MB (6% menos), juntando sites diferentes no mesmo processo; não paga a perda de isolamento.
- **Chromium em modo de aparelho fraco (--enable-low-end-device-mode):** Medido aqui: 14% menos PSS (1.118 a 1.135 contra 1.313 a 1.328 MB), mas o teste de JavaScript ficou 46% mais lento (4.687 contra 3.211 ms); com 16 GB não compensa.
- **Chromium com V8 em lite mode (--js-flags=--lite-mode):** Medido aqui: 9% menos PSS (1.197 a 1.210 MB) e JavaScript 65% mais lento (5.284 contra 3.211 ms); junto com o modo de aparelho fraco não ganhou mais nada.
- **WebKitGTK (Epiphany, luakit) como navegador leve:** Medido aqui: as mesmas 10 abas no WebKitGTK 2.52 ocuparam 2.153 a 2.185 MB contra 1.834 a 1.895 MB do motor Chromium no mesmo Xvfb, uns 16% a mais.
- **Back-forward cache desligado no Chromium:** Medido aqui: uma aba navegando por 5 páginas ficou em 431 a 452 MB com o padrão e 434 a 455 MB com --disable-features=BackForwardCache; sem diferença.
- **--single-process nos apps com QtWebEngine:** Medido aqui: janela com uma página caiu de 408 a 410 MB pra 378 a 401 MB (uns 4%), num modo que o Chromium não suporta e que derruba tudo junto se a página travar.
- **escape-time 0 no tmux:** Medido aqui: o ESC chega em 501 ms com escape-time 500 contra 10,7 ms com 10 e 6,9 ms com 0, mas o tmux 3.5 do Void já usa 10 ms como padrão.
- **most no lugar do less:** Medido aqui: abrir log de 90 MB deu 4,3 ms no most contra 5,1 ms no less e 9,7 contra 9,6 MB (empate).
- **ss no lugar de netstat e lsof:** Medido aqui: com 3 mil sockets, ss -tlnp 18,0 ms, netstat 24,2 ms e lsof 42,1 ms; poucos milissegundos num comando que se roda de vez em quando.
- **hist_ignore_dups no lugar de hist_ignore_all_dups no zsh:** Medido aqui: 50 mil linhas e 300 comandos novos deram 30,3 ms com all_dups contra 33,3 ms; a opção não custa nada.
- **vcs_info só com git no zsh:** Medido aqui: 3,2 contra 2,2 ms por prompt fora de repositório (50 prompts em 158,6 contra 112,0 ms); 1 ms não vale um item próprio.
- **Opções do fzf pra filtrar mais rápido (--algo=v1, --no-sort, --exact):** Medido aqui: filtrar 1 milhão de caminhos deu 202 a 214 ms com qualquer opção contra 207 ms do padrão.
- **status.showUntrackedFiles=no no repositório de dotfiles:** Medido aqui: git status com 40 mil arquivos fora do repositório levou 8,6 contra 3,9 ms; o git já não desce nas pastas não rastreadas, o ganho real é só tirar a lista da tela.
- **Samba sem impressoras (load printers = no, disable spoolss):** Medido aqui: sem CUPS instalado o smbd ficou igual, 17,5 MB de PSS e pronto em 70 contra 75 ms.
- **use sendfile = yes no Samba:** Medido aqui: get de 256 MB pelo veth em 293 e 297 ms contra 283 e 333 ms do padrão, dentro do ruído; num gigabit o cabo limita antes da CPU.
- **min receivefile size no Samba:** Medido aqui: put de 256 MB em 278 e 316 ms contra 295 e 332 ms do padrão, cerca de 5%.
- **Samba com store dos attributes = no:** Medido aqui: criar 300 arquivos numa pasta de 30.000 em 138 contra 143 e 147 ms só com case sensitive, cerca de 4%.
- **Trocar Samba por HTTP ou rsync pra arquivo grande:** Medido aqui: 256 MB a 400 Mbit/s e 7 ms de RTT em 359 Mbit/s no smbclient, 353 no rsync e 365 no curl; sem diferença.
- **python -m http.server com --protocol HTTP/1.1:** Medido aqui: wget -r da pasta de 2.008 arquivos em 30.323 contra 29.189 ms em HTTP/1.0, sem ganho.
- **tar com zstd -1 pela Wi-Fi pra pasta de fotos:** Medido aqui: 1.715 contra 1.796 ms do tar puro com dados incompressíveis a 100 Mbit/s, cerca de 5%.
- **Avahi desligado pra poupar RAM:** Medido aqui: avahi-daemon sem D-Bus com 1,0 MB de PSS e 3,7 MB de RSS; pouco pra valer perder a descoberta de impressora e de aparelhos.
- **rpcbind desligado:** Medido aqui: 1,2 MB de PSS e 4,0 MB de RSS parado; ganho pequeno demais.
- **arp-scan no lugar do nmap -sn pra achar aparelho:** Medido aqui: 1.857 contra 1.893 ms numa /24 com as opções padrão; só com -r 1 caiu pra 1.092 ms, com menos repetição e risco de não ver aparelho dormindo.
- **ss no lugar do netstat:** Medido aqui: com 10 mil sockets, ss -tan em 23,2 contra 27,8 ms e com -p 66,4 contra 68,7 ms; diferença pequena no uso de casa.
- **tcp_rmem máximo de 32 MB pra download de longe:** Medido aqui: 400 Mbit/s com 80 ms de RTT deram 376 contra 365 Mbit/s do padrão de 6 MB, cerca de 3%.
- **Jumbo frame (MTU 9000) no cabo entre os PCs:** Medido aqui: no veth 15,2 contra 14,0 Gbit/s (9%), com a CPU saturada nos dois; num gigabit real o cabo limita bem antes.
- **Desligar o conntrack pro tráfego da rede de casa:** Medido aqui: com firewall nft e conntrack no receptor, 15,0 contra 14,4 Gbit/s sem firewall, dentro do ruído.
- **dhcp-authoritative no dnsmasq:** Medido aqui: aparelho pedindo IP de outra rede pegou endereço em 109 contra 116 ms do padrão com o udhcpc, sem diferença.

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
- 404 em diante: VMs com qemu-img e fio em imagens qcow2, ffmpeg com x264, VP8 e VP9, kopia, restic, borg e rustic em 906 MB de /usr, Btrfs e dd em loop sobre a RAM (mostra custo de CPU, não o limite do NVMe), SQLite com 2 a 5 milhões de linhas; mediana de 3 a 30 rodadas.
- 506 em diante: scrcpy decodificando H.264, H.265 e AV1 em software, PrusaSlicer e Cura fatiando peças reais, kicad-cli, uutils contra GNU num CSV de 127 MB com a saída num pipe (o GNU e o uutils pulam trabalho quando a saída é /dev/null); itens de kernel e Mesa vêm das fontes, medidos em outro hardware.
- 601 em diante: Blender, Inkscape, darktable, RawTherapee, GIMP, Krita e Godot em linha de comando; LilyPond, MuseScore, FluidSynth, SoX e ffmpeg; Tesseract, ocrmypdf, PyMuPDF, biber, aspell e hunspell; sway sem tela pra lançadores, papel de parede, grim e área de transferência; ngspice, Go, Java e ffmpeg. Itens de jogo (NTSYNC, lsfg-vk, cache do Mesa) vêm das fontes.
- 701 em diante: GCC, clang, clangd, sanitizers, heaptrack, perf; mypy, pytest, coverage, memray, uv; Vite, Rspack, esbuild, tsc, pnpm; Gradle, Maven, jlink, go test, golangci-lint, cargo. Projetos de verdade (yaml-cpp, rich, apps React de teste) medidos aqui.
- 801 em diante: pandas, numpy, scipy, R, Octave e Miller com dados sintéticos; PostgreSQL, Valkey, nginx, lighttpd, Caddy e mosquitto só em localhost; scikit-learn, LightGBM, onnxruntime e faiss na CPU; git com repositórios gerados, exiv2, ImageMagick, vips, SVT-AV1 e ffmpeg com fotos e vídeo de teste. A máquina estava carregada por outras medições em parte do tempo, então os números são medianas intercaladas.
- 901 em diante: simavr, MicroPython, sigrok, ghdl, yosys e pyserial numa pty; Wine 64 bits, chdman, DOSBox, RetroArch e Stockfish; bash, zsh, fish e o motor Chromium pelo QtWebEngine (Firefox e Chromium não instalaram aqui); rede entre namespaces com um emulador de Wi-Fi feito pra isso, porque o kernel da nuvem não tem netem. Wi-Fi de verdade, adb com aparelho e PlatformIO ficaram sem medida.
- 586 em diante (escola): relatório de 22 páginas compilado em Typst, pdflatex e lualatex, Verilog no Icarus e no Verilator, SymPy contra SymEngine, OpenBLAS com 1 e 4 threads, matplotlib, gnuplot, Octave e Jupyter, todos com mediana de 3 a 5 e a RAM de pico.
- Exec: 1.000 execuções de um hello world, mediana de 5 rodadas; RAM parada lida no /proc enquanto o processo dorme.
