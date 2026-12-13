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
- `procps-rs/`: **pgrep, pkill, pidwait, pidof, pmap, ps, vmstat e w** do procps-ng 4.0.6 em Rust
  (sysctl, free, uptime e pwdx no binário, sem link),
  testes contra o C, medições e .xbps.
- `utillinux-rs/`: **getopt, rev, namei, whereis, findmnt, column, setsid, flock, look, taskset,
  ionice, renice, chrt, uuidparse, mcookie, cal, kill, hexdump, rename, uuidgen, logger e lsmem** do util-linux em Rust (nula-utillinux), testes
  contra o C, medições e .xbps.
- `kmod-rs/`: **lsmod, modinfo, depmod e modprobe (só consulta)** do kmod em Rust (nula-kmod),
  testes contra o kmod 34.2 compilado como no Void, medições e .xbps.
- `iputils-rs/`: **tracepath, arping e clockdiff** do iputils 20250605 em Rust (nula-iputils),
  testes contra o C em namespaces de rede próprios, medições e pacote .xbps opt-in.
- `e2fs-rs/`: **lsattr, chattr e filefrag** do e2fsprogs 1.47.2 em Rust (nula-e2fs), testados só
  em imagens próprias; e2label só leitura sem link; pacote .xbps opt-in.
- `perfil/nula-env.sh`: o perfil Nula com `-ffat-lto-objects` no CFLAGS.
- `substitutos/`: substitutos em Rust que já existem (uutils grep/findutils/sed/diffutils/procps,
  libbzip2-rs, rustls-libssl, brush), testados e medidos; os maduros viraram .xbps opt-in.

Nada aqui foi testado num Void de verdade ainda (o mirror do Void é bloqueado neste ambiente).

Achado do perfil Nula: `-flto=auto` no CFLAGS quebra o link de crates com C (ex.: onig no grep)
com rust-lld; resolvido com `-ffat-lto-objects` no nula-env.sh deste branch (testado com um crate que usa zstd).
