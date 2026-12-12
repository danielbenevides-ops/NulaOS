#!/bin/bash
# Monta nula-findutils, nula-grep e nula-bzip2-rs (.xbps, x86_64) a partir dos binarios ja
# compilados com o perfil Nula (scripts/build_all.sh nula + o link da libbz2 descrito no README).
# E o mesmo resultado do do_install dos templates, sem precisar do xbps-src.
# Uso: bash scripts/fazer_xbps.sh CAMINHO_DO_XBPS_CREATE
# (a pasta compartilhada e noexec: copie o xbps-create pra fora dela e de chmod +x)
set -eu
XC=${1:?caminho do xbps-create}
R=/mnt/project-files/nula-base-rust/substitutos
TP=$R/templates; OUTD=$R/pacotes
T=/home/user/sub/target; SUB=/home/user/sub
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
MANT="DC·ДК <nula@localhost>"; HP=https://localhost/nulaos

# --- nula-findutils
d=$W/nula-findutils; mkdir -p $d/usr/lib/nula/findutils/bin $d/etc/profile.d $d/usr/share/licenses/nula-findutils
for b in find xargs; do strip -o $d/usr/lib/nula/findutils/bin/$b $T/findutils-nula/release/$b; chmod 755 $d/usr/lib/nula/findutils/bin/$b; done
install -m644 $TP/nula-findutils/files/nula-findutils.sh $d/etc/profile.d/
install -m644 $SUB/findutils/LICENSE $d/usr/share/licenses/nula-findutils/
(cd $OUTD && $XC -A x86_64 -l MIT -m "$MANT" -H $HP -n nula-findutils-0.11.0_1 \
  -s "Rust rewrite of GNU find/xargs (uutils, NulaOS opt-in overlay)" \
  -D "findutils>=0 glibc>=2.39_1 libgcc>=4.4.0_1" --shlib-requires "libc.so.6 libgcc_s.so.1" \
  -F /etc/profile.d/nula-findutils.sh $d)

# --- nula-grep
d=$W/nula-grep; mkdir -p $d/usr/lib/nula/grep/bin $d/etc/profile.d $d/usr/share/licenses/nula-grep
strip -o $d/usr/lib/nula/grep/bin/grep $T/grep-nula/release/grep; chmod 755 $d/usr/lib/nula/grep/bin/grep
install -m644 $TP/nula-grep/files/nula-grep.sh $d/etc/profile.d/
install -m644 $SUB/grep/LICENSE $d/usr/share/licenses/nula-grep/
(cd $OUTD && $XC -A x86_64 -l MIT -m "$MANT" -H $HP -n nula-grep-0.2.0_1 \
  -s "Rust rewrite of GNU grep (uutils, NulaOS opt-in overlay)" \
  -D "grep>=0 glibc>=2.34_1 libgcc>=4.4.0_1" --shlib-requires "libc.so.6 libgcc_s.so.1" \
  -F /etc/profile.d/nula-grep.sh $d)

# --- nula-bzip2-rs (lib opt-in)
d=$W/nula-bzip2-rs; mkdir -p $d/usr/lib/nula/bzip2-rs $d/usr/share/nula-bzip2-rs $d/usr/bin $d/usr/share/licenses/nula-bzip2-rs
gcc -shared -Wl,--gc-sections -Wl,--whole-archive $T/libbzip2-rs-nula/release/libbz2_rs.a -Wl,--no-whole-archive \
  -Wl,--version-script=$TP/nula-bzip2-rs/files/bz2.map -Wl,-soname,libbz2.so.1 -Wl,-O1,--as-needed -lc \
  -o $W/libbz2.so.1.0.8
strip --strip-unneeded -o $d/usr/lib/nula/bzip2-rs/libbz2.so.1.0.8 $W/libbz2.so.1.0.8; chmod 755 $d/usr/lib/nula/bzip2-rs/libbz2.so.1.0.8
ln -s libbz2.so.1.0.8 $d/usr/lib/nula/bzip2-rs/libbz2.so.1
ln -s libbz2.so.1.0.8 $d/usr/lib/nula/bzip2-rs/libbz2.so.1.0
install -m644 $TP/nula-bzip2-rs/files/bzip2-rs.conf $d/usr/share/nula-bzip2-rs/
install -m755 $TP/nula-bzip2-rs/files/bzip2-rs-run $d/usr/bin/
install -m644 $SUB/libbzip2-rs/LICENSE $d/usr/share/licenses/nula-bzip2-rs/
(cd $OUTD && $XC -A x86_64 -l bzip2-1.0.6 -m "$MANT" -H $HP -n nula-bzip2-rs-0.2.7_1 \
  -s "Memory-safe libbz2 implementation in Rust (libbz2.so.1 drop-in, opt-in)" \
  -D "glibc>=2.14_1" --shlib-requires "libc.so.6" $d)
ls -la $OUTD
