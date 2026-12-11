# NulaOS: 100 melhorias da passagem pro Rust customizado

Ranking de 11/12/2026. Cada item tem componente, ganho com número e fonte, esforço e risco. "Medido aqui" = máquina de nuvem (4 núcleos Xeon 2,1 GHz, sem GPU, rustc 1.97); no Ryzen 5 4600G os números mudam.

Os itens de ganho pequeno, só de conforto ou sem número forte ficam na seção "Ganhos pequenos".

## Já feito (base, não conta na lista)

- 16 ferramentas do xbps em Rust (teste ponta a ponta 35/35)
- uutils: sort 1,68x mais rápido que o GNU, base64 1,25x, wc e sha256 empate
- zlib-rs: compressão ~2x mais rápida que a zlib do sistema
- sudo-rs empacotado
- PGO 1,18x e BOLT até 1,12x no sort

## Ranking

### 1. Trocar o ruzstd pelo zstd rápido no xbps
**Área:** desempenho · **Componente:** xbps-install, xbps-query, xbps-rindex · **Esforço:** baixo · **Risco:** baixo

O xbps em Rust lê repodata e pacotes com o ruzstd, que é lento. Trocar pelo crate zstd (C) já, e depois pelo zstd em Rust da Trifecta quando sair do pré-lançamento.

**Ganho:** Descompressão 2,5x mais rápida: 60 MB em 84 ms (zstd C) contra 211 ms (ruzstd). O zstd em Rust da Trifecta fica uns 3% atrás do C.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97); [Trifecta: zstd em Rust](https://trifectatech.org/blog/announcing-zstandard-in-rust/)

**Nota:** É o maior ganho barato da lista: toda instalação e todo `xbps-install -S` passam por aqui.

### 2. mimalloc como alocador das ferramentas de rajada
**Área:** desempenho · **Componente:** xbps, uutils (sort), nula-build, compilador · **Esforço:** baixo · **Risco:** médio

Ligar o mimalloc como #[global_allocator] pelo perfil Nula nos programas que alocam muito e terminam logo.

**Ganho:** Teste de alocação: 513→328 ms com 1 thread (1,56x) e 544→358 ms com 4 threads (1,52x). Custo: pico de RAM 23→70 MB com 4 threads.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97)

**Nota:** Não usar em daemon que fica ligado o dia todo: com devolução imediata de memória (MIMALLOC_PURGE_DELAY=0) a RAM volta a 32 MB, mas o ganho some (621 ms).

### 3. Ficar na glibc: nunca usar o malloc do musl
**Área:** desempenho · **Componente:** base do sistema (variante do Void) · **Esforço:** baixo · **Risco:** baixo

O Void tem variante musl. Pro Nula, base glibc; se um dia for musl, mimalloc obrigatório.

**Ganho:** O mesmo programa no musl foi 2,2x mais lento com 1 thread (1112 ms) e 13,4x mais lento com 4 threads (7310 ms contra 544 ms).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97); [Engineered: musl allocator e desempenho](https://engineered.at/articles/default-musl-allocator-considered-harmful-to-performance)

**Nota:** É uma decisão, não código. Mas evita o pior tombo de desempenho da lista inteira.

### 4. build-std + panic immediate-abort nos binários frios
**Área:** memória · **Componente:** ferramentas pequenas e raramente quentes · **Esforço:** médio · **Risco:** médio

Recompilar a std junto com o programa (nightly), com panic que aborta direto e opt-level s.

**Ganho:** fd 10.2: 3,98 MB → 2,51 MB (−37%), mesma velocidade (22 ms nos dois).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97)

**Nota:** Precisa de rustc nightly. Panic vira abort sem mensagem, então só serve pra ferramenta já estável.

### 5. scx_lavd: escalonador de jogo em Rust + BPF
**Área:** jogo · **Componente:** kernel (sched_ext) + serviço runit · **Esforço:** baixo · **Risco:** médio

Escalonador do Steam Deck (Igalia/Valve), carregado em tempo de execução pelo sched_ext.

**Ganho:** Tomb Raider no Steam Deck: 896 J → 753 J (−16% de energia, 12,7 W → 10,7 W). FPS médio e 1% low iguais ou melhores que o EEVDF.

**Fonte:** [LPC 2024, slides do scx_lavd](https://lpc.events/event/18/contributions/1713/attachments/1425/3058/scx_lavd-lpc-mc-24.pdf); [Phoronix](https://phoronix.com/news/LAVD-Scheduler-Linux-Gaming)

**Nota:** Precisa de kernel 6.12+ com sched_ext. Os números são de um portátil; no 4600G + RX 580 tem que medir.

### 6. Busca paralela no lugar de grep -r e find
**Área:** desempenho · **Componente:** scripts do sistema, terminal · **Esforço:** baixo · **Risco:** baixo

ripgrep e fd como padrão no Nula (e nos scripts do nula-*).

**Ganho:** rg 5,3x mais rápido que grep -r (565→107 ms) e fd 2,7x mais rápido que find (67→25 ms), em 31 mil arquivos (478 MB).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97)

**Nota:** Com 1 thread o fd empata com o find: o ganho é o paralelismo. No 4600G (12 threads) deve ser maior, mas não medi.

### 7. LACT pra RX 580: undervolt, limite de potência e ventoinha
**Área:** jogo · **Componente:** lactd (daemon em Rust) · **Esforço:** baixo · **Risco:** médio

Daemon que controla a GPU AMD sem sessão gráfica. Desde a 0.8.1 edita a curva V/F do Polaris.

**Ganho:** Sem número público confiável pra RX 580. Ganho vem de menos watts e menos calor com o mesmo FPS; medir no sensor do amdgpu.

**Fonte:** [LACT no GitHub](https://github.com/ilya-zlobintsev/LACT); [GamingOnLinux: suporte a Polaris](https://www.gamingonlinux.com/2025/08/linux-gpu-configuration-and-monitoring-tool-lact-gets-expanded-support-for-older-amd-gpus)

**Nota:** Undervolt demais trava jogo. Começar com passos pequenos.

### 8. nula-gamer: um daemon só pra modo jogo
**Área:** jogo · **Componente:** novo serviço Nula · **Esforço:** médio · **Risco:** baixo

Contrapartida concreta: daemon em Rust que detecta jogo (Steam, gamescope) e troca escalonador (lavd), perfil do LACT, governor e prioridades. Substitui gamemode (C) + ananicy.

**Ganho:** Os números vêm dos itens do lavd e do LACT. O ganho próprio é trocar tudo de uma vez e voltar pro modo econômico quando o jogo fecha.

**Fonte:** sem fonte própria: integração dos itens acima

**Nota:** Já existe a tarefa Perfil gamer e econômico. Este item é o desenho dela em Rust.

### 9. PGO + BOLT em massa nos pacotes quentes
**Área:** compilador · **Componente:** xbps, uutils, zlib-rs, compositor · **Esforço:** médio · **Risco:** baixo

O motor (nula-build) já existe. Falta escrever carga de treino pros ~15 pacotes que mais rodam.

**Ganho:** Já medido no sort: 1,02x a 1,18x com PGO, até 1,12x somando BOLT. Ganho varia por pacote.

**Fonte:** medição anterior (perfil/bench)

**Nota:** Expansão do que já foi feito, não novidade. Carga de treino ruim pode deixar mais lento: medir cada pacote.

### 10. opt-level s nos binários frios
**Área:** memória · **Componente:** tudo que não é caminho quente · **Esforço:** baixo · **Risco:** baixo

Perfil 'frio' no rustc estável: otimiza tamanho em vez de velocidade.

**Ganho:** fd: 3,70 → 2,87 MB (−22%), mesma velocidade. Em código pesado de CPU custa 13% (350→396 ms).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97)

**Nota:** Por isso só em binário frio. Funciona no rustc estável, sem nightly.

### 11. std do Rust compartilhada (.so)
**Área:** memória · **Componente:** todos os binários Rust do sistema · **Esforço:** alto · **Risco:** alto

Compilar com prefer-dynamic: a std vira uma libstd.so só, em vez de uma cópia em cada binário.

**Ganho:** Binário de teste: 359 KB → 13 KB. A libstd.so tem 1,18 MB uma vez só, então compensa a partir de 4 binários. Com 100 binários, ~33 MB a menos no disco, e as páginas da std ficam compartilhadas na RAM.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97)

**Nota:** Perde a LTO com a std, e a ABI do Rust muda a cada versão: todo update do rustc reconstrói o sistema. O Nula controla a toolchain, então dá, mas é trabalho.

### 12. libbz2 em Rust (libbz2-rs)
**Área:** desempenho · **Componente:** libbz2.so (tar, python, etc.) · **Esforço:** baixo · **Risco:** baixo

Mesmo esquema da zlib-rs: cdylib com a ABI da libbz2.

**Ganho:** Compressão 9,7% a 14,9% menos ciclos, descompressão 4,5% a 10% menos ciclos que o C.

**Fonte:** [Trifecta: bzip2 em Rust](https://trifectatech.org/blog/bzip2-crate-switches-from-c-to-rust/)

**Nota:** Ganho pequeno, mas é de graça e reaproveita o que já foi feito com a zlib-rs.

### 13. rustls no lugar do OpenSSL nas ferramentas do sistema
**Área:** segurança · **Componente:** xbps-fetch, curl (backend rustls) · **Esforço:** médio · **Risco:** médio

TLS em Rust pras ferramentas que baixam coisa da internet.

**Ganho:** Memória por sessão TLS: 27 KB contra 59 KB (−54%). Handshake no servidor com latência ~2x menor.

**Fonte:** [jbp.io: memória rustls x OpenSSL (2019)](https://jbp.io/2019/07/02/rustls-vs-openssl-memory-usage/); [Prossimo: desempenho no servidor](https://www.memorysafety.org/blog/rustls-server-perf/)

**Nota:** No desktop o ganho de CPU é pequeno. O ganho real é tirar o OpenSSL do caminho de quem baixa pacote.

### 14. Prioridade Rust em tudo que lê dado de fora
**Área:** segurança · **Componente:** rede, pacotes, imagens, fontes · **Esforço:** médio · **Risco:** baixo

Ordem da migração: primeiro os parsers que recebem dado não confiável.

**Ganho:** No Android: ~0,2 contra ~1000 vulnerabilidades de memória por milhão de linhas (mais de 1000x), rollback 4x menor e 25% menos tempo de revisão.

**Fonte:** [Google: Rust in Android (2025)](https://blog.google/security/rust-in-android-move-fast-fix-things/)

**Nota:** É a regra que ordena o resto da migração, não um pacote.

### 15. ntpd-rs pra hora do sistema
**Área:** segurança · **Componente:** serviço de hora · **Esforço:** baixo · **Risco:** baixo

NTP em Rust com NTS (hora autenticada). Let's Encrypt usa em produção.

**Ganho:** Ganho de segurança; consumo parecido com chrony. Sem número de desempenho.

**Fonte:** [Let's Encrypt: ntpd-rs](https://letsencrypt.org/2024/06/24/ntpd-rs-deployment.html)

**Nota:** Pequeno, mas é um daemon de rede a menos em C.

### 16. Imagens por glycin + png em Rust
**Área:** segurança · **Componente:** visualizador, miniaturas, apps GTK · **Esforço:** médio · **Risco:** médio

Loaders de imagem do GNOME em Rust, cada um isolado num sandbox; o crate png se diz o decodificador PNG mais rápido.

**Ganho:** Sem número no texto das fontes: medir antes de prometer velocidade. O ganho certo é o sandbox.

**Fonte:** [GNOME: glycin](https://blogs.gnome.org/sophieh/2025/06/13/making-gnomes-gdkpixbuf-image-loading-safer/); [Phoronix: png em Rust](https://phoronix.com/news/rust-png-image-faster)

**Nota:** Imagem é a porta de entrada clássica de exploit.

### 17. Fontes com Skrifa (Fontations)
**Área:** segurança · **Componente:** renderização de texto nos apps Nula · **Esforço:** alto · **Risco:** médio

O Chrome trocou o FreeType pelo Skrifa em Rust.

**Ganho:** Só o fuzzing do FreeType custava ao Google 0,25 engenheiro; no Skrifa o fuzzer achou 39 bugs, nenhum crítico.

**Fonte:** [Chrome: memory safety for web fonts](https://developer.chrome.com/blog/memory-safety-fonts)

**Nota:** GTK e Qt ainda usam FreeType. Viável nos apps próprios do Nula (cosmic-text), difícil no sistema todo.

### 18. Linker rápido pra reconstruir o sistema
**Área:** manutenção · **Componente:** xbps-src + perfil Nula · **Esforço:** baixo · **Risco:** baixo

rust-lld já é padrão desde o Rust 1.90; avaliar wild (linker em Rust) ou mold por cima.

**Ganho:** Com lld: link 7x mais rápido em rebuild incremental, build do zero 20% mais rápido (ripgrep).

**Fonte:** [Rust blog: lld no 1.90](https://blog.rust-lang.org/2025/09/01/rust-lld-on-1.90.0-stable); [wild](https://github.com/wild-linker/wild)

**Nota:** Não deixa o sistema mais rápido, deixa você mais rápido pra reconstruir com PGO.

### 19. ICF no link (dobrar código idêntico)
**Área:** memória · **Componente:** todos os binários · **Esforço:** baixo · **Risco:** baixo

-Wl,--icf=all no lld junta funções iguais (muito comum com genéricos do Rust).

**Ganho:** fd: 3,70 → 3,63 MB (−1,9%), mesma velocidade.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97)

**Nota:** Pequeno, mas custa uma flag.

### 20. Landlock: as ferramentas Nula se trancam sozinhas
**Área:** segurança · **Componente:** xbps, nula-* · **Esforço:** baixo · **Risco:** baixo

Com o crate landlock, cada programa limita o que pode abrir no disco, sem root.

**Ganho:** Ganho de segurança, custo perto de zero. Sem número de desempenho.

**Fonte:** [Kernel: Landlock](https://docs.kernel.org/security/landlock.html); [crate landlock](https://docs.rs/crate/landlock/0.4.4)

**Nota:** Precisa de kernel 5.13+. Começar pelo xbps-fetch.

### 21. cargo-vet + regra de unsafe nos crates do Nula
**Área:** manutenção · **Componente:** todo código Rust do Nula · **Esforço:** médio · **Risco:** baixo

Auditar dependências (cargo-vet, auditorias abertas do Google e Mozilla) e proibir unsafe onde não precisa.

**Ganho:** Sem número: reduz risco de cadeia de suprimentos, que é o ponto fraco do Rust (muitos crates).

**Fonte:** [Mozilla cargo-vet](https://github.com/mozilla/cargo-vet); [Google: auditorias de crates](https://opensource.googleblog.com/2023/05/open-sourcing-our-rust-crate-audits.html?m=0)

**Nota:** Protege o ganho de segurança de todos os outros itens.

### 22. system76-scheduler pra prioridade de áudio
**Área:** jogo · **Componente:** serviço de prioridades · **Esforço:** baixo · **Risco:** baixo

Daemon em Rust que dá prioridade a processos do PipeWire (áudio sem estalo) e ajusta prioridades.

**Ganho:** Ganho pequeno e incerto: os ajustes de CFS perderam sentido no EEVDF (kernel 6.6+), e com o lavd ativo ele sobra.

**Fonte:** [Phoronix: System76 Scheduler 2.0](https://www.phoronix.com/news/System76-Scheduler-2.0)

**Nota:** Vale só se o sched_ext não estiver disponível.

### 23. Downloads e descompactação em paralelo no xbps
**Área:** desempenho · **Componente:** xbps-install · **Esforço:** médio · **Risco:** médio

Baixar e abrir vários pacotes ao mesmo tempo (async, talvez io_uring).

**Ganho:** Incerto: io_uring sozinho não é mais rápido que read/write comum. O ganho real é o paralelismo; medir num update grande.

**Fonte:** [users.rust-lang: io_uring pior que std em pool](https://users.rust-lang.org/t/help-understanding-why-io-uring-io-performs-worse-than-stdlib-in-a-thread-pool/97853)

**Nota:** Fazer depois da troca do zstd, que já dá ganho certo.

### 24. nula-pgo-campo: perfil do seu uso real
**Área:** compilador · **Componente:** nula-build · **Esforço:** alto · **Risco:** médio

Contrapartida do compilador próprio: builds instrumentados opcionais gravam perfil no seu uso de verdade, o nula-build junta tudo e recompila.

**Ganho:** O PGO com carga sintética deu até 1,18x. Perfil real tende a acertar mais caminhos; quanto mais, só medindo.

**Fonte:** [Kernel: AutoFDO](https://www.kernel.org/doc/Documentation/dev-tools/autofdo.rst); [AMD Branch Sampling só a partir do Zen 3](https://lore.kernel.org/all/20211201010217.886919-1-eranian@google.com/)

**Nota:** O 4600G é Zen 2, sem amostragem de desvios, então AutoFDO por perf não serve; o caminho é instrumentado.

### 25. jemalloc ou snmalloc nos daemons que ficam ligados
**Área:** memória · **Componente:** daemons Nula (nula-gamer, lactd, xbps em modo serviço) · **Esforço:** baixo · **Risco:** baixo

Pro que roda o dia todo, trocar o malloc da glibc por jemalloc ou snmalloc em vez do mimalloc.

**Ganho:** Mesmo teste do mimalloc: jemalloc 517→366 ms e snmalloc 517→368 ms com 4 threads (1,4x), com pico de RAM 27–30 MB. O mimalloc dá 339 ms mas sobe pra 66 MB.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97)

**Nota:** Fecha o buraco do item do mimalloc: quase o mesmo ganho com menos da metade da RAM. Páginas grandes no mimalloc não mudaram nada (343 ms).

### 26. Binários estáticos de verdade (crt-static) nos comandos chamados em laço
**Área:** desempenho · **Componente:** coreutils, scripts do boot, ganchos do xbps · **Esforço:** médio · **Risco:** médio

Linkar a glibc estática (-C target-feature=+crt-static) nos programas que scripts chamam milhares de vezes.

**Ganho:** Custo por execução: 1.252 µs estático contra 1.579 µs no padrão (−21%) e 1.866 µs com a std compartilhada (+18%). O /usr/bin/true do sistema dá 1.296 µs.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97)

**Nota:** Contraponto do item da std compartilhada: ela economiza disco mas deixa cada exec mais lenta. Usar .so só nos binários grandes e raros.

### 27. Trocar daemons em Python por Rust
**Área:** memória · **Componente:** auto-cpufreq, ufw, ferramentas de energia e firewall · **Esforço:** médio · **Risco:** baixo

Todo serviço residente em Python vira Rust (system76-power, nula-gamer, regras nft direto).

**Ganho:** Python com os imports típicos de daemon (asyncio, json, logging, subprocess) parado: 20,2 MB de RAM. Rust parado: 2,1 MB (~10x menos).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97)

**Nota:** Num desktop com 3 ou 4 desses, são ~60 MB livres pro jogo.

### 28. crabz no lugar do gzip
**Área:** desempenho · **Componente:** backup, logs, empacotamento · **Esforço:** baixo · **Risco:** baixo

Compressor gzip paralelo em Rust; gera .gz compatível.

**Ganho:** 67 MB de texto, nível 6: gzip 1.837 ms, crabz 259 ms com 4 threads (7,1x) e 914 ms com 1 thread (2x). Arquivo 0,5% maior.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97); [crabz no crates.io/docs.rs](https://docs.rs/crate/crabz/0.3.0)

**Nota:** Mesmo em 1 thread ganha, então não é só paralelismo.

### 29. b3sum pra checar integridade
**Área:** desempenho · **Componente:** verificação de ISO, backup, cache de pacotes · **Esforço:** baixo · **Risco:** baixo

BLAKE3 no lugar do SHA-256 onde o formato for do Nula (não muda o que o xbps assina).

**Ganho:** Arquivo de 427 MB: sha256sum 363 ms, b3sum 93 ms (3,9x) e 128 ms com 1 thread (2,8x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97); [BLAKE3](https://github.com/BLAKE3-team/BLAKE3)

**Nota:** No 4600G, com AVX2 e 12 threads, a diferença cresce.

### 30. sd no lugar do sed nos scripts do sistema
**Área:** desempenho · **Componente:** nula-build, scripts de config · **Esforço:** baixo · **Risco:** baixo

Substituição de texto em Rust com regex sem escapes do sed.

**Ganho:** 67 MB: troca literal sed 400 ms × sd 105 ms (3,8x); com regex e grupos sed 1.936 ms × sd 311 ms (6,2x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97); [sd no GitHub](https://github.com/chmln/sd)

**Nota:** Custo: o sd lê o arquivo todo na RAM (197 MB de pico nesse teste).

### 31. jaq no lugar do jq
**Área:** desempenho · **Componente:** scripts que leem JSON (repodata, APIs) · **Esforço:** baixo · **Risco:** baixo

Clone do jq em Rust.

**Ganho:** JSON de 37 MB: soma 1.559→912 ms (1,7x), group_by 2.879→1.258 ms (2,3x), filtro 1.329→1.093 ms (1,2x). Pico de RAM ~18% maior.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97); [jaq: 20 de 31 benchmarks](https://github.com/01mf02/jaq)

### 32. Typst pros relatórios e manuais
**Área:** manutenção · **Componente:** documentação do Nula, relatórios do IFTO · **Esforço:** baixo · **Risco:** baixo

Compositor de documentos em Rust no lugar do LaTeX.

**Ganho:** Documento de 4 páginas: Typst 0,36 s × XeLaTeX 9,65 s (27x).

**Fonte:** [slhck: Typst vs XeLaTeX](https://slhck.info/software/2025/10/25/typst-pdf-generation-xelatex-alternative.html)

**Nota:** Também é muito menor que uma instalação TeX Live.

### 33. cargo-auditable em todo binário
**Área:** segurança · **Componente:** perfil Nula · **Esforço:** baixo · **Risco:** baixo

Embute a lista de dependências no binário pra auditar CVE depois.

**Ganho:** Menos de 4 kB por binário mesmo com 400+ dependências. O Void já usa.

**Fonte:** [README do cargo-auditable](https://raw.githubusercontent.com/rust-secure-code/cargo-auditable/master/README.md)

**Nota:** Permite um nula-audit que diz quais binários têm crate vulnerável.

### 34. seccompiler: filtro de syscalls nas ferramentas Nula
**Área:** segurança · **Componente:** xbps, nula-gamer, parsers · **Esforço:** médio · **Risco:** médio

Filtros seccomp escritos em JSON e compilados pra BPF, vindos do Firecracker.

**Ganho:** Limita o que um bug pode fazer, somado ao Landlock.

**Fonte:** [Firecracker: seccompiler](https://cocalc.com/github/aos/firecracker/blob/main/docs/seccompiler.md)

### 35. Kani nos trechos unsafe críticos
**Área:** segurança · **Componente:** alocador, parsers · **Esforço:** alto · **Risco:** baixo

Verificação formal de funções unsafe.

**Ganho:** A std tem ~7,5 mil funções unsafe; 57 falhas de soundness e 20 CVEs em 3 anos.

**Fonte:** [AWS: Verify the Rust std](https://aws.amazon.com/blogs/opensource/verify-the-safety-of-the-rust-standard-library)

### 36. Sequoia no lugar do GnuPG
**Área:** segurança · **Componente:** verificação de assinaturas, git · **Esforço:** médio · **Risco:** baixo

sqv e gpg-sq em Rust.

**Ganho:** O APT 3.0 do Debian já usa sqv; a suíte do dgit ficou quase 2x mais rápida.

**Fonte:** [LWN: APT 3.0](https://lwn.net/Articles/1017315)

### 37. COSMIC como desktop completo
**Área:** memória · **Componente:** sessão gráfica · **Esforço:** médio · **Risco:** médio

Desktop inteiro em Rust (System76), Epoch 1 desde dezembro de 2025.

**Ganho:** RAM ociosa num teste: COSMIC ~880 MB × GNOME ~1,35 GB × Plasma ~1,15 GB.

**Fonte:** [LWN: COSMIC Epoch 1](https://lwn.net/Articles/1050268/); [botmonster: um mês de COSMIC](https://botmonster.com/self-hosting/cosmic-desktop-1-0-daily-driving-system76-rust-de/)

**Nota:** O niri sozinho gasta menos; COSMIC vale se quiser desktop pronto.

### 38. Jay como compositor pra jogo
**Área:** jogo · **Componente:** sessão gráfica · **Esforço:** médio · **Risco:** médio

Compositor Wayland em Rust com tearing liberado pra jogo.

**Ganho:** Latência de entrada declarada de até 1,5 ms.

**Fonte:** [Jay: features](https://mahkoh.github.io/jay/book/features.html)

**Nota:** Alternativa ao niri só pra sessão de jogo.

### 39. VRR sob demanda no niri
**Área:** jogo · **Componente:** niri · **Esforço:** baixo · **Risco:** baixo

Regra que liga VRR só na janela do jogo.

**Ganho:** FreeSync no jogo sem piscar o resto da tela.

**Fonte:** [niri: Window Rules](https://github.com/niri-wm/niri/wiki/Configuration:-Window-Rules)

**Nota:** Precisa de monitor com FreeSync.

### 40. wl-screenrec pra gravar jogo
**Área:** jogo · **Componente:** gravação de tela · **Esforço:** baixo · **Risco:** baixo

Gravador Wayland que codifica na GPU.

**Ganho:** 4K60: ~2,5% de CPU × ~500% do wf-recorder (75% com VAAPI).

**Fonte:** [README do wl-screenrec](https://docs.rs/crate/wl-screenrec/0.1.7/source/README.md)

**Nota:** A RX 580 tem VCE pra H.264/HEVC.

### 41. DeepFilterNet pra microfone
**Área:** jogo · **Componente:** PipeWire · **Esforço:** baixo · **Risco:** baixo

Supressão de ruído em tempo real.

**Ganho:** RTF 0,19 em 1 núcleo de notebook (usa ~1/5 de um núcleo).

**Fonte:** [arXiv: DeepFilterNet](https://arxiv.org/abs/2305.08227v1)

### 42. Ludusavi pra backup de saves
**Área:** jogo · **Componente:** jogos · **Esforço:** baixo · **Risco:** baixo

Backup de saves de jogos.

**Ganho:** Scan 10 s × 2 min e backup 4,5 s × 4 min 16 s contra GameSave Manager.

**Fonte:** [README do Ludusavi](https://docs.rs/crate/ludusavi/latest/source/README.md)

### 43. ncspot no lugar do Spotify oficial
**Área:** memória · **Componente:** música · **Esforço:** baixo · **Risco:** baixo

Cliente Spotify de terminal.

**Ganho:** 46 MiB × 1.000 MiB do cliente oficial.

**Fonte:** [README do ncspot](https://docs.rs/crate/ncspot/0.13.0/source/README.md)

**Nota:** Libera ~1 GB pro jogo.

### 44. fclones pra achar duplicados
**Área:** desempenho · **Componente:** limpeza · **Esforço:** baixo · **Risco:** baixo

Busca de arquivos duplicados.

**Ganho:** 34,6 s × 5 min 46 s do fdupes (SSD).

**Fonte:** [fclones](https://github.com/pkolaczk/fclones)

### 45. gitoxide pras operações de git do sistema
**Área:** desempenho · **Componente:** nula-build, xbps-src · **Esforço:** médio · **Risco:** médio

Git em Rust.

**Ganho:** Checkout do kernel: 874 ms × 1,58 s.

**Fonte:** [gitoxide #349](https://github.com/Byron/gitoxide/discussions/349)

### 46. Zed como editor
**Área:** memória · **Componente:** desenvolvimento · **Esforço:** baixo · **Risco:** baixo

Editor em Rust com GPU, no lugar do VS Code (Electron).

**Ganho:** Segundo a própria Zed: ~600 MB de RAM × 3–4 GB+ do VS Code com extensões, abertura em menos de 1 s.

**Fonte:** [Zed: comparação com VS Code](https://zed.dev/compare/vscode)

**Nota:** Número do fabricante, sem teste independente; medir no 4600G.

## Ganhos pequenos

### 47. ruff no lugar de flake8/pylint nos scripts
**Área:** manutenção · **Componente:** scripts Python que sobrarem, CI do repo nulaos · **Esforço:** baixo · **Risco:** baixo

Linter e formatador em Rust.

**Ganho:** Checagem de 591 arquivos da biblioteca do Python 3.13: flake8 5.736 ms, ruff 80 ms (72x).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97); [Astral: Ruff](https://docs.astral.sh/ruff)

**Nota:** Só importa se o Nula mantiver código Python, mas aí é ganho imediato.

### 48. uv pra ambientes e pacotes Python
**Área:** desempenho · **Componente:** ambiente de estudo (IFTO), scripts · **Esforço:** baixo · **Risco:** baixo

Gerenciador de pacotes e venv em Rust, no lugar de pip + venv.

**Ganho:** Criar venv: python -m venv com pip 1.382 ms, uv venv 14 ms (~100x). A Astral fala em 10–100x na instalação de pacotes.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97); [Astral: uv](https://docs.astral.sh/uv/)

### 49. dua no lugar do du
**Área:** desempenho · **Componente:** limpeza de disco, nula-tune · **Esforço:** baixo · **Risco:** baixo

Contador de uso de disco paralelo, com modo interativo pra apagar.

**Ganho:** 31 mil arquivos: du 70 ms, dua 28 ms (2,5x). Com 1 thread fica 82 ms, então o ganho é paralelismo.

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97)

### 50. LTO thin nos pacotes grandes, fat só nos quentes
**Área:** compilador · **Componente:** perfil Nula do nula-build · **Esforço:** baixo · **Risco:** baixo

Trocar LTO fat por thin onde o tempo de build pesa.

**Ganho:** fd 10.2 do zero: thin 51 s × fat 62 s (−18% de build). Binário 4% maior, mesma velocidade (25–26 ms).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97)

**Nota:** Pra reconstruir o sistema todo, isso é horas a menos.

### 51. location-detail e fmt-debug desligados
**Área:** memória · **Componente:** binários frios (com build-std) · **Esforço:** baixo · **Risco:** médio

Flags nightly que tiram nomes de arquivo dos panics e o código de Debug.

**Ganho:** fd já com build-std: 2,51 MB → 2,45 MB (−2,3%).

**Fonte:** medido aqui (nuvem, 4 núcleos Xeon, rustc 1.97)

**Nota:** Pouco sozinho. Só vale embutido no perfil de binário frio.

### 52. gitui como cliente git no terminal
**Área:** desempenho · **Componente:** ferramentas de desenvolvimento · **Esforço:** baixo · **Risco:** baixo

Interface de git em Rust.

**Ganho:** Repositório do kernel (900 mil commits): gitui 24 s e 0,17 GB × lazygit 57 s e 2,6 GB.

**Fonte:** [README do gitui](https://raw.githubusercontent.com/gitui-org/gitui/master/README.md)

### 53. Afinar pra znver2 além do x86-64-v3
**Área:** compilador · **Componente:** perfil Nula · **Esforço:** baixo · **Risco:** médio

-C target-cpu=znver2 só na build pra sua máquina.

**Ganho:** No GCC, znver2 deu +3% sobre x86-64 genérico (média). Não achei número pro rustc.

**Fonte:** [Phoronix: znver2 no GCC 9](https://phoronix.com/review/amd-znver2-gcc9/4)

**Nota:** Prende o binário ao Zen 2. Só pra pacotes locais.

### 54. Cranelift nas builds de desenvolvimento
**Área:** compilador · **Componente:** desenvolvimento das ferramentas Nula · **Esforço:** baixo · **Risco:** baixo

Backend Cranelift no lugar do LLVM nas builds debug.

**Ganho:** Build debug: 37,5 s → 29,6 s (−20%) e 211 → 125 s de CPU (−40%).

**Fonte:** [LWN: Cranelift](https://lwn.net/Articles/964735)

**Nota:** Não serve pra release.

### 55. Front-end paralelo do rustc
**Área:** compilador · **Componente:** nula-build · **Esforço:** baixo · **Risco:** médio

-Z threads=8 no nightly.

**Ganho:** Até 50% menos tempo de compilação.

**Fonte:** [InfoWorld, sobre o post do blog do Rust](https://www.infoworld.com/article/3710332/rust-compiler-front-end-gains-parallel-execution.html)

**Nota:** Ganho varia muito por crate.

### 56. Frame pointers pra perfilar o sistema inteiro
**Área:** manutenção · **Componente:** perfil Nula · **Esforço:** baixo · **Risco:** baixo

-C force-frame-pointers=yes, pra perf e o nula-pgo-campo verem pilhas completas.

**Ganho:** Custo medido no Fedora: compilar kernel +2,4%, Blender +2%, openssl e zstd sem impacto.

**Fonte:** [Fedora: Changes/fno-omit-frame-pointer](https://www.fedoraproject.org/wiki/Changes/fno-omit-frame-pointer)

**Nota:** Sem LBR no Zen 2, é o jeito barato de ter perfil bom.

### 57. MLGO: inlining guiado por modelo pra tamanho
**Área:** compilador · **Componente:** binários frios · **Esforço:** alto · **Risco:** médio

Modelo treinado do LLVM decidindo inlining com foco em tamanho.

**Ganho:** 3–7% menor (Fuchsia C++: 6,3%).

**Fonte:** [Google Research: MLGO](https://www.research.google/blog/mlgo-a-machine-learning-framework-for-compiler-optimization/)

**Nota:** Precisa de LLVM próprio com o modelo; é o caminho do compilador próprio.

### 58. multiversion nas funções quentes
**Área:** desempenho · **Componente:** zstd, hash, busca · **Esforço:** médio · **Risco:** baixo

Compila a função em várias versões (SSE, AVX2) e escolhe na hora pela CPU.

**Ganho:** Mantém um binário só pra várias CPUs e ainda usa AVX2 onde importa.

**Fonte:** [docs.rs: multiversion](https://docs.rs/multiversion)

**Nota:** Melhor que subir o sistema todo pra v3, que não deu ganho.

### 59. Propeller depois do PGO
**Área:** compilador · **Componente:** pacotes quentes · **Esforço:** alto · **Risco:** médio

Reordenação de código no link (Google), alternativa ao BOLT.

**Ganho:** +1,1% a 8% além de PGO+ThinLTO, com 30–70% menos memória que otimizadores binários.

**Fonte:** [Google Research: Propeller](https://research.google/pubs/propeller-a-profile-guided-relinking-optimizer-for-warehouse-scale-applications/)

**Nota:** Usa perfil de hardware; no Zen 2 sem LBR fica limitado.

### 60. sccache no nula-build
**Área:** compilador · **Componente:** nula-build · **Esforço:** baixo · **Risco:** baixo

Cache de compilação entre builds.

**Ganho:** Recompilação sem mudança vira leitura de cache.

**Fonte:** [README do sccache](https://docs.rs/crate/sccache/0.17.0/source/README.md)

### 61. CFI do Rust nos binários com C dentro
**Área:** segurança · **Componente:** pacotes com FFI (zstd, mimalloc) · **Esforço:** médio · **Risco:** médio

-Zsanitizer=cfi (exige LTO) e kcfi.

**Ganho:** Fecha ataques de desvio de chamada indireta no lado C.

**Fonte:** [Rust unstable book: sanitizers](https://doc.rust-lang.org/unstable-book/compiler-flags/sanitizer.html)

### 62. cargo-fuzz nos parsers do Nula
**Área:** segurança · **Componente:** leitor de repodata, plist, config · **Esforço:** médio · **Risco:** baixo

Fuzzing contínuo dos parsers.

**Ganho:** O trophy case do rust-fuzz lista ~410 bugs achados.

**Fonte:** [rust-fuzz trophy case](https://www.github.com/rust-fuzz/trophy-case)

### 63. Miri no CI pra todo unsafe
**Área:** segurança · **Componente:** crates do Nula · **Esforço:** baixo · **Risco:** baixo

Interpretador que acha comportamento indefinido.

**Ganho:** Achou dezenas de bugs na std e em bibliotecas populares.

**Fonte:** [Miri, POPL 2026](https://research.ralfj.de/papers/2026-popl-miri.pdf)

### 64. SafeStack nos binários de rede
**Área:** segurança · **Componente:** rustls, ntpd-rs · **Esforço:** médio · **Risco:** médio

-Zsanitizer=safestack. Substitui o shadow stack do CET, que o Zen 2 não tem.

**Ganho:** Separa endereço de retorno da pilha de dados.

**Fonte:** [Rust unstable book](https://doc.rust-lang.org/unstable-book/compiler-flags/sanitizer.html); [LKML: CET na AMD só no Zen 3](https://lore.kernel.org/all/67da8e11-c9b1-3445-bf7d-3854cea72b7e@amd.com/)

### 65. age (rage) pra criptografar backup
**Área:** segurança · **Componente:** backup do Nula, segredos · **Esforço:** baixo · **Risco:** baixo

Formato age em Rust, chave curta, sem configuração.

**Ganho:** Substitui gpg pra arquivos com uma ferramenta menor e mais simples.

**Fonte:** [rage](https://docs.rs/crate/rage/0.11.2/source/README.md)

### 66. aya pra programas eBPF do Nula
**Área:** manutenção · **Componente:** nula-gamer, monitoramento · **Esforço:** médio · **Risco:** baixo

eBPF 100% em Rust, sem libbpf nem bcc.

**Ganho:** Tira a dependência de toolchain C/Python do eBPF.

**Fonte:** [aya](https://github.com/aya-rs/aya)

### 67. bpftop pra ver custo dos programas BPF
**Área:** manutenção · **Componente:** diagnóstico do scx_lavd · **Esforço:** baixo · **Risco:** baixo

Mostra em tempo real o que cada programa eBPF consome.

**Ganho:** Mostra se o escalonador BPF está custando CPU no jogo.

**Fonte:** [Netflix/bpftop](https://github.com/Netflix/bpftop)

### 68. scx_bpfland como plano B do lavd
**Área:** jogo · **Componente:** sched_ext · **Esforço:** baixo · **Risco:** médio

Escalonador focado em tarefas interativas.

**Ganho:** ~+5% de FPS sobre o rustland jogando e compilando kernel ao mesmo tempo (CP2077, CS2, BG3).

**Fonte:** [README do scx (espelho)](https://gitea.hillion.co.uk/JakeHillion/scx/src/commit/07039f1f07c4b6e2413ca768f0f7336e65f688c4/scheds/rust/README.md)

**Nota:** Bom pra jogar com coisa compilando no fundo.

### 69. scx_cosmos pro uso normal
**Área:** desempenho · **Componente:** sched_ext · **Esforço:** baixo · **Risco:** médio

Escalonador leve que mantém cada tarefa na mesma CPU.

**Ganho:** Menos troca de cache entre os dois CCX do 4600G.

**Fonte:** [scx_cosmos](https://rust-digger.code-maven.com/crates/scx_cosmos)

### 70. scx_flash pra áudio e gravação
**Área:** jogo · **Componente:** sched_ext · **Esforço:** baixo · **Risco:** médio

EDF com peso de latência, pensado pra multimídia em tempo real.

**Ganho:** Menos estalos no áudio com a CPU cheia.

**Fonte:** [README do scx_flash](https://docs.rs/crate/scx_flash/1.1.0/source/README.md)

### 71. scx_loader pro nula-gamer trocar de escalonador
**Área:** jogo · **Componente:** nula-gamer · **Esforço:** baixo · **Risco:** baixo

Serviço D-Bus que liga, desliga e troca escalonadores sched_ext.

**Ganho:** O nula-gamer não precisa reimplementar a troca; só chama o loader.

**Fonte:** [scx_loader](https://docs.rs/crate/scx_loader/1.1.0/source/README.md)

### 72. Scanout direto e overlay planes no niri
**Área:** jogo · **Componente:** niri · **Esforço:** baixo · **Risco:** médio

Jogo em tela cheia vai direto pra tela, sem composição.

**Ganho:** Corta uma cópia de quadro por frame.

**Fonte:** [niri: Debug Options](https://niri-wm.github.io/niri/Configuration:-Debug-Options.html)

**Nota:** Overlay planes vem desligado por padrão.

### 73. xwayland-satellite pra jogos X11
**Área:** jogo · **Componente:** niri · **Esforço:** baixo · **Risco:** baixo

Xwayland fora do compositor.

**Ganho:** Jogos e Steam X11 rodando no niri sem Xwayland embutido.

**Fonte:** [niri #318](https://www.github.com/YaLTeR/niri/discussions/318)

### 74. InputPlumber pra controles
**Área:** jogo · **Componente:** entrada · **Esforço:** baixo · **Risco:** baixo

Daemon de roteamento e remapeamento de controles.

**Ganho:** Controle genérico vira Xbox sem Steam Input.

**Fonte:** [InputPlumber](https://github.com/ShadowBlip/inputplumber)

### 75. amdgpu_top pra monitorar a RX 580
**Área:** jogo · **Componente:** diagnóstico · **Esforço:** baixo · **Risco:** baixo

Monitor de GPU AMD em Rust.

**Ganho:** Mostra uso, clock e VRAM por processo.

**Fonte:** [amdgpu_top](https://github.com/Umio-Yasuno/amdgpu_top)

### 76. Rusticl pra OpenCL na RX 580
**Área:** desempenho · **Componente:** Mesa · **Esforço:** baixo · **Risco:** médio

OpenCL do Mesa escrito em Rust, roda no radeonsi.

**Ganho:** OpenCL sem ROCm (que não suporta Polaris).

**Fonte:** [Phoronix: Rusticl RadeonSI](https://www.phoronix.com/news/RadeonSI-Rusticl-Mesa-23.1)

**Nota:** Precisa de RUSTICL_ENABLE=radeonsi.

### 77. Discord nativo quando sair pra Linux
**Área:** memória · **Componente:** comunicação · **Esforço:** baixo · **Risco:** baixo

Cliente Discord reescrito em Rust no lugar do Electron.

**Ganho:** ~290 MB × 1–2 GB do Electron ocioso (medido no Windows).

**Fonte:** [Windows Latest](https://www.windowslatest.com/2026/11/05/discord-is-killing-its-electron-app-that-can-eat-4gb-of-ram-on-windows-11-and-the-rust-rebuild-uses-just-290mb/)

**Nota:** Ficar de olho; ainda não é pra Linux.

### 78. Alacritty como terminal
**Área:** memória · **Componente:** terminal · **Esforço:** baixo · **Risco:** baixo

Terminal com GPU.

**Ganho:** ~30 MB × ~65 MB do Konsole.

**Fonte:** [LWN: terminais](https://lwn.net/Articles/751763/)

### 79. Yazi como gerenciador de arquivos
**Área:** desempenho · **Componente:** arquivos · **Esforço:** baixo · **Risco:** baixo

Gerenciador de terminal com I/O assíncrono e preview.

**Ganho:** Não trava em pasta grande ou rede.

**Fonte:** [Yazi](https://github.com/sxyazi/yazi)

### 80. greetd + tuigreet no login
**Área:** memória · **Componente:** login · **Esforço:** baixo · **Risco:** baixo

Login mínimo em Rust.

**Ganho:** Sem display manager pesado.

**Fonte:** [tuigreet](https://github.com/apognu/tuigreet)

### 81. drm_panic com QR code
**Área:** manutenção · **Componente:** kernel · **Esforço:** baixo · **Risco:** baixo

Panic do kernel vira QR code com o log.

**Ganho:** Dá pra ler o erro com o celular.

**Fonte:** [Phoronix: DRM Panic QR](https://phoronix.com/news/Linux-6.12-DRM-Panic-QR-Code)

### 82. xremap pra remapear teclas
**Área:** desempenho · **Componente:** entrada · **Esforço:** baixo · **Risco:** baixo

Remapeador em Rust pra Wayland.

**Ganho:** Atalhos por app sem daemon pesado.

**Fonte:** [xremap](https://github.com/xremap/xremap)

### 83. protonup-rs pro Proton-GE
**Área:** jogo · **Componente:** Steam · **Esforço:** baixo · **Risco:** baixo

Instala e atualiza Proton-GE.

**Ganho:** Proton-GE atualizado em um comando.

**Fonte:** [protonup-rs](https://docs.rs/crate/protonup-rs/latest/source/README.md)

### 84. wiremix como mixer
**Área:** memória · **Componente:** áudio · **Esforço:** baixo · **Risco:** baixo

Mixer TUI do PipeWire.

**Ganho:** Sem pavucontrol (GTK).

**Fonte:** [wiremix](https://docs.rs/crate/wiremix/0.9.0/source/README.md)

### 85. ironbar como barra
**Área:** memória · **Componente:** barra · **Esforço:** baixo · **Risco:** baixo

Barra GTK4 em Rust.

**Ganho:** Substitui waybar (C++).

**Fonte:** [ironbar](https://github.com/JakeStanger/ironbar)

### 86. anyrun como lançador
**Área:** memória · **Componente:** lançador · **Esforço:** baixo · **Risco:** baixo

Lançador nativo Wayland.

**Ganho:** Substitui rofi/wofi.

**Fonte:** [anyrun](https://github.com/Kirottu/anyrun/)

### 87. awww pro papel de parede
**Área:** memória · **Componente:** papel de parede · **Esforço:** baixo · **Risco:** baixo

Daemon de papel de parede animado (antigo swww).

**Fonte:** [swww → awww](https://cdn.jsdelivr.net/gh/lgfae/swww@main/README.md)

### 88. SwayOSD pro volume e brilho
**Área:** memória · **Componente:** OSD · **Esforço:** baixo · **Risco:** baixo

Indicador na tela de volume e brilho.

**Fonte:** [SwayOSD](https://github.com/ErikReider/SwayOSD)

### 89. Mission Center como monitor
**Área:** manutenção · **Componente:** monitor do sistema · **Esforço:** baixo · **Risco:** baixo

Monitor gráfico em Rust (GTK4).

**Ganho:** CPU, RAM, disco e GPU num lugar só.

**Fonte:** [GamingOnLinux: Mission Center](https://www.gamingonlinux.com/2026/07/mission-center-is-a-slick-app-to-monitor-cpu-memory-disk-network-gpu-and-more-on-linux/)

### 90. CoolerControl pras ventoinhas
**Área:** jogo · **Componente:** ventoinhas · **Esforço:** baixo · **Risco:** baixo

Daemon de curvas de ventoinha; a 5.0 roda em io_uring.

**Ganho:** Menos barulho e calor com curva por sensor da GPU.

**Fonte:** [GamingOnLinux: CoolerControl 5.0](https://www.gamingonlinux.com/2026/09/coolercontrol-app-for-linux-v5-0-brings-a-big-overhaul/comment_id=299707)

### 91. Apps próprios do Nula em libcosmic/iced
**Área:** manutenção · **Componente:** nula-tune com interface · **Esforço:** médio · **Risco:** baixo

Interface gráfica das ferramentas Nula no toolkit do COSMIC.

**Ganho:** Interface nativa em Rust, sem Electron nem GTK.

**Fonte:** [libcosmic book](https://pop-os.github.io/libcosmic-book)

### 92. fish 4 como shell interativo
**Área:** manutenção · **Componente:** terminal · **Esforço:** baixo · **Risco:** baixo

Shell reescrito em Rust.

**Ganho:** Mantém dash pro /bin/sh.

**Fonte:** [fish 4.0](https://fishshell.com/blog/new-in-40/)

### 93. lz4_flex onde precisar de LZ4
**Área:** desempenho · **Componente:** zram, cache · **Esforço:** baixo · **Risco:** médio

LZ4 em Rust.

**Ganho:** Modo unsafe ~7–10% mais rápido que o C na compressão; modo seguro ~13–20% mais lento.

**Fonte:** [lz4_flex](https://docs.rs/crate/lz4_flex/0.14.0/source/README.md)

### 94. bustd no lugar do earlyoom
**Área:** memória · **Componente:** OOM · **Esforço:** baixo · **Risco:** médio

Matador de processo em falta de memória.

**Ganho:** RSS: 8 kB × 688 kB do earlyoom.

**Fonte:** [bustd](https://docs.rs/crate/bustd/0.1.1/source/README.md)

**Nota:** Menos opções que o earlyoom.

### 95. rustic pra backup
**Área:** manutenção · **Componente:** backup · **Esforço:** baixo · **Risco:** baixo

Backup compatível com restic.

**Ganho:** Mesmo formato de repositório do restic.

**Fonte:** [rustic](https://github.com/rustic-rs/rustic)

### 96. Preparar o Git 3.0 que exige Rust
**Área:** manutenção · **Componente:** git · **Esforço:** baixo · **Risco:** baixo

Empacotar git com Rust já.

**Ganho:** O Git 3.0 vai tornar Rust obrigatório.

**Fonte:** [Git BreakingChanges](https://git-scm.com/docs/BreakingChanges/2.52.0.html)

### 97. hyperfine no nula-build
**Área:** manutenção · **Componente:** benchmark · **Esforço:** baixo · **Risco:** baixo

Medidor de comandos.

**Ganho:** Medir o antes e depois de cada mudança.

**Fonte:** [hyperfine](https://docs.rs/crate/hyperfine/latest)

### 98. system76-power no lugar do power-profiles-daemon
**Área:** memória · **Componente:** energia · **Esforço:** baixo · **Risco:** baixo

Daemon de perfil de energia em Rust.

**Ganho:** Perfil econômico e de desempenho sem Python.

**Fonte:** [LinuxLinks: system76-power](https://www.linuxlinks.com/system76-power-utility-managing-graphics-power-profiles/)

### 99. zram-generator adaptado pro runit
**Área:** memória · **Componente:** zram · **Esforço:** baixo · **Risco:** baixo

Gerador do zram em Rust (do systemd).

**Ganho:** Configuração do zram num arquivo só.

**Fonte:** [zram-generator](https://docs.rs/crate/zram-generator/1.2.1/source/README.md)

### 100. cd que aprende (zoxide/pazi) no lugar do autojump
**Área:** desempenho · **Componente:** shell · **Esforço:** baixo · **Risco:** baixo

Pulo de diretório em Rust.

**Ganho:** Custo por cd no prompt: pazi 1,7 ms × autojump 16,8 ms; pular com 1.000 entradas 17,8 × 95,1 ms.

**Fonte:** [Benchmarks do pazi](https://rust-digger.code-maven.com/src/pazi-0.5.0/docs/Benchmarks.md)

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

## Como medi

- Alocador: programa com 60 rodadas de HashMap/String/Vec por thread, LTO fat, panic=abort; mediana de 5 rodadas.
- Tamanho: fd 10.2 em 5 perfis (padrão, Nula, opt s, ICF, build-std+immediate-abort).
- Busca: árvore de 31.354 arquivos (478 MB), cache quente, mediana de 7.
- zstd: 60 MB (texto + binários), nível 19, crate zstd 0.13 (C) contra ruzstd 0.9.
- Ferramentas: arquivo de 427 MB (b3sum), texto de 67 MB (sd, crabz), JSON de 37 MB com 400 mil objetos (jaq), 591 arquivos .py (ruff), mediana de 3 a 5.
- Exec: 1.000 execuções de um hello world, mediana de 5 rodadas; RAM parada lida no /proc enquanto o processo dorme.
