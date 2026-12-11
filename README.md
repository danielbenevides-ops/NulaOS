# NulaOS
OS rewriten in custom rust configuration

Base Void Linux, reescrita em Rust. Arquivos de trabalho:

- `nula-rust/` — perfil Nula pro xbps-src + nula-build (PGO/BOLT), 16 ferramentas XBPS em Rust, pacotes .xbps de uutils, zlib-rs e sudo-rs. Veja `nula-rust/LEIAME.md`.
- `nula-tune/` — pacote nula-tune. Veja `nula-tune/README.md`.
- `nula-defensivo/` — arquitetura defensiva: monitor (nula-top), matador de OOM (nula-oom), console de emergência (nula-sos), tela de bloqueio (nula-trava), agente de senha do polkit (nula-senha) e atalhos globais (nula-atalhos), com medições e .xbps. Veja `nula-defensivo/README.md` e `nula-defensivo/SEGURANCA.md`.
- `nula-gamer/` — daemon em Rust que troca sozinho entre modo economia e modo jogo. Veja `nula-gamer/README.md` e `nula-gamer/ROTEIRO-TESTE.md`.

Próximo passo: testar no Void de verdade e montar a ISO.
