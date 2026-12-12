# nula-base-rust

Trocar o base-system do Void por Rust, peça por peça.

- `INVENTARIO.md`: cada pacote do base-system, se ainda é C, e o que existe em Rust.
- `runit-rs/`: o **nula-runit**, nosso runit em Rust (runit, runit-init, runsvdir, runsv, sv,
  chpst, svlogd, utmpset, runsvchdir + halt, pause, vlogger do void-runit). Testes, medições
  e os .xbps.
- `base-rs/`: **which, gzip, ping e acpid** escritos por nós em Rust, com testes contra o C,
  medições e .xbps.
- `pci-rs/`: **lspci** em Rust (pciutils 3.14, com todas as capabilities), testes contra o C,
  medições e .xbps.
- `dmesg-rs/`: **dmesg** do util-linux em Rust (só leitura do log), testes contra o C,
  medições e .xbps.
- `procps-rs/`: **pgrep, free e uptime** do procps-ng em Rust (pkill e pidwait ficam em C),
  testes contra o C, medições e .xbps.
- `perfil/nula-env.sh`: o perfil Nula com `-ffat-lto-objects` no CFLAGS.
- `substitutos/`: substitutos em Rust que já existem (uutils grep/findutils/sed/diffutils/procps,
  libbzip2-rs, rustls-libssl, brush), testados e medidos; os maduros viraram .xbps opt-in.

Nada aqui foi testado num Void de verdade ainda (o mirror do Void é bloqueado neste ambiente).

Achado do perfil Nula: `-flto=auto` no CFLAGS quebra o link de crates com C (ex.: onig no grep)
com rust-lld; resolvido com `-ffat-lto-objects` no nula-env.sh deste branch (testado com um crate que usa zstd).
