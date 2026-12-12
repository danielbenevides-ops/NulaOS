# nula-base-rust

Trocar o base-system do Void por Rust, peça por peça.

- `INVENTARIO.md`: cada pacote do base-system, se ainda é C, e o que existe em Rust.
- `runit-rs/`: o **nula-runit**, nosso runit em Rust (runit, runit-init, runsvdir, runsv, sv,
  chpst, svlogd, utmpset, runsvchdir + halt, pause, vlogger do void-runit). Testes, medições
  e os .xbps.
- `substitutos/`: substitutos em Rust que já existem (uutils grep/findutils/sed/diffutils/procps,
  libbzip2-rs, rustls-libssl, brush), testados e medidos; os maduros viraram .xbps opt-in.

Nada aqui foi testado num Void de verdade ainda (o mirror do Void é bloqueado neste ambiente).

Achado do perfil Nula: `-flto=auto` no CFLAGS quebra o link de crates com C (ex.: onig no grep)
com rust-lld; precisa de `-ffat-lto-objects` no nula-env.sh (não mudei o perfil).
