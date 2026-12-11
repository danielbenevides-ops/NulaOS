#!/bin/sh
# Monta os .xbps de nula-trava, nula-senha e nula-atalhos a partir dos binários já
# compilados (cargo build --release; nula-atalhos com --target x86_64-unknown-linux-musl).
# Uso: pacote/fazer_xbps.sh CAMINHO_DO_XBPS_CREATE
# É o mesmo resultado do do_install dos templates em srcpkgs/, sem precisar do xbps-src.
set -eu
XC=${1:?caminho do xbps-create}
R=$(cd "$(dirname "$0")/.." && pwd)
P=$R/pacote
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
MANT="DC·ДК <nula@localhost>"

d=$T/nula-trava; mkdir -p $d/usr/bin $d/etc/pam.d
install -m755 $R/target/release/nula-trava $d/usr/bin/
install -m644 $P/srcpkgs/nula-trava/files/nula-trava.pam $d/etc/pam.d/nula-trava
(cd $P && $XC -A x86_64 -l BSD-2-Clause -m "$MANT" -H https://localhost/nulaos -n nula-trava-0.1.0_1 -s "NulaOS: tela de bloqueio Wayland leve com arquitetura defensiva" \
  -D "glibc>=2.35_1 pam>=1.5_1 libxkbcommon>=1.0_1" -F /etc/pam.d/nula-trava $d)

d=$T/nula-senha; mkdir -p $d/usr/bin
install -m755 $R/target/release/nula-senha $d/usr/bin/
(cd $P && $XC -A x86_64 -l BSD-2-Clause -m "$MANT" -H https://localhost/nulaos -n nula-senha-0.1.0_1 -s "NulaOS: agente de senha do polkit leve, sem GTK, com arquitetura defensiva" \
  -D "glibc>=2.39_1 polkit>=0.120_1 libxkbcommon>=1.0_1" $d)

d=$T/nula-atalhos; mkdir -p $d/usr/bin $d/etc/nula
install -m755 $R/target/x86_64-unknown-linux-musl/release/nula-atalhos $d/usr/bin/
install -m644 $P/srcpkgs/nula-atalhos/files/atalhos $d/etc/nula/atalhos
(cd $P && $XC -A x86_64 -l BSD-2-Clause -m "$MANT" -H https://localhost/nulaos -n nula-atalhos-0.1.0_1 -s "NulaOS: daemon de atalhos globais via evdev com arquitetura defensiva" \
  -F /etc/nula/atalhos $d)
ls -la $P/*.xbps
