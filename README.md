# NulaOS
OS rewriten in custom rust configuration

Base Void Linux, reescrita em Rust. Arquivos de trabalho:

- `nula-rust/` — perfil Nula pro xbps-src + nula-build (PGO/BOLT), 16 ferramentas XBPS em Rust, pacotes .xbps de uutils, zlib-rs e sudo-rs. Veja `nula-rust/LEIAME.md`.
- `nula-tune/` — pacote nula-tune. Veja `nula-tune/README.md`.
- `nula-gamer/` — daemon em Rust que troca sozinho entre modo economia e modo jogo. Veja `nula-gamer/README.md` e `nula-gamer/ROTEIRO-TESTE.md`.
- `nula-acervo/` — o "AUR" do NulaOS: repositório de templates xbps-src de usuários e o ajudante `acervo` (estilo yay), com conversor de PKGBUILD. Veja `nula-acervo/README.md`.
- `nula-nuvem/` — cloud gaming grátis com o próprio PC: Sunshine (template xbps-src, KMS + VA-API) + Moonlight + Tailscale, com teste de CGNAT e de latência. Veja `nula-nuvem/README.md` e `nula-nuvem/ROTEIRO-TESTE.md`.
- `nula-volta/` — pontos de volta (snapshots btrfs) antes de cada instalação, ligados ao `xbps-install` em Rust por ganchos. Veja `nula-volta/README.md`.

Próximo passo: testar no Void de verdade e montar a ISO.
