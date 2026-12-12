#!/bin/sh
# enxuto-vendor.sh — prepara o vendor do projeto pro modo --enxuto do nula-build.
#
# Por que existe: o build-std recompila a std a partir do rust-src, e a std traz
# as próprias dependências (cfg-if, libc, cc, memchr...). Se o projeto e a std
# forem vendorizados na mesma pasta com `cargo vendor` padrão (sem versão no
# nome), uma versão sobrescreve a outra e o cargo falha com
# "failed to select a version ... locked to X, candidate found Y".
#
# Solução: vendor com nomes versionados (name-versão). Este script:
#   1. roda `cargo vendor --versioned-dirs` no projeto (lock do projeto);
#   2. roda o mesmo no Cargo.lock da std (rust-src), num diretório temporário;
#   3. copia pra dentro do vendor do projeto as crates da std que faltam
#      (name-versão já existente não é tocado).
#
# Uso:  enxuto-vendor.sh <dir-do-projeto> [dir-do-rust-src]
#   dir-do-rust-src padrão: /usr/lib/rustlib/src/rust
# Depois: no .cargo/config.toml do projeto, `directory = "vendor"` (ou o nome
# que você escolher) e rode nula-build --enxuto --sem-perfil -- --locked ...
#
# Testado no Void (rust-src 1.99.0, cargo 1.99.0) com fd-find 10.2.0:
# build --enxuto passou, binário 2,1 MB contra 3,3 MB do release padrão.

set -eu

proj="${1:?uso: enxuto-vendor.sh <dir-do-projeto> [dir-do-rust-src]}"
rustsrc="${2:-/usr/lib/rustlib/src/rust}"
lib="$rustsrc/library"

[ -f "$lib/Cargo.lock" ] || { echo "enxuto-vendor: sem $lib/Cargo.lock (instale rust-src)" >&2; exit 1; }
[ -f "$proj/Cargo.lock" ] || { echo "enxuto-vendor: sem $proj/Cargo.lock (precisa do lock, --locked)" >&2; exit 1; }

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# 1. vendor do projeto, nomes versionados
( cd "$proj" && cargo vendor --versioned-dirs --locked vendor > "$tmp/projeto.cfg" )

# 2. vendor da std (usa o lock da própria std)
( cd "$lib" && cargo vendor --versioned-dirs --locked "$tmp/std-vendor" > "$tmp/std.cfg" )

# 3. mescla: só o que não existe ainda (mesmo nome-versão = mesma crate)
added=0
for d in "$tmp/std-vendor"/*; do
    n=$(basename "$d")
    if [ ! -e "$proj/vendor/$n" ]; then
        cp -r "$d" "$proj/vendor/$n"
        added=$((added + 1))
    fi
done
echo "enxuto-vendor: $(ls "$proj/vendor" | wc -l) crates no vendor (+$added da std)"
