# NulaOS
OS rewriten in custom rust configuration

Base Void Linux, reescrita em Rust. Arquivos de trabalho:

- `nula-rust/` — perfil Nula pro xbps-src + nula-build (PGO/BOLT), 16 ferramentas XBPS em Rust, pacotes .xbps de uutils, zlib-rs e sudo-rs. Veja `nula-rust/LEIAME.md`.
- `nula-tune/` — pacote nula-tune. Veja `nula-tune/README.md`.
- `nula-gamer/` — daemon em Rust que troca sozinho entre modo economia e modo jogo. Veja `nula-gamer/README.md` e `nula-gamer/ROTEIRO-TESTE.md`.
- `nula-acervo/` — o "AUR" do NulaOS: repositório de templates xbps-src de usuários e o ajudante `acervo` (estilo yay), com conversor de PKGBUILD. Veja `nula-acervo/README.md`.
- `nula-volta/` — pontos de volta (snapshots btrfs) antes de cada instalação, ligados ao `xbps-install` em Rust por ganchos. Veja `nula-volta/README.md`.
- `nula-defensivo/` — arquitetura defensiva: top, OOM, SOS, tela de bloqueio, agente de senha e atalhos globais em Rust, que seguem vivos quando o sistema engasga. Veja `nula-defensivo/README.md`.
- `nula-desktop/` — desktop ultraleve e o modo ASCII (`nula-ascii`), com medições contra o niri. Veja `nula-desktop/README.md`.
- `nula-ideias/` — pesquisas (gráficos em jogos, kernel/memória, diferenciais) e o detector do modo automático de jogo. Veja `nula-ideias/modo-automatico/DESIGN.md`.
- `nula-troca/` — troca Nula ⇄ Windows com hibernação e Secure Boot de fábrica, pros jogos com anticheat. Veja `nula-troca/README.md`.
- `nula-jogos/` — ajustes opcionais pra RX 580 e Ryzen 5 4600G no Windows 11 e no NulaOS, com roteiro de medição. Veja `nula-jogos/COMECE-AQUI.md`.
- `nula-nuvem/` — cloud gaming grátis com o próprio PC (Sunshine + Moonlight). Veja `nula-nuvem/README.md`.
- `nula-base-rust/` — troca do base-system do Void por Rust, peça por peça (procps, lspci, dmesg, which, gzip, ping, acpid...). O runit em Rust ficou de fora do main. Veja `nula-base-rust/README.md`.
- `nula-pausa/` — pausa que devolve a RAM: congela o jogo e manda a memória dele pro zram; volta do mesmo quadro. Veja `nula-pausa/README.md`.
- `nula-guarda/` — atualização que não pode piorar: mede boot, RAM parada e 3 microtestes depois de cada update e volta sozinho com o `volta` se piorou. Veja `nula-guarda/README.md`.
- `nula-engasgo/` — dedo-duro do engasgo: eBPF aponta quem tirou a CPU ou o disco do jogo quando um quadro trava. Veja `nula-engasgo/README.md`.
- `nula-bench/` — medições reproduzíveis (boot, RAM parada, abrir apps, aperto e vazamento de memória) e a decisão de memória do NulaOS (nula-oom + zram). Veja `nula-bench/README.md` e `nula-bench/MEMORIA.md`.
- `DIFERENCIAIS.md` — propostas de diferenciais úteis que nenhum SO entrega pronto.

Próximo passo: testar no Void de verdade e montar a ISO.
