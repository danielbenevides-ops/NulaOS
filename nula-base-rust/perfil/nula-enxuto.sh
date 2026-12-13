# Perfil "enxuto" do NulaOS, pra serviços que ficam rodando (acpid etc.) e ferramentas
# pequenas onde a RAM pesa. Use DEPOIS do nula-env.sh:
#   source nula-env.sh && source nula-enxuto.sh
#   cargo build --release $NULA_ENXUTO_ARGS -p CRATE
#   (o binário sai em target/x86_64-unknown-linux-gnu/release/)
# O que muda: a std do Rust é recompilada junto do programa (-Zbuild-std) com opt-level "s"
# e panic=immediate-abort. Assim só entra no binário a parte da std que o programa usa,
# some a dependência da libgcc_s.so.1 e o código residente cai de ~390 KB pra ~140 KB.
# Custo: um panic aborta sem mensagem (o programa não deve dar panic de qualquer jeito).
# Precisa do código da std (rustup component add rust-src; no Void: pacote rust-src) e do
# RUSTC_BOOTSTRAP=1, que libera as opções -Z no rustc estável.
export RUSTC_BOOTSTRAP=1
export CARGO_PROFILE_RELEASE_OPT_LEVEL=s
unset CARGO_PROFILE_RELEASE_PANIC
export RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }-Zunstable-options -Cpanic=immediate-abort"
export NULA_ENXUTO_ARGS="-Zbuild-std=std,panic_abort --target x86_64-unknown-linux-gnu"
