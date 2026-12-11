# NulaOS: 24 melhorias da passagem pro Rust customizado

Ranking de 11/12/2026. Cada item tem componente, ganho com número e fonte, esforço e risco. "Medido aqui" = máquina de nuvem (4 núcleos Xeon 2,1 GHz, sem GPU, rustc 1.97); no Ryzen 5 4600G os números mudam.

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

## O que não vale a pena

- **x86-64-v3 sozinho:** medido: 0,94x a 0,99x, sem ganho
- **Reescrever o runit em Rust:** o runit já é minúsculo; ganho de boot desprezível
- **Driver amdgpu em Rust:** não existe e não é viável; o RADV/ACO em C++ é o que roda o jogo
- **Shell Rust como /bin/sh:** dash continua mais leve pra scripts

## Como medi

- Alocador: programa com 60 rodadas de HashMap/String/Vec por thread, LTO fat, panic=abort; mediana de 5 rodadas.
- Tamanho: fd 10.2 em 5 perfis (padrão, Nula, opt s, ICF, build-std+immediate-abort).
- Busca: árvore de 31.354 arquivos (478 MB), cache quente, mediana de 7.
- zstd: 60 MB (texto + binários), nível 19, crate zstd 0.13 (C) contra ruzstd 0.9.
